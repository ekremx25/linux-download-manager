//! BitTorrent downloads through the embedded `librqbit` engine.
//!
//! A torrent is one row in the download list, like any other transfer, but it
//! differs from an HTTP download in three ways this module owns:
//!
//! * It can hold many files, so its target is a **folder** of its own
//!   (`LDM/Torrents/<name>/`), never a single file. Nothing else ever writes
//!   into that folder, which is what makes "resume into the existing data" and
//!   "delete the files" safe.
//! * The transfer lives inside a shared engine session, not inside the task
//!   that waits for it. Aborting the task (pause, cancel, clear) therefore has
//!   to take the torrent out of the session explicitly; [`ActiveTorrent`] does
//!   that from `Drop`, and [`TorrentService::wait_until_stopped`] lets the next
//!   start or a file deletion wait until the engine has let go of the files.
//! * Integrity comes from the torrent's own piece hashes. There is no `.part`
//!   file and no SHA-256 step.
//!
//! Sharing policy: peers are served while the download runs, as the protocol
//! expects. Once the last piece is verified the torrent is removed from the
//! session, so nothing keeps uploading in the background afterwards.

use std::net::SocketAddr;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use futures_util::StreamExt;
use librqbit::api::TorrentIdOrHash;
use librqbit::dht::DhtPersistenceConfig;
use librqbit::limits::LimitsConfig;
use librqbit::{
    AddTorrent, AddTorrentOptions, AddTorrentResponse, DhtSessionConfig, Magnet, Session,
    SessionOptions, TorrentStatsState,
};
use reqwest::{Client, Url};
use tokio::sync::{OnceCell, watch};

use crate::download::DownloadProgress;

/// Library category and sidebar filter key of every torrent row.
pub const CATEGORY: &str = "torrent";

/// Reported as the content type of an inspected torrent.
pub const CONTENT_TYPE: &str = "application/x-bittorrent";

/// A `.torrent` file is a few hundred kilobytes even for huge payloads. The
/// cap keeps a mislabelled multi-gigabyte URL from being read into memory.
const MAX_TORRENT_FILE_BYTES: u64 = 16 * 1024 * 1024;

const PROGRESS_INTERVAL: Duration = Duration::from_millis(500);

/// Where a torrent's metadata comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TorrentSource {
    /// A `magnet:` link. Metadata is fetched from peers when the job starts.
    Magnet(String),
    /// An HTTP(S) address whose path ends in `.torrent`.
    Remote(Url),
    /// A `.torrent` file on this machine, given as a `file://` address.
    Local(PathBuf),
}

/// Recognises the addresses this module handles. Everything else keeps going
/// to the HTTP / media engine.
pub fn torrent_source(raw: &str) -> Option<TorrentSource> {
    let raw = raw.trim();
    if let Some(rest) = strip_prefix_ignore_case(raw, "magnet:") {
        // The engine matches the scheme case-sensitively.
        return Some(TorrentSource::Magnet(format!("magnet:{rest}")));
    }
    let url = Url::parse(raw).ok()?;
    if !url.path().to_ascii_lowercase().ends_with(".torrent") {
        return None;
    }
    match url.scheme() {
        "http" | "https" => Some(TorrentSource::Remote(url)),
        "file" => url.to_file_path().ok().map(TorrentSource::Local),
        _ => None,
    }
}

pub fn is_torrent_source(raw: &str) -> bool {
    torrent_source(raw).is_some()
}

/// True for a `.torrent` file on this machine. Requests that arrive from the
/// browser must never be able to name one.
pub fn is_local_source(raw: &str) -> bool {
    matches!(torrent_source(raw), Some(TorrentSource::Local(_)))
}

/// `file://` address of a `.torrent` file picked in the file dialog.
pub fn local_source_url(path: &Path) -> Result<String, String> {
    Url::from_file_path(path)
        .map(|url| url.to_string())
        .map_err(|()| "The selected file has no absolute path.".to_string())
}

fn strip_prefix_ignore_case<'a>(value: &'a str, prefix: &str) -> Option<&'a str> {
    let head = value.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| &value[prefix.len()..])
}

/// What is known about a torrent before it is queued.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TorrentDescription {
    /// Display name; also the name of the folder the torrent downloads into.
    pub name: String,
    /// Unknown for a magnet link until its metadata arrives from peers.
    pub total_bytes: Option<u64>,
    /// 40 lowercase hex digits.
    pub info_hash: String,
}

struct ParsedTorrent {
    info_hash: String,
    name: Option<String>,
    total_bytes: u64,
}

