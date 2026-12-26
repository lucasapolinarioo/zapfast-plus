//! Self-update from GitHub releases, through fastframe-update, plus OS and
//! Linux distro fallback installers so every installation type can update with
//! one click while keeping the user's login, chats, stickers, and settings.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, ensure};
pub use fastframe_update::{
    CHECK_INTERVAL, DownloadState, Installation, Kind, Prepared, Release, Source, Unsupported,
    Updater,
};
use fastframe_update::{MacConfig, ReqwestTransport, UpdateConfig};
use ring::signature::{ED25519, UnparsedPublicKey};
use sha2::{Digest, Sha256};

const MANIFEST_LIMIT: u64 = 1024 * 1024;

/// ZapFast Plus fork releases; pointed at the personal fork so official
/// upstream releases never overwrite fork builds.
pub const CONFIG: UpdateConfig = UpdateConfig {
    legacy_names: &[],
    macos: MacConfig {
        bundle_ids: &["me.paolino.fastsapp"],
        executable_names: &["zapfast"],
        legacy_bundle_names: &["ZapFast.app", "FastsApp.app"],
    },
    publisher_key: Some(include_str!("../assets/update-public-key.hex").trim_ascii()),
    additional_publisher_keys: &[],
    ..UpdateConfig::new(
        "lucasapolinarioo/zapfast-plus",
        "ZapFast Plus",
        "zapfast",
        env!("CARGO_PKG_VERSION"),
    )
};

/// How a non-fastframe-managed copy (such as a user-installed Linux binary,
/// `.deb`, `.rpm`, Flatpak, or non-writable Linux install) downloads and applies
/// a release automatically without touching user data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DistroStrategy {
    /// Writable Linux binary outside system directories (e.g. `~/.local/bin/zapfast`).
    LinuxUserBinary {
        executable: PathBuf,
        arch: &'static str,
    },
    /// Debian/Ubuntu `.deb` package installed via `pkexec apt-get install` / `dpkg`.
    LinuxDeb { arch: &'static str },
    /// Fedora/openSUSE `.rpm` package installed via `pkexec dnf` / `zypper` / `rpm`.
    LinuxRpm { arch: &'static str },
    /// Flatpak bundle updated via `flatpak install --user`.
    LinuxFlatpak,
    /// Fallback for immutable/Arch/read-only Linux installs: downloads the latest
    /// AppImage into `~/Applications` and launches it, keeping the same profile.
    LinuxAppImageFallback {
        dest_dir: PathBuf,
        arch: &'static str,
    },
}

/// A detected OS/distro update plan when `fastframe_update` cannot self-replace directly.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DistroPlan {
    pub label: String,
    pub strategy: DistroStrategy,
}

/// A verified, staged distro update ready to install and relaunch.
#[derive(Clone, Debug)]
pub struct DistroPrepared {
    pub version: String,
    pub strategy: DistroStrategy,
    pub staged_file: PathBuf,
    pub staging_dir: PathBuf,
}

/// Builds a proxy-aware blocking HTTP client for GitHub release API and asset downloads.
fn http_client() -> Result<reqwest::blocking::Client> {
    crate::proxy::https_ready();
    let mut builder = reqwest::blocking::Client::builder()
        .user_agent(format!("ZapFastPlus/{}", env!("CARGO_PKG_VERSION")));
    if let Some(proxy) = crate::proxy::reqwest_proxy() {
        builder = builder.proxy(proxy);
    }
    Ok(builder.build()?)
}

/// An updater on the proxy-aware reqwest client.
pub fn updater() -> anyhow::Result<Updater> {
    crate::proxy::https_ready();
    let mut builder = reqwest::blocking::Client::builder();
    if let Some(proxy) = crate::proxy::reqwest_proxy() {
        builder = builder.proxy(proxy);
    }
    Ok(Updater::new(CONFIG, ReqwestTransport::new(builder)?))
}

#[derive(serde::Deserialize)]
struct GithubLatestRelease {
    tag_name: String,
    html_url: String,
    draft: bool,
    prerelease: bool,
    published_at: Option<String>,
}

fn parse_semver_tuple(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim().trim_start_matches('v');
    let core = trimmed.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

/// Returns true when `candidate` is strictly newer than `current` (e.g. `0.23.2` > `0.23.0`).
pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    let Some(cur) = parse_semver_tuple(current) else {
        return false;
    };
    let Some(cand) = parse_semver_tuple(candidate) else {
        return false;
    };
    // Ignore pre-release tags when running a stable build unless numeric core is newer.
    if candidate.trim_start_matches('v').contains('-') && cand == cur {
        return false;
    }
    cand > cur
}

