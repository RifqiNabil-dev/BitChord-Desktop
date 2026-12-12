use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::{self, Cursor, Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use reqwest::header::{HeaderMap, HeaderName, HeaderValue, RANGE};
use symphonia::core::io::MediaSource;
use tokio::sync::Notify;

use crate::error::{CoreError, CoreResult};

/// Default HTTP range chunk size (512 KiB — safe for all YouTube CDN clients including ANDROID_VR).
pub const DEFAULT_HTTP_CHUNK_BYTES: u64 = 512 * 1024;

/// Maximum read-ahead prefetch window ahead of the current read position (16 MiB — enough to keep
/// an entire 3–7 MiB Opus/AAC track resident in RAM for instant seeking and stall-free playback).
pub const MAX_PREFETCH_AHEAD_BYTES: u64 = 16 * 1024 * 1024;

/// Extra backward cache budget above `MAX_PREFETCH_AHEAD_BYTES` before evicting behind-the-head chunks.
const EXTRA_BACKWARD_CACHE_BYTES: usize = 4 * 1024 * 1024;

/// Exponential backoff delays between retry attempts (up to 4 retries: 250ms, 500ms, 1000ms, 2000ms).
const RETRY_BACKOFFS_MS: [u64; 4] = [250, 500, 1000, 2000];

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
        /// When `true`, private/LAN/loopback addresses are permitted **only** for the origin of
        /// `url` (used for user-configured WebDAV shares). Redirects to any other origin must
        /// pass the full public-SSRF policy. Defaults to `false` everywhere except WebDAV.
        allow_private_origin: bool,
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

/// Shared in-memory read-ahead buffer coordinated between the background Tokio prefetch worker
/// and the synchronous `symphonia` decoder OS thread.
struct PrefetchBuffer {
    chunk_size: u64,
    max_prefetch_ahead: u64,
    max_cached_bytes: usize,
    total_len: Option<u64>,
    read_pos: u64,
    /// Chunk-aligned byte offset (`k * chunk_size`) -> downloaded chunk payload.
    chunks: BTreeMap<u64, Vec<u8>>,
    cached_bytes: usize,
    /// Chunk offset currently being fetched by the background worker.
    worker_in_flight: Option<u64>,
    /// Chunk offset currently being fetched on-demand by `Read::read`.
    demand_in_flight: Option<u64>,
    /// Last chunk-level error encountered by the background worker, surfaced to a waiting reader
    /// so we don't stall or double-retry the exact same failing chunk.
    last_worker_error: Option<(u64, io::ErrorKind, String)>,
    worker_done: bool,
    cancelled: bool,
}

impl PrefetchBuffer {
    fn new(chunk_size: u64, max_prefetch_ahead: u64, total_len: Option<u64>) -> Self {
        let max_cached_bytes = (max_prefetch_ahead as usize).saturating_add(
            EXTRA_BACKWARD_CACHE_BYTES.min(max_prefetch_ahead as usize),
        );
        Self {
            chunk_size: chunk_size.max(1),
            max_prefetch_ahead,
            max_cached_bytes: max_cached_bytes.max(chunk_size as usize),
            total_len,
            read_pos: 0,
            chunks: BTreeMap::new(),
            cached_bytes: 0,
            worker_in_flight: None,
            demand_in_flight: None,
            last_worker_error: None,
            worker_done: false,
            cancelled: false,
        }
    }

    #[inline]
    fn chunk_start(&self, offset: u64) -> u64 {
        (offset / self.chunk_size) * self.chunk_size
    }

    fn insert_chunk(&mut self, chunk_start: u64, data: Vec<u8>) {
        let new_len = data.len();
        if let Some(old) = self.chunks.insert(chunk_start, data) {
            self.cached_bytes = self.cached_bytes.saturating_sub(old.len());
        }
        self.cached_bytes = self.cached_bytes.saturating_add(new_len);
        self.evict_if_needed(chunk_start);
    }

    /// Stores a full `200 OK` non-range response split along `chunk_size` boundaries.
    fn insert_full_stream(&mut self, bytes: Vec<u8>) {
        let total = bytes.len() as u64;
        self.total_len = Some(total);
        self.chunks.clear();
        self.cached_bytes = 0;
        self.max_cached_bytes = self.max_cached_bytes.max(bytes.len());

        let cs = self.chunk_size as usize;
        let mut offset = 0usize;
        while offset < bytes.len() {
            let end = (offset + cs).min(bytes.len());
            let slice = bytes[offset..end].to_vec();
            self.cached_bytes = self.cached_bytes.saturating_add(slice.len());
            self.chunks.insert(offset as u64, slice);
            offset = end;
        }
        self.worker_done = true;
    }

    fn evict_if_needed(&mut self, protected_chunk: u64) {
        let current_chunk = self.chunk_start(self.read_pos);
        while self.cached_bytes > self.max_cached_bytes && self.chunks.len() > 1 {
            // Prefer evicting chunks furthest behind the current read head first.
            let behind_victim = self
                .chunks
                .keys()
                .copied()
                .find(|&k| k < current_chunk && k != protected_chunk);

            let victim = behind_victim.or_else(|| {
                self.chunks
                    .keys()
                    .copied()
                    .filter(|&k| k != current_chunk && k != protected_chunk)
                    .max_by_key(|&k| k.abs_diff(current_chunk))
            });

            let Some(key) = victim else {
                break;
            };
            if let Some(removed) = self.chunks.remove(&key) {
                self.cached_bytes = self.cached_bytes.saturating_sub(removed.len());
            }
        }
    }

    /// Returns the next missing chunk offset within `[current_chunk, read_pos + max_prefetch_ahead)`.
    fn next_prefetch_offset(&self) -> Option<u64> {
        if self.cancelled || self.worker_done {
            return None;
        }
        let start_chunk = self.chunk_start(self.read_pos);
        let window_end = self.read_pos.saturating_add(self.max_prefetch_ahead);
        let limit = match self.total_len {
            Some(total) => window_end.min(total),
            None => window_end,
        };

        let mut candidate = start_chunk;
        while candidate < limit {
            if !self.chunks.contains_key(&candidate)
                && self.worker_in_flight != Some(candidate)
                && self.demand_in_flight != Some(candidate)
            {
                return Some(candidate);
            }
            candidate = candidate.saturating_add(self.chunk_size);
        }
        None
    }

    /// Returns true once `total_len` is known and every chunk from `0..total_len` is cached in RAM.
    fn is_entire_stream_cached(&self) -> bool {
        let Some(total) = self.total_len else {
            return false;
        };
        if total == 0 {
            return true;
        }
        if (self.cached_bytes as u64) < total {
            return false;
        }
        let mut offset = 0u64;
        while offset < total {
            if !self.chunks.contains_key(&offset) {
                return false;
            }
            offset = offset.saturating_add(self.chunk_size);
        }
        true
    }
}

struct FetchedChunk {
    bytes: Vec<u8>,
    parsed_total: Option<u64>,
    is_full_200: bool,
    is_eof_416: bool,
}

/// Parses `Content-Range: bytes <start>-<end>/<total|*>` into `(span_len, total_len)`.
fn parse_content_range(header_val: &str) -> (Option<u64>, Option<u64>) {
    let trimmed = header_val.trim();
    let rest = trimmed
        .strip_prefix("bytes ")
        .or_else(|| trimmed.strip_prefix("BYTES "))
        .unwrap_or(trimmed);
    let mut parts = rest.splitn(2, '/');
    let range_part = parts.next().unwrap_or("").trim();
    let total_part = parts.next().unwrap_or("").trim();

    let total = total_part.parse::<u64>().ok();
    let span = range_part.split_once('-').and_then(|(s, e)| {
        let start = s.trim().parse::<u64>().ok()?;
        let end = e.trim().parse::<u64>().ok()?;
        (end >= start).then_some(end - start + 1)
    });
    (span, total)
}

/// Maximum number of HTTP redirect hops followed manually for audio streams.
const MAX_REDIRECT_HOPS: usize = 5;

fn is_dot_local_host(url: &url::Url) -> bool {
    match url.host() {
        Some(url::Host::Domain(d)) => {
            let n = d.trim_end_matches('.').to_ascii_lowercase();
            n == "local" || n.ends_with(".local")
        }
        _ => false,
    }
}

/// Validates a stream URL. Private/LAN addresses are allowed only when `private_origin`
/// matches the origin of `url`; everything else needs full public SSRF validation.
async fn validate_stream_url(
    url: &url::Url,
    private_origin: Option<&url::Origin>,
) -> io::Result<()> {
    if private_origin.is_some_and(|o| *o == url.origin()) {
        if matches!(url.scheme(), "http" | "https") && url.host().is_some() {
            return Ok(());
        }
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Blocked stream URL: unsupported scheme or missing host",
        ));
    }
    if is_dot_local_host(url) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Blocked SSRF target: .local hosts are not public",
        ));
    }
    crate::addons::validate_public_http_url_and_dns(url)
        .await
        .map_err(|e| io::Error::new(io::ErrorKind::PermissionDenied, e.to_string()))
}

