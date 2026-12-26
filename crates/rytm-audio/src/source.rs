use anyhow::{Context, Result};
use reqwest::blocking::Client;
use reqwest::header::{RANGE, USER_AGENT};
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::{
    Arc, Condvar, Mutex, OnceLock,
    atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
};
use std::thread;
use symphonia::core::io::MediaSource;

const CHUNK_SIZE: u64 = 512 * 1024; // 512 KiB range chunks (fewer round-trips, faster full-song prefetch)
const WORKER_COUNT: usize = 3; // 3 concurrent workers cache the full song to SSD in ~1–2s!
const DEFAULT_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

static STAGE_COUNTER: AtomicU64 = AtomicU64::new(0);

fn shared_http_client() -> Result<&'static Client> {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    if let Some(c) = CLIENT.get() {
        return Ok(c);
    }
    let built = Client::builder()
        .connect_timeout(std::time::Duration::from_secs(10))
        .timeout(std::time::Duration::from_secs(25))
        .build()?;
    let _ = CLIENT.set(built);
    Ok(CLIENT.get().expect("client initialized"))
}

fn unique_stage_path(final_path: &std::path::Path) -> PathBuf {
    let seq = STAGE_COUNTER.fetch_add(1, Ordering::Relaxed);
    final_path.with_extension(format!("m4a.{}.{seq}.stage", std::process::id()))
}