/// Checks GitHub releases for a version newer than `CONFIG.current_version`.
///
/// Falls back to querying the GitHub Releases API directly when `CONFIG.publisher_key`
/// is `None` (since `fastframe_update::Updater::check` rejects unsigned feeds).
pub fn check_for_update() -> Result<Option<Release>> {
    if CONFIG.publisher_key.is_some() {
        return updater()?.check();
    }
    let client = http_client()?;
    let url = format!(
        "https://api.github.com/repos/{}/releases/latest",
        CONFIG.repository
    );
    let body = client
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .context("Could not check the latest release on GitHub")?
        .error_for_status()
        .context("HTTP error checking GitHub releases/latest")?
        .text()
        .context("Failed to read GitHub releases/latest response")?;
    let latest: GithubLatestRelease =
        serde_json::from_str(&body).context("Invalid JSON in GitHub releases/latest")?;
    if latest.draft || latest.prerelease {
        return Ok(None);
    }
    let clean_version = latest.tag_name.trim().trim_start_matches('v').to_owned();
    if !is_newer_version(CONFIG.current_version, &clean_version) {
        return Ok(None);
    }
    Ok(Some(Release {
        version: clean_version,
        url: latest.html_url,
        published_at: latest.published_at,
    }))
}

/// Reads the Linux distribution name from `/etc/os-release`, if available.
#[cfg(target_os = "linux")]
fn linux_distro_name() -> Option<String> {
    let text = fs::read_to_string("/etc/os-release").ok()?;
    let mut pretty = None;
    let mut name = None;
    for line in text.lines() {
        if let Some(val) = line.strip_prefix("PRETTY_NAME=") {
            pretty = Some(val.trim().trim_matches('"').to_owned());
        } else if let Some(val) = line.strip_prefix("NAME=") {
            name = Some(val.trim().trim_matches('"').to_owned());
        }
    }
    pretty.or(name).filter(|s| !s.is_empty())
}

#[cfg(not(target_os = "linux"))]
#[allow(dead_code)]
fn linux_distro_name() -> Option<String> {
    None
}

/// Human-readable OS/distro and installation format label for the update modal.
pub fn platform_label(
    locale: crate::i18n::Locale,
    installation: Option<&Installation>,
    distro: Option<&DistroPlan>,
) -> String {
    if let Some(plan) = distro {
        let arch = std::env::consts::ARCH;
        let deb_arch = if arch == "aarch64" { "arm64" } else { "amd64" };
        let distro_tag = linux_distro_name()
            .map(|d| format!("Linux · {d}"))
            .unwrap_or_else(|| "Linux".to_owned());
        return match plan.strategy {
            DistroStrategy::LinuxDeb { .. } => {
                crate::i18n::gettext(locale, "{distro} · .deb package ({arch})")
                    .replace("{distro}", &distro_tag)
                    .replace("{arch}", deb_arch)
            }
            DistroStrategy::LinuxRpm { .. } => {
                crate::i18n::gettext(locale, "{distro} · .rpm package ({arch})")
                    .replace("{distro}", &distro_tag)
                    .replace("{arch}", arch)
            }
            DistroStrategy::LinuxUserBinary { .. } => {
                crate::i18n::gettext(locale, "{distro} · Local binary ({arch})")
                    .replace("{distro}", &distro_tag)
                    .replace("{arch}", arch)
            }
            DistroStrategy::LinuxFlatpak | DistroStrategy::LinuxAppImageFallback { .. } => {
                plan.label.clone()
            }
        };
    }
    let arch = std::env::consts::ARCH;
    match installation.map(|i| i.kind) {
        Some(Kind::AppImage) => {
            if let Some(name) = linux_distro_name() {
                format!("Linux · {name} · AppImage ({arch})")
            } else {
                format!("Linux · AppImage ({arch})")
            }
        }
        Some(Kind::WindowsInstaller) => {
            crate::i18n::gettext(locale, "Windows · MSI Installer ({arch})").replace("{arch}", arch)
        }
        Some(Kind::MacBundle) => "macOS · Universal (.dmg)".to_owned(),
        Some(Kind::Portable) => {
            if cfg!(windows) {
                crate::i18n::gettext(locale, "Windows · Portable (.zip, {arch})")
                    .replace("{arch}", arch)
            } else if let Some(name) = linux_distro_name() {
                crate::i18n::gettext(locale, "Linux · {name} · Portable (.tar.gz, {arch})")
                    .replace("{name}", &name)
                    .replace("{arch}", arch)
            } else {
                crate::i18n::gettext(locale, "Linux · Portable (.tar.gz, {arch})")
                    .replace("{arch}", arch)
            }
        }
        Some(_) | None => {
            if cfg!(windows) {
                format!("Windows ({arch})")
            } else if cfg!(target_os = "macos") {
                format!("macOS ({arch})")
            } else if let Some(name) = linux_distro_name() {
                format!("Linux · {name} ({arch})")
            } else {
                format!("Linux ({arch})")
            }
        }
    }
}