/// Resolves a redirect `Location` against `base` and validates it against the SSRF policy.
/// Drops credentials from `headers` when the target origin differs from `base`.
async fn resolve_redirect_target(
    base: &url::Url,
    location: &str,
    headers: &mut HeaderMap,
    private_origin: Option<&url::Origin>,
) -> io::Result<url::Url> {
    let next = base.join(location).map_err(|e| {
        io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("Invalid redirect Location: {e}"),
        )
    })?;
    validate_stream_url(&next, private_origin).await?;
    if next.origin() != base.origin() {
        headers.remove(reqwest::header::AUTHORIZATION);
        headers.remove(reqwest::header::COOKIE);
        headers.remove(reqwest::header::PROXY_AUTHORIZATION);
    }
    Ok(next)
}

/// Sends a ranged GET, following up to [`MAX_REDIRECT_HOPS`] redirects manually and
/// validating every hop (initial URL included) against the SSRF policy.
async fn send_range_following_redirects(
    http: &reqwest::Client,
    url: &str,
    headers: &HeaderMap,
    range_val: &str,
    private_origin: Option<&url::Origin>,
) -> io::Result<reqwest::Response> {
    let mut current = url::Url::parse(url).map_err(|e| {
        io::Error::new(io::ErrorKind::PermissionDenied, format!("Invalid stream URL: {e}"))
    })?;
    validate_stream_url(&current, private_origin).await?;
    let mut hop_headers = headers.clone();

    for _ in 0..=MAX_REDIRECT_HOPS {
        let resp = http
            .get(current.clone())
            .headers(hop_headers.clone())
            .header(RANGE, range_val)
            .send()
            .await
            .map_err(|e| io::Error::other(format!("HTTP range request failed: {e}")))?;
        if !matches!(resp.status().as_u16(), 301 | 302 | 303 | 307 | 308) {
            return Ok(resp);
        }
        let location = resp
            .headers()
            .get(reqwest::header::LOCATION)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned)
            .ok_or_else(|| io::Error::other("HTTP redirect without Location header"))?;
        current = resolve_redirect_target(&current, &location, &mut hop_headers, private_origin)
            .await?;
    }
    Err(io::Error::new(
        io::ErrorKind::PermissionDenied,
        format!("Too many HTTP redirects (> {MAX_REDIRECT_HOPS})"),
    ))
}

