use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream, StreamConfig};
use ringbuf::traits::Consumer;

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
    pub volume_bits: AtomicU32,
}

impl RealtimeAudioAtomics {
    pub fn new() -> Self {
        Self {
            played_frames: AtomicU64::new(0),
            is_paused: AtomicBool::new(true),
            is_muted: AtomicBool::new(false),
            flush_requested: AtomicBool::new(false),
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
    /// Starts the `cpal` output stream consuming lock-free from `consumer`.
    pub fn start(
        consumer: ringbuf::HeapCons<f32>,
        atomics: Arc<RealtimeAudioAtomics>,
    ) -> CoreResult<Self> {
        let (init_tx, init_rx) = mpsc::channel::<CoreResult<OutputDeviceInfo>>();
        let (shutdown_tx, shutdown_rx) = mpsc::channel::<()>();

        let thread = thread::Builder::new()
            .name("bitchord-wasapi-out".to_string())
            .spawn(move || {
                match build_cpal_stream(consumer, atomics) {
                    Ok((stream, info)) => {
                        if let Err(e) = stream.play() {
                            let _ = init_tx.send(Err(CoreError::AudioOutput(format!(
                                "Failed to start WASAPI output stream: {e}"
                            ))));
                            return;
                        }
                        let _ = init_tx.send(Ok(info));
                        // Park until shutdown signal is received; stream stays alive on this thread.
                        let _ = shutdown_rx.recv();
                        drop(stream);
                    }
                    Err(e) => {
                        let _ = init_tx.send(Err(e));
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
) -> CoreResult<(Stream, OutputDeviceInfo)> {
    let host = cpal::default_host();
    let device = host.default_output_device().ok_or_else(|| {
        CoreError::AudioOutput("No default audio output device available".to_string())
    })?;

    let default_cfg = device.default_output_config().map_err(|e| {
        CoreError::AudioOutput(format!("Failed to query default audio output config: {e}"))
    })?;

    let sample_format = default_cfg.sample_format();
    let config: StreamConfig = default_cfg.into();
    let channels = config.channels.max(1) as usize;
    let sample_rate = config.sample_rate.0;

    let err_fn = |_err: cpal::StreamError| {
        // Real-time error callback: intentionally no allocation / blocking I/O.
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
    ))
}
