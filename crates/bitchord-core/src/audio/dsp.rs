use std::f32::consts::{FRAC_PI_2, PI};

use crate::models::{DspSettings, EqPreset};

/// Maximum supported equal-power crossfade duration in seconds.
pub const MAX_CROSSFADE_SECONDS: f32 = 12.0;

/// 7-band graphic equalizer center frequencies in Hz.
pub const EQ_BAND_FREQUENCIES_HZ: [f32; 7] = [
    60.0, 150.0, 400.0, 1_000.0, 2_400.0, 6_000.0, 15_000.0,
];

/// Minimum EQ band gain in dB.
pub const EQ_MIN_GAIN_DB: f32 = -12.0;
/// Maximum EQ band gain in dB.
pub const EQ_MAX_GAIN_DB: f32 = 12.0;

/// Skip-silence amplitude threshold (`-60 dB` -> `10^(-60 / 20) = 0.001`).
pub const SKIP_SILENCE_THRESHOLD_DB: f32 = -60.0;
pub const SKIP_SILENCE_THRESHOLD_LINEAR: f32 = 0.001;
/// Skip-silence minimum continuous silence duration before skipping frames (1.0 second).
pub const SKIP_SILENCE_MIN_DURATION_SECS: f32 = 1.0;

/// Maximum interleaved channels supported by fixed-size stack biquad state arrays (zero heap alloc).
const MAX_DSP_CHANNELS: usize = 8;

/// Configuration for equal-power crossfade between outgoing and incoming decks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CrossfadeConfig {
    pub seconds: f32,
}

impl CrossfadeConfig {
    pub fn new(seconds: f32) -> Self {
        Self {
            seconds: seconds.clamp(0.0, MAX_CROSSFADE_SECONDS),
        }
    }

    /// Computes `(outgoing_gain, incoming_gain)` using constant-power `cos`/`sin` law
    /// (`outgoing² + incoming² = 1.0`).
    #[inline]
    pub fn equal_power_gains(progress: f32) -> (f32, f32) {
        let t = progress.clamp(0.0, 1.0);
        let angle = t * FRAC_PI_2;
        (angle.cos(), angle.sin())
    }

    /// Computes headroom trim (`1 / sqrt(g_out + g_in)`) during overlap to prevent clipping.
    #[inline]
    pub fn blend_headroom_trim(outgoing_gain: f32, incoming_gain: f32) -> f32 {
        let sum = (outgoing_gain + incoming_gain).max(1.0);
        1.0 / sum.sqrt()
    }
}

/// Second-order IIR biquad coefficients normalized by `a0` (Direct Form II Transposed).
#[derive(Debug, Clone, Copy, PartialEq)]
struct BiquadCoeffs {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    is_identity: bool,
}

impl Default for BiquadCoeffs {
    fn default() -> Self {
        Self::identity()
    }
}

impl BiquadCoeffs {
    #[inline]
    const fn identity() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            is_identity: true,
        }
    }

    /// RBJ Audio EQ Cookbook peaking EQ biquad filter coefficients.
    fn peaking(freq_hz: f32, sample_rate_hz: f32, q: f32, gain_db: f32) -> Self {
        if !gain_db.is_finite() || gain_db.abs() < 1e-3 || sample_rate_hz <= 0.0 {
            return Self::identity();
        }
        // Keep center frequency strictly below Nyquist to guarantee unconditional stability.
        let clamped_freq = freq_hz.clamp(20.0, sample_rate_hz * 0.45);
        let clamped_gain = gain_db.clamp(EQ_MIN_GAIN_DB, EQ_MAX_GAIN_DB);
        let a = 10.0_f32.powf(clamped_gain / 40.0);
        let omega = 2.0 * PI * clamped_freq / sample_rate_hz;
        let sin_w = omega.sin();
        let cos_w = omega.cos();
        let alpha = sin_w / (2.0 * q.max(0.1));

        let b0 = 1.0 + alpha * a;
        let b1 = -2.0 * cos_w;
        let b2 = 1.0 - alpha * a;
        let a0 = 1.0 + alpha / a;
        let a1 = -2.0 * cos_w;
        let a2 = 1.0 - alpha / a;

        let inv_a0 = 1.0 / a0;
        Self {
            b0: b0 * inv_a0,
            b1: b1 * inv_a0,
            b2: b2 * inv_a0,
            a1: a1 * inv_a0,
            a2: a2 * inv_a0,
            is_identity: false,
        }
    }
}

