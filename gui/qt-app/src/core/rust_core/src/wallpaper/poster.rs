//! Best-effort thumbnails for locally available videos without a supplied poster.

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use crate::{field, gui_api, paths, share};

const DECODE_TIMEOUT: Duration = Duration::from_secs(2);
const RETRY_DELAY: Duration = Duration::from_secs(60);

fn fingerprint(source: &Path) -> Option<String> {
    let file = fs::metadata(source).ok()?;
    if !file.is_file() {
        return None;
    }
    let stamp = format!(
        "video-poster-v1:{}:{}:{}:{}:{}:{}:{}",
        file.dev(),
        file.ino(),
        file.len(),
        file.mtime(),
        file.mtime_nsec(),
        file.ctime(),
        file.ctime_nsec(),
    );
    Some(share::sha256_hex(stamp.as_bytes()))
}

fn cache_dir() -> PathBuf {
    paths::cache_home().join("kolira/video-posters")
}

pub(super) fn cached(source: &Path) -> Option<PathBuf> {
    let path = cache_dir().join(format!("{}.jpg", fingerprint(source)?));
    path.is_file().then_some(path)
}

fn needs_frame(key: &str) -> bool {
    !fs::metadata(cache_dir().join(format!("{key}.failed")))
        .and_then(|file| file.modified())
        .ok()
        .and_then(|stamp| stamp.elapsed().ok())
        .is_some_and(|age| age < RETRY_DELAY)
}

fn worker_lock() -> std::io::Result<fs::File> {
    let cache = cache_dir();
    fs::create_dir_all(&cache)?;
    fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(cache.join("worker.lock"))
}

pub(super) fn schedule(paths: &[PathBuf]) -> bool {
    if paths.is_empty() || field::no_apply() || which::which("ffmpeg").is_err() {
        return false;
    }
    let candidates: Vec<_> = paths
        .iter()
        .filter(|path| fingerprint(path).is_some_and(|key| needs_frame(&key)))
        .take(8)
        .collect();
    if candidates.is_empty() {
        return false;
    }
    let Ok(lock) = worker_lock() else {
        return false;
    };
    match lock.try_lock() {
        Ok(()) => {
            // The worker acquires the same lock. Concurrent requests may
            // spawn a second process, but only one process can decode.
            drop(lock);
            std::env::current_exe().ok().is_some_and(|exe| {
                Command::new(exe)
                    .args(["wallpaper", "__posters"])
                    .args(candidates)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .is_ok()
            })
        }
        Err(std::fs::TryLockError::WouldBlock) => true,
        Err(_) => false,
    }
}

pub fn worker(sources: &[&str]) -> anyhow::Result<()> {
    let lock = worker_lock()?;
    if lock.try_lock().is_ok() {
        for source in sources {
            let path = Path::new(source);
            if super::catalog::Kind::Video.accepts(path) {
                video(path);
            }
        }
    }
    Ok(())
}

fn video(source: &Path) -> Option<PathBuf> {
    let key = fingerprint(source)?;
    let cache = cache_dir();
    let poster = cache.join(format!("{key}.jpg"));
    if poster.is_file() {
        return Some(poster);
    }
    let failed = cache.join(format!("{key}.failed"));
    if field::no_apply() || !needs_frame(&key) {
        return None;
    }

    let ffmpeg = which::which("ffmpeg").ok()?;
    let input = source.canonicalize().ok()?;
    let mut command = Command::new(ffmpeg);
    command
        .args([
            "-nostdin",
            "-loglevel",
            "error",
            "-protocol_whitelist",
            "file",
            "-format_whitelist",
            "mov,mp4,m4a,3gp,3g2,mj2,matroska,webm",
            "-threads",
            "1",
            "-max_pixels",
            "67108864",
            "-i",
        ])
        .arg(input)
        .args([
            "-map",
            "0:V:0",
            "-filter_threads",
            "1",
            // Select among the first few frames after scaling to keep the filter's
            // frame buffer small. It also emits a frame for clips shorter than 12 frames.
            "-vf",
            "scale=w='min(720,iw)':h='min(720,ih)':force_original_aspect_ratio=decrease,thumbnail=12",
            "-frames:v",
            "1",
            "-threads",
            "1",
            "-c:v",
            "mjpeg",
            "-q:v",
            "4",
            "-f",
            "image2pipe",
            "pipe:1",
        ])
        .stderr(Stdio::null());
    let output = paths::output_bounded_for(&mut command, DECODE_TIMEOUT);
    if fingerprint(source).as_deref() != Some(&key) {
        return None;
    }
    if let Some((status, bytes)) = output {
        if status.success() && bytes.starts_with(&[0xff, 0xd8]) && bytes.ends_with(&[0xff, 0xd9]) {
            gui_api::write_bytes(&poster, &bytes, Some(0o600)).ok()?;
            let _ = fs::remove_file(failed);
            return Some(poster);
        }
    }
    let _ = gui_api::write_bytes(&failed, &[], Some(0o600));
    None
}
