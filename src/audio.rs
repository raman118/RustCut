use crate::media::validate_local_media;
use crate::model::{Clip, Project, Tick, TrackKind};
use anyhow::{Context, Result};
use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread::{self, JoinHandle};

const MAX_ACTIVE_AUDIO_PROCESSES: usize = 16;

struct AudioProcess {
    child: Child,
    stderr_reader: Option<JoinHandle<std::io::Result<String>>>,
    path: PathBuf,
    timeline_anchor: Tick,
    source_anchor: Tick,
    volume: f32,
}

impl AudioProcess {
    fn start(clip: &Clip, timeline_tick: Tick, source_tick: Tick) -> Result<Self> {
        validate_local_media(&clip.media_path)?;
        let executable = which::which("ffplay").context("ffplay is required for audio playback")?;
        let mut child = Command::new(executable)
            .args(["-nodisp", "-autoexit", "-loglevel", "error", "-ss"])
            .arg(format!("{:.6}", source_tick as f64 / 1_000_000.0))
            .args(["-protocol_whitelist", "file", "-i"])
            .arg(&clip.media_path)
            .args(["-vn", "-af"])
            .arg(format!("volume={:.6}", clip.volume))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .with_context(|| format!("could not start audio playback for {}", clip.name))?;
        let stderr = child.stderr.take().context("missing ffplay error pipe")?;
        let stderr_reader = thread::spawn(move || read_stderr_tail(stderr));

        Ok(Self {
            child,
            stderr_reader: Some(stderr_reader),
            path: clip.media_path.clone(),
            timeline_anchor: timeline_tick,
            source_anchor: source_tick,
            volume: clip.volume,
        })
    }

    fn try_wait(&mut self) -> Result<Option<ExitStatus>> {
        self.child
            .try_wait()
            .context("could not check audio playback process")
    }

    fn stop(mut self) -> Result<()> {
        if self.try_wait()?.is_none() {
            self.child
                .kill()
                .context("could not stop audio playback process")?;
        }
        self.child
            .wait()
            .context("could not wait for audio playback process")?;
        self.read_stderr()?;
        Ok(())
    }

    fn read_stderr(&mut self) -> Result<String> {
        let Some(reader) = self.stderr_reader.take() else {
            return Ok(String::new());
        };
        reader
            .join()
            .map_err(|_| anyhow::anyhow!("ffplay stderr reader panicked"))?
            .context("could not read ffplay stderr")
    }
}

impl Drop for AudioProcess {
    fn drop(&mut self) {
        if self.child.try_wait().ok().flatten().is_none() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
        if let Some(reader) = self.stderr_reader.take() {
            let _ = reader.join();
        }
    }
}

#[derive(Default)]
pub struct AudioPlayer {
    processes: HashMap<u64, AudioProcess>,
    failure: Option<String>,
}

impl AudioPlayer {
    pub fn sync(&mut self, project: &Project, playhead: Tick, playing: bool) -> Result<()> {
        if !playing {
            self.stop_all()?;
            self.failure = None;
            return Ok(());
        }
        if let Some(failure) = &self.failure {
            anyhow::bail!("{failure}");
        }

        let mut active_clips = Vec::new();
        for clip in project
            .tracks
            .iter()
            .filter(|track| track.kind == TrackKind::Audio)
            .flat_map(|track| &track.clips)
            .filter(|clip| !clip.muted)
        {
            let source_tick = match source_tick_at(clip, playhead) {
                Ok(Some(source_tick)) => source_tick,
                Ok(None) => continue,
                Err(error) => return self.fail(error),
            };
            if !clip.volume.is_finite() || !(0.0..=2.0).contains(&clip.volume) {
                return self.fail(anyhow::anyhow!(
                    "audio clip {} has an invalid volume",
                    clip.name
                ));
            }
            if clip.volume > 0.0 {
                active_clips.push((clip, source_tick));
            }
        }
        if active_clips.len() > MAX_ACTIVE_AUDIO_PROCESSES {
            return self.fail(anyhow::anyhow!(
                "audio playback supports at most {MAX_ACTIVE_AUDIO_PROCESSES} simultaneous clips"
            ));
        }

        let active_ids: std::collections::HashSet<u64> =
            active_clips.iter().map(|(clip, _)| clip.id).collect();
        let stale_ids: Vec<u64> = self
            .processes
            .keys()
            .filter(|clip_id| !active_ids.contains(clip_id))
            .copied()
            .collect();
        for clip_id in stale_ids {
            if let Some(process) = self.processes.remove(&clip_id) {
                if let Err(error) = process.stop() {
                    return self.fail(error);
                }
            }
        }

        for (clip, source_tick) in active_clips {
            let existing = self.processes.remove(&clip.id);
            let mut restart = true;
            if let Some(mut process) = existing {
                match process.try_wait() {
                    Ok(Some(status)) => {
                        let detail = match process.read_stderr() {
                            Ok(detail) => detail.trim().to_owned(),
                            Err(error) => return self.fail(error),
                        };
                        let error = if detail.is_empty() {
                            format!("ffplay exited with status {status}")
                        } else {
                            detail
                        };
                        return self.fail(anyhow::anyhow!(
                            "audio playback stopped for {}: {error}",
                            clip.name
                        ));
                    }
                    Err(error) => return self.fail(error),
                    Ok(None) => {
                        let expected_source = process
                            .source_anchor
                            .saturating_add(playhead.saturating_sub(process.timeline_anchor));
                        let drift = source_tick.saturating_sub(expected_source).unsigned_abs();
                        restart = process.path != clip.media_path
                            || process.volume != clip.volume
                            || drift > 200_000;
                        if !restart {
                            self.processes.insert(clip.id, process);
                        } else if let Err(error) = process.stop() {
                            return self.fail(error);
                        }
                    }
                }
            }

            if restart {
                match AudioProcess::start(clip, playhead, source_tick) {
                    Ok(process) => {
                        self.processes.insert(clip.id, process);
                    }
                    Err(error) => return self.fail(error),
                }
            }
        }
        Ok(())
    }

