use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, SampleFormat, Stream, StreamConfig};
use ringbuf::traits::{Consumer, Split};
use ringbuf::HeapRb;

use crate::error::{CoreError, CoreResult};
use crate::models::AudioOutputDevice;

/// Lists all active WASAPI / system audio output devices available via `cpal`.
pub fn list_output_devices() -> CoreResult<Vec<AudioOutputDevice>> {
    let host = cpal::default_host();
    let default_name = host.default_output_device().and_then(|d| d.name().ok());

    let devices_iter = host.output_devices().map_err(|e| {
        CoreError::AudioOutput(format!("Failed to enumerate audio output devices: {e}"))
    })?;

    let mut seen = HashSet::new();
    let mut result = Vec::new();
    for device in devices_iter {
        let Ok(name) = device.name() else {
            continue;
        };
        let trimmed = name.trim();
        if trimmed.is_empty() || !seen.insert(trimmed.to_string()) {
            continue;
        }
        let cfg = device.default_output_config().ok();
        let is_default = default_name.as_deref() == Some(trimmed);
        // Skip endpoints that cannot provide an output config unless marked default.
        if cfg.is_none() && !is_default {
            continue;
        }
        result.push(AudioOutputDevice {
            name: trimmed.to_string(),
            is_default,
            sample_rate_hz: cfg.as_ref().map(|c| c.sample_rate().0),
            channels: cfg.as_ref().map(|c| c.channels()),
        });
    }

    // Put the Windows default device first, followed by alphabetical order.
    result.sort_by(|a, b| {
        b.is_default
            .cmp(&a.is_default)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    Ok(result)
}

fn find_cpal_output_device(
    host: &cpal::Host,
    preferred_name: Option<&str>,
    allow_fallback_to_default: bool,
) -> CoreResult<Device> {
    if let Some(target) = preferred_name.map(str::trim).filter(|s| !s.is_empty()) {
        if let Ok(devices) = host.output_devices() {
            for dev in devices {
                if dev.name().ok().as_deref().map(str::trim) == Some(target) {
                    return Ok(dev);
                }
            }
        }
        if !allow_fallback_to_default {
            return Err(CoreError::AudioOutput(format!(
                "Audio output device not found: {target}"
            )));
        }
        tracing::warn!(
            device = %target,
            "Saved audio output device not found; falling back to Windows default output device"
        );
    }

    host.default_output_device().ok_or_else(|| {
        CoreError::AudioOutput("No default audio output device available".to_string())
    })
}

/// Negotiated WASAPI / default audio device output parameters.
#[derive(Debug, Clone, Copy)]
pub struct OutputDeviceInfo {
    pub sample_rate: u32,
    pub channels: usize,
}

enum OutputControlCommand {
    SwitchDevice {
        device_name: Option<String>,
        reply: mpsc::Sender<CoreResult<OutputDeviceInfo>>,
    },
    Shutdown,
}

/// Bit layout for lock-free packed `(active_sample_rate_hz, played_frames)` in a single `AtomicU64`.
/// - Upper 20 bits: `active_sample_rate_hz` (up to 1,048,575 Hz, covering 44.1kHz–768kHz PCM/DSD).
/// - Lower 44 bits: `played_frames` (up to ~1.45 years of continuous playback at 384 kHz).
const CLOCK_FRAME_BITS: u32 = 44;
const CLOCK_FRAME_MASK: u64 = (1u64 << CLOCK_FRAME_BITS) - 1;
const CLOCK_MAX_SAMPLE_RATE: u64 = (1u64 << (64 - CLOCK_FRAME_BITS)) - 1;
const DEFAULT_SAMPLE_RATE_HZ: u64 = 48_000;

#[inline]
fn pack_clock(sample_rate_hz: u64, played_frames: u64) -> u64 {
    let sr = sample_rate_hz.clamp(1, CLOCK_MAX_SAMPLE_RATE);
    (sr << CLOCK_FRAME_BITS) | (played_frames & CLOCK_FRAME_MASK)
}

#[inline]
fn unpack_clock(packed: u64) -> (u64, u64) {
    let sr = (packed >> CLOCK_FRAME_BITS).max(1);
    let frames = packed & CLOCK_FRAME_MASK;
    (sr, frames)
}

/// Shared lock-free atomics read directly inside the real-time `cpal` audio callback.
///
/// # Real-Time Safety Contract
/// Every field is an atomic primitive; reading or updating these NEVER allocates,
/// NEVER locks a mutex, and NEVER performs I/O.
pub struct RealtimeAudioAtomics {
    pub played_frames: AtomicU64,
    /// Authoritative output sample rate (Hz) paired with `played_frames`.
    pub active_sample_rate: AtomicU64,
    /// Baseline track position in milliseconds (e.g. after seek or crossfade handoff).
    pub seek_base_ms: AtomicU64,
    /// Single-word packed `(active_sample_rate, played_frames)` so readers never observe
    /// a torn sample rate / frame count pair across track or device transitions.
    clock_packed: AtomicU64,
    /// Monotonic count of interleaved samples popped by the `cpal` callback since last flush.
    pub consumed_samples: AtomicU64,
    /// Exact interleaved sample index in the ring buffer where the next track's first sample
    /// begins (`u64::MAX` when no automatic transition is armed).
    pub transition_boundary_sample: AtomicU64,
    /// Sample rate (Hz) committed atomically with `played_frames = 0` at `transition_boundary_sample`.
    pub pending_sample_rate: AtomicU64,
    /// Baseline position (ms) committed at `transition_boundary_sample` (`0` for gapless).
    pub pending_base_ms: AtomicU64,
    /// Raised to `true` by the `cpal` callback the instant `transition_boundary_sample` is crossed.
    pub transition_committed: AtomicBool,
    pub is_paused: AtomicBool,
    pub is_muted: AtomicBool,
    pub flush_requested: AtomicBool,
    pub device_invalidated: AtomicBool,
    pub volume_bits: AtomicU32,
}

impl RealtimeAudioAtomics {
    pub fn new() -> Self {
        Self {
            played_frames: AtomicU64::new(0),
            active_sample_rate: AtomicU64::new(DEFAULT_SAMPLE_RATE_HZ),
            seek_base_ms: AtomicU64::new(0),
            clock_packed: AtomicU64::new(pack_clock(DEFAULT_SAMPLE_RATE_HZ, 0)),
            consumed_samples: AtomicU64::new(0),
            transition_boundary_sample: AtomicU64::new(u64::MAX),
            pending_sample_rate: AtomicU64::new(DEFAULT_SAMPLE_RATE_HZ),
            pending_base_ms: AtomicU64::new(0),
            transition_committed: AtomicBool::new(false),
            is_paused: AtomicBool::new(true),
            is_muted: AtomicBool::new(false),
            flush_requested: AtomicBool::new(false),
            device_invalidated: AtomicBool::new(false),
            volume_bits: AtomicU32::new(1.0_f32.to_bits()),
        }
    }

    /// Reads `(active_sample_rate_hz, played_frames)` atomically in a single load.
    #[inline]
    pub fn read_clock(&self) -> (u64, u64) {
        unpack_clock(self.clock_packed.load(Ordering::Acquire))
    }

    /// Computes sample-accurate playback position in milliseconds from the packed atomic clock.
    #[inline]
    pub fn position_ms(&self) -> u64 {
        let (sr, frames) = self.read_clock();
        let base = self.seek_base_ms.load(Ordering::Acquire);
        base.saturating_add((frames.saturating_mul(1000)) / sr)
    }

    /// Resets `played_frames = 0`, `seek_base_ms = base_ms`, and `active_sample_rate` atomically,
    /// clearing any armed track transition boundary.
    #[inline]
    pub fn reset_clock(&self, base_ms: u64, sample_rate_hz: u64) {
        let sr = sample_rate_hz.clamp(1, CLOCK_MAX_SAMPLE_RATE);
        self.transition_boundary_sample
            .store(u64::MAX, Ordering::Release);
        self.transition_committed.store(false, Ordering::Release);
        self.consumed_samples.store(0, Ordering::Release);
        self.seek_base_ms.store(base_ms, Ordering::Release);
        self.active_sample_rate.store(sr, Ordering::Release);
        self.played_frames.store(0, Ordering::Release);
        self.clock_packed
            .store(pack_clock(sr, 0), Ordering::Release);
    }

    /// Updates `active_sample_rate` while preserving the current `played_frames`.
    #[inline]
    pub fn set_active_sample_rate(&self, sample_rate_hz: u64) {
        let sr = sample_rate_hz.clamp(1, CLOCK_MAX_SAMPLE_RATE);
        let frames = self.played_frames.load(Ordering::Acquire);
        self.active_sample_rate.store(sr, Ordering::Release);
        self.clock_packed
            .store(pack_clock(sr, frames), Ordering::Release);
    }

    /// Advances `played_frames` for frames intentionally skipped by DSP (e.g. Skip Silence).
    #[inline]
    pub fn add_skipped_frames(&self, frames: u64) {
        if frames == 0 {
            return;
        }
        let new_played = self.played_frames.fetch_add(frames, Ordering::AcqRel) + frames;
        let sr = self.active_sample_rate.load(Ordering::Acquire).max(1);
        self.clock_packed
            .store(pack_clock(sr, new_played), Ordering::Release);
    }

    /// Arms a precise sample-boundary transition on the ring buffer.
    /// The `cpal` callback will reset `played_frames` and commit `next_sample_rate_hz`
    /// atomically at the exact callback where sample `boundary_sample` exits the ring buffer.
    #[inline]
    pub fn arm_track_transition(
        &self,
        boundary_sample: u64,
        next_sample_rate_hz: u64,
        next_base_ms: u64,
    ) {
        let sr = next_sample_rate_hz.clamp(1, CLOCK_MAX_SAMPLE_RATE);
        self.pending_sample_rate.store(sr, Ordering::Release);
        self.pending_base_ms.store(next_base_ms, Ordering::Release);
        self.transition_committed.store(false, Ordering::Release);
        self.transition_boundary_sample
            .store(boundary_sample, Ordering::Release);
    }

    /// Cancels any armed track transition (used on manual seek, stop, or explicit track load).
    #[inline]
    pub fn cancel_track_transition(&self) {
        self.transition_boundary_sample
            .store(u64::MAX, Ordering::Release);
        self.transition_committed.store(false, Ordering::Release);
    }

    /// Resets consumer-side ring buffer counters during a real-time `cpal` flush.
    #[inline]
    fn handle_flush_in_callback(&self) {
        self.consumed_samples.store(0, Ordering::Release);
        self.transition_boundary_sample
            .store(u64::MAX, Ordering::Release);
        self.transition_committed.store(false, Ordering::Release);
        let sr = self.active_sample_rate.load(Ordering::Relaxed).max(1);
        self.played_frames.store(0, Ordering::Release);
        self.clock_packed
            .store(pack_clock(sr, 0), Ordering::Release);
    }

    /// Advances the real-time sample clock by `popped_samples` consumed inside the `cpal` callback,
    /// atomically committing any armed track transition at the exact `transition_boundary_sample`.
    #[inline]
    pub fn advance_consumed_samples(&self, popped_samples: usize, channels: usize) {
        if popped_samples == 0 {
            return;
        }
        let ch = channels.max(1) as u64;
        let popped_u64 = popped_samples as u64;
        let new_consumed = self
            .consumed_samples
            .fetch_add(popped_u64, Ordering::AcqRel)
            + popped_u64;
        let boundary = self.transition_boundary_sample.load(Ordering::Acquire);
        if boundary != u64::MAX && new_consumed >= boundary {
            let overflow_frames = new_consumed.saturating_sub(boundary) / ch;
            let next_sr = self.pending_sample_rate.load(Ordering::Acquire).max(1);
            let next_base_ms = self.pending_base_ms.load(Ordering::Acquire);
            self.seek_base_ms.store(next_base_ms, Ordering::Release);
            self.active_sample_rate.store(next_sr, Ordering::Release);
            self.played_frames.store(overflow_frames, Ordering::Release);
            self.clock_packed
                .store(pack_clock(next_sr, overflow_frames), Ordering::Release);
            self.transition_boundary_sample
                .store(u64::MAX, Ordering::Release);
            self.transition_committed.store(true, Ordering::Release);
        } else {
            let frames = popped_u64 / ch;
            if frames > 0 {
                let new_played = self.played_frames.fetch_add(frames, Ordering::Relaxed) + frames;
                let sr = self.active_sample_rate.load(Ordering::Relaxed).max(1);
                self.clock_packed
                    .store(pack_clock(sr, new_played), Ordering::Release);
            }
        }
    }

    #[inline]
    pub fn volume(&self) -> f32 {
        f32::from_bits(self.volume_bits.load(Ordering::Relaxed))
    }

    #[inline]
    pub fn set_volume(&self, vol: f32) {
        self.volume_bits
            .store(vol.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }
}

impl Default for RealtimeAudioAtomics {
    fn default() -> Self {
        Self::new()
    }
}

/// Owns the `cpal::Stream` on a dedicated OS thread so `AudioEngine` stays `Send + Sync`.
pub struct WasapiOutputHandle {
    pub info: OutputDeviceInfo,
    cmd_tx: Option<mpsc::Sender<OutputControlCommand>>,
    thread: Option<JoinHandle<()>>,
}

impl WasapiOutputHandle {
    /// Starts the `cpal` output stream consuming lock-free from `consumer`, and automatically
    /// rebuilds the WASAPI stream whenever Windows invalidates the audio device or format
    /// (e.g. changing 48kHz -> 96kHz or switching headphones/speakers).
    pub fn start<F>(
        consumer: ringbuf::HeapCons<f32>,
        atomics: Arc<RealtimeAudioAtomics>,
        ring_capacity_samples: usize,
        preferred_device_name: Option<String>,
        on_rebuilt: F,
    ) -> CoreResult<Self>
    where
        F: Fn(ringbuf::HeapProd<f32>, OutputDeviceInfo) + Send + 'static,
    {
        let (init_tx, init_rx) = mpsc::channel::<CoreResult<OutputDeviceInfo>>();
        let (cmd_tx, cmd_rx) = mpsc::channel::<OutputControlCommand>();

        let thread = thread::Builder::new()
            .name("bitchord-wasapi-out".to_string())
            .spawn(move || {
                let mut preferred_device = preferred_device_name
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned);

                let (mut stream, mut info, mut active_device_name) = match build_cpal_stream(
                    consumer,
                    Arc::clone(&atomics),
                    preferred_device.as_deref(),
                    true,
                ) {
                    Ok(triple) => triple,
                    Err(e) => {
                        let _ = init_tx.send(Err(e));
                        return;
                    }
                };
                if let Err(e) = stream.play() {
                    let _ = init_tx.send(Err(CoreError::AudioOutput(format!(
                        "Failed to start WASAPI output stream: {e}"
                    ))));
                    return;
                }
                tracing::info!(
                    device = %active_device_name,
                    sample_rate = info.sample_rate,
                    channels = info.channels,
                    "WASAPI output stream started"
                );
                let _ = init_tx.send(Ok(info));

                // Supervise the stream: wake immediately on control commands (SwitchDevice /
                // Shutdown), poll every 120ms for lock-free WASAPI invalidation events, and
                // check every ~600ms if the Windows default output device changed when using
                // System Default (`preferred_device.is_none()`).
                let mut poll_ticks: u32 = 0;
                loop {
                    match cmd_rx.recv_timeout(Duration::from_millis(120)) {
                        Ok(OutputControlCommand::Shutdown)
                        | Err(mpsc::RecvTimeoutError::Disconnected) => {
                            drop(stream);
                            return;
                        }
                        Ok(OutputControlCommand::SwitchDevice { device_name, reply }) => {
                            let next_preferred = device_name
                                .as_deref()
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .map(ToOwned::to_owned);

                            // Validate that the requested device exists BEFORE dropping the active stream.
                            let host = cpal::default_host();
                            if let Err(err) =
                                find_cpal_output_device(&host, next_preferred.as_deref(), false)
                            {
                                let _ = reply.send(Err(err));
                                continue;
                            }

                            tracing::info!(
                                from = %active_device_name,
                                to = %next_preferred.as_deref().unwrap_or("<Windows Default>"),
                                "Switching WASAPI output device dynamically..."
                            );
                            drop(stream);

                            let rb = HeapRb::<f32>::new(ring_capacity_samples.max(1024));
                            let (new_prod, new_cons) = rb.split();
                            match build_cpal_stream(
                                new_cons,
                                Arc::clone(&atomics),
                                next_preferred.as_deref(),
                                false,
                            ) {
                                Ok((new_stream, new_info, new_name)) => {
                                    if let Err(e) = new_stream.play() {
                                        let err = CoreError::AudioOutput(format!(
                                            "Failed to start switched WASAPI stream: {e}"
                                        ));
                                        let _ = reply.send(Err(err));
                                        // Attempt to restore previous device stream so playback isn't dead.
                                        let rb_fb =
                                            HeapRb::<f32>::new(ring_capacity_samples.max(1024));
                                        let (fb_prod, fb_cons) = rb_fb.split();
                                        if let Ok((fb_stream, fb_info, fb_name)) =
                                            build_cpal_stream(
                                                fb_cons,
                                                Arc::clone(&atomics),
                                                preferred_device.as_deref(),
                                                true,
                                            )
                                        {
                                            let _ = fb_stream.play();
                                            on_rebuilt(fb_prod, fb_info);
                                            stream = fb_stream;
                                            info = fb_info;
                                            active_device_name = fb_name;
                                            continue;
                                        }
                                        return;
                                    }
                                    on_rebuilt(new_prod, new_info);
                                    tracing::info!(
                                        device = %new_name,
                                        sample_rate = new_info.sample_rate,
                                        channels = new_info.channels,
                                        "Switched WASAPI output device seamlessly"
                                    );
                                    stream = new_stream;
                                    info = new_info;
                                    active_device_name = new_name;
                                    preferred_device = next_preferred;
                                    let _ = reply.send(Ok(new_info));
                                }
                                Err(err) => {
                                    let _ = reply.send(Err(err));
                                    let rb_fb = HeapRb::<f32>::new(ring_capacity_samples.max(1024));
                                    let (fb_prod, fb_cons) = rb_fb.split();
                                    if let Ok((fb_stream, fb_info, fb_name)) = build_cpal_stream(
                                        fb_cons,
                                        Arc::clone(&atomics),
                                        preferred_device.as_deref(),
                                        true,
                                    ) {
                                        let _ = fb_stream.play();
                                        on_rebuilt(fb_prod, fb_info);
                                        stream = fb_stream;
                                        info = fb_info;
                                        active_device_name = fb_name;
                                        continue;
                                    }
                                    return;
                                }
                            }
                            continue;
                        }
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                    }

                    poll_ticks = poll_ticks.wrapping_add(1);
                    let invalidated = atomics.device_invalidated.swap(false, Ordering::AcqRel);
                    let default_changed =
                        if !invalidated && preferred_device.is_none() && poll_ticks % 5 == 0 {
                            cpal::default_host()
                                .default_output_device()
                                .and_then(|d| d.name().ok())
                                .is_some_and(|name| name != active_device_name)
                        } else {
                            false
                        };

                    if !invalidated && !default_changed {
                        continue;
                    }

                    if default_changed {
                        let next_name = cpal::default_host()
                            .default_output_device()
                            .and_then(|d| d.name().ok())
                            .unwrap_or_else(|| "<unknown>".to_string());
                        tracing::info!(
                            from = %active_device_name,
                            to = %next_name,
                            "Windows default audio output device changed; switching stream..."
                        );
                    } else {
                        tracing::warn!(
                            device = %active_device_name,
                            old_sample_rate = info.sample_rate,
                            old_channels = info.channels,
                            "WASAPI output stream invalidated (Windows audio format or device changed); rebuilding..."
                        );
                    }
                    drop(stream);

                    // Retry briefly while Windows finishes reconfiguring the audio endpoint.
                    let mut rebuilt: Option<(Stream, OutputDeviceInfo, String)> = None;
                    for attempt in 0u32..12 {
                        if attempt > 0 {
                            match cmd_rx.recv_timeout(Duration::from_millis(180)) {
                                Ok(OutputControlCommand::Shutdown)
                                | Err(mpsc::RecvTimeoutError::Disconnected) => return,
                                Ok(OutputControlCommand::SwitchDevice { reply, .. }) => {
                                    let _ = reply.send(Err(CoreError::AudioOutput(
                                        "Audio device is currently recovering; please retry".to_string(),
                                    )));
                                }
                                Err(mpsc::RecvTimeoutError::Timeout) => {}
                            }
                        }
                        let rb = HeapRb::<f32>::new(ring_capacity_samples.max(1024));
                        let (new_prod, new_cons) = rb.split();
                        match build_cpal_stream(
                            new_cons,
                            Arc::clone(&atomics),
                            preferred_device.as_deref(),
                            true,
                        ) {
                            Ok((new_stream, new_info, new_name)) => {
                                if let Err(e) = new_stream.play() {
                                    tracing::warn!(%e, attempt, "Failed to start rebuilt WASAPI stream");
                                    continue;
                                }
                                on_rebuilt(new_prod, new_info);
                                tracing::info!(
                                    device = %new_name,
                                    sample_rate = new_info.sample_rate,
                                    channels = new_info.channels,
                                    "WASAPI output stream recovered seamlessly"
                                );
                                rebuilt = Some((new_stream, new_info, new_name));
                                break;
                            }
                            Err(e) => {
                                tracing::warn!(%e, attempt, "Waiting for Windows audio output device...");
                            }
                        }
                    }

                    match rebuilt {
                        Some((new_stream, new_info, new_name)) => {
                            stream = new_stream;
                            info = new_info;
                            active_device_name = new_name;
                        }
                        None => {
                            tracing::error!("Failed to recover WASAPI output stream after device change");
                            return;
                        }
                    }
                }
            })
            .map_err(|e| {
                CoreError::AudioOutput(format!("Failed to spawn audio output thread: {e}"))
            })?;

        let info = init_rx.recv().map_err(|_| {
            CoreError::AudioOutput("Audio output thread terminated unexpectedly".to_string())
        })??;

        Ok(Self {
            info,
            cmd_tx: Some(cmd_tx),
            thread: Some(thread),
        })
    }

    /// Dynamically switches the active WASAPI output device without restarting the app.
    /// Passing `None` switches back to the Windows System Default output device.
    pub fn set_output_device(&mut self, device_name: Option<String>) -> CoreResult<OutputDeviceInfo> {
        let tx = self.cmd_tx.as_ref().ok_or_else(|| {
            CoreError::AudioOutput("Audio output supervisor thread is not running".to_string())
        })?;
        let (reply_tx, reply_rx) = mpsc::channel();
        tx.send(OutputControlCommand::SwitchDevice {
            device_name,
            reply: reply_tx,
        })
        .map_err(|_| {
            CoreError::AudioOutput("Audio output supervisor channel closed".to_string())
        })?;
        let new_info = reply_rx.recv().map_err(|_| {
            CoreError::AudioOutput("Audio output supervisor dropped switch reply".to_string())
        })??;
        self.info = new_info;
        Ok(new_info)
    }
}

impl Drop for WasapiOutputHandle {
    fn drop(&mut self) {
        if let Some(tx) = self.cmd_tx.take() {
            let _ = tx.send(OutputControlCommand::Shutdown);
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

fn build_cpal_stream(
    mut consumer: ringbuf::HeapCons<f32>,
    atomics: Arc<RealtimeAudioAtomics>,
    preferred_device_name: Option<&str>,
    allow_fallback_to_default: bool,
) -> CoreResult<(Stream, OutputDeviceInfo, String)> {
    let host = cpal::default_host();
    let device = find_cpal_output_device(&host, preferred_device_name, allow_fallback_to_default)?;
    let device_name = device
        .name()
        .unwrap_or_else(|_| "Default Output".to_string());

    let default_cfg = device.default_output_config().map_err(|e| {
        CoreError::AudioOutput(format!("Failed to query default audio output config: {e}"))
    })?;

    let sample_format = default_cfg.sample_format();
    let config: StreamConfig = default_cfg.into();
    let channels = config.channels.max(1) as usize;
    let sample_rate = config.sample_rate.0;

    let err_atomics = Arc::clone(&atomics);
    let err_fn = move |_err: cpal::StreamError| {
        // 100% Real-Time Safe: lock-free atomic store only (signals supervisor thread to rebuild).
        err_atomics.device_invalidated.store(true, Ordering::Release);
    };

    let stream = match sample_format {
        SampleFormat::F32 => device.build_output_stream(
            &config,
            move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                // 100% Real-Time Safe: zero allocs, zero mutex locks, zero I/O.
                if atomics.flush_requested.swap(false, Ordering::AcqRel) {
                    consumer.clear();
                    atomics.handle_flush_in_callback();
                    data.fill(0.0);
                    return;
                }
                if atomics.is_paused.load(Ordering::Relaxed) {
                    data.fill(0.0);
                    return;
                }
                let popped = consumer.pop_slice(data);
                if popped < data.len() {
                    data[popped..].fill(0.0);
                }
                if popped > 0 {
                    atomics.advance_consumed_samples(popped, channels);
                }
                if atomics.is_muted.load(Ordering::Relaxed) {
                    data.fill(0.0);
                } else {
                    let vol = atomics.volume();
                    if (vol - 1.0).abs() > 1e-6 {
                        for s in data.iter_mut() {
                            *s *= vol;
                        }
                    }
                }
            },
            err_fn,
            None,
        ),
        SampleFormat::I16 => device.build_output_stream(
            &config,
            move |data: &mut [i16], _: &cpal::OutputCallbackInfo| {
                if atomics.flush_requested.swap(false, Ordering::AcqRel) {
                    consumer.clear();
                    atomics.handle_flush_in_callback();
                    data.fill(0);
                    return;
                }
                if atomics.is_paused.load(Ordering::Relaxed) {
                    data.fill(0);
                    return;
                }
                let muted = atomics.is_muted.load(Ordering::Relaxed);
                let vol = if muted { 0.0 } else { atomics.volume() };
                let mut popped_samples = 0usize;
                for slot in data.iter_mut() {
                    if let Some(s) = consumer.try_pop() {
                        popped_samples += 1;
                        let scaled = (s * vol).clamp(-1.0, 1.0);
                        *slot = (scaled * i16::MAX as f32) as i16;
                    } else {
                        *slot = 0;
                    }
                }
                if popped_samples > 0 {
                    atomics.advance_consumed_samples(popped_samples, channels);
                }
            },
            err_fn,
            None,
        ),
        SampleFormat::U16 => device.build_output_stream(
            &config,
            move |data: &mut [u16], _: &cpal::OutputCallbackInfo| {
                if atomics.flush_requested.swap(false, Ordering::AcqRel) {
                    consumer.clear();
                    atomics.handle_flush_in_callback();
                    data.fill(u16::MAX / 2);
                    return;
                }
                if atomics.is_paused.load(Ordering::Relaxed) {
                    data.fill(u16::MAX / 2);
                    return;
                }
                let muted = atomics.is_muted.load(Ordering::Relaxed);
                let vol = if muted { 0.0 } else { atomics.volume() };
                let mut popped_samples = 0usize;
                for slot in data.iter_mut() {
                    if let Some(s) = consumer.try_pop() {
                        popped_samples += 1;
                        let scaled = (s * vol).clamp(-1.0, 1.0);
                        *slot = ((scaled * 0.5 + 0.5) * u16::MAX as f32) as u16;
                    } else {
                        *slot = u16::MAX / 2;
                    }
                }
                if popped_samples > 0 {
                    atomics.advance_consumed_samples(popped_samples, channels);
                }
            },
            err_fn,
            None,
        ),
        other => {
            return Err(CoreError::AudioOutput(format!(
                "Unsupported WASAPI sample format: {other:?}"
            )));
        }
    }
    .map_err(|e| CoreError::AudioOutput(format!("Failed to build WASAPI output stream: {e}")))?;

    Ok((
        stream,
        OutputDeviceInfo {
            sample_rate,
            channels,
        },
        device_name,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transition_boundary_waits_for_old_ringbuf_samples_and_switches_sample_rate_atomically() {
        let atomics = RealtimeAudioAtomics::new();
        let channels = 2usize;

        // Track 1: 44.1 kHz, user seeked to 120_000 ms, 1 second (44_100 frames = 88_200 samples) pushed.
        atomics.reset_clock(120_000, 44_100);
        // cpal has consumed 0.5s (22_050 frames = 44_100 samples); 0.5s still buffered in ringbuf.
        atomics.advance_consumed_samples(44_100, channels);
        assert_eq!(atomics.position_ms(), 120_500);
        assert_eq!(atomics.read_clock(), (44_100, 22_050));

        // Track 1 hits EOF at total_samples_pushed = 88_200. Track 2 is 48 kHz, gapless (base_ms = 0).
        atomics.arm_track_transition(88_200, 48_000, 0);

        // Next callback pops 22_050 samples (0.25s) — still Track 1!
        atomics.advance_consumed_samples(22_050, channels);
        assert!(!atomics.transition_committed.load(Ordering::Acquire));
        assert_eq!(atomics.read_clock().0, 44_100);
        assert_eq!(atomics.position_ms(), 120_750);

        // Next callback pops 24_000 samples: 22_050 remaining of Track 1 + 1_950 samples (975 frames) of Track 2!
        // Note: 22_050 + 1_950 = 24_000 samples.
        atomics.advance_consumed_samples(24_000, channels);
        assert!(atomics.transition_committed.swap(false, Ordering::AcqRel));
        assert_eq!(atomics.read_clock(), (48_000, 975));
        assert_eq!(atomics.seek_base_ms.load(Ordering::Acquire), 0);
        // 975 frames @ 48_000 Hz = 20 ms
        assert_eq!(atomics.position_ms(), (975 * 1000) / 48_000);

        // Subsequent 48_000 frames (96_000 samples) of Track 2 advance at 48 kHz (+1000 ms).
        atomics.advance_consumed_samples(96_000, channels);
        assert_eq!(atomics.read_clock(), (48_000, 48_975));
        assert_eq!(atomics.position_ms(), (48_975 * 1000) / 48_000);
    }

    #[test]
    fn multi_track_gapless_chain_has_zero_cumulative_drift() {
        let atomics = RealtimeAudioAtomics::new();
        let channels = 2usize;
        let sr = 48_000u64;
        atomics.reset_clock(0, sr);

        let mut total_pushed_samples: u64 = 0;

        // Simulate 4 consecutive gapless tracks, each 10 seconds long, with ~1.5s ringbuf lead.
        for track_idx in 0..4u64 {
            let track_frames = sr * 10;
            let track_samples = track_frames * channels as u64;
            total_pushed_samples += track_samples;

            // Consume up to 1.5s before the end of this track.
            let target_consumed = total_pushed_samples - (sr * 3 / 2) * channels as u64;
            let already = atomics.consumed_samples.load(Ordering::Acquire);
            if target_consumed > already {
                atomics.advance_consumed_samples((target_consumed - already) as usize, channels);
            }

            // EOF reached on decoder thread while 1.5s remains in ringbuf.
            atomics.arm_track_transition(total_pushed_samples, sr, 0);

            // Drain the remaining 1.5s of this track + 0.5s (24_000 frames) of the next track.
            atomics.advance_consumed_samples((sr * 2 * channels as u64) as usize, channels);

            assert!(
                atomics.transition_committed.swap(false, Ordering::AcqRel),
                "track {track_idx} transition should have committed"
            );
            assert_eq!(
                atomics.position_ms(),
                500,
                "track {} clock drifted from exact 500ms",
                track_idx + 1
            );
        }
    }
}
