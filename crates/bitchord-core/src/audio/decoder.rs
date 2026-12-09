use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{
    CodecParameters, CodecType, Decoder, DecoderOptions, CODEC_TYPE_AAC, CODEC_TYPE_ALAC,
    CODEC_TYPE_FLAC, CODEC_TYPE_MP3, CODEC_TYPE_NULL, CODEC_TYPE_OPUS, CODEC_TYPE_PCM_ALAW,
    CODEC_TYPE_PCM_F32BE, CODEC_TYPE_PCM_F32LE, CODEC_TYPE_PCM_F64BE, CODEC_TYPE_PCM_F64LE,
    CODEC_TYPE_PCM_MULAW, CODEC_TYPE_PCM_S16BE, CODEC_TYPE_PCM_S16LE, CODEC_TYPE_PCM_S24BE,
    CODEC_TYPE_PCM_S24LE, CODEC_TYPE_PCM_S32BE, CODEC_TYPE_PCM_S32LE, CODEC_TYPE_PCM_U8,
    CODEC_TYPE_VORBIS,
};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::Time;

use crate::audio::source::{open_media_source, AudioSourceSpec};
use crate::error::{CoreError, CoreResult};
use crate::models::{AudioFormatInfo, Track};

/// Maps a Symphonia `CodecType` to `(human_codec_name, is_lossless)`.
pub fn classify_codec(codec: CodecType) -> (&'static str, bool) {
    match codec {
        CODEC_TYPE_FLAC => ("FLAC", true),
        CODEC_TYPE_ALAC => ("ALAC", true),
        CODEC_TYPE_PCM_S16LE
        | CODEC_TYPE_PCM_S16BE
        | CODEC_TYPE_PCM_S24LE
        | CODEC_TYPE_PCM_S24BE
        | CODEC_TYPE_PCM_S32LE
        | CODEC_TYPE_PCM_S32BE
        | CODEC_TYPE_PCM_F32LE
        | CODEC_TYPE_PCM_F32BE
        | CODEC_TYPE_PCM_F64LE
        | CODEC_TYPE_PCM_F64BE
        | CODEC_TYPE_PCM_U8
        | CODEC_TYPE_PCM_ALAW
        | CODEC_TYPE_PCM_MULAW => ("PCM", true),
        CODEC_TYPE_AAC => ("AAC", false),
        CODEC_TYPE_MP3 => ("MP3", false),
        CODEC_TYPE_OPUS => ("OPUS", false),
        CODEC_TYPE_VORBIS => ("VORBIS", false),
        _ => ("UNKNOWN", false),
    }
}

/// Builds measured `AudioFormatInfo` directly from Symphonia's probed `CodecParameters`.
pub fn measure_audio_format(
    params: &CodecParameters,
    source_name: &str,
    byte_len: Option<u64>,
    claimed_bitrate_kbps: Option<u32>,
) -> AudioFormatInfo {
    let (codec_name, is_lossless) = classify_codec(params.codec);
    let sample_rate_hz = params.sample_rate;
    let bit_depth = params
        .bits_per_sample
        .or(params.bits_per_coded_sample)
        .and_then(|b| u8::try_from(b).ok())
        .filter(|&b| b > 0);
    let channels = params
        .channels
        .map(|c| c.count() as u8)
        .filter(|&c| c > 0);

    let bitrate_kbps = match (byte_len, params.n_frames, sample_rate_hz) {
        (Some(bytes), Some(frames), Some(sr)) if frames > 0 && sr > 0 => {
            let duration_secs = frames as f64 / sr as f64;
            if duration_secs > 0.1 {
                Some(((bytes as f64 * 8.0) / duration_secs / 1000.0).round() as u32)
            } else {
                claimed_bitrate_kbps
            }
        }
        _ => claimed_bitrate_kbps,
    };

    let is_hi_res = is_lossless
        && (bit_depth.is_some_and(|b| b > 16) || sample_rate_hz.is_some_and(|sr| sr > 48_000));

    AudioFormatInfo {
        codec: codec_name.to_string(),
        sample_rate_hz,
        bit_depth,
        bitrate_kbps,
        channels,
        source_name: source_name.to_string(),
        is_lossless,
        is_hi_res,
    }
}

/// One Symphonia decoder deck (either Active Deck or Standby Pre-buffer Deck).
pub struct DecodedDeck {
    pub track: Track,
    pub format_info: AudioFormatInfo,
    format_reader: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track_id: u32,
    source_sample_rate: u32,
    source_channels: usize,
    total_frames: Option<u64>,
    decoded_frames: u64,
    sample_buf: Option<SampleBuffer<f32>>,
    /// Residual interleaved output-rate f32 samples not yet consumed by the mixer/ringbuf.
    pending_out: Vec<f32>,
    pending_offset: usize,
    /// Fractional frame accumulator for drift-free sample-rate conversion (e.g. 44.1kHz -> 48kHz).
    resample_frac_accum: f64,
    pub eof: bool,
}

