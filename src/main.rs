use eframe::egui;
use rustcut::audio::AudioPlayer;
use rustcut::export::{
    detect_hardware_encoders, export_audio_project, export_project_with_encoder, ExportFormat,
    ExportOptions, HardwareEncoder,
};
use rustcut::media::MediaImporter;
use rustcut::model::{History, MediaInfo, Project, Tick, TrackKind, TICK};
use rustcut::preview::{PreviewDecoder, PreviewFrame};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Instant;

#[derive(Clone, Copy)]
enum TimelineDragMode {
    Move,
    TrimLeft,
    TrimRight,
}

#[derive(Clone, Copy)]
struct TimelineDrag {
    clip_id: u64,
    mode: TimelineDragMode,
    pointer_start_x: f32,
    pixels_per_tick: f64,
    timeline_start: Tick,
    duration: Tick,
}

struct RustCut {
    project: Project,
    history: History,
    importer: MediaImporter,
    decoder: PreviewDecoder,
    audio_player: AudioPlayer,
    texture: Option<egui::TextureHandle>,
    frame: Option<PreviewFrame>,
    playhead: Tick,
    playing: bool,
    last_ui_update: Instant,
    last_decode_request: Option<(std::path::PathBuf, Tick, i16, u32, u32)>,
    selected_clip: Option<u64>,
    timeline_drag: Option<TimelineDrag>,
    zoom: f64,
    status: String,
    export_open: bool,
    export_options: ExportOptions,
    export_format: ExportFormat,
    export_progress: f32,
    export_cancelled: Arc<AtomicBool>,
    export_result_rx: Option<mpsc::Receiver<Result<(), String>>>,
    export_progress_rx: Option<mpsc::Receiver<f32>>,
    export_busy: bool,
    pending_property_history: Option<(Project, bool)>,
    recovery_path: Option<PathBuf>,
    recovery_prompt: bool,
    last_autosave: Instant,
    dirty: bool,
    hardware_encoders: Vec<HardwareEncoder>,
    use_hardware_encoder: bool,
}

impl Default for RustCut {
    fn default() -> Self {
        let recovery_path = rustcut::model::Project::recovery_path().ok();
        let recovery_prompt = recovery_path.as_ref().is_some_and(|path| path.is_file());
        Self {
            project: Project::default(),
            history: History::default(),
            importer: MediaImporter::new(),
            decoder: PreviewDecoder::new(),
            audio_player: AudioPlayer::default(),
            texture: None,
            frame: None,
            playhead: 0,
            playing: false,
            last_ui_update: Instant::now(),
            last_decode_request: None,
            selected_clip: None,
            timeline_drag: None,
            zoom: 1.0,
            status: "Ready".into(),
            export_open: false,
            export_options: ExportOptions::default(),
            export_format: ExportFormat::Mp4,
            export_progress: 0.0,
            export_cancelled: Arc::new(AtomicBool::new(false)),
            export_result_rx: None,
            export_progress_rx: None,
            export_busy: false,
            pending_property_history: None,
            recovery_path,
            recovery_prompt,
            last_autosave: Instant::now(),
            dirty: false,
            hardware_encoders: detect_hardware_encoders(),
            use_hardware_encoder: false,
        }
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("RustCut")
            .with_inner_size(egui::vec2(1280.0, 720.0))
            .with_min_inner_size(egui::vec2(960.0, 600.0)),
        ..Default::default()
    };
    eframe::run_native(
        "RustCut",
        options,
        Box::new(|_cc| Ok(Box::new(RustCut::default()))),
    )
}

impl RustCut {
    fn push_history(&mut self) {
        self.history.push(&self.project);
        self.dirty = true;
    }

    fn poll_autosave(&mut self) {
        if self.last_autosave.elapsed() < std::time::Duration::from_secs(10) {
            return;
        }
        self.last_autosave = Instant::now();
        if !self.dirty {
            return;
        }
        let Some(path) = self.recovery_path.clone() else {
            return;
        };
        match self.project.save_recovery(&path) {
            Ok(()) => self.dirty = false,
            Err(error) => self.status = format!("Autosave failed: {error:#}"),
        }
    }

    fn import_paths(&mut self, paths: Vec<PathBuf>) {
        let (queued, skipped) = self.importer.enqueue(paths);
        self.status = if skipped > 0 {
            format!(
                "Queued {queued} media file(s); skipped {skipped} because the import queue is full"
            )
        } else if queued > 0 {
            format!("Importing {queued} media file(s)...")
        } else {
            "No media files queued".into()
        };
    }