/// Detects an automatic Linux OS/distro update plan when `fastframe_update`
/// reports the installation as not directly self-managed.
#[cfg(target_os = "linux")]
pub fn detect_distro_plan() -> Option<DistroPlan> {
    let arch = match std::env::consts::ARCH {
        "x86_64" => "x86_64",
        "aarch64" => "aarch64",
        _ => return None,
    };
    let deb_arch = if arch == "aarch64" { "arm64" } else { "amd64" };
    let distro_tag = linux_distro_name()
        .map(|d| format!("Linux · {d}"))
        .unwrap_or_else(|| "Linux".to_owned());

    let exe = std::env::current_exe()
        .ok()
        .and_then(|p| p.canonicalize().ok().or(Some(p)))?;
    let exe_str = exe.to_string_lossy();

    if std::env::var_os("FLATPAK_ID").is_some() || exe_str.starts_with("/app/") {
        if arch == "x86_64" {
            return Some(DistroPlan {
                label: format!("{distro_tag} · Flatpak (x86_64)"),
                strategy: DistroStrategy::LinuxFlatpak,
            });
        }
        return None;
    }

    if command_owns_file("dpkg-query", &["-S"], &exe) {
        return Some(DistroPlan {
            label: format!("{distro_tag} · .deb package ({deb_arch})"),
            strategy: DistroStrategy::LinuxDeb { arch: deb_arch },
        });
    }
    if command_owns_file("rpm", &["-qf"], &exe) {
        return Some(DistroPlan {
            label: format!("{distro_tag} · .rpm package ({arch})"),
            strategy: DistroStrategy::LinuxRpm { arch },
        });
    }

    // User-owned local binary (e.g. ~/.local/bin/zapfast installed via install-user.sh).
    let in_system_dir = ["/usr/", "/bin/", "/sbin/", "/opt/", "/nix/"]
        .iter()
        .any(|prefix| exe_str.starts_with(prefix));
    if !in_system_dir && is_parent_writable(&exe) {
        return Some(DistroPlan {
            label: format!("{distro_tag} · Local binary ({arch})"),
            strategy: DistroStrategy::LinuxUserBinary {
                executable: exe,
                arch,
            },
        });
    }

    // Fallback on Arch/CachyOS/system installs: download the AppImage into ~/Applications.
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    Some(DistroPlan {
        label: format!("{distro_tag} · AppImage ({arch})"),
        strategy: DistroStrategy::LinuxAppImageFallback {
            dest_dir: home.join("Applications"),
            arch,
        },
    })
}

#[cfg(not(target_os = "linux"))]
pub fn detect_distro_plan() -> Option<DistroPlan> {
    None
}

#[cfg(target_os = "linux")]
fn command_owns_file(program: &str, args: &[&str], path: &Path) -> bool {
    std::process::Command::new(program)
        .args(args)
        .arg(path)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

#[cfg(target_os = "linux")]
fn is_parent_writable(path: &Path) -> bool {
    let Some(parent) = path.parent() else {
        return false;
    };
    let probe = parent.join(format!(".zapfast-write-probe-{}", std::process::id()));
    match File::create(&probe) {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// Asset filename candidates (in preference order) for a distro update strategy.
pub fn distro_asset_candidates(version: &str, strategy: &DistroStrategy) -> Vec<String> {
    let clean = version.trim_start_matches('v');
    match strategy {
        DistroStrategy::LinuxUserBinary { arch, .. } => vec![
            format!("zapfast-v{clean}-{arch}-unknown-linux-gnu.tar.gz"),
            format!("zapfast-{clean}-{arch}.AppImage"),
        ],
        DistroStrategy::LinuxDeb { arch } => vec![
            format!("zapfast_{clean}_{arch}.deb"),
            format!(
                "zapfast-{clean}-{}.AppImage",
                if *arch == "arm64" {
                    "aarch64"
                } else {
                    "x86_64"
                }
            ),
        ],
        DistroStrategy::LinuxRpm { arch } => vec![
            format!("zapfast-{clean}-1.{arch}.rpm"),
            format!("zapfast-{clean}-{arch}.AppImage"),
        ],
        DistroStrategy::LinuxFlatpak => vec![
            format!("zapfast-v{clean}-x86_64.flatpak"),
            format!("zapfast-{clean}-x86_64.AppImage"),
        ],
        DistroStrategy::LinuxAppImageFallback { arch, .. } => vec![
            format!("zapfast-{clean}-{arch}.AppImage"),
            format!("zapfast-v{clean}-{arch}-unknown-linux-gnu.tar.gz"),
        ],
    }
}

#[derive(serde::Deserialize)]
struct GithubRelease {
    assets: Vec<GithubAsset>,
}

#[derive(serde::Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
    size: u64,
}

/// Parses a GNU `sha256sum` file into a map of `filename -> lowercase hex sha256`.
pub fn parse_checksums(text: &str) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(hash) = parts.next() else {
            continue;
        };
        let Some(name) = parts.next() else {
            continue;
        };
        if hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()) {
            let name = name.trim_start_matches('*').trim_start_matches("./");
            map.insert(name.to_owned(), hash.to_ascii_lowercase());
        }
    }
    map
}