impl DecodedDeck {
    /// Opens, probes, and prepares a `DecodedDeck` from an `AudioSourceSpec`.
    pub fn open(
        spec: &AudioSourceSpec,
        track: Track,
        rt_handle: Option<&tokio::runtime::Handle>,
    ) -> CoreResult<Self> {
        let media_source = open_media_source(spec, rt_handle)?;
        let byte_len = media_source.byte_len();
        let mss = MediaSourceStream::new(media_source, Default::default());

        let mut hint = Hint::new();
        if let Some(ext) = spec.hint_extension() {
            hint.with_extension(ext);
        }

        let probed = symphonia::default::get_probe()
            .format(
                &hint,
                mss,
                &FormatOptions::default(),
                &MetadataOptions::default(),
            )
            .map_err(|e| CoreError::AudioDecode(format!("Failed to probe audio stream: {e}")))?;

        let format_reader = probed.format;
        let audio_track = format_reader
            .tracks()
            .iter()
            .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
            .ok_or_else(|| {
                CoreError::AudioDecode("No supported audio track found in stream".to_string())
            })?;

        let track_id = audio_track.id;
        let codec_params = audio_track.codec_params.clone();
        let decoder = symphonia::default::get_codecs()
            .make(&codec_params, &DecoderOptions::default())
            .map_err(|e| {
                CoreError::AudioDecode(format!("Failed to initialize audio decoder: {e}"))
            })?;

        let format_info = measure_audio_format(
            &codec_params,
            spec.source_name(),
            byte_len,
            spec.claimed_bitrate_kbps(),
        );
        let source_sample_rate = codec_params.sample_rate.unwrap_or(48_000);
        let source_channels = codec_params.channels.map(|c| c.count()).unwrap_or(2).max(1);
        let total_frames = codec_params.n_frames;

        Ok(Self {
            track,
            format_info,
            format_reader,
            decoder,
            track_id,
            source_sample_rate,
            source_channels,
            total_frames,
            decoded_frames: 0,
            sample_buf: None,
            pending_out: Vec::new(),
            pending_offset: 0,
            resample_frac_accum: 0.0,
            eof: false,
        })
    }

    pub fn duration_ms(&self) -> Option<u64> {
        self.total_frames
            .filter(|&f| f > 0 && self.source_sample_rate > 0)
            .map(|f| (f * 1000) / self.source_sample_rate as u64)
            .or(self.track.duration_ms)
    }

    /// Remaining audio duration in seconds (used to trigger Equal-Power Crossfade).
    pub fn remaining_seconds(&self) -> Option<f32> {
        let total = self.total_frames?;
        if self.source_sample_rate == 0 {
            return None;
        }
        let rem = total.saturating_sub(self.decoded_frames);
        Some(rem as f32 / self.source_sample_rate as f32)
    }

    /// Seeks the deck to `position_ms` and resets internal decoder/buffer state.
    pub fn seek_ms(&mut self, position_ms: u64) -> CoreResult<u64> {
        let secs = position_ms / 1000;
        let frac = (position_ms % 1000) as f64 / 1000.0;
        let seeked = self
            .format_reader
            .seek(
                SeekMode::Accurate,
                SeekTo::Time {
                    time: Time::new(secs, frac),
                    track_id: Some(self.track_id),
                },
            )
            .map_err(|e| CoreError::AudioDecode(format!("Seek failed: {e}")))?;

        self.decoder.reset();
        self.pending_out.clear();
        self.pending_offset = 0;
        self.resample_frac_accum = 0.0;
        self.eof = false;
        self.decoded_frames = seeked.actual_ts;
        let actual_ms = if self.source_sample_rate > 0 {
            (seeked.actual_ts * 1000) / self.source_sample_rate as u64
        } else {
            position_ms
        };
        Ok(actual_ms)
    }

    /// Fills `out` with up to `max_frames * target_channels` interleaved `f32` samples adapted
    /// to `(target_sample_rate, target_channels)`. Returns the number of samples written.
    pub fn read_adapted_samples(
        &mut self,
        out: &mut Vec<f32>,
        max_frames: usize,
        target_sample_rate: u32,
        target_channels: usize,
    ) -> CoreResult<usize> {
        out.clear();
        let wanted = max_frames * target_channels.max(1);
        out.reserve(wanted);

        while out.len() < wanted {
            if self.pending_offset < self.pending_out.len() {
                let avail = self.pending_out.len() - self.pending_offset;
                let take = avail.min(wanted - out.len());
                out.extend_from_slice(
                    &self.pending_out[self.pending_offset..self.pending_offset + take],
                );
                self.pending_offset += take;
                if self.pending_offset >= self.pending_out.len() {
                    self.pending_out.clear();
                    self.pending_offset = 0;
                }
                continue;
            }

            if self.eof {
                break;
            }

            if !self.decode_next_packet(target_sample_rate, target_channels)? {
                self.eof = true;
                break;
            }
        }

        Ok(out.len())
    }

