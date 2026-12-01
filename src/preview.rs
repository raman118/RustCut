use crate::media::ffmpeg_bin;
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

#[derive(Clone, Debug)]
pub struct PreviewFrame {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

pub struct PreviewDecoder {
    request_tx: Sender<(String, i64)>,
    frame_rx: Arc<Mutex<Receiver<PreviewFrame>>>,
}

impl Default for PreviewDecoder {
    fn default() -> Self {
        Self::new()
    }
}

impl PreviewDecoder {
    pub fn new() -> Self {
        let (request_tx, request_rx) = std::sync::mpsc::channel::<(String, i64)>();
        let (frame_tx, frame_rx) = std::sync::mpsc::channel();
        let frame_rx = Arc::new(Mutex::new(frame_rx));
        thread::spawn(move || {
            while let Ok((path, time_us)) = request_rx.recv() {
                let width = 640u32;
                let height = 360u32;
                let timestamp = time_us as f64 / 1_000_000.0;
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
                .args(["-i"])
                .arg(path)
                .args(["-frames:v", "1", "-vf", &filter, "-f", "rawvideo", "-"])
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn();
                let mut child = match output {
                    Ok(child) => child,
                    Err(_) => continue,
                };
                if let Some(mut stdout) = child.stdout.take() {
                    use std::io::Read;
                    let mut pixels = vec![0u8; (width * height * 3) as usize];
                    let result = stdout.read_exact(&mut pixels);
                    let _ = child.wait();
                    if result.is_ok() {
                        let _ = frame_tx.send(PreviewFrame {
                            width,
                            height,
                            pixels,
                        });
                    }
                }
            }
        });
        Self {
            request_tx,
            frame_rx,
        }
    }

    pub fn request(&self, path: &std::path::Path, time_us: i64) {
        let _ = self
            .request_tx
            .send((path.to_string_lossy().into_owned(), time_us));
    }

    pub fn try_frame(&self) -> Option<PreviewFrame> {
        self.frame_rx.lock().ok()?.try_recv().ok()
    }
}
