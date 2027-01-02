use anyhow::{Context, Result};
use reqwest::StatusCode;
use reqwest::blocking::Client;
use reqwest::header::{CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, RANGE, RETRY_AFTER, USER_AGENT};
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{
    Arc, Condvar, Mutex, OnceLock,
    atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
};
use std::thread;
use std::time::{Duration, Instant};
use symphonia::core::io::MediaSource;

const CHUNK_SIZE: u64 = 512 * 1024; // 512 KiB range chunks
const WORKER_COUNT: usize = 3; // 3 concurrent workers cache the full song to SSD in ~1–2s!
const MEANINGFUL_PROGRESS_BYTES: u64 = 16 * 1024; // Only reset retry counter on >= 16 KiB progress
const MAX_REQUESTS_PER_CHUNK: u32 = 32;
const MAX_FULL_BODY_BYTES: u64 = 256 * 1024 * 1024; // Safety cap for servers returning 200 OK
const DEFAULT_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

static STAGE_COUNTER: AtomicU64 = AtomicU64::new(0);

fn shared_http_client() -> Result<&'static Client> {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    if let Some(c) = CLIENT.get() {
        return Ok(c);
    }
    let built = Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(25))
        .build()?;
    let _ = CLIENT.set(built);
    Ok(CLIENT.get().expect("client initialized"))
}

fn lock_unpoison<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn sleep_cancelable(total_ms: u64, cancelled: &AtomicBool) {
    let mut remaining = total_ms;
    while remaining > 0 && !cancelled.load(Ordering::Relaxed) {
        let step = remaining.min(100);
        thread::sleep(Duration::from_millis(step));
        remaining = remaining.saturating_sub(step);
    }
}

/// Parses an HTTP `Content-Range` header of the form `bytes <start>-<end>/<total|*>`.
/// Returns `Some((start, end, total))` when the unit is `bytes`, `start <= end`, and
/// either total is `*` (`None`) or a valid `total > end` (`Some(total)`).
pub(crate) fn parse_content_range(header: &str) -> Option<(u64, u64, Option<u64>)> {
    let trimmed = header.trim();
    let (unit, spec) = trimmed.split_once(' ')?;
    if !unit.eq_ignore_ascii_case("bytes") {
        return None;
    }
    let (range_part, total_part) = spec.trim().split_once('/')?;
    if total_part.contains('/') {
        return None;
    }
    let (start_str, end_str) = range_part.trim().split_once('-')?;
    let start = start_str.trim().parse::<u64>().ok()?;
    let end = end_str.trim().parse::<u64>().ok()?;
    if start > end {
        return None;
    }
    let total = match total_part.trim() {
        "*" => None,
        n => {
            let t = n.parse::<u64>().ok()?;
            if t <= end {
                return None;
            }
            Some(t)
        }
    };
    Some((start, end, total))
}

/// Returns `true` if `Content-Type` identifies an HTML document (e.g. captive portal / login wall).
pub(crate) fn is_html_content_type(content_type: Option<&str>) -> bool {
    let Some(ct) = content_type else {
        return false;
    };
    let media_type = ct.split(';').next().unwrap_or("").trim();
    media_type.eq_ignore_ascii_case("text/html")
        || media_type.eq_ignore_ascii_case("application/xhtml+xml")
}

fn response_is_html(resp: &reqwest::blocking::Response) -> bool {
    let ct = resp
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok());
    is_html_content_type(ct)
}

fn unique_stage_path(final_path: &Path) -> PathBuf {
    let seq = STAGE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let ext = final_path
        .extension()
        .and_then(|e| e.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("bin");
    final_path.with_extension(format!("{ext}.{}.{seq}.stage", std::process::id()))
}

fn atomic_copy_to_cache(src: &Path, final_path: &Path, expected_len: u64) -> bool {
    if expected_len == 0 {
        return false;
    }
    let stage_path = unique_stage_path(final_path);
    let result = (|| -> io::Result<()> {
        let mut reader = File::open(src)?;
        let mut writer = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&stage_path)?;
        let copied = io::copy(&mut reader, &mut writer)?;
        if copied != expected_len {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                format!("Cache stage size mismatch: expected {expected_len}, got {copied}"),
            ));
        }
        writer.sync_all()?;
        drop(writer);
        let meta_len = std::fs::metadata(&stage_path)?.len();
        if meta_len != expected_len {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                format!("Cache stage metadata mismatch: expected {expected_len}, got {meta_len}"),
            ));
        }
        std::fs::rename(&stage_path, final_path)?;
        Ok(())
    })();

    if result.is_err() {
        let _ = std::fs::remove_file(&stage_path);
        false
    } else {
        true
    }
}

fn cache_needs_write(final_path: &Path, expected_len: u64) -> bool {
    std::fs::metadata(final_path)
        .map(|m| m.len() != expected_len)
        .unwrap_or(true)
}

