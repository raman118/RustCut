use crate::model::{MediaInfo, Rational};
use anyhow::{Context, Result};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::Command;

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

pub fn inspect(path: &Path) -> Result<MediaInfo> {
    if !supported(path) {
        anyhow::bail!("unsupported media format");
    }
    let output = Command::new(ffprobe_bin()?)
        .args([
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
        .args(["-y", "-v", "error", "-i"])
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