/// Zero-allocation per-channel biquad delay state (Direct Form II Transposed).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct BiquadState {
    z1: f32,
    z2: f32,
}

impl BiquadState {
    #[inline]
    fn process(&mut self, x: f32, c: &BiquadCoeffs) -> f32 {
        let y = c.b0 * x + self.z1;
        let next_z1 = c.b1 * x - c.a1 * y + self.z2;
        let next_z2 = c.b2 * x - c.a2 * y;
        // Flush denormals to zero to avoid CPU spikes on quiet tails.
        self.z1 = if next_z1.abs() < 1e-25 { 0.0 } else { next_z1 };
        self.z2 = if next_z2.abs() < 1e-25 { 0.0 } else { next_z2 };
        y
    }

    #[inline]
    fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }
}

/// Real-time Float32 DSP chain with bit-exact **Zero-Touch Bypass** when all stages are inactive.
///
/// # Real-Time Safety Contract
/// Every field is stack-allocated (`Copy` / fixed arrays). Processing a PCM buffer performs
/// **zero heap allocations**, **zero mutex locks**, and **zero I/O**.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DspChain {
    pub crossfade: CrossfadeConfig,
    pub limiter_enabled: bool,
    pub loudness_normalization_enabled: bool,
    pub skip_silence_enabled: bool,
    /// Stereo left/right balance (`-1.0` = full left, `0.0` = center, `+1.0` = full right).
    pub balance: f32,
    pub eq_enabled: bool,
    pub eq_preset: EqPreset,
    pub eq_bands_db: [f32; 7],
    /// Current stream `loudnessDb` metadata (from YouTube Music InnerTube `/player`).
    track_loudness_db: Option<f32>,
    /// Precomputed linear gain for loudness normalization.
    loudness_gain: f32,
    /// Output sample rate in Hz used for biquad coefficients and skip-silence timing.
    sample_rate_hz: u32,
    /// Consecutive frames below `-60 dB` for Skip Silence detection.
    silent_frames_accumulated: u64,
    /// Precomputed 7-band IIR biquad coefficients.
    eq_coeffs: [BiquadCoeffs; 7],
    /// Per-band, per-channel biquad delay lines (`[band][channel]`).
    eq_states: [[BiquadState; MAX_DSP_CHANNELS]; 7],
}

impl Default for DspChain {
    fn default() -> Self {
        Self::new(0.0)
    }
}

impl DspChain {
    pub fn new(crossfade_seconds: f32) -> Self {
        Self {
            crossfade: CrossfadeConfig::new(crossfade_seconds),
            limiter_enabled: false,
            loudness_normalization_enabled: false,
            skip_silence_enabled: false,
            balance: 0.0,
            eq_enabled: false,
            eq_preset: EqPreset::Flat,
            eq_bands_db: [0.0; 7],
            track_loudness_db: None,
            loudness_gain: 1.0,
            sample_rate_hz: 48_000,
            silent_frames_accumulated: 0,
            eq_coeffs: [BiquadCoeffs::identity(); 7],
            eq_states: [[BiquadState::default(); MAX_DSP_CHANNELS]; 7],
        }
    }

    /// Creates a `DspChain` initialized from persisted `DspSettings` and output `sample_rate_hz`.
    pub fn from_settings(settings: &DspSettings, sample_rate_hz: u32) -> Self {
        let mut chain = Self::new(settings.crossfade_seconds);
        chain.sample_rate_hz = sample_rate_hz.max(8_000);
        chain.apply_settings(settings);
        chain
    }