async fn fetch_chunk_http(    http: &reqwest::Client,
    url: &str,
    headers: &HeaderMap,
    offset: u64,
    chunk_size: u64,
    known_total: Option<u64>,
    cancelled: &AtomicBool,
    private_origin: Option<&url::Origin>,
) -> io::Result<FetchedChunk> {
    if let Some(total) = known_total {
        if offset >= total {
            return Ok(FetchedChunk {
                bytes: Vec::new(),
                parsed_total: Some(total),
                is_full_200: false,
                is_eof_416: true,
            });
        }
    }

    let target_end = match known_total {
        Some(total) => (offset + chunk_size - 1).min(total.saturating_sub(1)),
        None => offset + chunk_size - 1,
    };

    let mut accumulated: Vec<u8> = Vec::new();
    let mut cur_offset = offset;
    let mut resolved_total = known_total;

    while cur_offset <= target_end {
        if let Some(total) = resolved_total {
            if cur_offset >= total {
                break;
            }
        }
        let req_end = match resolved_total {
            Some(total) => target_end.min(total.saturating_sub(1)),
            None => target_end,
        };
        let range_val = format!("bytes={cur_offset}-{req_end}");

        let mut last_err: Option<io::Error> = None;
        let mut sub_chunk: Option<(Vec<u8>, Option<u64>, bool, bool)> = None;

        for attempt in 0..=RETRY_BACKOFFS_MS.len() {
            if cancelled.load(Ordering::Acquire) {
                return Err(io::Error::new(
                    io::ErrorKind::Interrupted,
                    "HTTP range request cancelled",
                ));
            }
            if attempt > 0 {
                tokio::time::sleep(Duration::from_millis(RETRY_BACKOFFS_MS[attempt - 1])).await;
                if cancelled.load(Ordering::Acquire) {
                    return Err(io::Error::new(
                        io::ErrorKind::Interrupted,
                        "HTTP range request cancelled",
                    ));
                }
            }

            let resp = match send_range_following_redirects(
                http,
                url,
                headers,
                range_val.as_str(),
                private_origin,
            )
            .await
            {
                Ok(r) => r,
                Err(e) if e.kind() == io::ErrorKind::PermissionDenied => return Err(e),
                Err(e) => {
                    last_err = Some(e);
                    continue;
                }
            };

            let status = resp.status();
            if status.as_u16() == 416 {
                sub_chunk = Some((Vec::new(), resolved_total, false, true));
                break;
            }

            if !status.is_success() {
                let err = io::Error::other(format!("HTTP range request returned status {status}"));
                if status.is_server_error() || matches!(status.as_u16(), 408 | 429) {
                    last_err = Some(err);
                    continue;
                }
                return Err(err);
            }

            let content_range = resp
                .headers()
                .get("content-range")
                .and_then(|v| v.to_str().ok())
                .map(parse_content_range);
            let resp_content_len = resp.content_length();
            let is_200 = status.as_u16() == 200;

            let data = match resp.bytes().await {
                Ok(b) => b.to_vec(),
                Err(e) => {
                    last_err = Some(io::Error::other(format!("HTTP body read failed: {e}")));
                    continue;
                }
            };

            if is_200 {
                let total = resp_content_len.or(Some(data.len() as u64));
                sub_chunk = Some((data, total, true, false));
                break;
            }

            let (span_len, total_from_header) = content_range.unwrap_or((None, None));
            if let Some(expected_span) = span_len {
                if (data.len() as u64) < expected_span {
                    last_err = Some(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        format!(
                            "HTTP range body truncated: received {} of {expected_span} bytes",
                            data.len()
                        ),
                    ));
                    continue;
                }
            }

            sub_chunk = Some((data, total_from_header, false, false));
            break;
        }

        let Some((data, parsed_total, is_full_200, is_eof_416)) = sub_chunk else {
            return Err(last_err.unwrap_or_else(|| io::Error::other("HTTP range request failed")));
        };

        if is_full_200 {
            return Ok(FetchedChunk {
                bytes: data,
                parsed_total,
                is_full_200: true,
                is_eof_416: false,
            });
        }

        if let Some(total) = parsed_total {
            resolved_total = Some(total);
        }

        if is_eof_416 {
            if accumulated.is_empty() {
                return Ok(FetchedChunk {
                    bytes: Vec::new(),
                    parsed_total: resolved_total,
                    is_full_200: false,
                    is_eof_416: true,
                });
            }
            break;
        }

        if data.is_empty() {
            break;
        }

        let got = data.len() as u64;
        accumulated.extend_from_slice(&data);
        cur_offset = cur_offset.saturating_add(got);

        // If the server did not advertise a total length and returned fewer bytes than requested,
        // assume we reached the end of the resource rather than issuing another range probe.
        if resolved_total.is_none() && cur_offset <= req_end {
            break;
        }
    }

    Ok(FetchedChunk {
        bytes: accumulated,
        parsed_total: resolved_total,
        is_full_200: false,
        is_eof_416: false,
    })
}

async fn run_prefetch_worker(
    http: reqwest::Client,
    url: String,
    headers: HeaderMap,
    shared: Arc<(Mutex<PrefetchBuffer>, Condvar)>,
    worker_wake: Arc<Notify>,
    cancelled: Arc<AtomicBool>,
    private_origin: Option<url::Origin>,
) {
    loop {
        if cancelled.load(Ordering::Acquire) {
            break;
        }

        let next_job = {
            let (lock, cvar) = &*shared;
            let mut buf = lock.lock().expect("prefetch buffer mutex poisoned");
            if buf.cancelled || buf.worker_done {
                break;
            }
            if buf.is_entire_stream_cached() {
                buf.worker_done = true;
                cvar.notify_all();
                break;
            }
            if let Some(offset) = buf.next_prefetch_offset() {
                buf.worker_in_flight = Some(offset);
                buf.last_worker_error = None;
                Some((offset, buf.chunk_size, buf.total_len))
            } else {
                None
            }
        };

        let Some((offset, chunk_size, known_total)) = next_job else {
            let notified = worker_wake.notified();
            if cancelled.load(Ordering::Acquire) {
                break;
            }
            notified.await;
            continue;
        };

        let result = fetch_chunk_http(
            &http,
            &url,
            &headers,
            offset,
            chunk_size,
            known_total,
            &cancelled,
            private_origin.as_ref(),
        )
        .await;

        let (lock, cvar) = &*shared;
        let mut buf = lock.lock().expect("prefetch buffer mutex poisoned");
        buf.worker_in_flight = None;

        if buf.cancelled || cancelled.load(Ordering::Acquire) {
            buf.worker_done = true;
            cvar.notify_all();
            break;
        }

        match result {
            Ok(fetched) => {
                if fetched.is_full_200 {
                    buf.insert_full_stream(fetched.bytes);
                } else {
                    if let Some(total) = fetched.parsed_total {
                        buf.total_len = Some(total);
                    }
                    if fetched.is_eof_416 || fetched.bytes.is_empty() {
                        let eof_pos = buf.total_len.map_or(offset, |t| t.min(offset));
                        buf.total_len = Some(eof_pos);
                    } else {
                        let end_pos = offset.saturating_add(fetched.bytes.len() as u64);
                        if (fetched.bytes.len() as u64) < chunk_size && buf.total_len.is_none() {
                            buf.total_len = Some(end_pos);
                        }
                        buf.insert_chunk(offset, fetched.bytes);
                    }
                }
                cvar.notify_all();
            }
            Err(err) => {
                tracing::debug!(
                    offset,
                    %err,
                    "Background HTTP audio prefetch worker stopped after chunk error"
                );
                buf.last_worker_error = Some((offset, err.kind(), err.to_string()));
                buf.worker_done = true;
                cvar.notify_all();
                break;
            }
        }
    }

    let (lock, cvar) = &*shared;
    if let Ok(mut buf) = lock.lock() {
        buf.worker_in_flight = None;
        buf.worker_done = true;
        cvar.notify_all();
    }
}