    fn apply_import(&mut self, info: MediaInfo) {
        self.project.width = if info.width > 0 {
            info.width
        } else {
            self.project.width
        };
        self.project.height = if info.height > 0 {
            info.height
        } else {
            self.project.height
        };
        if let Some(fps) = info.frame_rate {
            self.project.frame_rate = fps;
        }
        self.push_history();
        if !self
            .project
            .media
            .iter()
            .any(|media| media.path == info.path)
        {
            self.project.media.push(info.clone());
        }
        self.project.add_media_clip(&info);
        self.status = format!("Imported {}", info.name);
    }

    fn poll_import(&mut self) {
        match self.importer.poll() {
            Ok(Some(result)) => match result.result {
                Ok(info) => self.apply_import(info),
                Err(error) => {
                    self.status = format!("Import failed for {}: {error:#}", result.path.display())
                }
            },
            Ok(None) => {}
            Err(error) => self.status = format!("Media importer failed: {error:#}"),
        }
    }

    fn clip_at_playhead(&self) -> Option<&rustcut::model::Clip> {
        self.project
            .tracks
            .iter()
            .flat_map(|track| track.clips.iter())
            .find(|clip| {
                clip.timeline_start <= self.playhead && self.playhead < clip.timeline_end()
            })
    }

    fn request_preview(&mut self) {
        if let Some(clip) = self.clip_at_playhead().cloned() {
            let relative = (self.playhead - clip.timeline_start).clamp(0, clip.duration);
            let source_tick = clip.source_in + relative;
            let should_request = self.last_decode_request.as_ref().is_none_or(
                |(path, tick, rotation, brightness, contrast)| {
                    path != &clip.media_path
                        || source_tick.abs_diff(*tick) > 33_000
                        || *rotation != clip.rotation_degrees
                        || *brightness != clip.brightness.to_bits()
                        || *contrast != clip.contrast.to_bits()
                },
            );
            if should_request {
                self.decoder.request_with_rotation(
                    &clip.media_path,
                    source_tick,
                    clip.brightness,
                    clip.contrast,
                    clip.rotation_degrees,
                );
                self.last_decode_request = Some((
                    clip.media_path,
                    source_tick,
                    clip.rotation_degrees,
                    clip.brightness.to_bits(),
                    clip.contrast.to_bits(),
                ));
            }
        } else if self.last_decode_request.take().is_some() {
            self.decoder.cancel();
            self.texture = None;
            self.frame = None;
        }
    }

    fn save_project(&mut self) {
        if let Some(path) = self.project.current_path.clone() {
            self.save_project_to(path);
        } else {
            self.save_project_as();
        }
    }

    fn save_project_as(&mut self) {
        let path = rfd::FileDialog::new()
            .add_filter("RustCut project", &["rustcut"])
            .set_file_name("project.rustcut")
            .save_file();
        if let Some(path) = path {
            self.save_project_to(path);
        }
    }

    fn save_project_to(&mut self, path: PathBuf) {
        match self.project.save(&path) {
            Ok(()) => {
                self.project.current_path = Some(path.clone());
                self.dirty = false;
                if let Some(recovery) = &self.recovery_path {
                    if let Err(error) = Project::clear_recovery(recovery) {
                        self.status = format!(
                            "Saved {} but could not clear recovery: {error:#}",
                            path.display()
                        );
                        return;
                    }
                }
                self.status = format!("Saved {}", path.display());
            }
            Err(error) => self.status = format!("Save failed: {error:#}"),
        }
    }

    fn load_project(&mut self) {
        let path = rfd::FileDialog::new()
            .add_filter("RustCut project", &["rustcut"])
            .pick_file();
        if let Some(path) = path {
            match Project::load(&path) {
                Ok(mut project) => {
                    project.current_path = Some(path.clone());
                    self.project = project;
                    self.history = History::default();
                    self.playhead = 0;
                    self.selected_clip = None;
                    self.dirty = false;
                    self.recovery_prompt = false;
                    self.status = format!("Loaded {}", path.display());
                }
                Err(error) => self.status = format!("Load failed: {error:#}"),
            }
        }
    }