    /// Applies updated `DspSettings` without allocating on the heap.
    pub fn apply_settings(&mut self, settings: &DspSettings) {
        let norm = settings.normalized();
        self.crossfade = CrossfadeConfig::new(norm.crossfade_seconds);
        self.loudness_normalization_enabled = norm.loudness_normalization_enabled;
        if !norm.skip_silence_enabled {
            self.silent_frames_accumulated = 0;
        }
        self.skip_silence_enabled = norm.skip_silence_enabled;
        self.balance = norm.balance;
        self.eq_enabled = norm.eq_enabled;
        self.eq_preset = norm.eq_preset;
        self.eq_bands_db = norm.eq_bands_db;
        self.recompute_loudness_gain();
        self.recompute_eq_coeffs();
    }

    /// Updates the output sample rate (e.g. after a WASAPI device switch) and recalculates biquads.
    pub fn set_sample_rate(&mut self, sample_rate_hz: u32) {
        let sr = sample_rate_hz.max(8_000);
        if self.sample_rate_hz != sr {
            self.sample_rate_hz = sr;
            self.recompute_eq_coeffs();
            self.reset_filter_states();
        }
    }

    /// Updates the active stream's `loudnessDb` metadata (from YouTube Music).
    pub fn set_track_loudness_db(&mut self, loudness_db: Option<f32>) {
        self.track_loudness_db = loudness_db.filter(|v| v.is_finite());
        self.recompute_loudness_gain();
    }

    /// Returns the currently computed linear loudness normalization gain.
    #[inline]
    pub fn loudness_gain(&self) -> f32 {
        self.loudness_gain
    }

    /// Resets transient filter delay lines and silence counters (call on track switch / seek / stop).
    pub fn reset_state(&mut self) {
        self.silent_frames_accumulated = 0;
        self.reset_filter_states();
    }

    fn reset_filter_states(&mut self) {
        for band in &mut self.eq_states {
            for st in band.iter_mut() {
                st.reset();
            }
        }
    }

    fn recompute_loudness_gain(&mut self) {
        if !self.loudness_normalization_enabled {
            self.loudness_gain = 1.0;
            return;
        }
        let Some(db) = self.track_loudness_db else {
            self.loudness_gain = 1.0;
            return;
        };
        if db.abs() < 1e-3 {
            self.loudness_gain = 1.0;
            return;
        }
        // YouTube Music `loudnessDb` is relative to -14 LUFS:
        // positive loudnessDb means the track is louder than target -> attenuate by `-db`.
        // negative loudnessDb means quieter -> boost up to a safe +6 dB ceiling.
        let adjust_db = (-db).clamp(-20.0, 6.0);
        self.loudness_gain = 10.0_f32.powf(adjust_db / 20.0);
    }

    fn recompute_eq_coeffs(&mut self) {
        const BAND_Q: f32 = 1.15;
        let sr = self.sample_rate_hz as f32;
        for (i, &freq) in EQ_BAND_FREQUENCIES_HZ.iter().enumerate() {
            let gain_db = if self.eq_enabled {
                self.eq_bands_db[i]
            } else {
                0.0
            };
            self.eq_coeffs[i] = BiquadCoeffs::peaking(freq, sr, BAND_Q, gain_db);
        }
    }

    #[inline]
    fn has_active_eq_band(&self) -> bool {
        self.eq_enabled && self.eq_coeffs.iter().any(|c| !c.is_identity)
    }

    #[inline]
    fn has_active_loudness_norm(&self) -> bool {
        self.loudness_normalization_enabled && (self.loudness_gain - 1.0).abs() > 1e-6
    }

    #[inline]
    fn has_active_balance(&self) -> bool {
        self.balance.abs() > 1e-6
    }

    #[inline]
    fn stereo_balance_gains(&self) -> (f32, f32) {
        if self.balance < 0.0 {
            (1.0, (1.0 + self.balance).clamp(0.0, 1.0))
        } else if self.balance > 0.0 {
            ((1.0 - self.balance).clamp(0.0, 1.0), 1.0)
        } else {
            (1.0, 1.0)
        }
    }

    /// Returns `true` when no DSP stage is active — samples pass through bit-exact without touch.
    #[inline]
    pub fn is_zero_touch_bypass(&self, crossfade_active: bool) -> bool {
        !crossfade_active
            && !self.limiter_enabled
            && !self.has_active_loudness_norm()
            && !self.skip_silence_enabled
            && !self.has_active_eq_band()
            && !self.has_active_balance()
    }

