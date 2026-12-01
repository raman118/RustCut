use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub type Tick = i64;
pub const TICK: Tick = 1_000_000;
static SAVE_TEMP_ID: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum TrackKind {
    Video,
    Audio,
    Subtitle,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MediaInfo {
    pub path: PathBuf,
    pub name: String,
    pub duration_us: Tick,
    pub width: u32,
    pub height: u32,
    pub frame_rate: Option<Rational>,
    pub has_audio: bool,
    pub thumbnail: Option<PathBuf>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Rational {
    pub numerator: i32,
    pub denominator: i32,
}

impl Rational {
    pub fn fps(&self) -> f64 {
        if self.denominator == 0 {
            0.0
        } else {
            self.numerator as f64 / self.denominator as f64
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Clip {
    pub id: u64,
    pub media_path: PathBuf,
    pub track: usize,
    pub timeline_start: Tick,
    pub source_in: Tick,
    pub duration: Tick,
    pub name: String,
    pub volume: f32,
    pub muted: bool,
    pub brightness: f32,
    pub contrast: f32,
    #[serde(default)]
    pub rotation_degrees: i16,
}

impl Clip {
    pub fn timeline_end(&self) -> Tick {
        self.timeline_start.saturating_add(self.duration)
    }

    pub fn source_end(&self) -> Tick {
        self.source_in.saturating_add(self.duration)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Track {
    pub kind: TrackKind,
    pub name: String,
    pub clips: Vec<Clip>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Project {
    pub version: u32,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub frame_rate: Rational,
    pub tracks: Vec<Track>,
    pub media: Vec<MediaInfo>,
    pub next_clip_id: u64,
    pub current_path: Option<PathBuf>,
}

impl Default for Project {
    fn default() -> Self {
        Self {
            version: 1,
            name: "Untitled Project".into(),
            width: 1920,
            height: 1080,
            frame_rate: Rational {
                numerator: 30,
                denominator: 1,
            },
            tracks: vec![
                Track {
                    kind: TrackKind::Video,
                    name: "Video 1".into(),
                    clips: vec![],
                },
                Track {
                    kind: TrackKind::Audio,
                    name: "Audio 1".into(),
                    clips: vec![],
                },
            ],
            media: vec![],
            next_clip_id: 1,
            current_path: None,
        }
    }
}

impl Project {
    pub fn recovery_path() -> Result<PathBuf> {
        let data_home = if let Some(path) = std::env::var_os("XDG_DATA_HOME") {
            PathBuf::from(path)
        } else if let Some(home) = std::env::var_os("HOME") {
            PathBuf::from(home).join(".local/share")
        } else {
            anyhow::bail!("could not locate a user data directory");
        };
        Ok(data_home.join("rustcut").join("recovery.rustcut"))
    }

    pub fn save_recovery(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).with_context(|| {
                format!("could not create recovery directory {}", parent.display())
            })?;
        }
        self.save(path)
    }

    pub fn clear_recovery(path: &Path) -> Result<()> {
        match std::fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error).with_context(|| format!("could not clear {}", path.display())),
        }
    }

    pub fn add_track(&mut self, kind: TrackKind) -> usize {
        let number = self
            .tracks
            .iter()
            .filter(|track| track.kind == kind)
            .count()
            + 1;
        let name = match kind {
            TrackKind::Video => format!("Video {number}"),
            TrackKind::Audio => format!("Audio {number}"),
            TrackKind::Subtitle => format!("Captions {number}"),
        };
        let index = self.tracks.len();
        self.tracks.push(Track {
            kind,
            name,
            clips: vec![],
        });
        index
    }

    pub fn delete_track(&mut self, index: usize) -> bool {
        if index >= self.tracks.len() || self.tracks.len() == 1 {
            return false;
        }
        self.tracks.remove(index);
        true
    }

    pub fn add_text_clip(&mut self, text: String, timeline_start: Tick) -> Option<u64> {
        if text.trim().is_empty() || timeline_start < 0 {
            return None;
        }
        let track_index = self
            .tracks
            .iter()
            .position(|track| track.kind == TrackKind::Subtitle)
            .unwrap_or_else(|| self.add_track(TrackKind::Subtitle));
        let duration = 3 * TICK;
        let id = self.next_clip_id;
        self.next_clip_id = self.next_clip_id.checked_add(1)?;
        let clip = Clip {
            id,
            media_path: PathBuf::new(),
            track: track_index,
            timeline_start,
            source_in: 0,
            duration,
            name: text,
            volume: 1.0,
            muted: false,
            brightness: 0.0,
            contrast: 1.0,
            rotation_degrees: 0,
        };
        self.tracks[track_index].clips.push(clip);
        Some(id)
    }

    pub fn relink_media(&mut self, old_path: &Path, new_path: &Path) -> bool {
        if old_path == new_path {
            return false;
        }
        let mut changed = false;
        for media in &mut self.media {
            if media.path == old_path {
                media.path = new_path.to_path_buf();
                changed = true;
            }
        }
        for track in &mut self.tracks {
            for clip in &mut track.clips {
                if clip.media_path == old_path {
                    clip.media_path = new_path.to_path_buf();
                    changed = true;
                }
            }
        }
        changed
    }

    pub fn duration(&self) -> Tick {
        self.tracks
            .iter()
            .flat_map(|t| &t.clips)
            .map(Clip::timeline_end)
            .max()
            .unwrap_or(0)
    }

    pub fn add_media_clip(&mut self, media: &MediaInfo) {
        if media.width == 0 {
            let track = 1;
            self.add_clip_to_track(track, media, media.duration_us.max(TICK));
            return;
        }
        let duration = media.duration_us.max(TICK);
        let video_track = 0;
        self.add_clip_to_track(video_track, media, duration);
        if media.has_audio {
            let audio_track = 1;
            self.add_clip_to_track(audio_track, media, duration);
        }
    }

    fn add_clip_to_track(&mut self, track: usize, media: &MediaInfo, duration: Tick) {
        let start = self.tracks[track]
            .clips
            .iter()
            .map(Clip::timeline_end)
            .max()
            .unwrap_or(0);
        let clip = Clip {
            id: self.next_clip_id,
            media_path: media.path.clone(),
            track,
            timeline_start: start,
            source_in: 0,
            duration,
            name: media.name.clone(),
            volume: 1.0,
            muted: false,
            brightness: 0.0,
            contrast: 1.0,
            rotation_degrees: 0,
        };
        self.next_clip_id += 1;
        self.tracks[track].clips.push(clip);
    }

    pub fn split_clip(&mut self, clip_id: u64, timeline_tick: Tick) -> bool {
        for track in &mut self.tracks {
            if let Some(index) = track.clips.iter().position(|c| c.id == clip_id) {
                let clip = track.clips[index].clone();
                let relative = timeline_tick - clip.timeline_start;
                if relative <= 0 || relative >= clip.duration {
                    return false;
                }
                let mut right = clip.clone();
                right.id = self.next_clip_id;
                right.timeline_start = timeline_tick;
                right.source_in = clip.source_in + relative;
                right.duration = clip.duration - relative;

                self.next_clip_id += 1;
                track.clips[index].duration = relative;
                track.clips.insert(index + 1, right);
                return true;
            }
        }
        false
    }

    pub fn move_clip(&mut self, clip_id: u64, timeline_start: Tick) -> bool {
        if timeline_start < 0 {
            return false;
        }
        let Some(original) = self
            .tracks
            .iter()
            .flat_map(|track| &track.clips)
            .find(|clip| clip.id == clip_id)
            .cloned()
        else {
            return false;
        };
        if original.duration <= 0 || timeline_start.checked_add(original.duration).is_none() {
            return false;
        }
        let Some(clip) = self.clip_mut(clip_id) else {
            return false;
        };
        if clip.timeline_start == timeline_start {
            return false;
        }
        clip.timeline_start = timeline_start;
        true
    }

    pub fn trim_clip_left(&mut self, clip_id: u64, timeline_start: Tick) -> bool {
        let Some(original) = self
            .tracks
            .iter()
            .flat_map(|track| &track.clips)
            .find(|clip| clip.id == clip_id)
            .cloned()
        else {
            return false;
        };
        let Some(delta) = timeline_start.checked_sub(original.timeline_start) else {
            return false;
        };
        let Some(source_in) = original.source_in.checked_add(delta) else {
            return false;
        };
        let Some(duration) = original.duration.checked_sub(delta) else {
            return false;
        };
        if timeline_start < 0
            || source_in < 0
            || duration <= 0
            || source_in.checked_add(duration).is_none()
            || timeline_start.checked_add(duration).is_none()
        {
            return false;
        }

        let Some(clip) = self.clip_mut(clip_id) else {
            return false;
        };
        clip.timeline_start = timeline_start;
        clip.source_in = source_in;
        clip.duration = duration;
        true
    }

    pub fn trim_clip_right(&mut self, clip_id: u64, timeline_end: Tick) -> bool {
        let Some(original) = self
            .tracks
            .iter()
            .flat_map(|track| &track.clips)
            .find(|clip| clip.id == clip_id)
            .cloned()
        else {
            return false;
        };
        let Some(duration) = timeline_end.checked_sub(original.timeline_start) else {
            return false;
        };
        let Some(source_end) = original.source_in.checked_add(duration) else {
            return false;
        };
        let Some(original_source_end) = original.source_in.checked_add(original.duration) else {
            return false;
        };
        if duration <= 0 || original.source_in < 0 {
            return false;
        }
        let source_duration = self
            .media
            .iter()
            .find(|media| media.path == original.media_path)
            .map(|media| media.duration_us)
            .filter(|duration| *duration > 0);
        if source_duration
            .map(|source_duration| source_end > source_duration)
            .unwrap_or(source_end > original_source_end)
        {
            return false;
        }

        let Some(clip) = self.clip_mut(clip_id) else {
            return false;
        };
        clip.duration = duration;
        true
    }

    pub fn delete_clip(&mut self, clip_id: u64) -> bool {
        let exists = self
            .tracks
            .iter()
            .any(|track| track.clips.iter().any(|clip| clip.id == clip_id));
        if !exists {
            return false;
        }
        for track in &mut self.tracks {
            track.clips.retain(|c| c.id != clip_id);
        }
        true
    }

    pub fn ripple_delete_clip(&mut self, clip_id: u64) -> bool {
        for track in &mut self.tracks {
            let Some(index) = track.clips.iter().position(|clip| clip.id == clip_id) else {
                continue;
            };
            let clip = &track.clips[index];
            let Some(end) = clip.timeline_start.checked_add(clip.duration) else {
                return false;
            };
            if clip.timeline_start < 0 || clip.duration <= 0 {
                return false;
            }
            let duration = clip.duration;
            track.clips.remove(index);
            for following in &mut track.clips {
                if following.timeline_start >= end {
                    following.timeline_start -= duration;
                }
            }
            return true;
        }
        false
    }

    pub fn duplicate_clip(&mut self, clip_id: u64) -> Option<u64> {
        let original = self
            .tracks
            .iter()
            .flat_map(|track| &track.clips)
            .find(|clip| clip.id == clip_id)?
            .clone();
        let timeline_start = original.timeline_start.checked_add(original.duration)?;
        let duplicate_id = self.next_clip_id;
        let next_clip_id = duplicate_id.checked_add(1)?;
        if original.timeline_start < 0 || original.duration <= 0 {
            return None;
        }
        let track = self
            .tracks
            .iter_mut()
            .find(|track| track.clips.iter().any(|clip| clip.id == clip_id))?;
        let index = track.clips.iter().position(|clip| clip.id == clip_id)?;
        let mut duplicate = original;
        duplicate.id = duplicate_id;
        duplicate.timeline_start = timeline_start;
        self.next_clip_id = next_clip_id;
        track.clips.insert(index + 1, duplicate);
        Some(duplicate_id)
    }

    pub fn clip_mut(&mut self, clip_id: u64) -> Option<&mut Clip> {
        self.tracks
            .iter_mut()
            .flat_map(|track| track.clips.iter_mut())
            .find(|clip| clip.id == clip_id)
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        for source_path in self.media.iter().map(|media| &media.path).chain(
            self.tracks
                .iter()
                .flat_map(|track| track.clips.iter().map(|clip| &clip.media_path)),
        ) {
            if crate::file_identity::same_existing_file(source_path, path)? {
                anyhow::bail!("project path must not overwrite source media");
            }
        }

        let json = serde_json::to_vec_pretty(self)?;
        let file_name = path
            .file_name()
            .context("project path must include a file name")?;
        let parent = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let mut temporary_name = std::ffi::OsString::from(".");
        temporary_name.push(file_name);
        temporary_name.push(format!(
            ".{}.{}.tmp",
            std::process::id(),
            SAVE_TEMP_ID.fetch_add(1, Ordering::Relaxed)
        ));
        let temporary_path = parent.join(temporary_name);
        let mut temporary_file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary_path)
            .with_context(|| {
                format!(
                    "could not create temporary project file {}",
                    temporary_path.display()
                )
            })?;

        if let Err(error) = temporary_file
            .write_all(&json)
            .and_then(|()| temporary_file.sync_all())
        {
            drop(temporary_file);
            let _ = std::fs::remove_file(&temporary_path);
            return Err(error).context("could not write temporary project file");
        }
        drop(temporary_file);
        if let Err(error) = std::fs::rename(&temporary_path, path) {
            let _ = std::fs::remove_file(&temporary_path);
            return Err(error)
                .with_context(|| format!("could not save project to {}", path.display()));
        }
        Ok(())
    }

    pub fn load(path: &std::path::Path) -> anyhow::Result<Self> {
        let json = std::fs::read(path)?;
        let project: Self = serde_json::from_slice(&json)?;
        if project.version != 1 {
            anyhow::bail!("unsupported project version {}", project.version);
        }
        Ok(project)
    }

    pub fn snap(&self, tick: Tick) -> Tick {
        const SNAP_US: Tick = 100_000;
        let mut candidates = vec![0];
        for track in &self.tracks {
            for clip in &track.clips {
                candidates.push(clip.timeline_start);
                candidates.push(clip.timeline_end());
            }
        }
        candidates
            .into_iter()
            .min_by_key(|candidate| (tick - *candidate).abs())
            .filter(|candidate| (tick - *candidate).abs() <= SNAP_US)
            .unwrap_or(tick)
    }
}

#[derive(Default)]
pub struct History {
    undo: Vec<Project>,
    redo: Vec<Project>,
}

impl History {
    pub fn push(&mut self, project: &Project) {
        self.undo.push(project.clone());
        if self.undo.len() > 100 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    pub fn undo(&mut self, project: &mut Project) -> bool {
        if let Some(previous) = self.undo.pop() {
            self.redo.push(project.clone());
            *project = previous;
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self, project: &mut Project) -> bool {
        if let Some(next) = self.redo.pop() {
            self.undo.push(project.clone());
            *project = next;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_preserves_source_timing() {
        let mut project = Project::default();
        let media = MediaInfo {
            path: "test.mp4".into(),
            name: "test.mp4".into(),
            duration_us: 10 * TICK,
            width: 1920,
            height: 1080,
            frame_rate: Some(Rational {
                numerator: 30,
                denominator: 1,
            }),
            has_audio: false,
            thumbnail: None,
        };
        project.media.push(media.clone());
        project.add_media_clip(&media);
        let id = project.tracks[0].clips[0].id;
        assert!(project.split_clip(id, 4 * TICK));
        assert_eq!(project.tracks[0].clips.len(), 2);
        assert_eq!(project.tracks[0].clips[0].duration, 4 * TICK);
        assert_eq!(project.tracks[0].clips[1].source_in, 4 * TICK);
        assert_eq!(project.tracks[0].clips[1].timeline_start, 4 * TICK);
    }

    #[test]
    fn ripple_delete_shifts_only_later_clips_on_the_same_track() {
        let mut project = project_with_video_clip();
        let removed_id = project.tracks[0].clips[0].id;
        {
            let clip = project.clip_mut(removed_id).unwrap();
            clip.timeline_start = 2 * TICK;
            clip.duration = 2 * TICK;
        }
        let mut overlapping = project.tracks[0].clips[0].clone();
        overlapping.id = project.next_clip_id;
        project.next_clip_id += 1;
        overlapping.timeline_start = 3 * TICK;
        overlapping.duration = TICK;
        let mut following = overlapping.clone();
        following.id = project.next_clip_id;
        project.next_clip_id += 1;
        following.timeline_start = 6 * TICK;
        following.source_in = 4 * TICK;
        following.duration = TICK;
        project.tracks[0].clips.extend([overlapping, following]);
        let mut other_track = project.tracks[0].clips[0].clone();
        other_track.id = project.next_clip_id;
        project.next_clip_id += 1;
        other_track.track = 1;
        other_track.timeline_start = 8 * TICK;
        project.tracks[1].clips.push(other_track);

        let mut history = History::default();
        history.push(&project);
        assert!(project.ripple_delete_clip(removed_id));
        assert!(project.clip_mut(removed_id).is_none());
        assert_eq!(project.tracks[0].clips[0].timeline_start, 3 * TICK);
        assert_eq!(project.tracks[0].clips[1].timeline_start, 4 * TICK);
        assert_eq!(project.tracks[1].clips[0].timeline_start, 8 * TICK);

        assert!(history.undo(&mut project));
        assert_eq!(project.tracks[0].clips[0].timeline_start, 2 * TICK);
        assert_eq!(project.tracks[0].clips[2].timeline_start, 6 * TICK);
        assert!(history.redo(&mut project));
        assert!(project.clip_mut(removed_id).is_none());
        assert_eq!(project.tracks[0].clips[1].timeline_start, 4 * TICK);
    }

    #[test]
    fn duplicate_clip_preserves_source_properties_and_undoes() {
        let mut project = project_with_video_clip();
        let source_id = project.tracks[0].clips[0].id;
        {
            let source = project.clip_mut(source_id).unwrap();
            source.volume = 0.75;
            source.muted = true;
            source.brightness = 0.25;
            source.contrast = 1.5;
        }
        let next_id = project.next_clip_id;
        let mut history = History::default();
        history.push(&project);

        let duplicate_id = project.duplicate_clip(source_id).unwrap();
        assert_eq!(duplicate_id, next_id);
        assert_eq!(project.tracks[0].clips.len(), 2);
        let source = &project.tracks[0].clips[0];
        let duplicate = &project.tracks[0].clips[1];
        assert_eq!(duplicate.timeline_start, source.timeline_end());
        assert_eq!(duplicate.source_in, source.source_in);
        assert_eq!(duplicate.duration, source.duration);
        assert_eq!(duplicate.media_path, source.media_path);
        assert_eq!(duplicate.volume, source.volume);
        assert_eq!(duplicate.muted, source.muted);
        assert_eq!(duplicate.brightness, source.brightness);
        assert_eq!(duplicate.contrast, source.contrast);

        assert!(history.undo(&mut project));
        assert_eq!(project.tracks[0].clips.len(), 1);
        assert_eq!(project.next_clip_id, next_id);
        assert!(history.redo(&mut project));
        assert_eq!(project.tracks[0].clips.len(), 2);
        assert_eq!(project.tracks[0].clips[1].id, duplicate_id);
    }

    #[test]
    fn clip_property_snapshots_restore_through_undo_and_redo() {
        let mut project = project_with_video_clip();
        let clip_id = project.tracks[0].clips[0].id;
        let mut history = History::default();
        history.push(&project);

        let clip = project.clip_mut(clip_id).unwrap();
        clip.volume = 0.5;
        clip.muted = true;
        clip.brightness = 0.3;
        clip.contrast = 1.4;
        clip.rotation_degrees = 90;
        assert!(history.undo(&mut project));
        let clip = &project.tracks[0].clips[0];
        assert_eq!(clip.volume, 1.0);
        assert!(!clip.muted);
        assert_eq!(clip.brightness, 0.0);
        assert_eq!(clip.contrast, 1.0);
        assert_eq!(clip.rotation_degrees, 0);

        assert!(history.redo(&mut project));
        let clip = &project.tracks[0].clips[0];
        assert_eq!(clip.volume, 0.5);
        assert!(clip.muted);
        assert_eq!(clip.brightness, 0.3);
        assert_eq!(clip.contrast, 1.4);
        assert_eq!(clip.rotation_degrees, 90);
    }

    #[test]
    fn projects_without_rotation_field_load_with_default_rotation() {
        let project = project_with_video_clip();
        let mut serialized = serde_json::to_value(project).unwrap();
        serialized["tracks"][0]["clips"][0]
            .as_object_mut()
            .unwrap()
            .remove("rotation_degrees");

        let loaded: Project = serde_json::from_value(serialized).unwrap();
        assert_eq!(loaded.tracks[0].clips[0].rotation_degrees, 0);
    }

    fn project_with_video_clip() -> Project {
        let mut project = Project::default();
        let media = MediaInfo {
            path: "test.mp4".into(),
            name: "test.mp4".into(),
            duration_us: 10 * TICK,
            width: 1920,
            height: 1080,
            frame_rate: Some(Rational {
                numerator: 30,
                denominator: 1,
            }),
            has_audio: false,
            thumbnail: None,
        };
        project.media.push(media.clone());
        project.add_media_clip(&media);
        project
    }

    #[test]
    fn move_clip_preserves_source_range_and_rejects_negative_positions() {
        let mut project = project_with_video_clip();
        let clip_id = project.tracks[0].clips[0].id;

        assert!(project.move_clip(clip_id, 3 * TICK));
        assert_eq!(project.tracks[0].clips[0].timeline_start, 3 * TICK);
        assert_eq!(project.tracks[0].clips[0].source_in, 0);
        assert_eq!(project.tracks[0].clips[0].duration, 10 * TICK);
        assert!(!project.move_clip(clip_id, -TICK));
        assert!(!project.move_clip(clip_id, Tick::MAX));
    }

    #[test]
    fn trims_preserve_source_timing_and_enforce_valid_ranges() {
        let mut project = project_with_video_clip();
        let clip_id = project.tracks[0].clips[0].id;

        assert!(project.trim_clip_left(clip_id, 2 * TICK));
        let clip = &project.tracks[0].clips[0];
        assert_eq!(clip.timeline_start, 2 * TICK);
        assert_eq!(clip.source_in, 2 * TICK);
        assert_eq!(clip.duration, 8 * TICK);
        assert_eq!(clip.timeline_end(), 10 * TICK);

        assert!(project.trim_clip_right(clip_id, 7 * TICK));
        let clip = &project.tracks[0].clips[0];
        assert_eq!(clip.source_in, 2 * TICK);
        assert_eq!(clip.duration, 5 * TICK);
        assert_eq!(clip.source_end(), 7 * TICK);

        let original = project.tracks[0].clips[0].clone();
        assert!(!project.trim_clip_left(clip_id, -TICK));
        assert!(!project.trim_clip_right(clip_id, 13 * TICK));
        assert_eq!(
            project.tracks[0].clips[0].timeline_start,
            original.timeline_start
        );
        assert_eq!(project.tracks[0].clips[0].source_in, original.source_in);
        assert_eq!(project.tracks[0].clips[0].duration, original.duration);
    }

    #[test]
    fn move_and_trim_round_trip_through_undo_redo() {
        let mut project = project_with_video_clip();
        let clip_id = project.tracks[0].clips[0].id;
        let mut history = History::default();

        history.push(&project);
        assert!(project.move_clip(clip_id, TICK));
        assert!(history.undo(&mut project));
        assert_eq!(project.tracks[0].clips[0].timeline_start, 0);

        assert!(history.redo(&mut project));
        assert_eq!(project.tracks[0].clips[0].timeline_start, TICK);

        history.push(&project);
        assert!(project.trim_clip_right(clip_id, 4 * TICK));
        assert!(history.undo(&mut project));
        assert_eq!(project.tracks[0].clips[0].duration, 10 * TICK);
        assert!(history.redo(&mut project));
        assert_eq!(project.tracks[0].clips[0].duration, 3 * TICK);
    }

    #[test]
    fn add_and_delete_tracks_preserves_existing_tracks() {
        let mut project = Project::default();
        let video_index = project.add_track(TrackKind::Video);
        assert_eq!(project.tracks[video_index].kind, TrackKind::Video);
        assert_eq!(project.tracks[video_index].name, "Video 2");

        let audio_index = project.add_track(TrackKind::Audio);
        assert_eq!(project.tracks[audio_index].kind, TrackKind::Audio);
        assert_eq!(project.tracks[audio_index].name, "Audio 2");
        assert!(project.delete_track(audio_index));
        assert_eq!(project.tracks.len(), 3);
    }

    #[test]
    fn relink_updates_project_media_and_clip_paths() {
        let mut project = project_with_video_clip();
        let old_path = project.media[0].path.clone();
        let new_path = PathBuf::from("/relinked/test.mp4");

        assert!(project.relink_media(&old_path, &new_path));
        assert_eq!(project.media[0].path, new_path);
        assert_eq!(project.tracks[0].clips[0].media_path, new_path);
        assert!(!project.relink_media(&old_path, &new_path));
    }

    #[test]
    fn add_text_clip_uses_subtitle_track_and_persists_text() {
        let mut project = Project::default();
        let id = project
            .add_text_clip("Hello RustCut".into(), 2 * TICK)
            .unwrap();
        let track = project
            .tracks
            .iter()
            .find(|track| track.kind == TrackKind::Subtitle)
            .unwrap();
        assert_eq!(track.clips.len(), 1);
        assert_eq!(track.clips[0].id, id);
        assert_eq!(track.clips[0].name, "Hello RustCut");
        assert_eq!(track.clips[0].timeline_start, 2 * TICK);
        assert_eq!(track.clips[0].duration, 3 * TICK);
    }

    #[test]
    fn project_round_trip() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("project.rustcut");
        let project = Project::default();
        std::fs::write(&path, "previous project").unwrap();
        project.save(&path).unwrap();
        let loaded = Project::load(&path).unwrap();
        assert_eq!(loaded.version, 1);
        assert_eq!(loaded.tracks.len(), 2);
    }

    #[test]
    fn recovery_save_load_and_clear_round_trip() {
        let directory = tempfile::tempdir().unwrap();
        let recovery = directory.path().join("rustcut").join("recovery.rustcut");
        let project = project_with_video_clip();

        project.save_recovery(&recovery).unwrap();
        let loaded = Project::load(&recovery).unwrap();
        assert_eq!(loaded.tracks[0].clips.len(), 1);
        Project::clear_recovery(&recovery).unwrap();
        assert!(!recovery.exists());
        Project::clear_recovery(&recovery).unwrap();
    }

    #[test]
    fn failed_save_preserves_destination_and_cleans_temporary_file() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("project.rustcut");
        std::fs::create_dir(&path).unwrap();

        assert!(Project::default().save(&path).is_err());
        assert!(path.is_dir());
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn project_save_rejects_source_media_aliases() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("source.mp4");
        let alias = directory.path().join("source-alias.mp4");
        std::fs::write(&source, b"original media").unwrap();
        std::fs::hard_link(&source, &alias).unwrap();

        let mut project = Project::default();
        project.media.push(MediaInfo {
            path: source.clone(),
            name: "source.mp4".into(),
            duration_us: TICK,
            width: 320,
            height: 240,
            frame_rate: None,
            has_audio: false,
            thumbnail: None,
        });

        let error = project.save(&alias).unwrap_err();
        assert!(error
            .to_string()
            .contains("must not overwrite source media"));
        assert_eq!(std::fs::read(&source).unwrap(), b"original media");
        assert_eq!(std::fs::read(&alias).unwrap(), b"original media");
    }
}