    fn decode_next_packet(
        &mut self,
        target_sample_rate: u32,
        target_channels: usize,
    ) -> CoreResult<bool> {
        loop {
            let packet = match self.format_reader.next_packet() {
                Ok(pkt) => pkt,
                Err(SymphoniaError::IoError(err))
                    if err.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    return Ok(false);
                }
                Err(SymphoniaError::ResetRequired) => {
                    self.decoder.reset();
                    continue;
                }
                Err(e) => {
                    return Err(CoreError::AudioDecode(format!("Packet read error: {e}")));
                }
            };

            if packet.track_id() != self.track_id {
                continue;
            }

            let decoded = match self.decoder.decode(&packet) {
                Ok(buf) => buf,
                Err(SymphoniaError::DecodeError(_)) => continue,
                Err(SymphoniaError::IoError(err))
                    if err.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    return Ok(false);
                }
                Err(e) => {
                    return Err(CoreError::AudioDecode(format!("Packet decode error: {e}")));
                }
            };

            let spec = *decoded.spec();
            let frames_in_pkt = decoded.frames();
            if frames_in_pkt == 0 {
                continue;
            }

            self.source_sample_rate = spec.rate;
            self.source_channels = spec.channels.count().max(1);
            self.decoded_frames = self.decoded_frames.saturating_add(frames_in_pkt as u64);

            let needed_cap = decoded.capacity() as u64;
            let sbuf = match self.sample_buf.as_mut() {
                Some(buf) if buf.capacity() as u64 >= needed_cap => buf,
                _ => {
                    self.sample_buf = Some(SampleBuffer::<f32>::new(needed_cap, spec));
                    self.sample_buf.as_mut().unwrap()
                }
            };
            sbuf.copy_interleaved_ref(decoded);
            let raw = sbuf.samples();

            self.pending_out.clear();
            self.pending_offset = 0;
            adapt_interleaved_pcm(
                raw,
                self.source_channels,
                self.source_sample_rate,
                target_channels.max(1),
                target_sample_rate.max(1),
                &mut self.resample_frac_accum,
                &mut self.pending_out,
            );
            return Ok(true);
        }
    }
}