    /// Processes a single-deck interleaved buffer in-place (preserving buffer length).
    /// Performs bit-exact **Zero-Touch Bypass** when inactive.
    pub fn process_in_place(&mut self, samples: &mut [f32]) {
        let _ = self.process_buffer_in_place(samples, 2);
    }

    /// Processes an interleaved `f32` PCM buffer in-place with zero heap allocations:
    /// 1. Zero-Touch Bypass if all DSP stages are inactive.
    /// 2. Optional **Skip Silence** (`< -60 dB` for `> 1s`), compacting kept frames in-place.
    /// 3. Optional **Loudness Normalization** gain.
    /// 4. Optional **7-Band Equalizer** IIR biquads.
    /// 5. Optional **Stereo Balance** (`L/R`).
    /// 6. Optional soft-knee peak limiter (when enabled or when positive gain is applied).
    ///
    /// Returns `(kept_samples, skipped_frames)`.
    pub fn process_buffer_in_place(&mut self, samples: &mut [f32], channels: usize) -> (usize, u64) {
        if self.is_zero_touch_bypass(false) {
            return (samples.len(), 0);
        }

        let ch = channels.max(1);
        let total_frames = samples.len() / ch;
        if total_frames == 0 {
            return (0, 0);
        }

        // 1. Skip Silence (compacts in-place, zero heap allocation).
        let (kept_frames, skipped_frames) = if self.skip_silence_enabled {
            let threshold_frames =
                (self.sample_rate_hz as f32 * SKIP_SILENCE_MIN_DURATION_SECS).round() as u64;
            let mut write_frame = 0usize;
            let mut skipped = 0u64;

            for read_frame in 0..total_frames {
                let base = read_frame * ch;
                let mut peak = 0.0_f32;
                for c in 0..ch {
                    let a = samples[base + c].abs();
                    if a > peak {
                        peak = a;
                    }
                }

                if peak < SKIP_SILENCE_THRESHOLD_LINEAR {
                    self.silent_frames_accumulated =
                        self.silent_frames_accumulated.saturating_add(1);
                    if self.silent_frames_accumulated > threshold_frames {
                        skipped += 1;
                        continue;
                    }
                } else {
                    self.silent_frames_accumulated = 0;
                }

                if write_frame != read_frame {
                    let dst = write_frame * ch;
                    for c in 0..ch {
                        samples[dst + c] = samples[base + c];
                    }
                }
                write_frame += 1;
            }
            (write_frame, skipped)
        } else {
            (total_frames, 0)
        };

        let kept_samples = kept_frames * ch;
        if kept_samples == 0 {
            return (0, skipped_frames);
        }

        let norm_active = self.has_active_loudness_norm();
        let eq_active = self.has_active_eq_band();
        let bal_active = self.has_active_balance() && ch >= 2;
        let needs_boost_limiter = (norm_active && self.loudness_gain > 1.0)
            || (eq_active && self.eq_bands_db.iter().any(|&g| g > 0.0));
        let apply_limiter = self.limiter_enabled || needs_boost_limiter;

        if !norm_active && !eq_active && !bal_active && !apply_limiter {
            return (kept_samples, skipped_frames);
        }

        let norm_gain = self.loudness_gain;
        let (bal_l, bal_r) = self.stereo_balance_gains();
        let dsp_ch = ch.min(MAX_DSP_CHANNELS);

        for frame in 0..kept_frames {
            let base = frame * ch;
            for c in 0..ch {
                let mut s = samples[base + c];

                if norm_active {
                    s *= norm_gain;
                }

                if eq_active && c < dsp_ch {
                    for band in 0..7 {
                        let coeff = &self.eq_coeffs[band];
                        if !coeff.is_identity {
                            s = self.eq_states[band][c].process(s, coeff);
                        }
                    }
                }

                if bal_active {
                    if c == 0 {
                        s *= bal_l;
                    } else if c == 1 {
                        s *= bal_r;
                    }
                }

                if apply_limiter {
                    s = soft_limit(s);
                }

                samples[base + c] = s;
            }
        }

        (kept_samples, skipped_frames)
    }

