//! macOS: install the media helpers (yt-dlp, FFmpeg, ffprobe, Deno) when they are
//! missing or too old. yt-dlp and Deno come from their latest GitHub releases and
//! are checked against the SHA-256 digest GitHub publishes for the asset; FFmpeg
//! comes from the latest release build at ffmpeg.martin-riedl.de, checked against
//! the SHA-256 file published beside it. Nothing becomes executable unverified.
//! Helpers live in the app's private data folder only.
use futures_util::StreamExt;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};
use tokio::io::AsyncWriteExt;

const USER_AGENT: &str = "mac-download-manager";
const MAX_ASSET_BYTES: u64 = 400 * 1024 * 1024;
const YTDLP_UPDATE_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);

static INSTALLING: AtomicBool = AtomicBool::new(false);

/// True while helpers are being downloaded, so callers can explain the wait.
pub fn installing() -> bool {
    INSTALLING.load(Ordering::Relaxed)
}

enum Kind {
    Binary,
    ZipEntry(&'static str),
}

enum Source {
    /// Latest GitHub release asset, verified with GitHub's published digest.
    GitHub { repo: &'static str, asset: String },
    /// Latest release build from ffmpeg.martin-riedl.de, verified with its .sha256.
    Riedl { arch: &'static str },
}

struct Tool {
    name: &'static str,
    source: Source,
    kind: Kind,
}

const RIEDL: &str = "https://ffmpeg.martin-riedl.de";

fn tools() -> Vec<Tool> {
    let (riedl, long) = if cfg!(target_arch = "aarch64") {
        ("arm64", "aarch64")
    } else {
        ("amd64", "x86_64")
    };
    vec![
        Tool {
            name: "yt-dlp",
            source: Source::GitHub { repo: "yt-dlp/yt-dlp", asset: "yt-dlp_macos".into() },
            kind: Kind::Binary,
        },
        Tool { name: "ffmpeg", source: Source::Riedl { arch: riedl }, kind: Kind::ZipEntry("ffmpeg") },
        Tool { name: "ffprobe", source: Source::Riedl { arch: riedl }, kind: Kind::ZipEntry("ffprobe") },
        Tool {
            name: "deno",
            source: Source::GitHub { repo: "denoland/deno", asset: format!("deno-{long}-apple-darwin.zip") },
            kind: Kind::ZipEntry("deno"),
        },
    ]
}

/// The private folder that holds downloaded helpers (also on the tool PATH).
pub fn managed_bin_dir() -> Result<PathBuf, String> {
    Ok(crate::platform::resolve_app_data_dir()?.join("bin"))
}

fn find(name: &str) -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    let uid = crate::trusted_executable::current_uid().ok()?;
    let path = crate::platform::tool_search_path(Path::new(&home));
    crate::platform::tool_on_path(name, &path, uid)
}

fn available(name: &str) -> bool {
    match name {
        // The HLS paths pass -allowed_segment_extensions (FFmpeg 7.1+).
        "ffmpeg" => find("ffmpeg").is_some_and(|ffmpeg| ffmpeg_supports_hls_options(&ffmpeg)),
        _ => find(name).is_some(),
    }
}

fn ffmpeg_supports_hls_options(ffmpeg: &Path) -> bool {
    std::process::Command::new(ffmpeg)
        .args(["-hide_banner", "-h", "demuxer=hls"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .is_ok_and(|output| {
            String::from_utf8_lossy(&output.stdout).contains("allowed_segment_extensions")
        })
}

/// Install whatever is missing; returns the names of helpers installed now.
pub async fn ensure_media_tools() -> Vec<&'static str> {
    let Ok(bin) = managed_bin_dir() else { return Vec::new() };
    if let Err(error) = create_private_dir(&bin) {
        eprintln!("Media tools: {error}");
        return Vec::new();
    }
    let client = match reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(900))
        .build()
    {
        Ok(client) => client,
        Err(error) => {
            eprintln!("Media tools: {error}");
            return Vec::new();
        }
    };
    let mut installed = Vec::new();
    INSTALLING.store(true, Ordering::Relaxed);
    let ffmpeg_ok = available("ffmpeg");
    for tool in tools() {
        // Any working JavaScript runtime is enough for yt-dlp; ffprobe follows ffmpeg.
        let present = match tool.name {
            "deno" => available("deno") || available("node"),
            "ffmpeg" => ffmpeg_ok,
            "ffprobe" => ffmpeg_ok && available("ffprobe"),
            name => available(name),
        };
        if present {
            continue;
        }
        match install(&client, &bin, &tool).await {
            Ok(()) => {
                eprintln!("Media tools: installed {}", tool.name);
                installed.push(tool.name);
            }
            Err(error) => eprintln!("Media tools: could not install {}: {error}", tool.name),
        }
    }
    INSTALLING.store(false, Ordering::Relaxed);
    if !installed.contains(&"yt-dlp") {
        update_ytdlp_if_due(&bin).await;
    }
    installed
}

fn create_private_dir(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(path)
        .map_err(|error| format!("cannot create {}: {error}", path.display()))
}

/// Download address, expected SHA-256 and (when known) exact size of the latest build.
async fn resolve(client: &reqwest::Client, tool: &Tool) -> Result<(String, String, Option<u64>), String> {
    match &tool.source {
        Source::GitHub { repo, asset } => github_asset(client, repo, asset).await,
        Source::Riedl { arch } => riedl_build(arch, tool.name).await,
    }
}

async fn github_asset(client: &reqwest::Client, repo: &str, asset_name: &str) -> Result<(String, String, Option<u64>), String> {
    let api = format!("https://api.github.com/repos/{repo}/releases/latest");
    let body = client.get(&api)
        .header("Accept", "application/vnd.github+json")
        .send().await.map_err(|e| e.to_string())?
        .error_for_status().map_err(|e| e.to_string())?
        .bytes().await.map_err(|e| e.to_string())?;
    let release: serde_json::Value = serde_json::from_slice(&body).map_err(|e| e.to_string())?;
    let asset = release["assets"].as_array()
        .and_then(|assets| assets.iter().find(|asset| asset["name"] == asset_name))
        .ok_or_else(|| format!("{asset_name} is missing from the latest {repo} release"))?;
    let url = asset["browser_download_url"].as_str().unwrap_or_default();
    if !url.starts_with(&format!("https://github.com/{repo}/releases/download/")) {
        return Err("unexpected download address".into());
    }
    let digest = asset["digest"].as_str().and_then(|d| d.strip_prefix("sha256:"))
        .and_then(valid_sha256)
        .ok_or("the release does not publish a SHA-256 digest")?;
    let size = asset["size"].as_u64().unwrap_or(0);
    if size == 0 || size > MAX_ASSET_BYTES {
        return Err(format!("unexpected asset size {size}"));
    }
    Ok((url.to_string(), digest, Some(size)))
}

async fn riedl_build(arch: &str, name: &str) -> Result<(String, String, Option<u64>), String> {
    // The "latest release" address redirects to a versioned build folder.
    let no_redirect = reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(30))
        .build().map_err(|e| e.to_string())?;
    let latest = format!("{RIEDL}/redirect/latest/macos/{arch}/release/{name}.zip");
    let response = no_redirect.get(&latest).send().await.map_err(|e| e.to_string())?;
    let location = response.headers().get(reqwest::header::LOCATION)
        .and_then(|value| value.to_str().ok())
        .ok_or("FFmpeg build server did not name a latest build")?;
    let url = if location.starts_with('/') { format!("{RIEDL}{location}") } else { location.to_string() };
    if !url.starts_with(&format!("{RIEDL}/download/macos/{arch}/")) || !url.ends_with(&format!("/{name}.zip")) {
        return Err("unexpected FFmpeg download address".into());
    }
    let checksum = no_redirect.get(format!("{url}.sha256")).send().await.map_err(|e| e.to_string())?
        .error_for_status().map_err(|e| e.to_string())?
        .text().await.map_err(|e| e.to_string())?;
    let digest = checksum.split_whitespace().next().and_then(valid_sha256)
        .ok_or("FFmpeg build has no valid SHA-256 file")?;
    Ok((url, digest, None))
}

fn valid_sha256(hex: &str) -> Option<String> {
    (hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit())).then(|| hex.to_ascii_lowercase())
}

