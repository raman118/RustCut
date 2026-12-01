use crate::effects::{color_adjustment_filter, rotation_filter};
use crate::media::{ffmpeg_bin, validate_local_media};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;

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
    brightness: f32,
    contrast: f32,
    rotation_degrees: i16,
    generation: u64,
}

#[derive(Default)]
struct PreviewState {
    request: Mutex<Option<DecodeRequest>>,
    request_ready: Condvar,
    frame: Mutex<Option<PreviewFrame>>,
    error: Mutex<Option<(u64, String)>>,
    generation: AtomicU64,
    closed: AtomicBool,
}

impl PreviewState {
    fn submit(
        &self,
        path: String,
        time_us: i64,
        brightness: f32,
        contrast: f32,
        rotation_degrees: i16,
    ) -> u64 {
        let generation = self
            .generation
            .fetch_add(1, Ordering::AcqRel)
            .wrapping_add(1);
        if let Ok(mut error) = self.error.lock() {
            *error = None;
        }
        if let Ok(mut request) = self.request.lock() {
            *request = Some(DecodeRequest {
                path,
                time_us,
                brightness,
                contrast,
                rotation_degrees,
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

    fn publish_error(&self, generation: u64, message: String) {
        if self.generation.load(Ordering::Acquire) != generation {
            return;
        }
        if let Ok(mut error) = self.error.lock() {
            if self.generation.load(Ordering::Acquire) == generation {
                *error = Some((generation, message));
            }
        }
    }

    fn take_error(&self) -> Option<String> {
        let (generation, message) = self.error.lock().ok()?.take()?;
        (self.generation.load(Ordering::Acquire) == generation).then_some(message)
    }

    fn cancel(&self) {
        self.generation.fetch_add(1, Ordering::AcqRel);
        if let Ok(mut request) = self.request.lock() {
            *request = None;
        }
        if let Ok(mut frame) = self.frame.lock() {
            *frame = None;
        }
        if let Ok(mut error) = self.error.lock() {
            *error = None;
        }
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
                decode_request(&worker_state, request);
            }
        });
        Self { state }
    }

    pub fn request(&self, path: &Path, time_us: i64, brightness: f32, contrast: f32) {
        self.request_with_rotation(path, time_us, brightness, contrast, 0);
    }

    pub fn request_with_rotation(
        &self,
        path: &Path,
        time_us: i64,
        brightness: f32,
        contrast: f32,
        rotation_degrees: i16,
    ) {
        self.state.submit(
            path.to_string_lossy().into_owned(),
            time_us,
            brightness,
            contrast,
            rotation_degrees,
        );
    }

    pub fn try_frame(&self) -> Option<PreviewFrame> {
        self.state.take_frame()
    }

    pub fn try_error(&self) -> Option<String> {
        self.state.take_error()
    }

    pub fn cancel(&self) {
        self.state.cancel();
    }
}

fn decode_request(state: &PreviewState, request: DecodeRequest) {
    let media_path = Path::new(&request.path);
    if let Err(error) = validate_local_media(media_path) {
        state.publish_error(
            request.generation,
            format!("Cannot preview {}: {error:#}", media_path.display()),
        );
        return;
    }
    if state.closed.load(Ordering::Acquire)
        || state.generation.load(Ordering::Acquire) != request.generation
    {
        return;
    }

    let width = 640u32;
    let height = 360u32;
    let timestamp = request.time_us as f64 / 1_000_000.0;
    let mut filter = String::new();
    match rotation_filter(request.rotation_degrees) {
        Ok(Some(rotation)) => {
            filter.push_str(rotation);
            filter.push(',');
        }
        Ok(None) => {}
        Err(error) => {
            state.publish_error(
                request.generation,
                format!("Cannot preview {}: {error:#}", media_path.display()),
            );
            return;
        }
    }
    filter.push_str(&format!(
        "scale={width}:{height}:force_original_aspect_ratio=decrease,\
         pad={width}:{height}:(ow-iw)/2:(oh-ih)/2"
    ));
    let adjustment = match color_adjustment_filter(request.brightness, request.contrast) {
        Ok(adjustment) => adjustment,
        Err(error) => {
            state.publish_error(
                request.generation,
                format!("Cannot preview {}: {error:#}", media_path.display()),
            );
            return;
        }
    };
    if let Some(adjustment) = adjustment {
        filter.push(',');
        filter.push_str(&adjustment);
    }
    filter.push_str(",format=rgb24");
    let ffmpeg = match ffmpeg_bin() {
        Ok(bin) => bin,
        Err(error) => {
            state.publish_error(
                request.generation,
                format!("Cannot start preview decoder: {error:#}"),
            );
            return;
        }
    };
    let output = Command::new(ffmpeg)
        .args(["-v", "error", "-ss"])
        .arg(format!("{timestamp:.6}"))
        .args(["-protocol_whitelist", "file", "-i"])
        .arg(media_path)
        .args(["-frames:v", "1", "-vf", &filter, "-f", "rawvideo", "-"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match output {
        Ok(child) => child,
        Err(error) => {
            state.publish_error(
                request.generation,
                format!("Cannot start preview decoder: {error}"),
            );
            return;
        }
    };
    let Some(stdout) = child.stdout.take() else {
        let cleanup = stop_child(&mut child).err();
        let detail = cleanup
            .map(|error| format!("; decoder cleanup failed: {error}"))
            .unwrap_or_default();
        state.publish_error(
            request.generation,
            format!("Preview decoder did not provide a frame output pipe{detail}"),
        );
        return;
    };
    let Some(stderr) = child.stderr.take() else {
        let cleanup = stop_child(&mut child).err();
        let detail = cleanup
            .map(|error| format!("; decoder cleanup failed: {error}"))
            .unwrap_or_default();
        state.publish_error(
            request.generation,
            format!("Preview decoder did not provide an error output pipe{detail}"),
        );
        return;
    };

    let reader = thread::spawn(move || {
        let mut pixels = vec![0u8; (width * height * 3) as usize];
        let mut stdout = stdout;
        match std::io::Read::read_exact(&mut stdout, &mut pixels) {
            Ok(()) => Ok(pixels),
            Err(error) => Err(error.to_string()),
        }
    });
    let stderr_reader = thread::spawn(move || read_stderr_tail(stderr));

    let mut cancelled = false;
    let status = loop {
        if state.closed.load(Ordering::Acquire)
            || state.generation.load(Ordering::Acquire) != request.generation
        {
            cancelled = true;
            if let Err(error) = stop_child(&mut child) {
                state.publish_error(
                    request.generation,
                    format!("Could not cancel stale preview decoder: {error}"),
                );
                return;
            }
            break None;
        }
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => thread::sleep(Duration::from_millis(5)),
            Err(error) => {
                let cleanup = stop_child(&mut child).err();
                if let Some(cleanup) = cleanup {
                    state.publish_error(
                        request.generation,
                        format!("Could not stop preview decoder after monitor failure: {cleanup}"),
                    );
                    return;
                }
                let reader_panicked = reader.join().is_err();
                let stderr_panicked = stderr_reader.join().is_err();
                let cleanup_detail = match (reader_panicked, stderr_panicked) {
                    (false, false) => String::new(),
                    (true, true) => "; preview output readers panicked".into(),
                    (true, false) => "; preview frame reader panicked".into(),
                    (false, true) => "; preview error reader panicked".into(),
                };
                state.publish_error(
                    request.generation,
                    format!("Could not monitor preview decoder: {error}{cleanup_detail}"),
                );
                return;
            }
        }
    };
    let pixels = reader
        .join()
        .unwrap_or_else(|_| Err("Preview frame reader failed".into()));
    let stderr = stderr_reader
        .join()
        .unwrap_or_else(|_| "Preview error reader failed".into());
    if cancelled {
        return;
    }

    match (status, pixels) {
        (Some(status), Ok(pixels)) if status.success() => state.publish(PreviewFrame {
            width,
            height,
            pixels,
            generation: request.generation,
        }),
        (Some(status), pixels) => {
            let detail = match pixels {
                Err(error) if stderr.is_empty() => error,
                _ if stderr.is_empty() => format!("decoder exited with {status}"),
                _ => stderr,
            };
            state.publish_error(
                request.generation,
                format!(
                    "Preview decoding failed for {}: {detail}",
                    media_path.display()
                ),
            );
        }
        (None, _) => state.publish_error(
            request.generation,
            "Preview decoder stopped before returning a result".into(),
        ),
    }
}

fn stop_child(child: &mut Child) -> Result<(), String> {
    match child.try_wait() {
        Ok(Some(_)) => {}
        Ok(None) => {
            if let Err(kill_error) = child.kill() {
                if child
                    .try_wait()
                    .map_err(|error| {
                        format!("could not check process after kill failure: {error}")
                    })?
                    .is_none()
                {
                    return Err(format!("could not kill process: {kill_error}"));
                }
            }
        }
        Err(error) => return Err(format!("could not check process state: {error}")),
    }
    child
        .wait()
        .map(|_| ())
        .map_err(|error| format!("could not reap process: {error}"))
}

fn read_stderr_tail(mut stderr: impl std::io::Read) -> String {
    const LIMIT: usize = 8 * 1024;
    let mut tail = Vec::with_capacity(LIMIT);
    let mut buffer = [0u8; 1024];
    loop {
        match std::io::Read::read(&mut stderr, &mut buffer) {
            Ok(0) => break,
            Ok(count) => {
                let overflow = tail.len().saturating_add(count).saturating_sub(LIMIT);
                if overflow > 0 {
                    tail.drain(..overflow);
                }
                tail.extend_from_slice(&buffer[..count]);
            }
            Err(error) => {
                tail.extend_from_slice(format!("\n{error}").as_bytes());
                break;
            }
        }
    }
    String::from_utf8_lossy(&tail).trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_preview_requests_coalesce_to_the_latest_seek() {
        let state = PreviewState::default();
        state.submit("first.mp4".into(), 1, 0.0, 1.0, 0);
        let latest_generation = state.submit("second.mp4".into(), 2, 0.0, 1.0, 0);

        let request = state.next_request().unwrap();
        assert_eq!(request.path, "second.mp4");
        assert_eq!(request.time_us, 2);
        assert_eq!(request.generation, latest_generation);
    }

    #[test]
    fn stale_frames_are_not_published_or_returned() {
        let state = PreviewState::default();
        let stale_generation = state.submit("first.mp4".into(), 1, 0.0, 1.0, 0);
        state.submit("second.mp4".into(), 2, 0.0, 1.0, 0);
        state.publish(PreviewFrame {
            width: 1,
            height: 1,
            pixels: vec![0; 3],
            generation: stale_generation,
        });

        assert!(state.take_frame().is_none());
    }

    #[test]
    fn stale_errors_are_discarded_after_a_new_request() {
        let state = PreviewState::default();
        let stale_generation = state.submit("first.mp4".into(), 1, 0.0, 1.0, 0);
        state.publish_error(stale_generation, "old decode failed".into());
        state.submit("second.mp4".into(), 2, 0.0, 1.0, 0);

        assert!(state.take_error().is_none());
    }

    #[test]
    fn cancel_invalidates_pending_frames_and_errors() {
        let state = PreviewState::default();
        let generation = state.submit("first.mp4".into(), 1, 0.0, 1.0, 0);
        state.publish(PreviewFrame {
            width: 1,
            height: 1,
            pixels: vec![0; 3],
            generation,
        });
        state.publish_error(generation, "decode failed".into());

        state.cancel();

        assert!(state.take_frame().is_none());
        assert!(state.take_error().is_none());
        assert!(state.request.lock().unwrap().is_none());
    }

    #[cfg(unix)]
    #[test]
    fn stop_child_terminates_and_reaps_a_running_process() {
        let mut child = Command::new("sleep").arg("30").spawn().unwrap();

        stop_child(&mut child).unwrap();

        assert!(child.try_wait().unwrap().is_some());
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

    #[test]
    fn decoder_surfaces_invalid_media_errors() {
        let decoder = PreviewDecoder::new();
        let path = std::env::temp_dir().join(format!(
            "rustcut-missing-preview-{}.mp4",
            std::process::id()
        ));
        decoder.request(&path, 0, 0.0, 1.0);

        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        loop {
            if let Some(error) = decoder.try_error() {
                assert!(error.contains("Cannot preview"));
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "preview error was not surfaced"
            );
            thread::sleep(Duration::from_millis(5));
        }
    }
}
