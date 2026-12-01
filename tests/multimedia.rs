use rustcut::export::{
    detect_hardware_encoders, export_audio_project, export_project, export_project_with_encoder,
    ExportOptions, HardwareEncoder,
};
use rustcut::media::{inspect, MediaImporter};
use rustcut::model::{Clip, Project, Track, TrackKind};
use rustcut::preview::{PreviewDecoder, PreviewFrame};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

fn ffmpeg(args: &[&str]) {
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-y"])
        .args(args)
        .status()
        .unwrap();
    assert!(status.success());
}

fn decode_preview(
    decoder: &PreviewDecoder,
    path: &Path,
    time_us: i64,
    brightness: f32,
    contrast: f32,
    rotation_degrees: i16,
) -> PreviewFrame {
    decoder.request_with_rotation(path, time_us, brightness, contrast, rotation_degrees);
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(frame) = decoder.try_frame() {
            return frame;
        }
        if let Some(error) = decoder.try_error() {
            panic!("preview decode failed: {error}");
        }
        assert!(Instant::now() < deadline, "preview decode did not finish");
        thread::sleep(Duration::from_millis(5));
    }
}

fn average_pixel_value(pixels: &[u8]) -> f64 {
    pixels.iter().map(|pixel| u64::from(*pixel)).sum::<u64>() as f64 / pixels.len() as f64
}

fn pixel_standard_deviation(pixels: &[u8]) -> f64 {
    let mean = average_pixel_value(pixels);
    (pixels
        .iter()
        .map(|pixel| (f64::from(*pixel) - mean).powi(2))
        .sum::<f64>()
        / pixels.len() as f64)
        .sqrt()
}

fn line_mean_variation(
    pixels: &[u8],
    width: usize,
    bounds: (usize, usize, usize, usize),
    rows: bool,
) -> f64 {
    let (left, top, right, bottom) = bounds;
    let line_count = if rows { bottom - top } else { right - left };
    let pixel_count = if rows { right - left } else { bottom - top };
    let means = (0..line_count)
        .map(|line| {
            let sum = (0..pixel_count)
                .flat_map(|offset| {
                    let (x, y) = if rows {
                        (left + offset, top + line)
                    } else {
                        (left + line, top + offset)
                    };
                    let start = (y * width + x) * 3;
                    pixels[start..start + 3]
                        .iter()
                        .map(|value| u64::from(*value))
                })
                .sum::<u64>();
            sum as f64 / (pixel_count * 3) as f64
        })
        .collect::<Vec<_>>();
    let mean = means.iter().sum::<f64>() / means.len() as f64;
    (means
        .iter()
        .map(|value| (value - mean).powi(2))
        .sum::<f64>()
        / means.len() as f64)
        .sqrt()
}

fn first_rgb_frame(path: &Path) -> Vec<u8> {
    let output = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(path)
        .args(["-frames:v", "1", "-pix_fmt", "rgb24", "-f", "rawvideo", "-"])
        .output()
        .unwrap();
    assert!(output.status.success());
    output.stdout
}

fn rgb_frame_at(path: &Path, start: &str) -> Vec<u8> {
    let output = Command::new("ffmpeg")
        .args(["-v", "error", "-ss", start, "-i"])
        .arg(path)
        .args(["-frames:v", "1", "-pix_fmt", "rgb24", "-f", "rawvideo", "-"])
        .output()
        .unwrap();
    assert!(output.status.success());
    output.stdout
}