    fn relink_missing_media(&mut self) {
        let missing = self
            .project
            .media
            .iter()
            .map(|media| media.path.clone())
            .chain(
                self.project
                    .tracks
                    .iter()
                    .flat_map(|track| track.clips.iter().map(|clip| clip.media_path.clone())),
            )
            .filter(|path| !path.exists())
            .fold(Vec::new(), |mut paths, path| {
                if !paths.iter().any(|existing| existing == &path) {
                    paths.push(path);
                }
                paths
            });
        let Some(old_path) = missing.first() else {
            self.status = "No missing media paths".into();
            return;
        };
        let Some(new_path) = rfd::FileDialog::new()
            .set_file_name(
                old_path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .as_ref(),
            )
            .pick_file()
        else {
            return;
        };
        self.push_history();
        if self.project.relink_media(old_path, &new_path) {
            self.status = format!("Relinked {} to {}", old_path.display(), new_path.display());
        } else {
            self.status = "Relink did not change the project".into();
        }
    }

    fn start_export(&mut self) {
        let dialog = match self.export_format {
            ExportFormat::Mp4 => rfd::FileDialog::new()
                .add_filter("MP4 video", &["mp4"])
                .set_file_name("rustcut-export.mp4"),
            ExportFormat::Wav => rfd::FileDialog::new()
                .add_filter("WAV audio", &["wav"])
                .set_file_name("rustcut-audio.wav"),
        };
        let Some(path) = dialog.save_file() else {
            return;
        };
        let project = self.project.clone();
        let options = self.export_options.clone();
        let format = self.export_format;
        let encoder = if self.use_hardware_encoder
            && self.hardware_encoders.contains(&HardwareEncoder::Nvenc)
        {
            Some(HardwareEncoder::Nvenc)
        } else {
            None
        };
        let cancelled = Arc::new(AtomicBool::new(false));
        self.export_cancelled = cancelled.clone();
        let (tx, rx) = mpsc::channel();
        let (progress_tx, progress_rx) = mpsc::channel();
        self.export_result_rx = Some(rx);
        self.export_progress_rx = Some(progress_rx);
        self.export_busy = true;
        self.export_progress = 0.0;
        std::thread::spawn(move || {
            let progress = move |progress| {
                let _ = progress_tx.send(progress);
            };
            let result = match format {
                ExportFormat::Mp4 => export_project_with_encoder(
                    &project, &path, &options, encoder, cancelled, progress,
                ),
                ExportFormat::Wav => export_audio_project(&project, &path, cancelled, progress),
            };
            let _ = tx.send(result.map_err(|error| format!("{error:#}")));
        });
    }

    fn poll_export(&mut self) {
        if let Some(rx) = &self.export_progress_rx {
            let mut latest = None;
            for progress in rx.try_iter() {
                latest = Some(progress);
            }
            if let Some(progress) = latest {
                self.export_progress = progress;
            }
        }
        if let Some(rx) = &self.export_result_rx {
            if let Ok(result) = rx.try_recv() {
                self.export_busy = false;
                self.export_result_rx = None;
                match result {
                    Ok(()) => {
                        self.export_progress = 1.0;
                        self.status = "Export completed".into();
                    }
                    Err(error) => self.status = format!("Export failed: {error}"),
                }
            }
        }
    }
}

impl eframe::App for RustCut {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint_after(std::time::Duration::from_millis(16));
        let text_input_has_focus = ctx.wants_keyboard_input();
        let dropped: Vec<PathBuf> = ctx.input(|input| {
            input
                .raw
                .dropped_files
                .iter()
                .filter_map(|file| file.path.clone())
                .collect()
        });
        if !dropped.is_empty() {
            self.import_paths(dropped);
        }
        self.poll_import();
        self.poll_autosave();

        if !text_input_has_focus && ctx.input(|input| input.key_pressed(egui::Key::Space)) {
            self.playing = !self.playing;
        }
        if !text_input_has_focus && ctx.input(|input| input.key_pressed(egui::Key::ArrowLeft)) {
            self.playhead = self.playhead.saturating_sub(TICK / 30);
            self.request_preview();
        }
        if !text_input_has_focus && ctx.input(|input| input.key_pressed(egui::Key::ArrowRight)) {
            self.playhead = self.playhead.saturating_add(TICK / 30);
            self.request_preview();
        }
        if !text_input_has_focus
            && ctx.input(|input| {
                input.modifiers.ctrl && input.modifiers.shift && input.key_pressed(egui::Key::S)
            })
        {
            self.save_project_as();
        } else if !text_input_has_focus
            && ctx.input(|input| input.modifiers.ctrl && input.key_pressed(egui::Key::S))
        {
            self.save_project();
        }
        if !text_input_has_focus
            && ctx.input(|input| input.modifiers.ctrl && input.key_pressed(egui::Key::Z))
            && self.history.undo(&mut self.project)
        {
            self.dirty = true;
            self.status = "Undid edit".into();
        }
        if !text_input_has_focus
            && ctx.input(|input| input.modifiers.ctrl && input.key_pressed(egui::Key::Y))
            && self.history.redo(&mut self.project)
        {
            self.dirty = true;
            self.status = "Redid edit".into();
        }