fn atomic_copy_to_cache(src: &std::path::Path, final_path: &std::path::Path) -> bool {
    let stage_path = unique_stage_path(final_path);
    if std::fs::copy(src, &stage_path).is_ok() {
        let renamed = std::fs::rename(&stage_path, final_path).is_ok();
        let _ = std::fs::remove_file(&stage_path);
        renamed || final_path.exists()
    } else {
        let _ = std::fs::remove_file(&stage_path);
        false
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
///
/// The entire track is prefetched onto local SSD right after playback starts so normal listening
/// finishes reading from disk long before YouTube can throttle or drop a mid-song connection.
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

        // Probe first chunk (or HEAD) to learn exact content length and start playback immediately
        let first_end = CHUNK_SIZE - 1;
        let resp = client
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

        let content_range_total = resp
            .headers()
            .get(reqwest::header::CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.rsplit('/').next())
            .and_then(|n| n.parse::<u64>().ok());

        let header_len = resp
            .headers()
            .get(reqwest::header::CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|n| n.parse::<u64>().ok());

        let first_bytes = resp.bytes().context("Failed reading first audio chunk")?;

        if cancelled.load(Ordering::Relaxed) {
            anyhow::bail!("Stream open cancelled");
        }

        let total_len = content_range_total
            .or(known_len)
            .or(header_len)
            .unwrap_or(first_bytes.len() as u64);

        if total_len == 0 {
            anyhow::bail!("Audio stream returned empty (0-byte) content");
        }

        if let Some(parent) = temp_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }

        let mut writer = OpenOptions::new()
            .create(true)
            .write(true)
            .read(true)
            .truncate(true)
            .open(&temp_path)
            .context("Failed to create temp audio cache file")?;
        writer.set_len(total_len)?;
        writer.seek(SeekFrom::Start(0))?;
        writer.write_all(&first_bytes)?;
        writer.flush()?;
        drop(writer);

        let num_chunks = ((total_len + CHUNK_SIZE - 1) / CHUNK_SIZE).max(1) as usize;
        let mut chunks = vec![ChunkState::Pending; num_chunks];
        let full_first_chunks = (first_bytes.len() as u64 / CHUNK_SIZE) as usize;
        for c in chunks.iter_mut().take(full_first_chunks.min(num_chunks)) {
            *c = ChunkState::Done;
        }
        if first_bytes.len() as u64 >= total_len {
            for c in chunks.iter_mut() {
                *c = ChunkState::Done;
            }
        }
        let already_complete = chunks.iter().all(|c| matches!(c, ChunkState::Done));
        update_contiguous_buffer_ratio(&chunks, total_len, &buffer_ratio);

        let shared = Arc::new((
            Mutex::new(SharedDownload {
                chunks,
                active_workers: 0,
                completed_sent: already_complete,
            }),
            Condvar::new(),
        ));
        let priority_chunk = Arc::new(Mutex::new(None));

        let reader = File::open(&temp_path)?;

        if already_complete {
            if let Some(final_path) = &final_cache_path {
                if total_len > 0 && atomic_copy_to_cache(&temp_path, final_path) {
                    if let Some(cb) = on_cached {
                        cb(final_path.clone(), total_len);
                    }
                }
            }
        } else {
            let pending_count = shared
                .0
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .chunks
                .iter()
                .filter(|c| matches!(c, ChunkState::Pending))
                .count();
            let workers = pending_count.clamp(1, WORKER_COUNT);
            let on_cached_slot: Arc<Mutex<Option<Box<dyn FnOnce(PathBuf, u64) + Send>>>> =
                Arc::new(Mutex::new(on_cached));

            shared.0.lock().unwrap_or_else(|e| e.into_inner()).active_workers = workers;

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
                    let mut st = shared.0.lock().unwrap_or_else(|e| e.into_inner());
                    st.active_workers = st.active_workers.saturating_sub(1);
                    shared.1.notify_all();
                }
            }
        }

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
        let mut st = self.shared.0.lock().unwrap();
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
                    *self.priority_chunk.lock().unwrap() = Some(chunk_idx);
                    st = self.shared.1.wait(st).unwrap();
                }
            }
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
    let mut out = match OpenOptions::new().write(true).read(true).open(&temp_path) {
        Ok(f) => f,
        Err(e) => {
            let mut st = shared.0.lock().unwrap();
            for c in &mut st.chunks {
                if matches!(c, ChunkState::Pending) {
                    *c = ChunkState::Failed(format!("Temp file open failed: {e}"));
                }
            }
            st.active_workers = st.active_workers.saturating_sub(1);
            shared.1.notify_all();
            return;
        }
    };

    loop {
        if cancelled.load(Ordering::Relaxed) {
            break;
        }

        let next_idx = {
            let mut st = shared.0.lock().unwrap();
            let prio = priority_chunk.lock().unwrap().take();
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
            let mut st = shared.0.lock().unwrap();
            st.chunks[idx] = ChunkState::Done;
            shared.1.notify_all();
            continue;
        }

        match fetch_chunk_with_retries(&client, &url, &user_agent, &mut out, start, end, &cancelled) {
            Ok(()) => {
                let mut st = shared.0.lock().unwrap();
                st.chunks[idx] = ChunkState::Done;
                update_contiguous_buffer_ratio(&st.chunks, total_len, &buffer_ratio);
                shared.1.notify_all();
            }
            Err(err) => {
                let mut st = shared.0.lock().unwrap();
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

    let (should_finalize, is_last) = {
        let mut st = shared.0.lock().unwrap();
        st.active_workers = st.active_workers.saturating_sub(1);
        let all_done = st.chunks.iter().all(|c| matches!(c, ChunkState::Done));
        let finalize = all_done && !st.completed_sent;
        if finalize {
            st.completed_sent = true;
        }
        let last = st.active_workers == 0;
        shared.1.notify_all();
        (finalize, last)
    };

    if should_finalize && total_len > 0 {
        if let Some(final_path) = &final_cache_path {
            if !final_path.exists() {
                if atomic_copy_to_cache(&temp_path, final_path) {
                    if let Some(cb) = on_cached.lock().unwrap_or_else(|e| e.into_inner()).take() {
                        cb(final_path.clone(), total_len);
                    }
                }
            }
        }
    }

    if is_last
        && (cancelled.load(Ordering::Relaxed) || should_finalize)
        && final_cache_path.as_ref() != Some(&temp_path)
    {
        let _ = std::fs::remove_file(&temp_path);
    }
}

fn fetch_chunk_with_retries(
    client: &Client,
    url: &str,
    user_agent: &str,
    out: &mut File,
    start: u64,
    end: u64,
    cancelled: &AtomicBool,
) -> std::result::Result<(), String> {
    let mut cursor = start;
    let mut attempt = 0u32;
    let mut last_err = String::new();

    while attempt < 5 && !cancelled.load(Ordering::Relaxed) {
        let res = client
            .get(url)
            .header(USER_AGENT, user_agent)
            .header(RANGE, format!("bytes={cursor}-{end}"))
            .send()
            .and_then(|r| r.error_for_status())
            .and_then(|r| {
                if cursor > 0 && r.status() != reqwest::StatusCode::PARTIAL_CONTENT {
                    return Ok(None);
                }
                r.bytes().map(Some)
            });

        match res {
            Ok(Some(bytes)) if !bytes.is_empty() => {
                let expected = (end - cursor + 1) as usize;
                let to_write = bytes.len().min(expected);
                if let Err(e) = out
                    .seek(SeekFrom::Start(cursor))
                    .and_then(|_| out.write_all(&bytes[..to_write]))
                    .and_then(|_| out.flush())
                {
                    attempt += 1;
                    last_err = format!("Disk write failed at {cursor}: {e}");
                    thread::sleep(std::time::Duration::from_millis(200));
                    continue;
                }
                cursor += to_write as u64;
                if cursor > end {
                    return Ok(());
                }
                // Short partial 206 response — keep fetching the remainder of this chunk
                attempt = 0;
            }
            Ok(None) => {
                attempt += 1;
                last_err = format!("Server ignored Range header for {cursor}-{end}");
                let backoff_ms = (250u64 * (1u64 << attempt.min(3))).min(2000);
                thread::sleep(std::time::Duration::from_millis(backoff_ms));
            }
            Ok(Some(_)) => {
                attempt += 1;
                last_err = format!("Empty body for range {cursor}-{end}");
                let backoff_ms = (250u64 * (1u64 << attempt.min(3))).min(2000);
                thread::sleep(std::time::Duration::from_millis(backoff_ms));
            }
            Err(e) => {
                // Fail fast on permanent HTTP auth/missing/range errors so reconnect swaps immediately
                let is_fatal_http = e
                    .status()
                    .map(|s| {
                        matches!(
                            s,
                            reqwest::StatusCode::UNAUTHORIZED
                                | reqwest::StatusCode::FORBIDDEN
                                | reqwest::StatusCode::NOT_FOUND
                                | reqwest::StatusCode::GONE
                                | reqwest::StatusCode::RANGE_NOT_SATISFIABLE
                        )
                    })
                    .unwrap_or(false);
                last_err = format!("Range {cursor}-{end} failed: {e}");
                if is_fatal_http {
                    return Err(last_err);
                }
                attempt += 1;
                if attempt < 5 {
                    let backoff_ms = (250u64 * (1u64 << attempt.min(3))).min(2000);
                    thread::sleep(std::time::Duration::from_millis(backoff_ms));
                }
            }
        }
    }

    if cancelled.load(Ordering::Relaxed) {
        Err("Cancelled".into())
    } else if last_err.is_empty() {
        Err(format!("Range {start}-{end} aborted"))
    } else {
        Err(last_err)
    }
}

impl Drop for StreamingHttpSource {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
        self.shared.1.notify_all();
        // Explicitly close the file handle BEFORE remove_file so Windows doesn't fail with ERROR_SHARING_VIOLATION.
        drop(self.file.take());
        if self.final_cache_path.as_ref() != Some(&self.temp_path) {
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
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for StreamingHttpSource {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let new_pos: i64 = match pos {
            SeekFrom::Start(n) => n as i64,
            SeekFrom::End(off) => self.total_len as i64 + off,
            SeekFrom::Current(off) => self.pos as i64 + off,
        };
        if new_pos < 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Negative seek position",
            ));
        }
        self.pos = (new_pos as u64).min(self.total_len);
        Ok(self.pos)
    }
}

