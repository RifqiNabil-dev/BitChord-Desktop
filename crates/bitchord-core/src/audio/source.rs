use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Cursor, Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::time::Duration;

use reqwest::header::{HeaderMap, HeaderName, HeaderValue, RANGE};
use symphonia::core::io::MediaSource;

use crate::error::{CoreError, CoreResult};

/// Default HTTP range chunk size (512 KiB — safe for all YouTube CDN clients including ANDROID_VR).
pub const DEFAULT_HTTP_CHUNK_BYTES: u64 = 512 * 1024;

/// Audio input source specification for a decoder deck.
#[derive(Debug, Clone)]
pub enum AudioSourceSpec {
    Http {
        url: String,
        headers: HashMap<String, String>,
        content_length: Option<u64>,
        source_name: String,
        claimed_bitrate_kbps: Option<u32>,
        hint_extension: Option<String>,
        loudness_db: Option<f32>,
    },
    File {
        path: PathBuf,
        source_name: String,
    },
    Memory {
        bytes: Vec<u8>,
        source_name: String,
        hint_extension: Option<String>,
    },
}

impl AudioSourceSpec {
    pub fn source_name(&self) -> &str {
        match self {
            Self::Http { source_name, .. }
            | Self::File { source_name, .. }
            | Self::Memory { source_name, .. } => source_name,
        }
    }

    pub fn hint_extension(&self) -> Option<&str> {
        match self {
            Self::Http { hint_extension, .. } | Self::Memory { hint_extension, .. } => {
                hint_extension.as_deref()
            }
            Self::File { path, .. } => path.extension().and_then(|e| e.to_str()),
        }
    }

    pub fn claimed_bitrate_kbps(&self) -> Option<u32> {
        match self {
            Self::Http {
                claimed_bitrate_kbps,
                ..
            } => *claimed_bitrate_kbps,
            _ => None,
        }
    }

    pub fn loudness_db(&self) -> Option<f32> {
        match self {
            Self::Http { loudness_db, .. } => *loudness_db,
            _ => None,
        }
    }
}

/// Buffered HTTP Range-request `MediaSource` for `symphonia` running on a dedicated OS thread.
///
/// Fetches fixed-size chunks (`Range: bytes=start-end`) via a `tokio::runtime::Handle` so it
/// needs no extra `reqwest/blocking` feature and supports random-access `Seek`.
pub struct HttpRangeMediaSource {
    rt_handle: tokio::runtime::Handle,
    http: reqwest::Client,
    url: String,
    headers: HeaderMap,
    total_len: Option<u64>,
    pos: u64,
    buf_start: u64,
    buf: Vec<u8>,
    chunk_size: u64,
}

impl HttpRangeMediaSource {
    pub fn open(
        rt_handle: tokio::runtime::Handle,
        url: String,
        raw_headers: &HashMap<String, String>,
        known_content_length: Option<u64>,
    ) -> CoreResult<Self> {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(6))
            .timeout(Duration::from_secs(20))
            .pool_idle_timeout(Duration::from_secs(15))
            .build()?;

        let mut headers = HeaderMap::new();
        for (k, v) in raw_headers {
            if let (Ok(name), Ok(val)) = (
                HeaderName::from_bytes(k.as_bytes()),
                HeaderValue::from_str(v),
            ) {
                headers.insert(name, val);
            }
        }

        let mut source = Self {
            rt_handle,
            http,
            url,
            headers,
            total_len: known_content_length,
            pos: 0,
            buf_start: 0,
            buf: Vec::new(),
            chunk_size: DEFAULT_HTTP_CHUNK_BYTES,
        };

        // Pre-fetch the initial chunk so Symphonia probe succeeds immediately and we learn total_len.
        source.fetch_chunk(0).map_err(|e| {
            CoreError::AudioDecode(format!("Failed to pre-buffer HTTP audio stream: {e}"))
        })?;