fn audio_rms(path: &Path, start: &str) -> f64 {
    let output = Command::new("ffmpeg")
        .args(["-v", "error", "-ss", start, "-t", "0.1", "-i"])
        .arg(path)
        .args([
            "-f",
            "s16le",
            "-acodec",
            "pcm_s16le",
            "-ac",
            "1",
            "-ar",
            "48000",
            "-",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let (chunks, remainder) = output.stdout.as_chunks::<2>();
    assert!(remainder.is_empty());
    let samples: Vec<i16> = chunks
        .iter()
        .map(|bytes| i16::from_le_bytes(*bytes))
        .collect();
    (samples
        .iter()
        .map(|sample| f64::from(*sample).powi(2))
        .sum::<f64>()
        / samples.len() as f64)
        .sqrt()
}

#[test]
fn inspect_export_and_project_round_trip() {
    let directory = tempfile::tempdir().unwrap();
    let input = directory.path().join("sample.mp4");
    let input_arg = input.to_string_lossy().into_owned();
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "nullsrc=size=320x240:rate=30:duration=2,geq=lum='X/W*255':cb=128:cr=128",
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=1000:duration=2",
        "-c:v",
        "libx264",
        "-pix_fmt",
        "yuv420p",
        "-c:a",
        "aac",
        "-shortest",
        &input_arg,
    ]);

    let media = inspect(&input).unwrap();
    assert_eq!(media.width, 320);
    assert_eq!(media.height, 240);
    assert!(media.duration_us >= 1_900_000);
    assert!(media.has_audio);

    let preview = PreviewDecoder::new();
    let frame = decode_preview(&preview, &input, 500_000, 0.0, 1.0, 0);
    assert_eq!((frame.width, frame.height), (640, 360));
    assert_eq!(frame.pixels.len(), 640 * 360 * 3);
    assert!(frame.pixels.iter().any(|pixel| *pixel != 0));
    let brighter = decode_preview(&preview, &input, 500_000, 0.25, 1.0, 0);
    assert!(
        average_pixel_value(&brighter.pixels) > average_pixel_value(&frame.pixels) + 30.0,
        "brightness adjustment did not materially brighten the preview"
    );
    let higher_contrast = decode_preview(&preview, &input, 500_000, 0.0, 1.5, 0);
    let default_deviation = pixel_standard_deviation(&frame.pixels);
    let adjusted_deviation = pixel_standard_deviation(&higher_contrast.pixels);
    assert!(
        adjusted_deviation > default_deviation * 1.1,
        "contrast adjustment did not increase preview contrast: {default_deviation} -> {adjusted_deviation}"
    );
    let rotated_preview = decode_preview(&preview, &input, 500_000, 0.0, 1.0, 90);
    assert_eq!((rotated_preview.width, rotated_preview.height), (640, 360));
    let rotated_preview_rows =
        line_mean_variation(&rotated_preview.pixels, 640, (185, 45, 455, 315), true);
    let rotated_preview_columns =
        line_mean_variation(&rotated_preview.pixels, 640, (185, 45, 455, 315), false);
    assert!(
        rotated_preview_rows > rotated_preview_columns * 2.0,
        "90-degree preview rotation did not turn the horizontal gradient vertical: rows {rotated_preview_rows}, columns {rotated_preview_columns}"
    );

    let mut importer = MediaImporter::new();
    assert_eq!(importer.enqueue([input.clone()]), (1, 0));
    let import_started = Instant::now();
    let imported = loop {
        if let Some(result) = importer.poll().unwrap() {
            break result.result.unwrap();
        }
        assert!(import_started.elapsed() < Duration::from_secs(5));
        thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(imported.width, 320);
    assert_eq!(imported.height, 240);
    assert!(imported.has_audio);

    let mut project = Project::default();
    project.media.push(media.clone());
    project.add_media_clip(&media);
    let clip_id = project.tracks[0].clips[0].id;
    let clip = project.clip_mut(clip_id).unwrap();
    clip.duration = 1_000_000;
    clip.brightness = 0.25;
    let audio_clip_id = project.tracks[1].clips[0].id;
    project.clip_mut(audio_clip_id).unwrap().duration = 500_000;
    let second_audio_id = project.next_clip_id;
    project.next_clip_id += 1;
    project.tracks.push(Track {
        kind: TrackKind::Audio,
        name: "Audio 2".into(),
        clips: vec![Clip {
            id: second_audio_id,
            media_path: input.clone(),
            track: 2,
            timeline_start: 500_000,
            source_in: 0,
            duration: 500_000,
            name: "Second audio clip".into(),
            volume: 0.5,
            muted: false,
            brightness: 0.0,
            contrast: 1.0,
            rotation_degrees: 0,
        }],
    });
    let project_path = directory.path().join("test.rustcut");
    project.save(&project_path).unwrap();
    let loaded = Project::load(&project_path).unwrap();
    assert_eq!(
        loaded
            .tracks
            .iter()
            .filter(|track| track.kind == TrackKind::Video)
            .count(),
        1
    );

    let output = directory.path().join("export.mp4");
    let source_before_export = std::fs::read(&input).unwrap();
    let same_path_error = export_project(
        &loaded,
        &input,
        &ExportOptions {
            width: 320,
            height: 240,
            fps: 30,
            crf: 22,
        },
        Arc::new(AtomicBool::new(false)),
        |_| {},
    )
    .unwrap_err();
    assert!(same_path_error
        .to_string()
        .contains("must not overwrite source media"));
    assert_eq!(std::fs::read(&input).unwrap(), source_before_export);

    #[cfg(unix)]
    {
        let alias = directory.path().join("source-alias.mp4");
        std::os::unix::fs::symlink(&input, &alias).unwrap();
        let alias_error = export_project(
            &loaded,
            &alias,
            &ExportOptions::default(),
            Arc::new(AtomicBool::new(false)),
            |_| {},
        )
        .unwrap_err();
        assert!(alias_error
            .to_string()
            .contains("must not overwrite source media"));
        assert_eq!(std::fs::read(&input).unwrap(), source_before_export);
    }

    export_project(
        &loaded,
        &output,
        &ExportOptions {
            width: 320,
            height: 240,
            fps: 30,
            crf: 22,
        },
        Arc::new(AtomicBool::new(false)),
        |_| {},
    )
    .unwrap();
    assert!(audio_rms(&output, "0.2") > 100.0);
    assert!(audio_rms(&output, "0.7") > 100.0);
    let source_frame = rgb_frame_at(&input, "0.5");
    let exported_frame = rgb_frame_at(&output, "0.5");
    assert!(
        average_pixel_value(&exported_frame) > average_pixel_value(&source_frame) + 30.0,
        "brightness adjustment did not materially brighten the exported frame"
    );
    let mut contrast_project = loaded.clone();
    let contrast_clip = contrast_project.clip_mut(clip_id).unwrap();
    contrast_clip.brightness = 0.0;
    contrast_clip.contrast = 1.5;
    let contrast_output = directory.path().join("contrast-export.mp4");
    export_project(
        &contrast_project,
        &contrast_output,
        &ExportOptions {
            width: 320,
            height: 240,
            fps: 30,
            crf: 22,
        },
        Arc::new(AtomicBool::new(false)),
        |_| {},
    )
    .unwrap();
    let contrast_frame = first_rgb_frame(&contrast_output);
    assert!(
        pixel_standard_deviation(&contrast_frame) > pixel_standard_deviation(&source_frame) * 1.1,
        "contrast adjustment did not increase export contrast"
    );
    let mut rotated_project = loaded.clone();
    let rotated_clip = rotated_project.clip_mut(clip_id).unwrap();
    rotated_clip.brightness = 0.0;
    rotated_clip.contrast = 1.0;
    rotated_clip.rotation_degrees = 90;
    let rotated_output = directory.path().join("rotated-export.mp4");
    export_project(
        &rotated_project,
        &rotated_output,
        &ExportOptions {
            width: 320,
            height: 240,
            fps: 30,
            crf: 22,
        },
        Arc::new(AtomicBool::new(false)),
        |_| {},
    )
    .unwrap();
    let rotated_dimensions = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height",
            "-of",
            "csv=s=x:p=0",
        ])
        .arg(&rotated_output)
        .output()
        .unwrap();
    assert!(rotated_dimensions.status.success());
    assert_eq!(
        String::from_utf8_lossy(&rotated_dimensions.stdout).trim(),
        "320x240"
    );
    let rotated_frame = first_rgb_frame(&rotated_output);
    assert!(
        line_mean_variation(&rotated_frame, 320, (70, 30, 250, 210), true)
            > line_mean_variation(&rotated_frame, 320, (70, 30, 250, 210), false) * 2.0,
        "90-degree export rotation did not turn the horizontal gradient vertical"
    );
    let status = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration:stream=codec_type,codec_name,width,height,avg_frame_rate",
            "-of",
            "json",
        ])
        .arg(&output)
        .output()
        .unwrap();
    assert!(status.status.success());
    let json: serde_json::Value = serde_json::from_slice(&status.stdout).unwrap();
    assert!(json["streams"]
        .as_array()
        .unwrap()
        .iter()
        .any(|stream| stream["codec_type"] == "video"));
    assert!(json["streams"]
        .as_array()
        .unwrap()
        .iter()
        .any(|stream| stream["codec_type"] == "audio"));
    let streams = json["streams"].as_array().unwrap();
    let video = streams
        .iter()
        .find(|stream| stream["codec_type"] == "video")
        .unwrap();
    assert_eq!(video["codec_name"], "h264");
    assert_eq!(video["width"], 320);
    assert_eq!(video["height"], 240);
    assert_eq!(video["avg_frame_rate"], "30/1");
    let audio = streams
        .iter()
        .find(|stream| stream["codec_type"] == "audio")
        .unwrap();
    assert_eq!(audio["codec_name"], "aac");
    let duration = json["format"]["duration"]
        .as_str()
        .unwrap()
        .parse::<f64>()
        .unwrap();
    assert!((0.9..=1.1).contains(&duration), "duration was {duration}s");

    let decode = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(&output)
        .args(["-f", "null", "-"])
        .status()
        .unwrap();
    assert!(decode.success());
    assert_eq!(std::fs::read(&input).unwrap(), source_before_export);
}