struct TempFileGuard {
    path: PathBuf,
    active: bool,
}

impl TempFileGuard {
    fn new(path: PathBuf, active: bool) -> Self {
        Self { path, active }
    }

    fn disarm(&mut self) {
        self.active = false;
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if self.active {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

#[derive(Clone)]
enum ChunkState {
    Pending,
    InFlight,
    Done,
    Failed(String),
}

struct SharedDownload {
    chunks: Vec<ChunkState>,
    active_workers: usize,
    completed_sent: bool,
    source_dropped: bool,
}

fn update_contiguous_buffer_ratio(
    chunks: &[ChunkState],
    total_len: u64,
    ratio_atomic: &AtomicU32,
) {
    if total_len == 0 || chunks.is_empty() {
        ratio_atomic.store(1.0_f32.to_bits(), Ordering::Relaxed);
        return;
    }
    let mut done_prefix = 0usize;
    for c in chunks {
        if matches!(c, ChunkState::Done) {
            done_prefix += 1;
        } else {
            break;
        }
    }
    let bytes = ((done_prefix as u64) * CHUNK_SIZE).min(total_len);
    let ratio = (bytes as f32 / total_len as f32).clamp(0.0, 1.0);
    ratio_atomic.store(ratio.to_bits(), Ordering::Relaxed);
}

/// Disk-backed streaming HTTP source with **parallel full-song prefetching** (3 concurrent
/// 512 KiB range workers) and automatic cache write-through.
pub struct StreamingHttpSource {
    file: Option<File>,
    pos: u64,
    total_len: u64,
    shared: Arc<(Mutex<SharedDownload>, Condvar)>,
    priority_chunk: Arc<Mutex<Option<usize>>>,
    cancelled: Arc<AtomicBool>,
    temp_path: PathBuf,
    final_cache_path: Option<PathBuf>,
}

impl StreamingHttpSource {
    #[allow(clippy::too_many_arguments)]
    pub fn open(
        url: String,
        known_len: Option<u64>,
        user_agent: Option<String>,
        temp_path: PathBuf,
        final_cache_path: Option<PathBuf>,
        buffer_ratio: Arc<AtomicU32>,
        cancel_flag: Option<Arc<AtomicBool>>,
        on_cached: Option<Box<dyn FnOnce(PathBuf, u64) + Send>>,
    ) -> Result<Self> {
        let cancelled = cancel_flag.unwrap_or_else(|| Arc::new(AtomicBool::new(false)));
        if cancelled.load(Ordering::Relaxed) {
            anyhow::bail!("Stream open cancelled");
        }

        let ua = user_agent.unwrap_or_else(|| DEFAULT_UA.to_string());
        let client = shared_http_client()?.clone();

        // Probe first chunk to learn exact content length and start playback immediately
        let first_end = CHUNK_SIZE - 1;
        let mut resp = client
            .get(&url)
            .header(USER_AGENT, &ua)
            .header(RANGE, format!("bytes=0-{first_end}"))
            .send()
            .context("Initial range fetch failed")?
            .error_for_status()
            .context("Audio stream HTTP error")?;

        if cancelled.load(Ordering::Relaxed) {
            anyhow::bail!("Stream open cancelled");
        }

        if response_is_html(&resp) {
            anyhow::bail!("Audio stream returned HTML content (possible captive portal or login page)");
        }

        let status = resp.status();
        let header_len = resp
            .headers()
            .get(CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|n| n.trim().parse::<u64>().ok());

        if let Some(parent) = temp_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }

        let is_distinct_temp = final_cache_path.as_ref() != Some(&temp_path);
        let mut temp_guard = TempFileGuard::new(temp_path.clone(), is_distinct_temp);

        let (total_len, written_len, already_complete) = match status {
            StatusCode::PARTIAL_CONTENT => {
                let cr_header = resp
                    .headers()
                    .get(CONTENT_RANGE)
                    .and_then(|v| v.to_str().ok())
                    .context("Missing Content-Range header on HTTP 206 response")?;
                let (cr_start, cr_end, cr_total) = parse_content_range(cr_header)
                    .with_context(|| format!("Invalid Content-Range header: {cr_header}"))?;
                if cr_start != 0 {
                    anyhow::bail!(
                        "Unexpected initial Content-Range start offset {cr_start} (expected 0)"
                    );
                }
                // Never treat Content-Length of a partial 206 slice as total file length.
                let total = cr_total
                    .or(known_len)
                    .context("HTTP 206 response omitted total length (Content-Range: .../*)")?;
                if total == 0 || cr_end >= total {
                    anyhow::bail!(
                        "Invalid HTTP 206 Content-Range {cr_start}-{cr_end}/{total}"
                    );
                }

                let first_bytes = resp.bytes().context("Failed reading first audio chunk")?;
                if cancelled.load(Ordering::Relaxed) {
                    anyhow::bail!("Stream open cancelled");
                }
                if first_bytes.is_empty() {
                    anyhow::bail!("Audio stream returned empty initial 206 body");
                }
                let expected_slice = (cr_end - cr_start + 1).min(total);
                let to_write = (first_bytes.len() as u64).min(expected_slice) as usize;

                let mut writer = OpenOptions::new()
                    .create(true)
                    .write(true)
                    .read(true)
                    .truncate(true)
                    .open(&temp_path)
                    .context("Failed to create temp audio cache file")?;
                writer.set_len(total)?;
                writer.seek(SeekFrom::Start(0))?;
                writer.write_all(&first_bytes[..to_write])?;
                writer.flush()?;
                drop(writer);

                let complete = to_write as u64 >= total;
                (total, to_write as u64, complete)
            }
            StatusCode::OK => {
                // Only treat Content-Length as total length on HTTP 200 OK.
                // Stream directly to disk so we never buffer an entire file into RAM.
                if let Some(hl) = header_len {
                    if hl > MAX_FULL_BODY_BYTES {
                        anyhow::bail!("Audio stream HTTP 200 body exceeds safety cap ({hl} bytes)");
                    }
                }
                let mut writer = OpenOptions::new()
                    .create(true)
                    .write(true)
                    .read(true)
                    .truncate(true)
                    .open(&temp_path)
                    .context("Failed to create temp audio cache file")?;

                let mut buf = [0u8; 64 * 1024];
                let mut written = 0u64;
                loop {
                    if cancelled.load(Ordering::Relaxed) {
                        anyhow::bail!("Stream open cancelled");
                    }
                    let n = resp.read(&mut buf).context("Failed reading HTTP 200 body")?;
                    if n == 0 {
                        break;
                    }
                    written = written.saturating_add(n as u64);
                    if written > MAX_FULL_BODY_BYTES {
                        anyhow::bail!("Audio stream HTTP 200 body exceeded safety cap");
                    }
                    writer.write_all(&buf[..n])?;
                }
                writer.flush()?;
                drop(writer);

                if written == 0 {
                    anyhow::bail!("Audio stream returned empty (0-byte) content");
                }
                if let Some(hl) = header_len {
                    if written != hl {
                        anyhow::bail!(
                            "Incomplete HTTP 200 audio body: expected {hl} bytes, got {written}"
                        );
                    }
                }
                let total = header_len.unwrap_or(written);
                (total, written, true)
            }
            other => {
                anyhow::bail!("Unexpected HTTP status {other} for initial audio range request");
            }
        };

        let num_chunks = ((total_len + CHUNK_SIZE - 1) / CHUNK_SIZE).max(1) as usize;
        let mut chunks = vec![ChunkState::Pending; num_chunks];
        if already_complete || written_len >= total_len {
            for c in &mut chunks {
                *c = ChunkState::Done;
            }
        } else {
            let full_first_chunks = (written_len / CHUNK_SIZE) as usize;
            for c in chunks.iter_mut().take(full_first_chunks.min(num_chunks)) {
                *c = ChunkState::Done;
            }
        }
        let all_done = chunks.iter().all(|c| matches!(c, ChunkState::Done));
        update_contiguous_buffer_ratio(&chunks, total_len, &buffer_ratio);

        let shared = Arc::new((
            Mutex::new(SharedDownload {
                chunks,
                active_workers: 0,
                completed_sent: all_done,
                source_dropped: false,
            }),
            Condvar::new(),
        ));
        let priority_chunk = Arc::new(Mutex::new(None));

        let reader = File::open(&temp_path)?;

        if all_done {
            if let Some(final_path) = &final_cache_path {
                if total_len > 0
                    && cache_needs_write(final_path, total_len)
                    && atomic_copy_to_cache(&temp_path, final_path, total_len)
                {
                    if let Some(cb) = on_cached {
                        cb(final_path.clone(), total_len);
                    }
                }
            }
        } else {
            let pending_count = lock_unpoison(&shared.0)
                .chunks
                .iter()
                .filter(|c| matches!(c, ChunkState::Pending))
                .count();
            let workers = pending_count.clamp(1, WORKER_COUNT);
            let on_cached_slot: Arc<Mutex<Option<Box<dyn FnOnce(PathBuf, u64) + Send>>>> =
                Arc::new(Mutex::new(on_cached));

            lock_unpoison(&shared.0).active_workers = workers;

            for worker_idx in 0..workers {
                let bg_shared = shared.clone();
                let bg_priority = priority_chunk.clone();
                let bg_cancelled = cancelled.clone();
                let bg_temp = temp_path.clone();
                let bg_final = final_cache_path.clone();
                let bg_url = url.clone();
                let bg_ua = ua.clone();
                let bg_client = client.clone();
                let bg_ratio = buffer_ratio.clone();
                let bg_cb = on_cached_slot.clone();

                let spawn_res = thread::Builder::new()
                    .name(format!("rytm-http-prefetch-{worker_idx}"))
                    .spawn(move || {
                        run_prefetch_worker(
                            bg_client,
                            bg_url,
                            bg_ua,
                            total_len,
                            bg_temp,
                            bg_final,
                            bg_shared,
                            bg_priority,
                            bg_cancelled,
                            bg_ratio,
                            bg_cb,
                        );
                    });
                if spawn_res.is_err() {
                    let mut st = lock_unpoison(&shared.0);
                    st.active_workers = st.active_workers.saturating_sub(1);
                    shared.1.notify_all();
                }
            }
        }

        // Disarm open() guard — ownership transfers to StreamingHttpSource::drop + WorkerGuard.
        temp_guard.disarm();

        Ok(Self {
            file: Some(reader),
            pos: 0,
            total_len,
            shared,
            priority_chunk,
            cancelled,
            temp_path,
            final_cache_path,
        })
    }

    fn wait_for_chunk(&self, chunk_idx: usize) -> io::Result<()> {
        let wait_start = Instant::now();
        let max_wait = Duration::from_secs(45);
        let mut st = lock_unpoison(&self.shared.0);
        loop {
            if chunk_idx >= st.chunks.len() {
                return Ok(());
            }
            match &st.chunks[chunk_idx] {
                ChunkState::Done => return Ok(()),
                ChunkState::Failed(err) => {
                    return Err(io::Error::new(io::ErrorKind::Other, err.clone()));
                }
                ChunkState::Pending | ChunkState::InFlight => {
                    if self.cancelled.load(Ordering::Relaxed) {
                        return Err(io::Error::new(io::ErrorKind::Interrupted, "Cancelled"));
                    }
                    if st.active_workers == 0 {
                        return Err(io::Error::new(
                            io::ErrorKind::Other,
                            format!("Prefetch stopped before chunk {chunk_idx} completed"),
                        ));
                    }
                    if wait_start.elapsed() >= max_wait {
                        return Err(io::Error::new(
                            io::ErrorKind::TimedOut,
                            format!("Timed out waiting for chunk {chunk_idx}"),
                        ));
                    }
                    *lock_unpoison(&self.priority_chunk) = Some(chunk_idx);
                    let (next_st, _timeout) = self
                        .shared
                        .1
                        .wait_timeout(st, Duration::from_millis(250))
                        .unwrap_or_else(|e| e.into_inner());
                    st = next_st;
                }
            }
        }
    }
}

/// RAII guard ensuring `active_workers` is decremented and waiters are notified even if a
/// prefetch worker panics, and preventing `temp_path` removal until both workers and source drop.
struct WorkerGuard {
    shared: Arc<(Mutex<SharedDownload>, Condvar)>,
    temp_path: PathBuf,
    final_cache_path: Option<PathBuf>,
}

impl Drop for WorkerGuard {
    fn drop(&mut self) {
        let cleanup_temp = {
            let mut st = lock_unpoison(&self.shared.0);
            st.active_workers = st.active_workers.saturating_sub(1);
            let is_last = st.active_workers == 0;
            let should_unlink = is_last && st.source_dropped;
            self.shared.1.notify_all();
            should_unlink
        };
        if cleanup_temp && self.final_cache_path.as_ref() != Some(&self.temp_path) {
            let _ = std::fs::remove_file(&self.temp_path);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn run_prefetch_worker(
    client: Client,
    url: String,
    user_agent: String,
    total_len: u64,
    temp_path: PathBuf,
    final_cache_path: Option<PathBuf>,
    shared: Arc<(Mutex<SharedDownload>, Condvar)>,
    priority_chunk: Arc<Mutex<Option<usize>>>,
    cancelled: Arc<AtomicBool>,
    buffer_ratio: Arc<AtomicU32>,
    on_cached: Arc<Mutex<Option<Box<dyn FnOnce(PathBuf, u64) + Send>>>>,
) {
    let _worker_guard = WorkerGuard {
        shared: shared.clone(),
        temp_path: temp_path.clone(),
        final_cache_path: final_cache_path.clone(),
    };

    let mut out = match OpenOptions::new().write(true).read(true).open(&temp_path) {
        Ok(f) => f,
        Err(e) => {
            let mut st = lock_unpoison(&shared.0);
            for c in &mut st.chunks {
                if matches!(c, ChunkState::Pending) {
                    *c = ChunkState::Failed(format!("Temp file open failed: {e}"));
                }
            }
            shared.1.notify_all();
            return;
        }
    };

    loop {
        if cancelled.load(Ordering::Relaxed) {
            break;
        }

        let next_idx = {
            let mut st = lock_unpoison(&shared.0);
            let prio = lock_unpoison(&priority_chunk).take();
            let chosen = prio
                .filter(|&p| p < st.chunks.len() && matches!(st.chunks[p], ChunkState::Pending))
                .or_else(|| st.chunks.iter().position(|c| matches!(c, ChunkState::Pending)));

            if let Some(idx) = chosen {
                st.chunks[idx] = ChunkState::InFlight;
                Some(idx)
            } else {
                None
            }
        };

        let Some(idx) = next_idx else {
            break;
        };

        let start = (idx as u64) * CHUNK_SIZE;
        let end = ((start + CHUNK_SIZE) - 1).min(total_len.saturating_sub(1));
        if start > end {
            let mut st = lock_unpoison(&shared.0);
            st.chunks[idx] = ChunkState::Done;
            update_contiguous_buffer_ratio(&st.chunks, total_len, &buffer_ratio);
            shared.1.notify_all();
            continue;
        }

        match fetch_chunk_with_retries(
            &client,
            &url,
            &user_agent,
            &mut out,
            start,
            end,
            total_len,
            &cancelled,
        ) {
            Ok(()) => {
                let mut st = lock_unpoison(&shared.0);
                st.chunks[idx] = ChunkState::Done;
                update_contiguous_buffer_ratio(&st.chunks, total_len, &buffer_ratio);
                shared.1.notify_all();
            }
            Err(err) => {
                let mut st = lock_unpoison(&shared.0);
                if cancelled.load(Ordering::Relaxed) {
                    st.chunks[idx] = ChunkState::Pending;
                    shared.1.notify_all();
                    break;
                }
                // Keep other healthy workers running so buffered playback continues smoothly!
                st.chunks[idx] = ChunkState::Failed(err);
                shared.1.notify_all();
            }
        }
    }

    drop(out);

    let should_finalize = {
        let mut st = lock_unpoison(&shared.0);
        let all_done = st.chunks.iter().all(|c| matches!(c, ChunkState::Done));
        let finalize = all_done && !st.completed_sent;
        if finalize {
            st.completed_sent = true;
        }
        finalize
    };

    if should_finalize && total_len > 0 {
        if let Some(final_path) = &final_cache_path {
            if cache_needs_write(final_path, total_len)
                && atomic_copy_to_cache(&temp_path, final_path, total_len)
            {
                if let Some(cb) = lock_unpoison(&on_cached).take() {
                    cb(final_path.clone(), total_len);
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn fetch_chunk_with_retries(
    client: &Client,
    url: &str,
    user_agent: &str,
    out: &mut File,
    start: u64,
    end: u64,
    total_len: u64,
    cancelled: &AtomicBool,
) -> std::result::Result<(), String> {
    let mut cursor = start;
    let mut attempt = 0u32;
    let mut total_requests = 0u32;
    let mut last_err = String::new();

    while attempt < 5 && total_requests < MAX_REQUESTS_PER_CHUNK && !cancelled.load(Ordering::Relaxed) {
        total_requests += 1;
        let send_res = client
            .get(url)
            .header(USER_AGENT, user_agent)
            .header(RANGE, format!("bytes={cursor}-{end}"))
            .send();

        let resp = match send_res {
            Ok(r) => r,
            Err(e) => {
                last_err = format!("Range {cursor}-{end} send failed: {e}");
                attempt += 1;
                if attempt < 5 {
                    let backoff_ms = (250u64 * (1u64 << attempt.min(3))).min(2000);
                    sleep_cancelable(backoff_ms, cancelled);
                }
                continue;
            }
        };

        let status = resp.status();
        if !status.is_success() {
            let is_fatal_http = matches!(
                status,
                StatusCode::UNAUTHORIZED
                    | StatusCode::FORBIDDEN
                    | StatusCode::NOT_FOUND
                    | StatusCode::GONE
                    | StatusCode::RANGE_NOT_SATISFIABLE
            );
            last_err = format!("Range {cursor}-{end} HTTP {status}");
            if is_fatal_http {
                return Err(last_err);
            }
            attempt += 1;
            if attempt < 5 {
                let retry_after_ms = if status == StatusCode::TOO_MANY_REQUESTS {
                    resp.headers()
                        .get(RETRY_AFTER)
                        .and_then(|v| v.to_str().ok())
                        .and_then(|s| s.trim().parse::<u64>().ok())
                        .map(|secs| secs.saturating_mul(1000).min(5000))
                } else {
                    None
                };
                let backoff_ms = retry_after_ms
                    .unwrap_or_else(|| (250u64 * (1u64 << attempt.min(3))).min(2000));
                sleep_cancelable(backoff_ms, cancelled);
            }
            continue;
        }

        if response_is_html(&resp) {
            return Err("Server returned HTML page instead of audio bytes".into());
        }

        // Always require 206 Partial Content for chunked range prefetch (even cursor == 0).
        if status != StatusCode::PARTIAL_CONTENT {
            attempt += 1;
            last_err = format!("Server ignored Range header for {cursor}-{end} (HTTP {status})");
            if attempt < 5 {
                let backoff_ms = (250u64 * (1u64 << attempt.min(3))).min(2000);
                sleep_cancelable(backoff_ms, cancelled);
            }
            continue;
        }

        let Some(cr_header) = resp
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
        else {
            attempt += 1;
            last_err = format!("Missing Content-Range header for {cursor}-{end}");
            if attempt < 5 {
                sleep_cancelable(300, cancelled);
            }
            continue;
        };

        let Some((cr_start, cr_end, cr_total)) = parse_content_range(cr_header) else {
            return Err(format!("Malformed Content-Range header: {cr_header}"));
        };
        if cr_start != cursor || cr_end < cr_start {
            return Err(format!(
                "Mismatched Content-Range start {cr_start} (expected {cursor})"
            ));
        }
        if let Some(t) = cr_total {
            if t != total_len {
                return Err(format!(
                    "Stream total length changed mid-download ({t} != {total_len})"
                ));
            }
        }

        let bytes = match resp.bytes() {
            Ok(b) => b,
            Err(e) => {
                last_err = format!("Range {cursor}-{end} body read failed: {e}");
                attempt += 1;
                if attempt < 5 {
                    let backoff_ms = (250u64 * (1u64 << attempt.min(3))).min(2000);
                    sleep_cancelable(backoff_ms, cancelled);
                }
                continue;
            }
        };

        if cancelled.load(Ordering::Relaxed) {
            return Err("Cancelled".into());
        }

        if bytes.is_empty() {
            attempt += 1;
            last_err = format!("Empty body for range {cursor}-{end}");
            if attempt < 5 {
                let backoff_ms = (250u64 * (1u64 << attempt.min(3))).min(2000);
                sleep_cancelable(backoff_ms, cancelled);
            }
            continue;
        }

        let expected = (end - cursor + 1) as usize;
        let server_span = (cr_end - cr_start + 1) as usize;
        let to_write = bytes.len().min(expected).min(server_span);
        if to_write == 0 {
            attempt += 1;
            last_err = format!("Zero usable bytes for range {cursor}-{end}");
            continue;
        }

        if let Err(e) = out
            .seek(SeekFrom::Start(cursor))
            .and_then(|_| out.write_all(&bytes[..to_write]))
            .and_then(|_| out.flush())
        {
            attempt += 1;
            last_err = format!("Disk write failed at {cursor}: {e}");
            if attempt < 5 {
                sleep_cancelable(200, cancelled);
            }
            continue;
        }

        cursor += to_write as u64;
        if cursor > end {
            return Ok(());
        }

        // Only reset retry counter when meaningful progress (>= 16 KiB) was made.
        if to_write as u64 >= MEANINGFUL_PROGRESS_BYTES {
            attempt = 0;
        } else {
            attempt += 1;
            last_err = format!(
                "Short HTTP 206 response ({to_write} bytes) for range {}-{end}",
                cursor - to_write as u64
            );
            if attempt < 5 {
                sleep_cancelable(150, cancelled);
            }
        }
    }

    if cancelled.load(Ordering::Relaxed) {
        Err("Cancelled".into())
    } else if last_err.is_empty() {
        Err(format!("Range {start}-{end} exceeded max requests ({MAX_REQUESTS_PER_CHUNK})"))
    } else {
        Err(last_err)
    }
}

impl Drop for StreamingHttpSource {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
        // Close reader handle BEFORE unlinking so Windows doesn't fail with ERROR_SHARING_VIOLATION.
        drop(self.file.take());
        let can_unlink_now = {
            let mut st = lock_unpoison(&self.shared.0);
            st.source_dropped = true;
            let unlink = st.active_workers == 0;
            self.shared.1.notify_all();
            unlink
        };
        if can_unlink_now && self.final_cache_path.as_ref() != Some(&self.temp_path) {
            let _ = std::fs::remove_file(&self.temp_path);
        }
    }
}

impl Read for StreamingHttpSource {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.pos >= self.total_len || buf.is_empty() {
            return Ok(0);
        }
        let chunk_idx = (self.pos / CHUNK_SIZE) as usize;
        self.wait_for_chunk(chunk_idx)?;

        let file = self.file.as_mut().ok_or_else(|| {
            io::Error::new(io::ErrorKind::BrokenPipe, "Stream source closed")
        })?;
        let chunk_end = ((chunk_idx as u64 + 1) * CHUNK_SIZE).min(self.total_len);
        let max_to_read = ((chunk_end - self.pos) as usize).min(buf.len());
        file.seek(SeekFrom::Start(self.pos))?;
        let n = file.read(&mut buf[..max_to_read])?;
        if n == 0 && self.pos < self.total_len {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "Backing temp file truncated unexpectedly",
            ));
        }
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for StreamingHttpSource {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let new_pos: i128 = match pos {
            SeekFrom::Start(n) => i128::from(n),
            SeekFrom::End(off) => i128::from(self.total_len) + i128::from(off),
            SeekFrom::Current(off) => i128::from(self.pos) + i128::from(off),
        };
        if new_pos < 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Negative seek position",
            ));
        }
        self.pos = new_pos.min(i128::from(self.total_len)) as u64;
        Ok(self.pos)
    }
}

/// Wrapper around a `MediaSource` that hides `byte_len()` while probing so Symphonia
/// skips the slow/unnecessary EOF trailing-tag (ID3v1/APE) seek on remote HTTP streams.
pub struct SkipTrailingProbeSource<T> {
    inner: T,
    probing: Arc<AtomicBool>,
}

impl<T> SkipTrailingProbeSource<T> {
    pub fn new(inner: T) -> (Self, Arc<AtomicBool>) {
        let probing = Arc::new(AtomicBool::new(true));
        (
            Self {
                inner,
                probing: probing.clone(),
            },
            probing,
        )
    }
}

impl<T: Read> Read for SkipTrailingProbeSource<T> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.inner.read(buf)
    }
}

impl<T: Seek> Seek for SkipTrailingProbeSource<T> {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.inner.seek(pos)
    }
}

impl<T: MediaSource> MediaSource for SkipTrailingProbeSource<T> {
    fn is_seekable(&self) -> bool {
        if self.probing.load(Ordering::Relaxed) {
            false
        } else {
            self.inner.is_seekable()
        }
    }

