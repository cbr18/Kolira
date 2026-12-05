//! Shared on-demand media store. Only complete, verified files are published.

use std::fs;
use std::io::{self, Read, Write};
use std::net::{IpAddr, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::catalog::{self, Entry, Kind, Source, DOWNLOAD_LIMIT};
use crate::{dependency_jobs::process_identity, dependency_registry as registry, net};

const EXTENSIONS: &[&str] = &["jpg", "png", "webp", "bmp", "mp4", "webm", "mkv", "mov"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    Running,
    Ready,
    Cancelled,
    Interrupted,
    Error,
    Unavailable,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Job {
    pub id: String,
    status: Status,
    received: u64,
    total: Option<u64>,
    error: Option<String>,
    pid: u32,
    process_start: String,
}

impl Job {
    pub(super) fn problem(&self) -> Option<&str> {
        match self.status {
            Status::Error | Status::Unavailable | Status::Interrupted => {
                Some(self.error.as_deref().unwrap_or("Wallpaper download failed"))
            }
            _ => None,
        }
    }
}

fn root() -> PathBuf {
    super::storage_dir().join("downloads")
}

fn key(entry: &Entry) -> Option<String> {
    let Source::Remote { url, size, sha256 } = &entry.source else {
        return None;
    };
    let identity = match sha256 {
        Some(sum) => format!("sha256:{}", sum.to_ascii_lowercase()),
        None => format!("url:{}:{size:?}", catalog::source_url(url).ok()?),
    };
    Some(crate::share::sha256_hex(
        format!("{:?}:{identity}", entry.kind).as_bytes(),
    ))
}

fn theme_key(theme: &str, entry: &Entry) -> Option<String> {
    Some(crate::share::sha256_hex(
        format!("{theme}:{}", key(entry)?).as_bytes(),
    ))
}

#[derive(Deserialize, Serialize)]
struct Placement {
    theme: String,
    default: bool,
}

impl Placement {
    fn folder(&self, kind: Kind) -> Result<PathBuf> {
        super::library::theme_folder(
            &self.theme,
            super::library::folder(kind, true, self.default),
        )
    }
}

fn filename(entry: &Entry, extension: &str) -> String {
    let title = Path::new(&entry.title);
    let title = if entry.kind.accepts(title) {
        title
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or(&entry.title)
    } else {
        &entry.title
    };
    let name: String = title
        .chars()
        .take(48)
        .map(|ch| match ch {
            '/' | '\\' => '_',
            other if other.is_control() => '_',
            other => other,
        })
        .collect();
    let name = name.trim_matches(|ch: char| ch == '.' || ch.is_whitespace());
    format!(
        "{}.{extension}",
        if name.is_empty() { &entry.id } else { name }
    )
}

fn directory(id: &str) -> Result<PathBuf> {
    ensure!(
        id.len() == 64
            && id
                .bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)),
        "Invalid wallpaper download ID"
    );
    let dir = root().join(id);
    ensure!(!dir.is_symlink(), "Linked wallpaper download directory");
    Ok(dir)
}

fn media(dir: &Path) -> Option<PathBuf> {
    if let Ok(bytes) = fs::read(dir.join("published.json")) {
        let path: PathBuf = serde_json::from_slice(&bytes).ok()?;
        let relative = path
            .strip_prefix(catalog::library_dir())
            .or_else(|_| path.strip_prefix(catalog::former_library_dir()))
            .or_else(|_| path.strip_prefix(catalog::legacy_library_dir()))
            .ok()?;
        if path.is_file()
            && relative
                .components()
                .all(|part| matches!(part, std::path::Component::Normal(_)))
            && !path
                .ancestors()
                .take(relative.components().count())
                .any(Path::is_symlink)
        {
            return Some(path);
        }
        return None;
    }
    EXTENSIONS
        .iter()
        .map(|ext| dir.join(format!("media.{ext}")))
        .find(|path| !path.is_symlink() && path.is_file())
}

pub(super) fn published_records() -> Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(root()) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    };
    Ok(entries
        .filter_map(|entry| {
            let name = entry.ok()?.file_name();
            let dir = directory(name.to_str()?).ok()?;
            let path = dir.join("published.json");
            (path.is_file() && !path.is_symlink()).then_some(path)
        })
        .collect())
}

