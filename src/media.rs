use crate::model::{MediaInfo, Rational};
use anyhow::{Context, Result};
use serde::Deserialize;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TryRecvError, TrySendError};
use std::thread;

#[derive(Deserialize)]
struct Probe {
    format: Option<ProbeFormat>,
    streams: Option<Vec<ProbeStream>>,
}

#[derive(Deserialize)]
struct ProbeFormat {
    duration: Option<String>,
}

#[derive(Deserialize)]
struct ProbeStream {
    codec_type: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    avg_frame_rate: Option<String>,
}

pub struct MediaImportResult {
    pub path: PathBuf,
    pub result: Result<MediaInfo>,
}

pub struct MediaImporter {
    request_tx: SyncSender<PathBuf>,
    result_rx: Receiver<MediaImportResult>,
    queued_paths: VecDeque<PathBuf>,
    active: bool,
}

impl Default for MediaImporter {
    fn default() -> Self {
        Self::new()
    }
}

impl MediaImporter {
    const MAX_PENDING_PATHS: usize = 256;

    pub fn new() -> Self {
        let (request_tx, request_rx) = sync_channel::<PathBuf>(1);
        let (result_tx, result_rx) = sync_channel::<MediaImportResult>(1);
        thread::spawn(move || {
            while let Ok(path) = request_rx.recv() {
                let result = inspect(&path);
                if result_tx.send(MediaImportResult { path, result }).is_err() {
                    break;
                }
            }
        });
        Self {
            request_tx,
            result_rx,
            queued_paths: VecDeque::new(),
            active: false,
        }
    }

    pub fn enqueue(&mut self, paths: impl IntoIterator<Item = PathBuf>) -> (usize, usize) {
        let capacity = Self::MAX_PENDING_PATHS.saturating_sub(self.queued_paths.len());
        let mut queued = 0;
        let mut skipped = 0;
        for path in paths {
            if queued < capacity {
                self.queued_paths.push_back(path);
                queued += 1;
            } else {
                skipped += 1;
            }
        }
        (queued, skipped)
    }

    pub fn poll(&mut self) -> Result<Option<MediaImportResult>> {
        let result = match self.result_rx.try_recv() {
            Ok(result) => {
                self.active = false;
                Some(result)
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                anyhow::bail!("media importer worker stopped")
            }
        };

        if !self.active {
            if let Some(path) = self.queued_paths.pop_front() {
                match self.request_tx.try_send(path) {
                    Ok(()) => self.active = true,
                    Err(TrySendError::Full(path)) => self.queued_paths.push_front(path),
                    Err(TrySendError::Disconnected(path)) => {
                        self.queued_paths.push_front(path);
                        anyhow::bail!("media importer worker stopped");
                    }
                }
            }
        }
        Ok(result)
    }
}

pub fn supported(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|v| v.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref(),
        Some(
            "mp4"
                | "mkv"
                | "mov"
                | "webm"
                | "avi"
                | "mp3"
                | "wav"
                | "m4a"
                | "aac"
                | "flac"
                | "ogg"
                | "png"
                | "jpg"
                | "jpeg"
        )
    )
}

pub fn ffprobe_bin() -> Result<PathBuf> {
    which::which("ffprobe").context("ffprobe is required")
}

pub fn ffmpeg_bin() -> Result<PathBuf> {
    which::which("ffmpeg").context("ffmpeg is required")
}

pub fn validate_local_media(path: &Path) -> Result<()> {
    if path.to_string_lossy().contains("://") {
        anyhow::bail!("network media URLs are not supported");
    }
    if !path.is_file() {
        anyhow::bail!("media input is not a local file: {}", path.display());
    }
    Ok(())
}

