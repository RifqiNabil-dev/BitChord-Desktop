use std::io::{Read, Seek, SeekFrom};

use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{
    CodecParameters, CodecRegistry, CodecType, Decoder, DecoderOptions, CODEC_TYPE_AAC,
    CODEC_TYPE_ALAC, CODEC_TYPE_FLAC, CODEC_TYPE_MP3, CODEC_TYPE_NULL, CODEC_TYPE_OPUS,
    CODEC_TYPE_PCM_ALAW, CODEC_TYPE_PCM_F32BE, CODEC_TYPE_PCM_F32LE, CODEC_TYPE_PCM_F64BE,
    CODEC_TYPE_PCM_F64LE, CODEC_TYPE_PCM_MULAW, CODEC_TYPE_PCM_S16BE, CODEC_TYPE_PCM_S16LE,
    CODEC_TYPE_PCM_S24BE, CODEC_TYPE_PCM_S24LE, CODEC_TYPE_PCM_S32BE, CODEC_TYPE_PCM_S32LE,
    CODEC_TYPE_PCM_U8, CODEC_TYPE_VORBIS,
};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::{Time, TimeBase};

use crate::audio::opus::{SymphoniaOpusDecoder, OPUS_SAMPLE_RATE_HZ};
use crate::audio::source::{open_media_source, AudioSourceSpec};

