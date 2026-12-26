//! Bundled and managed FFmpeg discovery for ZapFast Plus.
//!
//! Prioritizes an FFmpeg binary shipped alongside the ZapFast executable or
//! stored in ZapFast's own state directory (`<state>/bin/ffmpeg`), falling back
//! to a verified system `ffmpeg` (with `libwebp` + `libopus`), and can
//! auto-provision a standalone static build into `<state>/bin/` when needed so
//! users never hit missing-dependency or version-conflict errors.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};

static RESOLVED: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();

fn bin_name() -> &'static str {
    if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    }
}

/// Private directory where ZapFast keeps its own managed FFmpeg binary.
pub fn managed_binary_path() -> PathBuf {
    crate::paths::AppDirs::discover()
        .state
        .join("bin")
        .join(bin_name())
}

/// Applies platform-specific flags (e.g. hiding the console window on Windows).
fn configure_command(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let _ = cmd;
}

/// Verifies that `candidate` runs and supports both `libwebp` and `libopus`.
fn supports_sticker_codecs(candidate: &Path) -> bool {
    let mut cmd = Command::new(candidate);
    configure_command(&mut cmd);
    let Ok(out) = cmd
        .args(["-hide_banner", "-encoders"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
    else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    text.contains("libwebp") && text.contains("libopus")
}

/// Candidate bundled locations shipped alongside the `zapfast` binary.
fn bundled_candidates() -> Vec<PathBuf> {
    let name = bin_name();
    let mut list = Vec::new();
    if let Ok(env_path) = std::env::var("ZAPFAST_FFMPEG") {
        let p = PathBuf::from(env_path.trim());
        if !p.as_os_str().is_empty() {
            list.push(p);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        let exe = exe.canonicalize().unwrap_or(exe);
        if let Some(dir) = exe.parent() {
            // Same directory as zapfast (Windows zip/MSI, Linux tarball, macOS .app/Contents/MacOS, ~/.local/bin).
            list.push(dir.join(name));
            // Standard system / AppImage / Flatpak layouts relative to bin/.
            if let Some(prefix) = dir.parent() {
                list.push(prefix.join("lib").join("zapfast").join(name));
                list.push(prefix.join("share").join("zapfast").join(name));
                list.push(prefix.join("libexec").join("zapfast").join(name));
            }
        }
    }
    list.push(managed_binary_path());
    list
}

/// Resolves the best available FFmpeg binary without downloading anything.
pub fn resolve() -> Option<PathBuf> {
    let slot = RESOLVED.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = slot.lock()
        && let Some(cached) = guard.as_ref()
        && (cached.is_file() || cached.as_os_str() == bin_name())
    {
        return Some(cached.clone());
    }

    for candidate in bundled_candidates() {
        if candidate.is_file() && supports_sticker_codecs(&candidate) {
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(candidate.clone());
            }
            return Some(candidate);
        }
    }

    let system = PathBuf::from(bin_name());
    if supports_sticker_codecs(&system) {
        if let Ok(mut guard) = slot.lock() {
            *guard = Some(system.clone());
        }
        return Some(system);
    }

    None
}

/// Returns true when a bundled, managed, or compatible system FFmpeg is ready.
pub fn available() -> bool {
    resolve().is_some()
}

/// Builds a `std::process::Command` targeting the resolved FFmpeg binary.
pub fn command() -> Command {
    let program = resolve().unwrap_or_else(|| PathBuf::from(bin_name()));
    let mut cmd = Command::new(program);
    configure_command(&mut cmd);
    cmd
}

/// Returns the resolved FFmpeg path, downloading a standalone static build into
/// ZapFast's private state directory (`<state>/bin/ffmpeg`) if none is present.
pub fn ensure_available() -> Result<PathBuf, String> {
    if let Some(found) = resolve() {
        return Ok(found);
    }
    provision_managed_ffmpeg()
}

fn static_download_url() -> Option<(&'static str, &'static str)> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => Some((
            "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-linux64-gpl.tar.xz",
            "tar.xz",
        )),
        ("linux", "aarch64") => Some((
            "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-linuxarm64-gpl.tar.xz",
            "tar.xz",
        )),
        ("windows", "x86_64") => Some((
            "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip",
            "zip",
        )),
        ("macos", "aarch64") => Some(("https://www.osxexperts.net/ffmpeg71arm.zip", "zip")),
        ("macos", "x86_64") => Some(("https://evermeet.cx/ffmpeg/getrelease/zip", "zip")),
        _ => None,
    }
}

