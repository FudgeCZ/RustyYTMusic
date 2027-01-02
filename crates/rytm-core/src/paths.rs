use anyhow::{Context, Result, bail};
use directories::BaseDirs;
use std::fs::{self, OpenOptions};
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub root: PathBuf,
    pub db_file: PathBuf,
    pub auth_file: PathBuf,
    pub audio_cache_dir: PathBuf,
    pub thumb_cache_dir: PathBuf,
    pub default_offline_dir: PathBuf,
    pub bin_dir: PathBuf,
    pub is_portable: bool,
}

impl AppPaths {
    pub fn init() -> Result<Self> {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(exe_dir) = exe.parent() {
                if exe_dir.join("portable.flag").is_file() {
                    let mut paths = Self::from_root(exe_dir.join("data"))
                        .context("Portable data directory is not writable")?;
                    paths.is_portable = true;
                    return Ok(paths);
                }
            }
        }
        let base = BaseDirs::new().context("Could not determine user LocalAppData directory")?;
        let root = base.data_local_dir().join("RustyYTMusic");
        Self::from_root(root)
    }

    pub fn from_root(root: PathBuf) -> Result<Self> {
        let paths = Self {
            db_file: root.join("library.db"),
            auth_file: root.join("auth.dpapi"),
            audio_cache_dir: root.join("cache").join("audio"),
            thumb_cache_dir: root.join("cache").join("thumbs"),
            default_offline_dir: root.join("offline"),
            bin_dir: root.join("bin"),
            root,
            is_portable: false,
        };
        fs::create_dir_all(&paths.root)?;
        fs::create_dir_all(&paths.audio_cache_dir)?;
        fs::create_dir_all(&paths.thumb_cache_dir)?;
        fs::create_dir_all(&paths.default_offline_dir)?;
        fs::create_dir_all(&paths.bin_dir)?;
        check_dir_writable(&paths.root)?;
        Ok(paths)
    }

    pub fn yt_dlp_path(&self) -> PathBuf {
        self.bin_dir.join("yt-dlp.exe")
    }

    pub fn sanitize_media_id(raw: &str) -> Result<String> {
        sanitize_media_id(raw)
    }

    /// Returns the sanitized `{id}.m4a` path inside `self.audio_cache_dir`, verifying containment.
    pub fn audio_cache_path(&self, vid: &str) -> Result<PathBuf> {
        contained_media_path(&self.audio_cache_dir, vid)
    }

    /// Returns the sanitized `{id}.m4a` path inside `dir`, verifying containment.
    pub fn offline_track_path(&self, dir: &Path, vid: &str) -> Result<PathBuf> {
        contained_media_path(dir, vid)
    }

    /// Validates that a user-chosen offline directory is absolute, writable, and does not overlap
    /// with app data root (except `default_offline_dir`), audio cache, thumb cache, or bin dir.
    pub fn validate_offline_dir(&self, path: &Path) -> Result<PathBuf> {
        if !path.is_absolute() {
            bail!("Offline directory must be an absolute path: {}", path.display());
        }
        let normalized = normalize_path(path);

        fs::create_dir_all(&normalized).with_context(|| {
            format!("Could not create offline directory: {}", normalized.display())
        })?;
        check_dir_writable(&normalized)?;

        let cand = canonical_or_normalized(&normalized);
        let root = canonical_or_normalized(&self.root);
        let audio = canonical_or_normalized(&self.audio_cache_dir);
        let thumb = canonical_or_normalized(&self.thumb_cache_dir);
        let bin = canonical_or_normalized(&self.bin_dir);
        let default_offline = canonical_or_normalized(&self.default_offline_dir);

        if paths_overlap(&cand, &audio) {
            bail!("Offline directory cannot overlap the audio cache directory");
        }
        if paths_overlap(&cand, &thumb) {
            bail!("Offline directory cannot overlap the thumbnail cache directory");
        }
        if paths_overlap(&cand, &bin) {
            bail!("Offline directory cannot overlap the bin directory");
        }
        if path_starts_with_ci(&root, &cand) {
            bail!("Offline directory cannot be the app data root or a parent of it");
        }
        if path_starts_with_ci(&cand, &root) && !path_starts_with_ci(&cand, &default_offline) {
            bail!("Offline directory cannot be placed directly inside the app data root");
        }

        Ok(normalized)
    }
}

/// Validates a media ID for use as a filename stem.
/// Allows `[A-Za-z0-9_-]{1,64}` except Windows reserved device names (`CON`, `PRN`, `AUX`, `NUL`,
/// `COM1`-`COM9`, `LPT1`-`LPT9`). Non-empty inputs that fail those rules are hashed to a lowercase
/// 64-character SHA-256 hex digest. Empty/whitespace-only inputs return an error.
pub fn sanitize_media_id(raw: &str) -> Result<String> {
    if raw.trim().is_empty() {
        bail!("Media ID cannot be empty");
    }
    let valid_chars = (1..=64).contains(&raw.len())
        && raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    if valid_chars && !is_windows_reserved_name(raw) {
        return Ok(raw.to_string());
    }
    Ok(sha256_hex(raw.as_bytes()))
}

fn is_windows_reserved_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name);
    let upper = stem.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