pub fn cached_file(theme: &str, entry: &Entry) -> Option<PathBuf> {
    let dir = directory(&theme_key(theme, entry)?).ok()?;
    let file = if dir.join("published.json").is_file() {
        media(&dir)
    } else {
        media(&directory(&key(entry)?).ok()?)
    }?;
    if let Source::Remote {
        size: Some(size), ..
    } = &entry.source
    {
        if fs::metadata(&file).ok()?.len() != *size {
            return None;
        }
    }
    Some(file)
}

fn load(dir: &Path) -> Result<Job> {
    Ok(serde_json::from_slice(&fs::read(dir.join("job.json"))?)?)
}

fn save(dir: &Path, job: &Job) -> Result<()> {
    registry::atomic_json(&dir.join("job.json"), job)
}

pub fn state(id: &str) -> Result<Job> {
    let dir = directory(id)?;
    let mut job = load(&dir)?;
    if let Some(file) = media(&dir) {
        job.status = Status::Ready;
        job.received = fs::metadata(file)?.len();
        job.total = Some(job.received);
        job.error = None;
    } else if job.status == Status::Running
        && process_identity(job.pid).as_deref() != Some(job.process_start.as_str())
    {
        job.status = Status::Interrupted;
    } else if job.status == Status::Ready {
        job.status = Status::Interrupted;
        job.error = Some("Wallpaper media disappeared".into());
    }
    Ok(job)
}

pub fn entry_state(theme: &str, entry: &Entry) -> Option<Job> {
    state(&theme_key(theme, entry)?)
        .ok()
        .or_else(|| state(&key(entry)?).ok())
}

/// True when a download worker for `entry` is currently running.
pub(crate) fn is_running(theme: &str, entry: &Entry) -> bool {
    matches!(entry_state(theme, entry), Some(job) if job.status == Status::Running)
}

pub fn jobs() -> Result<Vec<Job>> {
    let mut result = Vec::new();
    let entries = match fs::read_dir(root()) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(result),
        Err(error) => return Err(error.into()),
    };
    for entry in entries {
        if let Some(id) = entry?.file_name().to_str() {
            if let Ok(job) = state(id) {
                result.push(job);
            }
        }
    }
    result.sort_by(|left, right| left.id.cmp(&right.id));
    Ok(result)
}

