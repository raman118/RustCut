use rustcut::export::{export_project, ExportOptions};
use rustcut::media::{inspect, MediaImporter};
use rustcut::model::{Clip, Project, Track, TrackKind};
use rustcut::preview::PreviewDecoder;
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

    let preview = PreviewDecoder::new();
    preview.request(&input, 500_000);
    let preview_deadline = Instant::now() + Duration::from_secs(5);
    let frame = loop {
        if let Some(frame) = preview.try_frame() {
            break frame;
        }
        if let Some(error) = preview.try_error() {
            panic!("preview decode failed: {error}");
        }
        assert!(
            Instant::now() < preview_deadline,
            "preview decode did not finish"
        );
        thread::sleep(Duration::from_millis(5));
    };
    assert_eq!((frame.width, frame.height), (640, 360));
    assert_eq!(frame.pixels.len(), 640 * 360 * 3);
    assert!(frame.pixels.iter().any(|pixel| *pixel != 0));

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
    let audio_clip_id = project.tracks[1].clips[0].id;
    project.clip_mut(audio_clip_id).unwrap().duration = 1_000_000;
    let second_audio_id = project.next_clip_id;
    project.next_clip_id += 1;
    project.tracks.push(Track {
        kind: TrackKind::Audio,
        name: "Audio 2".into(),
        clips: vec![Clip {
            id: second_audio_id,
            media_path: input.clone(),
            track: 2,
            timeline_start: 0,
            source_in: 0,
            duration: 1_000_000,
            name: "Second audio clip".into(),
            volume: 0.5,
            muted: false,
            brightness: 0.0,
            contrast: 1.0,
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