fn http_client() -> Result<reqwest::blocking::Client, String> {
    crate::proxy::https_ready();
    let mut builder = reqwest::blocking::Client::builder()
        .user_agent(format!("ZapFastPlus/{}", env!("CARGO_PKG_VERSION")))
        .connect_timeout(std::time::Duration::from_secs(15))
        .timeout(std::time::Duration::from_secs(120));
    if let Some(proxy) = crate::proxy::reqwest_proxy() {
        builder = builder.proxy(proxy);
    }
    builder
        .build()
        .map_err(|e| format!("Could not build HTTP client for FFmpeg download: {e}"))
}

fn provision_managed_ffmpeg() -> Result<PathBuf, String> {
    let (url, kind) = static_download_url().ok_or_else(|| {
        "No bundled FFmpeg build is available for this platform. Please install ffmpeg.".to_owned()
    })?;
    let dest = managed_binary_path();
    let dir = dest
        .parent()
        .ok_or_else(|| "Invalid managed FFmpeg directory".to_owned())?;
    std::fs::create_dir_all(dir).map_err(|e| format!("Could not create FFmpeg dir: {e}"))?;

    let client = http_client()?;

    let archive_path = dir.join(format!("ffmpeg-download.{kind}"));
    let mut response = client
        .get(url)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("Failed to download bundled FFmpeg: {e}"))?;
    {
        let mut out = std::fs::File::create(&archive_path)
            .map_err(|e| format!("Could not create FFmpeg archive file: {e}"))?;
        std::io::copy(&mut response, &mut out)
            .map_err(|e| format!("Failed while saving FFmpeg archive: {e}"))?;
    }

    let tmp_bin = dir.join(format!("{}.tmp", bin_name()));
    let extract_result = match kind {
        "zip" => extract_ffmpeg_from_zip(&archive_path, &tmp_bin),
        "tar.xz" => extract_ffmpeg_from_tar_xz(&archive_path, &tmp_bin),
        _ => Err("Unsupported FFmpeg archive format".to_owned()),
    };
    let _ = std::fs::remove_file(&archive_path);
    extract_result?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp_bin, std::fs::Permissions::from_mode(0o755));
    }

    std::fs::rename(&tmp_bin, &dest)
        .map_err(|e| format!("Could not install bundled FFmpeg binary: {e}"))?;

    if !supports_sticker_codecs(&dest) {
        let _ = std::fs::remove_file(&dest);
        return Err("Downloaded FFmpeg binary is missing libwebp/libopus support.".to_owned());
    }

    if let Ok(mut guard) = RESOLVED.get_or_init(|| Mutex::new(None)).lock() {
        *guard = Some(dest.clone());
    }
    Ok(dest)
}

fn extract_ffmpeg_from_zip(archive_path: &Path, dest: &Path) -> Result<(), String> {
    let file = std::fs::File::open(archive_path).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("Invalid FFmpeg zip: {e}"))?;
    let target = bin_name();
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_dir() {
            continue;
        }
        let Ok(name) = entry.name() else {
            continue;
        };
        if Path::new(name.as_ref())
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case(target))
        {
            let mut out = std::fs::File::create(dest).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
            return Ok(());
        }
    }
    Err("FFmpeg binary not found inside downloaded zip archive.".to_owned())
}

fn extract_ffmpeg_from_tar_xz(archive_path: &Path, dest: &Path) -> Result<(), String> {
    let list_out = Command::new("tar")
        .arg("-tJf")
        .arg(archive_path)
        .output()
        .map_err(|e| format!("Failed to inspect FFmpeg tar.xz: {e}"))?;
    if !list_out.status.success() {
        return Err("Failed to list FFmpeg tar.xz archive.".to_owned());
    }
    let member = String::from_utf8_lossy(&list_out.stdout)
        .lines()
        .find(|line| line.ends_with("/bin/ffmpeg") || *line == "ffmpeg")
        .map(str::to_owned)
        .ok_or_else(|| "FFmpeg binary not found inside tar.xz archive.".to_owned())?;

    let extract_out = Command::new("tar")
        .args(["-xJf"])
        .arg(archive_path)
        .args(["-O", &member])
        .output()
        .map_err(|e| format!("Failed to extract FFmpeg from tar.xz: {e}"))?;
    if !extract_out.status.success() || extract_out.stdout.is_empty() {
        return Err("Failed to extract FFmpeg binary from tar.xz.".to_owned());
    }
    std::fs::write(dest, &extract_out.stdout).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn managed_path_points_inside_bin_directory() {
        let path = managed_binary_path();
        assert_eq!(path.file_name().and_then(|s| s.to_str()), Some(bin_name()));
        assert_eq!(
            path.parent()
                .and_then(|p| p.file_name())
                .and_then(|s| s.to_str()),
            Some("bin")
        );
    }

    #[test]
    fn http_client_installs_crypto_provider_and_builds() {
        assert!(http_client().is_ok());
        assert!(rustls::crypto::CryptoProvider::get_default().is_some());
    }
}