#[test]
fn subtitle_text_is_burned_into_export() {
    let directory = tempfile::tempdir().unwrap();
    let input = directory.path().join("subtitle-source.mp4");
    let input_arg = input.to_string_lossy().into_owned();
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "color=c=black:size=320x240:rate=30:duration=2",
        "-c:v",
        "libx264",
        "-pix_fmt",
        "yuv420p",
        &input_arg,
    ]);

    let media = inspect(&input).unwrap();
    let mut project = Project::default();
    project.media.push(media.clone());
    project.add_media_clip(&media);
    let clip = project.clip_mut(project.tracks[0].clips[0].id).unwrap();
    clip.duration = 2_000_000;
    project
        .add_text_clip("RustCut Subtitle".into(), 250_000)
        .unwrap();

    let output = directory.path().join("subtitle-export.mp4");
    export_project(
        &project,
        &output,
        &ExportOptions {
            width: 320,
            height: 240,
            fps: 30,
            crf: 18,
        },
        Arc::new(AtomicBool::new(false)),
        |_| {},
    )
    .unwrap();

    let probe = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration:stream=codec_type,codec_name,width,height",
            "-of",
            "json",
        ])
        .arg(&output)
        .output()
        .unwrap();
    assert!(probe.status.success());
    let json: serde_json::Value = serde_json::from_slice(&probe.stdout).unwrap();
    let video = json["streams"]
        .as_array()
        .unwrap()
        .iter()
        .find(|stream| stream["codec_type"] == "video")
        .unwrap();
    assert_eq!(video["codec_name"], "h264");
    assert_eq!(video["width"], 320);
    assert_eq!(video["height"], 240);
    let source_frame = rgb_frame_at(&input, "0.5");
    let exported_frame = rgb_frame_at(&output, "0.5");
    let bright_caption_pixels = |frame: &[u8]| {
        frame
            .as_chunks::<3>()
            .0
            .iter()
            .enumerate()
            .filter_map(|(index, pixel)| {
                let y = index / 320;
                let mean = pixel.iter().map(|value| f64::from(*value)).sum::<f64>() / 3.0;
                ((170..=220).contains(&y) && mean > 100.0).then_some(())
            })
            .count()
    };
    let source_caption = bright_caption_pixels(&source_frame);
    let exported_caption = bright_caption_pixels(&exported_frame);
    assert!(
        exported_caption > source_caption + 20,
        "caption did not brighten the lower frame: {source_caption} -> {exported_caption}"
    );
}