        Ok(source)
    }

    fn fetch_chunk(&mut self, offset: u64) -> io::Result<()> {
        if let Some(total) = self.total_len {
            if offset >= total {
                self.buf_start = offset;
                self.buf.clear();
                return Ok(());
            }
        }

        let end = match self.total_len {
            Some(total) => (offset + self.chunk_size - 1).min(total.saturating_sub(1)),
            None => offset + self.chunk_size - 1,
        };
        let range_val = format!("bytes={offset}-{end}");
        let http = self.http.clone();
        let url = self.url.clone();
        let headers = self.headers.clone();

        let (bytes, parsed_total) = self.rt_handle.block_on(async move {
            let mut last_err: Option<io::Error> = None;
            for attempt in 0u32..3 {
                if attempt > 0 {
                    tokio::time::sleep(Duration::from_millis(200 * (1 << (attempt - 1)))).await;
                }
                let resp = match http
                    .get(&url)
                    .headers(headers.clone())
                    .header(RANGE, range_val.as_str())
                    .send()
                    .await
                {
                    Ok(r) => r,
                    Err(e) => {
                        last_err = Some(io::Error::other(format!(
                            "HTTP range request failed: {e}"
                        )));
                        continue;
                    }
                };

                if resp.status().as_u16() == 416 {
                    // Range Not Satisfiable = reached exact EOF.
                    return Ok((Vec::new(), None));
                }

                if !resp.status().is_success() {
                    let status = resp.status();
                    let err = io::Error::other(format!(
                        "HTTP range request returned status {status}"
                    ));
                    if status.is_server_error() || status.as_u16() == 429 {
                        last_err = Some(err);
                        continue;
                    }
                    return Err(err);
                }

                let total_from_header = resp
                    .headers()
                    .get("content-range")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| s.rsplit('/').next())
                    .and_then(|n| n.parse::<u64>().ok())
                    .or_else(|| {
                        if resp.status().as_u16() == 200 {
                            resp.content_length()
                        } else {
                            None
                        }
                    });

                match resp.bytes().await {
                    Ok(data) => return Ok((data.to_vec(), total_from_header)),
                    Err(e) => {
                        last_err = Some(io::Error::other(format!("HTTP body read failed: {e}")));
                        continue;
                    }
                }
            }
            Err(last_err.unwrap_or_else(|| io::Error::other("HTTP range request failed")))
        })?;

        if let Some(total) = parsed_total {
            self.total_len = Some(total);
        }
        self.buf_start = offset;
        self.buf = bytes;
        Ok(())
    }
}

impl Read for HttpRangeMediaSource {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }
        if let Some(total) = self.total_len {
            if self.pos >= total {
                return Ok(0);
            }
        }

        let buf_end = self.buf_start + self.buf.len() as u64;
        if self.pos < self.buf_start || self.pos >= buf_end {
            self.fetch_chunk(self.pos)?;
            if self.buf.is_empty() {
                return Ok(0);
            }
        }

        let local_offset = (self.pos - self.buf_start) as usize;
        let available = self.buf.len().saturating_sub(local_offset);
        let to_copy = available.min(out.len());
        out[..to_copy].copy_from_slice(&self.buf[local_offset..local_offset + to_copy]);
        self.pos += to_copy as u64;
        Ok(to_copy)
    }
}

impl Seek for HttpRangeMediaSource {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let new_pos: i64 = match pos {
            SeekFrom::Start(offset) => offset as i64,
            SeekFrom::Current(delta) => self.pos as i64 + delta,
            SeekFrom::End(delta) => {
                let total = self.total_len.ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::Unsupported,
                        "Cannot seek from end without Content-Length",
                    )
                })?;
                total as i64 + delta
            }
        };

        if new_pos < 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Seek before start of stream",
            ));
        }
        self.pos = new_pos as u64;
        Ok(self.pos)
    }
}

impl MediaSource for HttpRangeMediaSource {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        self.total_len
    }
}

/// Opens a `Box<dyn MediaSource>` for any `AudioSourceSpec`.
pub fn open_media_source(
    spec: &AudioSourceSpec,
    rt_handle: Option<&tokio::runtime::Handle>,
) -> CoreResult<Box<dyn MediaSource>> {
    match spec {
        AudioSourceSpec::Http {
            url,
            headers,
            content_length,
            ..
        } => {
            let handle = rt_handle.cloned().ok_or_else(|| {
                CoreError::AudioDecode(
                    "Tokio runtime handle is required to open HTTP audio streams".to_string(),
                )
            })?;
            let src = HttpRangeMediaSource::open(handle, url.clone(), headers, *content_length)?;
            Ok(Box::new(src))
        }
        AudioSourceSpec::File { path, .. } => {
            let file = File::open(path)
                .map_err(|e| CoreError::AudioDecode(format!("Failed to open audio file: {e}")))?;
            Ok(Box::new(file))
        }
        AudioSourceSpec::Memory { bytes, .. } => Ok(Box::new(Cursor::new(bytes.clone()))),
    }
}
