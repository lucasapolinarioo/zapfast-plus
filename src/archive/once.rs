//! View-once cache. Only ciphertext reaches the filesystem. Each account's
//! media directory has its own random key in the OS credential store.
use anyhow::{Result, ensure};
use std::{
    fs,
    io::{self, Read, Write},
    path::Path,
};

pub const LIMIT: u64 = 128 * 1024 * 1024;

pub fn protected(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|n| n.as_encoded_bytes().starts_with(b".zf-once-"))
}

pub fn restore(path: &Path, input: impl Read) -> Result<(), String> {
    let mut bytes = Vec::new();
    input
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    store(path, &bytes).map_err(|e| e.to_string())
}

pub fn store(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| anyhow::anyhow!("missing parent directory"))?;
    fs::create_dir_all(parent)?;
    let key = key_for(path)?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    seal(tmp.as_file_mut(), bytes, &key)?;
    tmp.persist(path)?;
    Ok(())
}

fn key_for(path: &Path) -> Result<zeroize::Zeroizing<[u8; 32]>> {
    #[cfg(test)]
    if let Some(key) = test_key_for(path) {
        return Ok(key);
    }
    super::encryption::key_for(path)
}

#[cfg(test)]
fn test_keys() -> &'static std::sync::Mutex<std::collections::HashMap<std::path::PathBuf, [u8; 32]>>
{
    static KEYS: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<std::path::PathBuf, [u8; 32]>>,
    > = std::sync::OnceLock::new();
    KEYS.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

#[cfg(test)]
fn test_key_for(path: &Path) -> Option<zeroize::Zeroizing<[u8; 32]>> {
    let parent = path.parent()?;
    let keys = test_keys().lock().ok()?;
    for (dir, key) in keys.iter() {
        if parent.starts_with(dir) {
            return Some(zeroize::Zeroizing::new(*key));
        }
    }
    None
}

#[cfg(test)]
pub(crate) struct TestKeyGuard {
    dir: std::path::PathBuf,
}

#[cfg(test)]
impl Drop for TestKeyGuard {
    fn drop(&mut self) {
        if let Ok(mut keys) = test_keys().lock() {
            keys.remove(&self.dir);
        }
    }
}

#[cfg(test)]
pub(crate) fn test_key_guard(dir: &Path, key: [u8; 32]) -> TestKeyGuard {
    let dir = dir.to_path_buf();
    test_keys().lock().unwrap().insert(dir.clone(), key);
    TestKeyGuard { dir }
}

fn seal(file: &mut fs::File, bytes: &[u8], key: &[u8; 32]) -> Result<()> {
    ensure!(bytes.len() as u64 <= LIMIT);
    let mut zip = zip::ZipWriter::new(file);
    zip.start_file(
        "media",
        zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored)
            .with_aes_encryption_bytes(zip::AesMode::Aes256, key),
    )?;
    zip.write_all(bytes)?;
    zip.finish()?;
    Ok(())
}

fn unseal(path: &Path, key: &[u8; 32]) -> Result<Vec<u8>> {
    let mut zip = zip::ZipArchive::new(fs::File::open(path)?)?;
    let entry = zip.by_name_decrypt("media", key)?;
    ensure!(entry.encrypted() && entry.size() <= LIMIT);
    let mut bytes = Vec::new();
    entry.take(LIMIT + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= LIMIT);
    Ok(bytes)
}

pub fn read(path: &Path) -> io::Result<Vec<u8>> {
    if !protected(path) {
        return fs::read(path);
    }
    if !path.try_exists()? {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "protected attachment not found",
        ));
    }
    key_for(path)
        .and_then(|key| unseal(path, &key))
        .map_err(io::Error::other)
}

pub fn save(source: &Path, target: &Path) -> io::Result<u64> {
    if !protected(source) {
        return fs::copy(source, target);
    }
    let bytes = read(source)?;
    fs::write(target, &bytes)?;
    Ok(bytes.len() as u64)
}

#[cfg(test)]
mod tests {
    #[test]
    fn cache_requires_the_account_key() {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        let data = b"private view once payload";
        super::seal(file.as_file_mut(), data, &[3; 32]).unwrap();
        assert!(
            !std::fs::read(file.path())
                .unwrap()
                .windows(data.len())
                .any(|w| w == data)
        );
        assert!(super::unseal(file.path(), &[1; 32]).is_err());
        assert_eq!(super::unseal(file.path(), &[3; 32]).unwrap(), data);
    }

    #[test]
    fn store_creates_missing_parent_directories() {
        let root = tempfile::tempdir().unwrap();
        let nested = root.path().join("media").join("sub");
        assert!(!nested.exists());
        let _guard = super::test_key_guard(root.path(), [5; 32]);
        let path = nested.join(".zf-once-fresh.jpg");
        let payload = b"fresh cache directory view-once payload";
        super::store(&path, payload).unwrap();
        assert!(path.is_file());
        let on_disk = std::fs::read(&path).unwrap();
        assert!(!on_disk.windows(payload.len()).any(|w| w == payload));
        assert_eq!(super::read(&path).unwrap(), payload);
    }
}