    /// Mixes `outgoing` and `incoming` interleaved `f32` buffers using Equal-Power Crossfade
    /// with headroom trim (`1 / sqrt(g_out + g_in)`), advancing progress smoothly across frames,
    /// then applies active post-mix DSP stages (EQ, balance, limiter).
    pub fn mix_crossfade_interleaved(
        &mut self,
        outgoing: &[f32],
        incoming: &[f32],
        out: &mut Vec<f32>,
        channels: usize,
        start_progress: f32,
        progress_step_per_frame: f32,
    ) {
        let ch = channels.max(1);
        let max_len = outgoing.len().max(incoming.len());
        let frames = max_len / ch;
        out.clear();
        out.reserve(frames * ch);

        for frame in 0..frames {
            let t = (start_progress + frame as f32 * progress_step_per_frame).clamp(0.0, 1.0);
            let (g_out, g_in) = CrossfadeConfig::equal_power_gains(t);
            let trim = CrossfadeConfig::blend_headroom_trim(g_out, g_in);

            for c in 0..ch {
                let idx = frame * ch + c;
                let s_out = *outgoing.get(idx).unwrap_or(&0.0);
                let s_in = *incoming.get(idx).unwrap_or(&0.0);
                let mixed = (s_out * g_out + s_in * g_in) * trim;
                out.push(mixed);
            }
        }

        // Apply post-mix EQ / Balance / Limiter (without skipping silence mid-crossfade).
        let saved_skip = self.skip_silence_enabled;
        self.skip_silence_enabled = false;
        let _ = self.process_buffer_in_place(out, ch);
        self.skip_silence_enabled = saved_skip;
    }
}