/// Buffered HTTP Range-request `MediaSource` for `symphonia` running on a dedicated OS thread.
///
/// Pre-buffers the initial chunk (`offset = 0`) synchronously for immediate Symphonia probing,
/// then runs a lightweight background Tokio prefetch worker that streams subsequent chunks
/// sequentially up to `MAX_PREFETCH_AHEAD_BYTES` (16 MiB) ahead of the current read head.
/// Supports instant in-RAM sequential reads & seeks, on-demand fetches with exponential retry
/// on unprefetched offsets, and automatic cancellation on `Drop`.
pub struct HttpRangeMediaSource {
    rt_handle: tokio::runtime::Handle,
    http: reqwest::Client,
    private_origin: Option<url::Origin>,
    url: String,
    headers: HeaderMap,
    total_len: Option<u64>,
    pos: u64,
    chunk_size: u64,
    shared: Arc<(Mutex<PrefetchBuffer>, Condvar)>,
    worker_wake: Arc<Notify>,
    cancelled: Arc<AtomicBool>,
    worker_handle: Option<tokio::task::JoinHandle<()>>,
}

impl HttpRangeMediaSource {
    pub fn open(
        rt_handle: tokio::runtime::Handle,
        url: String,
        raw_headers: &HashMap<String, String>,
        known_content_length: Option<u64>,
        allow_private_origin: bool,
    ) -> CoreResult<Self> {
        Self::open_with_config(
            rt_handle,
            url,
            raw_headers,
            known_content_length,
            DEFAULT_HTTP_CHUNK_BYTES,
            MAX_PREFETCH_AHEAD_BYTES,
            allow_private_origin,
        )
    }

    fn open_with_config(
        rt_handle: tokio::runtime::Handle,
        url: String,
        raw_headers: &HashMap<String, String>,
        known_content_length: Option<u64>,
        chunk_size: u64,
        max_prefetch_ahead: u64,
        allow_private_origin: bool,
    ) -> CoreResult<Self> {
        let private_origin: Option<url::Origin> = if allow_private_origin {
            url::Url::parse(&url).ok().map(|u| u.origin())
        } else {
            None
        };
        let mut client_builder = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(6))
            .timeout(Duration::from_secs(20))
            .pool_idle_timeout(Duration::from_secs(90))
            .tcp_keepalive(Duration::from_secs(20));

        // Non-WebDAV streams always use the public-only resolver. WebDAV streams skip it so the
        // user's LAN origin resolves; cross-origin hops are validated by `validate_stream_url`.
        if private_origin.is_none() {
            client_builder = client_builder.dns_resolver(Arc::new(crate::addons::PublicOnlyDnsResolver));
        }

        // Avoid routing loopback audio streams (e.g. local WebDAV or unit test servers) through system proxies.
        if url::Url::parse(&url)
            .ok()
            .and_then(|u| u.host_str().map(str::to_owned))
            .is_some_and(|h| matches!(h.as_str(), "127.0.0.1" | "localhost" | "::1" | "[::1]"))
        {
            client_builder = client_builder.no_proxy();
        }

        let http = client_builder.build()?;

        let mut headers = HeaderMap::new();
        for (k, v) in raw_headers {
            if let (Ok(name), Ok(val)) = (
                HeaderName::from_bytes(k.as_bytes()),
                HeaderValue::from_str(v),
            ) {
                headers.insert(name, val);
            }
        }

        let cancelled = Arc::new(AtomicBool::new(false));
        let initial_chunk = {
            let http_init = http.clone();
            let url_init = url.clone();
            let headers_init = headers.clone();
            let cancelled_init = Arc::clone(&cancelled);
            let private_origin_init = private_origin.clone();
            rt_handle
                .block_on(async move {
                    fetch_chunk_http(
                        &http_init,
                        &url_init,
                        &headers_init,
                        0,
                        chunk_size,
                        known_content_length,
                        &cancelled_init,
                        private_origin_init.as_ref(),
                    )
                    .await
                })
                .map_err(|e| {
                    CoreError::AudioDecode(format!("Failed to pre-buffer HTTP audio stream: {e}"))
                })?
        };

        let mut prefetch_buf = PrefetchBuffer::new(chunk_size, max_prefetch_ahead, known_content_length);
        if initial_chunk.is_full_200 {
            prefetch_buf.insert_full_stream(initial_chunk.bytes);
        } else {
            if let Some(total) = initial_chunk.parsed_total {
                prefetch_buf.total_len = Some(total);
            }
            if initial_chunk.is_eof_416 || initial_chunk.bytes.is_empty() {
                prefetch_buf.total_len = Some(0);
                prefetch_buf.worker_done = true;
            } else {
                let len = initial_chunk.bytes.len() as u64;
                if len < chunk_size && prefetch_buf.total_len.is_none() {
                    prefetch_buf.total_len = Some(len);
                }
                prefetch_buf.insert_chunk(0, initial_chunk.bytes);
            }
        }