#[test]
fn verified_nvenc_export_is_used_when_available() {
    let encoders = detect_hardware_encoders();
    let Some(encoder) = encoders
        .iter()
        .find(|encoder| **encoder == HardwareEncoder::Nvenc)
        .copied()
    else {
        return;
    };

    let directory = tempfile::tempdir().unwrap();
    let input = directory.path().join("hardware-source.mp4");
    let input_arg = input.to_string_lossy().into_owned();
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc=size=320x240:rate=30:duration=1",
        "-c:v",
        "libx264",
        "-pix_fmt",
        "yuv420p",
        &input_arg,
    ]);

    let media = inspect(&input).unwrap();
    let mut project = Project::default();
    project.media.push(media.clone());
    project.add_media_clip(&media);
    let clip = project.clip_mut(project.tracks[0].clips[0].id).unwrap();
    clip.duration = 1_000_000;
    let output = directory.path().join("hardware-export.mp4");
    export_project_with_encoder(
        &project,
        &output,
        &ExportOptions {
            width: 320,
            height: 240,
            fps: 30,
            crf: 18,
        },
        Some(encoder),
        Arc::new(AtomicBool::new(false)),
        |_| {},
    )
    .unwrap();

    let probe = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=codec_name,width,height",
            "-of",
            "csv=p=0",
        ])
        .arg(&output)
        .output()
        .unwrap();
    assert!(probe.status.success());
    assert_eq!(
        String::from_utf8_lossy(&probe.stdout).trim(),
        "h264,320,240"
    );
}