        if self.playing {
            let elapsed = self.last_ui_update.elapsed();
            self.last_ui_update = Instant::now();
            self.playhead = self
                .playhead
                .saturating_add(elapsed.as_micros().min(100_000) as Tick);
            if self.playhead >= self.project.duration() {
                self.playhead = self.project.duration();
                self.playing = false;
            }
        } else {
            self.last_ui_update = Instant::now();
        }
        if let Err(error) = self
            .audio_player
            .sync(&self.project, self.playhead, self.playing)
        {
            self.status = format!("Audio playback failed: {error:#}");
            self.playing = false;
        }

        if let Some(frame) = self.decoder.try_frame() {
            let mut rgba = Vec::with_capacity(frame.pixels.len() / 3 * 4);
            for chunk in frame.pixels.as_chunks::<3>().0 {
                rgba.extend_from_slice(&[chunk[0], chunk[1], chunk[2], 255]);
            }
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [frame.width as usize, frame.height as usize],
                &rgba,
            );
            self.texture = Some(ctx.load_texture("preview", image, egui::TextureOptions::LINEAR));
            self.frame = Some(frame);
        }
        if let Some(error) = self.decoder.try_error() {
            self.status = format!("Preview failed: {error}");
        }
        self.request_preview();
        self.poll_export();

        egui::TopBottomPanel::top("menu").show(ctx, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.strong("RustCut");
                ui.menu_button("File", |ui| {
                    if ui.button("New project").clicked() {
                        self.push_history();
                        self.project = Project::default();
                        self.status = "Created new project".into();
                    }
                    if ui.button("Open media or drop files").clicked() {
                        if let Some(paths) = rfd::FileDialog::new().pick_files() {
                            self.import_paths(paths);
                        }
                    }
                    if ui.button("Open project").clicked() {
                        self.load_project();
                    }
                    if ui.button("Relink missing media").clicked() {
                        self.relink_missing_media();
                    }
                    if ui.button("Save project (Ctrl+S)").clicked() {
                        self.save_project();
                    }
                    if ui.button("Save project as (Ctrl+Shift+S)").clicked() {
                        self.save_project_as();
                    }
                    if ui.button("Export").clicked() {
                        self.export_open = true;
                    }
                });
                ui.menu_button("Edit", |ui| {
                    if ui.button("Add text at playhead").clicked() {
                        self.push_history();
                        if let Some(id) = self.project.add_text_clip("Text".into(), self.playhead) {
                            self.selected_clip = Some(id);
                            self.status = "Added text clip".into();
                        }
                    }
                    if ui.button("Undo (Ctrl+Z)").clicked() {
                        let _ = self.history.undo(&mut self.project);
                    }
                    if ui.button("Redo (Ctrl+Y)").clicked() {
                        let _ = self.history.redo(&mut self.project);
                    }
                    if let Some(id) = self.selected_clip {
                        if ui.button("Split at playhead").clicked() {
                            self.push_history();
                            if self.project.split_clip(id, self.playhead) {
                                self.status = "Split clip".into();
                            }
                        }
                        if ui.button("Delete clip").clicked() {
                            self.push_history();
                            self.project.delete_clip(id);
                            self.selected_clip = None;
                        }
                    }
                });
                let project_name = ui.add_sized(
                    [160.0, ui.spacing().interact_size.y],
                    egui::TextEdit::singleline(&mut self.project.name)
                        .desired_width(160.0)
                        .hint_text("Project Name"),
                );
                if project_name.changed() {
                    self.dirty = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let export_button = egui::Button::new("EXPORT")
                        .fill(egui::Color32::from_rgb(249, 115, 22))
                        .min_size(egui::vec2(96.0, 30.0));
                    if ui.add(export_button).clicked() {
                        self.export_open = true;
                    }
                });
            });
        });

        egui::SidePanel::left("media")
            .min_width(210.0)
            .show(ctx, |ui| {
                ui.heading("Media");
                if ui.button("Import media").clicked() {
                    if let Some(paths) = rfd::FileDialog::new().pick_files() {
                        self.import_paths(paths);
                    }
                }
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let media_items = self.project.media.clone();
                    for media in &media_items {
                        let response = ui
                            .group(|ui| {
                                if let Some(thumbnail) = &media.thumbnail {
                                    if let Ok(bytes) = std::fs::read(thumbnail) {
                                        if let Ok(image) = image::load_from_memory(&bytes) {
                                            let image = image.to_rgba8();
                                            let size = image.dimensions();
                                            let color = egui::ColorImage::from_rgba_unmultiplied(
                                                [size.0 as usize, size.1 as usize],
                                                &image,
                                            );
                                            let texture = ui.ctx().load_texture(
                                                format!("thumb-{}", media.path.display()),
                                                color,
                                                egui::TextureOptions::LINEAR,
                                            );
                                            ui.image(&texture);
                                        }
                                    }
                                }
                                ui.label(&media.name);
                                ui.label(format!("{:.1}s", media.duration_us as f64 / TICK as f64));
                            })
                            .response;
                        if response.clicked() {
                            self.push_history();
                            self.project.add_media_clip(media);
                            self.status = format!("Added {} to timeline", media.name);
                        }
                    }
                });
            });

        egui::SidePanel::right("properties")
            .min_width(220.0)
            .show(ctx, |ui| {
                ui.heading("Properties");
                if let Some(id) = self.selected_clip {
                    let mut property_before = None;
                    let mut property_changed = false;
                    let mut property_drag_started = false;
                    let subtitle_selected = self.project.tracks.iter().any(|track| {
                        track.kind == TrackKind::Subtitle
                            && track.clips.iter().any(|clip| clip.id == id)
                    });
                    if let Some(clip) = self.project.clip_mut(id) {
                        property_before = Some(clip.clone());
                        ui.label(format!("Clip: {}", clip.name));
                        let text_changed = if subtitle_selected {
                            ui.horizontal(|ui| {
                                ui.label("Text");
                                ui.text_edit_singleline(&mut clip.name).changed()
                            })
                            .inner
                        } else {
                            false
                        };
                        let volume =
                            ui.add(egui::Slider::new(&mut clip.volume, 0.0..=2.0).text("Volume"));
                        let mute = ui.checkbox(&mut clip.muted, "Mute");
                        let brightness = ui.add(
                            egui::Slider::new(&mut clip.brightness, -1.0..=1.0).text("Brightness"),
                        );
                        let contrast = ui
                            .add(egui::Slider::new(&mut clip.contrast, 0.0..=2.0).text("Contrast"));
                        let previous_rotation = clip.rotation_degrees;
                        egui::ComboBox::from_label("Rotation")
                            .selected_text(format!("{} deg", clip.rotation_degrees))
                            .show_ui(ui, |ui| {
                                for degrees in [0, 90, 180, 270] {
                                    ui.selectable_value(
                                        &mut clip.rotation_degrees,
                                        degrees,
                                        format!("{degrees} deg"),
                                    );
                                }
                            });
                        let rotation_changed = previous_rotation != clip.rotation_degrees;
                        property_changed = [
                            volume.changed(),
                            mute.changed(),
                            brightness.changed(),
                            contrast.changed(),
                            rotation_changed,
                            text_changed,
                        ]
                        .into_iter()
                        .any(|changed| changed);
                        property_drag_started = [
                            volume.drag_started(),
                            brightness.drag_started(),
                            contrast.drag_started(),
                        ]
                        .into_iter()
                        .any(|started| started);
                        ui.horizontal(|ui| {
                            if ui.button("Split").clicked() {
                                let before = self.project.clone();
                                if self.project.split_clip(id, self.playhead) {
                                    self.history.push(&before);
                                    self.dirty = true;
                                    self.status = "Split clip".into();
                                }
                            }
                            if ui.button("Delete").clicked() {
                                let before = self.project.clone();
                                if self.project.delete_clip(id) {
                                    self.history.push(&before);
                                    self.dirty = true;
                                    self.selected_clip = None;
                                    self.status = "Deleted clip".into();
                                }
                            }
                        });
                        ui.horizontal(|ui| {
                            if ui.button("Duplicate").clicked() {
                                let before = self.project.clone();
                                if let Some(duplicate_id) = self.project.duplicate_clip(id) {
                                    self.history.push(&before);
                                    self.dirty = true;
                                    self.selected_clip = Some(duplicate_id);
                                    self.status = "Duplicated clip after source".into();
                                }
                            }
                            if ui.button("Ripple delete").clicked() {
                                let before = self.project.clone();
                                if self.project.ripple_delete_clip(id) {
                                    self.history.push(&before);
                                    self.dirty = true;
                                    self.status = "Ripple deleted clip on its track".into();
                                    self.selected_clip = None;
                                }
                            }
                        });
                    }
                    if let Some(before_clip) = property_before {
                        if property_drag_started && self.pending_property_history.is_none() {
                            let mut before_project = self.project.clone();
                            if let Some(clip) = before_project.clip_mut(id) {
                                *clip = before_clip.clone();
                            }
                            self.pending_property_history = Some((before_project, false));
                        }
                        if property_changed {
                            if let Some((_, changed)) = &mut self.pending_property_history {
                                *changed = true;
                            } else {
                                let mut before_project = self.project.clone();
                                if let Some(clip) = before_project.clip_mut(id) {
                                    *clip = before_clip;
                                }
                                self.history.push(&before_project);
                                self.dirty = true;
                            }
                        }
                    }
                } else {
                    ui.label("Select a clip");
                }
            });

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
                if let Some(texture) = &self.texture {
                    ui.add(egui::Image::new(texture).fit_to_fraction(egui::Vec2::splat(0.92)));
                } else {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(640.0, 360.0), egui::Sense::hover());
                    ui.painter()
                        .rect_filled(rect, 4.0, egui::Color32::from_rgb(18, 18, 20));
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "Import or drop a video",
                        egui::FontId::proportional(18.0),
                        egui::Color32::from_gray(180),
                    );
                }
                ui.horizontal(|ui| {
                    if ui
                        .button(if self.playing { "Pause" } else { "Play" })
                        .clicked()
                    {
                        self.playing = !self.playing;
                    }
                    if ui.button("<<").clicked() {
                        self.playhead = self.playhead.saturating_sub(TICK);
                        self.request_preview();
                    }
                    if ui.button(">>").clicked() {
                        self.playhead = self.playhead.saturating_add(TICK);
                        self.request_preview();
                    }
                    let seconds = self.playhead as f64 / TICK as f64;
                    ui.label(format!("{seconds:08.2}"));
                    ui.add(egui::Slider::new(&mut self.zoom, 0.25..=8.0).text("Timeline zoom"));
                });
            });
        });

        egui::TopBottomPanel::bottom("timeline")
            .resizable(true)
            .min_height(220.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(format!(
                        "Timeline  {}  |  {}",
                        self.status,
                        self.project
                            .tracks
                            .iter()
                            .map(|t| t.name.as_str())
                            .collect::<Vec<_>>()
                            .join(" / ")
                    ));
                    if ui.button("+ Video").clicked() {
                        self.push_history();
                        self.project.add_track(TrackKind::Video);
                        self.status = "Added video track".into();
                    }
                    if ui.button("+ Audio").clicked() {
                        self.push_history();
                        self.project.add_track(TrackKind::Audio);
                        self.status = "Added audio track".into();
                    }
                    if ui.button("+ Captions").clicked() {
                        self.push_history();
                        self.project.add_track(TrackKind::Subtitle);
                        self.status = "Added subtitle track".into();
                    }
                    if self.project.tracks.len() > 1 && ui.button("- Last track").clicked() {
                        self.push_history();
                        let index = self.project.tracks.len() - 1;
                        if self.project.delete_track(index) {
                            self.status = "Deleted last track".into();
                        }
                    }
                });
                let available = ui.available_size_before_wrap();
                let (rect, response) = ui.allocate_exact_size(
                    egui::vec2(available.x, available.y - 28.0),
                    egui::Sense::click_and_drag(),
                );
                let painter = ui.painter();
                painter.rect_filled(rect, 3.0, egui::Color32::from_rgb(24, 24, 28));
                let duration = self.project.duration().max(10 * TICK);
                let pixels_per_tick =
                    (rect.width() as f64 * self.zoom / duration as f64).max(0.001);
                let mut clicked_clip = false;
                let mut started_drag = None;
                let mut dragged_pointer = None;

                let track_height = (rect.height() - 20.0) / self.project.tracks.len().max(1) as f32;
                for (track_index, track) in self.project.tracks.iter().enumerate() {
                    let y = rect.top() + 20.0 + track_index as f32 * track_height;
                    painter.text(
                        egui::pos2(rect.left() + 4.0, y + 2.0),
                        egui::Align2::LEFT_TOP,
                        &track.name,
                        egui::FontId::proportional(12.0),
                        egui::Color32::from_gray(190),
                    );
                    for clip in &track.clips {
                        let left =
                            rect.left() + (clip.timeline_start as f64 * pixels_per_tick) as f32;
                        let width = (clip.duration as f64 * pixels_per_tick).max(20.0) as f32;
                        let clip_rect = egui::Rect::from_min_size(
                            egui::pos2(left, y + 16.0),
                            egui::vec2(width, track_height - 22.0),
                        );
                        let selected = self.selected_clip == Some(clip.id);
                        let color = match track.kind {
                            TrackKind::Video => {
                                if selected {
                                    egui::Color32::from_rgb(88, 142, 230)
                                } else {
                                    egui::Color32::from_rgb(54, 104, 180)
                                }
                            }
                            TrackKind::Audio => {
                                if selected {
                                    egui::Color32::from_rgb(82, 170, 120)
                                } else {
                                    egui::Color32::from_rgb(48, 130, 90)
                                }
                            }
                            TrackKind::Subtitle => egui::Color32::from_rgb(170, 120, 70),
                        };
                        painter.rect_filled(clip_rect, 3.0, color);
                        painter.text(
                            clip_rect.left_top() + egui::vec2(5.0, 4.0),
                            egui::Align2::LEFT_TOP,
                            &clip.name,
                            egui::FontId::proportional(12.0),
                            egui::Color32::WHITE,
                        );
                        let handle_color = egui::Color32::from_rgb(205, 215, 235);
                        painter.line_segment(
                            [
                                egui::pos2(clip_rect.left() + 3.0, clip_rect.center().y - 5.0),
                                egui::pos2(clip_rect.left() + 3.0, clip_rect.center().y + 5.0),
                            ],
                            egui::Stroke::new(2.0_f32, handle_color),
                        );
                        painter.line_segment(
                            [
                                egui::pos2(clip_rect.right() - 3.0, clip_rect.center().y - 5.0),
                                egui::pos2(clip_rect.right() - 3.0, clip_rect.center().y + 5.0),
                            ],
                            egui::Stroke::new(2.0_f32, handle_color),
                        );
                        let clip_response = ui
                            .interact(
                                clip_rect,
                                egui::Id::new(("timeline_clip", clip.id)),
                                egui::Sense::click_and_drag(),
                            )
                            .on_hover_text("Drag the clip to move it; drag an edge to trim");
                        if clip_response.clicked() {
                            clicked_clip = true;
                            self.selected_clip = Some(clip.id);
                            self.playhead = clip.timeline_start;
                        }
                        if clip_response.drag_started() {
                            if let Some(pointer) = clip_response.interact_pointer_pos() {
                                let edge_width = clip_rect.width().min(12.0);
                                let mode = if pointer.x <= clip_rect.left() + edge_width {
                                    TimelineDragMode::TrimLeft
                                } else if pointer.x >= clip_rect.right() - edge_width {
                                    TimelineDragMode::TrimRight
                                } else {
                                    TimelineDragMode::Move
                                };
                                started_drag = Some(TimelineDrag {
                                    clip_id: clip.id,
                                    mode,
                                    pointer_start_x: pointer.x,
                                    pixels_per_tick,
                                    timeline_start: clip.timeline_start,
                                    duration: clip.duration,
                                });
                            }
                        }
                        if clip_response.dragged() {
                            dragged_pointer = clip_response.interact_pointer_pos();
                        }
                    }
                }
                if response.clicked() && !clicked_clip {
                    if let Some(position) = response.interact_pointer_pos() {
                        let tick =
                            ((position.x - rect.left()) as f64 / pixels_per_tick).round() as Tick;
                        self.playhead = self.project.snap(tick.clamp(0, duration));
                        self.request_preview();
                    }
                }
                if let Some(drag) = started_drag {
                    self.selected_clip = Some(drag.clip_id);
                    self.history.push(&self.project);
                    self.dirty = true;
                    self.timeline_drag = Some(drag);
                }
                if let (Some(drag), Some(pointer)) = (self.timeline_drag, dragged_pointer) {
                    let delta = ((pointer.x - drag.pointer_start_x) as f64 / drag.pixels_per_tick)
                        .round() as Tick;
                    let changed = match drag.mode {
                        TimelineDragMode::Move => self
                            .project
                            .move_clip(drag.clip_id, drag.timeline_start.saturating_add(delta)),
                        TimelineDragMode::TrimLeft => self.project.trim_clip_left(
                            drag.clip_id,
                            drag.timeline_start.saturating_add(delta),
                        ),
                        TimelineDragMode::TrimRight => self.project.trim_clip_right(
                            drag.clip_id,
                            drag.timeline_start
                                .saturating_add(drag.duration)
                                .saturating_add(delta),
                        ),
                    };
                    if changed {
                        self.status = match drag.mode {
                            TimelineDragMode::Move => "Moved clip".into(),
                            TimelineDragMode::TrimLeft | TimelineDragMode::TrimRight => {
                                "Trimmed clip".into()
                            }
                        };
                    }
                }
                if ctx.input(|input| input.pointer.any_released()) {
                    self.timeline_drag = None;
                    if let Some((before_project, changed)) = self.pending_property_history.take() {
                        if changed {
                            self.history.push(&before_project);
                            self.dirty = true;
                        }
                    }
                }
                let play_x = rect.left() + (self.playhead as f64 * pixels_per_tick) as f32;
                painter.line_segment(
                    [
                        egui::pos2(play_x, rect.top()),
                        egui::pos2(play_x, rect.bottom()),
                    ],
                    egui::Stroke::new(2.0_f32, egui::Color32::from_rgb(240, 90, 90)),
                );
            });

        if self.recovery_prompt {
            egui::Window::new("Recover Project")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label("A RustCut recovery snapshot is available.");
                    ui.horizontal(|ui| {
                        if ui.button("Recover").clicked() {
                            if let Some(path) = &self.recovery_path {
                                match Project::load(path) {
                                    Ok(mut project) => {
                                        project.current_path = None;
                                        self.project = project;
                                        self.history = History::default();
                                        self.playhead = 0;
                                        self.selected_clip = None;
                                        self.dirty = false;
                                        self.status = "Recovered project from autosave".into();
                                    }
                                    Err(error) => {
                                        self.status =
                                            format!("Recovery snapshot is invalid: {error:#}");
                                    }
                                }
                            }
                            self.recovery_prompt = false;
                        }
                        if ui.button("Discard").clicked() {
                            if let Some(path) = &self.recovery_path {
                                if let Err(error) = Project::clear_recovery(path) {
                                    self.status = format!("Could not discard recovery: {error:#}");
                                }
                            }
                            self.recovery_prompt = false;
                        }
                    });
                });
        }

        if self.export_open {
            egui::Window::new("Export")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    egui::ComboBox::from_id_salt("export_format")
                        .selected_text(match self.export_format {
                            ExportFormat::Mp4 => "MP4 video",
                            ExportFormat::Wav => "WAV audio",
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.export_format,
                                ExportFormat::Mp4,
                                "MP4 video",
                            );
                            ui.selectable_value(
                                &mut self.export_format,
                                ExportFormat::Wav,
                                "WAV audio",
                            );
                        });
                    if self.export_format == ExportFormat::Mp4 {
                        ui.label("Video output");
                        if self.hardware_encoders.contains(&HardwareEncoder::Nvenc) {
                            ui.checkbox(
                                &mut self.use_hardware_encoder,
                                "Hardware acceleration (verified H.264 NVENC)",
                            );
                        } else {
                            ui.label("Hardware acceleration unavailable; software H.264 fallback");
                        }
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::DragValue::new(&mut self.export_options.width)
                                    .range(320..=7680)
                                    .prefix("W "),
                            );
                            ui.add(
                                egui::DragValue::new(&mut self.export_options.height)
                                    .range(240..=4320)
                                    .prefix("H "),
                            );
                            ui.add(
                                egui::DragValue::new(&mut self.export_options.fps)
                                    .range(1..=120)
                                    .prefix("fps "),
                            );
                        });
                        ui.add(
                            egui::Slider::new(&mut self.export_options.crf, 10..=32)
                                .text("Quality (CRF)"),
                        );
                    } else {
                        ui.label("48 kHz, 16-bit PCM audio");
                    }
                    if self.export_busy {
                        ui.add(egui::ProgressBar::new(self.export_progress).animate(true));
                        if ui.button("Cancel").clicked() {
                            self.export_cancelled.store(true, Ordering::Relaxed);
                        }
                    } else {
                        ui.horizontal(|ui| {
                            if ui.button("Export").clicked() {
                                self.start_export();
                            }
                            if ui.button("Close").clicked() {
                                self.export_open = false;
                            }
                        });
                    }
                });
        }
    }
}
