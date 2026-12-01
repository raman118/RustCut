use crate::effects::{color_adjustment_filter, rotation_filter};
use crate::media::ffmpeg_bin;
use crate::model::{Clip, Project, TrackKind};
use anyhow::{Context, Result};
use std::ffi::{OsStr, OsString};
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

static EXPORT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ExportFormat {
    #[default]
    Mp4,
    Wav,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HardwareEncoder {
    Nvenc,
}

pub fn detect_hardware_encoders() -> Vec<HardwareEncoder> {
    let Ok(output) = Command::new(ffmpeg_bin().unwrap_or_else(|_| "ffmpeg".into()))
        .args(["-hide_banner", "-encoders"])
        .output()
    else {
        return Vec::new();
    };
    if !output.status.success() || !String::from_utf8_lossy(&output.stdout).contains("h264_nvenc") {
        return Vec::new();
    }

    let test = Command::new(ffmpeg_bin().unwrap_or_else(|_| "ffmpeg".into()))
        .args([
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=size=320x240:duration=0.1:rate=10",
            "-frames:v",
            "1",
            "-c:v",
            "h264_nvenc",
            "-f",
            "null",
            "-",
        ])
        .status();
    match test {
        Ok(status) if status.success() => vec![HardwareEncoder::Nvenc],
        _ => Vec::new(),
    }
}

struct TemporaryOutput {
    path: PathBuf,
}

impl TemporaryOutput {
    fn create(output: &Path) -> Result<Self> {
        let parent = output
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let extension = output.extension().unwrap_or_else(|| OsStr::new("mp4"));
        loop {
            let mut file_name = OsString::from(".rustcut-export-");
            file_name.push(std::process::id().to_string());
            file_name.push("-");
            file_name.push(EXPORT_TEMP_ID.fetch_add(1, Ordering::Relaxed).to_string());
            file_name.push(".");
            file_name.push(extension);
            let path = parent.join(file_name);
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(file) => {
                    drop(file);
                    return Ok(Self { path });
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => {
                    return Err(error).with_context(|| {
                        format!("could not create temporary export {}", path.display())
                    })
                }
            }
        }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn finalize(self, output: &Path) -> Result<()> {
        File::open(&self.path)
            .and_then(|file| file.sync_all())
            .context("could not sync temporary export")?;
        std::fs::rename(&self.path, output)
            .with_context(|| format!("could not finalize export to {}", output.display()))
    }
}

impl Drop for TemporaryOutput {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

#[derive(Clone, Debug)]
pub struct ExportOptions {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub crf: u32,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            width: 1920,
            height: 1080,
            fps: 30,
            crf: 18,
        }
    }
}

pub fn export_project(
    project: &Project,
    output: &std::path::Path,
    options: &ExportOptions,
    cancelled: Arc<AtomicBool>,
    progress: impl Fn(f32) + Send + 'static,
) -> Result<()> {
    export_project_with_encoder(project, output, options, None, cancelled, progress)
}

pub fn export_project_with_encoder(
    project: &Project,
    output: &std::path::Path,
    options: &ExportOptions,
    encoder: Option<HardwareEncoder>,
    cancelled: Arc<AtomicBool>,
    progress: impl Fn(f32) + Send + 'static,
) -> Result<()> {
    let video_tracks: Vec<_> = project
        .tracks
        .iter()
        .filter(|track| track.kind == TrackKind::Video && !track.clips.is_empty())
        .collect();
    if video_tracks.len() > 1 {
        anyhow::bail!("export currently supports one video track");
    }
    let mut video_clips: Vec<&Clip> = video_tracks
        .into_iter()
        .flat_map(|track| track.clips.iter())
        .collect();
    video_clips.sort_by_key(|clip| clip.timeline_start);
    if video_clips.is_empty() {
        anyhow::bail!("timeline has no video clips");
    }
    let audio_clips: Vec<&Clip> = project
        .tracks
        .iter()
        .filter(|track| track.kind == TrackKind::Audio)
        .flat_map(|track| track.clips.iter())
        .collect();
    let active_audio_clips: Vec<&Clip> = audio_clips
        .iter()
        .copied()
        .filter(|clip| !clip.muted)
        .collect();
    let subtitle_clips: Vec<&Clip> = project
        .tracks
        .iter()
        .filter(|track| track.kind == TrackKind::Subtitle)
        .flat_map(|track| track.clips.iter())
        .collect();
    let all_clips: Vec<&Clip> = video_clips
        .iter()
        .copied()
        .chain(audio_clips.iter().copied())
        .collect();
    ensure_output_is_not_source(&all_clips, output)?;

    if options.width == 0 || options.height == 0 || options.fps == 0 {
        anyhow::bail!("export width, height, and frame rate must be nonzero");
    }

    let mut timeline_end = 0;
    for clip in &video_clips {
        let Some(end) = clip.timeline_start.checked_add(clip.duration) else {
            anyhow::bail!("video clip timeline range overflows");
        };
        let Some(source_end) = clip.source_in.checked_add(clip.duration) else {
            anyhow::bail!("video clip source range overflows");
        };
        if clip.timeline_start < 0 || clip.source_in < 0 || clip.duration <= 0 {
            anyhow::bail!("video clip has an invalid timeline or source range");
        }
        let media = crate::media::inspect(&clip.media_path)?;
        if media.width == 0 || media.height == 0 {
            anyhow::bail!(
                "video clip has no video stream: {}",
                clip.media_path.display()
            );
        }
        if media.duration_us > 0 && source_end > media.duration_us {
            anyhow::bail!("video clip exceeds source media duration");
        }
        if clip.timeline_start < timeline_end {
            anyhow::bail!("overlapping video clips are not supported by export");
        }
        rotation_filter(clip.rotation_degrees)?;
        color_adjustment_filter(clip.brightness, clip.contrast)?;
        timeline_end = end;
    }

    for clip in &active_audio_clips {
        let Some(end) = clip.timeline_start.checked_add(clip.duration) else {
            anyhow::bail!("audio clip timeline range overflows");
        };
        let Some(source_end) = clip.source_in.checked_add(clip.duration) else {
            anyhow::bail!("audio clip source range overflows");
        };
        if clip.timeline_start < 0
            || clip.source_in < 0
            || clip.duration <= 0
            || !clip.volume.is_finite()
            || !(0.0..=2.0).contains(&clip.volume)
        {
            anyhow::bail!("audio clip has an invalid timeline, source range, or volume");
        }
        let media = crate::media::inspect(&clip.media_path)?;
        if !media.has_audio {
            anyhow::bail!(
                "audio clip has no audio stream: {}",
                clip.media_path.display()
            );
        }
        if media.duration_us > 0 && source_end > media.duration_us {
            anyhow::bail!("audio clip exceeds source media duration");
        }
        timeline_end = timeline_end.max(end);
    }
    for clip in &subtitle_clips {
        let Some(end) = clip.timeline_start.checked_add(clip.duration) else {
            anyhow::bail!("subtitle clip timeline range overflows");
        };
        if clip.timeline_start < 0
            || clip.source_in != 0
            || clip.duration <= 0
            || clip.name.trim().is_empty()
        {
            anyhow::bail!("subtitle clip has an invalid range or text");
        }
        timeline_end = timeline_end.max(end);
    }
    let timeline_duration = timeline_end;
    if timeline_duration <= 0 {
        anyhow::bail!("timeline has no positive duration");
    }
    let temporary_output = TemporaryOutput::create(output)?;

    let mut command = Command::new(ffmpeg_bin()?);
    command.args(["-y", "-v", "error", "-nostdin", "-progress", "pipe:1"]);
    for clip in video_clips.iter().chain(active_audio_clips.iter()) {
        command
            .args(["-protocol_whitelist", "file", "-i"])
            .arg(&clip.media_path);
    }

    let mut graph_parts = Vec::new();
    let mut video_labels = Vec::new();
    let mut cursor = 0;
    let mut gap_index = 0;
    for (index, clip) in video_clips.iter().enumerate() {
        if clip.timeline_start > cursor {
            let gap = clip.timeline_start - cursor;
            let gap_label = format!("gap{gap_index}");
            graph_parts.push(format!(
                "color=c=black:s={}x{}:r={}:d={:.6},format=yuv420p[{gap_label}]",
                options.width,
                options.height,
                options.fps,
                gap as f64 / 1_000_000.0
            ));
            video_labels.push(gap_label);
            gap_index += 1;
        }
        let start = clip.source_in as f64 / 1_000_000.0;
        let duration = clip.duration as f64 / 1_000_000.0;
        let scale = format!(
            "scale={}:{}:force_original_aspect_ratio=decrease,pad={}:{}:(ow-iw)/2:(oh-ih)/2",
            options.width, options.height, options.width, options.height
        );
        let label = format!("v{index}");
        let mut filters =
            format!("trim=start={start:.6}:duration={duration:.6},setpts=PTS-STARTPTS");
        if let Some(rotation) = rotation_filter(clip.rotation_degrees)? {
            filters.push(',');
            filters.push_str(rotation);
        }
        filters.push_str(&format!(",{scale},fps={}", options.fps));
        if let Some(adjustment) = color_adjustment_filter(clip.brightness, clip.contrast)? {
            filters.push(',');
            filters.push_str(&adjustment);
        }
        filters.push_str(",format=yuv420p");
        graph_parts.push(format!("[{index}:v]{filters}[{label}]"));
        video_labels.push(label);
        cursor = clip.timeline_start + clip.duration;
    }

    if cursor < timeline_duration {
        let gap_label = format!("gap{gap_index}");
        graph_parts.push(format!(
            "color=c=black:s={}x{}:r={}:d={:.6},format=yuv420p[{gap_label}]",
            options.width,
            options.height,
            options.fps,
            (timeline_duration - cursor) as f64 / 1_000_000.0
        ));
        video_labels.push(gap_label);
    }

    let video_inputs = video_labels
        .iter()
        .map(|label| format!("[{label}]"))
        .collect::<String>();
    graph_parts.push(format!(
        "{video_inputs}concat=n={}:v=1:a=0[vout]",
        video_labels.len()
    ));
    let mut video_output_label = "vout".to_string();
    for (index, clip) in subtitle_clips.iter().enumerate() {
        let start = clip.timeline_start as f64 / 1_000_000.0;
        let end = clip.timeline_end() as f64 / 1_000_000.0;
        let text = escape_drawtext(&clip.name);
        let next_label = format!("vtext{index}");
        graph_parts.push(format!(
            "[{video_output_label}]drawtext=text='{text}':x=(w-text_w)/2:y=h-text_h-40:fontsize=24:fontcolor=white:enable='gte(t\\,{start:.6})*lt(t\\,{end:.6})'[{next_label}]"
        ));
        video_output_label = next_label;
    }

    append_audio_mix(
        &mut graph_parts,
        &active_audio_clips,
        timeline_duration,
        video_clips.len(),
    );

    let filter = graph_parts.join(";");
    command.args(["-filter_complex", &filter]);
    command.args(["-map", &format!("[{video_output_label}]")]);
    if !active_audio_clips.is_empty() {
        command.args(["-map", "[aout]"]);
    }
    match encoder {
        Some(HardwareEncoder::Nvenc) => {
            command.args(["-c:v", "h264_nvenc", "-preset", "p4", "-cq"]);
            command.arg(options.crf.to_string());
        }
        None => {
            command.args(["-c:v", "libx264", "-preset", "medium", "-crf"]);
            command.arg(options.crf.to_string());
        }
    }
    if !active_audio_clips.is_empty() {
        command.args(["-c:a", "aac", "-b:a", "192k"]);
    }
    command
        .args(["-movflags", "+faststart", "-pix_fmt", "yuv420p"])
        .arg(temporary_output.path());
    command.stdout(Stdio::piped()).stderr(Stdio::piped());

    run_ffmpeg_export(&mut command, timeline_duration, &cancelled, &progress)?;
    temporary_output.finalize(output)?;
    progress(1.0);
    Ok(())
}

pub fn export_audio_project(
    project: &Project,
    output: &Path,
    cancelled: Arc<AtomicBool>,
    progress: impl Fn(f32) + Send + 'static,
) -> Result<()> {
    if !output
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("wav"))
    {
        anyhow::bail!("audio-only export requires a .wav output path");
    }

    let audio_clips: Vec<&Clip> = project
        .tracks
        .iter()
        .filter(|track| track.kind == TrackKind::Audio)
        .flat_map(|track| track.clips.iter())
        .collect();
    if audio_clips.is_empty() {
        anyhow::bail!("timeline has no audio clips");
    }
    ensure_output_is_not_source(&audio_clips, output)?;
    let active_audio_clips: Vec<&Clip> =
        audio_clips.into_iter().filter(|clip| !clip.muted).collect();
    if active_audio_clips.is_empty() {
        anyhow::bail!("timeline has no unmuted audio clips");
    }

    let mut timeline_duration = 0;
    for clip in &active_audio_clips {
        let Some(end) = clip.timeline_start.checked_add(clip.duration) else {
            anyhow::bail!("audio clip timeline range overflows");
        };
        let Some(source_end) = clip.source_in.checked_add(clip.duration) else {
            anyhow::bail!("audio clip source range overflows");
        };
        if clip.timeline_start < 0
            || clip.source_in < 0
            || clip.duration <= 0
            || !clip.volume.is_finite()
            || !(0.0..=2.0).contains(&clip.volume)
        {
            anyhow::bail!("audio clip has an invalid timeline, source range, or volume");
        }
        let media = crate::media::inspect(&clip.media_path)?;
        if !media.has_audio {
            anyhow::bail!(
                "audio clip has no audio stream: {}",
                clip.media_path.display()
            );
        }
        if media.duration_us > 0 && source_end > media.duration_us {
            anyhow::bail!("audio clip exceeds source media duration");
        }
        timeline_duration = timeline_duration.max(end);
    }
    if timeline_duration <= 0 {
        anyhow::bail!("audio timeline has no positive duration");
    }

    let temporary_output = TemporaryOutput::create(output)?;
    let mut command = Command::new(ffmpeg_bin()?);
    command.args(["-y", "-v", "error", "-nostdin", "-progress", "pipe:1"]);
    for clip in &active_audio_clips {
        command
            .args(["-protocol_whitelist", "file", "-i"])
            .arg(&clip.media_path);
    }

    let mut graph_parts = Vec::new();
    append_audio_mix(&mut graph_parts, &active_audio_clips, timeline_duration, 0);
    command
        .args(["-filter_complex", &graph_parts.join(";")])
        .args(["-map", "[aout]", "-c:a", "pcm_s16le", "-ar", "48000"])
        .arg(temporary_output.path());
    command.stdout(Stdio::piped()).stderr(Stdio::piped());

    run_ffmpeg_export(&mut command, timeline_duration, &cancelled, &progress)?;
    temporary_output.finalize(output)?;
    progress(1.0);
    Ok(())
}