fn decode_publisher_key(hex: &str) -> Result<[u8; 32]> {
    let hex = hex.trim();
    ensure!(
        hex.len() == 64 && hex.is_ascii(),
        "Invalid embedded update public key"
    );
    let mut key = [0u8; 32];
    for (index, byte) in key.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[index * 2..index * 2 + 2], 16)
            .context("Invalid embedded update public key")?;
    }
    Ok(key)
}

fn trusted_publisher_keys(config: &UpdateConfig) -> Result<Vec<[u8; 32]>> {
    config
        .publisher_key
        .into_iter()
        .chain(config.additional_publisher_keys.iter().copied())
        .map(decode_publisher_key)
        .collect()
}

fn verify_manifest_signature(manifest: &[u8], signature: &[u8], keys: &[[u8; 32]]) -> Result<()> {
    ensure!(
        !keys.is_empty() && signature.len() == 64,
        "Invalid update publisher signature"
    );
    for key in keys {
        if UnparsedPublicKey::new(&ED25519, key)
            .verify(manifest, signature)
            .is_ok()
        {
            return Ok(());
        }
    }
    Err(anyhow!(
        "The update publisher signature could not be verified"
    ))
}

fn verify_manifest_and_expected_sha(
    manifest: &[u8],
    signature: Option<&[u8]>,
    keys: &[[u8; 32]],
    asset_name: &str,
) -> Result<String> {
    if !keys.is_empty() {
        let signature = signature.ok_or_else(|| anyhow!("Release is missing checksums.txt.sig"))?;
        verify_manifest_signature(manifest, signature, keys)?;
    }
    let text = std::str::from_utf8(manifest).context("Invalid checksums.txt encoding")?;
    parse_checksums(text)
        .remove(asset_name)
        .ok_or_else(|| anyhow!("No SHA-256 checksum entry found for {asset_name} in checksums.txt"))
}

fn create_staging_dir_in(parent: &Path) -> Result<tempfile::TempDir> {
    match fs::symlink_metadata(parent) {
        Ok(meta) => {
            ensure!(
                !meta.file_type().is_symlink(),
                "Staging parent directory must not be a symlink"
            );
            ensure!(
                meta.file_type().is_dir(),
                "Staging parent path is not a directory"
            );
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            let mut dir_builder = fs::DirBuilder::new();
            dir_builder.recursive(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                dir_builder.mode(0o700);
            }
            dir_builder
                .create(parent)
                .context("Could not create update staging parent directory")?;
        }
        Err(err) => {
            return Err(err).context("Could not inspect update staging parent directory");
        }
    }
    let mut builder = tempfile::Builder::new();
    builder.prefix("zapfast-plus-update-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    builder
        .tempdir_in(parent)
        .context("Could not create private staging directory")
}

fn create_staging_dir() -> Result<tempfile::TempDir> {
    let cache_updates = crate::paths::AppDirs::discover().cache.join("updates");
    if let Ok(dir) = create_staging_dir_in(&cache_updates) {
        return Ok(dir);
    }
    create_staging_dir_in(&std::env::temp_dir())
}

fn create_staged_file(path: &Path) -> Result<File> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .context("Could not write downloaded file")
}