        let total_len = prefetch_buf.total_len;
        let should_spawn_worker = !prefetch_buf.worker_done && !prefetch_buf.is_entire_stream_cached();
        if !should_spawn_worker {
            prefetch_buf.worker_done = true;
        }

        let shared = Arc::new((Mutex::new(prefetch_buf), Condvar::new()));
        let worker_wake = Arc::new(Notify::new());

        let worker_handle = if should_spawn_worker {
            let http_w = http.clone();
            let url_w = url.clone();
            let headers_w = headers.clone();
            let shared_w = Arc::clone(&shared);
            let wake_w = Arc::clone(&worker_wake);
            let cancel_w = Arc::clone(&cancelled);
            let private_w = private_origin.clone();
            Some(rt_handle.spawn(async move {
                run_prefetch_worker(http_w, url_w, headers_w, shared_w, wake_w, cancel_w, private_w)
                    .await;
            }))
        } else {
            None
        };

        Ok(Self {
            rt_handle,
            http,
            private_origin,
            url,
            headers,
            total_len,
            pos: 0,
            chunk_size,
            shared,
            worker_wake,
            cancelled,
            worker_handle,
        })
    }
}

impl Drop for HttpRangeMediaSource {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
        {
            let (lock, cvar) = &*self.shared;
            if let Ok(mut buf) = lock.lock() {
                buf.cancelled = true;
                buf.worker_done = true;
                cvar.notify_all();
            }
        }
        self.worker_wake.notify_one();
        if let Some(handle) = self.worker_handle.take() {
            handle.abort();
        }
    }
}

impl Read for HttpRangeMediaSource {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }

        let target_chunk = (self.pos / self.chunk_size) * self.chunk_size;
        let local_offset = (self.pos - target_chunk) as usize;

        loop {
            let known_total_for_demand = {
                let (lock, cvar) = &*self.shared;
                let mut buf = lock.lock().expect("prefetch buffer mutex poisoned");

                buf.read_pos = self.pos;

                if let Some(total) = buf.total_len {
                    self.total_len = Some(total);
                    if self.pos >= total {
                        return Ok(0);
                    }
                }

                // Fast path: chunk already prefetched in RAM.
                if let Some(chunk) = buf.chunks.get(&target_chunk) {
                    let available = chunk.len().saturating_sub(local_offset);
                    if available == 0 {
                        return Ok(0);
                    }
                    let to_copy = available.min(out.len());
                    out[..to_copy].copy_from_slice(&chunk[local_offset..local_offset + to_copy]);
                    self.pos = self.pos.saturating_add(to_copy as u64);
                    buf.read_pos = self.pos;
                    drop(buf);
                    self.worker_wake.notify_one();
                    return Ok(to_copy);
                }

                // If the background worker is already downloading this exact chunk, wait for it.
                if buf.worker_in_flight == Some(target_chunk) {
                    while buf.worker_in_flight == Some(target_chunk)
                        && !buf.chunks.contains_key(&target_chunk)
                        && !buf.cancelled
                    {
                        buf = cvar
                            .wait(buf)
                            .expect("prefetch buffer condvar poisoned");
                    }
                    if let Some(total) = buf.total_len {
                        self.total_len = Some(total);
                    }
                    if buf.cancelled {
                        return Err(io::Error::new(
                            io::ErrorKind::Interrupted,
                            "HTTP audio stream cancelled",
                        ));
                    }
                    if buf.chunks.contains_key(&target_chunk) {
                        continue;
                    }
                    if let Some((err_offset, kind, ref msg)) = buf.last_worker_error {
                        if err_offset == target_chunk {
                            let err = io::Error::new(kind, msg.clone());
                            buf.last_worker_error = None;
                            return Err(err);
                        }
                    }
                    if let Some(total) = buf.total_len {
                        if self.pos >= total {
                            return Ok(0);
                        }
                    }
                    buf.demand_in_flight = Some(target_chunk);
                    buf.total_len
                } else {
                    // Offset not yet prefetched (e.g. seek far ahead or worker stalled):
                    // perform an on-demand fetch immediately and wake the worker to prefetch ahead.
                    buf.demand_in_flight = Some(target_chunk);
                    let total = buf.total_len;
                    drop(buf);
                    self.worker_wake.notify_one();
                    total
                }
            };

            let http = self.http.clone();
            let url = self.url.clone();
            let headers = self.headers.clone();
            let chunk_size = self.chunk_size;
            let cancelled = Arc::clone(&self.cancelled);
            let private_origin = self.private_origin.clone();

            let fetch_res = self.rt_handle.block_on(async move {
                fetch_chunk_http(
                    &http,
                    &url,
                    &headers,
                    target_chunk,
                    chunk_size,
                    known_total_for_demand,
                    &cancelled,
                    private_origin.as_ref(),
                )
                .await
            });

            let (lock, cvar) = &*self.shared;
            let mut buf = lock.lock().expect("prefetch buffer mutex poisoned");
            buf.demand_in_flight = None;

            match fetch_res {
                Ok(fetched) => {
                    if fetched.is_full_200 {
                        buf.insert_full_stream(fetched.bytes);
                        self.total_len = buf.total_len;
                    } else {
                        if let Some(total) = fetched.parsed_total {
                            buf.total_len = Some(total);
                            self.total_len = Some(total);
                        }
                        if fetched.is_eof_416 || fetched.bytes.is_empty() {
                            let eof_pos =
                                buf.total_len.map_or(target_chunk, |t| t.min(target_chunk));
                            buf.total_len = Some(eof_pos);
                            self.total_len = Some(eof_pos);
                            cvar.notify_all();
                            return Ok(0);
                        }
                        let end_pos = target_chunk.saturating_add(fetched.bytes.len() as u64);
                        if (fetched.bytes.len() as u64) < self.chunk_size && buf.total_len.is_none()
                        {
                            buf.total_len = Some(end_pos);
                            self.total_len = Some(end_pos);
                        }
                        buf.insert_chunk(target_chunk, fetched.bytes);
                    }
                    cvar.notify_all();
                    drop(buf);
                    self.worker_wake.notify_one();
                }
                Err(err) => {
                    cvar.notify_all();
                    return Err(err);
                }
            }
        }
    }
}