fn append_audio_mix(
    graph_parts: &mut Vec<String>,
    clips: &[&Clip],
    timeline_duration: i64,
    input_offset: usize,
) {
    if clips.is_empty() {
        return;
    }
    let timeline_duration_seconds = timeline_duration as f64 / 1_000_000.0;
    for (index, clip) in clips.iter().enumerate() {
        let input_index = input_offset + index;
        let source_start = clip.source_in as f64 / 1_000_000.0;
        let duration = clip.duration as f64 / 1_000_000.0;
        let delay_samples = (i128::from(clip.timeline_start) * 48_000 + 500_000) / 1_000_000;
        graph_parts.push(format!(
            "[{input_index}:a]atrim=start={source_start:.6}:duration={duration:.6},asetpts=PTS-STARTPTS,volume={:.6},aresample=48000,adelay={delay_samples}S:all=1,apad=whole_dur={timeline_duration_seconds:.6},atrim=duration={timeline_duration_seconds:.6}[a{index}]",
            clip.volume,
        ));
    }
    let audio_inputs = (0..clips.len())
        .map(|index| format!("[a{index}]"))
        .collect::<String>();
    graph_parts.push(format!(
        "{audio_inputs}amix=inputs={}:duration=longest:dropout_transition=0,atrim=duration={timeline_duration_seconds:.6}[aout]",
        clips.len()
    ));
}