/// Downloads and verifies a distro-specific package from the GitHub release.
pub fn download_distro_update(
    release: &Release,
    plan: &DistroPlan,
    mut progress: impl FnMut(u64, u64),
) -> Result<DistroPrepared> {
    let client = http_client()?;
    let version = release.version.trim_start_matches('v').to_owned();
    ensure!(
        !version.is_empty() && !version.contains(['/', '\\', '?']) && !version.contains(".."),
        "Invalid release version"
    );
    let keys = trusted_publisher_keys(&CONFIG)?;
    let api_url = format!(
        "https://api.github.com/repos/{}/releases/tags/v{version}",
        CONFIG.repository
    );
    let body = client
        .get(&api_url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .context("Could not query GitHub release")?
        .error_for_status()
        .context("Release not found on GitHub")?
        .text()
        .context("Failed to read GitHub releases API response")?;
    let gh_release: GithubRelease =
        serde_json::from_str(&body).context("Invalid GitHub releases API response")?;

    let candidates = distro_asset_candidates(&version, &plan.strategy);
    let asset = candidates
        .iter()
        .find_map(|wanted| gh_release.assets.iter().find(|a| a.name == *wanted))
        .ok_or_else(|| {
            anyhow!(
                "No compatible package ({}) found in release v{version}.",
                candidates.join(", ")
            )
        })?;
    ensure!(
        !asset.name.contains(['/', '\\']) && !asset.name.contains(".."),
        "Invalid update asset filename"
    );

    let sums_asset = gh_release
        .assets
        .iter()
        .find(|a| a.name == "checksums.txt")
        .ok_or_else(|| anyhow!("Release v{version} is missing checksums.txt"))?;
    ensure!(
        sums_asset.size <= MANIFEST_LIMIT,
        "Invalid checksums.txt size"
    );
    let mut manifest_bytes = Vec::new();
    client
        .get(&sums_asset.browser_download_url)
        .send()
        .context("Failed to download checksums.txt")?
        .error_for_status()
        .context("HTTP error downloading checksums.txt")?
        .take(MANIFEST_LIMIT + 1)
        .read_to_end(&mut manifest_bytes)
        .context("Failed to read checksums.txt")?;
    ensure!(
        manifest_bytes.len() as u64 <= MANIFEST_LIMIT,
        "checksums.txt exceeds maximum allowed size"
    );

    let sig_bytes = if !keys.is_empty() {
        let sig_asset = gh_release
            .assets
            .iter()
            .find(|a| a.name == "checksums.txt.sig")
            .ok_or_else(|| anyhow!("Release v{version} is missing checksums.txt.sig"))?;
        ensure!(sig_asset.size == 64, "Invalid checksums.txt.sig size");
        let mut bytes = Vec::new();
        client
            .get(&sig_asset.browser_download_url)
            .send()
            .context("Failed to download checksums.txt.sig")?
            .error_for_status()
            .context("HTTP error downloading checksums.txt.sig")?
            .take(65)
            .read_to_end(&mut bytes)
            .context("Failed to read checksums.txt.sig")?;
        Some(bytes)
    } else {
        None
    };

    let expected_sha = verify_manifest_and_expected_sha(
        &manifest_bytes,
        sig_bytes.as_deref(),
        &keys,
        &asset.name,
    )?;

    let staging_temp = create_staging_dir()?;
    let staged_file = staging_temp.path().join(&asset.name);

    let mut resp = client
        .get(&asset.browser_download_url)
        .send()
        .context("Failed to download update package")?
        .error_for_status()
        .context("HTTP error downloading update")?;
    let total = resp.content_length().unwrap_or(asset.size);
    let mut out = create_staged_file(&staged_file)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut received = 0u64;
    progress(0, total);
    loop {
        let n = resp.read(&mut buf)?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n])?;
        hasher.update(&buf[..n]);
        received += n as u64;
        progress(received, total);
    }
    out.flush()?;
    drop(out);

    let actual: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    ensure!(
        actual == expected_sha,
        "SHA-256 verification failed for downloaded file ({}).",
        asset.name
    );

    let strategy = if asset.name.ends_with(".AppImage") {
        match &plan.strategy {
            DistroStrategy::LinuxAppImageFallback { dest_dir, arch } => {
                DistroStrategy::LinuxAppImageFallback {
                    dest_dir: dest_dir.clone(),
                    arch,
                }
            }
            _ => {
                let home = std::env::var_os("HOME")
                    .map(PathBuf::from)
                    .unwrap_or_else(std::env::temp_dir);
                let arch = if asset.name.contains("aarch64") {
                    "aarch64"
                } else {
                    "x86_64"
                };
                DistroStrategy::LinuxAppImageFallback {
                    dest_dir: home.join("Applications"),
                    arch,
                }
            }
        }
    } else {
        plan.strategy.clone()
    };

    let staging_dir = staging_temp.keep();
    Ok(DistroPrepared {
        version,
        strategy,
        staged_file,
        staging_dir,
    })
}

