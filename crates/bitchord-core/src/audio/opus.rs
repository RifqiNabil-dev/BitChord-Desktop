use std::borrow::Cow;
use std::panic::{catch_unwind, AssertUnwindSafe};

use opuscule::{Channels as OpusChannels, Decoder as OpusculeDecoder, SampleRate as OpusSampleRate};
use symphonia::core::audio::{AudioBuffer, AudioBufferRef, Channels, Signal, SignalSpec};
use symphonia::core::codecs::{
    CodecDescriptor, CodecParameters, Decoder, DecoderOptions, FinalizeResult, CODEC_TYPE_OPUS,
};
use symphonia::core::errors::{Error as SymphoniaError, Result as SymphoniaResult};
use symphonia::core::formats::Packet;
use symphonia::core::support_codec;

/// Native Opus output sample rate per RFC 6716 / RFC 7845.
pub const OPUS_SAMPLE_RATE_HZ: u32 = 48_000;
/// Maximum Opus packet duration is 120 ms = 5760 samples per channel at 48 kHz.
pub const OPUS_MAX_FRAME_SIZE_48K: usize = 5_760;

/// Parsed fields from the 19-byte `OpusHead` CodecPrivate / identification header.
#[derive(Debug, Clone, Copy)]
struct OpusHeadInfo {
    channels: usize,
    pre_skip: usize,
    output_gain_q78: i16,
    output_gain_linear: f32,
}

fn parse_opus_head(
    extra_data: Option<&[u8]>,
    fallback_channels: usize,
    fallback_delay: u32,
) -> OpusHeadInfo {
    if let Some(data) = extra_data {
        if data.len() >= 19 && &data[0..8] == b"OpusHead" {
            let channels = (data[9] as usize).clamp(1, 2);
            let pre_skip = u16::from_le_bytes([data[10], data[11]]) as usize;
            let output_gain_q78 = i16::from_le_bytes([data[16], data[17]]);
            let output_gain_linear = if output_gain_q78 == 0 {
                1.0
            } else {
                10.0_f32.powf(output_gain_q78 as f32 / 5120.0)
            };
            return OpusHeadInfo {
                channels,
                pre_skip,
                output_gain_q78,
                output_gain_linear,
            };
        }
    }

    OpusHeadInfo {
        channels: fallback_channels.clamp(1, 2),
        pre_skip: fallback_delay as usize,
        output_gain_q78: 0,
        output_gain_linear: 1.0,
    }
}

/// Smooth soft-clipper mirroring `opus_pcm_soft_clip` from libopus (`src/opus.c`) so
/// inter-sample floating-point Opus peaks above `1.0` never hard-clip in Windows WASAPI.
fn soft_clip_interleaved(pcm: &mut [f32], frames: usize, channels: usize, softclip_mem: &mut [f32]) {
    for c in 0..channels {
        let mut a = softclip_mem[c];
        let mut curr = 0usize;
        while curr < frames {
            let mut maxval = 1.0f32;
            for i in curr..frames {
                let v = pcm[i * channels + c].abs();
                if v > maxval {
                    maxval = v;
                }
            }
            if maxval <= 1.0 && a == 0.0 {
                break;
            }
            let x0 = pcm[curr * channels + c];
            let mut peak_pos = curr;
            for i in curr..frames {
                if pcm[i * channels + c].abs() > 1.0 {
                    peak_pos = i;
                    break;
                }
            }
            // Find end of clipped region (first zero-crossing or end of frame).
            let mut end = peak_pos + 1;
            let sign = pcm[peak_pos * channels + c];
            while end < frames && pcm[end * channels + c] * sign > 0.0 {
                end += 1;
            }
            let mut region_max = 1.0f32;
            for i in curr..end {
                region_max = region_max.max(pcm[i * channels + c].abs());
            }
            if region_max > 1.0 {
                // Smooth quadratic soft-clip: f(x) = x + a * x^2 with a chosen so peak maps to 1.0.
                let new_a = (region_max - 1.0) / (region_max * region_max);
                let new_a = new_a.min(0.25);
                let _ = x0;
                for i in curr..end {
                    let s = pcm[i * channels + c];
                    let clipped = (s - new_a * s * s.abs()).clamp(-1.0, 1.0);
                    pcm[i * channels + c] = clipped;
                }
                a = new_a;
            } else {
                a = 0.0;
            }
            curr = end;
        }
        softclip_mem[c] = a;
    }
}

