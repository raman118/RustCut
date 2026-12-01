use rustcut::export::{export_project, ExportOptions};
use rustcut::media::inspect;
use rustcut::model::{Project, TrackKind};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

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
            "format=duration:stream=codec_type,width,height",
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
}