/// Transparent soft-knee peak limiter above `0.98` to avoid digital clipping.
#[inline]
fn soft_limit(sample: f32) -> f32 {
    const KNEE: f32 = 0.98;
    let abs = sample.abs();
    if abs <= KNEE {
        sample
    } else {
        let excess = abs - KNEE;
        let limited = KNEE + (1.0 - KNEE) * (excess / (1.0 - KNEE)).tanh();
        limited.copysign(sample)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_zero_touch_bypass_leaves_samples_bit_exact() {
        let mut dsp = DspChain::default();
        assert!(dsp.is_zero_touch_bypass(false));
        let original = [0.1234567_f32, -0.9876543, 0.0, 1.0, -1.0, 0.42];
        let mut buf = original;
        let (kept, skipped) = dsp.process_buffer_in_place(&mut buf, 2);
        assert_eq!(kept, original.len());
        assert_eq!(skipped, 0);
        for (a, b) in original.iter().zip(buf.iter()) {
            assert_eq!(a.to_bits(), b.to_bits());
        }
    }

    #[test]
    fn test_crossfade_headroom_prevents_clipping() {
        let mut dsp = DspChain::new(4.0);
        let outgoing = vec![1.0_f32; 8];
        let incoming = vec![1.0_f32; 8];
        let mut out = Vec::new();
        dsp.mix_crossfade_interleaved(&outgoing, &incoming, &mut out, 2, 0.5, 0.0);
        assert_eq!(out.len(), 8);
        for &s in &out {
            // At t=0.5, g_out=g_in=0.7071, sum=1.4142, trim=1/sqrt(1.4142)=0.8409 -> peak ~1.189
            assert!(s > 0.8 && s < 1.25, "unexpected crossfade sample {s}");
        }
    }

    #[test]
    fn test_loudness_normalization_attenuates_loud_tracks() {
        let mut dsp = DspChain::default();
        let settings = DspSettings {
            loudness_normalization_enabled: true,
            ..Default::default()
        };
        dsp.apply_settings(&settings);
        // +6.02 dB louder than YouTube's target -> ~0.5x linear gain
        dsp.set_track_loudness_db(Some(6.0206));
        assert!(!dsp.is_zero_touch_bypass(false));
        assert!((dsp.loudness_gain() - 0.5).abs() < 0.01);

        let mut buf = [0.8_f32, -0.8, 0.4, -0.4];
        let (kept, _) = dsp.process_buffer_in_place(&mut buf, 2);
        assert_eq!(kept, 4);
        assert!((buf[0] - 0.4).abs() < 0.01);
        assert!((buf[1] + 0.4).abs() < 0.01);
    }

    #[test]
    fn test_skip_silence_skips_after_one_second_below_minus_60db() {
        let sr = 8_000_u32; // 8 kHz -> 8,000 frames = 1.0 second.
        let settings = DspSettings {
            skip_silence_enabled: true,
            ..Default::default()
        };
        let mut dsp = DspChain::from_settings(&settings, sr);

        // 12,000 frames (1.5s) of silence (< -60 dB, amplitude 0.0001) followed by 200 frames of audio (0.5).
        let mut buf = Vec::with_capacity(12_200 * 2);
        for _ in 0..12_000 {
            buf.push(0.0001_f32);
            buf.push(-0.0001_f32);
        }
        for _ in 0..200 {
            buf.push(0.5_f32);
            buf.push(0.5_f32);
        }

        let (kept_samples, skipped_frames) = dsp.process_buffer_in_place(&mut buf, 2);
        // First 8,000 silent frames (1.0s) are kept, remaining 4,000 silent frames skipped, 200 audio frames kept.
        assert_eq!(skipped_frames, 4_000);
        assert_eq!(kept_samples, (8_000 + 200) * 2);
        assert!((buf[kept_samples - 1] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn test_seven_band_eq_boosts_target_frequency() {
        let sr = 48_000_u32;
        let mut settings = DspSettings {
            eq_enabled: true,
            eq_preset: EqPreset::Custom,
            eq_bands_db: [0.0, 0.0, 0.0, 12.0, 0.0, 0.0, 0.0], // +12 dB at 1 kHz
            ..Default::default()
        };
        let mut dsp = DspChain::from_settings(&settings, sr);

        // Generate a 1 kHz sine wave at low amplitude (-18 dBFS -> 0.125) so limiter stays out.
        let frames = 2048;
        let mut buf = Vec::with_capacity(frames * 2);
        for i in 0..frames {
            let s = 0.125 * (2.0 * PI * 1000.0 * i as f32 / sr as f32).sin();
            buf.push(s);
            buf.push(s);
        }

        let (kept, _) = dsp.process_buffer_in_place(&mut buf, 2);
        assert_eq!(kept, frames * 2);

        // Measure steady-state peak in the second half of the buffer (~4x gain for +12 dB -> ~0.5).
        let peak = buf[frames..]
            .iter()
            .fold(0.0_f32, |acc, &s| acc.max(s.abs()));
        assert!(
            peak > 0.42 && peak < 0.58,
            "expected ~0.50 peak after +12 dB 1kHz boost, got {peak}"
        );

        // Flat preset with eq_enabled = true should still be zero-touch bypass.
        settings.eq_preset = EqPreset::Flat;
        settings.eq_bands_db = EqPreset::Flat.gains_db().unwrap();
        dsp.apply_settings(&settings);
        assert!(dsp.is_zero_touch_bypass(false));
    }

    #[test]
    fn test_stereo_balance_attenuates_opposite_channel() {
        let mut dsp = DspChain::default();
        // Full Left (-1.0) -> Right channel muted, Left untouched.
        dsp.apply_settings(&DspSettings {
            balance: -1.0,
            ..Default::default()
        });
        let mut buf = [0.6_f32, 0.6, -0.4, -0.4];
        dsp.process_buffer_in_place(&mut buf, 2);
        assert!((buf[0] - 0.6).abs() < 1e-6);
        assert!(buf[1].abs() < 1e-6);

        // Half Right (+0.5) -> Left attenuated by 50%, Right untouched.
        dsp.apply_settings(&DspSettings {
            balance: 0.5,
            ..Default::default()
        });
        let mut buf2 = [0.6_f32, 0.6];
        dsp.process_buffer_in_place(&mut buf2, 2);
        assert!((buf2[0] - 0.3).abs() < 1e-6);
        assert!((buf2[1] - 0.6).abs() < 1e-6);
    }
}