async fn install(client: &reqwest::Client, bin: &Path, tool: &Tool) -> Result<(), String> {
    let (url, digest, size) = resolve(client, tool).await?;
    let download = bin.join(format!(".{}.download", tool.name));
    let _ = std::fs::remove_file(&download);
    let result = async {
        let mut response = client.get(&url).send().await.map_err(|e| e.to_string())?
            .error_for_status().map_err(|e| e.to_string())?
            .bytes_stream();
        let mut file = tokio::fs::OpenOptions::new().write(true).create_new(true).mode(0o600)
            .open(&download).await.map_err(|e| e.to_string())?;
        let mut hasher = Sha256::new();
        let mut written: u64 = 0;
        while let Some(chunk) = response.next().await {
            let chunk = chunk.map_err(|e| e.to_string())?;
            written += chunk.len() as u64;
            if written > size.unwrap_or(MAX_ASSET_BYTES) {
                return Err("download is larger than expected".to_string());
            }
            hasher.update(&chunk);
            file.write_all(&chunk).await.map_err(|e| e.to_string())?;
        }
        file.sync_all().await.map_err(|e| e.to_string())?;
        drop(file);
        if size.is_some_and(|size| written != size) {
            return Err(format!("incomplete download ({written} of {} bytes)", size.unwrap_or(0)));
        }
        if format!("{:x}", hasher.finalize()) != digest {
            return Err("SHA-256 digest mismatch; file discarded".into());
        }
        let executable = match tool.kind {
            Kind::Binary => download.clone(),
            Kind::ZipEntry(entry) => extract_zip_entry(&download, entry, bin)?,
        };
        finish(&executable, &bin.join(tool.name))
    }.await;
    let _ = std::fs::remove_file(&download);
    result
}

