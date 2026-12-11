pub mod decoder;
pub mod dsp;
pub mod opus;
pub mod output;
pub mod source;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, RwLock, Weak};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use ringbuf::traits::{Consumer, Observer, Producer, Split};
use ringbuf::HeapRb;

pub use decoder::DecodedDeck;
pub use dsp::{
    CrossfadeConfig, DspChain, EQ_BAND_FREQUENCIES_HZ, EQ_MAX_GAIN_DB, EQ_MIN_GAIN_DB,
    MAX_CROSSFADE_SECONDS, SKIP_SILENCE_MIN_DURATION_SECS, SKIP_SILENCE_THRESHOLD_DB,
};
pub use output::{list_output_devices, OutputDeviceInfo, RealtimeAudioAtomics, WasapiOutputHandle};
pub use source::AudioSourceSpec;

use crate::error::{CoreError, CoreResult};
use crate::models::{
    AudioFormatInfo, AudioOutputDevice, DspSettings, PlaybackState, PlaybackStatus, Track,
};

/// Default lock-free ring buffer capacity in interleaved f32 samples (~2s @ 48kHz stereo).
pub const DEFAULT_RING_BUFFER_SAMPLES: usize = 48_000 * 2 * 2;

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

/// Notifications emitted by the decoder thread on track completion or gapless promotion.
#[derive(Debug, Clone)]
pub enum AudioPipelineEvent {
    TrackPromoted {
        track: Track,
        format: AudioFormatInfo,
    },
    TrackReplayed(PlaybackState),
    TrackEnded(PlaybackState),
    Error {
        message: String,
        state: PlaybackState,
        /// True when the error originated from a stream/decode/network failure (`AudioDecode` / `Network`)
        /// that may be transparently recovered by re-resolving the stream URL and seeking back.
        recoverable: bool,
    },
}

enum DecoderCommand {
    LoadActive {
        spec: AudioSourceSpec,
        track: Track,
        rt_handle: Option<tokio::runtime::Handle>,
        start_position_ms: Option<u64>,
        reply: Sender<CoreResult<(AudioFormatInfo, u64, u64)>>,
    },
    PrebufferStandby {
        spec: AudioSourceSpec,
        track: Track,
        rt_handle: Option<tokio::runtime::Handle>,
        reply: Sender<CoreResult<AudioFormatInfo>>,
    },
    PromoteStandbyIfMatches {
        video_id: String,
        reply: Sender<Option<(Track, AudioFormatInfo, u64)>>,
    },
    ClearStandby,
    Seek {
        position_ms: u64,
        reply: Sender<CoreResult<u64>>,
    },
    SetCrossfade(f32),
    UpdateDsp(DspSettings),
    SwapOutput {
        producer: ringbuf::HeapProd<f32>,
        device: OutputDeviceInfo,
    },
    Stop,
    Shutdown,
}

struct ActiveRuntime {
    cmd_tx: Sender<DecoderCommand>,
    decoder_thread: Option<JoinHandle<()>>,
    wasapi: WasapiOutputHandle,
    device_info: OutputDeviceInfo,
}

impl Drop for ActiveRuntime {
    fn drop(&mut self) {
        let _ = self.cmd_tx.send(DecoderCommand::Shutdown);
        if let Some(handle) = self.decoder_thread.take() {
            let _ = handle.join();
        }
    }
}

/// Pure Rust audio engine coordinating Symphonia Dual-Deck decoding, `DspChain`,
/// lock-free `ringbuf`, and `cpal` WASAPI output.
#[derive(Clone)]
pub struct AudioEngine {
    state: Arc<RwLock<PlaybackState>>,
    dsp_settings: Arc<RwLock<DspSettings>>,
    atomics: Arc<RealtimeAudioAtomics>,
    repeat_one: Arc<AtomicBool>,
    runtime: Arc<Mutex<Option<ActiveRuntime>>>,
    event_callback: Arc<RwLock<Option<Arc<dyn Fn(AudioPipelineEvent) + Send + Sync>>>>,
}

/// Non-owning handle to `AudioEngine` used inside `event_callback` closures so background
/// recovery tasks can control playback without creating an `Arc` cycle with `ActiveRuntime`.
#[derive(Clone)]
pub struct WeakAudioEngine {
    state: Arc<RwLock<PlaybackState>>,
    dsp_settings: Arc<RwLock<DspSettings>>,
    atomics: Arc<RealtimeAudioAtomics>,
    repeat_one: Arc<AtomicBool>,
    runtime: Weak<Mutex<Option<ActiveRuntime>>>,
    event_callback: Arc<RwLock<Option<Arc<dyn Fn(AudioPipelineEvent) + Send + Sync>>>>,
}

impl WeakAudioEngine {
    pub fn upgrade(&self) -> Option<AudioEngine> {
        let runtime = self.runtime.upgrade()?;
        Some(AudioEngine {
            state: Arc::clone(&self.state),
            dsp_settings: Arc::clone(&self.dsp_settings),
            atomics: Arc::clone(&self.atomics),
            repeat_one: Arc::clone(&self.repeat_one),
            runtime,
            event_callback: Arc::clone(&self.event_callback),
        })
    }
}

impl AudioEngine {
    pub fn new() -> Self {
        Self {
            state: Arc::new(RwLock::new(PlaybackState::default())),
            dsp_settings: Arc::new(RwLock::new(DspSettings::default())),
            atomics: Arc::new(RealtimeAudioAtomics::new()),
            repeat_one: Arc::new(AtomicBool::new(false)),
            runtime: Arc::new(Mutex::new(None)),
            event_callback: Arc::new(RwLock::new(None)),
        }
    }

    /// Creates a non-owning `WeakAudioEngine` handle that does not prevent `ActiveRuntime` shutdown.
    pub fn downgrade(&self) -> WeakAudioEngine {
        WeakAudioEngine {
            state: Arc::clone(&self.state),
            dsp_settings: Arc::clone(&self.dsp_settings),
            atomics: Arc::clone(&self.atomics),
            repeat_one: Arc::clone(&self.repeat_one),
            runtime: Arc::downgrade(&self.runtime),
            event_callback: Arc::clone(&self.event_callback),
        }
    }

    /// Lists all active WASAPI / system audio output devices available on this host.
    pub fn list_output_devices() -> CoreResult<Vec<AudioOutputDevice>> {
        output::list_output_devices()
    }

