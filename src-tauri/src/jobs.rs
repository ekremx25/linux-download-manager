use crate::app::{AppState, DownloadEventUpdate, QueuedDownload};
use crate::download::DownloadRecord;
use crate::library;
use crate::storage::NewDownloadRecord;
use chrono::{Local, LocalResult, NaiveDateTime, TimeZone, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadJobRequest {
    pub transfer: Option<crate::preferences::TransferPreferences>,
    pub url: String,
    #[serde(default)]
    pub fallback_urls: Vec<String>,
    pub audio_url: Option<String>,
    pub source_page_url: Option<String>,
    #[serde(default)]
    pub http_headers: HashMap<String, String>,
    pub save_dir: Option<String>,
    pub file_name: Option<String>,
    #[serde(default)]
    pub enqueue_only: bool,
    pub expected_checksum: Option<String>,
    pub scheduled_at: Option<String>,
    pub bandwidth_limit_kbps: Option<u64>,
    pub format: Option<String>,
    pub source_title: Option<String>,
    #[serde(default)]
    pub force_ytdlp: bool,
    #[serde(default)]
    pub stream_manifest: bool,
}

pub async fn queue_download_request(
    app_handle: &tauri::AppHandle,
    state: &AppState,
    request: DownloadJobRequest,
) -> Result<DownloadRecord, String> {
    if crate::torrent::is_torrent_source(&request.url) {
        return queue_torrent_request(app_handle, state, request).await;
    }
    let transfer = request
        .transfer
        .clone()
        .unwrap_or_else(|| state.feature_settings().transfer);
    transfer.validate()?;
    let is_media = request.force_ytdlp
        || request.stream_manifest
        || request.audio_url.is_some()
        || crate::download::is_media_source(&request.url);
    let metadata = if request.force_ytdlp || request.stream_manifest {
        crate::download::DownloadMetadata {
            source_url: request.url.clone(),
            suggested_file_name: "video.mp4".to_string(),
            content_length: None,
            content_type: Some("video/mp4".to_string()),
            resumable: false,
        }
    } else {
        state
            .download_service
            .inspect_url_with_headers(&request.url, &request.http_headers)
            .await?
    };
    let target_dir = state.resolve_target_dir(request.save_dir.as_deref())?;
    let expected_checksum = normalize_checksum(request.expected_checksum)?;
    let scheduled_at = normalize_schedule_input(request.scheduled_at)?;
    let bandwidth_limit_kbps = normalize_bandwidth_limit(
        request
            .bandwidth_limit_kbps
            .or(state.default_bandwidth_limit_kbps()),
    )?;
    let generic_social_title = request.source_title.as_deref().is_none_or(|s|
        matches!(s.trim().to_lowercase().as_str(), "instagram" | "instagram video" | "facebook" | "facebook video" | "reels"));
    let caption_title = if request.file_name.is_none() && generic_social_title {
        crate::download::social_media_caption(&request.url).await
            .and_then(|caption| short_caption_title(&caption))
    } else { None };
    let file_name = derive_file_name(
        caption_title.as_deref().or(request.source_title.as_deref()),
        &metadata.suggested_file_name,
    );
    let file_name = request
        .file_name
        .as_deref()
        .filter(|name| !name.trim().is_empty())
        .map(|name| library::sanitize_file_name(name, "download.bin"))
        .unwrap_or(file_name);

    let file_name = if is_media {
        let stem = std::path::Path::new(&file_name)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("video");
        format!("{stem}.{}", transfer.container)
    } else {
        file_name
    };

    // The category comes from the real file name, never the query string, and
    // the folder is created before the engine opens a single file handle.
    let category = library::classify(&file_name);
    let category_dir = library::ensure_category_dir(&target_dir, category)?;
    // Network metadata/caption lookups finish before reserving a target. Keep
    // duplicate detection and insertion atomic across concurrent imports.
    let guard = state.import_guard.lock().await;
    let existing = state.storage.list_downloads()?;
    if request.stream_manifest
        && let Some(asset_id) = molystream_asset_id(&request.url)
    {
        for record in &existing {
            if !matches!(record.status.as_str(), "queued" | "in_progress") {
                continue;
            }
            let Some(previous) = state.storage.load_resume_job(record.id)? else {
                continue;
            };
            if previous.stream_manifest
                && previous.source_page_url == request.source_page_url
                && molystream_asset_id(&previous.url).as_deref() == Some(asset_id.as_str())
                && previous.transfer.container == transfer.container
                && previous.transfer.max_height == transfer.max_height
                && previous.transfer.audio_language == transfer.audio_language
            {
                return Ok(record.clone());
            }
        }
    }
    let mut target_path = state
        .download_service
        .reserve_target_path(&category_dir, &file_name);
    let stem = std::path::Path::new(&file_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("download");
    let ext = std::path::Path::new(&file_name)
        .extension()
        .and_then(|s| s.to_str())
        .map(|e| format!(".{e}"))
        .unwrap_or_default();
    let mut suffix = 1;
    while existing
        .iter()
        .any(|r| std::path::Path::new(&r.save_path) == target_path)
        || target_path.exists()
    {
        target_path = category_dir.join(format!("{stem} ({suffix}){ext}"));
        suffix += 1;
    }

    let created = state.storage.insert_download(NewDownloadRecord {
        url: request.url.clone(),
        file_name: target_path
            .file_name()
            .map(|value| value.to_string_lossy().into_owned())
            .unwrap_or_else(|| metadata.suggested_file_name.clone()),
        save_path: target_path.clone(),
        total_bytes: metadata.content_length,
        expected_checksum: expected_checksum.clone(),
        scheduled_at: scheduled_at.clone(),
        bandwidth_limit_kbps,
        category: category.to_string(),
    })?;

    let job = QueuedDownload {
        transfer,
        id: created.id,
        url: request.url,
        fallback_urls: request.fallback_urls,
        audio_url: request.audio_url,
        source_page_url: request.source_page_url,
        http_headers: request.http_headers,
        format: request.format,
        force_ytdlp: request.force_ytdlp,
        stream_manifest: request.stream_manifest,
        target_path,
        resumable_hint: metadata.resumable,
        total_bytes_hint: metadata.content_length,
        expected_checksum,
        scheduled_at,
        bandwidth_limit_kbps,
    };
    publish_new_job(app_handle, state, guard, job, request.enqueue_only)
}

/// Persists a freshly inserted job, announces it to the windows and hands it
/// to the queue. `guard` is the import lock taken before the target was
/// reserved; it is released once the row can no longer be raced.
fn publish_new_job(
    app_handle: &tauri::AppHandle,
    state: &AppState,
    guard: tokio::sync::MutexGuard<'_, ()>,
    job: QueuedDownload,
    enqueue_only: bool,
) -> Result<DownloadRecord, String> {
    let id = job.id;
    let total_bytes = job.total_bytes_hint;
    state.storage.save_resume_job(&job)?;
    // Held jobs are persisted as paused so the scheduler and restart cannot start them.
    let initial_status = if enqueue_only {
        "paused"
    } else if job.scheduled_at.is_some() {
        "scheduled"
    } else {
        "queued"
    };
    state
        .storage
        .set_status(id, initial_status, 0, total_bytes, None)?;
    drop(guard);
    state.emit_download_event(
        app_handle,
        id,
        DownloadEventUpdate {
            status: initial_status,
            total_bytes,
            active_parts: Some(0),
            ..Default::default()
        },
    );
    if enqueue_only {
        return state.storage.get_download(id);
    }
    state.enqueue_download(app_handle, job)?;

    state.storage.get_download(id)
}

/// Torrents the operating system hands to the app: a `.torrent` file dropped
/// on a window or double-clicked in Finder, or a clicked magnet link. Each one
/// is queued at once with the saved preferences, exactly as if it had been
/// pasted into the Add window. Anything that is not a torrent is ignored.
///
/// `sources` are addresses: `file://…/x.torrent` or `magnet:?…`.
pub fn queue_opened_torrents(app_handle: &tauri::AppHandle, sources: Vec<String>) {
    let sources: Vec<String> = sources
        .into_iter()
        .filter(|source| crate::torrent::is_torrent_source(source))
        .collect();
    if sources.is_empty() {
        return;
    }
    let app_handle = app_handle.clone();
    tauri::async_runtime::spawn(async move {
        use tauri::Manager;
        let state = app_handle.state::<AppState>();
        for source in sources {
            let result = queue_download_request(
                &app_handle,
                &state,
                DownloadJobRequest {
                    transfer: None,
                    url: source,
                    fallback_urls: Vec::new(),
                    audio_url: None,
                    source_page_url: None,
                    http_headers: HashMap::new(),
                    save_dir: None,
                    file_name: None,
                    enqueue_only: false,
                    expected_checksum: None,
                    scheduled_at: None,
                    bandwidth_limit_kbps: None,
                    format: None,
                    source_title: None,
                    force_ytdlp: false,
                    stream_manifest: false,
                },
            )
            .await;
            match result {
                Ok(record) => crate::app::send_download_notification(
                    &app_handle,
                    "Torrent added",
                    format!("{} was added to the queue.", record.file_name),
                ),
                Err(error) => crate::app::send_download_notification(
                    &app_handle,
                    "Torrent not added",
                    error,
                ),
            }
        }
    });
}

/// Paths dropped on a window, as torrent addresses. Other files are skipped.
pub fn torrent_sources_from_paths(paths: &[std::path::PathBuf]) -> Vec<String> {
    paths
        .iter()
        .filter(|path| {
            path.extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("torrent"))
        })
        .filter_map(|path| crate::torrent::local_source_url(path).ok())
        .collect()
}

/// Statuses in which a list entry still owns its torrent in the engine or may
/// start it again on its own.
const LIVE_TORRENT_STATUSES: [&str; 4] = ["queued", "scheduled", "in_progress", "paused"];

/// Queues a magnet link or a `.torrent` file.
///
/// A torrent row differs from a file row in what its target is: a folder of
/// its own under `LDM/Torrents/`, named after the torrent. Everything after
/// the insert (queue, schedule, pause, resume) is the shared path.
async fn queue_torrent_request(
    app_handle: &tauri::AppHandle,
    state: &AppState,
    request: DownloadJobRequest,
) -> Result<DownloadRecord, String> {
    let source = crate::torrent::torrent_source(&request.url)
        .ok_or("This address is neither a magnet link nor a .torrent file.")?;
    let transfer = request
        .transfer
        .clone()
        .unwrap_or_else(|| state.feature_settings().transfer);
    transfer.validate()?;
    if normalize_checksum(request.expected_checksum)?.is_some() {
        return Err(
            "A torrent verifies every piece by itself. Leave the SHA-256 field empty.".into(),
        );
    }
    let scheduled_at = normalize_schedule_input(request.scheduled_at)?;
    let bandwidth_limit_kbps = normalize_bandwidth_limit(
        request
            .bandwidth_limit_kbps
            .or(state.default_bandwidth_limit_kbps()),
    )?;

    let client = state.download_service.http_client(&request.http_headers)?;
    let description = crate::torrent::describe(&source, &client).await?;
    let target_dir = state.resolve_target_dir(request.save_dir.as_deref())?;
    let folder_name = library::sanitize_file_name(
        request
            .file_name
            .as_deref()
            .filter(|name| !name.trim().is_empty())
            .unwrap_or(&description.name),
        "torrent",
    );
    let category = crate::torrent::CATEGORY;
    let category_dir = library::ensure_category_dir(&target_dir, category)?;

    let guard = state.import_guard.lock().await;
    let existing = state.storage.list_downloads()?;
    // The engine runs one copy of a torrent. A second live entry for it could
    // only ever fail, so it is refused here, where the user is looking.
    let identity = crate::torrent::source_identity(&request.url);
    if existing.iter().any(|record| {
        LIVE_TORRENT_STATUSES.contains(&record.status.as_str())
            && crate::torrent::source_identity(&record.url) == identity
    }) {
        return Err("This torrent is already in the download list.".into());
    }
    // The folder must be new: the engine continues whatever it finds in it.
    let mut target_path = category_dir.join(&folder_name);
    let mut suffix = 1;
    while existing
        .iter()
        .any(|record| std::path::Path::new(&record.save_path) == target_path)
        || target_path.exists()
        || crate::torrent::metadata_cache_path(&target_path).exists()
    {
        target_path = category_dir.join(format!("{folder_name} ({suffix})"));
        suffix += 1;
    }

    let created = state.storage.insert_download(NewDownloadRecord {
        url: request.url.clone(),
        file_name: target_path
            .file_name()
            .map(|value| value.to_string_lossy().into_owned())
            .unwrap_or(folder_name),
        save_path: target_path.clone(),
        total_bytes: description.total_bytes,
        expected_checksum: None,
        scheduled_at: scheduled_at.clone(),
        bandwidth_limit_kbps,
        category: category.to_string(),
    })?;

    let job = QueuedDownload {
        transfer,
        id: created.id,
        url: request.url,
        fallback_urls: Vec::new(),
        audio_url: None,
        source_page_url: request.source_page_url,
        http_headers: request.http_headers,
        format: None,
        force_ytdlp: false,
        stream_manifest: false,
        target_path,
        // Pieces already on disk are re-verified and kept on every start.
        resumable_hint: true,
        total_bytes_hint: description.total_bytes,
        expected_checksum: None,
        scheduled_at,
        bandwidth_limit_kbps,
    };
    publish_new_job(app_handle, state, guard, job, request.enqueue_only)
}

fn molystream_asset_id(raw_url: &str) -> Option<String> {
    let url = reqwest::Url::parse(raw_url).ok()?;
    let host = url.host_str()?;
    if host != "molystream.org" && !host.ends_with(".molystream.org") {
        return None;
    }
    url.path_segments()?.find(|segment| {
        segment.split_once('-').is_some_and(|(number, hash)| {
            !number.is_empty()
                && number.bytes().all(|byte| byte.is_ascii_digit())
                && hash.len() >= 16
                && hash.bytes().all(|byte| byte.is_ascii_hexdigit())
        })
    }).map(str::to_string)
}

/// Returns the trailing extension when it looks like a real file extension:
/// an alphanumeric suffix of 1..=8 characters after the final dot.
fn file_extension(value: &str) -> Option<&str> {
    let (stem, suffix) = value.rsplit_once('.')?;
    if stem.is_empty() || suffix.is_empty() || suffix.len() > 8 {
        return None;
    }
    suffix
        .chars()
        .all(|character| character.is_ascii_alphanumeric())
        .then_some(suffix)
}

fn detect_extension(suggested_file_name: &str) -> &str {
    file_extension(suggested_file_name).unwrap_or("mp4")
}

/// Derives the on-disk name from the source page title and the server-suggested
/// name. A title that already carries an extension keeps it: appending the
/// detected extension whenever the two differed produced double extensions
/// such as `speed-observation.bin.dat`.
fn short_caption_title(caption: &str) -> Option<String> {
    let segments: Vec<_> = caption.split('|').collect();
    let prefix = segments[0].to_lowercase();
    let caption = if segments.len() > 1 && ["views", "reactions", "likes", "görüntüleme", "beğeni"].iter().any(|word| prefix.contains(word)) {
        segments[1]
    } else { segments[0] };
    let mut words = Vec::new();
    for word in caption.split_whitespace() {
        if word.starts_with(['#', '@']) || word.contains("://") { continue; }
        let cleaned: String = word.chars().filter(|c| c.is_alphanumeric() || matches!(c, '\'' | '-' | '’')).collect();
        if cleaned.is_empty() { continue; }
        if words.join(" ").chars().count() + cleaned.chars().count() + 1 > 72 { break; }
        words.push(cleaned);
        if words.len() >= 8 || word.ends_with(['.', '!', '?']) { break; }
    }
    let title = words.join(" ");
    (!title.is_empty()).then_some(title)
}

fn derive_file_name(source_title: Option<&str>, suggested_file_name: &str) -> String {
    match source_title
        .map(str::trim)
        .filter(|title| !title.is_empty() && title.len() > 3)
    {
        Some(title) => {
            let clean = library::sanitize_file_name(title, "video");
            if file_extension(&clean).is_some() {
                clean
            } else {
                format!("{clean}.{}", detect_extension(suggested_file_name))
            }
        }
        None => library::sanitize_file_name(suggested_file_name, "download.bin"),
    }
}

pub fn normalize_checksum(value: Option<String>) -> Result<Option<String>, String> {
    let Some(value) = value else {
        return Ok(None);
    };

    let cleaned = value.trim().to_ascii_lowercase();
    if cleaned.is_empty() {
        return Ok(None);
    }

    if cleaned.len() != 64
        || !cleaned
            .chars()
            .all(|character| character.is_ascii_hexdigit())
    {
        return Err("SHA-256 checksum must be a 64-character hexadecimal string".to_string());
    }

    Ok(Some(cleaned))
}

pub fn normalize_schedule_input(value: Option<String>) -> Result<Option<String>, String> {
    let Some(value) = value else {
        return Ok(None);
    };

    let cleaned = value.trim();
    if cleaned.is_empty() {
        return Ok(None);
    }

    if let Ok(datetime) = chrono::DateTime::parse_from_rfc3339(cleaned) {
        return Ok(Some(datetime.with_timezone(&Utc).to_rfc3339()));
    }

    let naive = NaiveDateTime::parse_from_str(cleaned, "%Y-%m-%dT%H:%M")
        .or_else(|_| NaiveDateTime::parse_from_str(cleaned, "%Y-%m-%dT%H:%M:%S"))
        .map_err(|_| "scheduled time must be a valid local date/time".to_string())?;

    let local = match Local.from_local_datetime(&naive) {
        LocalResult::Single(value) => value,
        LocalResult::Ambiguous(first, _) => first,
        LocalResult::None => {
            return Err("scheduled time is invalid in the current local timezone".to_string());
        }
    };

    Ok(Some(local.with_timezone(&Utc).to_rfc3339()))
}

pub fn normalize_bandwidth_limit(value: Option<u64>) -> Result<Option<u64>, String> {
    match value {
        Some(0) => Ok(None),
        Some(value) if value > 1_000_000_000 => Err("bandwidth limit is unrealistically high".to_string()),
        other => Ok(other),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_dropped_torrent_files_become_torrent_sources() {
        let paths = [
            std::path::PathBuf::from("/Users/me/Downloads/Some Show.torrent"),
            std::path::PathBuf::from("/Users/me/Downloads/UPPER.TORRENT"),
            std::path::PathBuf::from("/Users/me/Downloads/movie.mkv"),
            std::path::PathBuf::from("/Users/me/Downloads/torrent"),
            std::path::PathBuf::from("relative.torrent"),
        ];
        let sources = torrent_sources_from_paths(&paths);
        assert_eq!(
            sources,
            vec![
                "file:///Users/me/Downloads/Some%20Show.torrent".to_string(),
                "file:///Users/me/Downloads/UPPER.TORRENT".to_string(),
            ]
        );
        assert!(sources.iter().all(|source| crate::torrent::is_torrent_source(source)));
    }

    use super::*;
    #[test]
    fn import_reservation_critical_section_excludes_network_awaits() {
        let source = include_str!("jobs.rs");
        let body = source.split("fn molystream_asset_id").next().unwrap();
        let locked = body.split("let guard = state.import_guard.lock().await;").nth(1).unwrap();
        let critical = locked.split("drop(guard);").next().unwrap();
        assert!(!critical.contains(".await"));
        assert!(critical.contains("list_downloads()?"));
        assert!(critical.contains("reserve_target_path("));
        assert!(critical.contains("insert_download("));
        assert!(critical.contains("save_resume_job(&job)?"));
    }

    #[test]
    fn explicit_resume_publishes_queued_before_starting_a_worker() {
        let source = include_str!("commands.rs");
        let body = source.split("pub async fn resume_download(").nth(1).unwrap()
            .split("pub async fn cancel_download(").next().unwrap();
        let persist = body.find("prepare_resume(&mut job)?").unwrap();
        let emit = body.find("state.emit_download_event(").unwrap();
        let start = body.find("state.enqueue_download(").unwrap();
        assert!(persist < emit && emit < start);
        assert!(!body[start..].contains("status: \"queued\""));
    }

    #[test]
    fn molystream_master_and_rendition_identify_one_video() {
        let id = "17522-6ace05cde218992aaaf364c1";
        assert_eq!(
            molystream_asset_id(&format!("https://dbx.molystream.org/embed/sheila/{id}")),
            molystream_asset_id(&format!("https://dbx.molystream.org/embed/{id}/q/1"))
        );
        assert_ne!(
            molystream_asset_id(&format!("https://dbx.molystream.org/embed/{id}/q/1")),
            molystream_asset_id("https://dbx.molystream.org/embed/17523-6ace05cde218992aaaf364c1/q/1")
        );
        assert_eq!(
            molystream_asset_id(&format!("https://dbx.molystream.org.evil.example/embed/{id}")),
            None
        );
    }

    #[test]
    fn instagram_topic_name_is_short_and_readable() {
        assert_eq!(short_caption_title("Evde kolay makarna tarifi! #yemek @chef https://example.com"), Some("Evde kolay makarna tarifi".into()));
        assert_eq!(short_caption_title("#reels @user 🌞"), None);
        assert_eq!(short_caption_title("394K views · 7.7K reactions | Before and After i married a Filipina🇵🇭 #fbreels | Princes Rodriguez"), Some("Before and After i married a Filipina".into()));
    }

    #[test]
    fn bandwidth_supports_gigabit_and_unlimited() {
        assert_eq!(normalize_bandwidth_limit(Some(0)).unwrap(), None);
        assert_eq!(normalize_bandwidth_limit(None).unwrap(), None);
        assert_eq!(normalize_bandwidth_limit(Some(122070)).unwrap(), Some(122070));
        assert!(normalize_bandwidth_limit(Some(u64::MAX)).is_err());
    }


    #[test]
    fn legacy_requests_keep_automatic_start_and_detected_name() {
        let request: DownloadJobRequest =
            serde_json::from_str(r#"{"url":"https://example.com/file"}"#).unwrap();
        assert!(!request.enqueue_only);
        assert!(request.file_name.is_none());
        assert!(request.fallback_urls.is_empty());
        assert!(request.http_headers.is_empty());
    }

    #[test]
    fn explicit_add_options_deserialize() {
        let request: DownloadJobRequest = serde_json::from_str(
            r#"{"url":"https://example.com/file","fileName":"chosen.zip","enqueueOnly":true}"#,
        )
        .unwrap();
        assert!(request.enqueue_only);
        assert_eq!(request.file_name.as_deref(), Some("chosen.zip"));
    }

    #[test]
    fn filenames_cannot_escape_target_directory() {
        assert_eq!(
            library::sanitize_file_name("../escape\\name", "download.bin"),
            "_escape_name"
        );
        assert_eq!(
            library::sanitize_file_name("..", "download.bin"),
            "download.bin"
        );
        assert_eq!(
            library::sanitize_file_name("report\n.txt", "download.bin"),
            "report_.txt"
        );
        assert_eq!(
            library::sanitize_file_name(" chosen.zip ", "download.bin"),
            "chosen.zip"
        );
    }

    #[test]
    fn only_a_real_extension_suffix_counts() {
        assert_eq!(file_extension("archive.tar.gz"), Some("gz"));
        assert_eq!(file_extension("story 1.5"), Some("5"));
        assert_eq!(file_extension("name.toolongextension"), None);
        assert_eq!(file_extension(".hidden"), None);
        assert_eq!(file_extension("trailing."), None);
        assert_eq!(file_extension("no-extension"), None);
    }

    #[test]
    fn a_title_extension_is_kept_instead_of_gaining_a_second_one() {
        // Regression: the title only suppressed a second extension when it
        // matched the server-suggested one, so any other pairing doubled up.
        assert_eq!(
            derive_file_name(Some("speed-observation.bin"), "1Mb.dat"),
            "speed-observation.bin"
        );
        assert_eq!(
            derive_file_name(Some("mergetest.bin"), "mergetest.bin.dat"),
            "mergetest.bin"
        );
    }

    #[test]
    fn a_title_without_an_extension_still_receives_the_detected_one() {
        assert_eq!(
            derive_file_name(Some("Ubuntu 26.04 LTS"), "ubuntu.iso"),
            "Ubuntu 26.04 LTS.iso"
        );
        assert_eq!(derive_file_name(Some("Ep 1"), "video.mp4"), "Ep 1.mp4");
        assert_eq!(
            derive_file_name(Some("Some Clip"), "no-extension"),
            "Some Clip.mp4"
        );
    }

    #[test]
    fn without_a_title_the_suggested_name_is_used_verbatim() {
        assert_eq!(derive_file_name(None, "ubuntu.iso"), "ubuntu.iso");
        assert_eq!(derive_file_name(Some(""), "ubuntu.iso"), "ubuntu.iso");
        assert_eq!(derive_file_name(Some("ab"), "ubuntu.iso"), "ubuntu.iso");
    }
}