pub fn inspect(path: &Path) -> Result<MediaInfo> {
    validate_local_media(path)?;
    if !supported(path) {
        anyhow::bail!("unsupported media format");
    }
    let output = Command::new(ffprobe_bin()?)
        .args([
            "-protocol_whitelist",
            "file",
            "-v",
            "error",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
        ])
        .arg(path)
        .output()
        .with_context(|| format!("could not run ffprobe for {}", path.display()))?;
    if !output.status.success() {
        anyhow::bail!(
            "ffprobe rejected media: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    let probe: Probe = serde_json::from_slice(&output.stdout).context("invalid ffprobe JSON")?;

    let duration_us = probe
        .format
        .as_ref()
        .and_then(|format| format.duration.as_ref())
        .and_then(|s| s.parse::<f64>().ok())
        .map(|seconds| (seconds * 1_000_000.0).round() as i64)
        .unwrap_or(0);

    let streams = probe.streams.as_deref().unwrap_or_default();
    let video = streams
        .iter()
        .find(|stream| stream.codec_type.as_deref() == Some("video"));
    let has_audio = streams
        .iter()
        .any(|stream| stream.codec_type.as_deref() == Some("audio"));
    let width = video.and_then(|s| s.width).unwrap_or(0);
    let height = video.and_then(|s| s.height).unwrap_or(0);
    let frame_rate = video
        .and_then(|stream| stream.avg_frame_rate.as_deref())
        .and_then(parse_fraction);

    let name = path
        .file_name()
        .and_then(|v| v.to_str())
        .unwrap_or("Media")
        .to_string();
    let thumbnail = if width > 0 {
        generate_thumbnail(path).ok().flatten()
    } else {
        None
    };

    Ok(MediaInfo {
        path: path.to_path_buf(),
        name,
        duration_us,
        width,
        height,
        frame_rate,
        has_audio,
        thumbnail,
    })
}

fn parse_fraction(value: &str) -> Option<Rational> {
    let mut parts = value.split('/');
    let numerator = parts.next()?.parse().ok()?;
    let denominator = parts.next()?.parse().ok()?;
    if denominator == 0 {
        None
    } else {
        Some(Rational {
            numerator,
            denominator,
        })
    }
}

fn generate_thumbnail(path: &Path) -> Result<Option<PathBuf>> {
    let cache = directories_for_cache()?.join(format!(
        "rustcut-{:x}.jpg",
        path.to_string_lossy().bytes().fold(0u64, |hash, byte| hash
            .wrapping_mul(33)
            .wrapping_add(byte as u64))
    ));
    if cache.exists() {
        return Ok(Some(cache));
    }
    let status = Command::new(ffmpeg_bin()?)
        .args(["-protocol_whitelist", "file", "-y", "-v", "error", "-i"])
        .arg(path)
        .args(["-frames:v", "1", "-vf", "scale=320:-2", "-q:v", "3"])
        .arg(&cache)
        .status()
        .context("could not generate thumbnail")?;
    Ok(status.success().then_some(cache))
}

fn directories_for_cache() -> Result<PathBuf> {
    let mut base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache")))
        .unwrap_or_else(std::env::temp_dir);
    base.push("rustcut");
    std::fs::create_dir_all(&base)?;
    Ok(base)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn rejects_network_media_urls() {
        let error =
            validate_local_media(Path::new("https://example.invalid/video.mp4")).unwrap_err();
        assert!(error.to_string().contains("network media URLs"));
    }

    #[test]
    fn accepts_existing_local_media() {
        let media = tempfile::NamedTempFile::new().unwrap();
        assert!(validate_local_media(media.path()).is_ok());
    }

    #[test]
    fn import_queue_is_bounded() {
        let mut importer = MediaImporter::new();
        let paths = (0..MediaImporter::MAX_PENDING_PATHS + 10)
            .map(|index| PathBuf::from(format!("missing-{index}.mp4")))
            .collect::<Vec<_>>();

        let (queued, skipped) = importer.enqueue(paths);
        assert_eq!(queued, MediaImporter::MAX_PENDING_PATHS);
        assert_eq!(skipped, 10);
    }

    #[test]
    fn importer_returns_inspection_failures() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("missing.mp4");
        let mut importer = MediaImporter::new();
        assert_eq!(importer.enqueue([path.clone()]), (1, 0));

        let started = Instant::now();
        loop {
            if let Some(result) = importer.poll().unwrap() {
                assert_eq!(result.path, path);
                assert!(result.result.is_err());
                break;
            }
            assert!(started.elapsed() < Duration::from_secs(5));
            thread::sleep(Duration::from_millis(5));
        }
    }
}
