use anyhow::{Context, Result};
use reqwest::blocking::Client;
use reqwest::header::RANGE;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::{
    Arc, Condvar, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::thread;
use symphonia::core::io::MediaSource;

const CHUNK_SIZE: u64 = 256 * 1024; // 256 KiB range chunks

struct SharedDownload {
    /// Bitmap of downloaded 256 KiB chunks
    downloaded_chunks: Vec<bool>,
    /// File handle used by background downloader
    failed: Option<String>,
    complete: bool,
}

/// Disk-backed streaming HTTP source with on-demand HTTP Range fetching & automatic cache write-through.
pub struct StreamingHttpSource {
    file: File,
    pos: u64,
    total_len: u64,
    shared: Arc<(Mutex<SharedDownload>, Condvar)>,
    priority_chunk: Arc<Mutex<Option<usize>>>,
    cancelled: Arc<AtomicBool>,
    temp_path: PathBuf,
    final_cache_path: Option<PathBuf>,
}

impl StreamingHttpSource {
    pub fn open(
        url: String,
        known_len: Option<u64>,
        user_agent: Option<String>,
        temp_path: PathBuf,
        final_cache_path: Option<PathBuf>,
        on_cached: Option<Box<dyn FnOnce(PathBuf, u64) + Send>>,
    ) -> Result<Self> {
        let ua = user_agent
            .unwrap_or_else(|| "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36".to_string());
        let client = Client::builder()
            .user_agent(ua)
            .connect_timeout(std::time::Duration::from_secs(10))
            .timeout(std::time::Duration::from_secs(25))
            .build()?;

        // Probe first chunk (or HEAD) to learn exact content length immediately
        let first_end = CHUNK_SIZE - 1;
        let resp = client
            .get(&url)
            .header(RANGE, format!("bytes=0-{first_end}"))
            .send()
            .context("Initial range fetch failed")?
            .error_for_status()
            .context("Audio stream HTTP error")?;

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

        let total_len = content_range_total
            .or(known_len)
            .or(header_len)
            .unwrap_or(first_bytes.len() as u64);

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

        let num_chunks = ((total_len + CHUNK_SIZE - 1) / CHUNK_SIZE).max(1) as usize;
        let mut downloaded_chunks = vec![false; num_chunks];
        let covered_chunks = (first_bytes.len() as u64 + CHUNK_SIZE - 1) / CHUNK_SIZE;
        for c in downloaded_chunks
            .iter_mut()
            .take((covered_chunks as usize).min(num_chunks))
        {
            *c = true;
        }
        let already_complete = downloaded_chunks.iter().all(|&b| b);

        let shared = Arc::new((
            Mutex::new(SharedDownload {
                downloaded_chunks,
                failed: None,
                complete: already_complete,
            }),
            Condvar::new(),
        ));
        let priority_chunk = Arc::new(Mutex::new(None));
        let cancelled = Arc::new(AtomicBool::new(false));

        let reader = File::open(&temp_path)?;

        if already_complete {
            if let Some(final_path) = &final_cache_path {
                if std::fs::copy(&temp_path, final_path).is_ok() {
                    if let Some(cb) = on_cached {
                        cb(final_path.clone(), total_len);
                    }
                }
            }
        } else {
            let bg_shared = shared.clone();
            let bg_priority = priority_chunk.clone();
            let bg_cancelled = cancelled.clone();
            let bg_temp = temp_path.clone();
            let bg_final = final_cache_path.clone();

            thread::Builder::new()
                .name("rytm-http-stream".into())
                .spawn(move || {
                    let mut out = writer;
                    loop {
                        if bg_cancelled.load(Ordering::Relaxed) {
                            return;
                        }
                        let next_idx = {
                            let st = bg_shared.0.lock().unwrap();
                            let prio: Option<usize> = bg_priority.lock().unwrap().take();
                            if let Some(p) = prio {
                                if p < st.downloaded_chunks.len() && !st.downloaded_chunks[p] {
                                    Some(p)
                                } else {
                                    st.downloaded_chunks.iter().position(|&b| !b)
                                }
                            } else {
                                st.downloaded_chunks.iter().position(|&b| !b)
                            }
                        };

                        let Some(idx) = next_idx else {
                            // All chunks downloaded!
                            {
                                let mut st = bg_shared.0.lock().unwrap();
                                st.complete = true;
                                bg_shared.1.notify_all();
                            }
                            if let Some(final_path) = bg_final {
                                if std::fs::copy(&bg_temp, &final_path).is_ok() {
                                    if let Some(cb) = on_cached {
                                        cb(final_path, total_len);
                                    }
                                }
                            }
                            return;
                        };

                        let start = (idx as u64) * CHUNK_SIZE;
                        let end = ((start + CHUNK_SIZE) - 1).min(total_len.saturating_sub(1));
                        if start > end {
                            let mut st = bg_shared.0.lock().unwrap();
                            st.downloaded_chunks[idx] = true;
                            bg_shared.1.notify_all();
                            continue;
                        }
                        let mut cursor = start;
                        let mut attempt = 0u32;
                        let mut last_err = String::new();
                        let mut ok = false;
                        while attempt < 5 && !bg_cancelled.load(Ordering::Relaxed) {
                            let res = client
                                .get(&url)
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
                                        let mut st = bg_shared.0.lock().unwrap();
                                        st.downloaded_chunks[idx] = true;
                                        bg_shared.1.notify_all();
                                        ok = true;
                                        break;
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
                                    attempt += 1;
                                    last_err = format!("Range {cursor}-{end} failed: {e}");
                                    if attempt < 5 {
                                        let backoff_ms = (250u64 * (1u64 << attempt.min(3))).min(2000);
                                        thread::sleep(std::time::Duration::from_millis(backoff_ms));
                                    }
                                }
                            }
                        }
                        if !ok {
                            if !bg_cancelled.load(Ordering::Relaxed) {
                                let mut st = bg_shared.0.lock().unwrap();
                                st.failed = Some(if last_err.is_empty() {
                                    format!("Range {start}-{end} aborted")
                                } else {
                                    last_err
                                });
                                bg_shared.1.notify_all();
                            }
                            return;
                        }
                    }
                })?;
        }

        Ok(Self {
            file: reader,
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
        while chunk_idx < st.downloaded_chunks.len() && !st.downloaded_chunks[chunk_idx] {
            if let Some(err) = &st.failed {
                return Err(io::Error::new(io::ErrorKind::Other, err.clone()));
            }
            if self.cancelled.load(Ordering::Relaxed) {
                return Err(io::Error::new(io::ErrorKind::Interrupted, "Cancelled"));
            }
            *self.priority_chunk.lock().unwrap() = Some(chunk_idx);
            st = self.shared.1.wait(st).unwrap();
        }
        Ok(())
    }
}

impl Drop for StreamingHttpSource {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
        self.shared.1.notify_all();
        // Clean up temp file if distinct from final cache path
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

        let chunk_end = ((chunk_idx as u64 + 1) * CHUNK_SIZE).min(self.total_len);
        let max_to_read = ((chunk_end - self.pos) as usize).min(buf.len());
        self.file.seek(SeekFrom::Start(self.pos))?;
        let n = self.file.read(&mut buf[..max_to_read])?;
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