/// Pure-Rust Symphonia `Decoder` adapter backed by `opuscule` (RFC 6716 / RFC 8251 bit-exact
/// libopus translation, `#![forbid(unsafe_code)]`, zero heap allocations on decode, zero C/CMake deps).
///
/// Supports Opus audio packets demuxed from WebM/Matroska (`symphonia` `mkv` feature) and Ogg.
pub struct SymphoniaOpusDecoder {
    params: CodecParameters,
    inner: OpusculeDecoder,
    opus_channels: OpusChannels,
    channels: usize,
    output_gain_linear: f32,
    initial_pre_skip: usize,
    remaining_pre_skip: usize,
    just_reset: bool,
    softclip_mem: [f32; 2],
    interleaved_pcm: Vec<f32>,
    audio_buf: AudioBuffer<f32>,
    decode_error_count: u64,
}

impl Decoder for SymphoniaOpusDecoder {
    fn try_new(params: &CodecParameters, _options: &DecoderOptions) -> SymphoniaResult<Self> {
        if params.codec != CODEC_TYPE_OPUS {
            return Err(SymphoniaError::Unsupported("not an Opus codec stream"));
        }

        let fallback_channels = params.channels.map(|c| c.count()).unwrap_or(2);
        let fallback_delay = params.delay.unwrap_or(0);
        let head = parse_opus_head(params.extra_data.as_deref(), fallback_channels, fallback_delay);

        tracing::info!(
            channels = head.channels,
            pre_skip = head.pre_skip,
            output_gain_q78 = head.output_gain_q78,
            extra_data_len = params.extra_data.as_ref().map(|d| d.len()).unwrap_or(0),
            "Initialized Opus 48 kHz decoder (opuscule RFC 8251)"
        );

        let opus_channels = match head.channels {
            1 => OpusChannels::Mono,
            _ => OpusChannels::Stereo,
        };
        let inner = OpusculeDecoder::new(OpusSampleRate::Hz48000, opus_channels);

        let channel_layout = match head.channels {
            1 => Channels::FRONT_LEFT,
            _ => Channels::FRONT_LEFT | Channels::FRONT_RIGHT,
        };

        let mut normalized = params.clone();
        normalized.sample_rate = Some(OPUS_SAMPLE_RATE_HZ);
        normalized.channels = Some(channel_layout);
        normalized.max_frames_per_packet = Some(OPUS_MAX_FRAME_SIZE_48K as u64);
        if head.pre_skip > 0 {
            normalized.delay = Some(head.pre_skip as u32);
        }

        let spec = SignalSpec::new(OPUS_SAMPLE_RATE_HZ, channel_layout);
        let audio_buf = AudioBuffer::new(OPUS_MAX_FRAME_SIZE_48K as u64, spec);
        let interleaved_pcm = vec![0.0f32; OPUS_MAX_FRAME_SIZE_48K * head.channels];

        Ok(Self {
            params: normalized,
            inner,
            opus_channels,
            channels: head.channels,
            output_gain_linear: head.output_gain_linear,
            initial_pre_skip: head.pre_skip,
            remaining_pre_skip: head.pre_skip,
            just_reset: false,
            softclip_mem: [0.0; 2],
            interleaved_pcm,
            audio_buf,
            decode_error_count: 0,
        })
    }

