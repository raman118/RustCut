use rustcut::export::{export_project, ExportOptions};
use rustcut::media::{inspect, MediaImporter};
use rustcut::model::{Clip, Project, TrackKind};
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

#[test]
fn inspect_export_and_project_round_trip() {
    let directory = tempfile::tempdir().unwrap();
    let input = directory.path().join("sample.mp4");
    let input_arg = input.to_string_lossy().into_owned();
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc2=size=320x240:rate=30:duration=2",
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