fn run_ffmpeg_export(
    command: &mut Command,
    timeline_duration: i64,
    cancelled: &AtomicBool,
    progress: &impl Fn(f32),
) -> Result<()> {
    if cancelled.load(Ordering::Relaxed) {
        anyhow::bail!("export cancelled");
    }
    let mut child = command.spawn().context("could not start ffmpeg export")?;
    let mut stdout = child
        .stdout
        .take()
        .context("missing ffmpeg progress pipe")?;
    let stderr = child.stderr.take().context("missing ffmpeg error pipe")?;
    let stderr_reader = std::thread::spawn(move || read_stderr_tail(stderr));
    let total = timeline_duration.max(1);
    let mut line = String::new();
    let reader = BufReader::new(&mut stdout);
    for line_result in reader.lines() {
        if cancelled.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = stderr_reader.join();
            anyhow::bail!("export cancelled");
        }
        line.clear();
        match line_result {
            Ok(value) => line = value,
            Err(_) => break,
        }
        if let Some(value) = line.strip_prefix("out_time_ms=") {
            if let Ok(microseconds) = value.parse::<i64>() {
                progress((microseconds as f64 / total as f64).clamp(0.0, 1.0) as f32);
            }
        }
    }
    let status = child.wait().context("could not wait for ffmpeg export")?;
    let stderr = stderr_reader
        .join()
        .map_err(|_| anyhow::anyhow!("FFmpeg stderr reader panicked"))?
        .context("could not read FFmpeg stderr")?;
    if !status.success() {
        progress(0.0);
        let detail = stderr.trim();
        if detail.is_empty() {
            anyhow::bail!("ffmpeg export failed with status {status}");
        }
        anyhow::bail!("ffmpeg export failed: {detail}");
    }
    Ok(())
}

