use crate::media::{ffmpeg_bin, validate_local_media};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;

#[derive(Clone, Debug)]
pub struct PreviewFrame {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    pub generation: u64,
}

#[derive(Debug)]
struct DecodeRequest {
    path: String,
    time_us: i64,
    generation: u64,
}

#[derive(Default)]
struct PreviewState {
    request: Mutex<Option<DecodeRequest>>,
    request_ready: Condvar,
    frame: Mutex<Option<PreviewFrame>>,
    generation: AtomicU64,
    closed: AtomicBool,
}

impl PreviewState {
    fn submit(&self, path: String, time_us: i64) -> u64 {
        let generation = self
            .generation
            .fetch_add(1, Ordering::AcqRel)
            .wrapping_add(1);
        if let Ok(mut request) = self.request.lock() {
            *request = Some(DecodeRequest {
                path,
                time_us,
                generation,
            });
            self.request_ready.notify_one();
        }
        generation
    }

    fn next_request(&self) -> Option<DecodeRequest> {
        let mut request = self.request.lock().ok()?;
        while request.is_none() && !self.closed.load(Ordering::Acquire) {
            request = self.request_ready.wait(request).ok()?;
        }
        if self.closed.load(Ordering::Acquire) {
            None
        } else {
            request.take()
        }
    }

    fn publish(&self, frame: PreviewFrame) {
        if self.generation.load(Ordering::Acquire) != frame.generation {
            return;
        }
        if let Ok(mut latest_frame) = self.frame.lock() {
            if self.generation.load(Ordering::Acquire) == frame.generation {
                *latest_frame = Some(frame);
            }
        }
    }

    fn take_frame(&self) -> Option<PreviewFrame> {
        let frame = self.frame.lock().ok()?.take()?;
        (self.generation.load(Ordering::Acquire) == frame.generation).then_some(frame)
    }
}

pub struct PreviewDecoder {
    state: Arc<PreviewState>,
}

impl Default for PreviewDecoder {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for PreviewDecoder {
    fn drop(&mut self) {
        self.state.closed.store(true, Ordering::Release);
        self.state.request_ready.notify_one();
    }
}

impl PreviewDecoder {
    pub fn new() -> Self {
        let state = Arc::new(PreviewState::default());
        let worker_state = state.clone();
        thread::spawn(move || {
            while let Some(request) = worker_state.next_request() {
                let media_path = Path::new(&request.path);
                if validate_local_media(media_path).is_err() {
                    continue;
                }
                let width = 640u32;
                let height = 360u32;
                let timestamp = request.time_us as f64 / 1_000_000.0;
                let filter = format!(
                    "scale={width}:{height}:force_original_aspect_ratio=decrease,\
                     pad={width}:{height}:(ow-iw)/2:(oh-ih)/2,format=rgb24"
                );
                let output = Command::new(match ffmpeg_bin() {
                    Ok(bin) => bin,
                    Err(_) => continue,
                })
                .args(["-v", "error", "-ss"])
                .arg(format!("{timestamp:.6}"))
                .args(["-protocol_whitelist", "file", "-i"])
                .arg(media_path)
                .args(["-frames:v", "1", "-vf", &filter, "-f", "rawvideo", "-"])
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn();
                let mut child = match output {
                    Ok(child) => child,
                    Err(_) => continue,
                };
                let Some(mut stdout) = child.stdout.take() else {
                    let _ = child.kill();
                    let _ = child.wait();
                    continue;
                };
                let mut pixels = vec![0u8; (width * height * 3) as usize];
                use std::io::Read;
                let decoded = stdout.read_exact(&mut pixels).is_ok();
                drop(stdout);
                let successful = child.wait().is_ok_and(|status| status.success());
                if decoded && successful {
                    worker_state.publish(PreviewFrame {
                        width,
                        height,
                        pixels,
                        generation: request.generation,
                    });
                }
            }
        });
        Self { state }
    }

    pub fn request(&self, path: &Path, time_us: i64) {
        self.state
            .submit(path.to_string_lossy().into_owned(), time_us);
    }

    pub fn try_frame(&self) -> Option<PreviewFrame> {
        self.state.take_frame()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_preview_requests_coalesce_to_the_latest_seek() {
        let state = PreviewState::default();
        state.submit("first.mp4".into(), 1);
        let latest_generation = state.submit("second.mp4".into(), 2);

        let request = state.next_request().unwrap();
        assert_eq!(request.path, "second.mp4");
        assert_eq!(request.time_us, 2);
        assert_eq!(request.generation, latest_generation);
    }

    #[test]
    fn stale_frames_are_not_published_or_returned() {
        let state = PreviewState::default();
        let stale_generation = state.submit("first.mp4".into(), 1);
        state.submit("second.mp4".into(), 2);
        state.publish(PreviewFrame {
            width: 1,
            height: 1,
            pixels: vec![0; 3],
            generation: stale_generation,
        });

        assert!(state.take_frame().is_none());
    }

    #[test]
    fn closing_state_wakes_an_idle_worker() {
        let state = Arc::new(PreviewState::default());
        let worker_state = state.clone();
        let worker = thread::spawn(move || worker_state.next_request());

        state.closed.store(true, Ordering::Release);
        state.request_ready.notify_one();

        assert!(worker.join().unwrap().is_none());
    }
}