    fn supported_codecs() -> &'static [CodecDescriptor] {
        &[support_codec!(
            CODEC_TYPE_OPUS,
            "opus",
            "Opus (Pure Rust RFC 8251 48 kHz)"
        )]
    }

    fn reset(&mut self) {
        self.inner = OpusculeDecoder::new(OpusSampleRate::Hz48000, self.opus_channels);
        self.audio_buf.clear();
        self.softclip_mem = [0.0; 2];
        self.remaining_pre_skip = 0;
        self.just_reset = true;
    }

    fn codec_params(&self) -> &CodecParameters {
        &self.params
    }

    fn decode(&mut self, packet: &Packet) -> SymphoniaResult<AudioBufferRef<'_>> {
        let data = packet.buf();
        if data.is_empty() {
            self.audio_buf.clear();
            return Ok(AudioBufferRef::F32(Cow::Borrowed(&self.audio_buf)));
        }

        // Defense-in-depth: guard against any unexpected panic on corrupt packets so the
        // dedicated decoder thread stays alive and logs the failure.
        let decode_result = catch_unwind(AssertUnwindSafe(|| {
            self.inner.decode(Some(data), &mut self.interleaved_pcm, false)
        }));

        let decoded_frames = match decode_result {
            Ok(Ok(frames)) => frames,
            Ok(Err(err)) => {
                self.decode_error_count += 1;
                if self.decode_error_count <= 5 || self.decode_error_count % 50 == 0 {
                    tracing::warn!(
                        ?err,
                        pkt_len = data.len(),
                        toc = format_args!("0x{:02X}", data[0]),
                        error_count = self.decode_error_count,
                        "Opus packet decode failed"
                    );
                }
                return Err(SymphoniaError::DecodeError("opus packet decode failed"));
            }
            Err(_) => {
                self.decode_error_count += 1;
                tracing::warn!(
                    pkt_len = data.len(),
                    toc = format_args!("0x{:02X}", data[0]),
                    error_count = self.decode_error_count,
                    "Opus decoder recovered from internal panic"
                );
                self.inner = OpusculeDecoder::new(OpusSampleRate::Hz48000, self.opus_channels);
                self.softclip_mem = [0.0; 2];
                return Err(SymphoniaError::DecodeError(
                    "opus decoder recovered from internal panic",
                ));
            }
        };

        let total_decoded_samples = decoded_frames * self.channels;
        let pcm_slice = &mut self.interleaved_pcm[..total_decoded_samples];
        let apply_gain = (self.output_gain_linear - 1.0).abs() > 1e-6;
        for sample in pcm_slice.iter_mut() {
            if !sample.is_finite() {
                *sample = 0.0;
            } else if apply_gain {
                *sample *= self.output_gain_linear;
            }
        }
        soft_clip_interleaved(
            pcm_slice,
            decoded_frames,
            self.channels,
            &mut self.softclip_mem[..self.channels],
        );

        // Re-apply initial OpusHead pre-skip when seeking back to timestamp 0 without double-skipping.
        if self.just_reset {
            self.just_reset = false;
            if packet.ts() == 0 && packet.trim_start() == 0 {
                self.remaining_pre_skip = self.initial_pre_skip;
            }
        }

        // Respect either demuxer-provided trim_start or initial OpusHead pre-skip without double-skipping.
        let skip_start = if packet.trim_start() > 0 {
            let trim = packet.trim_start() as usize;
            self.remaining_pre_skip = self.remaining_pre_skip.saturating_sub(trim);
            trim
        } else if self.remaining_pre_skip > 0 {
            let skip = self.remaining_pre_skip.min(decoded_frames);
            self.remaining_pre_skip -= skip;
            skip
        } else {
            0
        };

        let trim_end = packet.trim_end() as usize;
        let start = skip_start.min(decoded_frames);
        let end = decoded_frames.saturating_sub(trim_end).max(start);
        let out_frames = end - start;

        self.audio_buf.clear();
        if out_frames == 0 {
            return Ok(AudioBufferRef::F32(Cow::Borrowed(&self.audio_buf)));
        }

        self.audio_buf.render_reserved(Some(out_frames));
        let channels = self.channels;
        for ch in 0..channels {
            let dst = self.audio_buf.chan_mut(ch);
            for (i, sample) in dst.iter_mut().enumerate().take(out_frames) {
                *sample = self.interleaved_pcm[(start + i) * channels + ch];
            }
        }

        Ok(AudioBufferRef::F32(Cow::Borrowed(&self.audio_buf)))
    }

    fn finalize(&mut self) -> FinalizeResult {
        FinalizeResult::default()
    }

    fn last_decoded(&self) -> AudioBufferRef<'_> {
        AudioBufferRef::F32(Cow::Borrowed(&self.audio_buf))
    }
}
