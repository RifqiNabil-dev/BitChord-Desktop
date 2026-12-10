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

/// Shared lock-free atomics read directly inside the real-time `cpal` audio callback.
///
/// # Real-Time Safety Contract
/// Every field is an atomic primitive; reading or updating these NEVER allocates,
/// NEVER locks a mutex, and NEVER performs I/O.
pub struct RealtimeAudioAtomics {
    pub played_frames: AtomicU64,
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
            is_paused: AtomicBool::new(true),
            is_muted: AtomicBool::new(false),
            flush_requested: AtomicBool::new(false),
            device_invalidated: AtomicBool::new(false),
            volume_bits: AtomicU32::new(1.0_f32.to_bits()),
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
                    atomics.played_frames.store(0, Ordering::Release);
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
                    let frames = (popped / channels) as u64;
                    atomics.played_frames.fetch_add(frames, Ordering::Relaxed);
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
                    atomics.played_frames.store(0, Ordering::Release);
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
                    let frames = (popped_samples / channels) as u64;
                    atomics.played_frames.fetch_add(frames, Ordering::Relaxed);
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
                    atomics.played_frames.store(0, Ordering::Release);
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
                    let frames = (popped_samples / channels) as u64;
                    atomics.played_frames.fetch_add(frames, Ordering::Relaxed);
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