    /// Returns a snapshot of the active `DspSettings`.
    pub fn dsp_settings(&self) -> DspSettings {
        self.dsp_settings
            .read()
            .expect("dsp_settings lock poisoned")
            .clone()
    }

    /// Updates live `DspSettings` (crossfade, loudness normalization, skip silence, 7-band EQ, balance)
    /// and forwards them to the decoder/DSP thread without interrupting playback.
    pub fn update_dsp_settings(&self, settings: DspSettings) -> DspSettings {
        let mut normalized = settings.normalized();
        {
            let mut guard = self
                .dsp_settings
                .write()
                .expect("dsp_settings lock poisoned");
            // Preserve the current output_device_name if unchanged via this path;
            // explicit device switches go through `set_output_device`.
            if normalized.output_device_name.is_none() && settings.output_device_name.is_none() {
                normalized.output_device_name = guard.output_device_name.clone();
            }
            *guard = normalized.clone();
        }
        {
            let mut st = self.state.write().expect("playback state lock poisoned");
            st.crossfade_seconds = normalized.crossfade_seconds;
        }
        if let Some(rt) = self.runtime.lock().expect("audio runtime lock poisoned").as_ref() {
            let _ = rt.cmd_tx.send(DecoderCommand::UpdateDsp(normalized.clone()));
        }
        normalized
    }

    /// Switches the active WASAPI output device dynamically without restarting the application.
    /// Passing `None` selects the Windows System Default output device.
    pub fn set_output_device(&self, device_name: Option<String>) -> CoreResult<Option<String>> {
        let normalized = device_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);

        {
            let mut guard = self.runtime.lock().expect("audio runtime lock poisoned");
            if let Some(rt) = guard.as_mut() {
                let new_info = rt.wasapi.set_output_device(normalized.clone())?;
                rt.device_info = new_info;
                self.atomics
                    .set_active_sample_rate(new_info.sample_rate as u64);
            }
        }