pub fn start(theme: Option<&str>, item: &str) -> Result<Job> {
    let catalog = catalog::list(theme)?;
    let placement = Placement {
        theme: catalog.theme,
        default: catalog.default_id.as_deref() == Some(item),
    };
    let entry = catalog
        .items
        .into_iter()
        .find(|card| card.entry.id == item)
        .context("Wallpaper not found")?
        .entry;
    let id = theme_key(&placement.theme, &entry).context("Wallpaper has no remote source")?;
    let dir = directory(&id)?;
    let _lock = registry::lock(&format!("wallpaper-download:{id}"))?;
    if let Ok(current) = state(&id) {
        if current.status == Status::Ready {
            ensure!(
                cached_file(&placement.theme, &entry).is_some(),
                "Cached wallpaper size differs from its manifest"
            );
            return Ok(current);
        }
        if current.status == Status::Running {
            return Ok(current);
        }
    }
    if let Some(job) = copy_ready(&dir, &id, &placement, &entry)? {
        return Ok(job);
    }
    ensure!(net::network_enabled(), "Network is disabled");
    fs::create_dir_all(&dir)?;
    for name in ["cancel", "published.json"] {
        match fs::remove_file(dir.join(name)) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    registry::atomic_json(&dir.join("entry.json"), &entry)?;
    registry::atomic_json(&dir.join("placement.json"), &placement)?;
    let mut child = Command::new(std::env::current_exe()?)
        .args(["wallpaper", "__download", &id])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let result = (|| {
        let job = Job {
            id,
            status: Status::Running,
            received: 0,
            total: None,
            error: None,
            pid: child.id(),
            process_start: process_identity(child.id())
                .context("Wallpaper worker did not start")?,
        };
        save(&dir, &job)?;
        Ok(job)
    })();
    if result.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    result
}

pub(super) fn materialize_existing(theme: &str, entry: &Entry, default: bool) -> Result<()> {
    let Some(id) = theme_key(theme, entry) else {
        return Ok(());
    };
    if cached_file(theme, entry).is_none() {
        return Ok(());
    }
    let dir = directory(&id)?;
    let _lock = registry::lock(&format!("wallpaper-download:{id}"))?;
    if state(&id).is_ok_and(|job| job.status == Status::Running) {
        return Ok(());
    }
    let placement = Placement {
        theme: theme.to_owned(),
        default,
    };
    copy_ready(&dir, &id, &placement, entry)?;
    Ok(())
}

fn copy_ready(dir: &Path, id: &str, placement: &Placement, entry: &Entry) -> Result<Option<Job>> {
    let Some(source) = cached_file(&placement.theme, entry) else {
        return Ok(None);
    };
    let folder = placement.folder(entry.kind)?;
    if source.parent() == Some(&folder) {
        if let Ok(job) = state(id) {
            return Ok(Some(job));
        }
    }
    let extension = source
        .extension()
        .and_then(|ext| ext.to_str())
        .context("Wallpaper has no extension")?;
    let target =
        super::library::copy_named(&folder, &source, Path::new(&filename(entry, extension)))?;
    let previous = media(dir);
    fs::create_dir_all(dir)?;
    registry::atomic_json(&dir.join("published.json"), &target)?;
    let size = fs::metadata(&target)?.len();
    let job = Job {
        id: id.to_owned(),
        status: Status::Ready,
        received: size,
        total: Some(size),
        error: None,
        pid: 0,
        process_start: String::new(),
    };
    save(dir, &job)?;
    // A live or historical wallpaper can still point to the old location.
    if previous.as_ref() == Some(&source)
        && target != source
        && pinned(id, &source).ok() == Some(false)
        && shared(id, &source).ok() == Some(false)
    {
        let _ = fs::remove_file(source);
    }
    Ok(Some(job))
}

pub fn cancel(id: &str) -> Result<Job> {
    let dir = directory(id)?;
    let _lock = registry::lock(&format!("wallpaper-download:{id}"))?;
    let job = state(id)?;
    if job.status == Status::Running {
        fs::write(dir.join("cancel"), b"")?;
    }
    Ok(job)
}

pub fn cached() -> Result<Vec<Job>> {
    Ok(jobs()?
        .into_iter()
        .filter(|job| job.status == Status::Ready)
        .collect())
}

pub fn remove_cached(id: &str) -> Result<()> {
    let _appearance = crate::operation::MutationGuard::acquire()?;
    let dir = directory(id)?;
    let _download = registry::lock(&format!("wallpaper-download:{id}"))?;
    let file = media(&dir).context("No downloaded copy exists")?;
    ensure!(
        !pinned(id, &file)?,
        "Downloaded wallpaper is referenced by Plasma or an available restore point"
    );
    if shared(id, &file)? {
        registry::atomic_json(&dir.join("published.json"), &Option::<PathBuf>::None)?;
    } else {
        fs::remove_file(file)?;
    }
    let mut job = load(&dir)?;
    job.status = Status::Interrupted;
    job.received = 0;
    job.total = None;
    job.error = None;
    save(&dir, &job)?;
    Ok(())
}

fn pinned(id: &str, file: &Path) -> Result<bool> {
    let path = file.to_string_lossy();
    let uri = super::image_url(&path);
    for reference in [id, &uri, &path] {
        if super::manager::live_contains(reference)?
            || crate::undo::wallpaper_cache_pinned(reference)?
            || crate::operation::wallpaper_cache_pinned(reference)?
            || crate::restore_points::wallpaper_cache_pinned(reference)?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn shared(id: &str, file: &Path) -> Result<bool> {
    for entry in fs::read_dir(root())? {
        let entry = entry?;
        if entry.file_name() != id
            && !entry.path().is_symlink()
            && media(&entry.path()).as_deref() == Some(file)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn public_address(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(address) => {
            let [a, b, c, _] = address.octets();
            !(address.is_private()
                || address.is_loopback()
                || address.is_link_local()
                || address.is_multicast()
                || address.is_documentation()
                || matches!(
                    (a, b, c),
                    (0, _, _)
                        | (100, 64..=127, _)
                        | (192, 0, 0 | 2)
                        | (192, 88, 99)
                        | (198, 18 | 19, _)
                        | (224..=255, _, _)
                ))
        }
        IpAddr::V6(address) => {
            let segments = address.segments();
            // Global unicast only, excluding special-purpose and transition prefixes.
            (0x2000..=0x3fff).contains(&segments[0])
                && !matches!(segments[0], 0x2002 | 0x3fff)
                && !(segments[0] == 0x2001 && (segments[1] < 0x0200 || segments[1] == 0x0db8))
        }
    }
}

fn media_extension(sample: &[u8], kind: Kind) -> Result<&'static str> {
    let extension = match kind {
        Kind::Image if sample.starts_with(b"\x89PNG\r\n\x1a\n") => "png",
        Kind::Image if sample.starts_with(b"\xff\xd8\xff") => "jpg",
        Kind::Image if sample.starts_with(b"RIFF") && sample.get(8..12) == Some(b"WEBP") => "webp",
        Kind::Image if sample.starts_with(b"BM") => "bmp",
        Kind::Video if sample.starts_with(b"\x1a\x45\xdf\xa3") => {
            if sample.windows(4).any(|part| part == b"webm") {
                "webm"
            } else {
                "mkv"
            }
        }
        Kind::Video if sample.get(4..8) == Some(b"ftyp") => {
            if sample.get(8..12) == Some(b"qt  ") {
                "mov"
            } else {
                "mp4"
            }
        }
        _ => bail!("Download does not match the declared wallpaper type"),
    };
    Ok(extension)
}

pub(crate) fn validate_media(path: &Path, kind: Kind) -> Result<()> {
    let mut sample = Vec::new();
    fs::File::open(path)?.take(4096).read_to_end(&mut sample)?;
    media_extension(&sample, kind)?;
    Ok(())
}

fn fetch(dir: &Path, entry: &Entry, job: &mut Job, file: &mut fs::File) -> Result<&'static str> {
    let Source::Remote { url, size, sha256 } = &entry.source else {
        bail!("Wallpaper has no remote source");
    };
    let agent = ureq::AgentBuilder::new()
        .redirects(0)
        .try_proxy_from_env(false)
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(10))
        .resolver(|address: &str| {
            let resolved: Vec<_> = address.to_socket_addrs()?.collect();
            if resolved.is_empty() || resolved.iter().any(|addr| !public_address(addr.ip())) {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "Wallpaper host must use public addresses",
                ));
            }
            Ok(resolved)
        })
        .build();
    let mut current = catalog::source_url(url)?;
    let mut response = None;
    for _ in 0..6 {
        ensure!(net::network_enabled(), "Network is disabled");
        ensure!(!dir.join("cancel").exists(), "Download cancelled");
        let reply = match agent
            .get(current.as_str())
            .set(
                "User-Agent",
                concat!(
                    "Kolira/",
                    env!("CARGO_PKG_VERSION"),
                    " (https://github.com/cbr18/Kolira)"
                ),
            )
            .set("Accept-Encoding", "identity")
            .call()
        {
            Ok(reply) => reply,
            Err(ureq::Error::Status(code @ (404 | 410), _)) => {
                job.status = Status::Unavailable;
                bail!("Wallpaper source returned HTTP {code}");
            }
            Err(ureq::Error::Status(code, _)) => bail!("Wallpaper source returned HTTP {code}"),
            Err(ureq::Error::Transport(error)) => {
                bail!("Wallpaper transfer failed: {}", error.kind())
            }
        };
        match reply.status() {
            200 => {
                response = Some(reply);
                break;
            }
            301 | 302 | 303 | 307 | 308 => {
                let next = current.join(
                    reply
                        .header("Location")
                        .context("Missing download redirect")?,
                )?;
                current = catalog::source_url(next.as_str())?;
            }
            status => bail!("Unexpected wallpaper HTTP status {status}"),
        }
    }
    let response = response.context("Too many wallpaper download redirects")?;
    if response.header("Content-Type").is_some_and(|value| {
        let media = value.split(';').next().unwrap_or("").trim();
        media.eq_ignore_ascii_case("text/html")
            || media.eq_ignore_ascii_case("application/xhtml+xml")
    }) {
        job.status = Status::Unavailable;
        bail!("Use a direct link to an image or video; the source returned a web page");
    }
    let length = response
        .header("Content-Length")
        .map(str::parse::<u64>)
        .transpose()?;
    ensure!(
        size.zip(length)
            .is_none_or(|(expected, sent)| expected == sent),
        "Wallpaper download size differs from its manifest"
    );
    job.total = size.or(length);
    ensure!(
        job.total
            .is_none_or(|total| total > 0 && total <= DOWNLOAD_LIMIT),
        "Wallpaper download exceeds its size limit"
    );
    save(dir, job)?;

    let mut reader = response.into_reader();
    let mut hash = Sha256::new();
    let mut sample = Vec::new();
    let mut buffer = [0u8; 65536];
    let mut progress = Instant::now();
    loop {
        ensure!(!dir.join("cancel").exists(), "Download cancelled");
        let count = reader.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        job.received += count as u64;
        ensure!(
            job.received <= job.total.unwrap_or(DOWNLOAD_LIMIT),
            "Wallpaper download exceeds its size limit"
        );
        let chunk = &buffer[..count];
        let sample_count = count.min(4096 - sample.len());
        sample.extend_from_slice(&chunk[..sample_count]);
        file.write_all(chunk)?;
        hash.update(chunk);
        if progress.elapsed() >= Duration::from_millis(350) {
            save(dir, job)?;
            progress = Instant::now();
        }
    }
    ensure!(
        job.total.is_none_or(|total| total == job.received),
        "Incomplete wallpaper download"
    );
    if let Some(expected) = sha256 {
        ensure!(
            format!("{:x}", hash.finalize()).eq_ignore_ascii_case(expected),
            "Wallpaper SHA-256 does not match"
        );
    }
    let extension = media_extension(&sample, entry.kind)?;
    file.sync_all()?;
    Ok(extension)
}

