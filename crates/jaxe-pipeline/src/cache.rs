use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::Converter;

/// Identifies one conversion result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CacheKey(blake3::Hash);

impl CacheKey {
    pub fn new(converter: &dyn Converter, input: &[u8]) -> Self {
        let mut h = blake3::Hasher::new();
        h.update(converter.id().as_bytes());
        h.update(&[0]);
        h.update(&converter.version().to_le_bytes());
        h.update(input);
        CacheKey(h.finalize())
    }

    pub fn to_hex(&self) -> String {
        self.0.to_hex().to_string()
    }
}

/// Content-addressed store under the user's cache directory.
#[derive(Debug, Clone)]
pub struct Cache {
    root: PathBuf,
}

impl Cache {
    /// Opens (creating) a cache at `root`. Refuses locations inside the repo.
    pub fn open(root: impl Into<PathBuf>) -> Result<Self> {
        let root = root.into();
        jaxe_core::ensure_outside_repo(&root)?;
        std::fs::create_dir_all(&root).with_context(|| format!("creating {}", root.display()))?;
        Ok(Cache { root })
    }

    pub fn path_for(&self, key: &CacheKey) -> PathBuf {
        let hex = key.to_hex();
        self.root.join(&hex[..2]).join(&hex[2..])
    }

    /// Returns the cached output for `input`, converting it first if needed.
    pub fn get_or_convert(&self, converter: &dyn Converter, input: &[u8]) -> Result<PathBuf> {
        self.get_or_convert_fresh(converter, input).map(|(path, _)| path)
    }

    /// Aurora: return the exact published bytes on misses, without reopening
    /// the file. Hits carry only the path so path-only callers do no extra IO.
    pub fn get_or_convert_fresh(
        &self, converter: &dyn Converter, input: &[u8],
    ) -> Result<(PathBuf, Option<Vec<u8>>)> {
        let looking = jaxe_tracy::zone!("cache: look up");
        let key = CacheKey::new(converter, input);
        let path = self.path_for(&key);
        let found = path.is_file();
        drop(looking);
        if found {
            tracing::trace!(converter = converter.id(), key = %key.to_hex(), "cache: hit");
            return Ok((path, None));
        }
        let output = converter
            .convert(input)
            .with_context(|| format!("converter {} v{}", converter.id(), converter.version()))?;
        let _zone = jaxe_tracy::zone!("cache: write");
        let dir = path.parent().expect("hashed path has a parent");
        std::fs::create_dir_all(dir)?;
        // Write-then-rename so readers never see partial output.
        let tmp = tempfile_in(dir);
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        let written = file.write_all(&output);
        drop(file);
        let published = written.and_then(|()| std::fs::rename(&tmp, &path));
        if published.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        published?;
        Ok((path, Some(output)))
    }
}

fn tempfile_in(dir: &Path) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    dir.join(format!(".tmp-{}-{n}", std::process::id()))
}

#[cfg(test)]
mod aurora {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Echo(AtomicUsize);
    impl Converter for Echo {
        fn id(&self) -> &'static str { "aurora.test" }
        fn version(&self) -> u32 { 1 }
        fn convert(&self, input: &[u8]) -> Result<Vec<u8>> {
            self.0.fetch_add(1, Ordering::Relaxed);
            Ok(input.to_vec())
        }
    }

    #[test]
    fn published_bytes_and_hits() -> Result<()> {
        let root = tempfile_in(&std::env::temp_dir());
        std::fs::create_dir(&root)?;
        let cache = Cache::open(&root)?;
        let echo = Echo(AtomicUsize::new(0));
        for input in [b"abc".as_slice(), b"", &[42; 65536]] {
            let (path, fresh) = cache.get_or_convert_fresh(&echo, input)?;
            assert_eq!(fresh.as_deref(), Some(input));
            assert_eq!(std::fs::read(&path)?, input);
            assert_eq!(cache.get_or_convert_fresh(&echo, input)?, (path.clone(), None));
            assert_eq!(cache.get_or_convert(&echo, input)?, path);
            std::fs::remove_file(&path)?;
            assert_eq!(cache.get_or_convert_fresh(&echo, input)?.1.as_deref(), Some(input));
        }
        assert_eq!(echo.0.load(Ordering::Relaxed), 6);
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
}