        {
            let mut dsp_guard = self
                .dsp_settings
                .write()
                .expect("dsp_settings lock poisoned");
            dsp_guard.output_device_name = normalized.clone();
        }
        Ok(normalized)
    }

    /// Enables or disables seamless single-track looping when the active deck reaches EOF.
    pub fn set_repeat_one(&self, enabled: bool) {
        self.repeat_one.store(enabled, Ordering::Relaxed);
    }

    /// Registers an optional listener for gapless track promotion / end-of-track events.
    pub fn set_event_callback<F>(&self, cb: F)
    where
        F: Fn(AudioPipelineEvent) + Send + Sync + 'static,
    {
        *self
            .event_callback
            .write()
            .expect("event_callback lock poisoned") = Some(Arc::new(cb));
    }

    /// Ensures the `cpal` WASAPI output stream and Symphonia Dual-Deck decoder thread are running.
    fn ensure_runtime(&self) -> CoreResult<OutputDeviceInfo> {
        let mut guard = self.runtime.lock().expect("audio runtime lock poisoned");
        if let Some(rt) = guard.as_ref() {
            return Ok(rt.device_info);
        }

        let rb = AudioRingBuffer::new(DEFAULT_RING_BUFFER_SAMPLES);
        let (producer, consumer) = rb.split();

        let initial_dsp_settings = self.dsp_settings();
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let cmd_tx_for_rebuild = cmd_tx.clone();
        let wasapi = WasapiOutputHandle::start(
            consumer,
            Arc::clone(&self.atomics),
            DEFAULT_RING_BUFFER_SAMPLES,
            initial_dsp_settings.output_device_name.clone(),
            move |new_producer, new_device| {
                let _ = cmd_tx_for_rebuild.send(DecoderCommand::SwapOutput {
                    producer: new_producer,
                    device: new_device,
                });
            },
        )?;
        let device_info = wasapi.info;
        self.atomics
            .set_active_sample_rate(device_info.sample_rate as u64);

        let state = Arc::clone(&self.state);
        let atomics = Arc::clone(&self.atomics);
        let repeat_one = Arc::clone(&self.repeat_one);
        let event_cb = Arc::clone(&self.event_callback);

        let decoder_thread = thread::Builder::new()
            .name("bitchord-decoder".to_string())
            .spawn(move || {
                run_dual_deck_decoder_loop(
                    cmd_rx,
                    producer,
                    device_info,
                    state,
                    atomics,
                    repeat_one,
                    event_cb,
                    initial_dsp_settings,
                );
            })
            .map_err(|e| {
                CoreError::AudioDecode(format!("Failed to spawn decoder thread: {e}"))
            })?;

        *guard = Some(ActiveRuntime {
            cmd_tx,
            decoder_thread: Some(decoder_thread),
            wasapi,
            device_info,
        });
        Ok(device_info)
    }

    /// Loads an audio source into the Active Deck, starts WASAPI output, and returns
    /// the actual decoder-measured `AudioFormatInfo`.
    pub fn load_and_play(
        &self,
        spec: AudioSourceSpec,
        track: Track,
        rt_handle: Option<tokio::runtime::Handle>,
    ) -> CoreResult<AudioFormatInfo> {
        self.load_and_play_at(spec, track, rt_handle, None, false)
    }

    /// Loads an audio source into the Active Deck, optionally seeking to `start_position_ms`
    /// before starting/pausing WASAPI output (used for seamless lossless <-> YouTube quality switches).
    pub fn load_and_play_at(
        &self,
        spec: AudioSourceSpec,
        track: Track,
        rt_handle: Option<tokio::runtime::Handle>,
        start_position_ms: Option<u64>,
        start_paused: bool,
    ) -> CoreResult<AudioFormatInfo> {
        self.ensure_runtime()?;

        let initial_pos_ms = start_position_ms.unwrap_or(0);
        {
            let mut st = self.state.write().expect("playback state lock poisoned");
            st.status = PlaybackStatus::Buffering;
            st.current_track = Some(track.clone());
            st.position_ms = initial_pos_ms;
            st.duration_ms = track.duration_ms.unwrap_or(0);
        }
        self.atomics.is_paused.store(true, Ordering::Release);

        let (reply_tx, reply_rx) = mpsc::channel();
        {
            let guard = self.runtime.lock().expect("audio runtime lock poisoned");
            let rt = guard.as_ref().ok_or_else(|| {
                CoreError::AudioOutput("Audio runtime not initialized".to_string())
            })?;
            rt.cmd_tx
                .send(DecoderCommand::LoadActive {
                    spec,
                    track: track.clone(),
                    rt_handle,
                    start_position_ms,
                    reply: reply_tx,
                })
                .map_err(|_| {
                    CoreError::AudioDecode("Decoder thread command channel closed".to_string())
                })?;
        }

        let (format_info, duration_ms, actual_start_ms) = reply_rx.recv().map_err(|_| {
            CoreError::AudioDecode("Decoder thread dropped load reply".to_string())
        })??;

        {
            let mut st = self.state.write().expect("playback state lock poisoned");
            st.audio_format = Some(format_info.clone());
            if duration_ms > 0 {
                st.duration_ms = duration_ms;
            }
            st.position_ms = actual_start_ms;
            st.status = if start_paused {
                PlaybackStatus::Paused
            } else {
                PlaybackStatus::Playing
            };
        }
        self.atomics.is_paused.store(start_paused, Ordering::Release);
        Ok(format_info)
    }

    /// Pre-buffers the next track in the Standby Deck for gapless or crossfaded transition.
    pub fn prebuffer_standby(
        &self,
        spec: AudioSourceSpec,
        track: Track,
        rt_handle: Option<tokio::runtime::Handle>,
    ) -> CoreResult<AudioFormatInfo> {
        self.ensure_runtime()?;
        let (reply_tx, reply_rx) = mpsc::channel();
        {
            let guard = self.runtime.lock().expect("audio runtime lock poisoned");
            let rt = guard.as_ref().ok_or_else(|| {
                CoreError::AudioOutput("Audio runtime not initialized".to_string())
            })?;
            rt.cmd_tx
                .send(DecoderCommand::PrebufferStandby {
                    spec,
                    track,
                    rt_handle,
                    reply: reply_tx,
                })
                .map_err(|_| {
                    CoreError::AudioDecode("Decoder thread command channel closed".to_string())
                })?;
        }
        reply_rx.recv().map_err(|_| {
            CoreError::AudioDecode("Decoder thread dropped prebuffer reply".to_string())
        })?
    }

    /// Clears any pre-buffered Standby Deck (e.g. when the next track in Up Next changes or AutoPlay is turned off).
    pub fn clear_standby(&self) {
        if let Ok(guard) = self.runtime.lock() {
            if let Some(rt) = guard.as_ref() {
                let _ = rt.cmd_tx.send(DecoderCommand::ClearStandby);
            }
        }
    }

    /// Instantly promotes the pre-buffered Standby Deck to Active Deck if its `video_id` matches,
    /// avoiding redundant network resolution and decoding when skipping to the pre-buffered next track.
    pub fn promote_standby_if_matches(&self, video_id: &str) -> CoreResult<Option<AudioFormatInfo>> {
        let (reply_tx, reply_rx) = mpsc::channel();
        {
            let guard = self.runtime.lock().expect("audio runtime lock poisoned");
            let Some(rt) = guard.as_ref() else {
                return Ok(None);
            };
            if rt
                .cmd_tx
                .send(DecoderCommand::PromoteStandbyIfMatches {
                    video_id: video_id.to_string(),
                    reply: reply_tx,
                })
                .is_err()
            {
                return Ok(None);
            }
        }

        let Some((promoted_track, format_info, duration_ms)) = reply_rx.recv().ok().flatten() else {
            return Ok(None);
        };

        {
            let mut st = self.state.write().expect("playback state lock poisoned");
            st.current_track = Some(promoted_track);
            st.audio_format = Some(format_info.clone());
            st.position_ms = 0;
            if duration_ms > 0 {
                st.duration_ms = duration_ms;
            }
            st.status = PlaybackStatus::Playing;
        }
        self.atomics.is_paused.store(false, Ordering::Release);
        Ok(Some(format_info))
    }

    /// Returns a live snapshot of `PlaybackState` with sample-accurate `position_ms`.
    pub fn playback_state(&self) -> PlaybackState {
        let mut st = self
            .state
            .read()
            .expect("playback state lock poisoned")
            .clone();
        if st.current_track.is_some()
            && !matches!(st.status, PlaybackStatus::Stopped | PlaybackStatus::Buffering)
        {
            let pos = self.position_ms();
            st.position_ms = if st.duration_ms > 0 {
                pos.min(st.duration_ms)
            } else {
                pos
            };
        }
        st
    }

    /// Sample-accurate played frame counter incremented directly by the `cpal` callback.
    pub fn played_frames(&self) -> u64 {
        self.atomics.played_frames.load(Ordering::Relaxed)
    }

    /// Sample-accurate playback position in milliseconds derived from `played_frames`.
    pub fn position_ms(&self) -> u64 {
        self.atomics.position_ms()
    }

    /// Synchronizes `guard.position_ms` from the lock-free `RealtimeAudioAtomics` clock
    /// (clamped to `guard.duration_ms` when known) whenever an active track is not stopped.
    fn sync_state_position_locked(&self, guard: &mut PlaybackState) {
        if guard.current_track.is_some() && guard.status != PlaybackStatus::Stopped {
            let pos = self.position_ms();
            guard.position_ms = if guard.duration_ms > 0 {
                pos.min(guard.duration_ms)
            } else {
                pos
            };
        }
    }

    pub fn play(&self) -> PlaybackState {
        let mut guard = self.state.write().expect("playback state lock poisoned");
        if guard.current_track.is_some() {
            guard.status = PlaybackStatus::Playing;
            self.atomics.is_paused.store(false, Ordering::Release);
            self.sync_state_position_locked(&mut guard);
        }
        guard.clone()
    }

    pub fn pause(&self) -> PlaybackState {
        let mut guard = self.state.write().expect("playback state lock poisoned");
        if guard.status == PlaybackStatus::Playing || guard.status == PlaybackStatus::Buffering {
            self.atomics.is_paused.store(true, Ordering::Release);
            guard.status = PlaybackStatus::Paused;
        }
        self.sync_state_position_locked(&mut guard);
        guard.clone()
    }

    pub fn stop(&self) -> PlaybackState {
        self.atomics.is_paused.store(true, Ordering::Relaxed);
        self.atomics.flush_requested.store(true, Ordering::Release);
        let sr = self.atomics.active_sample_rate.load(Ordering::Acquire).max(1);
        self.atomics.reset_clock(0, sr);
        if let Some(rt) = self.runtime.lock().expect("audio runtime lock poisoned").as_ref() {
            let _ = rt.cmd_tx.send(DecoderCommand::Stop);
        }
        let mut guard = self.state.write().expect("playback state lock poisoned");
        guard.status = PlaybackStatus::Stopped;
        guard.position_ms = 0;
        guard.clone()
    }

    pub fn toggle_playback(&self) -> PlaybackState {
        let mut guard = self.state.write().expect("playback state lock poisoned");
        guard.status = match guard.status {
            PlaybackStatus::Playing => {
                self.atomics.is_paused.store(true, Ordering::Release);
                PlaybackStatus::Paused
            }
            PlaybackStatus::Paused => {
                self.atomics.is_paused.store(false, Ordering::Release);
                PlaybackStatus::Playing
            }
            PlaybackStatus::Buffering => {
                self.atomics.is_paused.store(true, Ordering::Release);
                PlaybackStatus::Paused
            }
            PlaybackStatus::Stopped => {
                // Do not enter a silent Playing state when no active deck is loaded;
                // callers should re-load the track via `play_track`.
                PlaybackStatus::Stopped
            }
        };
        self.sync_state_position_locked(&mut guard);
        guard.clone()
    }

    pub fn set_volume(&self, volume: f32) -> PlaybackState {
        let clamped = volume.clamp(0.0, 1.0);
        let muted = clamped == 0.0;
        self.atomics.set_volume(clamped);
        self.atomics.is_muted.store(muted, Ordering::Relaxed);
        {
            let mut guard = self.state.write().expect("playback state lock poisoned");
            guard.volume = clamped;
            guard.muted = muted;
        }
        self.playback_state()
    }

    pub fn set_muted(&self, muted: bool) -> PlaybackState {
        self.atomics.is_muted.store(muted, Ordering::Relaxed);
        {
            let mut guard = self.state.write().expect("playback state lock poisoned");
            guard.muted = muted;
        }
        self.playback_state()
    }

    pub fn set_crossfade_seconds(&self, seconds: f32) -> PlaybackState {
        let clamped = CrossfadeConfig::new(seconds).seconds;
        {
            let mut dsp_guard = self
                .dsp_settings
                .write()
                .expect("dsp_settings lock poisoned");
            dsp_guard.crossfade_seconds = clamped;
        }
        if let Some(rt) = self.runtime.lock().expect("audio runtime lock poisoned").as_ref() {
            let _ = rt.cmd_tx.send(DecoderCommand::SetCrossfade(clamped));
        }
        let mut guard = self.state.write().expect("playback state lock poisoned");
        guard.crossfade_seconds = clamped;
        self.sync_state_position_locked(&mut guard);
        guard.clone()
    }

    pub fn seek_to(&self, position_ms: u64) -> CoreResult<PlaybackState> {
        let duration_ms = {
            let guard = self.state.read().expect("playback state lock poisoned");
            if guard.current_track.is_none() {
                return Err(CoreError::InvalidInput(
                    "Cannot seek when no track is loaded".to_string(),
                ));
            }
            guard.duration_ms
        };

        let clamped_ms = if duration_ms > 0 {
            position_ms.min(duration_ms)
        } else {
            position_ms
        };

        let was_paused = self.atomics.is_paused.load(Ordering::Acquire);
        self.atomics.is_paused.store(true, Ordering::Release);

        let seek_result: CoreResult<u64> = {
            let rt_guard = self.runtime.lock().expect("audio runtime lock poisoned");
            if let Some(rt) = rt_guard.as_ref() {
                let (reply_tx, reply_rx) = mpsc::channel();
                match rt.cmd_tx.send(DecoderCommand::Seek {
                    position_ms: clamped_ms,
                    reply: reply_tx,
                }) {
                    Ok(()) => match reply_rx.recv() {
                        Ok(res) => res,
                        Err(_) => Err(CoreError::AudioDecode(
                            "Decoder thread dropped seek reply".to_string(),
                        )),
                    },
                    Err(_) => Err(CoreError::AudioDecode(
                        "Decoder thread command channel closed".to_string(),
                    )),
                }
            } else {
                let sr = self.atomics.active_sample_rate.load(Ordering::Acquire).max(1);
                self.atomics.reset_clock(clamped_ms, sr);
                Ok(clamped_ms)
            }
        };

        let actual_ms = match seek_result {
            Ok(ms) => ms,
            Err(err) => {
                self.atomics.is_paused.store(was_paused, Ordering::Release);
                return Err(err);
            }
        };

        let snapshot = {
            let mut guard = self.state.write().expect("playback state lock poisoned");
            guard.position_ms = actual_ms;
            guard.clone()
        };
        self.atomics.is_paused.store(was_paused, Ordering::Release);
        Ok(snapshot)
    }

    pub fn set_track_metadata(&self, track: Track, format: Option<AudioFormatInfo>) -> PlaybackState {
        let mut guard = self.state.write().expect("playback state lock poisoned");
        guard.duration_ms = track.duration_ms.unwrap_or(0);
        guard.position_ms = 0;
        guard.current_track = Some(track);
        guard.audio_format = format;
        guard.status = PlaybackStatus::Buffering;
        let sr = self.atomics.active_sample_rate.load(Ordering::Acquire).max(1);
        self.atomics.reset_clock(0, sr);
        guard.clone()
    }

    /// Marks the active playback state as `Buffering` at `position_ms` (used during transparent
    /// mid-playback stream auto-recovery so the UI stays at the interrupted timestamp).
    pub fn mark_buffering_at(&self, position_ms: u64) -> PlaybackState {
        self.atomics.is_paused.store(true, Ordering::Release);
        let mut guard = self.state.write().expect("playback state lock poisoned");
        guard.status = PlaybackStatus::Buffering;
        guard.position_ms = if guard.duration_ms > 0 {
            position_ms.min(guard.duration_ms)
        } else {
            position_ms
        };
        guard.clone()
    }

    /// Marks the active playback state as `Stopped` at `position_ms` (e.g. when auto-recovery fails).
    pub fn mark_stopped_at(&self, position_ms: u64) -> PlaybackState {
        self.atomics.is_paused.store(true, Ordering::Release);
        let mut guard = self.state.write().expect("playback state lock poisoned");
        guard.status = PlaybackStatus::Stopped;
        guard.position_ms = if guard.duration_ms > 0 {
            position_ms.min(guard.duration_ms)
        } else {
            position_ms
        };
        guard.clone()
    }
}

