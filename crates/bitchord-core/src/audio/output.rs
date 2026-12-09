use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream, StreamConfig};
use ringbuf::traits::{Consumer, Split};
use ringbuf::HeapRb;

use crate::error::{CoreError, CoreResult};

/// Negotiated WASAPI / default audio device output parameters.
#[derive(Debug, Clone, Copy)]
pub struct OutputDeviceInfo {
    pub sample_rate: u32,
    pub channels: usize,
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
    shutdown_tx: Option<mpsc::Sender<()>>,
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
        on_rebuilt: F,
    ) -> CoreResult<Self>
    where
        F: Fn(ringbuf::HeapProd<f32>, OutputDeviceInfo) + Send + 'static,
    {
        let (init_tx, init_rx) = mpsc::channel::<CoreResult<OutputDeviceInfo>>();
        let (shutdown_tx, shutdown_rx) = mpsc::channel::<()>();

        let thread = thread::Builder::new()
            .name("bitchord-wasapi-out".to_string())
            .spawn(move || {
                let (mut stream, mut info, mut active_device_name) =
                    match build_cpal_stream(consumer, Arc::clone(&atomics)) {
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

                // Supervise the stream: wake immediately on shutdown, poll every 120ms for
                // lock-free WASAPI invalidation events, and check every ~600ms if the Windows
                // default output device changed (e.g. FxSound enabled or headset switched).
                let mut poll_ticks: u32 = 0;
                loop {
                    match shutdown_rx.recv_timeout(Duration::from_millis(120)) {
                        Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                            drop(stream);
                            return;
                        }
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                    }

                    poll_ticks = poll_ticks.wrapping_add(1);
                    let invalidated = atomics.device_invalidated.swap(false, Ordering::AcqRel);
                    let default_changed = if !invalidated && poll_ticks % 5 == 0 {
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
                            match shutdown_rx.recv_timeout(Duration::from_millis(180)) {
                                Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => return,
                                Err(mpsc::RecvTimeoutError::Timeout) => {}
                            }
                        }
                        let rb = HeapRb::<f32>::new(ring_capacity_samples.max(1024));
                        let (new_prod, new_cons) = rb.split();
                        match build_cpal_stream(new_cons, Arc::clone(&atomics)) {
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
            shutdown_tx: Some(shutdown_tx),
            thread: Some(thread),
        })
    }
}

impl Drop for WasapiOutputHandle {
    fn drop(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

fn build_cpal_stream(
    mut consumer: ringbuf::HeapCons<f32>,
    atomics: Arc<RealtimeAudioAtomics>,
) -> CoreResult<(Stream, OutputDeviceInfo, String)> {
    let host = cpal::default_host();
    let device = host.default_output_device().ok_or_else(|| {
        CoreError::AudioOutput("No default audio output device available".to_string())
    })?;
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