impl Seek for HttpRangeMediaSource {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        if self.total_len.is_none() {
            if let Ok(buf) = self.shared.0.lock() {
                self.total_len = buf.total_len;
            }
        }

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
        if let Ok(mut buf) = self.shared.0.lock() {
            buf.read_pos = self.pos;
        }
        self.worker_wake.notify_one();
        Ok(self.pos)
    }
}

impl MediaSource for HttpRangeMediaSource {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        if self.total_len.is_some() {
            return self.total_len;
        }
        self.shared.0.lock().ok().and_then(|b| b.total_len)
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
            allow_private_origin,
            ..
        } => {
            let handle = rt_handle.cloned().ok_or_else(|| {
                CoreError::AudioDecode(
                    "Tokio runtime handle is required to open HTTP audio streams".to_string(),
                )
            })?;
            let src = HttpRangeMediaSource::open(
                handle,
                url.clone(),
                headers,
                *content_length,
                *allow_private_origin,
            )?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    /// Spawns a local HTTP/1.1 Range-capable mock server for deterministic streaming tests.
    async fn spawn_mock_range_server(
        payload: Arc<Vec<u8>>,
        chunk_delay: Duration,
        fail_once_offset: Option<u64>,
    ) -> (String, Arc<AtomicUsize>, tokio::task::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let request_count = Arc::new(AtomicUsize::new(0));
        let req_counter = Arc::clone(&request_count);
        let failed_once = Arc::new(AtomicBool::new(false));

        let handle = tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    break;
                };
                let data = Arc::clone(&payload);
                let counter = Arc::clone(&req_counter);
                let failed_flag = Arc::clone(&failed_once);

                tokio::spawn(async move {
                    let mut req_buf = Vec::with_capacity(1024);
                    let mut tmp = [0u8; 1024];
                    loop {
                        req_buf.clear();
                        let mut eof = false;
                        while !req_buf.windows(4).any(|w| w == b"\r\n\r\n") {
                            let n = match stream.read(&mut tmp).await {
                                Ok(0) | Err(_) => {
                                    eof = true;
                                    break;
                                }
                                Ok(n) => n,
                            };
                            req_buf.extend_from_slice(&tmp[..n]);
                        }
                        if eof || req_buf.is_empty() {
                            break;
                        }
                        let req_str = String::from_utf8_lossy(&req_buf);
                        let mut range_start: u64 = 0;
                        let mut range_end: u64 = data.len().saturating_sub(1) as u64;
                        let mut has_range = false;

                        for line in req_str.lines() {
                            let lower = line.to_ascii_lowercase();
                            if let Some(rest) = lower.strip_prefix("range: bytes=") {
                                if let Some((s, e)) = rest.trim().split_once('-') {
                                    if let Ok(st) = s.parse::<u64>() {
                                        range_start = st;
                                        has_range = true;
                                    }
                                    if let Ok(en) = e.parse::<u64>() {
                                        range_end = en.min(data.len().saturating_sub(1) as u64);
                                    }
                                }
                            }
                        }

                        counter.fetch_add(1, Ordering::SeqCst);

                        if range_start > 0 && !chunk_delay.is_zero() {
                            tokio::time::sleep(chunk_delay).await;
                        }

                        if fail_once_offset == Some(range_start)
                            && !failed_flag.swap(true, Ordering::SeqCst)
                        {
                            let resp = "HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: keep-alive\r\n\r\n";
                            if stream.write_all(resp.as_bytes()).await.is_err() {
                                break;
                            }
                            continue;
                        }

                        if range_start >= data.len() as u64 {
                            let resp = format!(
                                "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{}\r\nContent-Length: 0\r\nConnection: keep-alive\r\n\r\n",
                                data.len()
                            );
                            if stream.write_all(resp.as_bytes()).await.is_err() {
                                break;
                            }
                            continue;
                        }

                        let slice = &data[range_start as usize..=range_end as usize];
                        let header = if has_range {
                            format!(
                                "HTTP/1.1 206 Partial Content\r\nContent-Type: audio/webm\r\nContent-Range: bytes {}-{}/{}\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n",
                                range_start,
                                range_end,
                                data.len(),
                                slice.len()
                            )
                        } else {
                            format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: audio/webm\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n",
                                slice.len()
                            )
                        };
                        if stream.write_all(header.as_bytes()).await.is_err() {
                            break;
                        }
                        if stream.write_all(slice).await.is_err() {
                            break;
                        }
                    }
                });
            }
        });

        (format!("http://{addr}/stream.webm"), request_count, handle)
    }

    fn deterministic_bytes(len: usize) -> Vec<u8> {
        (0..len).map(|i| ((i * 31 + 17) % 251) as u8).collect()
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn test_prefetch_sequential_read_and_forward_backward_seek() {
        let total_size = 128 * 1024;
        let chunk_size = 16 * 1024;
        let payload = Arc::new(deterministic_bytes(total_size));
        let (url, req_count, server_handle) =
            spawn_mock_range_server(Arc::clone(&payload), Duration::ZERO, None).await;
        let rt_handle = tokio::runtime::Handle::current();

        let expected = Arc::clone(&payload);
        let req_count_check = Arc::clone(&req_count);

        tokio::task::spawn_blocking(move || {
            let mut src = HttpRangeMediaSource::open_with_config(
                rt_handle,
                url,
                &HashMap::new(),
                Some(total_size as u64),
                chunk_size,
                total_size as u64,
                true,
            )
            .expect("open should succeed");

            assert_eq!(src.byte_len(), Some(total_size as u64));

            // Wait until the background prefetch worker caches all 8 chunks in RAM.
            let deadline = std::time::Instant::now() + Duration::from_secs(3);
            while std::time::Instant::now() < deadline {
                if src.shared.0.lock().unwrap().is_entire_stream_cached() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(
                src.shared.0.lock().unwrap().is_entire_stream_cached(),
                "background prefetch worker should cache entire 128 KiB stream"
            );

            let requests_after_prefetch = req_count_check.load(Ordering::SeqCst);
            assert_eq!(requests_after_prefetch, total_size / (chunk_size as usize));

            // 1. Sequential read across chunk boundaries with non-aligned buffer size.
            let mut full_read = Vec::with_capacity(total_size);
            let mut tmp = vec![0u8; 5_003];
            loop {
                let n = src.read(&mut tmp).expect("sequential read should succeed");
                if n == 0 {
                    break;
                }
                full_read.extend_from_slice(&tmp[..n]);
            }
            assert_eq!(full_read, *expected);

            // 2. Backward seek to arbitrary mid-chunk offset.
            let pos = src.seek(SeekFrom::Start(12_345)).unwrap();
            assert_eq!(pos, 12_345);
            let mut slice_buf = vec![0u8; 25_000];
            src.read_exact(&mut slice_buf).unwrap();
            assert_eq!(&slice_buf[..], &expected[12_345..12_345 + 25_000]);

            // 3. Forward relative seek.
            let pos2 = src.seek(SeekFrom::Current(40_000)).unwrap();
            assert_eq!(pos2, 12_345 + 25_000 + 40_000);
            let mut fwd_buf = vec![0u8; 10_000];
            src.read_exact(&mut fwd_buf).unwrap();
            assert_eq!(
                &fwd_buf[..],
                &expected[pos2 as usize..pos2 as usize + 10_000]
            );

            // 4. Seek from end.
            let pos_end = src.seek(SeekFrom::End(-4_096)).unwrap();
            assert_eq!(pos_end, (total_size - 4_096) as u64);
            let mut tail_buf = Vec::new();
            src.read_to_end(&mut tail_buf).unwrap();
            assert_eq!(&tail_buf[..], &expected[total_size - 4_096..]);

            // Zero additional HTTP requests should have been made during sequential read or seeks.
            assert_eq!(
                req_count_check.load(Ordering::SeqCst),
                requests_after_prefetch
            );
        })
        .await
        .unwrap();

        server_handle.abort();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn test_seek_beyond_prefetch_window_performs_on_demand_fetch_with_retry() {
        let total_size = 256 * 1024;
        let chunk_size = 16 * 1024;
        let max_prefetch_ahead = 32 * 1024;
        let target_chunk_offset = 192 * 1024; // 196_608: far beyond initial 32 KiB window
        let payload = Arc::new(deterministic_bytes(total_size));
        let (url, _req_count, server_handle) = spawn_mock_range_server(
            Arc::clone(&payload),
            Duration::ZERO,
            Some(target_chunk_offset as u64),
        )
        .await;
        let rt_handle = tokio::runtime::Handle::current();
        let expected = Arc::clone(&payload);

        tokio::task::spawn_blocking(move || {
            let mut src = HttpRangeMediaSource::open_with_config(
                rt_handle,
                url,
                &HashMap::new(),
                Some(total_size as u64),
                chunk_size,
                max_prefetch_ahead,
                true,
            )
            .expect("open should succeed");

            // Seek directly into the unprefetched chunk (which fails with 503 on first attempt).
            let seek_pos = target_chunk_offset + 512;
            assert_eq!(src.seek(SeekFrom::Start(seek_pos as u64)).unwrap(), seek_pos as u64);

            let mut out = vec![0u8; 4_096];
            src.read_exact(&mut out)
                .expect("on-demand fetch should recover from transient 503 via exponential retry");
            assert_eq!(&out[..], &expected[seek_pos..seek_pos + 4_096]);

            // Seek back to start (chunk 0) and verify backward read still returns exact data.
            assert_eq!(src.seek(SeekFrom::Start(0)).unwrap(), 0);
            let mut head = vec![0u8; 2_048];
            src.read_exact(&mut head).unwrap();
            assert_eq!(&head[..], &expected[..2_048]);
        })
        .await
        .unwrap();

        server_handle.abort();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn test_drop_cancels_background_prefetch_worker_cleanly() {
        let total_size = 2 * 1024 * 1024; // 128 chunks of 16 KiB
        let chunk_size = 16 * 1024;
        let payload = Arc::new(deterministic_bytes(total_size));
        let (url, req_count, server_handle) = spawn_mock_range_server(
            Arc::clone(&payload),
            Duration::from_millis(40),
            None,
        )
        .await;
        let rt_handle = tokio::runtime::Handle::current();

        let (shared_ref, cancel_ref) = tokio::task::spawn_blocking(move || {
            let src = HttpRangeMediaSource::open_with_config(
                rt_handle,
                url,
                &HashMap::new(),
                Some(total_size as u64),
                chunk_size,
                total_size as u64,
                true,
            )
            .expect("open should succeed");

            let shared_ref = Arc::clone(&src.shared);
            let cancel_ref = Arc::clone(&src.cancelled);
            // Drop immediately to simulate stopping/skipping the track mid-prefetch.
            drop(src);
            (shared_ref, cancel_ref)
        })
        .await
        .unwrap();

        assert!(cancel_ref.load(Ordering::Acquire));
        {
            let buf = shared_ref.0.lock().unwrap();
            assert!(buf.cancelled);
            assert!(buf.worker_done);
        }

        // Wait and confirm the aborted worker makes no further HTTP requests.
        tokio::time::sleep(Duration::from_millis(120)).await;
        let count_after_drop = req_count.load(Ordering::SeqCst);
        assert!(
            count_after_drop <= 4,
            "prefetch worker should stop promptly on Drop (got {count_after_drop} requests)"
        );

        tokio::time::sleep(Duration::from_millis(120)).await;
        assert_eq!(
            req_count.load(Ordering::SeqCst),
            count_after_drop,
            "no new HTTP requests should occur after Drop cancellation"
        );

        server_handle.abort();
    }

    #[tokio::test]
    async fn test_redirect_to_loopback_or_private_ip_is_rejected() {
        let base = url::Url::parse("https://1.1.1.1/a.flac").unwrap();
        for bad in [
            "http://127.0.0.1/secret",
            "http://[::1]/secret",
            "http://10.0.0.5/x",
            "http://172.16.1.1/x",
            "http://192.168.1.1/x",
            "http://169.254.169.254/latest/meta-data",
            "http://100.64.0.1/x",
            "ftp://example.com/x",
        ] {
            let mut headers = HeaderMap::new();
            let err = resolve_redirect_target(&base, bad, &mut headers, None)
                .await
                .expect_err(bad);
            assert_eq!(err.kind(), io::ErrorKind::PermissionDenied, "{bad}");
        }
    }

    #[tokio::test]
    async fn test_cross_origin_redirect_strips_authorization() {
        let base = url::Url::parse("https://1.1.1.1/a").unwrap();
        let mut headers = HeaderMap::new();
        headers.insert(reqwest::header::AUTHORIZATION, HeaderValue::from_static("Bearer x"));
        let next = resolve_redirect_target(&base, "https://8.8.8.8/b", &mut headers, None)
            .await
            .unwrap();
        assert_eq!(next.as_str(), "https://8.8.8.8/b");
        assert!(headers.get(reqwest::header::AUTHORIZATION).is_none());

        let mut headers = HeaderMap::new();
        headers.insert(reqwest::header::AUTHORIZATION, HeaderValue::from_static("Bearer x"));
        resolve_redirect_target(&base, "/other", &mut headers, None).await.unwrap();
        assert!(headers.get(reqwest::header::AUTHORIZATION).is_some());
    }

    #[tokio::test]
    async fn test_private_origin_allows_same_origin_but_rejects_cross_origin_private() {
        let base = url::Url::parse("http://127.0.0.1:8080/dav/a.flac").unwrap();
        let origin = base.origin();

        let mut headers = HeaderMap::new();
        let next = resolve_redirect_target(&base, "/dav/b.flac", &mut headers, Some(&origin))
            .await
            .expect("same-origin loopback redirect allowed");
        assert_eq!(next.as_str(), "http://127.0.0.1:8080/dav/b.flac");

        for bad in [
            "http://169.254.169.254/latest/meta-data",
            "http://192.168.1.5/x",
            "http://10.0.0.5/x",
            "http://127.0.0.1:9999/x",
            "http://nas.local/x",
            "http://localhost:8080/x",
        ] {
            let mut headers = HeaderMap::new();
            headers.insert(reqwest::header::AUTHORIZATION, HeaderValue::from_static("Basic x"));
            let err = resolve_redirect_target(&base, bad, &mut headers, Some(&origin))
                .await
                .expect_err(bad);
            assert_eq!(err.kind(), io::ErrorKind::PermissionDenied, "{bad}");
        }

        // Cross-origin redirect to a public host strips credentials.
        let mut headers = HeaderMap::new();
        headers.insert(reqwest::header::AUTHORIZATION, HeaderValue::from_static("Basic x"));
        headers.insert(reqwest::header::COOKIE, HeaderValue::from_static("a=b"));
        headers.insert(
            reqwest::header::PROXY_AUTHORIZATION,
            HeaderValue::from_static("Basic y"),
        );
        resolve_redirect_target(&base, "https://8.8.8.8/x", &mut headers, Some(&origin))
            .await
            .unwrap();
        assert!(headers.get(reqwest::header::AUTHORIZATION).is_none());
        assert!(headers.get(reqwest::header::COOKIE).is_none());
        assert!(headers.get(reqwest::header::PROXY_AUTHORIZATION).is_none());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn test_allow_private_origin_plays_loopback_and_blocks_metadata_redirect() {
        // Same-origin loopback playback works with allow_private_origin = true...
        let payload = Arc::new(deterministic_bytes(40_000));
        let (url, _count, server) =
            spawn_mock_range_server(Arc::clone(&payload), Duration::ZERO, None).await;
        let rt_handle = tokio::runtime::Handle::current();
        let (url_ok, handle_ok) = (url.clone(), rt_handle.clone());
        tokio::task::spawn_blocking(move || {
            let mut src = HttpRangeMediaSource::open(
                handle_ok,
                url_ok,
                &HashMap::new(),
                Some(40_000),
                true,
            )
            .expect("loopback origin allowed");
            let mut out = vec![0u8; 1024];
            src.read_exact(&mut out).unwrap();
        })
        .await
        .unwrap();

        // ...but the same URL is refused when allow_private_origin = false.
        let (url_bad, handle_bad) = (url.clone(), rt_handle.clone());
        let res = tokio::task::spawn_blocking(move || {
            HttpRangeMediaSource::open(handle_bad, url_bad, &HashMap::new(), None, false)
        })
        .await
        .unwrap();
        assert!(res.is_err());
        server.abort();

        // A loopback server redirecting to cloud metadata must be rejected.
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let redirector = tokio::spawn(async move {
            loop {
                let Ok((mut s, _)) = listener.accept().await else { break };
                tokio::spawn(async move {
                    let mut buf = [0u8; 2048];
                    let _ = s.read(&mut buf).await;
                    let resp = "HTTP/1.1 302 Found\r\nLocation: http://169.254.169.254/latest/meta-data\r\nContent-Length: 0\r\n\r\n";
                    let _ = s.write_all(resp.as_bytes()).await;
                });
            }
        });
        let redirect_url = format!("http://{addr}/a.flac");
        let res = tokio::task::spawn_blocking(move || {
            HttpRangeMediaSource::open(rt_handle, redirect_url, &HashMap::new(), None, true)
        })
        .await
        .unwrap();
        let err = res.err().expect("metadata redirect must be rejected");
        assert!(err.to_string().contains("SSRF") || err.to_string().contains("Blocked"), "{err}");
        redirector.abort();
    }

    #[test]
    fn test_open_rejects_loopback_initial_url() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let handle = rt.handle().clone();
        let res = std::thread::spawn(move || {
            HttpRangeMediaSource::open(handle, "http://127.0.0.1:1/x".into(), &HashMap::new(), None, false)
        })
        .join()
        .unwrap();
        assert!(res.is_err());
    }
}