impl Default for AudioEngine {
    fn default() -> Self {
        Self::new()
    }
}

/// Requests the real-time `cpal` callback to clear any stale samples from the ring buffer
/// and waits briefly for confirmation before setting the sample clock baseline.
fn flush_ringbuf_and_reset_clock(
    atomics: &RealtimeAudioAtomics,
    base_ms: u64,
    sample_rate_hz: u32,
) {
    atomics.flush_requested.store(true, Ordering::Release);
    for _ in 0..40 {
        if !atomics.flush_requested.load(Ordering::Acquire) {
            break;
        }
        thread::sleep(Duration::from_millis(1));
    }
    atomics.flush_requested.store(false, Ordering::Release);
    atomics.reset_clock(base_ms, sample_rate_hz as u64);
}

struct PendingTrackPromotion {
    track: Track,
    format: AudioFormatInfo,
    duration_ms: u64,
    base_ms: u64,
}

#[allow(clippy::too_many_arguments)]
fn run_dual_deck_decoder_loop(
    cmd_rx: Receiver<DecoderCommand>,
    mut producer: ringbuf::HeapProd<f32>,
    mut device: OutputDeviceInfo,
    state: Arc<RwLock<PlaybackState>>,
    atomics: Arc<RealtimeAudioAtomics>,
    repeat_one: Arc<AtomicBool>,
    event_cb: Arc<RwLock<Option<Arc<dyn Fn(AudioPipelineEvent) + Send + Sync>>>>,
    initial_dsp_settings: DspSettings,
) {
    let mut active_deck: Option<DecodedDeck> = None;
    let mut standby_deck: Option<DecodedDeck> = None;
    let mut dsp = DspChain::from_settings(&initial_dsp_settings, device.sample_rate);
    let mut crossfade_active = false;
    let mut crossfade_progress = 0.0_f32;
    let mut crossfade_frames_decoded: u64 = 0;
    let mut total_samples_pushed: u64 = 0;
    let mut pending_first_frame_base_ms: Option<u64> = None;
    let mut pending_promotion: Option<PendingTrackPromotion> = None;

    let block_frames: usize = 1024;
    let mut active_buf: Vec<f32> = Vec::with_capacity(block_frames * device.channels);
    let mut standby_buf: Vec<f32> = Vec::with_capacity(block_frames * device.channels);
    let mut mixed_buf: Vec<f32> = Vec::with_capacity(block_frames * device.channels);

    let emit = |ev: AudioPipelineEvent| {
        if let Some(cb) = event_cb.read().expect("event_cb lock poisoned").as_ref() {
            cb(ev);
        }
    };

    let commit_promotion = |promo: PendingTrackPromotion| {
        {
            let mut st = state.write().expect("playback state lock poisoned");
            st.current_track = Some(promo.track.clone());
            st.audio_format = Some(promo.format.clone());
            st.duration_ms = promo.duration_ms;
            st.position_ms = 0;
            st.status = PlaybackStatus::Playing;
        }
        emit(AudioPipelineEvent::TrackPromoted {
            track: promo.track,
            format: promo.format,
        });
    };

    loop {
        // Emit TrackPromoted as soon as the cpal callback crosses the exact sample boundary.
        if atomics.transition_committed.swap(false, Ordering::AcqRel) {
            if let Some(promo) = pending_promotion.take() {
                commit_promotion(promo);
            }
        }

        // Process all pending control commands without blocking when decoding.
        while let Ok(cmd) = cmd_rx.try_recv() {
            match cmd {
                DecoderCommand::LoadActive {
                    spec,
                    track,
                    rt_handle,
                    start_position_ms,
                    reply,
                } => {
                    crossfade_active = false;
                    crossfade_progress = 0.0;
                    crossfade_frames_decoded = 0;
                    pending_promotion = None;
                    atomics.cancel_track_transition();
                    match DecodedDeck::open(&spec, track, rt_handle.as_ref()) {
                        Ok(mut deck) => {
                            let info = deck.format_info.clone();
                            let dur = deck.duration_ms().unwrap_or(0);
                            let actual_start_ms = match start_position_ms.filter(|&ms| ms > 0) {
                                Some(target_ms) => deck.seek_ms(target_ms).unwrap_or(0),
                                None => 0,
                            };
                            flush_ringbuf_and_reset_clock(
                                &atomics,
                                actual_start_ms,
                                device.sample_rate,
                            );
                            total_samples_pushed = 0;
                            pending_first_frame_base_ms = Some(actual_start_ms);
                            dsp.reset_state();
                            dsp.set_track_loudness_db(deck.loudness_db);
                            active_deck = Some(deck);
                            let _ = reply.send(Ok((info, dur, actual_start_ms)));
                        }
                        Err(e) => {
                            active_deck = None;
                            pending_first_frame_base_ms = None;
                            dsp.reset_state();
                            dsp.set_track_loudness_db(None);
                            let _ = reply.send(Err(e));
                        }
                    }
                }
                DecoderCommand::PrebufferStandby {
                    spec,
                    track,
                    rt_handle,
                    reply,
                } => match DecodedDeck::open(&spec, track, rt_handle.as_ref()) {
                    Ok(deck) => {
                        let info = deck.format_info.clone();
                        standby_deck = Some(deck);
                        let _ = reply.send(Ok(info));
                    }
                    Err(e) => {
                        let _ = reply.send(Err(e));
                    }
                },
                DecoderCommand::PromoteStandbyIfMatches { video_id, reply } => {
                    let matches = standby_deck
                        .as_ref()
                        .is_some_and(|d| d.track.video_id == video_id);
                    if matches {
                        if let Some(next_deck) = standby_deck.take() {
                            let track = next_deck.track.clone();
                            let info = next_deck.format_info.clone();
                            let dur = next_deck.duration_ms().unwrap_or(0);
                            crossfade_active = false;
                            crossfade_progress = 0.0;
                            crossfade_frames_decoded = 0;
                            pending_promotion = None;
                            flush_ringbuf_and_reset_clock(&atomics, 0, device.sample_rate);
                            total_samples_pushed = 0;
                            pending_first_frame_base_ms = Some(0);
                            dsp.reset_state();
                            dsp.set_track_loudness_db(next_deck.loudness_db);
                            active_deck = Some(next_deck);
                            let _ = reply.send(Some((track, info, dur)));
                        } else {
                            let _ = reply.send(None);
                        }
                    } else {
                        let _ = reply.send(None);
                    }
                }
                DecoderCommand::ClearStandby => {
                    standby_deck = None;
                    crossfade_active = false;
                    crossfade_progress = 0.0;
                    crossfade_frames_decoded = 0;
                }
                DecoderCommand::Seek { position_ms, reply } => {
                    if let Some(deck) = active_deck.as_mut() {
                        crossfade_active = false;
                        crossfade_progress = 0.0;
                        crossfade_frames_decoded = 0;
                        pending_promotion = None;
                        atomics.cancel_track_transition();
                        dsp.reset_state();
                        match deck.seek_ms(position_ms) {
                            Ok(actual_ms) => {
                                flush_ringbuf_and_reset_clock(
                                    &atomics,
                                    actual_ms,
                                    device.sample_rate,
                                );
                                total_samples_pushed = 0;
                                pending_first_frame_base_ms = Some(actual_ms);
                                let _ = reply.send(Ok(actual_ms));
                            }
                            Err(err) => {
                                let _ = reply.send(Err(err));
                            }
                        }
                    } else {
                        let _ = reply.send(Err(CoreError::InvalidInput(
                            "No active deck to seek".to_string(),
                        )));
                    }
                }
                DecoderCommand::SetCrossfade(secs) => {
                    dsp.crossfade = CrossfadeConfig::new(secs);
                }
                DecoderCommand::UpdateDsp(new_settings) => {
                    dsp.apply_settings(&new_settings);
                }
                DecoderCommand::SwapOutput {
                    producer: new_prod,
                    device: new_dev,
                } => {
                    // The previous ringbuf is discarded on device swap; commit any pending promotion
                    // or preserve the current track's elapsed position under the new sample rate.
                    if let Some(promo) = pending_promotion.take() {
                        atomics.reset_clock(promo.base_ms, new_dev.sample_rate as u64);
                        commit_promotion(promo);
                    } else {
                        let elapsed_ms = atomics.position_ms();
                        atomics.reset_clock(elapsed_ms, new_dev.sample_rate as u64);
                    }
                    total_samples_pushed = 0;
                    dsp.set_sample_rate(new_dev.sample_rate);
                    producer = new_prod;
                    device = new_dev;
                }
                DecoderCommand::Stop => {
                    active_deck = None;
                    standby_deck = None;
                    crossfade_active = false;
                    crossfade_progress = 0.0;
                    crossfade_frames_decoded = 0;
                    pending_promotion = None;
                    pending_first_frame_base_ms = None;
                    total_samples_pushed = 0;
                    atomics.cancel_track_transition();
                    dsp.reset_state();
                    dsp.set_track_loudness_db(None);
                }
                DecoderCommand::Shutdown => return,
            }
        }

        // If no active deck, sleep briefly waiting for commands.
        if active_deck.is_none() {
            match cmd_rx.recv_timeout(Duration::from_millis(20)) {
                Ok(DecoderCommand::Shutdown) => return,
                Ok(cmd) => {
                    // Handle immediate command on next iteration by matching inline:
                    match cmd {
                        DecoderCommand::LoadActive {
                            spec,
                            track,
                            rt_handle,
                            start_position_ms,
                            reply,
                        } => {
                            crossfade_active = false;
                            crossfade_progress = 0.0;
                            crossfade_frames_decoded = 0;
                            pending_promotion = None;
                            atomics.cancel_track_transition();
                            match DecodedDeck::open(&spec, track, rt_handle.as_ref()) {
                                Ok(mut deck) => {
                                    let info = deck.format_info.clone();
                                    let dur = deck.duration_ms().unwrap_or(0);
                                    let actual_start_ms =
                                        match start_position_ms.filter(|&ms| ms > 0) {
                                            Some(target_ms) => deck.seek_ms(target_ms).unwrap_or(0),
                                            None => 0,
                                        };
                                    flush_ringbuf_and_reset_clock(
                                        &atomics,
                                        actual_start_ms,
                                        device.sample_rate,
                                    );
                                    total_samples_pushed = 0;
                                    pending_first_frame_base_ms = Some(actual_start_ms);
                                    dsp.reset_state();
                                    dsp.set_track_loudness_db(deck.loudness_db);
                                    active_deck = Some(deck);
                                    let _ = reply.send(Ok((info, dur, actual_start_ms)));
                                }
                                Err(e) => {
                                    pending_first_frame_base_ms = None;
                                    let _ = reply.send(Err(e));
                                }
                            }
                        }
                        DecoderCommand::PrebufferStandby {
                            spec,
                            track,
                            rt_handle,
                            reply,
                        } => match DecodedDeck::open(&spec, track, rt_handle.as_ref()) {
                            Ok(deck) => {
                                let info = deck.format_info.clone();
                                standby_deck = Some(deck);
                                let _ = reply.send(Ok(info));
                            }
                            Err(e) => {
                                let _ = reply.send(Err(e));
                            }
                        },
                        DecoderCommand::PromoteStandbyIfMatches { video_id, reply } => {
                            let matches = standby_deck
                                .as_ref()
                                .is_some_and(|d| d.track.video_id == video_id);
                            if matches {
                                if let Some(next_deck) = standby_deck.take() {
                                    let track = next_deck.track.clone();
                                    let info = next_deck.format_info.clone();
                                    let dur = next_deck.duration_ms().unwrap_or(0);
                                    crossfade_active = false;
                                    crossfade_progress = 0.0;
                                    crossfade_frames_decoded = 0;
                                    pending_promotion = None;
                                    flush_ringbuf_and_reset_clock(&atomics, 0, device.sample_rate);
                                    total_samples_pushed = 0;
                                    pending_first_frame_base_ms = Some(0);
                                    dsp.reset_state();
                                    dsp.set_track_loudness_db(next_deck.loudness_db);
                                    active_deck = Some(next_deck);
                                    let _ = reply.send(Some((track, info, dur)));
                                } else {
                                    let _ = reply.send(None);
                                }
                            } else {
                                let _ = reply.send(None);
                            }
                        }
                        DecoderCommand::ClearStandby => {
                            standby_deck = None;
                        }
                        DecoderCommand::SetCrossfade(secs) => {
                            dsp.crossfade = CrossfadeConfig::new(secs);
                        }
                        DecoderCommand::UpdateDsp(new_settings) => {
                            dsp.apply_settings(&new_settings);
                        }
                        DecoderCommand::SwapOutput {
                            producer: new_prod,
                            device: new_dev,
                        } => {
                            atomics.reset_clock(0, new_dev.sample_rate as u64);
                            total_samples_pushed = 0;
                            dsp.set_sample_rate(new_dev.sample_rate);
                            producer = new_prod;
                            device = new_dev;
                        }
                        DecoderCommand::Seek { reply, .. } => {
                            let _ = reply.send(Err(CoreError::InvalidInput(
                                "No active deck to seek".to_string(),
                            )));
                        }
                        DecoderCommand::Stop => {
                            standby_deck = None;
                        }
                        DecoderCommand::Shutdown => return,
                    }
                }
                Err(_) => continue,
            }
            continue;
        }

        // Keep the ring buffer topped up without busy-spinning.
        let free_samples = producer.vacant_len();
        let needed_samples = block_frames * device.channels;
        if free_samples < needed_samples {
            thread::sleep(Duration::from_millis(4));
            continue;
        }

        let deck = active_deck.as_mut().unwrap();

        // Check whether Equal-Power Crossfade should engage with Standby Deck.
        if !crossfade_active
            && pending_promotion.is_none()
            && dsp.crossfade.seconds > 0.05
            && standby_deck.is_some()
        {
            if let Some(rem_secs) = deck.remaining_seconds() {
                if rem_secs <= dsp.crossfade.seconds {
                    crossfade_active = true;
                    crossfade_progress = 0.0;
                    crossfade_frames_decoded = 0;
                }
            }
        }

        match deck.read_adapted_samples(
            &mut active_buf,
            block_frames,
            device.sample_rate,
            device.channels,
        ) {
            Ok(0) => {
                // If an earlier track's transition boundary has not yet exited the cpal callback,
                // wait briefly so its TrackPromoted event commits in order before handling this EOF.
                if pending_promotion.is_some() {
                    thread::sleep(Duration::from_millis(4));
                    continue;
                }

                // Active deck reached EOF: promote Standby Deck seamlessly (gapless / crossfade end).
                if let Some(next_deck) = standby_deck.take() {
                    let next_track = next_deck.track.clone();
                    let next_format = next_deck.format_info.clone();
                    let next_dur = next_deck.duration_ms().unwrap_or(0);
                    let next_base_ms = if crossfade_active && crossfade_frames_decoded > 0 {
                        crossfade_frames_decoded.saturating_mul(1000)
                            / (device.sample_rate.max(1) as u64)
                    } else {
                        0
                    };
                    dsp.reset_state();
                    dsp.set_track_loudness_db(next_deck.loudness_db);
                    active_deck = Some(next_deck);
                    crossfade_active = false;
                    crossfade_progress = 0.0;
                    crossfade_frames_decoded = 0;
                    pending_first_frame_base_ms = None;

                    // Arm exact sample-boundary transition on the ring buffer:
                    // `played_frames` resets to 0 and `active_sample_rate` commits atomically
                    // inside the `cpal` callback at the exact sample where the new track begins.
                    atomics.arm_track_transition(
                        total_samples_pushed,
                        device.sample_rate as u64,
                        next_base_ms,
                    );
                    pending_promotion = Some(PendingTrackPromotion {
                        track: next_track,
                        format: next_format,
                        duration_ms: next_dur,
                        base_ms: next_base_ms,
                    });
                } else if repeat_one.load(Ordering::Relaxed) {
                    // Wait until the ring buffer drains, then seamlessly loop the current track.
                    if producer.occupied_len() == 0 {
                        if deck.seek_ms(0).is_ok() {
                            atomics.reset_clock(0, device.sample_rate as u64);
                            total_samples_pushed = 0;
                            pending_first_frame_base_ms = Some(0);
                            let st_snapshot = {
                                let mut st = state.write().expect("playback state lock poisoned");
                                st.position_ms = 0;
                                st.status = PlaybackStatus::Playing;
                                st.clone()
                            };
                            emit(AudioPipelineEvent::TrackReplayed(st_snapshot));
                        } else {
                            active_deck = None;
                            crossfade_active = false;
                            crossfade_frames_decoded = 0;
                            atomics.is_paused.store(true, Ordering::Relaxed);
                            atomics.reset_clock(0, device.sample_rate as u64);
                            total_samples_pushed = 0;
                            let st_snapshot = {
                                let mut st = state.write().expect("playback state lock poisoned");
                                st.status = PlaybackStatus::Stopped;
                                st.position_ms = 0;
                                st.clone()
                            };
                            emit(AudioPipelineEvent::TrackEnded(st_snapshot));
                        }
                    } else {
                        thread::sleep(Duration::from_millis(10));
                    }
                } else {
                    // Wait until the ring buffer drains to the speaker before marking Stopped.
                    if producer.occupied_len() == 0 {
                        active_deck = None;
                        crossfade_active = false;
                        crossfade_frames_decoded = 0;
                        atomics.is_paused.store(true, Ordering::Relaxed);
                        atomics.reset_clock(0, device.sample_rate as u64);
                        total_samples_pushed = 0;
                        let st_snapshot = {
                            let mut st = state.write().expect("playback state lock poisoned");
                            st.status = PlaybackStatus::Stopped;
                            st.position_ms = 0;
                            st.clone()
                        };
                        emit(AudioPipelineEvent::TrackEnded(st_snapshot));
                    } else {
                        thread::sleep(Duration::from_millis(10));
                    }
                }
            }
            Ok(_) => {
                let to_push: &[f32] = if crossfade_active && standby_deck.is_some() {
                    let sb = standby_deck.as_mut().unwrap();
                    let frames_read = active_buf.len() / device.channels.max(1);
                    let standby_samples_read = sb
                        .read_adapted_samples(
                            &mut standby_buf,
                            frames_read.max(1),
                            device.sample_rate,
                            device.channels,
                        )
                        .unwrap_or(0);
                    crossfade_frames_decoded = crossfade_frames_decoded
                        .saturating_add((standby_samples_read / device.channels.max(1)) as u64);
                    let total_xfade_frames =
                        (dsp.crossfade.seconds * device.sample_rate as f32).max(1.0);
                    let step = 1.0 / total_xfade_frames;
                    dsp.mix_crossfade_interleaved(
                        &active_buf,
                        &standby_buf,
                        &mut mixed_buf,
                        device.channels,
                        crossfade_progress,
                        step,
                    );
                    crossfade_progress =
                        (crossfade_progress + frames_read as f32 * step).min(1.0);
                    &mixed_buf
                } else {
                    // Zero-Touch Bypass when no DSP stage is active.
                    let (kept_samples, skipped_frames) =
                        dsp.process_buffer_in_place(&mut active_buf, device.channels);
                    if skipped_frames > 0 {
                        if pending_promotion.is_some() {
                            let skipped_ms = skipped_frames.saturating_mul(1000)
                                / (device.sample_rate.max(1) as u64);
                            atomics
                                .pending_base_ms
                                .fetch_add(skipped_ms, Ordering::AcqRel);
                        } else {
                            atomics.add_skipped_frames(skipped_frames);
                        }
                    }
                    if kept_samples == 0 {
                        continue;
                    }
                    &active_buf[..kept_samples]
                };

                // Reset sample-accurate clock right when the first real PCM frame of a freshly
                // flushed track or seek position (after Opus pre-skip / HTTP buffering) enters
                // the empty ringbuf.
                if !to_push.is_empty() {
                    if let Some(base_ms) = pending_first_frame_base_ms.take() {
                        atomics.reset_clock(base_ms, device.sample_rate as u64);
                        total_samples_pushed = 0;
                    }
                }

                let mut pushed = 0usize;
                let mut stalled_iters = 0u32;
                while pushed < to_push.len() {
                    let n = producer.push_slice(&to_push[pushed..]);
                    if n > 0 {
                        pushed += n;
                        stalled_iters = 0;
                    } else {
                        if atomics.device_invalidated.load(Ordering::Acquire) || stalled_iters > 60 {
                            break;
                        }
                        stalled_iters += 1;
                        thread::sleep(Duration::from_millis(2));
                    }
                }
                total_samples_pushed = total_samples_pushed.saturating_add(pushed as u64);
            }
            Err(e) => {
                let last_pos_ms = atomics.position_ms();
                let recoverable = matches!(e, CoreError::AudioDecode(_) | CoreError::Network(_));

                active_deck = None;
                crossfade_active = false;
                crossfade_frames_decoded = 0;
                pending_promotion = None;
                atomics.is_paused.store(true, Ordering::Relaxed);
                atomics.reset_clock(last_pos_ms, device.sample_rate as u64);
                total_samples_pushed = 0;
                let st_snapshot = {
                    let mut st = state.write().expect("playback state lock poisoned");
                    st.status = PlaybackStatus::Stopped;
                    st.position_ms = if st.duration_ms > 0 {
                        last_pos_ms.min(st.duration_ms)
                    } else {
                        last_pos_ms
                    };
                    st.clone()
                };
                emit(AudioPipelineEvent::Error {
                    message: e.to_string(),
                    state: st_snapshot,
                    recoverable,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::QueueTier;

    fn sample_track(duration_ms: u64) -> Track {
        Track {
            video_id: "vid_sync_1".to_string(),
            title: "Blinding Lights".to_string(),
            artist: "The Weeknd".to_string(),
            artists: Vec::new(),
            album_id: None,
            album_name: Some("After Hours".to_string()),
            duration_ms: Some(duration_ms),
            thumbnail_url: None,
            is_video: false,
            is_explicit: Some(false),
            queue_tier: QueueTier::Context,
            queue_entry_id: None,
            playback_source: Some("YouTube Music".to_string()),
        }
    }

    #[test]
    fn test_pause_resume_and_crossfade_preserve_atomic_position_ms() {
        let engine = AudioEngine::new();
        engine.set_track_metadata(sample_track(180_000), None);
        let playing = engine.play();
        assert_eq!(playing.status, PlaybackStatus::Playing);
        assert_eq!(playing.position_ms, 0);

        // Simulate 42 seconds of playback at the default 48 kHz sample rate.
        engine.atomics.add_skipped_frames(48_000 * 42);
        assert_eq!(engine.position_ms(), 42_000);

        // Pausing must emit the live atomic position rather than stale 0.
        let paused = engine.pause();
        assert_eq!(paused.status, PlaybackStatus::Paused);
        assert_eq!(paused.position_ms, 42_000);
        assert!(engine.atomics.is_paused.load(Ordering::Acquire));

        // Resuming via toggle_playback must also keep 42_000 ms.
        let resumed = engine.toggle_playback();
        assert_eq!(resumed.status, PlaybackStatus::Playing);
        assert_eq!(resumed.position_ms, 42_000);
        assert!(!engine.atomics.is_paused.load(Ordering::Acquire));

        // Advance another 15 seconds (to 57_000 ms) and test set_crossfade_seconds + toggle_playback.
        engine.atomics.add_skipped_frames(48_000 * 15);
        assert_eq!(engine.position_ms(), 57_000);

        let xfade_state = engine.set_crossfade_seconds(3.0);
        assert_eq!(xfade_state.position_ms, 57_000);

        let paused_again = engine.toggle_playback();
        assert_eq!(paused_again.status, PlaybackStatus::Paused);
        assert_eq!(paused_again.position_ms, 57_000);
        assert!(engine.atomics.is_paused.load(Ordering::Acquire));
    }

    #[test]
    fn test_pause_after_seek_reflects_advanced_frames_and_clamps_to_duration() {
        let engine = AudioEngine::new();
        engine.set_track_metadata(sample_track(100_000), None);
        engine.play();

        let sought = engine.seek_to(30_000).expect("seek should succeed");
        assert_eq!(sought.position_ms, 30_000);

        // Advance 12 seconds after the seek (to 42_000 ms).
        engine.atomics.add_skipped_frames(48_000 * 12);
        let paused = engine.pause();
        assert_eq!(paused.position_ms, 42_000);

        // Resuming and advancing beyond track duration clamps to duration_ms.
        let resumed = engine.play();
        assert_eq!(resumed.position_ms, 42_000);
        engine.atomics.add_skipped_frames(48_000 * 80);
        let clamped_pause = engine.pause();
        assert_eq!(clamped_pause.position_ms, 100_000);
    }
}