    fn byte_len(&self) -> Option<u64> {
        if self.probing.load(Ordering::Relaxed) {
            None
        } else {
            self.inner.byte_len()
        }
    }
}

impl MediaSource for StreamingHttpSource {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        Some(self.total_len)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::sync::atomic::AtomicUsize;

    fn spawn_range_server(
        data: Vec<u8>,
        fail_first_on_offset: Option<u64>,
    ) -> (String, Arc<AtomicBool>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = stop.clone();
        let injected = Arc::new(AtomicBool::new(false));

        thread::spawn(move || {
            listener.set_nonblocking(true).ok();
            while !stop_bg.load(Ordering::Relaxed) {
                let Ok((mut stream, _)) = listener.accept() else {
                    thread::sleep(Duration::from_millis(5));
                    continue;
                };
                let data = data.clone();
                let injected = injected.clone();
                thread::spawn(move || {
                    stream.set_nonblocking(false).ok();
                    let mut req_buf = [0u8; 2048];
                    let Ok(n) = stream.read(&mut req_buf) else {
                        return;
                    };
                    let req = String::from_utf8_lossy(&req_buf[..n]);
                    let mut start = 0usize;
                    let mut end = data.len().saturating_sub(1);
                    for line in req.lines() {
                        if let Some(rest) = line
                            .strip_prefix("Range: bytes=")
                            .or_else(|| line.strip_prefix("range: bytes="))
                        {
                            let parts: Vec<&str> = rest.trim().split('-').collect();
                            if parts.len() == 2 {
                                start = parts[0].parse().unwrap_or(0);
                                end = parts[1]
                                    .parse()
                                    .unwrap_or(end)
                                    .min(data.len().saturating_sub(1));
                            }
                        }
                    }
                    if fail_first_on_offset == Some(start as u64)
                        && !injected.swap(true, Ordering::Relaxed)
                    {
                        let _ = write!(
                            stream,
                            "HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        );
                        return;
                    }
                    let slice = &data[start..=end];
                    let header = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start}-{end}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        data.len(),
                        slice.len()
                    );
                    let _ = stream.write_all(header.as_bytes());
                    let _ = stream.write_all(slice);
                    let _ = stream.flush();
                });
            }
        });