fn contained_media_path(base_dir: &Path, vid: &str) -> Result<PathBuf> {
    let safe_id = sanitize_media_id(vid)?;
    let path = base_dir.join(format!("{safe_id}.m4a"));
    if path.parent() != Some(base_dir) {
        bail!(
            "Resolved media path '{}' escaped base directory '{}'",
            path.display(),
            base_dir.display()
        );
    }
    Ok(path)
}

fn check_dir_writable(dir: &Path) -> Result<()> {
    let probe_name = format!(".rytm_write_probe_{}_{}", std::process::id(), rand::random::<u64>());
    let probe_path = dir.join(probe_name);
    let _file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe_path)
        .with_context(|| format!("Directory is not writable: {}", dir.display()))?;
    drop(_file);
    let _ = fs::remove_file(&probe_path);
    Ok(())
}

fn normalize_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if !matches!(
                    out.components().next_back(),
                    Some(Component::Prefix(_)) | Some(Component::RootDir) | None
                ) {
                    out.pop();
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn canonical_or_normalized(path: &Path) -> PathBuf {
    let p = fs::canonicalize(path).unwrap_or_else(|_| normalize_path(path));
    strip_verbatim_prefix(&p)
}

fn strip_verbatim_prefix(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(s) = path.to_str() {
            if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
                return PathBuf::from(format!(r"\\{rest}"));
            }
            if let Some(rest) = s.strip_prefix(r"\\?\") {
                return PathBuf::from(rest);
            }
        }
    }
    path.to_path_buf()
}

fn paths_overlap(a: &Path, b: &Path) -> bool {
    path_starts_with_ci(a, b) || path_starts_with_ci(b, a)
}

fn path_starts_with_ci(path: &Path, base: &Path) -> bool {
    #[cfg(windows)]
    {
        let mut p_it = path.components();
        for b in base.components() {
            match p_it.next() {
                Some(p) => {
                    let ps = p.as_os_str().to_string_lossy().to_lowercase();
                    let bs = b.as_os_str().to_string_lossy().to_lowercase();
                    if ps != bs {
                        return false;
                    }
                }
                None => return false,
            }
        }
        true
    }
    #[cfg(not(windows))]
    {
        path.starts_with(base)
    }
}

/// Minimal FIPS 180-4 SHA-256 returning lowercase hex (avoids adding a new crate dependency).
fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];

    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = Vec::with_capacity(data.len() + 72);
    msg.extend_from_slice(data);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    let mut w = [0u32; 64];
    for chunk in msg.chunks_exact(64) {
        for (i, slot) in w[..16].iter_mut().enumerate() {
            let j = i * 4;
            *slot = u32::from_be_bytes([chunk[j], chunk[j + 1], chunk[j + 2], chunk[j + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut hex = String::with_capacity(64);
    for word in h {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{word:08x}");
    }
    hex
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_test_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "rytm_paths_{label}_{}_{}",
            std::process::id(),
            rand::random::<u64>()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn sanitize_media_id_whitelists_and_hashes_unsafe_ids() {
        assert_eq!(sanitize_media_id("dQw4w9WgXcQ").unwrap(), "dQw4w9WgXcQ");
        assert_eq!(sanitize_media_id("abc_123-XYZ").unwrap(), "abc_123-XYZ");
        assert!(sanitize_media_id("").is_err());
        assert!(sanitize_media_id("   ").is_err());

        for bad in ["../../evil", "a\\b", "a:b", "CON", "con", "NUL", "COM1", "lpt9"] {
            let safe = sanitize_media_id(bad).unwrap();
            assert_eq!(safe.len(), 64, "expected sha256 hex for {bad:?}");
            assert!(safe.bytes().all(|b| b.is_ascii_hexdigit()));
            assert!(!is_windows_reserved_name(&safe));
        }

        let overlong = "a".repeat(65);
        assert_eq!(sanitize_media_id(&overlong).unwrap().len(), 64);

        // NIST FIPS 180-4 test vector for "abc"
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn cache_and_offline_paths_stay_contained() {
        let root = temp_test_dir("contain");
        let paths = AppPaths::from_root(root.clone()).unwrap();

        let cached = paths.audio_cache_path("../../escape").unwrap();
        assert_eq!(cached.parent(), Some(paths.audio_cache_dir.as_path()));
        let off = paths.offline_track_path(&paths.default_offline_dir, "CON").unwrap();
        assert_eq!(off.parent(), Some(paths.default_offline_dir.as_path()));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn validate_offline_dir_rejects_overlap_and_relative() {
        let root = temp_test_dir("validate");
        let other = temp_test_dir("other_offline");
        let paths = AppPaths::from_root(root.clone()).unwrap();

        assert!(paths.validate_offline_dir(Path::new("relative/offline")).is_err());
        assert!(paths.validate_offline_dir(&paths.root).is_err());
        assert!(paths.validate_offline_dir(&paths.audio_cache_dir).is_err());
        assert!(paths.validate_offline_dir(&paths.audio_cache_dir.join("nested")).is_err());
        assert!(paths.validate_offline_dir(&paths.thumb_cache_dir).is_err());
        assert!(paths.validate_offline_dir(&paths.bin_dir).is_err());
        assert!(paths.validate_offline_dir(&paths.root.join("misc")).is_err());

        assert!(paths.validate_offline_dir(&paths.default_offline_dir).is_ok());
        assert!(paths.validate_offline_dir(&other).is_ok());

        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&other);
    }
}