/// Adapts channel count and sample rate (drift-free fractional linear interpolation when rates
/// differ; zero-touch copy when source format already matches output device format).
fn adapt_interleaved_pcm(
    src: &[f32],
    src_ch: usize,
    src_rate: u32,
    dst_ch: usize,
    dst_rate: u32,
    frac_accum: &mut f64,
    dst: &mut Vec<f32>,
) {
    if src_ch == dst_ch && src_rate == dst_rate {
        dst.extend_from_slice(src);
        return;
    }

    let src_frames = src.len() / src_ch.max(1);
    if src_frames == 0 {
        return;
    }

    if src_rate == dst_rate {
        dst.reserve(src_frames * dst_ch);
        for f in 0..src_frames {
            let base = f * src_ch;
            for c in 0..dst_ch {
                let sample = if c < src_ch {
                    src[base + c]
                } else {
                    src[base]
                };
                dst.push(sample);
            }
        }
        return;
    }

    let ratio = src_rate as f64 / dst_rate as f64;
    let exact_dst_frames = (src_frames as f64) / ratio + *frac_accum;
    let dst_frames = exact_dst_frames.floor().max(1.0) as usize;
    *frac_accum = exact_dst_frames - dst_frames as f64;
    dst.reserve(dst_frames * dst_ch);

    for df in 0..dst_frames {
        let pos = df as f64 * ratio;
        let idx0 = (pos.floor() as usize).min(src_frames - 1);
        let idx1 = (idx0 + 1).min(src_frames - 1);
        let frac = (pos - idx0 as f64) as f32;

        for c in 0..dst_ch {
            let sc = if c < src_ch { c } else { 0 };
            let s0 = src[idx0 * src_ch + sc];
            let s1 = src[idx1 * src_ch + sc];
            dst.push(s0 + (s1 - s0) * frac);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::QueueTier;

    fn crc8_flac(data: &[u8]) -> u8 {
        let mut crc = 0u8;
        for &b in data {
            crc ^= b;
            for _ in 0..8 {
                crc = if (crc & 0x80) != 0 {
                    (crc << 1) ^ 0x07
                } else {
                    crc << 1
                };
            }
        }
        crc
    }

    fn crc16_flac(data: &[u8]) -> u16 {
        let mut crc = 0u16;
        for &b in data {
            crc ^= (b as u16) << 8;
            for _ in 0..8 {
                crc = if (crc & 0x8000) != 0 {
                    (crc << 1) ^ 0x8005
                } else {
                    crc << 1
                };
            }
        }
        crc
    }

    /// Builds a valid in-memory 24-bit stereo 96kHz FLAC stream (1 frame of 192 samples).
    fn build_test_flac_24bit_96khz() -> Vec<u8> {
        let block_size: u16 = 192;
        let sample_rate: u32 = 96_000;
        let channels: u8 = 2;
        let bits_per_sample: u8 = 24;
        let total_samples: u64 = block_size as u64;

        let mut out = Vec::new();
        // FLAC magic
        out.extend_from_slice(b"fLaC");
        // METADATA_BLOCK_HEADER: last=1, type=0 (STREAMINFO), length=34
        out.push(0x80);
        out.extend_from_slice(&[0x00, 0x00, 34]);
        // STREAMINFO (34 bytes)
        out.extend_from_slice(&block_size.to_be_bytes()); // min block size
        out.extend_from_slice(&block_size.to_be_bytes()); // max block size
        out.extend_from_slice(&[0, 0, 0]); // min frame size (unknown)
        out.extend_from_slice(&[0, 0, 0]); // max frame size (unknown)
        // 20 bits sample_rate | 3 bits (channels-1) | 5 bits (bps-1) | 36 bits total_samples
        let packed: u64 = ((sample_rate as u64) << 44)
            | (((channels - 1) as u64) << 41)
            | (((bits_per_sample - 1) as u64) << 36)
            | (total_samples & 0x0F_FFFF_FFFF);
        out.extend_from_slice(&packed.to_be_bytes());
        // 16 bytes MD5 (zero = unset)
        out.extend_from_slice(&[0u8; 16]);

        // FLAC FRAME
        let frame_start = out.len();
        // Sync code (14 bits: 0b11111111111110) + reserved (0) + blocking strategy (0=fixed)
        out.push(0xFF);
        out.push(0xF8);
        // Block size = 0b0001 (192 samples), Sample rate = 0b1011 (96 kHz)
        out.push(0x1B);
        // Channel assignment = 0b0001 (left/right stereo), Sample size = 0b110 (24-bit), reserved = 0
        out.push(0x1C);
        // Frame number = 0 (UTF-8 coded)
        out.push(0x00);
        // CRC-8 of frame header
        let hdr_crc = crc8_flac(&out[frame_start..]);
        out.push(hdr_crc);

        // Two CONSTANT subframes (each: 1-byte header 0x00 = pad 0, type 000000 CONSTANT, wasted 0 + 3-byte 24-bit sample)
        out.push(0x00);
        out.extend_from_slice(&[0x01, 0x00, 0x00]); // L constant sample
        out.push(0x00);
        out.extend_from_slice(&[0x01, 0x00, 0x00]); // R constant sample

        // CRC-16 of entire frame
        let frame_crc = crc16_flac(&out[frame_start..]);
        out.extend_from_slice(&frame_crc.to_be_bytes());
        out
    }

    fn dummy_track(id: &str) -> Track {
        Track {
            video_id: id.to_string(),
            title: "Test Tone".to_string(),
            artist: "BitChord".to_string(),
            artists: Vec::new(),
            album_id: None,
            album_name: None,
            duration_ms: Some(100),
            thumbnail_url: None,
            is_video: false,
            is_explicit: None,
            queue_tier: QueueTier::Context,
            queue_entry_id: None,
            playback_source: None,
        }
    }

    #[test]
    fn test_symphonia_decodes_flac_and_measures_hires_lossless_telemetry() {
        let flac = build_test_flac_24bit_96khz();
        let spec = AudioSourceSpec::Memory {
            bytes: flac,
            source_name: "local-test".to_string(),
            hint_extension: Some("flac".to_string()),
        };

        let mut deck = DecodedDeck::open(&spec, dummy_track("tone1"), None).unwrap();
        assert_eq!(deck.format_info.codec, "FLAC");
        assert_eq!(deck.format_info.sample_rate_hz, Some(96_000));
        assert_eq!(deck.format_info.bit_depth, Some(24));
        assert_eq!(deck.format_info.channels, Some(2));
        assert!(deck.format_info.is_lossless);
        assert!(deck.format_info.is_hi_res);

        let mut pcm = Vec::new();
        let n = deck.read_adapted_samples(&mut pcm, 256, 48_000, 2).unwrap();
        assert!(n > 0);
        assert_eq!(n % 2, 0);
    }
}