        (format!("http://{addr}/audio.m4a"), stop)
    }

    fn spawn_static_response(raw_response: Vec<u8>) -> (String, Arc<AtomicBool>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = stop.clone();

        thread::spawn(move || {
            listener.set_nonblocking(true).ok();
            while !stop_bg.load(Ordering::Relaxed) {
                let Ok((mut stream, _)) = listener.accept() else {
                    thread::sleep(Duration::from_millis(5));
                    continue;
                };
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf);
                let _ = stream.write_all(&raw_response);
                let _ = stream.flush();
            }
        });

        (format!("http://{addr}/audio.m4a"), stop)
    }

    #[test]
    fn parse_content_range_validates_unit_bounds_and_total() {
        assert_eq!(
            parse_content_range("bytes 0-524287/1048576"),
            Some((0, 524287, Some(1048576)))
        );
        assert_eq!(
            parse_content_range("Bytes 10-20/*"),
            Some((10, 20, None))
        );
        assert_eq!(parse_content_range("items 0-10/20"), None);
        assert_eq!(parse_content_range("bytes 20-10/100"), None);
        assert_eq!(parse_content_range("bytes 0-100/100"), None); // end >= total
        assert_eq!(parse_content_range("bytes */100"), None);
        assert_eq!(parse_content_range("bytes 0-10/100/200"), None);
    }

    #[test]
    fn html_content_type_detection() {
        assert!(is_html_content_type(Some("text/html")));
        assert!(is_html_content_type(Some("TEXT/HTML; charset=utf-8")));
        assert!(is_html_content_type(Some("application/xhtml+xml; charset=utf-8")));
        assert!(!is_html_content_type(Some("audio/mp4")));
        assert!(!is_html_content_type(Some("application/octet-stream")));
        assert!(!is_html_content_type(None));
    }

    #[test]
    fn open_rejects_captive_portal_html_and_unknown_total_206() {
        let dir = std::env::temp_dir().join(format!("rytm_src_reject_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);

        let html_resp = b"HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: 19\r\nConnection: close\r\n\r\n<html>login!</html>".to_vec();
        let (html_url, html_stop) = spawn_static_response(html_resp);
        let html_part = dir.join("html.part");
        let html_final = dir.join("html.m4a");
        let err = StreamingHttpSource::open(
            html_url,
            None,
            None,
            html_part.clone(),
            Some(html_final.clone()),
            Arc::new(AtomicU32::new(0)),
            None,
            None,
        )
        .err()
        .expect("HTML response must be rejected");
        assert!(err.to_string().contains("HTML"));
        assert!(!html_part.exists() && !html_final.exists());
        html_stop.store(true, Ordering::Relaxed);

        let unknown_total_resp = b"HTTP/1.1 206 Partial Content\r\nContent-Type: audio/mp4\r\nContent-Range: bytes 0-3/*\r\nContent-Length: 4\r\nConnection: close\r\n\r\nTEST".to_vec();
        let (unk_url, unk_stop) = spawn_static_response(unknown_total_resp);
        let unk_part = dir.join("unk.part");
        let unk_final = dir.join("unk.m4a");
        let err = StreamingHttpSource::open(
            unk_url,
            None,
            None,
            unk_part.clone(),
            Some(unk_final.clone()),
            Arc::new(AtomicU32::new(0)),
            None,
            None,
        )
        .err()
        .expect("206 with /* total and no known_len must be rejected");
        assert!(err.to_string().contains("total length"));
        assert!(!unk_part.exists() && !unk_final.exists());
        unk_stop.store(true, Ordering::Relaxed);

        let bad_start_resp = b"HTTP/1.1 206 Partial Content\r\nContent-Type: audio/mp4\r\nContent-Range: bytes 10-13/100\r\nContent-Length: 4\r\nConnection: close\r\n\r\nTEST".to_vec();
        let (bad_url, bad_stop) = spawn_static_response(bad_start_resp);
        let bad_part = dir.join("bad.part");
        let err = StreamingHttpSource::open(
            bad_url,
            Some(100),
            None,
            bad_part.clone(),
            None,
            Arc::new(AtomicU32::new(0)),
            None,
            None,
        )
        .err()
        .expect("206 with non-zero initial start must be rejected");
        assert!(err.to_string().contains("start offset"));
        assert!(!bad_part.exists());
        bad_stop.store(true, Ordering::Relaxed);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parallel_prefetch_downloads_full_track_and_retries_503() {
        let total = (CHUNK_SIZE as usize) * 3 + 12345;
        let payload: Vec<u8> = (0..total).map(|i| ((i * 31 + 7) % 251) as u8).collect();
        let (url, stop) = spawn_range_server(payload.clone(), Some(CHUNK_SIZE * 2));

        let dir = std::env::temp_dir().join(format!("rytm_src_test_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let temp_path = dir.join("track.part");
        let final_path = dir.join("track.m4a");
        let cached_count = Arc::new(AtomicUsize::new(0));
        let cached_cb = cached_count.clone();

        let ratio = Arc::new(AtomicU32::new(0.0_f32.to_bits()));
        let mut src = StreamingHttpSource::open(
            url,
            Some(total as u64),
            None,
            temp_path.clone(),
            Some(final_path.clone()),
            ratio.clone(),
            None,
            Some(Box::new(move |p, sz| {
                assert_eq!(sz as usize, total);
                assert!(p.exists());
                cached_cb.fetch_add(1, Ordering::Relaxed);
            })),
        )
        .unwrap();

        let mut got = Vec::with_capacity(total);
        src.read_to_end(&mut got).unwrap();
        assert_eq!(got, payload);
        assert!((f32::from_bits(ratio.load(Ordering::Relaxed)) - 1.0).abs() < 1e-4);

        // Wait briefly for the finalizer callback after the last worker exits
        for _ in 0..40 {
            if cached_count.load(Ordering::Relaxed) >= 1 {
                break;
            }
            thread::sleep(Duration::from_millis(25));
        }
        assert_eq!(cached_count.load(Ordering::Relaxed), 1);
        assert_eq!(std::fs::read(&final_path).unwrap(), payload);

        stop.store(true, Ordering::Relaxed);
        drop(src);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