/// Builds a Symphonia `CodecRegistry` with all enabled built-in codecs plus our pure-Rust Opus decoder.
pub fn build_codec_registry() -> CodecRegistry {
    let mut registry = CodecRegistry::new();
    symphonia::default::register_enabled_codecs(&mut registry);
    registry.register_all::<SymphoniaOpusDecoder>();
    registry
}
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
        CODEC_TYPE_OPUS => ("Opus", false),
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
    let sample_rate_hz = if params.codec == CODEC_TYPE_OPUS {
        Some(OPUS_SAMPLE_RATE_HZ)
    } else {
        params.sample_rate
    };
    let bit_depth = if is_lossless {
        params
            .bits_per_sample
            .or(params.bits_per_coded_sample)
            .and_then(|b| u8::try_from(b).ok())
            .filter(|&b| b > 0)
    } else {
        None
    };
    let channels = params
        .channels
        .map(|c| c.count() as u8)
        .filter(|&c| c > 0);

    let duration_secs = match (params.n_frames, params.time_base, sample_rate_hz) {
        (Some(frames), Some(tb), _) if frames > 0 => {
            let t = tb.calc_time(frames);
            Some(t.seconds as f64 + t.frac)
        }
        (Some(frames), None, Some(sr)) if frames > 0 && sr > 0 => Some(frames as f64 / sr as f64),
        _ => None,
    };

    let bitrate_kbps = match (byte_len, duration_secs) {
        (Some(bytes), Some(dur)) if dur > 0.1 => {
            Some(((bytes as f64 * 8.0) / dur / 1000.0).round() as u32)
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

/// Pure-Rust RIFF/WAVE PCM/IEEE-Float reader so `.wav` files (local, SMB, WebDAV) decode
/// natively with exact lossless/Hi-Res telemetry and accurate seeking.
struct WavDeckReader {
    source: Box<dyn MediaSource>,
    data_offset: u64,
    data_len: u64,
    bytes_read: u64,
    audio_format: u16,
    bits_per_sample: u16,
    channels: usize,
    sample_rate: u32,
    block_align: usize,
    raw_buf: Vec<u8>,
    f32_buf: Vec<f32>,
}

impl WavDeckReader {
    fn open(mut source: Box<dyn MediaSource>, source_name: &str) -> CoreResult<(Self, AudioFormatInfo)> {
        let mut header = [0u8; 12];
        source
            .read_exact(&mut header)
            .map_err(|e| CoreError::AudioDecode(format!("Failed to read WAV header: {e}")))?;
        if &header[0..4] != b"RIFF" || &header[8..12] != b"WAVE" {
            return Err(CoreError::AudioDecode(
                "Invalid RIFF/WAVE header".to_string(),
            ));
        }

        let mut audio_format: Option<u16> = None;
        let mut channels: Option<u16> = None;
        let mut sample_rate: Option<u32> = None;
        let mut bits_per_sample: Option<u16> = None;
        let mut block_align: Option<u16> = None;
        let mut data_offset: Option<u64> = None;
        let mut data_len: Option<u64> = None;

        let mut chunk_hdr = [0u8; 8];
        while source.read_exact(&mut chunk_hdr).is_ok() {
            let id = &chunk_hdr[0..4];
            let len = u32::from_le_bytes([chunk_hdr[4], chunk_hdr[5], chunk_hdr[6], chunk_hdr[7]]) as u64;
            if id == b"fmt " && len >= 16 {
                let mut fmt_buf = vec![0u8; (len as usize).min(64)];
                source.read_exact(&mut fmt_buf).map_err(|e| {
                    CoreError::AudioDecode(format!("Failed to read WAV fmt chunk: {e}"))
                })?;
                if len > fmt_buf.len() as u64 {
                    let _ = source.seek(SeekFrom::Current((len - fmt_buf.len() as u64) as i64));
                }
                let mut fmt_code = u16::from_le_bytes([fmt_buf[0], fmt_buf[1]]);
                let ch = u16::from_le_bytes([fmt_buf[2], fmt_buf[3]]);
                let sr = u32::from_le_bytes([fmt_buf[4], fmt_buf[5], fmt_buf[6], fmt_buf[7]]);
                let ba = u16::from_le_bytes([fmt_buf[12], fmt_buf[13]]);
                let bps = u16::from_le_bytes([fmt_buf[14], fmt_buf[15]]);
                // WAVE_FORMAT_EXTENSIBLE (0xFFFE): check SubFormat GUID first two bytes.
                if fmt_code == 0xFFFE && fmt_buf.len() >= 26 {
                    fmt_code = u16::from_le_bytes([fmt_buf[24], fmt_buf[25]]);
                }
                audio_format = Some(fmt_code);
                channels = Some(ch);
                sample_rate = Some(sr);
                block_align = Some(ba);
                bits_per_sample = Some(bps);
                if len % 2 == 1 {
                    let _ = source.seek(SeekFrom::Current(1));
                }
            } else if id == b"data" {
                let pos = source.stream_position().unwrap_or(44);
                data_offset = Some(pos);
                data_len = Some(len);
                break;
            } else {
                let skip = len + (len & 1);
                if source.seek(SeekFrom::Current(skip as i64)).is_err() {
                    break;
                }
            }
        }

        let fmt_code = audio_format.ok_or_else(|| {
            CoreError::AudioDecode("WAV file missing fmt chunk".to_string())
        })?;
        if fmt_code != 1 && fmt_code != 3 {
            return Err(CoreError::AudioDecode(format!(
                "Unsupported WAV audio format code: {fmt_code}"
            )));
        }
        let ch = channels.filter(|&c| c > 0).ok_or_else(|| {
            CoreError::AudioDecode("WAV file has zero channels".to_string())
        })?;
        let sr = sample_rate.filter(|&r| r > 0).ok_or_else(|| {
            CoreError::AudioDecode("WAV file has zero sample rate".to_string())
        })?;
        let bps = bits_per_sample.filter(|&b| matches!(b, 8 | 16 | 24 | 32)).ok_or_else(|| {
            CoreError::AudioDecode("Unsupported WAV bit depth".to_string())
        })?;
        let ba = block_align
            .filter(|&b| b > 0)
            .unwrap_or(ch * (bps / 8)) as usize;
        let d_off = data_offset.ok_or_else(|| {
            CoreError::AudioDecode("WAV file missing data chunk".to_string())
        })?;
        let d_len = data_len.unwrap_or(0);

        let bitrate_kbps = Some((sr as u64 * ch as u64 * bps as u64 / 1000) as u32);
        let bit_depth = u8::try_from(bps).ok();
        let is_hi_res = bps > 16 || sr > 48_000;
        let format_info = AudioFormatInfo {
            codec: "WAV".to_string(),
            sample_rate_hz: Some(sr),
            bit_depth,
            bitrate_kbps,
            channels: u8::try_from(ch).ok(),
            source_name: source_name.to_string(),
            is_lossless: true,
            is_hi_res,
        };

        let reader = Self {
            source,
            data_offset: d_off,
            data_len: d_len,
            bytes_read: 0,
            audio_format: fmt_code,
            bits_per_sample: bps,
            channels: ch as usize,
            sample_rate: sr,
            block_align: ba,
            raw_buf: Vec::new(),
            f32_buf: Vec::new(),
        };
        Ok((reader, format_info))
    }

    fn total_frames(&self) -> Option<u64> {
        if self.block_align == 0 || self.data_len == 0 {
            return None;
        }
        Some(self.data_len / self.block_align as u64)
    }

    fn seek_ms(&mut self, position_ms: u64) -> CoreResult<u64> {
        let target_frame = (position_ms * self.sample_rate as u64) / 1000;
        let byte_offset = (target_frame * self.block_align as u64).min(self.data_len);
        let aligned = byte_offset - (byte_offset % self.block_align as u64);
        self.source
            .seek(SeekFrom::Start(self.data_offset + aligned))
            .map_err(|e| CoreError::AudioDecode(format!("WAV seek failed: {e}")))?;
        self.bytes_read = aligned;
        let actual_frame = aligned / self.block_align as u64;
        Ok((actual_frame * 1000) / self.sample_rate as u64)
    }

    fn read_next_chunk(&mut self, max_frames: usize) -> CoreResult<usize> {
        let remaining = self.data_len.saturating_sub(self.bytes_read);
        if remaining == 0 {
            return Ok(0);
        }
        let want_bytes = ((max_frames * self.block_align) as u64).min(remaining) as usize;
        let aligned_bytes = want_bytes - (want_bytes % self.block_align);
        if aligned_bytes == 0 {
            return Ok(0);
        }
        self.raw_buf.resize(aligned_bytes, 0);
        let mut filled = 0;
        while filled < aligned_bytes {
            match self.source.read(&mut self.raw_buf[filled..aligned_bytes]) {
                Ok(0) => break,
                Ok(n) => filled += n,
                Err(e) => {
                    return Err(CoreError::AudioDecode(format!("WAV read error: {e}")));
                }
            }
        }
        let complete_bytes = filled - (filled % self.block_align);
        if complete_bytes == 0 {
            return Ok(0);
        }
        self.bytes_read += complete_bytes as u64;
        let frames = complete_bytes / self.block_align;
        self.f32_buf.clear();
        self.f32_buf.reserve(frames * self.channels);

        let raw = &self.raw_buf[..complete_bytes];
        match (self.audio_format, self.bits_per_sample) {
            (1, 8) => {
                for &b in raw {
                    self.f32_buf.push((b as f32 - 128.0) / 128.0);
                }
            }
            (1, 16) => {
                for c in raw.chunks_exact(2) {
                    let s = i16::from_le_bytes([c[0], c[1]]);
                    self.f32_buf.push(s as f32 / 32768.0);
                }
            }
            (1, 24) => {
                for c in raw.chunks_exact(3) {
                    let sign = if (c[2] & 0x80) != 0 { 0xFF } else { 0x00 };
                    let s = i32::from_le_bytes([c[0], c[1], c[2], sign]);
                    self.f32_buf.push(s as f32 / 8_388_608.0);
                }
            }
            (1, 32) => {
                for c in raw.chunks_exact(4) {
                    let s = i32::from_le_bytes([c[0], c[1], c[2], c[3]]);
                    self.f32_buf.push((s as f64 / 2_147_483_648.0) as f32);
                }
            }
            (3, 32) => {
                for c in raw.chunks_exact(4) {
                    self.f32_buf.push(f32::from_le_bytes([c[0], c[1], c[2], c[3]]));
                }
            }
            _ => return Ok(0),
        }
        Ok(frames)
    }
}

enum DeckBackend {
    Symphonia {
        format_reader: Box<dyn FormatReader>,
        decoder: Box<dyn Decoder>,
        track_id: u32,
        time_base: Option<TimeBase>,
        sample_buf: Option<SampleBuffer<f32>>,
    },
    Wav(WavDeckReader),
}

/// One Symphonia (or native WAV) decoder deck (either Active Deck or Standby Pre-buffer Deck).
pub struct DecodedDeck {
    pub track: Track,
    pub format_info: AudioFormatInfo,
    pub loudness_db: Option<f32>,
    backend: DeckBackend,
    source_sample_rate: u32,
    source_channels: usize,
    opus_pre_skip_frames: u64,
    total_frames: Option<u64>,
    decoded_frames: u64,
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
        if spec
            .hint_extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("wav"))
        {
            let (wav, format_info) = WavDeckReader::open(media_source, spec.source_name())?;
            let source_sample_rate = wav.sample_rate;
            let source_channels = wav.channels;
            let total_frames = wav.total_frames();
            return Ok(Self {
                track,
                format_info,
                loudness_db: spec.loudness_db(),
                backend: DeckBackend::Wav(wav),
                source_sample_rate,
                source_channels,
                opus_pre_skip_frames: 0,
                total_frames,
                decoded_frames: 0,
                pending_out: Vec::new(),
                pending_offset: 0,
                resample_frac_accum: 0.0,
                eof: false,
            });
        }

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
        let decoder = build_codec_registry()
            .make(&codec_params, &DecoderOptions::default())
            .map_err(|e| {
                CoreError::AudioDecode(format!("Failed to initialize audio decoder: {e}"))
            })?;

        let resolved_params = decoder.codec_params().clone();
        let format_info = measure_audio_format(
            &resolved_params,
            spec.source_name(),
            byte_len,
            spec.claimed_bitrate_kbps(),
        );
        let time_base = resolved_params.time_base;
        let source_sample_rate = resolved_params.sample_rate.unwrap_or(48_000);
        let source_channels = resolved_params
            .channels
            .map(|c| c.count())
            .unwrap_or(2)
            .max(1);
        let opus_pre_skip_frames = if resolved_params.codec == CODEC_TYPE_OPUS {
            resolved_params.delay.unwrap_or(0) as u64
        } else {
            0
        };
        let total_frames = match (resolved_params.n_frames, time_base) {
            (Some(n), Some(tb)) if n > 0 && source_sample_rate > 0 => {
                let effective_n = if opus_pre_skip_frames > 0
                    && tb == TimeBase::new(1, OPUS_SAMPLE_RATE_HZ)
                {
                    n.saturating_sub(opus_pre_skip_frames)
                } else {
                    n
                };
                let t = tb.calc_time(effective_n);
                let secs = t.seconds as f64 + t.frac;
                Some((secs * source_sample_rate as f64).round() as u64)
            }
            (Some(n), None) if opus_pre_skip_frames > 0 => {
                Some(n.saturating_sub(opus_pre_skip_frames))
            }
            (n, _) => n,
        };

        Ok(Self {
            track,
            format_info,
            loudness_db: spec.loudness_db(),
            backend: DeckBackend::Symphonia {
                format_reader,
                decoder,
                track_id,
                time_base,
                sample_buf: None,
            },
            source_sample_rate,
            source_channels,
            opus_pre_skip_frames,
            total_frames,
            decoded_frames: 0,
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
        let actual_ms = match &mut self.backend {
            DeckBackend::Wav(wav) => wav.seek_ms(position_ms)?,
            DeckBackend::Symphonia {
                format_reader,
                decoder,
                track_id,
                time_base,
                ..
            } => {
                let secs = position_ms / 1000;
                let frac = (position_ms % 1000) as f64 / 1000.0;
                let seeked = format_reader
                    .seek(
                        SeekMode::Accurate,
                        SeekTo::Time {
                            time: Time::new(secs, frac),
                            track_id: Some(*track_id),
                        },
                    )
                    .map_err(|e| CoreError::AudioDecode(format!("Seek failed: {e}")))?;

                decoder.reset();
                if let Some(tb) = *time_base {
                    let effective_ts = if self.opus_pre_skip_frames > 0
                        && tb == TimeBase::new(1, OPUS_SAMPLE_RATE_HZ)
                    {
                        seeked.actual_ts.saturating_sub(self.opus_pre_skip_frames)
                    } else {
                        seeked.actual_ts
                    };
                    let t = tb.calc_time(effective_ts);
                    ((t.seconds as f64 + t.frac) * 1000.0).round() as u64
                } else if self.source_sample_rate > 0 {
                    let effective_ts = seeked.actual_ts.saturating_sub(self.opus_pre_skip_frames);
                    (effective_ts * 1000) / self.source_sample_rate as u64
                } else {
                    position_ms
                }
            }
        };

        self.pending_out.clear();
        self.pending_offset = 0;
        self.resample_frac_accum = 0.0;
        self.eof = false;
        self.decoded_frames = (actual_ms * self.source_sample_rate as u64) / 1000;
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
        match &mut self.backend {
            DeckBackend::Wav(wav) => {
                let frames = wav.read_next_chunk(1024)?;
                if frames == 0 {
                    return Ok(false);
                }
                self.decoded_frames = self.decoded_frames.saturating_add(frames as u64);
                self.pending_out.clear();
                self.pending_offset = 0;
                adapt_interleaved_pcm(
                    &wav.f32_buf,
                    self.source_channels,
                    self.source_sample_rate,
                    target_channels.max(1),
                    target_sample_rate.max(1),
                    &mut self.resample_frac_accum,
                    &mut self.pending_out,
                );
                Ok(true)
            }
            DeckBackend::Symphonia {
                format_reader,
                decoder,
                track_id,
                sample_buf,
                ..
            } => loop {
                let packet = match format_reader.next_packet() {
                    Ok(pkt) => pkt,
                    Err(SymphoniaError::IoError(err))
                        if err.kind() == std::io::ErrorKind::UnexpectedEof =>
                    {
                        return Ok(false);
                    }
                    Err(SymphoniaError::ResetRequired) => {
                        decoder.reset();
                        continue;
                    }
                    Err(e) => {
                        return Err(CoreError::AudioDecode(format!("Packet read error: {e}")));
                    }
                };

                if packet.track_id() != *track_id {
                    continue;
                }

                let decoded = match decoder.decode(&packet) {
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
                let sbuf = match sample_buf.as_mut() {
                    Some(buf) if buf.capacity() as u64 >= needed_cap => buf,
                    _ => {
                        *sample_buf = Some(SampleBuffer::<f32>::new(needed_cap, spec));
                        sample_buf.as_mut().unwrap()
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
            },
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

    fn ebml_vint_size(len: usize) -> Vec<u8> {
        if len < 0x7F {
            vec![(len as u8) | 0x80]
        } else if len < 0x3FFF {
            vec![((len >> 8) as u8) | 0x40, (len & 0xFF) as u8]
        } else {
            panic!("test helper only supports elements < 16383 bytes");
        }
    }

    fn ebml_elem(id: &[u8], payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(id.len() + 2 + payload.len());
        out.extend_from_slice(id);
        out.extend_from_slice(&ebml_vint_size(payload.len()));
        out.extend_from_slice(payload);
        out
    }

    /// Real 20 ms CELT fullband stereo Opus packet (TOC 0xFC, 208 bytes) encoded by ffmpeg/libopus.
    #[rustfmt::skip]
    const REAL_LIBOPUS_CELT_FB_STEREO_PACKET: &[u8] = &[
        0xfc, 0xb0, 0x1f, 0xc9, 0xaa, 0x9e, 0xf0, 0xb8, 0xa4, 0x94, 0xd9, 0xa1,
        0xd8, 0x75, 0xa1, 0x9e, 0x2d, 0xb4, 0x71, 0x72, 0x76, 0xdd, 0xdb, 0x3e,
        0xd6, 0x6d, 0x65, 0x19, 0x38, 0xd1, 0x8f, 0xab, 0xa9, 0x37, 0x04, 0xe7,
        0x52, 0x3e, 0x75, 0xcf, 0xca, 0x8f, 0x97, 0x7f, 0x4b, 0xb4, 0xa7, 0xd4,
        0xcc, 0x8b, 0xe9, 0x02, 0xc4, 0xea, 0x29, 0xbf, 0x35, 0x24, 0x1a, 0x3f,
        0x76, 0xac, 0xb2, 0xc9, 0x57, 0xa3, 0x57, 0x6c, 0xf7, 0x12, 0x61, 0xf2,
        0x3e, 0x75, 0xa8, 0x74, 0xb3, 0x9a, 0x60, 0x83, 0x22, 0x49, 0xe0, 0x45,
        0x2c, 0x0f, 0x4b, 0xe1, 0xc4, 0xdc, 0xfd, 0x2f, 0x6e, 0x26, 0xfa, 0x1c,
        0x00, 0x4e, 0xca, 0x2d, 0xfc, 0x54, 0x88, 0x4f, 0xf0, 0x77, 0xe7, 0xac,
        0x5f, 0xb7, 0xa4, 0x67, 0x94, 0x34, 0xb6, 0xa6, 0x6c, 0x99, 0x68, 0xa6,
        0xd0, 0x94, 0x19, 0x5a, 0xa1, 0xc4, 0xab, 0x9f, 0x02, 0xcf, 0x1c, 0xf7,
        0x1e, 0x67, 0x96, 0x4e, 0x43, 0x1b, 0x14, 0x11, 0xb7, 0x17, 0xbd, 0x9a,
        0x77, 0x19, 0x8f, 0x17, 0x26, 0x37, 0x68, 0xe8, 0xe3, 0xd2, 0xf7, 0x3d,
        0x59, 0xda, 0x31, 0xc2, 0x96, 0x10, 0x5d, 0xeb, 0x55, 0xe5, 0x1c, 0x45,
        0xf9, 0x85, 0xa8, 0x49, 0x1a, 0xe2, 0x41, 0x31, 0xab, 0x20, 0x3e, 0x18,
        0xfd, 0x34, 0x00, 0x81, 0x91, 0xa5, 0x27, 0xaf, 0xf8, 0x07, 0x54, 0xbc,
        0x9d, 0xc0, 0x17, 0x66, 0x6f, 0x78, 0x43, 0xee,
    ];

    /// Builds a valid WebM/Matroska container containing 25 real 20 ms stereo 48 kHz libopus packets
    /// (500 ms total duration, ~83 kbps).
    fn build_test_webm_opus_48khz() -> Vec<u8> {
        let frame_count = 25usize; // 25 * 20 ms = 500 ms

        // EBML Header (0x1A45DFA3)
        let mut ebml_body = Vec::new();
        ebml_body.extend_from_slice(&ebml_elem(&[0x42, 0x86], &[1])); // EBMLVersion = 1
        ebml_body.extend_from_slice(&ebml_elem(&[0x42, 0xF7], &[1])); // EBMLReadVersion = 1
        ebml_body.extend_from_slice(&ebml_elem(&[0x42, 0xF2], &[4])); // EBMLMaxIDLength = 4
        ebml_body.extend_from_slice(&ebml_elem(&[0x42, 0xF3], &[8])); // EBMLMaxSizeLength = 8
        ebml_body.extend_from_slice(&ebml_elem(&[0x42, 0x82], b"webm")); // DocType = "webm"
        ebml_body.extend_from_slice(&ebml_elem(&[0x42, 0x87], &[4])); // DocTypeVersion = 4
        ebml_body.extend_from_slice(&ebml_elem(&[0x42, 0x85], &[2])); // DocTypeReadVersion = 2
        let ebml_header = ebml_elem(&[0x1A, 0x45, 0xDF, 0xA3], &ebml_body);

        // Segment Info (0x1549A966): TimestampScale = 1_000_000 ns (1 ms), Duration = 500.0 ms
        let mut info_body = Vec::new();
        info_body.extend_from_slice(&ebml_elem(&[0x2A, 0xD7, 0xB1], &1_000_000u32.to_be_bytes()));
        info_body.extend_from_slice(&ebml_elem(&[0x44, 0x89], &500.0f32.to_be_bytes()));
        let info = ebml_elem(&[0x15, 0x49, 0xA9, 0x66], &info_body);

        // OpusHead (19 bytes): version=1, channels=2, pre_skip=0, input_sr=48000, gain=0, mapping=0
        let mut opus_head = Vec::with_capacity(19);
        opus_head.extend_from_slice(b"OpusHead");
        opus_head.push(1); // version
        opus_head.push(2); // stereo
        opus_head.extend_from_slice(&0u16.to_le_bytes()); // pre-skip
        opus_head.extend_from_slice(&48_000u32.to_le_bytes()); // original sample rate
        opus_head.extend_from_slice(&0i16.to_le_bytes()); // output gain
        opus_head.push(0); // channel mapping family

        // Audio settings (0xE1): SamplingFrequency = 48000.0, Channels = 2
        let mut audio_body = Vec::new();
        audio_body.extend_from_slice(&ebml_elem(&[0xB5], &48_000.0f32.to_be_bytes()));
        audio_body.extend_from_slice(&ebml_elem(&[0x9F], &[2]));
        let audio = ebml_elem(&[0xE1], &audio_body);

        // TrackEntry (0xAE)
        let mut track_body = Vec::new();
        track_body.extend_from_slice(&ebml_elem(&[0xD7], &[1])); // TrackNumber = 1
        track_body.extend_from_slice(&ebml_elem(&[0x73, 0xC5], &[1])); // TrackUID = 1
        track_body.extend_from_slice(&ebml_elem(&[0x83], &[2])); // TrackType = 2 (Audio)
        track_body.extend_from_slice(&ebml_elem(&[0x86], b"A_OPUS")); // CodecID
        track_body.extend_from_slice(&ebml_elem(&[0x63, 0xA2], &opus_head)); // CodecPrivate
        track_body.extend_from_slice(&audio);
        let tracks = ebml_elem(&[0x16, 0x54, 0xAE, 0x6B], &ebml_elem(&[0xAE], &track_body));

        // Cluster (0x1F43B675) with Timestamp = 0 and SimpleBlocks (0xA3)
        let mut cluster_body = Vec::new();
        cluster_body.extend_from_slice(&ebml_elem(&[0xE7], &[0])); // Timestamp = 0
        for idx in 0..frame_count {
            let rel_ts = (idx * 20) as i16;
            let mut sb = Vec::with_capacity(4 + REAL_LIBOPUS_CELT_FB_STEREO_PACKET.len());
            sb.push(0x81);
            sb.extend_from_slice(&rel_ts.to_be_bytes());
            sb.push(0x80);
            sb.extend_from_slice(REAL_LIBOPUS_CELT_FB_STEREO_PACKET);
            cluster_body.extend_from_slice(&ebml_elem(&[0xA3], &sb));
        }
        let cluster = ebml_elem(&[0x1F, 0x43, 0xB6, 0x75], &cluster_body);

        let mut seg_body = Vec::new();
        seg_body.extend_from_slice(&info);
        seg_body.extend_from_slice(&tracks);
        seg_body.extend_from_slice(&cluster);
        let segment = ebml_elem(&[0x18, 0x53, 0x80, 0x67], &seg_body);

        let mut webm = Vec::with_capacity(ebml_header.len() + segment.len());
        webm.extend_from_slice(&ebml_header);
        webm.extend_from_slice(&segment);
        webm
    }

    #[test]
    fn test_symphonia_demuxes_webm_and_decodes_opus_48khz() {
        let webm = build_test_webm_opus_48khz();
        let spec = AudioSourceSpec::Memory {
            bytes: webm,
            source_name: "YouTube Music (Opus 48kHz · IOS)".to_string(),
            hint_extension: Some("webm".to_string()),
        };

        let mut deck = DecodedDeck::open(&spec, dummy_track("opus1"), None).unwrap();
        assert_eq!(deck.format_info.codec, "Opus");
        assert_eq!(deck.format_info.sample_rate_hz, Some(48_000));
        assert_eq!(deck.format_info.bit_depth, None);
        assert_eq!(deck.format_info.channels, Some(2));
        assert!(!deck.format_info.is_lossless);
        assert!(!deck.format_info.is_hi_res);
        assert_eq!(deck.format_info.badge_label(), "Opus • 48 kHz");
        assert_eq!(deck.duration_ms(), Some(500));

        // Verify bitrate uses MKV time_base (not raw n_frames / 48000 which inflated by 48x)
        let kbps = deck.format_info.bitrate_kbps.expect("measured bitrate");
        assert!(
            (60..=260).contains(&kbps),
            "expected realistic Opus bitrate in 60..=260 kbps, got {kbps} kbps"
        );

        let mut pcm = Vec::new();
        let mut all_pcm = Vec::new();
        loop {
            let n = deck.read_adapted_samples(&mut pcm, 1024, 48_000, 2).unwrap();
            if n == 0 {
                break;
            }
            all_pcm.extend_from_slice(&pcm);
        }
        assert_eq!(all_pcm.len(), 25 * 960 * 2);

        let max_abs = all_pcm.iter().fold(0.0f32, |m, &s| m.max(s.abs()));
        assert!(all_pcm.iter().all(|s| s.is_finite()));
        assert!(max_abs > 0.01 && max_abs <= 1.0, "unexpected Opus PCM peak: {max_abs}");
    }
}