fn escape_drawtext(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace(':', "\\:")
        .replace('\'', "\\'")
        .replace('%', "\\%")
}

fn ensure_output_is_not_source(clips: &[&Clip], output: &Path) -> Result<()> {
    for clip in clips {
        crate::media::validate_local_media(&clip.media_path)?;
        if crate::file_identity::same_existing_file(&clip.media_path, output)? {
            anyhow::bail!("export output must not overwrite source media");
        }
    }
    Ok(())
}

#[cfg(unix)]
fn read_stderr_tail(mut reader: impl Read) -> std::io::Result<String> {
    const LIMIT: usize = 16 * 1024;
    let mut tail = Vec::with_capacity(LIMIT);
    let mut chunk = [0u8; 4096];
    loop {
        let length = reader.read(&mut chunk)?;
        if length == 0 {
            break;
        }
        tail.extend_from_slice(&chunk[..length]);
        let excess = tail.len().saturating_sub(LIMIT);
        if excess > 0 {
            tail.drain(..excess);
        }
    }
    Ok(String::from_utf8_lossy(&tail).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subtitle_text_escapes_drawtext_filter_characters() {
        assert_eq!(escape_drawtext("A:B\\C'D%"), "A\\:B\\\\C\\'D\\%");
    }

    #[test]
    fn hardware_detection_returns_only_verified_encoder_support() {
        let encoders = detect_hardware_encoders();
        assert!(
            encoders
                .iter()
                .all(|encoder| *encoder == HardwareEncoder::Nvenc),
            "detector exposed an unsupported encoder"
        );
    }

    #[test]
    fn stderr_capture_keeps_a_bounded_tail() {
        let input = vec![b'x'; 32 * 1024];
        let tail = read_stderr_tail(input.as_slice()).unwrap();
        assert_eq!(tail.len(), 16 * 1024);
        assert!(tail.chars().all(|character| character == 'x'));
    }

    #[cfg(unix)]
    #[test]
    fn rejects_export_through_source_alias() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("source.mp4");
        let alias = directory.path().join("alias.mp4");
        let hard_link = directory.path().join("hard-link.mp4");
        std::fs::write(&source, b"source").unwrap();
        std::os::unix::fs::symlink(&source, &alias).unwrap();
        std::fs::hard_link(&source, &hard_link).unwrap();
        let clip = Clip {
            id: 1,
            media_path: source.clone(),
            track: 0,
            timeline_start: 0,
            source_in: 0,
            duration: 1,
            name: "source".into(),
            volume: 1.0,
            muted: false,
            brightness: 0.0,
            contrast: 1.0,
            rotation_degrees: 0,
        };
        assert!(ensure_output_is_not_source(&[&clip], &alias).is_err());
        assert!(ensure_output_is_not_source(&[&clip], &hard_link).is_err());
    }
}