/// Launches a detached helper that waits for this process to quit, installs the
/// verified update without touching user data/login, and restarts ZapFast Plus.
#[cfg(target_os = "linux")]
pub fn apply_distro_update(prepared: DistroPrepared, arguments: Vec<String>) -> Result<()> {
    let staging = prepared.staging_dir.clone();
    let result = apply_distro_update_inner(prepared, arguments);
    if result.is_err() {
        let _ = fs::remove_dir_all(&staging);
    }
    result
}

#[cfg(target_os = "linux")]
fn apply_distro_update_inner(prepared: DistroPrepared, arguments: Vec<String>) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let pid = std::process::id();
    let staged = prepared.staged_file.clone();
    let staging = prepared.staging_dir.clone();

    let script_path = staging.join("apply-update.sh");
    let mut script = String::from("#!/bin/sh\nset -eu\n");
    script.push_str(&format!(
        "PID={pid}\n\
         i=0\n\
         while kill -0 \"$PID\" 2>/dev/null && [ \"$i\" -lt 150 ]; do\n\
           sleep 0.2\n\
           i=$((i + 1))\n\
         done\n"
    ));

    let extra_args = arguments
        .iter()
        .map(|arg| shell_quote(arg))
        .collect::<Vec<_>>()
        .join(" ");

    match prepared.strategy {
        DistroStrategy::LinuxUserBinary { executable, .. } => {
            let unpacked = staging.join("unpacked");
            fs::create_dir_all(&unpacked)?;
            let status = std::process::Command::new("tar")
                .args(["-xzf"])
                .arg(&staged)
                .arg("-C")
                .arg(&unpacked)
                .status()
                .context("Failed to extract .tar.gz archive")?;
            ensure!(status.success(), "Error extracting .tar.gz package");
            let new_bin = find_binary_named(&unpacked, "zapfast")
                .ok_or_else(|| anyhow!("zapfast binary not found in downloaded package"))?;
            fs::set_permissions(&new_bin, fs::Permissions::from_mode(0o755))?;
            let probe = std::process::Command::new(&new_bin)
                .arg("--version")
                .output()
                .context("Failed to verify new binary version")?;
            ensure!(
                probe.status.success(),
                "New binary failed the --version check"
            );
            let backup = executable.with_extension("prev");
            script.push_str(&format!(
                "cp -f {} {}\n\
                 install -m 755 {} {}\n\
                 rm -rf {}\n\
                 nohup {} {} >/dev/null 2>&1 &\n",
                shell_quote(&executable.to_string_lossy()),
                shell_quote(&backup.to_string_lossy()),
                shell_quote(&new_bin.to_string_lossy()),
                shell_quote(&executable.to_string_lossy()),
                shell_quote(&staging.to_string_lossy()),
                shell_quote(&executable.to_string_lossy()),
                extra_args,
            ));
        }
        DistroStrategy::LinuxDeb { .. } => {
            let deb = shell_quote(&staged.to_string_lossy());
            script.push_str(&format!(
                "if command -v pkexec >/dev/null 2>&1; then\n\
                   pkexec apt-get install -y {deb} || pkexec dpkg -i {deb}\n\
                 else\n\
                   dpkg -i {deb}\n\
                 fi\n\
                 rm -rf {}\n\
                 nohup zapfast {extra_args} >/dev/null 2>&1 &\n",
                shell_quote(&staging.to_string_lossy()),
            ));
        }
        DistroStrategy::LinuxRpm { .. } => {
            let rpm = shell_quote(&staged.to_string_lossy());
            script.push_str(&format!(
                "if command -v dnf >/dev/null 2>&1; then\n\
                   pkexec dnf install -y {rpm}\n\
                 elif command -v zypper >/dev/null 2>&1; then\n\
                   pkexec zypper --non-interactive install --allow-unsigned-rpm {rpm}\n\
                 else\n\
                   pkexec rpm -Uvh {rpm}\n\
                 fi\n\
                 rm -rf {}\n\
                 nohup zapfast {extra_args} >/dev/null 2>&1 &\n",
                shell_quote(&staging.to_string_lossy()),
            ));
        }
        DistroStrategy::LinuxFlatpak => {
            let bundle = shell_quote(&staged.to_string_lossy());
            script.push_str(&format!(
                "if command -v flatpak-spawn >/dev/null 2>&1; then\n\
                   flatpak-spawn --host flatpak install --user -y {bundle}\n\
                   flatpak-spawn --host nohup flatpak run rocks.zapfast.ZapFast {extra_args} >/dev/null 2>&1 &\n\
                 else\n\
                   flatpak install --user -y {bundle}\n\
                   nohup flatpak run rocks.zapfast.ZapFast {extra_args} >/dev/null 2>&1 &\n\
                 fi\n\
                 rm -rf {}\n",
                shell_quote(&staging.to_string_lossy()),
            ));
        }
        DistroStrategy::LinuxAppImageFallback { dest_dir, .. } => {
            fs::create_dir_all(&dest_dir)?;
            let name = staged
                .file_name()
                .ok_or_else(|| anyhow!("Invalid AppImage filename"))?;
            let target = dest_dir.join(name);
            fs::copy(&staged, &target).context("Failed to copy AppImage to ~/Applications")?;
            fs::set_permissions(&target, fs::Permissions::from_mode(0o755))?;
            script.push_str(&format!(
                "rm -rf {}\n\
                 nohup {} {extra_args} >/dev/null 2>&1 &\n",
                shell_quote(&staging.to_string_lossy()),
                shell_quote(&target.to_string_lossy()),
            ));
        }
    }

    fs::write(&script_path, script)?;
    fs::set_permissions(&script_path, fs::Permissions::from_mode(0o755))?;
    std::process::Command::new("sh")
        .arg(&script_path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .context("Could not start update installer")?;
    Ok(())
}

