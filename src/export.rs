use crate::media::ffmpeg_bin;
use crate::model::{Clip, Project, TrackKind};
use anyhow::{Context, Result};
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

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
    let clips: Vec<&Clip> = project
        .tracks
        .iter()
        .filter(|track| track.kind == TrackKind::Video)
        .flat_map(|track| track.clips.iter())
        .collect();
    if clips.is_empty() {
        anyhow::bail!("timeline has no video clips");
    }

    let mut command = Command::new(ffmpeg_bin()?);
    command.args(["-y", "-v", "error", "-nostdin", "-progress", "pipe:1"]);
    for clip in &clips {
        command.arg("-i").arg(&clip.media_path);
    }

    let mut filter = String::new();
    let mut all_have_audio = !clips.is_empty();
    for (index, clip) in clips.iter().enumerate() {
        let start = clip.source_in as f64 / 1_000_000.0;
        let duration = clip.duration as f64 / 1_000_000.0;
        let scale = format!(
            "scale={}:{}:force_original_aspect_ratio=decrease,pad={}:{}:(ow-iw)/2:(oh-ih)/2",
            options.width, options.height, options.width, options.height
        );
        filter.push_str(&format!(
            "[{index}:v]trim=start={start:.6}:duration={duration:.6},setpts=PTS-STARTPTS,{scale},fps={0},format=yuv420p[v{index}];",
            options.fps
        ));
        let clip_has_audio = crate::media::inspect(&clip.media_path)
            .map(|media| media.has_audio)
            .unwrap_or(false);
        all_have_audio &= clip_has_audio;
    }

    if all_have_audio {
        for (index, clip) in clips.iter().enumerate() {
            let start = clip.source_in as f64 / 1_000_000.0;
            let duration = clip.duration as f64 / 1_000_000.0;
            filter.push_str(&format!(
                "[{index}:a]atrim=start={start:.6}:duration={duration:.6},asetpts=PTS-STARTPTS[a{index}];"
            ));
        }
    }

    if clips.len() == 1 {
        filter.push_str("[v0]null[vout]");
        if all_have_audio {
            filter.push_str(";[a0]anull[aout]");
        }
    } else {
        if all_have_audio {
            let mut inputs = String::new();
            for index in 0..clips.len() {
                inputs.push_str(&format!("[v{index}][a{index}]"));
            }
            filter.push_str(&inputs);
            filter.push_str(&format!("concat=n={}:v=1:a=1[vout][aout]", clips.len()));
        } else {
            let mut inputs = String::new();
            for index in 0..clips.len() {
                inputs.push_str(&format!("[v{index}]"));
            }
            filter.push_str(&inputs);
            filter.push_str(&format!("concat=n={}:v=1:a=0[vout]", clips.len()));
        }
    }

    command.args(["-filter_complex", &filter]);
    command.args(["-map", "[vout]"]);
    if all_have_audio {
        command.args(["-map", "[aout]"]);
    }
    command.args(["-c:v", "libx264", "-preset", "medium", "-crf"]);
    command.arg(options.crf.to_string());
    if all_have_audio {
        command.args(["-c:a", "aac", "-b:a", "192k"]);
    }
    command
        .args(["-movflags", "+faststart", "-pix_fmt", "yuv420p"])
        .arg(output);
    command.stdout(Stdio::piped()).stderr(Stdio::piped());

    let mut child = command.spawn().context("could not start ffmpeg export")?;
    let mut stdout = child
        .stdout
        .take()
        .context("missing ffmpeg progress pipe")?;
    let total = clips.iter().map(|clip| clip.duration).sum::<i64>().max(1);
    let mut line = String::new();
    let reader = BufReader::new(&mut stdout);
    for line_result in reader.lines() {
        if cancelled.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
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
    progress(if status.success() { 1.0 } else { 0.0 });
    if !status.success() {
        anyhow::bail!("ffmpeg export failed");
    }
    Ok(())
}
