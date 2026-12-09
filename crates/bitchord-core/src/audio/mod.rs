use std::f32::consts::FRAC_PI_2;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

use ringbuf::traits::{Consumer, Observer, Producer, Split};
use ringbuf::HeapRb;

use crate::error::{CoreError, CoreResult};
use crate::models::{AudioFormatInfo, PlaybackState, PlaybackStatus, Track};

/// Maximum supported equal-power crossfade duration in seconds.
pub const MAX_CROSSFADE_SECONDS: f32 = 12.0;

/// Default lock-free ring buffer capacity in interleaved f32 samples (~1.5s @ 48kHz stereo).
pub const DEFAULT_RING_BUFFER_SAMPLES: usize = 48_000 * 2 * 2;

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
    pub fn equal_power_gains(progress: f32) -> (f32, f32) {
        let t = progress.clamp(0.0, 1.0);
        let angle = t * FRAC_PI_2;
        (angle.cos(), angle.sin())
    }

    /// Computes headroom trim (`1 / sqrt(g_out + g_in)`) during overlap to prevent clipping.
    pub fn blend_headroom_trim(outgoing_gain: f32, incoming_gain: f32) -> f32 {
        let sum = (outgoing_gain + incoming_gain).max(1.0);
        1.0 / sum.sqrt()
    }
}

/// Lock-free single-producer/single-consumer ring buffer decoupling the decoder/DSP thread
/// from the real-time `cpal` WASAPI audio output callback.
///
/// # Real-Time Safety Contract
/// The consumer side (`pop_slice` / `try_pop`) MUST ONLY be called inside the `cpal` audio
/// callback and never allocates, locks a mutex, or performs I/O.
pub struct AudioRingBuffer {
    producer: ringbuf::HeapProd<f32>,
    consumer: ringbuf::HeapCons<f32>,
}

impl AudioRingBuffer {
    pub fn new(capacity_samples: usize) -> Self {
        let rb = HeapRb::<f32>::new(capacity_samples.max(1024));
        let (producer, consumer) = rb.split();
        Self { producer, consumer }
    }

    pub fn split(self) -> (ringbuf::HeapProd<f32>, ringbuf::HeapCons<f32>) {
        (self.producer, self.consumer)
    }

    /// Convenience helper for testing round-trips synchronously.
    pub fn push_slice(&mut self, samples: &[f32]) -> usize {
        self.producer.push_slice(samples)
    }

    /// Convenience helper for testing round-trips synchronously.
    pub fn pop_slice(&mut self, out: &mut [f32]) -> usize {
        self.consumer.pop_slice(out)
    }

    pub fn occupied_len(&self) -> usize {
        self.consumer.occupied_len()
    }
}

/// Pure Rust audio engine coordinating Symphonia decoding, DSP chain, and WASAPI output.
pub struct AudioEngine {
    state: Arc<RwLock<PlaybackState>>,
    played_frames: Arc<AtomicU64>,
}

impl AudioEngine {
    pub fn new() -> Self {
        Self {
            state: Arc::new(RwLock::new(PlaybackState::default())),
            played_frames: Arc::new(AtomicU64::new(0)),
        }
    }

    pub fn playback_state(&self) -> PlaybackState {
        self.state
            .read()
            .expect("playback state lock poisoned")
            .clone()
    }

    pub fn played_frames(&self) -> u64 {
        self.played_frames.load(Ordering::Relaxed)
    }

    pub fn toggle_playback(&self) -> PlaybackState {
        let mut guard = self.state.write().expect("playback state lock poisoned");
        guard.status = match guard.status {
            PlaybackStatus::Playing => PlaybackStatus::Paused,
            PlaybackStatus::Paused => PlaybackStatus::Playing,
            PlaybackStatus::Buffering => PlaybackStatus::Paused,
            PlaybackStatus::Stopped => {
                if guard.current_track.is_some() {
                    PlaybackStatus::Playing
                } else {
                    PlaybackStatus::Stopped
                }
            }
        };
        guard.clone()
    }

    pub fn set_volume(&self, volume: f32) -> PlaybackState {
        let mut guard = self.state.write().expect("playback state lock poisoned");
        guard.volume = volume.clamp(0.0, 1.0);
        guard.clone()
    }

    pub fn set_crossfade_seconds(&self, seconds: f32) -> PlaybackState {
        let mut guard = self.state.write().expect("playback state lock poisoned");
        guard.crossfade_seconds = CrossfadeConfig::new(seconds).seconds;
        guard.clone()
    }

    pub fn seek_to(&self, position_ms: u64) -> CoreResult<PlaybackState> {
        let mut guard = self.state.write().expect("playback state lock poisoned");
        if guard.current_track.is_none() {
            return Err(CoreError::InvalidInput(
                "Cannot seek when no track is loaded".to_string(),
            ));
        }
        guard.position_ms = position_ms.min(guard.duration_ms);
        Ok(guard.clone())
    }

    pub fn set_track_metadata(&self, track: Track, format: Option<AudioFormatInfo>) -> PlaybackState {
        let mut guard = self.state.write().expect("playback state lock poisoned");
        guard.duration_ms = track.duration_ms.unwrap_or(0);
        guard.position_ms = 0;
        guard.current_track = Some(track);
        guard.audio_format = format;
        guard.status = PlaybackStatus::Buffering;
        self.played_frames.store(0, Ordering::Relaxed);
        guard.clone()
    }
}

impl Default for AudioEngine {
    fn default() -> Self {
        Self::new()
    }
}