#[test]
fn export_cancellation_stops_encoder_and_preserves_source() {
    let directory = tempfile::tempdir().unwrap();
    let input = directory.path().join("cancel-source.mp4");
    let input_arg = input.to_string_lossy().into_owned();
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc=size=320x240:rate=30:duration=5",
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=440:duration=5",
        "-c:v",
        "libx264",
        "-pix_fmt",
        "yuv420p",
        "-c:a",
        "aac",
        "-shortest",
        &input_arg,
    ]);

    let media = inspect(&input).unwrap();
    let mut project = Project::default();
    project.media.push(media.clone());
    project.add_media_clip(&media);
    let clip = project.clip_mut(project.tracks[0].clips[0].id).unwrap();
    clip.duration = 5_000_000;

    let source_before = std::fs::read(&input).unwrap();
    let output = directory.path().join("cancelled-export.mp4");
    let cancelled = Arc::new(AtomicBool::new(false));
    let cancel_flag = cancelled.clone();
    let worker = thread::spawn({
        let project = project.clone();
        let output = output.clone();
        move || {
            export_project(
                &project,
                &output,
                &ExportOptions {
                    width: 320,
                    height: 240,
                    fps: 30,
                    crf: 18,
                },
                cancel_flag,
                |_| {},
            )
        }
    });
    thread::sleep(Duration::from_millis(150));
    cancelled.store(true, std::sync::atomic::Ordering::Relaxed);

    let deadline = Instant::now() + Duration::from_secs(5);
    let mut joined = None;
    while Instant::now() < deadline {
        if worker.is_finished() {
            joined = Some(worker.join().unwrap());
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    let result = joined.expect("cancelled export worker did not stop");
    assert!(result.is_err());
    assert!(result.unwrap_err().to_string().contains("cancelled"));
    assert!(!output.exists(), "cancelled export must not finalize");
    assert_eq!(std::fs::read(&input).unwrap(), source_before);
    assert!(
        std::fs::read_dir(directory.path())
            .unwrap()
            .all(|entry| !entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .contains(".rustcut-export-")),
        "cancelled export left a temporary output"
    );
}

#[test]
fn export_rejects_network_media_paths() {
    let mut project = Project::default();
    project.tracks[0].clips.push(Clip {
        id: 1,
        media_path: "https://example.invalid/video.mp4".into(),
        track: 0,
        timeline_start: 0,
        source_in: 0,
        duration: 1_000_000,
        name: "remote".into(),
        volume: 1.0,
        muted: false,
        brightness: 0.0,
        contrast: 1.0,
        rotation_degrees: 0,
    });

    let error = export_project(
        &project,
        std::path::Path::new("output.mp4"),
        &ExportOptions::default(),
        Arc::new(AtomicBool::new(false)),
        |_| {},
    )
    .unwrap_err();
    assert!(error.to_string().contains("network media URLs"));
}

#[test]
fn audio_only_export_mixes_timeline_audio_to_wav() {
    let directory = tempfile::tempdir().unwrap();
    let input = directory.path().join("tone.wav");
    let input_arg = input.to_string_lossy().into_owned();
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=440:duration=1",
        "-c:a",
        "pcm_s16le",
        &input_arg,
    ]);

    let media = inspect(&input).unwrap();
    assert!(media.has_audio);
    let mut project = Project::default();
    project.media.push(media.clone());
    project.add_media_clip(&media);
    let first = &mut project.tracks[1].clips[0];
    first.duration = 1_000_000;
    first.volume = 0.5;
    let mut second = first.clone();
    second.id = project.next_clip_id;
    project.next_clip_id += 1;
    second.track = 2;
    second.timeline_start = 500_000;
    second.volume = 1.0;
    project.tracks.push(Track {
        kind: TrackKind::Audio,
        name: "Audio 2".into(),
        clips: vec![second],
    });

    let output = directory.path().join("audio-only.wav");
    let source_before_export = std::fs::read(&input).unwrap();
    export_audio_project(&project, &output, Arc::new(AtomicBool::new(false)), |_| {}).unwrap();
    assert_eq!(std::fs::read(&input).unwrap(), source_before_export);

    let probe = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration:stream=codec_type,codec_name,sample_rate",
            "-of",
            "json",
        ])
        .arg(&output)
        .output()
        .unwrap();
    assert!(probe.status.success());
    let json: serde_json::Value = serde_json::from_slice(&probe.stdout).unwrap();
    let streams = json["streams"].as_array().unwrap();
    assert_eq!(streams.len(), 1);
    assert_eq!(streams[0]["codec_type"], "audio");
    assert_eq!(streams[0]["codec_name"], "pcm_s16le");
    assert_eq!(streams[0]["sample_rate"], "48000");
    let duration = json["format"]["duration"]
        .as_str()
        .unwrap()
        .parse::<f64>()
        .unwrap();
    assert!(
        (1.45..=1.55).contains(&duration),
        "duration was {duration}s"
    );
    for start in ["0.2", "0.7", "1.2"] {
        let rms = audio_rms(&output, start);
        assert!(
            rms > 100.0,
            "audio at {start}s was unexpectedly silent: {rms}"
        );
    }
    let output_before_failure = std::fs::read(&output).unwrap();
    let mut invalid_project = project.clone();
    invalid_project.tracks[1].clips[0].volume = 3.0;
    assert!(export_audio_project(
        &invalid_project,
        &output,
        Arc::new(AtomicBool::new(false)),
        |_| {},
    )
    .is_err());
    assert_eq!(std::fs::read(&output).unwrap(), output_before_failure);
    let error = export_audio_project(&project, &output, Arc::new(AtomicBool::new(true)), |_| {})
        .unwrap_err();
    assert!(error.to_string().contains("export cancelled"));
    assert_eq!(std::fs::read(&output).unwrap(), output_before_failure);
    assert_eq!(std::fs::read_dir(&directory).unwrap().count(), 2);

    let mut all_muted_project = project.clone();
    for track in &mut all_muted_project.tracks {
        for clip in &mut track.clips {
            clip.muted = true;
        }
    }
    let error = export_audio_project(
        &all_muted_project,
        &output,
        Arc::new(AtomicBool::new(false)),
        |_| {},
    )
    .unwrap_err();
    assert!(error.to_string().contains("no unmuted audio clips"));
    assert_eq!(std::fs::read(&output).unwrap(), output_before_failure);
}