pub fn worker(id: &str) -> Result<()> {
    let dir = directory(id)?;
    let (entry, placement, mut job) = {
        let _lock = registry::lock(&format!("wallpaper-download:{id}"))?;
        let job = load(&dir)?;
        ensure!(
            job.pid == std::process::id() && job.status == Status::Running,
            "Unexpected wallpaper worker"
        );
        let entry: Entry = serde_json::from_slice(&fs::read(dir.join("entry.json"))?)?;
        let placement: Placement = serde_json::from_slice(&fs::read(dir.join("placement.json"))?)?;
        ensure!(
            theme_key(&placement.theme, &entry).as_deref() == Some(id),
            "Wallpaper worker source changed"
        );
        (entry, placement, job)
    };
    let result = (|| -> Result<_> {
        let folder = placement.folder(entry.kind)?;
        fs::create_dir_all(&folder)?;
        let mut temporary = tempfile::Builder::new()
            .prefix(".kolira-download-")
            .tempfile_in(folder)?;
        let extension = fetch(&dir, &entry, &mut job, temporary.as_file_mut())?;
        Ok((temporary, extension))
    })();
    let _lock = registry::lock(&format!("wallpaper-download:{id}"))?;
    if dir.join("cancel").exists() {
        job.status = Status::Cancelled;
    } else {
        match result.and_then(|(temporary, extension)| {
            let target =
                super::library::publish(temporary, Path::new(&filename(&entry, extension)))?;
            registry::atomic_json(&dir.join("published.json"), &target)
        }) {
            Ok(()) => {
                job.status = Status::Ready;
                job.total = Some(job.received);
            }
            Err(error) => {
                if job.status != Status::Unavailable {
                    job.status = Status::Error;
                }
                job.error = Some(format!("{error:#}"));
            }
        }
    }
    save(&dir, &job)?;
    if job.status == Status::Ready {
        drop(_lock);
        let _ = super::library::sync_theme(&placement.theme);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_public_addresses_can_receive_wallpaper_requests() {
        for blocked in [
            "0.0.0.0",
            "127.0.0.1",
            "10.0.0.1",
            "100.64.0.1",
            "169.254.169.254",
            "224.0.0.1",
            "::1",
            "::ffff:127.0.0.1",
            "fc00::1",
            "fe80::1",
            "2001:db8::1",
            "2002:a00:1::",
        ] {
            assert!(!public_address(blocked.parse().unwrap()), "{blocked}");
        }
        for allowed in ["1.1.1.1", "8.8.8.8", "2606:4700:4700::1111"] {
            assert!(public_address(allowed.parse().unwrap()), "{allowed}");
        }
    }

    #[test]
    fn the_declared_media_type_controls_the_published_extension() {
        assert_eq!(
            media_extension(b"\x1a\x45\xdf\xa3webm", Kind::Video).unwrap(),
            "webm"
        );
        assert!(media_extension(b"\x1a\x45\xdf\xa3webm", Kind::Image).is_err());
        assert!(media_extension(b"<html>not a video</html>", Kind::Video).is_err());
        assert_eq!(
            media_extension(b"\x89PNG\r\n\x1a\n", Kind::Image).unwrap(),
            "png"
        );
    }
}