fn parse_torrent(bytes: &[u8]) -> Result<ParsedTorrent, String> {
    let torrent = librqbit::torrent_from_bytes(bytes)
        .map_err(|error| format!("This is not a valid .torrent file: {error:?}"))?;
    let info_hash = torrent.info_hash.as_string();
    // Validation rejects path traversal and separators inside file names.
    let info = torrent
        .info
        .data
        .validate()
        .map_err(|error| format!("The .torrent file was rejected: {error}"))?;
    Ok(ParsedTorrent {
        info_hash,
        name: info.name().map(|name| name.into_owned()),
        total_bytes: info.iter_file_lengths().sum(),
    })
}

fn parse_magnet(link: &str) -> Result<(String, Option<String>), String> {
    let magnet =
        Magnet::parse(link).map_err(|error| format!("This magnet link is not valid: {error:#}"))?;
    let info_hash = magnet
        .as_id20()
        .ok_or("Only BitTorrent v1 magnet links (btih) are supported.")?
        .as_string();
    let name = magnet.name.filter(|name| !name.trim().is_empty());
    Ok((info_hash, name))
}

fn fallback_name(info_hash: &str) -> String {
    format!("torrent-{}", &info_hash[..info_hash.len().min(8)])
}

async fn load_torrent_file(source: &TorrentSource, client: &Client) -> Result<Vec<u8>, String> {
    match source {
        TorrentSource::Magnet(_) => Err("A magnet link has no .torrent file to read.".into()),
        TorrentSource::Local(path) => {
            let metadata = tokio::fs::metadata(path)
                .await
                .map_err(|error| format!("Could not open the .torrent file: {error}"))?;
            if !metadata.is_file() {
                return Err("The .torrent address does not point to a file.".into());
            }
            if metadata.len() > MAX_TORRENT_FILE_BYTES {
                return Err("The .torrent file is too large to be a torrent.".into());
            }
            tokio::fs::read(path)
                .await
                .map_err(|error| format!("Could not read the .torrent file: {error}"))
        }
        TorrentSource::Remote(url) => {
            let response = client
                .get(url.clone())
                .send()
                .await
                .and_then(|response| response.error_for_status())
                .map_err(|error| format!("Could not fetch the .torrent file: {error}"))?;
            if response
                .content_length()
                .is_some_and(|length| length > MAX_TORRENT_FILE_BYTES)
            {
                return Err("The .torrent address returned too much data to be a torrent.".into());
            }
            let mut bytes = Vec::new();
            let mut stream = response.bytes_stream();
            while let Some(chunk) = stream.next().await {
                let chunk =
                    chunk.map_err(|error| format!("Could not fetch the .torrent file: {error}"))?;
                if (bytes.len() + chunk.len()) as u64 > MAX_TORRENT_FILE_BYTES {
                    return Err(
                        "The .torrent address returned too much data to be a torrent.".into(),
                    );
                }
                bytes.extend_from_slice(&chunk);
            }
            Ok(bytes)
        }
    }
}

/// Name, size and identity of a torrent, without starting the engine. A magnet
/// link is answered from the link alone; a `.torrent` file is read and parsed.
pub async fn describe(source: &TorrentSource, client: &Client) -> Result<TorrentDescription, String> {
    match source {
        TorrentSource::Magnet(link) => {
            let (info_hash, name) = parse_magnet(link)?;
            Ok(TorrentDescription {
                name: name.unwrap_or_else(|| fallback_name(&info_hash)),
                total_bytes: None,
                info_hash,
            })
        }
        other => {
            let parsed = parse_torrent(&load_torrent_file(other, client).await?)?;
            Ok(TorrentDescription {
                name: parsed
                    .name
                    .unwrap_or_else(|| fallback_name(&parsed.info_hash)),
                total_bytes: Some(parsed.total_bytes),
                info_hash: parsed.info_hash,
            })
        }
    }
}

/// Two list entries with the same identity are the same torrent. A magnet link
/// is identified by its info hash; a `.torrent` address by the address itself,
/// because learning its hash would need a network round trip per comparison.
pub fn source_identity(raw: &str) -> Option<String> {
    match torrent_source(raw)? {
        TorrentSource::Magnet(link) => parse_magnet(&link).ok().map(|(hash, _)| hash),
        TorrentSource::Remote(url) => Some(url.to_string()),
        TorrentSource::Local(path) => Some(path.display().to_string()),
    }
}

/// The resolved `.torrent` metadata is kept next to the torrent's folder while
/// the job is unfinished. A resumed magnet link then starts at once instead of
/// asking the swarm for its metadata again, and a `.torrent` address whose
/// download token has expired can still be resumed.
pub fn metadata_cache_path(output_dir: &Path) -> PathBuf {
    let name = output_dir
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "torrent".to_string());
    output_dir.with_file_name(format!(".{name}.ldm-torrent"))
}

/// Which peer sources the engine may use. Everything is on in the app; tests
/// turn the internet-facing ones off and name their local seeder instead.
#[derive(Debug, Clone)]
struct Network {
    dht: bool,
    trackers: bool,
    local_discovery: bool,
    initial_peers: Vec<SocketAddr>,
}

