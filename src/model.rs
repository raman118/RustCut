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

    pub fn delete_clip(&mut self, clip_id: u64) {
        for track in &mut self.tracks {
            track.clips.retain(|c| c.id != clip_id);
        }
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