fn extract_zip_entry(archive: &Path, entry: &str, bin: &Path) -> Result<PathBuf, String> {
    use std::io::Read;
    let file = std::fs::File::open(archive).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let mut member = zip.by_name(entry).map_err(|e| format!("{entry}: {e}"))?;
    if member.size() > MAX_ASSET_BYTES {
        return Err("archive member is too large".into());
    }
    let output = bin.join(format!(".{entry}.extracted"));
    let _ = std::fs::remove_file(&output);
    let mut bytes = Vec::with_capacity(member.size() as usize);
    member.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    std::fs::write(&output, bytes).map_err(|e| e.to_string())?;
    Ok(output)
}

fn finish(source: &Path, destination: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(source, std::fs::Permissions::from_mode(0o755))
        .map_err(|e| e.to_string())?;
    std::fs::rename(source, destination).map_err(|e| e.to_string())
}

/// The standalone yt-dlp updates itself (verifying its release checksums);
/// YouTube changes often, so check at most once a day.
async fn update_ytdlp_if_due(bin: &Path) {
    let ytdlp = bin.join("yt-dlp");
    if !ytdlp.is_file() {
        return;
    }
    let marker = bin.join(".yt-dlp-update-check");
    let due = std::fs::metadata(&marker).and_then(|m| m.modified()).ok()
        .and_then(|time| SystemTime::now().duration_since(time).ok())
        .is_none_or(|age| age >= YTDLP_UPDATE_INTERVAL);
    if !due {
        return;
    }
    let _ = std::fs::write(&marker, b"");
    let mut command = tokio::process::Command::new(&ytdlp);
    command.args(["--update", "--no-config"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    match tokio::time::timeout(Duration::from_secs(300), command.status()).await {
        Ok(Ok(status)) if status.success() => {}
        Ok(Ok(status)) => eprintln!("Media tools: yt-dlp update exited with {status}"),
        Ok(Err(error)) => eprintln!("Media tools: yt-dlp update failed: {error}"),
        Err(_) => eprintln!("Media tools: yt-dlp update timed out"),
    }
}