impl Default for Network {
    fn default() -> Self {
        Self {
            dht: true,
            trackers: true,
            local_discovery: true,
            initial_peers: Vec::new(),
        }
    }
}

struct Inner {
    state_dir: PathBuf,
    network: Network,
    session: OnceCell<Arc<Session>>,
    /// Number of torrents the engine is still letting go of after their task
    /// was aborted.
    stopping: watch::Sender<usize>,
}

/// One torrent job handed to [`TorrentService::download`].
pub struct TorrentJob<'a> {
    pub source: &'a str,
    /// The folder owned by this job. Created if missing.
    pub output_dir: &'a Path,
    /// Used to fetch a remote `.torrent` file; carries the captured headers.
    pub client: &'a Client,
    pub bandwidth_limit_kbps: Option<u64>,
    /// Progress stored by an earlier run, shown until the engine has
    /// re-verified the data on disk.
    pub known_bytes: u64,
    pub total_bytes_hint: Option<u64>,
}

#[derive(Clone)]
pub struct TorrentService {
    inner: Arc<Inner>,
}

impl TorrentService {
    /// `state_dir` holds the engine's own state (the DHT routing table). The
    /// engine itself is only started by the first torrent, so users who never
    /// add one get no extra sockets or background traffic.
    pub fn new(state_dir: PathBuf) -> Self {
        Self::with_network(state_dir, Network::default())
    }

    fn with_network(state_dir: PathBuf, network: Network) -> Self {
        Self {
            inner: Arc::new(Inner {
                state_dir,
                network,
                session: OnceCell::new(),
                stopping: watch::channel(0).0,
            }),
        }
    }

    async fn session(&self) -> Result<Arc<Session>, String> {
        let inner = &self.inner;
        inner
            .session
            .get_or_try_init(|| async {
                tokio::fs::create_dir_all(&inner.state_dir)
                    .await
                    .map_err(|error| format!("Could not create the torrent state folder: {error}"))?;
                let options = SessionOptions {
                    dht: inner.network.dht.then(|| DhtSessionConfig {
                        persistence: Some(DhtPersistenceConfig {
                            dump_interval: None,
                            config_filename: Some(inner.state_dir.join("dht.json")),
                        }),
                        ..Default::default()
                    }),
                    disable_trackers: !inner.network.trackers,
                    disable_local_service_discovery: !inner.network.local_discovery,
                    // The download list is the only record of what should run.
                    // The engine keeps no torrent list of its own, so it can
                    // never restart something the user removed.
                    persistence: None,
                    fastresume: false,
                    // No listening port: peers are dialled, never accepted.
                    listen: None,
                    ..Default::default()
                };
                Session::new_with_opts(inner.state_dir.clone(), options)
                    .await
                    .map_err(|error| format!("Could not start the torrent engine: {error:#}"))
            })
            .await
            .cloned()
    }

    /// Resolves once no aborted torrent is still being taken out of the
    /// engine, i.e. once the engine has closed every file of stopped jobs.
    pub async fn wait_until_stopped(&self) {
        let mut stopping = self.inner.stopping.subscribe();
        let _ = stopping.wait_for(|count| *count == 0).await;
    }

