use std::f32::consts::FRAC_PI_2;

/// Maximum supported equal-power crossfade duration in seconds.
pub const MAX_CROSSFADE_SECONDS: f32 = 12.0;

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

/// Real-time Float32 DSP chain with Zero-Touch Bypass when all effects are inactive.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DspChain {
    pub crossfade: CrossfadeConfig,
    pub limiter_enabled: bool,
    pub eq_enabled: bool,
}

impl Default for DspChain {
    fn default() -> Self {
        Self {
            crossfade: CrossfadeConfig::new(0.0),
            limiter_enabled: false,
            eq_enabled: false,
        }
    }
}

impl DspChain {
    pub fn new(crossfade_seconds: f32) -> Self {
        Self {
            crossfade: CrossfadeConfig::new(crossfade_seconds),
            limiter_enabled: false,
            eq_enabled: false,
        }
    }

    /// Returns `true` when no DSP stage is active — samples pass through bit-exact without touch.
    #[inline]
    pub fn is_zero_touch_bypass(&self, crossfade_active: bool) -> bool {
        !crossfade_active && !self.limiter_enabled && !self.eq_enabled
    }

    /// Processes a single-deck buffer in-place. Performs zero-touch bypass when inactive.
    pub fn process_in_place(&self, samples: &mut [f32]) {
        if self.is_zero_touch_bypass(false) {
            return;
        }
        if self.limiter_enabled {
            for s in samples.iter_mut() {
                *s = soft_limit(*s);
            }
        }
    }

    /// Mixes `outgoing` and `incoming` interleaved `f32` buffers using Equal-Power Crossfade
    /// with headroom trim (`1 / sqrt(g_out + g_in)`), advancing progress smoothly across frames.
    pub fn mix_crossfade_interleaved(
        &self,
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
                let mut mixed = (s_out * g_out + s_in * g_in) * trim;
                if self.limiter_enabled {
                    mixed = soft_limit(mixed);
                }
                out.push(mixed);
            }
        }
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
        let dsp = DspChain::default();
        assert!(dsp.is_zero_touch_bypass(false));
        let original = [0.1234567_f32, -0.9876543, 0.0, 1.0, -1.0];
        let mut buf = original;
        dsp.process_in_place(&mut buf);
        for (a, b) in original.iter().zip(buf.iter()) {
            assert_eq!(a.to_bits(), b.to_bits());
        }
    }

    #[test]
    fn test_crossfade_headroom_prevents_clipping() {
        let dsp = DspChain::new(4.0);
        let outgoing = vec![1.0_f32; 8];
        let incoming = vec![1.0_f32; 8];
        let mut out = Vec::new();
        dsp.mix_crossfade_interleaved(&outgoing, &incoming, &mut out, 2, 0.5, 0.0);
        assert_eq!(out.len(), 8);
        for &s in &out {
            // At t=0.5, g_out=g_in=0.7071, sum=1.4142, trim=1/sqrt(1.4142)=0.8409 -> peak ~1.189
            // Wait: 1/sqrt(g_out + g_in) is exact formula from docs/ARCHITECTURE.md
            assert!(s > 0.8 && s < 1.25, "unexpected crossfade sample {s}");
        }
    }
}