/// Wrapper around a `MediaSource` that hides `byte_len()` while probing so Symphonia
/// skips the slow/unnecessary EOF trailing-tag (ID3v1/APE) seek on remote HTTP M4A streams.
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
        self.inner.is_seekable()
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

    fn spawn_range_server(data: Vec<u8>, fail_first_on_offset: Option<u64>) -> (String, Arc<AtomicBool>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = stop.clone();
        let injected = Arc::new(AtomicBool::new(false));

        thread::spawn(move || {
            listener.set_nonblocking(true).ok();
            while !stop_bg.load(Ordering::Relaxed) {
                let Ok((mut stream, _)) = listener.accept() else {
                    thread::sleep(std::time::Duration::from_millis(5));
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
                        if let Some(rest) = line.strip_prefix("Range: bytes=").or_else(|| line.strip_prefix("range: bytes=")) {
                            let parts: Vec<&str> = rest.trim().split('-').collect();
                            if parts.len() == 2 {
                                start = parts[0].parse().unwrap_or(0);
                                end = parts[1].parse().unwrap_or(end).min(data.len().saturating_sub(1));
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
            thread::sleep(std::time::Duration::from_millis(25));
        }
        assert_eq!(cached_count.load(Ordering::Relaxed), 1);
        assert_eq!(std::fs::read(&final_path).unwrap(), payload);

        stop.store(true, Ordering::Relaxed);
        drop(src);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