    /// Runs one torrent to completion. The return value mirrors the HTTP
    /// engine: `(downloaded_bytes, total_bytes, active_parts)`.
    ///
    /// Dropping the returned future (pause, cancel) stops the torrent and keeps
    /// its data; calling this again with the same `output_dir` re-verifies that
    /// data and continues.
    pub async fn download(
        &self,
        job: TorrentJob<'_>,
        mut on_started: impl FnMut(u64, Option<u64>, usize) -> Result<(), String>,
        mut on_progress: impl FnMut(DownloadProgress) -> Result<(), String>,
    ) -> Result<(u64, Option<u64>, usize), String> {
        let source = torrent_source(job.source)
            .ok_or("This address is neither a magnet link nor a .torrent file.")?;
        let output_folder = job
            .output_dir
            .to_str()
            .ok_or("The torrent folder path is not valid UTF-8.")?
            .to_string();

        on_started(job.known_bytes, job.total_bytes_hint, 0)?;

        // A previous run of this very job may still be closing its files.
        self.wait_until_stopped().await;
        let session = self.session().await?;
        tokio::fs::create_dir_all(job.output_dir)
            .await
            .map_err(|error| format!("Could not create the torrent folder: {error}"))?;

        let cache_path = metadata_cache_path(job.output_dir);
        let cached = read_metadata_cache(&cache_path, &source).await;
        let had_cache = cached.is_some();
        let add = match (cached, &source) {
            (Some(bytes), _) => AddTorrent::from_bytes(bytes),
            (None, TorrentSource::Magnet(link)) => AddTorrent::from_url(link.clone()),
            (None, other) => {
                let bytes = load_torrent_file(other, job.client).await?;
                // Reject a bad file here, with a readable message.
                parse_torrent(&bytes)?;
                AddTorrent::from_bytes(bytes)
            }
        };

        let network = &self.inner.network;
        let options = AddTorrentOptions {
            // The folder belongs to this job alone, so "overwrite" can only
            // ever mean "continue the files an earlier run of it left behind".
            overwrite: true,
            output_folder: Some(output_folder),
            ratelimits: LimitsConfig {
                upload_bps: None,
                download_bps: download_limit(job.bandwidth_limit_kbps),
            },
            initial_peers: (!network.initial_peers.is_empty())
                .then(|| network.initial_peers.clone()),
            ..Default::default()
        };

        // For a magnet link this await lasts until a peer has sent the
        // metadata. It is cancel-safe: nothing is registered before it returns.
        let response = session
            .add_torrent(add, Some(options))
            .await
            .map_err(|error| format!("The torrent could not be started: {error:#}"))?;
        let (id, handle) = match response {
            AddTorrentResponse::Added(id, handle) => (id, handle),
            AddTorrentResponse::AlreadyManaged(..) => {
                return Err("This torrent is already downloading in another list entry.".into());
            }
            AddTorrentResponse::ListOnly(_) => {
                return Err("The torrent engine returned a listing instead of a transfer.".into());
            }
        };
        let active = ActiveTorrent::new(session.clone(), id, self.inner.clone());

        if !had_cache
            && let Ok(bytes) = handle.with_metadata(|metadata| metadata.torrent_bytes.clone())
        {
            // Best effort: without the cache a resume only starts slower.
            let _ = tokio::fs::write(&cache_path, &bytes).await;
        }

        let mut ticker = tokio::time::interval(PROGRESS_INTERVAL);
        let total_bytes = loop {
            ticker.tick().await;
            let stats = handle.stats();
            if let Some(error) = stats.error {
                active.remove().await;
                return Err(format!("The torrent failed: {error}"));
            }
            // While the engine verifies data already on disk it counts checked
            // bytes, not owned ones. Publishing that would show a resumed
            // torrent racing to 100% before a single piece is known good.
            if matches!(stats.state, TorrentStatsState::Initializing { .. }) {
                continue;
            }
            if stats.finished {
                break stats.total_bytes;
            }
            let live = stats.live.as_ref();
            on_progress(DownloadProgress {
                downloaded_bytes: stats.progress_bytes,
                total_bytes: Some(stats.total_bytes),
                active_parts: live
                    .map(|live| live.snapshot.peer_stats.live as usize)
                    .unwrap_or(0),
                speed_bytes_per_second: live.map(|live| live.download_speed.as_bytes()),
                eta_seconds: None,
            })?;
        };

        // Leaving the session closes the files and ends all sharing before the
        // download is reported as complete.
        active.remove().await;
        let _ = tokio::fs::remove_file(&cache_path).await;
        Ok((total_bytes, Some(total_bytes), 0))
    }

    /// Deletes a torrent's folder and its cached metadata. Used when a torrent
    /// is cancelled or its files are deleted from the list.
    ///
    /// Only ever removes a real directory: a symlink or a plain file at that
    /// path is left alone and reported.
    pub async fn remove_data(&self, output_dir: &Path) -> Result<(), String> {
        self.wait_until_stopped().await;
        match tokio::fs::remove_file(metadata_cache_path(output_dir)).await {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("Could not remove torrent metadata: {error}")),
        }
        let metadata = match tokio::fs::symlink_metadata(output_dir).await {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(format!("Could not inspect the torrent folder: {error}")),
        };
        if !metadata.is_dir() || output_dir.parent().is_none() {
            return Err("The torrent's save path is not a folder; nothing was deleted.".into());
        }
        tokio::fs::remove_dir_all(output_dir)
            .await
            .map_err(|error| format!("Could not delete the torrent folder: {error}"))
    }
}

fn download_limit(kbps: Option<u64>) -> Option<NonZeroU32> {
    let bytes_per_second = kbps.filter(|&value| value > 0)?.saturating_mul(1024);
    NonZeroU32::new(u32::try_from(bytes_per_second).unwrap_or(u32::MAX))
}

/// Cached metadata is only trusted when it parses and, for a magnet link,
/// describes the torrent the link names.
async fn read_metadata_cache(cache_path: &Path, source: &TorrentSource) -> Option<Vec<u8>> {
    let bytes = tokio::fs::read(cache_path).await.ok()?;
    let parsed = parse_torrent(&bytes).ok()?;
    if let TorrentSource::Magnet(link) = source {
        let (info_hash, _) = parse_magnet(link).ok()?;
        if info_hash != parsed.info_hash {
            return None;
        }
    }
    Some(bytes)
}