#[cfg(not(target_os = "linux"))]
pub fn apply_distro_update(_prepared: DistroPrepared, _arguments: Vec<String>) -> Result<()> {
    Err(anyhow!(
        "Automatic installation uses the native updater on this platform."
    ))
}

#[cfg(target_os = "linux")]
fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

#[cfg(target_os = "linux")]
fn find_binary_named(root: &Path, name: &str) -> Option<PathBuf> {
    let entries = fs::read_dir(root).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() && path.file_name().is_some_and(|n| n == name) {
            return Some(path);
        }
        if path.is_dir()
            && let Some(found) = find_binary_named(&path, name)
        {
            return Some(found);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_config_is_valid() {
        CONFIG.validate().unwrap();
        assert_eq!(CONFIG.current_version, env!("CARGO_PKG_VERSION"));
        assert_eq!(CONFIG.slug, "zapfast");
        assert!(CONFIG.macos.bundle_ids.contains(&"me.paolino.fastsapp"));
    }

    #[test]
    fn the_updater_starts_on_github() {
        assert!(updater().unwrap().source().is_github());
    }

    #[test]
    fn http_client_installs_crypto_provider_and_builds() {
        assert!(http_client().is_ok());
        assert!(rustls::crypto::CryptoProvider::get_default().is_some());
    }

    #[test]
    fn parses_gnu_checksums_and_picks_distro_assets() {
        let hash = "0123456789abcdef".repeat(4);
        let text =
            format!("{hash}  zapfast-0.23.0-x86_64.AppImage\n{hash} *./zapfast_0.23.0_amd64.deb\n");
        let parsed = parse_checksums(&text);
        assert_eq!(parsed.get("zapfast-0.23.0-x86_64.AppImage"), Some(&hash));
        assert_eq!(parsed.get("zapfast_0.23.0_amd64.deb"), Some(&hash));

        let deb = distro_asset_candidates("v0.23.0", &DistroStrategy::LinuxDeb { arch: "amd64" });
        assert_eq!(deb[0], "zapfast_0.23.0_amd64.deb");
        let rpm = distro_asset_candidates("0.23.0", &DistroStrategy::LinuxRpm { arch: "x86_64" });
        assert_eq!(rpm[0], "zapfast-0.23.0-1.x86_64.rpm");
        let bin = distro_asset_candidates(
            "0.23.0",
            &DistroStrategy::LinuxUserBinary {
                executable: PathBuf::from("/home/u/.local/bin/zapfast"),
                arch: "x86_64",
            },
        );
        assert_eq!(bin[0], "zapfast-v0.23.0-x86_64-unknown-linux-gnu.tar.gz");
    }

    #[test]
    fn compares_release_versions_cleanly() {
        assert!(is_newer_version("0.23.0", "v0.23.1"));
        assert!(is_newer_version("0.23.1", "0.24.0"));
        assert!(is_newer_version("0.23.1", "1.0.0"));
        assert!(!is_newer_version("0.23.1", "v0.23.1"));
        assert!(!is_newer_version("0.23.2", "v0.23.1"));
        assert!(!is_newer_version("0.23.1", "v0.23.1-rc1"));
    }

    #[test]
    fn distro_manifest_verification_requires_valid_signature_and_matching_checksum() {
        use ring::signature::{Ed25519KeyPair, KeyPair};

        let embedded_keys = trusted_publisher_keys(&CONFIG).unwrap();
        assert_eq!(embedded_keys.len(), 1);

        let keypair = Ed25519KeyPair::from_seed_unchecked(&[42; 32]).unwrap();
        let other_keypair = Ed25519KeyPair::from_seed_unchecked(&[43; 32]).unwrap();
        let public: [u8; 32] = keypair.public_key().as_ref().try_into().unwrap();
        let other_public: [u8; 32] = other_keypair.public_key().as_ref().try_into().unwrap();

        let hash = "0123456789abcdef".repeat(4);
        let manifest = format!("{hash}  zapfast_0.27.4_amd64.deb\n");
        let sig = keypair.sign(manifest.as_bytes());

        let expected = verify_manifest_and_expected_sha(
            manifest.as_bytes(),
            Some(sig.as_ref()),
            &[public],
            "zapfast_0.27.4_amd64.deb",
        )
        .unwrap();
        assert_eq!(expected, hash);

        assert!(
            verify_manifest_and_expected_sha(
                manifest.as_bytes(),
                Some(sig.as_ref()),
                &[other_public, public],
                "zapfast_0.27.4_amd64.deb",
            )
            .is_ok()
        );

        assert!(
            verify_manifest_and_expected_sha(
                manifest.as_bytes(),
                Some(sig.as_ref()),
                &[public],
                "zapfast_0.27.4_arm64.deb",
            )
            .is_err()
        );

        assert!(
            verify_manifest_and_expected_sha(
                manifest.as_bytes(),
                None,
                &[],
                "zapfast_0.27.4_arm64.deb",
            )
            .is_err()
        );

        assert!(
            verify_manifest_and_expected_sha(
                manifest.as_bytes(),
                None,
                &[public],
                "zapfast_0.27.4_amd64.deb",
            )
            .is_err()
        );

        let mut bad_sig = sig.as_ref().to_vec();
        bad_sig[0] ^= 1;
        assert!(
            verify_manifest_and_expected_sha(
                manifest.as_bytes(),
                Some(&bad_sig),
                &[public],
                "zapfast_0.27.4_amd64.deb",
            )
            .is_err()
        );

        assert!(
            verify_manifest_and_expected_sha(
                manifest.as_bytes(),
                Some(sig.as_ref()),
                &[other_public],
                "zapfast_0.27.4_amd64.deb",
            )
            .is_err()
        );

        let tampered = format!("{hash}  zapfast_0.27.4_amd64.deb\n{hash}  extra.deb\n");
        assert!(
            verify_manifest_and_expected_sha(
                tampered.as_bytes(),
                Some(sig.as_ref()),
                &[public],
                "zapfast_0.27.4_amd64.deb",
            )
            .is_err()
        );
    }

    #[test]
    fn staging_dir_creates_unique_private_directory_and_rejects_symlinks() {
        let root = tempfile::tempdir().unwrap();
        let predictable = root
            .path()
            .join(format!("zapfast-plus-update-0.27.4-{}", std::process::id()));
        fs::create_dir_all(&predictable).unwrap();
        let sentinel = predictable.join("sentinel.txt");
        fs::write(&sentinel, b"untouched").unwrap();

        let first = create_staging_dir_in(root.path()).unwrap();
        let second = create_staging_dir_in(root.path()).unwrap();

        assert_ne!(first.path(), second.path());
        assert_ne!(first.path(), predictable.as_path());
        assert_ne!(second.path(), predictable.as_path());
        assert_eq!(first.path().parent(), Some(root.path()));
        assert!(
            first
                .path()
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("zapfast-plus-update-"))
        );
        assert_eq!(fs::read(&sentinel).unwrap(), b"untouched");

        let collision = first.path().join("zapfast_0.27.4_amd64.deb");
        fs::write(&collision, b"existing").unwrap();
        assert!(create_staged_file(&collision).is_err());

        #[cfg(unix)]
        {
            use std::os::unix::fs::{PermissionsExt, symlink};

            let mode = fs::symlink_metadata(first.path())
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o700);

            let target = root.path().join("real-target");
            fs::create_dir(&target).unwrap();
            let link_parent = root.path().join("symlink-parent");
            symlink(&target, &link_parent).unwrap();
            assert!(create_staging_dir_in(&link_parent).is_err());
            assert_eq!(fs::read_dir(&target).unwrap().count(), 0);

            let link_file = first.path().join("linked.deb");
            symlink(root.path().join("elsewhere"), &link_file).unwrap();
            assert!(create_staged_file(&link_file).is_err());
        }
    }
}