#[test]
fn export_preserves_video_gaps_and_rejects_overlaps() {
    let directory = tempfile::tempdir().unwrap();
    let input = directory.path().join("silent.mp4");
    let input_arg = input.to_string_lossy().into_owned();
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc2=size=160x120:rate=24:duration=1",
        "-c:v",
        "libx264",
        "-pix_fmt",
        "yuv420p",
        &input_arg,
    ]);

    let media = inspect(&input).unwrap();
    assert!(!media.has_audio);
    let mut project = Project::default();
    project.media.push(media.clone());
    project.add_media_clip(&media);
    project.add_media_clip(&media);
    project.tracks[0].clips[1].timeline_start = 2_000_000;

    let output = directory.path().join("gapped.mp4");
    std::fs::write(&output, b"previous export").unwrap();
    export_project(
        &project,
        &output,
        &ExportOptions {
            width: 160,
            height: 120,
            fps: 24,
            crf: 24,
        },
        Arc::new(AtomicBool::new(false)),
        |_| {},
    )
    .unwrap();

    let probe = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
        ])
        .arg(&output)
        .output()
        .unwrap();
    assert!(probe.status.success());
    let duration = String::from_utf8_lossy(&probe.stdout)
        .trim()
        .parse::<f64>()
        .unwrap();
    assert!((2.9..=3.1).contains(&duration), "duration was {duration}s");

    let gap_frame = Command::new("ffmpeg")
        .args(["-v", "error", "-ss", "1.5", "-i"])
        .arg(&output)
        .args(["-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
        .output()
        .unwrap();
    assert!(gap_frame.status.success());
    assert!(!gap_frame.stdout.is_empty());
    assert!(
        gap_frame.stdout.iter().all(|value| *value <= 4),
        "timeline gap frame was not black"
    );

    project.tracks[0].clips[1].timeline_start = 500_000;
    let error = export_project(
        &project,
        &directory.path().join("overlap.mp4"),
        &ExportOptions {
            width: 160,
            height: 120,
            fps: 24,
            crf: 24,
        },
        Arc::new(AtomicBool::new(false)),
        |_| {},
    )
    .unwrap_err();
    assert!(error.to_string().contains("overlapping video clips"));

    let mut second_video_track = project.clone();
    let mut extra_clip = second_video_track.tracks[0].clips[0].clone();
    extra_clip.id = 99;
    extra_clip.track = second_video_track.tracks.len();
    second_video_track.tracks.push(Track {
        kind: TrackKind::Video,
        name: "Video 2".into(),
        clips: vec![extra_clip],
    });
    let error = export_project(
        &second_video_track,
        &directory.path().join("multiple-video-tracks.mp4"),
        &ExportOptions {
            width: 160,
            height: 120,
            fps: 24,
            crf: 24,
        },
        Arc::new(AtomicBool::new(false)),
        |_| {},
    )
    .unwrap_err();
    assert!(error.to_string().contains("one video track"));

    project.tracks[0].clips[1].timeline_start = 2_000_000;
    let existing_output = directory.path().join("existing.unknownformat");
    std::fs::write(&existing_output, b"previous export").unwrap();
    let error = export_project(
        &project,
        &existing_output,
        &ExportOptions {
            width: 160,
            height: 120,
            fps: 24,
            crf: 24,
        },
        Arc::new(AtomicBool::new(false)),
        |_| {},
    )
    .unwrap_err();
    assert!(error.to_string().contains("ffmpeg export failed"));
    assert_eq!(std::fs::read(&existing_output).unwrap(), b"previous export");
    assert!(!std::fs::read_dir(directory.path())
        .unwrap()
        .filter_map(Result::ok)
        .any(|entry| entry
            .file_name()
            .to_string_lossy()
            .starts_with(".rustcut-export-")));
}