/// Keeps a torrent in the session exactly as long as its download task runs.
///
/// Pause and cancel abort the task, which drops the future wherever it is
/// suspended. `Drop` cannot await, so it counts itself into `stopping`
/// synchronously and hands the removal to the runtime. Anything that needs the
/// files to be closed waits on that counter.
struct ActiveTorrent {
    session: Arc<Session>,
    id: usize,
    inner: Arc<Inner>,
    runtime: tokio::runtime::Handle,
    armed: bool,
}

impl ActiveTorrent {
    fn new(session: Arc<Session>, id: usize, inner: Arc<Inner>) -> Self {
        Self {
            session,
            id,
            inner,
            runtime: tokio::runtime::Handle::current(),
            armed: true,
        }
    }

    /// Takes the torrent out of the session, keeping its files, and waits
    /// until the engine has released them.
    async fn remove(mut self) {
        let _ = self
            .session
            .delete(TorrentIdOrHash::Id(self.id), false)
            .await;
        // Disarmed only now: an abort during the await above still cleans up.
        self.armed = false;
    }
}

impl Drop for ActiveTorrent {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        self.inner.stopping.send_modify(|count| *count += 1);
        let session = self.session.clone();
        let inner = self.inner.clone();
        let id = self.id;
        self.runtime.spawn(async move {
            let _ = session.delete(TorrentIdOrHash::Id(id), false).await;
            inner.stopping.send_modify(|count| *count -= 1);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU64, Ordering};

    use librqbit::spawn_utils::BlockingSpawner;
    use librqbit::{CreateTorrentOptions, ListenerMode, ListenerOptions, create_torrent};

    const HASH: &str = "0123456789abcdef0123456789abcdef01234567";

    fn scratch(name: &str) -> PathBuf {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "ldm-torrent-{name}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // macOS hands out /var/… which is a symlink; the engine reports real paths.
        dir.canonicalize().unwrap()
    }

    #[test]
    fn only_magnet_links_and_torrent_files_are_torrent_sources() {
        assert_eq!(
            torrent_source(&format!(" MAGNET:?xt=urn:btih:{HASH} ")),
            Some(TorrentSource::Magnet(format!("magnet:?xt=urn:btih:{HASH}")))
        );
        assert!(matches!(
            torrent_source("https://example.com/files/Ubuntu.TORRENT?token=1"),
            Some(TorrentSource::Remote(_))
        ));
        assert_eq!(
            torrent_source("file:///home/user/a%20b.torrent"),
            Some(TorrentSource::Local(PathBuf::from("/home/user/a b.torrent")))
        );
        // The extension has to be in the path, never only in the query.
        assert!(!is_torrent_source("https://example.com/get?file=x.torrent"));
        assert!(!is_torrent_source("https://example.com/file.zip"));
        assert!(!is_torrent_source("ftp://example.com/x.torrent"));
        assert!(!is_torrent_source("file:///home/user/notes.txt"));
        assert!(!is_torrent_source("magnet"));
        assert!(!is_torrent_source(""));

        assert!(is_local_source("file:///tmp/x.torrent"));
        assert!(!is_local_source("https://example.com/x.torrent"));
        assert!(!is_local_source(&format!("magnet:?xt=urn:btih:{HASH}")));
    }

    #[test]
    fn local_file_address_round_trips_through_the_picker_helper() {
        let url = local_source_url(Path::new("/home/user/My Files/a b.torrent")).unwrap();
        assert_eq!(
            torrent_source(&url),
            Some(TorrentSource::Local(PathBuf::from(
                "/home/user/My Files/a b.torrent"
            )))
        );
        assert!(local_source_url(Path::new("relative.torrent")).is_err());
    }

    #[tokio::test]
    async fn magnet_links_are_described_without_touching_the_network() {
        let client = Client::new();
        let named = torrent_source(&format!("magnet:?xt=urn:btih:{HASH}&dn=Some+Linux.iso")).unwrap();
        assert_eq!(
            describe(&named, &client).await.unwrap(),
            TorrentDescription {
                name: "Some Linux.iso".into(),
                total_bytes: None,
                info_hash: HASH.into(),
            }
        );
        let bare = torrent_source(&format!("magnet:?xt=urn:btih:{HASH}")).unwrap();
        assert_eq!(describe(&bare, &client).await.unwrap().name, "torrent-01234567");

        let broken = torrent_source("magnet:?dn=nothing").unwrap();
        assert!(describe(&broken, &client).await.is_err());
    }

    #[test]
    fn identity_matches_the_same_magnet_written_differently() {
        let plain = format!("magnet:?xt=urn:btih:{HASH}");
        let decorated = format!(
            "magnet:?xt=urn:btih:{}&dn=name&tr=udp%3A%2F%2Ftracker.example%3A1337",
            HASH.to_ascii_uppercase()
        );
        assert_eq!(source_identity(&plain), Some(HASH.to_string()));
        assert_eq!(source_identity(&plain), source_identity(&decorated));
        assert_eq!(
            source_identity("https://example.com/a.torrent").as_deref(),
            Some("https://example.com/a.torrent")
        );
        assert_eq!(source_identity("https://example.com/a.zip"), None);
    }

    #[test]
    fn metadata_cache_is_a_hidden_sibling_of_the_torrent_folder() {
        assert_eq!(
            metadata_cache_path(Path::new("/dl/LDM/Torrents/My Show")),
            PathBuf::from("/dl/LDM/Torrents/.My Show.ldm-torrent")
        );
    }

    #[test]
    fn bandwidth_limit_is_kibibytes_and_zero_means_unlimited() {
        assert_eq!(download_limit(None), None);
        assert_eq!(download_limit(Some(0)), None);
        assert_eq!(download_limit(Some(512)), NonZeroU32::new(512 * 1024));
        assert_eq!(download_limit(Some(u64::MAX)), NonZeroU32::new(u32::MAX));
    }

    #[test]
    fn garbage_is_not_accepted_as_a_torrent_file() {
        assert!(parse_torrent(b"<html>not a torrent</html>").is_err());
        assert!(parse_torrent(b"").is_err());
    }

    /// A seeder on the loopback interface with a two-file payload, so the
    /// whole path (metadata, peers, pieces, files on disk) runs without the
    /// internet.
    struct Seeder {
        session: Arc<Session>,
        address: SocketAddr,
        torrent_file: PathBuf,
        magnet: String,
        payload: Vec<(&'static str, Vec<u8>)>,
        total: u64,
    }

    fn payload_bytes(seed: u8, len: usize) -> Vec<u8> {
        (0..len)
            .map(|index| (index as u8).wrapping_mul(31).wrapping_add(seed))
            .collect()
    }

    async fn seeder(root: &Path) -> Seeder {
        let payload = vec![
            ("alpha.bin", payload_bytes(7, 700_000)),
            ("nested/beta.bin", payload_bytes(99, 400_123)),
        ];
        let content = root.join("seed").join("payload");
        for (name, bytes) in &payload {
            let path = content.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }
        let total = payload.iter().map(|(_, bytes)| bytes.len() as u64).sum();

        let created = create_torrent(
            &content,
            CreateTorrentOptions {
                name: Some("payload"),
                piece_length: Some(32 * 1024),
                ..Default::default()
            },
            &BlockingSpawner::new(2),
        )
        .await
        .unwrap();
        let torrent_bytes = created.as_bytes().unwrap();
        let torrent_file = root.join("payload.torrent");
        std::fs::write(&torrent_file, &torrent_bytes).unwrap();

        let session = Session::new_with_opts(
            root.join("seed"),
            SessionOptions {
                dht: None,
                disable_trackers: true,
                disable_local_service_discovery: true,
                persistence: None,
                listen: Some(ListenerOptions {
                    mode: ListenerMode::TcpOnly,
                    listen_addr: "127.0.0.1:0".parse().unwrap(),
                    ..Default::default()
                }),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let handle = session
            .add_torrent(
                AddTorrent::from_bytes(torrent_bytes),
                Some(AddTorrentOptions {
                    overwrite: true,
                    output_folder: Some(content.to_str().unwrap().to_string()),
                    ..Default::default()
                }),
            )
            .await
            .unwrap()
            .into_handle()
            .unwrap();
        handle.wait_until_initialized().await.unwrap();
        assert!(handle.stats().finished, "the seeder must own every piece");

        let address = session.listen_addr().expect("seeder listens");
        Seeder {
            address: SocketAddr::from(([127, 0, 0, 1], address.port())),
            magnet: format!("magnet:?xt=urn:btih:{}", created.info_hash().as_string()),
            session,
            torrent_file,
            payload,
            total,
        }
    }

    fn offline_service(root: &Path, seeder: &Seeder) -> TorrentService {
        TorrentService::with_network(
            root.join("state"),
            Network {
                dht: false,
                trackers: false,
                local_discovery: false,
                initial_peers: vec![seeder.address],
            },
        )
    }

    fn job<'a>(source: &'a str, output_dir: &'a Path, client: &'a Client) -> TorrentJob<'a> {
        TorrentJob {
            source,
            output_dir,
            client,
            bandwidth_limit_kbps: None,
            known_bytes: 0,
            total_bytes_hint: None,
        }
    }

    fn assert_payload(output_dir: &Path, seeder: &Seeder) {
        for (name, bytes) in &seeder.payload {
            assert_eq!(
                &std::fs::read(output_dir.join(name)).unwrap(),
                bytes,
                "{name} differs from the seeded file"
            );
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn torrent_file_downloads_every_file_into_its_own_folder() {
        let root = scratch("file");
        let seeder = seeder(&root).await;
        let service = offline_service(&root, &seeder);
        let source = local_source_url(&seeder.torrent_file).unwrap();
        let client = Client::new();

        let described = describe(&torrent_source(&source).unwrap(), &client)
            .await
            .unwrap();
        assert_eq!(described.name, "payload");
        assert_eq!(described.total_bytes, Some(seeder.total));

        let output_dir = root.join("out").join("payload");
        let started = Mutex::new(Vec::new());
        let reported = Mutex::new(Vec::new());
        let result = tokio::time::timeout(
            Duration::from_secs(60),
            service.download(
                job(&source, &output_dir, &client),
                |bytes, total, parts| {
                    started.lock().unwrap().push((bytes, total, parts));
                    Ok(())
                },
                |progress| {
                    reported.lock().unwrap().push(progress);
                    Ok(())
                },
            ),
        )
        .await
        .expect("download finished in time")
        .unwrap();

        assert_eq!(result, (seeder.total, Some(seeder.total), 0));
        assert_eq!(*started.lock().unwrap(), vec![(0, None, 0)]);
        for progress in reported.lock().unwrap().iter() {
            assert_eq!(progress.total_bytes, Some(seeder.total));
            assert!(progress.downloaded_bytes <= seeder.total);
        }
        assert_payload(&output_dir, &seeder);
        assert!(
            !metadata_cache_path(&output_dir).exists(),
            "a finished torrent keeps no metadata cache"
        );
        // Finished torrents leave the engine, so nothing keeps sharing.
        let session = service.session().await.unwrap();
        assert_eq!(session.with_torrents(|torrents| torrents.count()), 0);

        seeder.session.stop().await;
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn magnet_link_resolves_metadata_from_a_peer_and_downloads() {
        let root = scratch("magnet");
        let seeder = seeder(&root).await;
        let service = offline_service(&root, &seeder);
        let client = Client::new();
        let output_dir = root.join("out").join("from-magnet");

        let result = tokio::time::timeout(
            Duration::from_secs(60),
            service.download(
                job(&seeder.magnet, &output_dir, &client),
                |_, _, _| Ok(()),
                |_| Ok(()),
            ),
        )
        .await
        .expect("download finished in time")
        .unwrap();

        assert_eq!(result, (seeder.total, Some(seeder.total), 0));
        assert_payload(&output_dir, &seeder);

        seeder.session.stop().await;
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn aborted_torrent_leaves_the_engine_keeps_its_data_and_resumes() {
        let root = scratch("resume");
        let seeder = seeder(&root).await;
        let service = offline_service(&root, &seeder);
        let client = Client::new();
        let output_dir = root.join("out").join("paused");

        // Slow enough that the abort below lands mid-transfer.
        let task = {
            let service = service.clone();
            let magnet = seeder.magnet.clone();
            let output_dir = output_dir.clone();
            let client = client.clone();
            tokio::spawn(async move {
                service
                    .download(
                        TorrentJob {
                            bandwidth_limit_kbps: Some(64),
                            ..job(&magnet, &output_dir, &client)
                        },
                        |_, _, _| Ok(()),
                        |_| Ok(()),
                    )
                    .await
            })
        };
        let cache = metadata_cache_path(&output_dir);
        tokio::time::timeout(Duration::from_secs(30), async {
            while !cache.exists() {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await
        .expect("the magnet resolved and the torrent started");

        // What pause does: abort the task and wait for it.
        task.abort();
        assert!(task.await.unwrap_err().is_cancelled());
        service.wait_until_stopped().await;
        let session = service.session().await.unwrap();
        assert_eq!(
            session.with_torrents(|torrents| torrents.count()),
            0,
            "an aborted torrent must not keep running in the engine"
        );
        assert!(output_dir.is_dir(), "pausing keeps the data folder");
        assert!(cache.is_file(), "pausing keeps the resolved metadata");

        // Resume: same folder, now from the cached metadata.
        let reported = Mutex::new(Vec::new());
        let result = tokio::time::timeout(
            Duration::from_secs(60),
            service.download(
                job(&seeder.magnet, &output_dir, &client),
                |_, _, _| Ok(()),
                |progress| {
                    reported.lock().unwrap().push(progress.downloaded_bytes);
                    Ok(())
                },
            ),
        )
        .await
        .expect("resume finished in time")
        .unwrap();
        assert_eq!(result, (seeder.total, Some(seeder.total), 0));
        assert_payload(&output_dir, &seeder);
        assert!(!cache.exists());

        seeder.session.stop().await;
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_same_torrent_cannot_run_twice_at_once() {
        let root = scratch("twice");
        let seeder = seeder(&root).await;
        let service = offline_service(&root, &seeder);
        let client = Client::new();
        let first_dir = root.join("out").join("first");
        let second_dir = root.join("out").join("second");

        let first = {
            let service = service.clone();
            let magnet = seeder.magnet.clone();
            let first_dir = first_dir.clone();
            let client = client.clone();
            tokio::spawn(async move {
                service
                    .download(
                        TorrentJob {
                            bandwidth_limit_kbps: Some(64),
                            ..job(&magnet, &first_dir, &client)
                        },
                        |_, _, _| Ok(()),
                        |_| Ok(()),
                    )
                    .await
            })
        };
        let cache = metadata_cache_path(&first_dir);
        tokio::time::timeout(Duration::from_secs(30), async {
            while !cache.exists() {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await
        .expect("the first entry started");

        let error = service
            .download(
                job(&seeder.magnet, &second_dir, &client),
                |_, _, _| Ok(()),
                |_| Ok(()),
            )
            .await
            .unwrap_err();
        assert!(error.contains("already downloading"), "{error}");
        // The refused entry must not have stopped the running one.
        let session = service.session().await.unwrap();
        assert_eq!(session.with_torrents(|torrents| torrents.count()), 1);

        first.abort();
        let _ = first.await;
        service.wait_until_stopped().await;
        seeder.session.stop().await;
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn remove_data_deletes_only_a_real_torrent_folder() {
        let root = scratch("remove");
        let service = TorrentService::new(root.join("state"));

        let folder = root.join("Torrents").join("show");
        std::fs::create_dir_all(folder.join("season")).unwrap();
        std::fs::write(folder.join("season").join("e01.mkv"), b"data").unwrap();
        let cache = metadata_cache_path(&folder);
        std::fs::write(&cache, b"cache").unwrap();
        let neighbour = root.join("Torrents").join("other");
        std::fs::create_dir_all(&neighbour).unwrap();

        service.remove_data(&folder).await.unwrap();
        assert!(!folder.exists());
        assert!(!cache.exists());
        assert!(neighbour.is_dir(), "only the named folder is removed");
        // Already gone is not an error.
        service.remove_data(&folder).await.unwrap();

        // A plain file at the save path is never deleted as if it were ours.
        let file = root.join("Torrents").join("plain.bin");
        std::fs::write(&file, b"keep").unwrap();
        assert!(service.remove_data(&file).await.is_err());
        assert!(file.is_file());

        // Neither is whatever a symlink points at.
        #[cfg(unix)]
        {
            let precious = root.join("precious");
            std::fs::create_dir_all(&precious).unwrap();
            std::fs::write(precious.join("keep.txt"), b"keep").unwrap();
            let link = root.join("Torrents").join("link");
            std::os::unix::fs::symlink(&precious, &link).unwrap();
            assert!(service.remove_data(&link).await.is_err());
            assert!(precious.join("keep.txt").is_file());
        }

        let _ = std::fs::remove_dir_all(&root);
    }

    /// Manual check against the real internet:
    /// `LDM_TORRENT_TEST_SOURCE='magnet:?…' cargo test live_torrent -- --ignored --nocapture`
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    #[ignore = "needs the internet and LDM_TORRENT_TEST_SOURCE"]
    async fn live_torrent_downloads_from_the_real_network() {
        let source = std::env::var("LDM_TORRENT_TEST_SOURCE")
            .expect("set LDM_TORRENT_TEST_SOURCE to a magnet link or .torrent address");
        let root = scratch("live");
        let service = TorrentService::new(root.join("state"));
        let client = Client::new();
        let described = describe(&torrent_source(&source).expect("a torrent source"), &client)
            .await
            .unwrap();
        println!("torrent: {described:?}");
        let output_dir = root.join("out").join(&described.name);

        let last = Mutex::new(std::time::Instant::now());
        let result = service
            .download(
                job(&source, &output_dir, &client),
                |_, _, _| Ok(()),
                |progress| {
                    let mut last = last.lock().unwrap();
                    if last.elapsed() >= Duration::from_secs(2) {
                        *last = std::time::Instant::now();
                        println!(
                            "{} / {:?} bytes, {} peers, {:?} B/s",
                            progress.downloaded_bytes,
                            progress.total_bytes,
                            progress.active_parts,
                            progress.speed_bytes_per_second
                        );
                    }
                    Ok(())
                },
            )
            .await
            .unwrap();
        println!("finished: {result:?} in {}", output_dir.display());
        assert_eq!(Some(result.0), result.1);
        if std::env::var_os("LDM_TORRENT_TEST_KEEP").is_none() {
            let _ = std::fs::remove_dir_all(&root);
        }
    }
}