    fn stop_all(&mut self) -> Result<()> {
        for (_, process) in self.processes.drain() {
            process.stop()?;
        }
        Ok(())
    }

    fn fail<T>(&mut self, error: anyhow::Error) -> Result<T> {
        let _ = self.stop_all();
        let message = format!("{error:#}");
        self.failure = Some(message.clone());
        Err(anyhow::anyhow!(message))
    }
}

fn read_stderr_tail(mut reader: impl Read) -> std::io::Result<String> {
    const LIMIT: usize = 8 * 1024;
    let mut tail = Vec::with_capacity(LIMIT);
    let mut chunk = [0u8; 2048];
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

fn source_tick_at(clip: &Clip, playhead: Tick) -> Result<Option<Tick>> {
    let Some(timeline_end) = clip.timeline_start.checked_add(clip.duration) else {
        anyhow::bail!("audio clip timeline range overflows");
    };
    if clip.timeline_start < 0 || clip.source_in < 0 || clip.duration <= 0 {
        anyhow::bail!("audio clip has an invalid timeline or source range");
    }
    if playhead < clip.timeline_start || playhead >= timeline_end {
        return Ok(None);
    }
    let relative = playhead - clip.timeline_start;
    let source_tick = clip
        .source_in
        .checked_add(relative)
        .context("audio clip source range overflows")?;
    Ok(Some(source_tick))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn audio_source_time_respects_clip_offsets_and_boundaries() {
        let clip = Clip {
            id: 1,
            media_path: "audio.wav".into(),
            track: 1,
            timeline_start: 2 * 1_000_000,
            source_in: 5 * 1_000_000,
            duration: 3 * 1_000_000,
            name: "audio".into(),
            volume: 1.0,
            muted: false,
            brightness: 0.0,
            contrast: 1.0,
            rotation_degrees: 0,
        };

        assert_eq!(
            source_tick_at(&clip, 3 * 1_000_000).unwrap(),
            Some(6 * 1_000_000)
        );
        assert!(source_tick_at(&clip, 1_999_999).unwrap().is_none());
        assert!(source_tick_at(&clip, 5 * 1_000_000).unwrap().is_none());
    }

    #[test]
    fn simultaneous_audio_process_count_is_bounded() {
        let mut project = Project::default();
        project.tracks[1].clips = (0..=MAX_ACTIVE_AUDIO_PROCESSES)
            .map(|id| Clip {
                id: id as u64,
                media_path: format!("audio-{id}.wav").into(),
                track: 1,
                timeline_start: 0,
                source_in: 0,
                duration: 1_000_000,
                name: format!("audio-{id}"),
                volume: 1.0,
                muted: false,
                brightness: 0.0,
                contrast: 1.0,
                rotation_degrees: 0,
            })
            .collect();
        let mut player = AudioPlayer::default();

        let error = player.sync(&project, 0, true).unwrap_err();
        assert!(error.to_string().contains("at most 16"));
        assert!(player.processes.is_empty());
    }

    #[test]
    fn ffplay_audio_process_starts_and_stops_with_dummy_device() {
        let previous_driver = std::env::var_os("SDL_AUDIODRIVER");
        std::env::set_var("SDL_AUDIODRIVER", "dummy");
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("audio.wav");
        let status = Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=4",
                "-c:a",
                "pcm_s16le",
            ])
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success());

        let clip = Clip {
            id: 1,
            media_path: path,
            track: 1,
            timeline_start: 0,
            source_in: 0,
            duration: 4 * 1_000_000,
            name: "audio".into(),
            volume: 1.0,
            muted: false,
            brightness: 0.0,
            contrast: 1.0,
            rotation_degrees: 0,
        };
        let mut project = Project::default();
        project.tracks[1].clips.push(clip);
        let mut player = AudioPlayer::default();
        player.sync(&project, 0, true).unwrap();
        thread::sleep(Duration::from_millis(50));
        assert!(player.processes.contains_key(&1));
        assert!(
            player
                .processes
                .get_mut(&1)
                .unwrap()
                .try_wait()
                .unwrap()
                .is_none(),
            "ffplay exited before the audio clip ended"
        );
        player.sync(&project, 0, false).unwrap();
        assert!(player.processes.is_empty());

        if let Some(previous_driver) = previous_driver {
            std::env::set_var("SDL_AUDIODRIVER", previous_driver);
        } else {
            std::env::remove_var("SDL_AUDIODRIVER");
        }
    }

    #[test]
    fn stderr_capture_keeps_a_bounded_tail() {
        let input = vec![b'x'; 16 * 1024];
        let output = read_stderr_tail(input.as_slice()).unwrap();

        assert_eq!(output.len(), 8 * 1024);
        assert!(output.chars().all(|character| character == 'x'));
    }
}
