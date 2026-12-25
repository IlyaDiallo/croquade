//! The user interface: storyboard first, then frame-by-frame animation.

use crate::export::{self, ExportKind, ExportStatus};
use crate::model::*;
use crate::obj3d::{self, Object3D, Template};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Key, Layout, Modifiers, Painter, Pos2, Rect,
    Response, RichText, ScrollArea, Sense, StrokeKind, Ui, Vec2,
};
use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const MAX_ZOOM: f32 = 8.0;
const ACCENT: Color32 = Color32::from_rgb(232, 115, 40);
const ACCENT_SOFT: Color32 = Color32::from_rgb(255, 226, 196);
const DESK: Color32 = Color32::from_rgb(208, 204, 197);
const PANEL_BG: Color32 = Color32::from_rgb(246, 244, 240);
const TEXT_SOFT: Color32 = Color32::from_rgb(110, 105, 100);
const GUIDE_TINT: Color32 = Color32::from_rgb(70, 130, 230);
const PREV_TINT: Color32 = Color32::from_rgb(230, 60, 60);
const NEXT_TINT: Color32 = Color32::from_rgb(40, 170, 90);

const PALETTE: [[u8; 3]; 16] = [
    [30, 30, 40],
    [110, 110, 120],
    [190, 190, 195],
    [255, 255, 255],
    [220, 60, 50],
    [240, 140, 40],
    [235, 190, 30],
    [130, 85, 50],
    [60, 150, 70],
    [40, 170, 160],
    [60, 110, 200],
    [120, 80, 200],
    [230, 110, 170],
    [250, 200, 170],
    [160, 220, 120],
    [150, 200, 240],
];

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Storyboard,
    Animation,
}

#[derive(Clone, Copy, PartialEq)]
enum SbView {
    Draw,
    Sheet,
}

#[derive(Clone, Copy, PartialEq)]
enum Tool {
    Pen,
    Eraser,
    Object,
    /// Moves the camera, and sets up the backdrops.
    Scene,
}

/// What a drag on the sheet does with the selected object.
#[derive(Clone, Copy, PartialEq)]
enum ObjDrag {
    Move,
    Rotate,
    /// Straight up from the ground, whatever the camera.
    Lift,
    Scale { center: Pos2 },
    StretchX { center: Pos2 },
    StretchY { center: Pos2 },
    Joint { bone: usize, pivot: Pos2 },
    /// Turns the bone around itself (left/right) and tips it toward/away from the viewer.
    Turn { bone: usize },
}

/// Shaping the selected object's 3D model.
#[derive(Clone, Copy, PartialEq)]
enum ModelTool {
    /// Draw an outline: it becomes a new volume (an ovoid, or a block if true).
    Add(bool),
    /// Draw the silhouette of a garment over the body: it sheathes the limbs it covers.
    Garment,
    /// Pick volumes to resize, move or remove.
    Retouch,
}

#[derive(Clone, Copy, PartialEq)]
enum PlayKind {
    Animatic,
    Scene,
    Film,
}

struct Playback {
    seq: Vec<Shot>,
    start: f64,
    kind: PlayKind,
    idx: usize,
}

#[derive(Clone, Copy, PartialEq)]
enum Dialog {
    None,
    New,
    Open,
    Export,
}

pub struct App {
    project: Project,
    dirty: bool,
    mode: Mode,
    sb_view: SbView,
    sel_panel: usize,
    sel_frame: usize,
    tool: Tool,
    color: Color32,
    pen_size: f32,
    eraser_size: f32,
    stroking: bool,
    stroke_changed: bool,
    stroke_start: [f32; 2],
    undo: Vec<crate::motion::Snapshot>,
    redo: Vec<crate::motion::Snapshot>,
    motion: crate::motion::Motion,
    /// Changes of pose also apply to the images that follow.
    follow: bool,
    show_prev_case: bool,
    /// Movement shown in the panel (scene, first and last image).
    seen_part: Option<(usize, usize, usize)>,
    /// Image the strip was last scrolled to.
    strip_at: (usize, usize),
    /// A model edited in the workshop changes in every image.
    edit_all: bool,
    onion_prev: u32,
    onion_next: u32,
    show_guide: bool,
    guide_opacity: f32,
    playing: Option<Playback>,
    loop_play: bool,
    dialog: Dialog,
    export_kind: ExportKind,
    export_width: u32,
    export_status: Arc<Mutex<ExportStatus>>,
    status: String,
    status_time: f64,
    // --screenshot support
    screenshot: Option<PathBuf>,
    frame_no: u64,
    shot_data: Arc<Mutex<Option<Arc<egui::ColorImage>>>>,
    shot_saved_at: Option<u64>,
    removal: removal::Removal,
    // canvas zoom (pinch, Ctrl+wheel, buttons)
    view_zoom: f32,
    view_pan: Vec2,
    gesturing: bool,
    // 3D objects: selection is (mode, panel, frame, index)
    sel_obj: Option<(Mode, usize, usize, usize)>,
    /// Which model that is, from one case to the next.
    sel_uid: u64,
    /// Height the pointer gives to the model being moved, before the ground attracts it.
    drag_y: f32,
    /// It stood on the ground when it was taken.
    drag_down: bool,
    /// Turning a model also tips it over; otherwise it only turns around the vertical.
    free_turn: bool,
    /// Backdrops stay on the lines of the grid.
    on_grid: bool,
    /// When the wheel last zoomed the camera: a long turn is a single step to undo.
    wheel_at: f64,
    /// The backdrop being painted, and the camera brought in front of it.
    on_plane: Option<u64>,
    work_cam: Option<obj3d::Camera>,
    /// Moving the camera on the sheet: turning (or sliding), from this point.
    orbit: Option<(bool, Pos2)>,
    obj_drag: Option<ObjDrag>,
    obj_last: Pos2,
    /// The joint whose turn ring is shown.
    active_joint: Option<usize>,
    /// Pencil and eraser draw on the selected object's surface.
    paint_obj: bool,
    model_tool: Option<ModelTool>,
    edit_part: Option<usize>,
    whole_limb: bool,
    shape_pts: Vec<[f32; 2]>,
    part_drag: bool,
    obj_painting: bool,
    cur_mark: Option<usize>,
    mark_last: [f32; 2],
    obj_ui_session: bool,
    keep_objects: bool,
    cam_ui_session: bool,
    /// The case held by the pointer, to be moved.
    case_drag: Option<usize>,
    coming: Option<cases::Coming>,
    pad: Option<SketchPad>,
    last_view: Rect,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, screenshot: Option<PathBuf>, start_animation: bool) -> Self {
        setup_style(&cc.egui_ctx);
        let lib_note = if screenshot.is_some() {
            None
        } else {
            match crate::library::init() {
                Ok((_, errors)) if !errors.is_empty() => {
                    Some(format!("Bibliothèque : {} fichier(s) illisible(s) ({}).", errors.len(), errors.join(" ; ")))
                }
                Ok(_) => None,
                Err(e) => Some(format!("Bibliothèque d'objets non enregistrée : {e}")),
            }
        };
        let (project, status) = if screenshot.is_some() {
            (example_project(), String::new())
        } else {
            match last_project() {
                Some(p) => {
                    let s = format!("Projet « {} » rouvert.", p.name);
                    (p, s)
                }
                None => (
                    example_project(),
                    "Bienvenue ! Voici un exemple : modifiez-le ou créez un nouveau projet.".into(),
                ),
            }
        };
        let status = match lib_note {
            Some(n) => format!("{status} {n}"),
            None => status,
        };
        Self::with(project, status, screenshot, start_animation)
    }
    /// The app on a given project, before anything is shown.
    fn with(mut project: Project, status: String, screenshot: Option<PathBuf>, start_animation: bool) -> Self {
        crate::motion::identify(&mut project);
        crate::stage::upgrade(&mut project);
        let (rhythm, arc) = (project.rhythm.min(3), project.arc);
        let mut app = Self {
            project,
            dirty: false,
            mode: if start_animation { Mode::Animation } else { Mode::Storyboard },
            sb_view: SbView::Draw,
            sel_panel: 0,
            sel_frame: 0,
            tool: if std::env::args().any(|a| a == "--objets") { Tool::Object } else { Tool::Pen },
            color: Color32::from_rgb(30, 30, 40),
            pen_size: 5.0,
            eraser_size: 24.0,
            stroking: false,
            stroke_changed: false,
            stroke_start: [0.0, 0.0],
            undo: Vec::new(),
            redo: Vec::new(),
            motion: crate::motion::Motion { count: 8, rhythm, arc, drawn: false },
            follow: false,
            show_prev_case: true,
            seen_part: None,
            strip_at: (0, 0),
            edit_all: true,
            onion_prev: 1,
            onion_next: 0,
            show_guide: true,
            guide_opacity: 0.3,
            playing: None,
            loop_play: true,
            dialog: Dialog::None,
            export_kind: ExportKind::Video,
            export_width: 960,
            export_status: Arc::new(Mutex::new(ExportStatus::default())),
            status,
            status_time: 0.0,
            screenshot,
            frame_no: 0,
            shot_data: Arc::new(Mutex::new(None)),
            shot_saved_at: None,
            removal: Default::default(),
            view_zoom: 1.0,
            view_pan: Vec2::ZERO,
            gesturing: false,
            sel_obj: if std::env::args().any(|a| a == "--objets") {
                Some((Mode::Storyboard, 0, 0, 0))
            } else {
                None
            },
            sel_uid: 0,
            drag_y: 0.0,
            drag_down: false,
            free_turn: false,
            on_grid: true,
            wheel_at: f64::MIN,
            on_plane: None,
            work_cam: None,
            orbit: None,
            obj_drag: None,
            obj_last: Pos2::ZERO,
            active_joint: None,
            paint_obj: false,
            model_tool: None,
            edit_part: None,
            whole_limb: true,
            shape_pts: Vec::new(),
            part_drag: false,
            obj_painting: false,
            cur_mark: None,
            mark_last: [0.0, 0.0],
            obj_ui_session: false,
            keep_objects: true,
            cam_ui_session: false,
            case_drag: None,
            coming: None,
            pad:None,
            last_view: Rect::NOTHING,
        };
        app.ready_unless_drawing();
        app
    }

    // ------------------------------------------------------------ helpers

    fn say(&mut self, ctx: &egui::Context, s: impl Into<String>) {
        self.status = s.into();
        self.status_time = ctx.input(|i| i.time);
    }

    fn push_undo(&mut self) {
        let now = crate::motion::Snapshot::take(&self.project, self.undo.last());
        self.undo.push(now);
        if self.undo.len() > 60 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.dirty = true;
    }

    fn do_undo(&mut self) {
        if let Some(p) = self.undo.pop() {
            self.redo.push(crate::motion::Snapshot::take(&self.project, Some(&p)));
            self.playing = None;
            self.project = p.open();
            self.clamp_selection();
            self.dirty = true;
        }
    }

    fn do_redo(&mut self) {
        if let Some(p) = self.redo.pop() {
            self.undo.push(crate::motion::Snapshot::take(&self.project, Some(&p)));
            self.playing = None;
            self.project = p.open();
            self.clamp_selection();
            self.dirty = true;
        }
    }

    fn clamp_selection(&mut self) {
        if self.project.panels.is_empty() {
            self.project.panels.push(Panel::new(1));
        }
        self.sel_panel = self.sel_panel.min(self.project.panels.len() - 1);
        let nf = self.project.panels[self.sel_panel].frames.len();
        self.sel_frame = if nf == 0 { 0 } else { self.sel_frame.min(nf - 1) };
    }

    fn select_panel(&mut self, i: usize) {
        self.sel_panel = i;
        self.sel_frame = 0;
        self.clamp_selection();
        self.ready_unless_drawing();
    }

    fn panel(&self) -> &Panel {
        &self.project.panels[self.sel_panel]
    }

    fn target_mut(&mut self) -> Option<&mut Drawing> {
        let p = self.project.panels.get_mut(self.sel_panel)?;
        match self.mode {
            Mode::Storyboard => Some(&mut p.sketch),
            Mode::Animation => {
                if p.frames.is_empty() && self.keep_objects && !p.sketch.objects.is_empty() {
                    let objects = p.sketch.objects.clone();
                    p.frames.push(Frame::new(Drawing { strokes: Vec::new(), objects }));
                    self.sel_frame = 0;
                }
                p.frames.get_mut(self.sel_frame).map(|f| {
                    f.auto = false;
                    &mut f.drawing
                })
            }
        }
    }

    fn save(&mut self, ctx: &egui::Context) {
        match save_project(&self.project) {
            Ok(path) => {
                self.dirty = false;
                self.say(ctx, format!("Enregistré : {}", path.display()));
            }
            Err(e) => self.say(ctx, format!("Impossible d'enregistrer : {e}")),
        }
    }

    fn load(&mut self, mut p: Project) {
        crate::stage::upgrade(&mut p);
        self.stop_plane();
        self.motion.rhythm = p.rhythm.min(3);
        self.motion.arc = p.arc;
        self.project = p;
        self.undo.clear();
        self.redo.clear();
        self.dirty = false;
        self.playing = None;
        self.sel_panel = 0;
        self.sel_frame = 0;
        self.sel_obj = None;
        self.clamp_selection();
        self.ready_unless_drawing();
    }

    fn start_play(&mut self, ctx: &egui::Context, kind: PlayKind) {
        let seq = match kind {
            PlayKind::Animatic => self.project.animatic_sequence(),
            PlayKind::Scene => self.project.scene_sequence(self.sel_panel),
            PlayKind::Film => self.project.film_sequence(),
        };
        if seq.is_empty() {
            return;
        }
        self.playing = Some(Playback {
            seq,
            start: ctx.input(|i| i.time),
            kind,
            idx: 0,
        });
    }

    fn toggle_play(&mut self, ctx: &egui::Context) {
        if self.playing.is_some() {
            self.playing = None;
        } else if self.mode == Mode::Storyboard {
            self.start_play(ctx, PlayKind::Animatic);
        } else {
            self.start_play(ctx, PlayKind::Scene);
        }
    }

    fn update_playback(&mut self, ctx: &egui::Context) {
        let fps = self.project.fps.max(1) as f64;
        let now = ctx.input(|i| i.time);
        let mut stop = false;
        if let Some(pb) = &mut self.playing {
            let mut idx = ((now - pb.start) * fps) as usize;
            if idx >= pb.seq.len() {
                if self.loop_play {
                    pb.start = now;
                    idx = 0;
                } else {
                    stop = true;
                    idx = pb.seq.len() - 1;
                }
            }
            pb.idx = idx;
            let shot = pb.seq[idx];
            self.sel_panel = shot.panel.min(self.project.panels.len() - 1);
            if let Some(f) = shot.frame {
                self.sel_frame = f;
            }
            ctx.request_repaint();
        }
        if stop {
            self.playing = None;
        }
    }

    fn step(&mut self, delta: i32) {
        self.playing = None;
        match self.mode {
            Mode::Storyboard => {
                let n = self.project.panels.len() as i32;
                let i = (self.sel_panel as i32 + delta).clamp(0, n - 1);
                self.select_panel(i as usize);
            }
            Mode::Animation => {
                let n = self.panel().frames.len() as i32;
                if n > 0 {
                    self.sel_frame = (self.sel_frame as i32 + delta).clamp(0, n - 1) as usize;
                }
            }
        }
    }

    // ------------------------------------------------------------ panel & frame edits

    fn duplicate_panel(&mut self) {
        self.push_undo();
        let mut p = self.panel().clone();
        p.title = format!("{} (copie)", p.title);
        self.project.panels.insert(self.sel_panel + 1, p);
        self.renumber();
        self.select_panel(self.sel_panel + 1);
    }

    fn delete_panel(&mut self) {
        self.playing = None;
        self.push_undo();
        if self.project.panels.len() <= 1 {
            self.project.panels[0] = Panel::new(1);
        } else {
            self.project.panels.remove(self.sel_panel);
            self.renumber();
        }
        self.clamp_selection();
    }

    fn move_panel(&mut self, delta: i32) {
        let j = self.sel_panel as i32 + delta;
        if j < 0 || j >= self.project.panels.len() as i32 {
            return;
        }
        self.push_undo();
        self.project.panels.swap(self.sel_panel, j as usize);
        self.sel_panel = j as usize;
    }

    fn add_frame(&mut self, copy_current: bool) {
        self.playing = None;
        // Someone drawing by hand, on the sheet or on a model, keeps the pencil.
        let by_hand = self.paint_obj
            || self.on_plane.is_some()
            || (matches!(self.tool, Tool::Pen | Tool::Eraser)
                && self.panel().frames.get(self.sel_frame).is_some_and(|f| !f.drawing.strokes.is_empty()));
        self.push_undo();
        let keep = self.keep_objects;
        let p = &mut self.project.panels[self.sel_panel];
        let f = if copy_current {
            let mut f = p.frames.get(self.sel_frame).cloned().unwrap_or_default();
            f.auto = false;
            f
        } else {
            // the objects carry on from one image to the next, the free strokes don't
            let objects = if keep {
                p.frames
                    .get(self.sel_frame)
                    .map(|f| f.drawing.objects.clone())
                    .unwrap_or_else(|| p.sketch.objects.clone())
            } else {
                Vec::new()
            };
            Frame::new(Drawing {
                strokes: Vec::new(),
                objects,
            })
        };
        let at = if p.frames.is_empty() { 0 } else { self.sel_frame + 1 };
        p.frames.insert(at, f);
        self.sel_frame = at;
        if !by_hand {
            self.ready_models();
        }
    }

    fn delete_frame(&mut self) {
        if self.panel().frames.is_empty() {
            return;
        }
        self.playing = None;
        self.clamp_selection();
        self.push_undo();
        self.project.panels[self.sel_panel].frames.remove(self.sel_frame);
        self.clamp_selection();
    }

    fn move_frame(&mut self, delta: i32) {
        let n = self.panel().frames.len() as i32;
        let j = self.sel_frame as i32 + delta;
        if j < 0 || j >= n {
            return;
        }
        self.push_undo();
        self.project.panels[self.sel_panel]
            .frames
            .swap(self.sel_frame, j as usize);
        self.sel_frame = j as usize;
    }

    fn clear_drawing(&mut self) {
        let empty = match self.mode {
            Mode::Storyboard => self.panel().sketch.is_empty(),
            Mode::Animation => self
                .panel()
                .frames
                .get(self.sel_frame)
                .is_none_or(|f| f.drawing.is_empty()),
        };
        if empty {
            return;
        }
        self.push_undo();
        if let Some(d) = self.target_mut() {
            d.strokes.clear();
            d.objects.clear();
        }
    }

    // ------------------------------------------------------------ input

    fn shortcuts(&mut self, ctx: &egui::Context) {
        let cmd_shift = Modifiers::COMMAND | Modifiers::SHIFT;
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::S)) {
            self.save(ctx);
        }
        if ctx.egui_wants_keyboard_input() || self.dialog != Dialog::None {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(cmd_shift, Key::Z) || i.consume_key(Modifiers::COMMAND, Key::Y)) {
            self.do_redo();
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Z)) {
            self.do_undo();
        }
        let (b, e, left, right, space, n, d) = ctx.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::B),
                i.consume_key(Modifiers::NONE, Key::E),
                i.consume_key(Modifiers::NONE, Key::ArrowLeft),
                i.consume_key(Modifiers::NONE, Key::ArrowRight),
                i.consume_key(Modifiers::NONE, Key::Space),
                i.consume_key(Modifiers::NONE, Key::N),
                i.consume_key(Modifiers::NONE, Key::D),
            )
        });
        if b {
            self.tool = Tool::Pen;
        }
        if e {
            self.tool = Tool::Eraser;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::O)) {
            self.tool = Tool::Object;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::V)) {
            self.tool = Tool::Scene;
        }
        if self.tool == Tool::Object
            && ctx.input_mut(|i| {
                i.consume_key(Modifiers::NONE, Key::Delete) || i.consume_key(Modifiers::NONE, Key::Backspace)
            })
        {
            if let Some(i) = self.sel_obj_index() {
                self.push_undo();
                if let Some(d) = self.target_mut() {
                    d.objects.remove(i);
                }
                self.sel_obj = None;
            }
        }
        if left {
            self.step(-1);
        }
        if right {
            self.step(1);
        }
        if space {
            self.toggle_play(ctx);
        }
        if n && self.mode == Mode::Animation {
            self.add_frame(false);
        }
        if d && self.mode == Mode::Animation {
            self.add_frame(true);
        }
    }

    // ------------------------------------------------------------ screenshot

    fn screenshot_logic(&mut self, ctx: &egui::Context) {
        let Some(path) = self.screenshot.clone() else {
            return;
        };
        self.frame_no += 1;
        ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
        ctx.request_repaint();
        if let Some(at) = self.shot_saved_at {
            if self.frame_no > at + 30 {
                std::process::exit(0);
            }
            return;
        }
        let data = self.shot_data.lock().unwrap().take();
        if let Some(img) = data {
            let [w, h] = img.size;
            let bytes: Vec<u8> = img
                .pixels
                .iter()
                .flat_map(|c| c.to_srgba_unmultiplied())
                .collect();
            if let Some(parent) = path.parent() {
                if !parent.as_os_str().is_empty() {
                    let _ = std::fs::create_dir_all(parent);
                }
            }
            match image::RgbaImage::from_raw(w as u32, h as u32, bytes) {
                Some(buf) => {
                    if let Err(e) = buf.save(&path) {
                        eprintln!("screenshot: {e}");
                    }
                }
                None => eprintln!("screenshot: bad image size"),
            }
            self.shot_saved_at = Some(self.frame_no);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if self.frame_no >= 120 && self.frame_no % 60 == 0 {
            let slot = self.shot_data.clone();
            let c2 = ctx.clone();
            ctx.request_screenshot(move |img| {
                *slot.lock().unwrap() = Some(img);
                c2.request_repaint();
            });
        }
    }

    // ------------------------------------------------------------ top bar

    fn top_bar(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            ui.label(RichText::new("🎬 Croquade").size(19.0).strong().color(ACCENT));
            ui.add_space(10.0);
            for (m, label) in [
                (Mode::Storyboard, "① Storyboard"),
                (Mode::Animation, "② Animation image par image"),
            ] {
                let sel = self.mode == m;
                let text = RichText::new(label).size(15.0).strong();
                let b = egui::Button::selectable(sel, text).min_size(Vec2::new(0.0, 30.0));
                if ui.add(b).clicked() && !sel {
                    self.mode = m;
                    self.sb_view = SbView::Draw;
                    self.playing = None;
                    self.clamp_selection();
                    self.ready_models();
                }
                if m == Mode::Storyboard {
                    ui.label(RichText::new("→").size(16.0).color(TEXT_SOFT));
                }
            }
            ui.add_space(12.0);
            ui.separator();
            ui.label("Projet :");
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.project.name).desired_width(230.0),
            );
            if r.changed() {
                self.dirty = true;
            }
            if self.dirty {
                ui.label(RichText::new("● modifié").color(ACCENT).small());
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("📤 Exporter…").clicked() {
                    self.dialog = Dialog::Export;
                }
                if ui.button("💾 Enregistrer").on_hover_text("Ctrl+S").clicked() {
                    self.save(&ctx);
                }
                if ui.button("📂 Ouvrir…").clicked() {
                    self.dialog = Dialog::Open;
                }
                if ui.button("🗋 Nouveau").clicked() {
                    self.dialog = Dialog::New;
                }
            });
        });
    }

    // ------------------------------------------------------------ tools (left)

    fn tools(&mut self, ui: &mut Ui) {
        ui.add_space(6.0);
        ui.label(RichText::new("Outils").strong().size(15.0));
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            let pen = egui::Button::selectable(self.tool == Tool::Pen, RichText::new("✏ Crayon").size(14.0))
                .min_size(Vec2::new(78.0, 34.0));
            if ui.add(pen).on_hover_text("Raccourci : B — Maj pour un trait droit").clicked() {
                self.tool = Tool::Pen;
            }
            let er = egui::Button::selectable(self.tool == Tool::Eraser, RichText::new("◻ Gomme").size(14.0))
                .min_size(Vec2::new(78.0, 34.0));
            if ui.add(er).on_hover_text("Raccourci : E").clicked() {
                self.tool = Tool::Eraser;
            }
        });
        ui.horizontal(|ui| {
            let ob = egui::Button::selectable(self.tool == Tool::Object, RichText::new("🧩 Objets").size(14.0))
                .min_size(Vec2::new(78.0, 34.0));
            if ui.add(ob).on_hover_text("Bibliothèque d'objets à poser, tourner et articuler (O)").clicked() {
                self.tool = Tool::Object;
            }
            let sc = egui::Button::selectable(self.tool == Tool::Scene, RichText::new("📷 Scène").size(14.0))
                .min_size(Vec2::new(78.0, 34.0));
            if ui.add(sc).on_hover_text("Déplacer la caméra, ajouter des plans de fond (V)").clicked() {
                self.tool = Tool::Scene;
            }
        });
        ui.add_space(8.0);
        if self.paint_obj && self.tool != Tool::Object {
            let name = self
                .sel_obj_index()
                .and_then(|i| self.target()?.objects.get(i)?.template())
                .map(|t| t.name)
                .unwrap_or("l'objet");
            egui::Frame::new().fill(ACCENT_SOFT).corner_radius(6.0).inner_margin(8.0).show(ui, |ui| {
                ui.label(RichText::new(format!("✏ Dessin sur : {name}")).strong());
                ui.label(
                    RichText::new("Les traits restent collés au volume et suivent ses mouvements.")
                        .small()
                        .color(TEXT_SOFT),
                );
                if ui.button("✔ Terminer").clicked() {
                    self.paint_obj = false;
                    self.tool = Tool::Object;
                }
            });
            ui.add_space(8.0);
        }
        if let Some(name) = self.plane_index().map(|i| self.plane_name(i)) {
            egui::Frame::new().fill(ACCENT_SOFT).corner_radius(6.0).inner_margin(8.0).show(ui, |ui| {
                ui.label(RichText::new(format!("🖌 Peinture sur : {name}")).strong());
                ui.label(
                    RichText::new("Les traits restent collés au plan, derrière les modèles.")
                        .small()
                        .color(TEXT_SOFT),
                );
                let mut facing = self.work_cam.is_some();
                if ui.checkbox(&mut facing, "Voir le plan de face").changed() {
                    self.face_plane(facing);
                }
                if ui.button("✔ Terminer").clicked() {
                    self.stop_plane();
                    self.tool = Tool::Scene;
                }
            });
            ui.add_space(8.0);
        }
        if self.tool == Tool::Object {
            self.library(ui);
        } else if self.tool == Tool::Scene {
            ui.label(RichText::new("Déplacer la caméra").strong());
            for t in [
                "Glissez sur l'image : la caméra tourne autour de la scène et prend de la hauteur.",
                "Molette : la caméra zoome.",
                "Maj + glisser : la scène se décale.",
                "Avec les autres outils, le bouton droit de la souris fait la même chose.",
            ] {
                ui.label(RichText::new(t).small().color(TEXT_SOFT));
            }
        } else {
        let size = if self.tool == Tool::Pen {
            &mut self.pen_size
        } else {
            &mut self.eraser_size
        };
        ui.label("Taille");
        ui.add(egui::Slider::new(size, 1.0..=60.0).max_decimals(0));
        // preview dot
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 46.0), Sense::hover());
        let p = ui.painter();
        p.rect_filled(r, 6.0, Color32::WHITE);
        let rad = (*size * 0.5).min(21.0).max(0.8);
        if self.tool == Tool::Pen {
            p.circle_filled(r.center(), rad, self.color);
        } else {
            p.circle_stroke(r.center(), rad, egui::Stroke::new(1.5, TEXT_SOFT));
        }

        ui.add_space(8.0);
        ui.label("Couleur");
        egui::Grid::new("palette").spacing([5.0, 5.0]).show(ui, |ui| {
            for (i, c) in PALETTE.iter().enumerate() {
                let col = Color32::from_rgb(c[0], c[1], c[2]);
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::click());
                let p = ui.painter();
                p.rect_filled(rect, 6.0, col);
                let sel = self.color == col;
                let stroke = if sel {
                    egui::Stroke::new(3.0, ACCENT)
                } else {
                    egui::Stroke::new(1.0, Color32::from_gray(170))
                };
                p.rect_stroke(rect, 6.0, stroke, StrokeKind::Outside);
                if resp.clicked() {
                    self.color = col;
                    self.tool = Tool::Pen;
                }
                if i % 4 == 3 {
                    ui.end_row();
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label("Autre :");
            egui::color_picker::color_edit_button_srgba(
                ui,
                &mut self.color,
                egui::color_picker::Alpha::Opaque,
            );
        });
        }

        ui.add_space(10.0);
        ui.separator();
        ui.horizontal(|ui| {
            if ui
                .add_enabled(!self.undo.is_empty(), egui::Button::new("↶ Annuler"))
                .on_hover_text("Ctrl+Z")
                .clicked()
            {
                self.do_undo();
            }
            if ui
                .add_enabled(!self.redo.is_empty(), egui::Button::new("↷ Rétablir"))
                .on_hover_text("Ctrl+Maj+Z")
                .clicked()
            {
                self.do_redo();
            }
        });
        let what = if self.mode == Mode::Storyboard {
            "🗑 Effacer le croquis"
        } else {
            "🗑 Effacer l'image"
        };
        if ui.button(what).clicked() {
            self.clear_drawing();
        }
        ui.add_space(10.0);
        ui.separator();
        let tip = if self.mode == Mode::Storyboard {
            "Étape 1 : dessinez chaque case de votre histoire, puis notez l'action, le dialogue et la durée à droite."
        } else {
            "Étape 2 : chaque case devient une scène. Le croquis bleu sert de guide, l'image précédente apparaît en rouge pâle."
        };
        ui.label(RichText::new(tip).small().color(TEXT_SOFT));
        ui.add_space(4.0);
        ui.label(
            RichText::new("Espace : lecture · ← → : naviguer · N : nouvelle image · D : dupliquer · Deux doigts : zoomer et déplacer la feuille · Ctrl+molette : zoom")
                .small()
                .color(TEXT_SOFT),
        );
        let since = ui.input(|i| i.time) - self.status_time;
        if !self.status.is_empty() && (since < 8.0 || self.status_time == 0.0) {
            ui.add_space(8.0);
            ui.label(RichText::new(&self.status).small().color(ACCENT));
        }
    }

    // ------------------------------------------------------------ details (right)

    fn storyboard_details(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let n = self.project.panels.len();
        let i = self.sel_panel;
        ui.add_space(6.0);
        ui.label(RichText::new(format!("Case {} sur {}", i + 1, n)).strong().size(16.0));
        ui.add_space(4.0);
        let mut changed = false;
        {
            let p = &mut self.project.panels[i];
            ui.label("Titre");
            changed |= ui
                .add(egui::TextEdit::singleline(&mut p.title).desired_width(f32::INFINITY))
                .changed();
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label("Plan").on_hover_text("Une note de cadrage pour vous repérer, reprise sous la case et dans la vue planche. Elle ne change pas l’image.");
                egui::ComboBox::from_id_salt("shot")
                    .width(170.0)
                    .selected_text(SHOTS[p.shot.min(SHOTS.len() - 1)])
                    .show_ui(ui, |ui| {
                        for (k, s) in SHOTS.iter().enumerate() {
                            changed |= ui.selectable_value(&mut p.shot, k, *s).changed();
                        }
                    });
            });
            ui.horizontal(|ui| {
                ui.label("Durée");
                changed |= ui
                    .add(
                        egui::DragValue::new(&mut p.duration)
                            .range(0.2..=60.0)
                            .speed(0.05)
                            .max_decimals(1)
                            .custom_formatter(|v, _| format!("{v:.1} s").replace('.', ","))
                            .custom_parser(|t| t.trim_end_matches('s').trim().replace(',', ".").parse().ok()),
                    )
                    .changed();
                ui.label(
                    RichText::new(format!("= {} images", p.planned_images(self.project.fps)))
                        .color(TEXT_SOFT),
                );
            });
            ui.add_space(4.0);
            ui.label("Action / description");
            changed |= ui
                .add(
                    egui::TextEdit::multiline(&mut p.action)
                        .desired_rows(4)
                        .desired_width(f32::INFINITY)
                        .hint_text("Que se passe-t-il dans cette case ?"),
                )
                .changed();
            ui.label("Dialogue / son");
            changed |= ui
                .add(
                    egui::TextEdit::multiline(&mut p.dialogue)
                        .desired_rows(2)
                        .desired_width(f32::INFINITY)
                        .hint_text("Paroles, bruitages, musique…"),
                )
                .changed();
        }
        if changed {
            self.dirty = true;
        }
        let d = self.panel().duration;
        if n > 1
            && self.project.panels.iter().any(|p| p.duration != d)
            && ui
                .button("Même durée pour toutes les cases")
                .on_hover_text("Une durée courte accélère le mouvement")
                .clicked()
        {
            self.push_undo();
            for p in &mut self.project.panels {
                p.duration = d;
            }
        }
        self.still_ui(ui);
        if self.tool != Tool::Scene {
            self.camera_ui(ui);
        }
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(i > 0, egui::Button::new("◀ Avancer")).on_hover_text("La case passe avant la précédente").clicked() {
                self.move_panel(-1);
            }
            if ui.add_enabled(i + 1 < n, egui::Button::new("Reculer ▶")).on_hover_text("La case passe après la suivante").clicked() {
                self.move_panel(1);
            }
            if ui.button("⧉ Dupliquer").clicked() {
                self.duplicate_panel();
            }
            if ui.button("🗑 Supprimer").clicked() {
                self.delete_panel();
            }
        });
        self.insert_ui(ui);
        if !matches!(self.tool, Tool::Object | Tool::Scene) && self.project.panels.iter().any(|p| !p.sketch.objects.is_empty()) {
            ui.add_space(6.0);
            self.motion_ui(ui);
        }

        ui.add_space(8.0);
        ui.separator();
        ui.label(RichText::new("Animatique").strong());
        let total: f32 = self.project.panels.iter().map(|p| p.duration).sum();
        ui.label(
            RichText::new(format!(
                "{} cases · {} au total",
                n,
                fmt_secs(total)
            ))
            .color(TEXT_SOFT),
        );
        self.fps_row(ui);
        ui.horizontal(|ui| {
            let playing = matches!(&self.playing, Some(p) if p.kind == PlayKind::Animatic);
            let label = if playing { "⏹ Arrêter" } else { "▶ Voir l'animatique" };
            if ui.button(label).on_hover_text("Fait défiler les cases selon leur durée : leurs images si elles sont animées, sinon leur croquis (Espace)").clicked() {
                if playing {
                    self.playing = None;
                } else {
                    self.start_play(&ctx, PlayKind::Animatic);
                }
            }
            ui.checkbox(&mut self.loop_play, "En boucle");
        });

        ui.add_space(8.0);
        ui.separator();
        let go = egui::Button::new(
            RichText::new("Animer cette case  →").strong().color(Color32::WHITE),
        )
        .fill(ACCENT)
        .min_size(Vec2::new(ui.available_width(), 34.0));
        if ui.add(go).clicked() {
            self.mode = Mode::Animation;
            self.sb_view = SbView::Draw;
            self.playing = None;
            self.sel_frame = 0;
            self.clamp_selection();
            self.ready_models();
        }
    }

    fn fps_row(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label("Images par seconde");
            if ui
                .add(egui::DragValue::new(&mut self.project.fps).range(1..=60))
                .changed()
            {
                self.dirty = true;
            }
        });
    }

    fn animation_details(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let fps = self.project.fps;
        let i = self.sel_panel;
        ui.add_space(6.0);
        {
            let p = &self.project.panels[i];
            ui.label(
                RichText::new(format!("Scène {} : {}", i + 1, p.title))
                    .strong()
                    .size(16.0),
            );
            egui::Frame::new()
                .fill(Color32::WHITE)
                .corner_radius(6.0)
                .inner_margin(8.0)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new(format!(
                            "Storyboard · {} · {}",
                            cases::shot_name(p),
                            fmt_secs(p.duration)
                        ))
                        .small()
                        .color(TEXT_SOFT),
                    );
                    if !p.action.is_empty() {
                        ui.label(&p.action);
                    }
                    if !p.dialogue.is_empty() {
                        ui.label(RichText::new(&p.dialogue).italics().color(TEXT_SOFT));
                    }
                });
            ui.add_space(4.0);
            let planned = p.planned_images(fps);
            let done = p.animated_images();
            ui.label(format!(
                "Prévu : {planned} images · animé : {done} images"
            ));
            let frac = (done as f32 / planned as f32).min(1.0);
            ui.add(egui::ProgressBar::new(frac).fill(if done >= planned {
                NEXT_TINT
            } else {
                ACCENT
            }));
        }

        ui.add_space(8.0);
        ui.separator();
        let nf = self.panel().frames.len();
        if nf == 0 {
            ui.label(RichText::new("Aucune image pour l'instant").strong());
            ui.label(
                RichText::new("Dessinez sur la feuille, ou posez un modèle : la première image se crée toute seule.")
                    .color(TEXT_SOFT),
            );
        } else {
            ui.label(RichText::new(format!("Image {} sur {}", self.sel_frame + 1, nf)).strong());
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button("✚ Nouvelle image").on_hover_text("N").clicked() {
                self.add_frame(false);
            }
            if ui
                .add_enabled(nf > 0, egui::Button::new("⧉ Dupliquer"))
                .on_hover_text("Copie l'image pour la modifier légèrement (D)")
                .clicked()
            {
                self.add_frame(true);
            }
            if ui.add_enabled(nf > 0, egui::Button::new("🗑 Supprimer")).clicked() {
                self.delete_frame();
            }
            if ui
                .add_enabled(self.sel_frame > 0, egui::Button::new("◀"))
                .on_hover_text("Déplacer vers la gauche")
                .clicked()
            {
                self.move_frame(-1);
            }
            if ui
                .add_enabled(self.sel_frame + 1 < nf, egui::Button::new("▶"))
                .on_hover_text("Déplacer vers la droite")
                .clicked()
            {
                self.move_frame(1);
            }
        });
        if !matches!(self.tool, Tool::Object | Tool::Scene) {
            ui.add_space(4.0);
            self.motion_ui(ui);
            ui.add_space(4.0);
        }
        if ui
            .add_enabled(
                self.sel_frame > 0 && !self.panel().sketch.objects.is_empty(),
                egui::Button::new("🧩 Reprendre les modèles du storyboard"),
            )
            .on_hover_text("Remet les modèles à la place qu'ils ont dans la case du storyboard")
            .clicked()
        {
            self.copy_sketch_objects();
        }
        let sf = self.sel_frame;
        if let Some(mut hold) = self.panel().frames.get(sf).map(|f| f.hold) {
            ui.horizontal(|ui| {
                ui.label("Reste affichée");
                if ui
                    .add(egui::DragValue::new(&mut hold).range(1..=48).suffix(" image(s)"))
                    .on_hover_text("2 = « animer en deux » : chaque dessin reste 2 images")
                    .changed()
                {
                    self.push_undo();
                    self.project.panels[self.sel_panel].frames[sf].hold = hold;
                }
            });
        }

        ui.add_space(8.0);
        ui.separator();
        if self.tool != Tool::Scene {
            self.camera_ui(ui);
        }
        ui.add_space(8.0);
        ui.separator();
        ui.label(RichText::new("Calque guide et pelure d'oignon").strong());
        ui.checkbox(&mut self.show_guide, "Croquis du storyboard en guide");
        ui.add_enabled(
            self.show_guide,
            egui::Slider::new(&mut self.guide_opacity, 0.05..=0.8).show_value(false).text("opacité"),
        );
        ui.horizontal(|ui| {
            ui.label(RichText::new("■").color(PREV_TINT));
            ui.add(egui::DragValue::new(&mut self.onion_prev).range(0..=3));
            ui.label("images avant");
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("■").color(NEXT_TINT));
            ui.add(egui::DragValue::new(&mut self.onion_next).range(0..=3));
            ui.label("images après");
        });

        ui.add_space(8.0);
        ui.separator();
        ui.label(RichText::new("Lecture").strong());
        self.fps_row(ui);
        ui.horizontal_wrapped(|ui| {
            let kind = self.playing.as_ref().map(|p| p.kind);
            let l1 = if kind == Some(PlayKind::Scene) { "⏹ Arrêter" } else { "▶ La scène" };
            if ui.button(l1).on_hover_text("Espace").clicked() {
                if kind == Some(PlayKind::Scene) {
                    self.playing = None;
                } else {
                    self.start_play(&ctx, PlayKind::Scene);
                }
            }
            let l2 = if kind == Some(PlayKind::Film) { "⏹ Arrêter" } else { "▶ Tout le film" };
            if ui
                .button(l2)
                .on_hover_text("Les scènes pas encore animées montrent leur croquis")
                .clicked()
            {
                if kind == Some(PlayKind::Film) {
                    self.playing = None;
                } else {
                    self.start_play(&ctx, PlayKind::Film);
                }
            }
            ui.checkbox(&mut self.loop_play, "En boucle");
        });
        ui.add_space(8.0);
        if ui.button("← Retour au storyboard").clicked() {
            self.mode = Mode::Storyboard;
            self.playing = None;
        }
    }

    // ------------------------------------------------------------ bottom strips

    fn animation_strip(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        // scenes row
        ScrollArea::horizontal().id_salt("scene_row").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Scènes :").strong());
                let mut clicked = None;
                for (i, p) in self.project.panels.iter().enumerate() {
                    let txt = format!("{}. {}  ({})", i + 1, p.title, p.frames.len());
                    let sel = i == self.sel_panel;
                    let b = egui::Button::selectable(sel, txt);
                    if ui.add(b).on_hover_text("Nombre d'images entre parenthèses").clicked() {
                        clicked = Some(i);
                    }
                }
                if let Some(i) = clicked {
                    self.playing = None;
                    self.select_panel(i);
                }
            });
        });
        ui.add_space(2.0);
        let pi = self.sel_panel;
        ScrollArea::horizontal().id_salt("frame_strip").show(ui, |ui| {
            ui.horizontal(|ui| {
                // the storyboard reference
                ui.vertical(|ui| {
                    ui.set_width(128.0);
                    let p = &self.project.panels[pi];
                    thumb(ui, Vec2::new(128.0, 72.0), false, |pa, rect| {
                        paint_drawing(pa, rect, &p.sketch, &p.camera, Some(GUIDE_TINT), 0.8);
                    });
                    ui.label(RichText::new("Croquis (guide)").small().color(GUIDE_TINT));
                });
                ui.separator();
                let mut clicked = None;
                let cam = self.project.panels[pi].camera;
                let frames = &self.project.panels[pi].frames;
                let project = &self.project;
                for (fi, f) in frames.iter().enumerate() {
                    ui.vertical(|ui| {
                        ui.set_width(128.0);
                        let r = thumb(ui, Vec2::new(128.0, 72.0), fi == self.sel_frame, |pa, rect| {
                            cases::paint_still(pa, rect, project.panels[pi].still.as_ref());
                            paint_set(pa, rect, &f.drawing, &cam, &project.decor_of(pi, fi));
                            number_badge(pa, rect, &format!("{}", fi + 1));
                        });
                        if fi == self.sel_frame && self.strip_at != (pi, fi) {
                            self.strip_at = (pi, fi);
                            r.scroll_to_me(Some(Align::Center));
                        }
                        if r.clicked() {
                            clicked = Some(fi);
                        }
                        let mut hold = if f.hold > 1 {
                            format!("Image {} · ×{}", fi + 1, f.hold)
                        } else {
                            format!("Image {}", fi + 1)
                        };
                        if f.auto {
                            hold += " · calculée";
                        }
                        ui.label(RichText::new(hold).small().color(TEXT_SOFT));
                    });
                }
                if let Some(fi) = clicked {
                    self.playing = None;
                    self.sel_frame = fi;
                }
                if add_card(ui, Vec2::new(110.0, 72.0), "✚\nNouvelle image").clicked() {
                    self.sel_frame = self.project.panels[pi].frames.len().saturating_sub(1);
                    self.add_frame(false);
                }
            });
        });
    }

    // ------------------------------------------------------------ center

    /// The images of the scene laid out like the cases of the storyboard.
    fn images_view(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().id_salt("images_sheet").show(ui, |ui| {
            ui.add_space(8.0);
            let (mut clicked, mut add) = (None, false);
            let size = Vec2::new(224.0, 126.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(14.0, 14.0);
                let p = &self.project.panels[self.sel_panel];
                for (i, f) in p.frames.iter().enumerate() {
                    let r = thumb(ui, size, i == self.sel_frame, |pa, rect| {
                        cases::paint_still(pa, rect, p.still.as_ref());
                        paint_set(pa, rect, &f.drawing, &p.camera, &self.project.decor_of(self.sel_panel, i));
                        let held = if f.hold > 1 { format!(" · ×{}", f.hold) } else { String::new() };
                        number_badge(pa, rect, &format!("{}{held}", i + 1));
                    });
                    if r.on_hover_text("Cliquez pour modifier cette image").clicked() {
                        clicked = Some(i);
                    }
                }
                add = add_card(ui, size, "✚\nNouvelle image").clicked();
            });
            if add {
                self.sel_frame = self.panel().frames.len().saturating_sub(1);
                self.add_frame(false);
                self.sb_view = SbView::Draw;
            } else if let Some(i) = clicked {
                self.sel_frame = i;
                self.sb_view = SbView::Draw;
            }
        });
    }

    fn center(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        // header line
        ui.horizontal(|ui| {
            match self.mode {
                Mode::Storyboard => {
                    let p = self.panel();
                    ui.label(
                        RichText::new(format!("Case {} — {}", self.sel_panel + 1, p.title))
                            .strong()
                            .size(15.0),
                    );
                    ui.label(
                        RichText::new(format!(
                            "{} · {}",
                            cases::shot_name(p),
                            fmt_secs(p.duration)
                        ))
                        .color(TEXT_SOFT),
                    );
                }
                Mode::Animation => {
                    let p = self.panel();
                    let fr = if p.frames.is_empty() {
                        "aucune image".to_string()
                    } else {
                        format!("image {} / {}", self.sel_frame + 1, p.frames.len())
                    };
                    ui.label(
                        RichText::new(format!("Scène {} — {}", self.sel_panel + 1, p.title))
                            .strong()
                            .size(15.0),
                    );
                    ui.label(RichText::new(fr).color(TEXT_SOFT));
                }
            }
            let (sheet, draw) = match self.mode {
                Mode::Storyboard => ("🗂 Vue planche", "✏ Dessiner la case"),
                Mode::Animation => ("🗂 Toutes les images", "✏ Modifier l'image"),
            };
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.selectable_value(&mut self.sb_view, SbView::Sheet, sheet);
                ui.selectable_value(&mut self.sb_view, SbView::Draw, draw);
            });
        });
        // Playing always shows the big picture.
        if self.mode == Mode::Animation && self.sb_view == SbView::Sheet && self.playing.is_none() {
            self.images_view(ui);
            return;
        }
        if self.mode == Mode::Storyboard && self.sb_view == SbView::Sheet {
            self.sheet_view(ui);
            return;
        }

        let avail = ui.available_size() - Vec2::new(0.0, 44.0);
        let w = avail.x.min(avail.y * CANVAS_W / CANVAS_H).max(160.0);
        let size = Vec2::new(w, w * CANVAS_H / CANVAS_W);
        ui.vertical_centered(|ui| {
            self.canvas(ui, size);
        });
        ui.add_space(6.0);
        // transport bar
        ui.vertical_centered(|ui| {
            ui.horizontal(|ui| {
                let bar_w = 600.0;
                ui.add_space(((ui.available_width() - bar_w) * 0.5).max(0.0));
                let (prev, next, unit) = if self.mode == Mode::Storyboard {
                    ("◀ Case précédente", "Case suivante ▶", "")
                } else {
                    ("◀ Image précédente", "Image suivante ▶", "")
                };
                let _ = unit;
                if ui.button(prev).clicked() {
                    self.step(-1);
                }
                let label = if self.playing.is_some() { "⏹ Stop" } else { "▶ Lecture" };
                let b = egui::Button::new(RichText::new(label).strong().color(Color32::WHITE))
                    .fill(ACCENT)
                    .min_size(Vec2::new(96.0, 0.0));
                if ui.add(b).on_hover_text("Espace").clicked() {
                    self.toggle_play(&ctx);
                }
                if ui.button(next).clicked() {
                    self.step(1);
                }
                ui.separator();
                let view = self.last_view;
                if ui.add_enabled(self.view_zoom > 1.0, egui::Button::new("🔍−")).on_hover_text("Dézoomer").clicked() {
                    self.zoom_at(view, view.center(), 1.0 / 1.25);
                }
                ui.label(format!("{:.0} %", self.view_zoom * 100.0));
                if ui.add_enabled(self.view_zoom < MAX_ZOOM, egui::Button::new("🔍+")).on_hover_text("Zoomer (ou pincer à deux doigts)").clicked() {
                    self.zoom_at(view, view.center(), 1.25);
                }
                if ui.add_enabled(self.view_zoom > 1.0, egui::Button::new("Ajuster")).on_hover_text("Revoir toute la feuille").clicked() {
                    self.view_zoom = 1.0;
                    self.view_pan = Vec2::ZERO;
                }
            });
        });
    }

    /// The whole sheet in screen space, given the visible area.
    fn content_rect(&self, view: Rect) -> Rect {
        Rect::from_center_size(view.center() + self.view_pan, view.size() * self.view_zoom)
    }

    /// Zooms by `factor`, keeping the point under `anchor` in place.
    fn zoom_at(&mut self, view: Rect, anchor: Pos2, factor: f32) {
        if !view.is_positive() || !factor.is_finite() {
            return;
        }
        let old = self.content_rect(view);
        let new_zoom = (self.view_zoom * factor).clamp(1.0, MAX_ZOOM);
        let k = new_zoom / self.view_zoom;
        let new_min = anchor - (anchor - old.min) * k;
        self.view_zoom = new_zoom;
        let new_size = view.size() * new_zoom;
        self.view_pan = (new_min + new_size * 0.5) - view.center();
        self.clamp_pan(view);
    }

    /// Keeps the sheet covering the visible area.
    fn clamp_pan(&mut self, view: Rect) {
        let max = view.size() * (self.view_zoom - 1.0) * 0.5;
        self.view_pan.x = self.view_pan.x.clamp(-max.x, max.x);
        self.view_pan.y = self.view_pan.y.clamp(-max.y, max.y);
    }

    /// Drops the stroke being drawn (a second finger turned it into a gesture).
    fn cancel_stroke(&mut self) {
        if self.stroking {
            self.stroking = false;
            if let Some(p) = self.undo.pop() {
                self.project = p.open();
                self.clamp_selection();
            }
        }
    }

    /// Two-finger pinch/pan on a touch table, Ctrl+wheel or trackpad pinch, wheel to pan.
    fn handle_zoom_gestures(&mut self, ui: &mut Ui, resp: &Response, view: Rect) {
        let (multi, any_touch) = ui.input(|i| (i.multi_touch(), i.any_touches()));
        match multi.filter(|m| m.num_touches >= 2) {
            Some(mt) if self.gesturing || view.contains(mt.start_pos) => {
                if !self.gesturing {
                    self.cancel_stroke();
                    self.gesturing = true;
                }
                self.zoom_at(view, mt.center_pos, mt.zoom_delta);
                self.view_pan += mt.translation_delta;
                self.clamp_pan(view);
                ui.ctx().request_repaint();
            }
            _ => {
                if self.gesturing && !any_touch {
                    self.gesturing = false;
                }
                if !self.gesturing && resp.contains_pointer() {
                    let z = ui.input(|i| i.zoom_delta());
                    if z != 1.0 {
                        let anchor = resp.hover_pos().unwrap_or(view.center());
                        self.zoom_at(view, anchor, z);
                    } else if self.tool == Tool::Scene && self.playing.is_none() {
                        let (d, now) = ui.input(|i| (i.smooth_scroll_delta().y, i.time));
                        self.zoom_camera(d, now);
                    } else if self.view_zoom > 1.0 {
                        let d = ui.input(|i| i.smooth_scroll_delta());
                        if d != Vec2::ZERO {
                            self.view_pan += d;
                            self.clamp_pan(view);
                        }
                    }
                }
            }
        }
        self.clamp_pan(view);
    }

    fn canvas(&mut self, ui: &mut Ui, size: Vec2) {
        let (resp, painter) = ui.allocate_painter(size, Sense::drag());
        let view = resp.rect;
        self.last_view = view;
        self.handle_zoom_gestures(ui, &resp, view);
        // `rect` is the whole sheet, possibly zoomed beyond the visible area `view`
        let rect = self.content_rect(view);
        let scale = rect.width() / CANVAS_W;
        painter.rect_filled(view.translate(Vec2::new(3.0, 5.0)), 4.0, Color32::from_black_alpha(45));
        painter.rect_filled(view, 2.0, Color32::WHITE);
        let clip = painter.with_clip_rect(view);

        if let Some(pb) = &self.playing {
            let shot = pb.seq[pb.idx.min(pb.seq.len() - 1)];
            cases::paint_still(&clip, rect, self.project.panels.get(shot.panel).and_then(|p| p.still.as_ref()));
            if let Some(d) = self.project.drawing_for(shot) {
                paint_set(&clip, rect, &d, &self.project.camera_for(shot), &self.project.decor_for(shot));
                paint_strokes(&clip, rect, self.project.veil_for(shot).iter(), None, 1.0);
            }
            let label = match shot.frame {
                Some(f) => format!("Scène {} · image {}", shot.panel + 1, f + 1),
                None if shot.way.is_some() => format!("Case {} → {}", shot.panel + 1, shot.panel + 2),
                None => format!("Case {} (croquis)", shot.panel + 1),
            };
            let t = format!(
                "▶ {label} · {:.1} s",
                pb.idx as f32 / self.project.fps.max(1) as f32
            )
            .replace('.', ",");
            let pos = view.left_top() + Vec2::new(10.0, 10.0);
            let galley = painter.layout_no_wrap(t, egui::FontId::proportional(13.0), Color32::WHITE);
            let bg = Rect::from_min_size(pos, galley.size()).expand(5.0);
            painter.rect_filled(bg, 4.0, Color32::from_black_alpha(150));
            painter.galley(pos, galley, Color32::WHITE);
            return;
        }

        let cam = self.cam();
        let p = &self.project.panels[self.sel_panel];
        let decor = if self.mode == Mode::Animation { self.project.decor_of(self.sel_panel, self.sel_frame) } else { self.project.decor_at(self.sel_panel, None) };
        let painting_plane = self.plane_index().is_some();
        cases::paint_still(&clip, rect, p.still.as_ref());
        if matches!(self.tool, Tool::Object | Tool::Scene) && !cam.ground_line {
            paint_strokes(&clip, rect, crate::stage::ground(&cam, Some([150, 175, 205, 255])).iter(), None, 0.8);
        }
        // The other images seen through the paper, then the present one.
        let mut others: Vec<(Cow<Drawing>, obj3d::Camera, Color32, f32)> = Vec::new();
        let mut here: Cow<Drawing> = Cow::Owned(Drawing::default());
        let mut hint = None;
        match self.mode {
            Mode::Storyboard => {
                if let Some(old) = self.sel_panel.checked_sub(1).map(|i| &self.project.panels[i]) {
                    if self.show_prev_case && self.work_cam.is_none() && self.tool == Tool::Object && !old.sketch.objects.is_empty() {
                        let d = Drawing { strokes: Vec::new(), objects: old.sketch.objects.clone() };
                        others.push((Cow::Owned(d), old.camera, PREV_TINT, 0.35));
                    }
                }
                here = Cow::Borrowed(&p.sketch);
            }
            Mode::Animation => {
                if self.show_guide {
                    let now: &[Object3D] = self.target().map_or(&[], |d| &d.objects);
                    let twice = |o: &Object3D| o.uid != 0 && now.iter().any(|q| q.uid == o.uid);
                    let d = if p.sketch.objects.iter().any(twice) {
                        let objects = p.sketch.objects.iter().filter(|o| !twice(o)).cloned().collect();
                        Cow::Owned(Drawing { strokes: p.sketch.strokes.clone(), objects })
                    } else {
                        Cow::Borrowed(&p.sketch)
                    };
                    others.push((d, cam, GUIDE_TINT, self.guide_opacity));
                }
                for k in (1..=self.onion_prev as usize).rev() {
                    if let Some(f) = self.sel_frame.checked_sub(k).and_then(|i| p.frames.get(i)) {
                        others.push((Cow::Borrowed(&f.drawing), cam, PREV_TINT, 0.4 / k as f32));
                    }
                }
                for k in (1..=self.onion_next as usize).rev() {
                    if let Some(f) = p.frames.get(self.sel_frame + k) {
                        others.push((Cow::Borrowed(&f.drawing), cam, NEXT_TINT, 0.4 / k as f32));
                    }
                }
                if let Some(f) = p.frames.get(self.sel_frame) {
                    here = Cow::Borrowed(&f.drawing);
                } else if self.first_to_come() {
                    here = Cow::Owned(Drawing { strokes: Vec::new(), objects: p.sketch.objects.clone() });
                    hint = Some("Déplacez ou pliez un modèle : la première image se crée toute seule");
                } else {
                    hint = Some("Dessinez ici pour créer la première image de cette scène");
                }
            }
        }
        if painting_plane {
            // While a backdrop is painted, the models step aside. In clear weather, to see
            // what is being painted.
            let only: Vec<_> = p.decor.iter().filter(|q| Some(q.id) == self.on_plane).map(|q| q.bare()).collect();
            paint_set(&clip, rect, &Drawing::default(), &obj3d::Camera { fog: None, ..cam }, &only);
            self.draw_planes(&clip, rect, scale);
            for (d, cam, tint, alpha) in &others {
                paint_drawing(&clip, rect, d, cam, Some(*tint), *alpha);
            }
            let d = Drawing { strokes: Vec::new(), objects: here.objects.clone() };
            paint_drawing(&clip, rect, &d, &cam, Some(GUIDE_TINT), 0.3);
        } else {
            let ghosts: Vec<_> = others.iter().map(|(d, cam, ..)| crate::stage::Ghost { objects: lines_only(&d.objects), cam: *cam }).collect();
            let set = crate::stage::scene(&here.objects, &ghosts, &cam, &decor);
            for (k, l) in set.layers.iter().enumerate() {
                if k == set.cut { self.draw_under(&clip, rect, scale, &others); }
                let (tint, alpha) = l.ghost.map_or((None, 1.0), |g| (Some(others[g].2), others[g].3));
                paint_strokes(&clip, rect, l.strokes.iter(), tint, alpha);
            }
            if set.cut == set.layers.len() { self.draw_under(&clip, rect, scale, &others); }
            paint_strokes(&clip, rect, here.strokes.iter(), None, 1.0);
        }
        if let Some(t) = hint {
            painter.text(view.center_bottom() - Vec2::new(0.0, 24.0), Align2::CENTER_CENTER, t, egui::FontId::proportional(15.0), TEXT_SOFT);
        }

        // horizon line and central vanishing point of the panel's camera
        let level = cam.enlarge([0.0, cam.horizon - cam.dist() * cam.pitch.min(1.5).tan()])[1];
        if cam.show_horizon {
            let y = rect.min.y + level * scale;
            let col = Color32::from_rgba_unmultiplied(70, 130, 230, 150);
            clip.add(egui::Shape::dashed_line(
                &[Pos2::new(view.min.x, y), Pos2::new(view.max.x, y)],
                egui::Stroke::new(1.2, col),
                8.0,
                5.0,
            ));
            let vp = Pos2::new(rect.min.x + CANVAS_W * 0.5 * scale, y);
            clip.circle_stroke(vp, 5.0, egui::Stroke::new(1.5, col));
            clip.text(
                Pos2::new(view.min.x + 6.0, y - 3.0),
                Align2::LEFT_BOTTOM,
                format!("horizon · {:.0} mm", cam.focal_mm),
                egui::FontId::proportional(11.0),
                col,
            );
        }

        // drawing input
        let to_canvas = |pos: Pos2| -> [f32; 2] {
            [
                ((pos.x - rect.min.x) / scale).clamp(-50.0, CANVAS_W + 50.0),
                ((pos.y - rect.min.y) / scale).clamp(-50.0, CANVAS_H + 50.0),
            ]
        };
        let shift = ui.input(|i| i.modifiers.shift);
        if self.orbit_canvas(ui, &resp, scale) {
            return;
        }
        if self.tool == Tool::Object || self.sel_obj_index().is_none() {
            self.paint_obj = false;
        }
        if self.tool != Tool::Object || self.sel_obj_index().is_none() {
            self.model_tool = None;
            self.edit_part = None;
        }
        let painting_obj = self.paint_obj;
        self.draw_path(&clip, rect, scale);
        if self.tool == Tool::Object {
            if self.model_tool.is_some() {
                self.model_canvas(ui, &resp, rect, scale, &clip);
            } else {
                self.object_canvas(ui, &resp, rect, scale, &clip);
            }
        }
        if painting_obj {
            let q = resp.interact_pointer_pos().map(to_canvas);
            self.paint_on_object(&resp, q, scale);
            // show which object is drawn on
            let cam = self.cam();
            if let Some(bb) = self.sel_obj_index().and_then(|i| self.target()?.objects.get(i)?.bounds(&cam)) {
                let r = Rect::from_min_max(
                    Pos2::new(rect.min.x + bb[0] * scale, rect.min.y + bb[1] * scale),
                    Pos2::new(rect.min.x + bb[2] * scale, rect.min.y + bb[3] * scale),
                )
                .expand(6.0);
                clip.rect_stroke(r, 4.0, egui::Stroke::new(1.0, GUIDE_TINT.gamma_multiply(0.8)), StrokeKind::Outside);
            }
        }
        if self.plane_index().is_some() {
            self.paint_on_plane(&resp, resp.interact_pointer_pos().map(to_canvas), shift);
        } else if resp.drag_started() && !self.gesturing && matches!(self.tool, Tool::Pen | Tool::Eraser) && !painting_obj {
            if let Some(pos) = resp.interact_pointer_pos() {
                let q = to_canvas(pos);
                self.push_undo();
                self.ensure_frame();
                self.stroking = true;
                self.stroke_start = q;
                self.stroke_changed = false;
                let tool = self.tool;
                let (color, width, er) = (self.color.to_array(), self.pen_size, self.eraser_size);
                if let Some(d) = self.target_mut() {
                    match tool {
                        Tool::Pen => {
                            d.strokes.push(Stroke {
                                pts: vec![q],
                                color,
                                width,
                            });
                            self.stroke_changed = true;
                        }
                        Tool::Eraser => {
                            self.stroke_changed |= d.erase_at(q, er * 0.5);
                        }
                        Tool::Object | Tool::Scene => {}
                    }
                }
            }
        }
        if resp.dragged() && self.stroking {
            if let Some(pos) = resp.interact_pointer_pos() {
                let q = to_canvas(pos);
                let tool = self.tool;
                let er = self.eraser_size;
                let start = self.stroke_start;
                let min_step = 1.5 / scale.max(0.1);
                let mut changed = false;
                if let Some(d) = self.target_mut() {
                    match tool {
                        Tool::Pen => {
                            if let Some(s) = d.strokes.last_mut() {
                                if shift {
                                    s.pts = densify(start, q);
                                } else {
                                    let last = *s.pts.last().unwrap_or(&q);
                                    let dist = ((q[0] - last[0]).powi(2) + (q[1] - last[1]).powi(2)).sqrt();
                                    if dist >= min_step {
                                        s.pts.push(q);
                                    }
                                }
                            }
                        }
                        Tool::Eraser => {
                            changed = d.erase_at(q, er * 0.5);
                        }
                        Tool::Object | Tool::Scene => {}
                    }
                }
                self.stroke_changed |= changed;
            }
        }
        if resp.drag_stopped() && self.stroking {
            self.stroking = false;
            if !self.stroke_changed {
                // nothing happened: forget the undo step
                if let Some(p) = self.undo.pop() {
                    if self.mode == Mode::Animation
                        && p.panels[self.sel_panel].frames.is_empty()
                        && self.panel().frames.len() == 1
                        && self.panel().frames[0].drawing.is_empty()
                    {
                        self.undo.push(p);
                    }
                }
            }
        }

        if self.view_zoom > 1.001 {
            let t = format!("🔍 {:.0} %", self.view_zoom * 100.0);
            let galley = painter.layout_no_wrap(t, egui::FontId::proportional(12.0), Color32::WHITE);
            let pos = view.right_top() + Vec2::new(-galley.size().x - 12.0, 10.0);
            painter.rect_filled(Rect::from_min_size(pos, galley.size()).expand(4.0), 4.0, Color32::from_black_alpha(130));
            painter.galley(pos, galley, Color32::WHITE);
        }

        // brush cursor
        if let Some(h) = resp.hover_pos().filter(|_| !self.gesturing && matches!(self.tool, Tool::Pen | Tool::Eraser)) {
            let r = match self.tool {
                Tool::Pen => self.pen_size * 0.5 * scale,
                _ => self.eraser_size * 0.5 * scale,
            }
            .max(1.5);
            match self.tool {
                Tool::Pen => {
                    clip.circle_stroke(h, r, egui::Stroke::new(1.0, self.color));
                }
                Tool::Eraser => {
                    clip.circle_filled(h, r, Color32::from_white_alpha(120));
                    clip.circle_stroke(h, r, egui::Stroke::new(1.0, Color32::from_gray(90)));
                }
                Tool::Object | Tool::Scene => {}
            }
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }
    }

    // ------------------------------------------------------------ 3D objects

    /// Pencil and eraser on the surface of the selected object: each line stays stuck
    /// to the volume under the pencil.
    fn paint_on_object(&mut self, resp: &Response, q: Option<[f32; 2]>, scale: f32) {
        let started = resp.drag_started() && !self.gesturing;
        if started {
            self.push_undo();
            self.obj_painting = true;
            self.stroke_changed = false;
            self.cur_mark = None;
        }
        if self.obj_painting && (started || resp.dragged()) && !self.gesturing {
            if let (Some(q), Some(i)) = (q, self.sel_obj_index()) {
                let cam = self.cam();
                let (tool, color, pen, er) = (self.tool, self.color.to_array(), self.pen_size, self.eraser_size);
                let (mut cur, last) = (self.cur_mark, self.mark_last);
                let min_step = 1.5 / scale.max(0.1);
                let mut changed = false;
                let mut moved_to = None;
                if let Some(o) = self.target_mut().and_then(|d| d.objects.get_mut(i)) {
                    if tool == Tool::Eraser {
                        changed = o.erase_marks_at(q, er * 0.5, &cam);
                    } else {
                        match o.hit(q, &cam) {
                            None => cur = None,
                            Some((part, u)) => match cur.filter(|&m| o.marks.get(m).is_some_and(|m| m.part == part)) {
                                Some(m) => {
                                    if (q[0] - last[0]).hypot(q[1] - last[1]) >= min_step {
                                        o.marks[m].pts.push(u);
                                        changed = true;
                                        moved_to = Some(q);
                                    }
                                }
                                None => {
                                    o.marks.push(obj3d::SurfaceMark {
                                        part,
                                        pts: vec![u],
                                        color,
                                        width: pen / o.size.max(1e-3),
                                    });
                                    cur = Some(o.marks.len() - 1);
                                    changed = true;
                                    moved_to = Some(q);
                                }
                            },
                        }
                    }
                }
                self.cur_mark = cur;
                if let Some(q) = moved_to {
                    self.mark_last = q;
                }
                self.stroke_changed |= changed;
            }
        }
        if resp.drag_stopped() && self.obj_painting {
            self.obj_painting = false;
            self.cur_mark = None;
            if !self.stroke_changed {
                self.undo.pop();
            }
        }
    }

    /// Shaping the selected object's model on the sheet: draw an outline to add a volume,
    /// or pick a volume and drag it.
    fn model_canvas(&mut self, ui: &mut Ui, resp: &Response, rect: Rect, scale: f32, clip: &Painter) {
        let to_c = |pos: Pos2| [(pos.x - rect.min.x) / scale, (pos.y - rect.min.y) / scale];
        let to_s = |q: [f32; 2]| Pos2::new(rect.min.x + q[0] * scale, rect.min.y + q[1] * scale);
        let cam = self.cam();
        let Some(i) = self.sel_obj_index() else { return };
        let pos = resp.interact_pointer_pos();
        match self.model_tool {
            Some(ModelTool::Add(boxy)) => {
                if resp.drag_started() {
                    self.shape_pts.clear();
                }
                if resp.dragged() && !self.gesturing {
                    if let Some(p) = pos {
                        let q = to_c(p);
                        if self.shape_pts.last().is_none_or(|l| (q[0] - l[0]).hypot(q[1] - l[1]) * scale >= 2.0) {
                            self.shape_pts.push(q);
                        }
                    }
                }
                if resp.drag_stopped() {
                    let pts = std::mem::take(&mut self.shape_pts);
                    if pts.len() >= 6 && !self.gesturing {
                        self.push_undo();
                        let added = self.target_mut().and_then(|d| d.objects.get_mut(i)?.add_volume_from_outline(&pts, boxy, &cam));
                        match added {
                            Some(k) => {
                                self.edit_part = Some(k);
                                self.whole_limb = false;
                                self.model_tool = Some(ModelTool::Retouch);
                                self.say(ui.ctx(), "Volume ajouté : ajustez-le (taille, place) ou dessinez-en un autre.");
                            }
                            None => {
                                self.undo.pop();
                                self.say(ui.ctx(), "Contour trop petit : tracez une forme fermée plus grande.");
                            }
                        }
                    }
                }
                if self.shape_pts.len() > 1 {
                    let pts: Vec<Pos2> = self.shape_pts.iter().map(|&q| to_s(q)).collect();
                    clip.add(egui::Shape::line(pts, egui::Stroke::new(2.0, ACCENT)));
                }
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
                }
            }
            Some(ModelTool::Garment) => {
                if resp.drag_started() {
                    self.shape_pts.clear();
                }
                if resp.dragged() && !self.gesturing {
                    if let Some(p) = pos {
                        let q = to_c(p);
                        if self.shape_pts.last().is_none_or(|l| (q[0] - l[0]).hypot(q[1] - l[1]) * scale >= 2.0) {
                            self.shape_pts.push(q);
                        }
                    }
                }
                if resp.drag_stopped() {
                    let pts = std::mem::take(&mut self.shape_pts);
                    if pts.len() >= 6 && !self.gesturing {
                        self.push_undo();
                        let made = self.target_mut().and_then(|d| d.objects.get_mut(i)).map(|o| o.add_garment_from_outline(&pts, &cam));
                        match made {
                            Some((n, Some(first))) if n > 0 => {
                                self.edit_part = Some(first);
                                self.whole_limb = true;
                                self.model_tool = Some(ModelTool::Retouch);
                                self.say(
                                    ui.ctx(),
                                    format!("Vêtement créé ({n} pièces) : ajustez-le, ou dessinez dessus avec « Dessiner sur cet objet »."),
                                );
                            }
                            _ => {
                                self.undo.pop();
                                self.say(ui.ctx(), "Le dessin ne recouvre aucune partie du corps : tracez la silhouette du vêtement par-dessus.");
                            }
                        }
                    }
                }
                if self.shape_pts.len() > 1 {
                    let pts: Vec<Pos2> = self.shape_pts.iter().map(|&q| to_s(q)).collect();
                    clip.add(egui::Shape::line(pts, egui::Stroke::new(2.0, ACCENT)));
                }
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
                }
            }
            Some(ModelTool::Retouch) => {
                let hit = |s: &Self, p: Pos2| s.target().and_then(|d| d.objects.get(i)?.hit(to_c(p), &cam)).map(|h| h.0);
                if resp.clicked() {
                    if let Some(p) = pos {
                        self.edit_part = hit(self, p);
                    }
                }
                if resp.drag_started() && !self.gesturing {
                    if let Some(p) = pos {
                        if let Some(part) = hit(self, p) {
                            if self.edit_part != Some(part) && !self.edit_part.is_some_and(|e| self.part_group(i, e).contains(&part)) {
                                self.edit_part = Some(part);
                            }
                            self.push_undo();
                            self.part_drag = true;
                            self.obj_last = p;
                        }
                    }
                }
                if resp.dragged() && self.part_drag && !self.gesturing {
                    if let (Some(p), Some(e)) = (pos, self.edit_part) {
                        let d = (p - self.obj_last) / scale;
                        let group = self.part_group(i, e);
                        if let Some(o) = self.target_mut().and_then(|dr| dr.objects.get_mut(i)) {
                            o.move_parts(&group, [d.x, d.y], &cam);
                        }
                        self.obj_last = p;
                    }
                }
                if resp.drag_stopped() {
                    self.part_drag = false;
                }
                if resp.hovered() {
                    let over = resp.hover_pos().is_some_and(|p| hit(self, p).is_some());
                    ui.ctx().set_cursor_icon(if self.part_drag {
                        egui::CursorIcon::Grabbing
                    } else if over {
                        egui::CursorIcon::PointingHand
                    } else {
                        egui::CursorIcon::Default
                    });
                }
            }
            None => {}
        }
        // the selected volumes, outlined
        if let Some(e) = self.edit_part {
            let group = self.part_group(i, e);
            if let Some(o) = self.target().and_then(|d| d.objects.get(i)) {
                let lines = o.parts_outline(&group, &cam, ACCENT.to_array(), 3.0);
                paint_strokes(clip, rect, lines.iter(), None, 1.0);
            }
        }
    }

    /// The volumes a retouch applies to: the picked one, or its whole limb.
    fn part_group(&self, obj: usize, part: usize) -> Vec<usize> {
        self.target()
            .and_then(|d| d.objects.get(obj))
            .map(|o| o.part_group(part, self.whole_limb))
            .unwrap_or_default()
    }

    /// Gives the drawings of the selected object to the objects of the same model in
    /// the storyboard sketch and every image of the scene. Returns how many got them.
    fn copy_marks_to_scene(&mut self) -> usize {
        let Some(src) = self.sel_obj_index().and_then(|i| self.target()?.objects.get(i).cloned()) else {
            return 0;
        };
        self.push_undo();
        let panel = &mut self.project.panels[self.sel_panel];
        let mut n = 0;
        for d in std::iter::once(&mut panel.sketch).chain(panel.frames.iter_mut().map(|f| &mut f.drawing)) {
            for o in d.objects.iter_mut().filter(|o| o.template == src.template) {
                if o.marks != src.marks {
                    o.marks = src.marks.clone();
                    n += 1;
                }
            }
        }
        if n == 0 {
            self.undo.pop();
        }
        n
    }

    fn target(&self) -> Option<&Drawing> {
        let p = self.project.panels.get(self.sel_panel)?;
        match self.mode {
            Mode::Storyboard => Some(&p.sketch),
            // The first image, before it exists: changing a model creates it (see target_mut).
            Mode::Animation if self.first_to_come() => Some(&p.sketch),
            Mode::Animation => p.frames.get(self.sel_frame).map(|f| &f.drawing),
        }
    }

    /// No image yet in this scene, but models of the storyboard to start from.
    fn first_to_come(&self) -> bool {
        let p = self.panel();
        self.mode == Mode::Animation && p.frames.is_empty() && self.keep_objects && !p.sketch.objects.is_empty()
    }

    /// Makes the models on screen ready to be moved: the right tool, and one of them selected.
    fn ready_models(&mut self) {
        let Some(d) = self.target().filter(|d| !d.objects.is_empty()) else { return };
        let i = d.objects.iter().position(|o| o.uid != 0 && o.uid == self.sel_uid).unwrap_or(0);
        self.paint_obj = false;
        self.tool = Tool::Object;
        self.select_obj(i);
    }

    /// The same, unless the person is drawing by hand here.
    fn ready_unless_drawing(&mut self) {
        if self.tool == Tool::Scene || self.on_plane.is_some() {
            return;
        }
        let drawn = |d: &Drawing| !d.strokes.is_empty();
        if self.tool == Tool::Object || !self.target().is_some_and(drawn) {
            self.ready_models();
        }
    }

    /// The selected model stays selected from one case to the next.
    fn keep_selection(&mut self) {
        if self.sel_obj.is_none() || self.playing.is_some() || self.obj_drag.is_some() || self.obj_painting {
            return;
        }
        let i = self.sel_obj_index();
        let Some(d) = self.target() else { return };
        let at = |i: usize| d.objects.get(i).map_or(0, |o| o.uid);
        if i.is_some_and(|i| at(i) == self.sel_uid) {
            return;
        }
        let same = d.objects.iter().position(|o| o.uid != 0 && o.uid == self.sel_uid);
        if let Some(k) = same.or(i) {
            self.select_obj(k);
        }
    }

    /// The selected object, if it belongs to the drawing on screen.
    fn sel_obj_index(&self) -> Option<usize> {
        let (m, p, f, i) = self.sel_obj?;
        // in the animation the same object stays selected from one image to the next
        let _ = f;
        if m != self.mode || p != self.sel_panel {
            return None;
        }
        (i < self.target()?.objects.len()).then_some(i)
    }

    fn select_obj(&mut self, i: usize) {
        if self.sel_obj_index() != Some(i) {
            self.active_joint = None;
            self.model_tool = None;
            self.edit_part = None;
        }
        self.sel_obj = Some((self.mode, self.sel_panel, self.sel_frame, i));
        self.sel_uid = self.target().and_then(|d| d.objects.get(i)).map_or(0, |o| o.uid);
    }

    fn ensure_frame(&mut self) {
        if self.mode == Mode::Animation && self.panel().frames.is_empty() {
            let objects = if self.keep_objects {
                self.panel().sketch.objects.clone()
            } else {
                Vec::new()
            };
            self.project.panels[self.sel_panel].frames.push(Frame::new(Drawing {
                strokes: Vec::new(),
                objects,
            }));
            self.sel_frame = 0;
        }
    }

    fn insert_object(&mut self, t: &'static Template) {
        self.playing = None;
        self.push_undo();
        self.ensure_frame();
        let view = self.last_view;
        let pos = if view.is_positive() {
            let rect = self.content_rect(view);
            let s = rect.width() / CANVAS_W;
            [(view.center().x - rect.min.x) / s, (view.center().y - rect.min.y) / s]
        } else {
            [CANVAS_W * 0.5, CANVAS_H * 0.5]
        };
        let mut color = self.color.to_array();
        if color[0] > 225 && color[1] > 225 && color[2] > 225 {
            color = [30, 30, 40, 255];
        }
        let mut o = Object3D::new(t, pos, color);
        o.uid = crate::motion::new_uid();
        let cam = self.panel().camera;
        let c = if cam.straight() { cam.unproject(pos, cam.shift[2]) } else { [CANVAS_W * 0.5, CANVAS_H * 0.5, 0.0] };
        o.pos = if cam.straight() { [c[0] - cam.shift[0], c[1] - cam.shift[1]] } else { [c[0], c[1]] };
        o.grounded = true;
        crate::stage::settle(&mut o, &cam);
        let mut idx = None;
        if let Some(d) = self.target_mut() {
            d.objects.push(o);
            idx = Some(d.objects.len() - 1);
        }
        if let Some(i) = idx {
            self.select_obj(i);
        }
        self.tool = Tool::Object;
        self.sb_view = SbView::Draw;
    }

    fn copy_sketch_objects(&mut self) {
        let objs = self.panel().sketch.objects.clone();
        if objs.is_empty() {
            return;
        }
        self.push_undo();
        self.ensure_frame();
        let sf = self.sel_frame;
        let frame = &mut self.project.panels[self.sel_panel].frames[sf];
        // Those already here go back to their place in the sketch.
        crate::motion::bring(&mut frame.drawing, &objs);
        frame.auto = false;
        self.select_obj(0);
        self.tool = Tool::Object;
    }

    fn library(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Mes objets").strong());
        if ui.add_sized([172.,34.],egui::Button::new(RichText::new("Atelier d'objets").color(Color32::WHITE).strong()).fill(ACCENT)).clicked(){
            self.playing=None;
            let mut pad=SketchPad::new(ui.ctx());
            pad.tab=GALLERY;
            self.pad=Some(pad);
        }
        ui.label(
            RichText::new("Cliquez pour poser un objet, sur ✏ pour l’éditer en dessins dans l’atelier, sur 🗑 pour le supprimer.")
                .small()
                .color(TEXT_SOFT),
        );
        ui.horizontal_wrapped(|ui| {
            if ui
                .small_button("📂 Dossier")
                .on_hover_text(
                    "Ouvre le dossier des modèles : des fichiers glTF (.gltf), le format 3D standard, \
                     modifiables avec Blender ou d'autres logiciels",
                )
                .clicked()
            {
                open_library_folder();
            }
            if ui
                .small_button("🔄 Recharger")
                .on_hover_text("Relit les fichiers du dossier après les avoir modifiés ou ajoutés")
                .clicked()
            {
                let msg = reload_library();
                self.say(ui.ctx(), msg);
            }
        });
        let mut picked: Option<&'static Template> = None;
        let mut edited: Option<&'static Template> = None;
        let cam = obj3d::Camera::default();
        // Samples stay in the workshop: only what the person made is here.
        let all = crate::library::own();
        if all.is_empty(){
            ui.add_space(4.);
            ui.label("Rien ici pour l’instant. Ouvrez l’atelier d’objets : partez d’un modèle d’exemple ou d’une feuille blanche, donnez-lui un nom, et il apparaîtra ici.");
        }
        self.removal.line(ui);
        self.removal.window(ui.ctx());
        let mut categories=obj3d::categories();
        categories.retain(|cat|all.iter().any(|t|t.category==*cat));
        categories.sort_by_key(|cat|*cat!=crate::library::MODELS);
        for cat in categories {
            egui::CollapsingHeader::new(RichText::new(if cat==crate::library::MY_CATEGORY{"Poses enregistrées"}else{cat}).strong())
                .id_salt(("libcat", cat))
                .default_open(true)
                .show(ui, |ui| {
                    egui::Grid::new(("lib", cat)).spacing([6.0, 2.0]).show(ui, |ui| {
                        let mut k = 0;
                        for &t in all.iter().filter(|t| t.category == cat) {
                            ui.vertical(|ui| {
                                ui.set_width(78.0);
                                let (rect, resp) = ui.allocate_exact_size(Vec2::new(78.0, 56.0), Sense::click());
                                let fill = if resp.hovered() { ACCENT_SOFT } else { Color32::WHITE };
                                ui.painter().rect_filled(rect, 6.0, fill);
                                ui.painter().rect_stroke(
                                    rect,
                                    6.0,
                                    egui::Stroke::new(1.0, Color32::from_gray(200)),
                                    StrokeKind::Inside,
                                );
                                let mut o = Object3D::new(t, [CANVAS_W * 0.5, CANVAS_H * 0.5], [45, 45, 55, 255]);
                                o.size *= 0.45;
                                let strokes = obj3d::strokes(std::slice::from_ref(&o), &cam);
                                paint_fit(&ui.painter_at(rect), rect.shrink(5.0), &strokes);
                                ui.horizontal(|ui|{
                                    ui.spacing_mut().item_spacing.x=3.;
                                    if ui.small_button("✏").on_hover_text(format!("Éditer dans l’atelier : {}",t.name)).clicked(){edited=Some(t);}
                                    if removal::bin(ui,t.name){self.removal.ask=Some(t);}
                                });
                                ui.add(egui::Label::new(RichText::new(t.name).small()).truncate());
                                if resp
                                    .on_hover_text(format!("Ajouter : {}", t.name))
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    picked = Some(t);
                                }
                            });
                            k += 1;
                            if k % 2 == 0 {
                                ui.end_row();
                            }
                        }
                    });
                });
        }
        if let Some(t) = picked {
            self.insert_object(t);
        }
        if let Some(t)=edited{
            self.playing=None;
            let mut pad=SketchPad::new(ui.ctx());
            pad.open(&Object3D::new(t,[CANVAS_W*0.5,CANVAS_H*0.5],[40,43,56,255]),None);
            if pad.name.is_empty(){pad.name=t.name.into();}
            pad.find_images(ui.ctx());
            pad.undo.clear();
            self.pad=Some(pad);
        }
    }

    /// What the sheet shows: the camera of the case, or the one brought in front of a backdrop.
    fn cam(&self) -> obj3d::Camera {
        self.work_cam.unwrap_or(self.panel().camera)
    }
    fn plane_index(&self) -> Option<usize> {
        let id = self.on_plane?;
        self.panel().decor.iter().position(|p| p.id == id)
    }
    fn plane_name(&self, i: usize) -> String {
        let d = &self.panel().decor;
        let n = d[..=i].iter().filter(|p| p.axis == d[i].axis).count();
        use crate::stage::Axis;
        match d[i].axis {
            Axis::X => format!("Fond X {n}"),
            Axis::Y => format!("Fond Y {n}"),
            Axis::Z => format!("Plafond {n}"),
            Axis::Floor => "Sol (Z = 0)".into(),
        }
    }
    fn face_plane(&mut self, on: bool) {
        let cam = self.panel().camera;
        self.work_cam = self.plane_index().filter(|_| on).map(|i| self.panel().decor[i].facing(&cam));
        self.view_zoom = 1.0;
        self.view_pan = Vec2::ZERO;
    }
    fn paint_plane(&mut self, id: u64) {
        self.playing = None;
        self.on_plane = Some(id);
        self.tool = Tool::Pen;
        self.paint_obj = false;
        self.sb_view = SbView::Draw;
        self.face_plane(true);
    }
    /// Draws on the ground: its backdrop is created the first time.
    fn paint_floor(&mut self) {
        use crate::stage::Axis;
        let floor = |s: &Self| s.panel().decor.iter().find(|p| p.axis == Axis::Floor).map(|p| p.id);
        if floor(self).is_none() {
            self.add_plane(Axis::Floor);
        }
        if let Some(id) = floor(self) {
            self.paint_plane(id);
        }
    }
    fn stop_plane(&mut self) {
        self.on_plane = None;
        self.work_cam = None;
        self.stroking = false;
    }
    fn add_plane(&mut self, axis: crate::stage::Axis) {
        self.push_undo();
        let p = &mut self.project.panels[self.sel_panel];
        let new = crate::stage::Plane::new(axis, &p.decor);
        p.decor.push(new);
    }

    /// Over the last backdrop: the edges, and the pencil lines of the other images.
    fn draw_under(&self, clip: &Painter, rect: Rect, scale: f32, others: &[(Cow<Drawing>, obj3d::Camera, Color32, f32)]) {
        self.draw_planes(clip, rect, scale);
        for (d, _, tint, alpha) in others {
            paint_strokes(clip, rect, d.strokes.iter(), Some(*tint), *alpha);
        }
    }

    /// Edges of the backdrops, only while the scene is being set up.
    fn draw_planes(&self, clip: &Painter, rect: Rect, scale: f32) {
        if self.tool != Tool::Scene && self.on_plane.is_none() {
            return;
        }
        let cam = self.cam();
        for (i, p) in self.panel().decor.iter().enumerate() {
            if p.hidden || self.on_plane.is_some_and(|id| id != p.id) {
                continue;
            }
            let mut pts: Vec<Pos2> = p.frame(&cam).iter().map(|q| rect.min + Vec2::new(q[0], q[1]) * scale).collect();
            if pts.len() < 3 {
                continue;
            }
            let col = if self.on_plane.is_some() { ACCENT } else { GUIDE_TINT };
            let at = pts.iter().copied().fold(Pos2::new(f32::MAX, f32::MAX), |a, b| Pos2::new(a.x.min(b.x), a.y.min(b.y)));
            pts.push(pts[0]);
            clip.line(pts, egui::Stroke::new(1.5, col.gamma_multiply(0.8)));
            let v = clip.clip_rect().shrink(8.0);
            let at = Pos2::new(at.x.clamp(v.min.x, v.max.x - 60.0), at.y.clamp(v.min.y + 14.0 * i as f32, v.max.y));
            clip.text(at + Vec2::new(4.0, 2.0), Align2::LEFT_TOP, self.plane_name(i), egui::FontId::proportional(12.0), col);
        }
    }

    /// The wheel, with the camera in hand.
    fn zoom_camera(&mut self, turn: f32, now: f64) {
        let mut c = self.cam();
        c.zoom = (c.zoom * (turn * 0.0025).exp()).clamp(CAM_ZOOM[0], CAM_ZOOM[1]);
        if turn == 0.0 || self.orbit.is_some() || c.zoom == self.cam().zoom {
            return;
        }
        if now - self.wheel_at > 0.6 && self.work_cam.is_none() {
            self.push_undo();
        }
        self.wheel_at = now;
        self.set_cam(c);
    }
    /// Turns or slides the camera with the pointer. True while it does.
    fn orbit_canvas(&mut self, ui: &Ui, resp: &Response, scale: f32) -> bool {
        let (right, middle, shift) = ui.input(|i| {
            (i.pointer.secondary_down(), i.pointer.button_down(egui::PointerButton::Middle), i.modifiers.shift)
        });
        if resp.drag_started() && !self.gesturing && (right || middle || self.tool == Tool::Scene) {
            if let Some(p) = resp.interact_pointer_pos() {
                if self.work_cam.is_none() {
                    self.push_undo();
                }
                self.orbit = Some((!(middle || shift), p));
                self.wheel_at = f64::MIN;
                self.stroke_changed = false;
            }
        }
        let Some((turn, last)) = self.orbit else {
            if self.tool == Tool::Scene && resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            }
            return false;
        };
        if let (true, false, Some(p)) = (resp.dragged(), self.gesturing, resp.interact_pointer_pos()) {
            let d = p - last;
            let mut c = self.cam();
            if turn {
                c.yaw = wrap_angle(c.yaw - d.x * 0.008);
                c.pitch = (c.pitch + d.y * 0.008).clamp(0.0, std::f32::consts::FRAC_PI_2);
            } else {
                let k = (1.0 + c.shift[2] / c.dist()).max(0.05) / (scale * c.zoom);
                c.shift[0] += d.x * k;
                c.shift[1] += d.y * k;
            }
            if d != Vec2::ZERO {
                self.set_cam(c);
                self.stroke_changed = true;
            }
            self.orbit = Some((turn, p));
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        if !resp.dragged() || self.gesturing {
            self.orbit = None;
            if !self.stroke_changed && self.work_cam.is_none() {
                self.undo.pop();
            }
        }
        true
    }
    fn set_cam(&mut self, c: obj3d::Camera) {
        if let Some(w) = &mut self.work_cam {
            *w = c;
        } else {
            self.project.panels[self.sel_panel].camera = c;
            self.dirty = true;
        }
    }

    /// Pencil and eraser on a backdrop.
    fn paint_on_plane(&mut self, resp: &Response, q: Option<[f32; 2]>, straight: bool) {
        let Some(i) = self.plane_index() else { return };
        let cam = self.cam();
        if resp.drag_started() && !self.gesturing {
            self.push_undo();
            self.stroking = true;
            self.stroke_changed = false;
            self.cur_mark = None;
        }
        if self.stroking && resp.dragged() && !self.gesturing {
            let (tool, color, pen, er) = (self.tool, self.color.to_array(), self.pen_size, self.eraser_size);
            let plane = &mut self.project.panels[self.sel_panel].decor[i];
            match q.and_then(|q| plane.hit(q, &cam)) {
                None => self.cur_mark = None,
                Some((uv, k)) if tool == Tool::Eraser => {
                    let mut d = Drawing { strokes: std::mem::take(&mut plane.strokes), objects: vec![] };
                    self.stroke_changed |= d.erase_at(uv, er * 0.5 * k);
                    plane.strokes = d.strokes;
                }
                Some((uv, k)) => {
                    match self.cur_mark.and_then(|m| plane.strokes.get_mut(m)) {
                        Some(s) if straight => s.pts = densify(s.pts[0], uv),
                        Some(s) => {
                            let a = s.pts[s.pts.len() - 1];
                            if (a[0] - uv[0]).hypot(a[1] - uv[1]) >= 1.5 * k {
                                s.pts.push(uv);
                            }
                        }
                        None => {
                            plane.strokes.push(Stroke { pts: vec![uv], color, width: pen * k });
                            self.cur_mark = Some(plane.strokes.len() - 1);
                        }
                    }
                    self.stroke_changed = true;
                }
            }
            self.dirty |= self.stroke_changed;
        }
        if self.stroking && (resp.drag_stopped() || self.gesturing) {
            self.stroking = false;
            self.cur_mark = None;
            if !self.stroke_changed {
                self.undo.pop();
            }
        }
    }

    /// Camera, ground and backdrops of the case.
    fn camera_ui(&mut self, ui: &mut Ui) {
        let before = self.panel().camera;
        let mut c = before;
        let g = before.ground.unwrap_or(crate::stage::GROUND);
        let quarter = std::f32::consts::FRAC_PI_2;
        let open = self.tool == Tool::Scene;
        egui::CollapsingHeader::new(RichText::new("📷 Caméra et perspective").strong())
            .id_salt(("camera", open))
            .default_open(open)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let view = |yaw: f32, pitch: f32, horizon: f32, shift: [f32; 3]| obj3d::Camera { yaw, pitch, horizon, shift, zoom: 1.0, ..before };
                    for (name, tip, v) in [
                        ("En coupe", "De face, au ras du sol : le sol est un trait", view(0.0, 0.0, g, [0.0; 3])),
                        ("De côté", "Depuis la droite, au ras du sol", view(quarter, 0.0, g, [0.0; 3])),
                        ("Trois quarts", "De biais et d'un peu plus haut : le sol se voit", view(0.6, 0.3, 270.0, [0.0; 3])),
                        ("Plongée", "De face et d'en haut", view(0.0, 0.55, 270.0, [0.0, -60.0, 0.0])),
                        ("Du dessus", "À la verticale, comme un plan", view(0.0, quarter, 270.0, [0.0, 270.0 - g + 120.0, 700.0])),
                    ] {
                        if ui.button(name).on_hover_text(tip).clicked() {
                            c = v;
                        }
                    }
                });
                ui.add(
                    egui::Slider::new(&mut c.zoom, CAM_ZOOM[0]..=CAM_ZOOM[1])
                        .logarithmic(true)
                        .custom_formatter(|v, _| format!("{:.0} %", v * 100.0))
                        .custom_parser(|t| t.trim().trim_end_matches('%').trim().replace(',', ".").parse::<f64>().ok().map(|v| v / 100.0))
                        .text("🔍 Zoom"),
                )
                .on_hover_text("Agrandit l'image du film sans changer la perspective. Avec l'outil Scène, la molette fait la même chose.");
                angle_slider(ui, &mut c.yaw, "Tourner autour");
                ui.add(
                    egui::Slider::new(&mut c.pitch, 0.0..=quarter)
                        .custom_formatter(|v, _| format!("{:.0}°", v.to_degrees()))
                        .text("Vue d'en haut"),
                );
                let mut near = 0.0 - c.shift[2];
                if ui.add(egui::Slider::new(&mut near, -3000.0..=700.0).custom_formatter(|v, _| format!("{v:.0}")).text("Reculer / avancer")).changed() {
                    c.shift[2] = -near;
                }
                for (k, name) in ["Décaler ↔", "Décaler ↕"].iter().enumerate() {
                    ui.add(egui::Slider::new(&mut c.shift[k], -900.0..=900.0).custom_formatter(|v, _| format!("{v:.0}")).text(*name));
                }
                ui.add(
                    egui::Slider::new(&mut c.focal_mm, 12.0..=300.0)
                        .logarithmic(true)
                        .custom_formatter(|v, _| format!("{v:.0}"))
                        .suffix(" mm")
                        .text("Focale"),
                )
                .on_hover_text("Courte : perspective forte (grand angle). Longue : perspective écrasée (téléobjectif).");
                let mut eyes = g - c.horizon;
                let r = ui.add(
                    egui::Slider::new(&mut eyes, -100.0..=600.0)
                        .custom_formatter(|v, _| format!("{v:.0}"))
                        .text("Hauteur des yeux"),
                );
                if r.changed() {
                    c.horizon = g - eyes;
                }
                r.on_hover_text("0 : au ras du sol, qui est vu comme un trait. Plus haut, on commence à le voir.");
                ui.checkbox(&mut c.ground_line, "Sol visible dans le film")
                    .on_hover_text("Décoché : le sol sert seulement de repère pendant le travail");
                ui.checkbox(&mut c.show_horizon, "Afficher l'horizon et le point de fuite");
                ui.label(
                    RichText::new("La caméra vaut pour la case et toutes les images de sa scène. D'une case à la suivante, elle se déplace à la lecture. Les traits de crayon posés sur la feuille, eux, ne bougent pas : pour un décor qui suit la caméra, peignez sur un plan de fond.")
                        .small()
                        .color(TEXT_SOFT),
                );
            });
        // Showing a slider may round its value: only what the person does counts.
        let acting = ui.input(|i| i.pointer.any_down() || i.pointer.any_released() || i.events.iter().any(|e| matches!(e, egui::Event::Key { .. } | egui::Event::Text(_) | egui::Event::AccessKitActionRequest(_))));
        if c != before && acting && self.orbit.is_none() {
            if !self.cam_ui_session {
                self.push_undo();
                self.cam_ui_session = true;
            }
            self.project.panels[self.sel_panel].camera = c;
            self.dirty = true;
        }
        self.fades_ui(ui, open);
        self.planes_ui(ui, open);
    }

    /// The whole picture comes out of a colour, or goes into one.
    fn fades_ui(&mut self, ui: &mut Ui, open: bool) {
        let p = self.panel();
        let images = p.planned_images(self.project.fps).max(p.animated_images());
        let long = images as f32 / self.project.fps.max(1) as f32;
        let mut fades = p.fades;
        let mut changed = false;
        egui::CollapsingHeader::new(RichText::new("🎬 Fondu de la scène").strong())
            .id_salt(("fades", open))
            .default_open(open)
            .show(ui, |ui| {
                ui.label(RichText::new("Toute l’image sort d’une couleur ou s’y perd. Se voit à la lecture et dans le film.").small().color(TEXT_SOFT));
                for (k, (name, color)) in [("Fondu au début", "Couleur initiale"), ("Fondu à la fin", "Couleur finale")].into_iter().enumerate() {
                    let mut on = fades[k].is_some();
                    if ui.checkbox(&mut on, name).changed() {
                        fades[k] = on.then_some(crate::haze::Dissolve { color: [0; 3], secs: long.min(1.0) });
                        changed = true;
                    }
                    let Some(f) = &mut fades[k] else { continue };
                    ui.indent(name, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(color);
                            changed |= ui.color_edit_button_srgb(&mut f.color).changed();
                        });
                        changed |= ui
                            .add(
                                egui::Slider::new(&mut f.secs, 0.1..=long.max(0.2))
                                    .clamping(egui::SliderClamping::Edits)
                                    .custom_formatter(|v, _| format!("{v:.1} s").replace('.', ","))
                                    .custom_parser(|t| t.trim_end_matches('s').trim().replace(',', ".").parse().ok())
                                    .text("Durée du fondu"),
                            )
                            .on_hover_text("Au plus, la durée de la case")
                            .changed();
                    });
                }
                if images < 2 && fades != [None; 2] {
                    ui.label(RichText::new("Cette case n’a qu’une image : allongez-la pour voir le fondu.").small().color(TEXT_SOFT));
                }
            });
        if changed {
            if !self.cam_ui_session {
                self.push_undo();
                self.cam_ui_session = true;
            }
            self.project.panels[self.sel_panel].fades = fades;
            self.dirty = true;
        }
    }

    fn planes_ui(&mut self, ui: &mut Ui, open: bool) {
        use crate::stage::Axis;
        egui::CollapsingHeader::new(RichText::new("🖼 Plans à peindre").strong())
            .id_salt(("planes", open))
            .default_open(open)
            .show(ui, |ui| {
                ui.label(
                    RichText::new("Des panneaux transparents sur lesquels on peint le décor : verticaux, au plafond ou par terre. Un plan cache ce qui est derrière lui, sauf là où il est transparent.")
                        .small()
                        .color(TEXT_SOFT),
                );
                ui.horizontal_wrapped(|ui| {
                    if ui.button("✚ Fond X (de face)").on_hover_text("De gauche à droite. Rapprochez-le pour le faire passer devant les modèles.").clicked() {
                        self.add_plane(Axis::X);
                    }
                    if ui.button("✚ Fond Y (de côté)").on_hover_text("Comme un mur latéral, qui s'éloigne").clicked() {
                        self.add_plane(Axis::Y);
                    }
                    if ui.button("✚ Plafond").on_hover_text("Un plan horizontal, au-dessus de la scène").clicked() {
                        self.add_plane(Axis::Z);
                    }
                    if ui.button("🖌 Dessiner sur le sol").on_hover_text("Un plan horizontal qui reste toujours au niveau du sol").clicked() {
                        self.paint_floor();
                    }
                });
                ui.checkbox(&mut self.on_grid, "Aligner sur la grille")
                    .on_hover_text("Les plans se déplacent de carreau en carreau");
                let acting = ui.input(|i| i.pointer.any_down() || i.pointer.any_released() || i.events.iter().any(|e| matches!(e, egui::Event::Key { .. } | egui::Event::Text(_) | egui::Event::AccessKitActionRequest(_))));
                let before = self.panel().camera;
                let mut c = before;
                fog_ui(ui, &mut c);
                if c.fog != before.fog && acting {
                    if !self.cam_ui_session {
                        self.push_undo();
                        self.cam_ui_session = true;
                    }
                    self.project.panels[self.sel_panel].camera.fog = c.fog;
                    self.dirty = true;
                }
                let mut remove = None;
                let mut paint = None;
                for i in 0..self.panel().decor.len() {
                    let name = self.plane_name(i);
                    let before = self.panel().decor[i].clone();
                    let mut p = crate::stage::Plane { strokes: vec![], ..before.clone() };
                    let painting = self.on_plane == Some(p.id);
                    ui.push_id(("plane", p.id), |ui| {
                        ui.add_space(4.0);
                        egui::Frame::new().fill(if painting { ACCENT_SOFT } else { Color32::WHITE }).corner_radius(6.0).inner_margin(8.0).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(name).strong());
                                if ui.button("🖌 Peindre dessus").clicked() {
                                    paint = Some(p.id);
                                }
                                if ui.button("🗑").on_hover_text("Supprimer ce plan et sa peinture").clicked() {
                                    remove = Some(i);
                                }
                            });
                            // Shown from the middle of the grid, where 0 is one of its lines.
                            let (range, zero, text) = match p.axis {
                                Axis::X => (-400.0..=2000.0, 0.0, "Éloignement (axe Y)"),
                                Axis::Y => (-1400.0..=1400.0, CANVAS_W * 0.5, "Place (axe X)"),
                                Axis::Z | Axis::Floor => (50.0..=1500.0, 0.0, "Hauteur (axe Z)"),
                            };
                            if p.axis == Axis::Floor {
                                ui.label(RichText::new("Bloqué au niveau du sol. En coupe, il se voit par la tranche : montez la caméra pour voir le dessin.").small().color(TEXT_SOFT));
                            } else {
                                let mut v = p.at - zero;
                                let low = *range.start();
                                if ui.add(egui::Slider::new(&mut v, range).custom_formatter(|v, _| format!("{:.0}", v + 0.0)).text(text)).on_hover_text(if p.axis == Axis::X { "0 : à la place des modèles. Au-dessous, le plan passe devant eux ; au-dessus, derrière." } else { "Ce qui est de l’autre côté du plan est caché par sa peinture" }).changed() && acting {
                                    p.at = zero + if self.on_grid { crate::stage::align(v, 0.0).max(low) } else { v };
                                }
                            }
                            ui.horizontal(|ui| {
                                let mut clear = p.fill.is_none();
                                if ui.checkbox(&mut clear, "Transparent").changed() {
                                    p.fill = (!clear).then_some([205, 228, 245, 255]);
                                }
                                if let Some(f) = &mut p.fill {
                                    let mut col = Color32::from_rgba_unmultiplied(f[0], f[1], f[2], f[3]);
                                    if egui::color_picker::color_edit_button_srgba(ui, &mut col, egui::color_picker::Alpha::OnlyBlend).changed() {
                                        *f = col.to_srgba_unmultiplied();
                                    }
                                }
                                let mut seen = !p.hidden;
                                ui.checkbox(&mut seen, "Visible");
                                p.hidden = !seen;
                            });
                            plane_effects(ui, &mut p, self.panel().camera.fog.is_some());
                        });
                    });
                    let was = crate::stage::Plane { strokes: vec![], ..before.clone() };
                    // Showing a slider may round its value: only what the person does counts.
                    if p != was && acting {
                        if !self.cam_ui_session {
                            self.push_undo();
                            self.cam_ui_session = true;
                        }
                        let q = &mut self.project.panels[self.sel_panel].decor[i];
                        *q = crate::stage::Plane { strokes: std::mem::take(&mut q.strokes), ..p };
                        self.dirty = true;
                        if painting && self.work_cam.is_some() {
                            self.face_plane(true);
                        }
                    }
                }
                if let Some(id) = paint {
                    self.paint_plane(id);
                }
                if let Some(i) = remove {
                    self.push_undo();
                    self.project.panels[self.sel_panel].decor.remove(i);
                }
            });
    }

    /// Selection box and handles of the selected object, on screen.
    fn obj_handles(&self, rect: Rect, scale: f32) -> Option<(Rect, Vec<(ObjDrag, Pos2)>)> {
        let i = self.sel_obj_index()?;
        let o = self.target()?.objects.get(i)?;
        let cam = self.cam();
        let to_screen = |q: [f32; 2]| Pos2::new(rect.min.x + q[0] * scale, rect.min.y + q[1] * scale);
        let bb = o.bounds(&cam)?;
        let r = Rect::from_min_max(to_screen([bb[0], bb[1]]), to_screen([bb[2], bb[3]])).expand(6.0);
        let center = to_screen(cam.near(cam.view().apply(o.place())));
        let mut handles = Vec::new();
        // only the main joints, and never two dots on top of each other
        let names = o.template().map(|t| &t.bones);
        let active = self.active_joint.or_else(|| o.template().and_then(|t| t.bone_index("Tête")));
        let mut turn = None;
        let mut placed: Vec<Pos2> = Vec::new();
        for (bone, pivot, tip) in o.joint_handles(&cam) {
            let name = names.and_then(|b| b.get(bone)).map(|b| b.name).unwrap_or("");
            if !o.anatomy.active() && (name.contains("pied") || name.contains("Pied") || name.contains("Main") || name.contains("Mâchoire") || name.contains("Bec")) {
                continue;
            }
            let t = to_screen(tip);
            if placed.iter().any(|p| p.distance(t) < 16.0) {
                continue;
            }
            placed.push(t);
            if active == Some(bone) {
                let p = to_screen(pivot);
                let d = (t - p).normalized();
                let side = if d.length() > 0.5 { Vec2::new(-d.y, d.x) } else { Vec2::X };
                let side = if side.x < 0.0 { -side } else { side };
                turn = Some((ObjDrag::Turn { bone }, t + side * 24.0));
            }
            handles.push((
                ObjDrag::Joint {
                    bone,
                    pivot: to_screen(pivot),
                },
                t,
            ));
        }
        handles.extend(turn);
        handles.push((ObjDrag::Rotate, r.center_top() - Vec2::new(0.0, 24.0)));
        if cam.ground.is_some() {
            handles.push((ObjDrag::Lift, r.left_center() - Vec2::new(14.0, 0.0)));
        }
        handles.push((
            ObjDrag::StretchX {
                center,
            },
            r.right_center(),
        ));
        handles.push((
            ObjDrag::StretchY {
                center,
            },
            r.center_bottom(),
        ));
        handles.push((
            ObjDrag::Scale {
                center,
            },
            r.right_bottom(),
        ));
        Some((r, handles))
    }

    fn object_canvas(&mut self, ui: &mut Ui, resp: &Response, rect: Rect, scale: f32, clip: &Painter) {
        let handles = self.obj_handles(rect, scale);
        if resp.drag_started() && !self.gesturing {
            if let Some(pos) = resp.interact_pointer_pos() {
                let on_handle = handles.as_ref().and_then(|(_, hs)| {
                    hs.iter()
                        .rev()
                        .find(|(_, h)| h.distance(pos) <= 15.0)
                        .map(|(d, _)| *d)
                });
                let mut copied = false;
                let drag = match (on_handle, self.sel_obj_index()) {
                    (Some(d), Some(i)) => Some((i, d)),
                    _ => {
                        let q = [(pos.x - rect.min.x) / scale, (pos.y - rect.min.y) / scale];
                        let cam = self.cam();
                        let hit_in = |objs: &[Object3D]| {
                            objs.iter()
                                .enumerate()
                                .rev()
                                .find(|(_, o)| {
                                    o.bounds(&cam).is_some_and(|b| {
                                        q[0] >= b[0] && q[0] <= b[2] && q[1] >= b[1] && q[1] <= b[3]
                                    })
                                })
                                .map(|(i, _)| i)
                        };
                        match self.target().and_then(|d| hit_in(&d.objects)) {
                            Some(i) => Some((i, ObjDrag::Move)),
                            None if self.mode == Mode::Animation => {
                                // an object of the storyboard guide: bring it into this image
                                hit_in(&self.panel().sketch.objects).map(|k| {
                                    self.push_undo();
                                    copied = true;
                                    self.ensure_frame();
                                    let o = self.panel().sketch.objects[k].clone();
                                    let sf = self.sel_frame;
                                    let frame = &mut self.project.panels[self.sel_panel].frames[sf];
                                    frame.auto = false;
                                    let objs = &mut frame.drawing.objects;
                                    objs.push(o);
                                    (objs.len() - 1, ObjDrag::Move)
                                })
                            }
                            None => None,
                        }
                    }
                };
                match drag {
                    Some((i, d)) => {
                        self.select_obj(i);
                        if let ObjDrag::Joint { bone, .. } = d {
                            self.active_joint = Some(bone);
                        }
                        if !copied {
                            self.push_undo();
                        }
                        self.obj_drag = Some(d);
                        self.obj_last = pos;
                        let cam_now = self.panel().camera;
                        if let Some(o) = self.target().and_then(|d| d.objects.get(i)) {
                            // Whatever starts above the ground can't be pushed through it.
                            let above = crate::stage::height(o, &cam_now).is_some_and(|h| h >= 0.0);
                            (self.drag_y, self.drag_down) = (o.pos[1], o.grounded || above);
                        }
                        self.stroke_changed = copied;
                    }
                    None => self.sel_obj = None,
                }
            }
        }
        if resp.dragged() && !self.gesturing {
            if let (Some(drag), Some(pos), Some(i)) =
                (self.obj_drag, resp.interact_pointer_pos(), self.sel_obj_index())
            {
                let prev = self.obj_last;
                let delta = pos - prev;
                let cam = self.cam();
                let mut changed = false;
                let pose = self.target().and_then(|d| d.objects.get(i)).map(crate::motion::Pose::of);
                let free = self.free_turn || ui.input(|i| i.modifiers.shift);
                let (mut y, was) = (self.drag_y, self.drag_down);
                if delta != Vec2::ZERO {
                    if let Some(o) = self.target_mut().and_then(|d| d.objects.get_mut(i)) {
                        match drag {
                            ObjDrag::Move => {
                                let v = cam.view();
                                if cam.pitch > 0.14 {
                                    // Seen from above: the model slides on the ground, or level with it.
                                    let to = cam.see(o.place()).map(|q| [q[0] + delta.x / scale, q[1] + delta.y / scale]);
                                    if let Some(b) = to.and_then(|q| crate::stage::level(q, o.pos[1], &cam)) {
                                        o.pos[0] = b[0];
                                        o.depth = -b[2];
                                    }
                                } else {
                                    let k = (1.0 + v.apply(o.place())[2] / cam.dist()).max(0.05) / (scale * cam.zoom);
                                    let d = obj3d::mv(&obj3d::transpose(&v.m), [delta.x * k, delta.y * k, 0.0]);
                                    o.pos[0] += d[0];
                                    o.depth -= d[2];
                                    y += d[1];
                                    crate::stage::drop_at(o, y, was, &cam);
                                }
                            }
                            ObjDrag::Lift => {
                                let v = cam.view();
                                let k = (1.0 + v.apply(o.place())[2] / cam.dist()).max(0.05) / (scale * cam.zoom);
                                y += delta.y * k / cam.pitch.cos().max(0.3);
                                crate::stage::drop_at(o, y, was, &cam);
                            }
                            ObjDrag::Rotate => {
                                o.rot[0] = wrap_angle(o.rot[0] - delta.x * 0.012);
                                if free {
                                    o.rot[1] = wrap_angle(o.rot[1] - delta.y * 0.012);
                                }
                            }
                            ObjDrag::Scale { center } => {
                                let d0 = prev.distance(center).max(4.0);
                                let d1 = pos.distance(center).max(4.0);
                                o.size = (o.size * d1 / d0).clamp(5.0, 2000.0);
                            }
                            ObjDrag::Joint { bone, pivot } => {
                                let da = wrap_angle((pos - pivot).angle() - (prev - pivot).angle());
                                o.rotate_joint_on_screen(bone, da, &cam);
                            }
                            ObjDrag::Turn { bone } => {
                                o.turn_joint(bone, delta.x * 0.012, delta.y * 0.012, &cam);
                            }
                            ObjDrag::StretchX { center } => {
                                let d0 = (prev.x - center.x).abs().max(4.0);
                                let d1 = (pos.x - center.x).abs().max(4.0);
                                o.stretch[0] = (o.stretch[0] * d1 / d0).clamp(0.15, 5.0);
                            }
                            ObjDrag::StretchY { center } => {
                                let d0 = (prev.y - center.y).abs().max(4.0);
                                let d1 = (pos.y - center.y).abs().max(4.0);
                                o.stretch[1] = (o.stretch[1] * d1 / d0).clamp(0.15, 5.0);
                            }
                        }
                        crate::stage::settle(o, &cam);
                        changed = true;
                    }
                }
                self.drag_y = y;
                self.obj_last = pos;
                if changed {
                    if let Some(pose) = pose {
                        self.carry_on(i, &pose);
                    }
                    self.stroke_changed = true;
                    self.dirty = true;
                }
            }
        }
        if resp.drag_stopped() && self.obj_drag.is_some() {
            self.obj_drag = None;
            if !self.stroke_changed {
                self.undo.pop();
            }
        }
        if self.gesturing && self.obj_drag.is_some() {
            self.obj_drag = None;
        }

        // overlay
        let Some((r, hs)) = self.obj_handles(rect, scale) else {
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Default);
            }
            return;
        };
        clip.rect_stroke(r, 4.0, egui::Stroke::new(1.2, ACCENT), StrokeKind::Outside);
        let hover = resp.hover_pos();
        let mut over_handle = false;
        for (d, h) in &hs {
            let hot = hover.is_some_and(|p| p.distance(*h) <= 15.0);
            over_handle |= hot;
            match d {
                ObjDrag::Joint { pivot, .. } => {
                    clip.line_segment([*pivot, *h], egui::Stroke::new(1.5, GUIDE_TINT.gamma_multiply(0.7)));
                    clip.circle_filled(*pivot, 3.0, GUIDE_TINT);
                    clip.circle_filled(*h, if hot { 9.0 } else { 7.0 }, Color32::WHITE);
                    clip.circle_stroke(*h, if hot { 9.0 } else { 7.0 }, egui::Stroke::new(2.0, GUIDE_TINT));
                }
                ObjDrag::Rotate => {
                    clip.line_segment([r.center_top(), *h], egui::Stroke::new(1.2, ACCENT));
                    clip.circle_filled(*h, if hot { 12.0 } else { 10.0 }, ACCENT);
                    clip.circle_stroke(*h, 5.0, egui::Stroke::new(2.0, Color32::WHITE));
                }
                ObjDrag::Scale { .. } => {
                    let sq = Rect::from_center_size(*h, Vec2::splat(if hot { 16.0 } else { 13.0 }));
                    clip.rect_filled(sq, 2.0, Color32::WHITE);
                    clip.rect_stroke(sq, 2.0, egui::Stroke::new(2.0, ACCENT), StrokeKind::Inside);
                }
                ObjDrag::StretchX { .. } | ObjDrag::StretchY { .. } => {
                    let sz = if matches!(d, ObjDrag::StretchX { .. }) { Vec2::new(8.0, 18.0) } else { Vec2::new(18.0, 8.0) };
                    let sq = Rect::from_center_size(*h, if hot { sz * 1.25 } else { sz });
                    clip.rect_filled(sq, 3.0, Color32::WHITE);
                    clip.rect_stroke(sq, 3.0, egui::Stroke::new(2.0, ACCENT), StrokeKind::Inside);
                }
                ObjDrag::Turn { .. } => {
                    let rad = if hot { 10.0 } else { 8.5 };
                    clip.circle_filled(*h, rad, GUIDE_TINT);
                    let w = egui::Stroke::new(1.6, Color32::WHITE);
                    // ↔ and ↕ arrows: both ways to turn
                    clip.line_segment([*h - Vec2::new(5.0, 0.0), *h + Vec2::new(5.0, 0.0)], w);
                    clip.line_segment([*h - Vec2::new(0.0, 5.0), *h + Vec2::new(0.0, 5.0)], w);
                    for (a, b, c) in [
                        (Vec2::new(5.0, 0.0), Vec2::new(2.5, -2.5), Vec2::new(2.5, 2.5)),
                        (Vec2::new(-5.0, 0.0), Vec2::new(-2.5, -2.5), Vec2::new(-2.5, 2.5)),
                        (Vec2::new(0.0, 5.0), Vec2::new(-2.5, 2.5), Vec2::new(2.5, 2.5)),
                        (Vec2::new(0.0, -5.0), Vec2::new(-2.5, -2.5), Vec2::new(2.5, -2.5)),
                    ] {
                        clip.line_segment([*h + a, *h + b], w);
                        clip.line_segment([*h + a, *h + c], w);
                    }
                }
                ObjDrag::Lift => {
                    let up = Color32::from_rgb(40, 150, 110);
                    clip.circle_filled(*h, if hot { 11.0 } else { 9.5 }, up);
                    let w = egui::Stroke::new(1.8, Color32::WHITE);
                    clip.line_segment([*h - Vec2::new(0.0, 5.5), *h + Vec2::new(0.0, 5.5)], w);
                    for y in [-5.5f32, 5.5] {
                        for x in [-3.0, 3.0] {
                            clip.line_segment([*h + Vec2::new(0.0, y), *h + Vec2::new(x, y - 3.0 * y.signum())], w);
                        }
                    }
                }
                ObjDrag::Move => {}
            }
        }
        if resp.hovered() {
            let icon = if self.obj_drag.is_some() {
                egui::CursorIcon::Grabbing
            } else if over_handle {
                egui::CursorIcon::Grab
            } else if hover.is_some_and(|p| r.contains(p)) {
                egui::CursorIcon::Move
            } else {
                egui::CursorIcon::Default
            };
            ui.ctx().set_cursor_icon(icon);
        }
    }

    fn object_editor(&mut self, ui: &mut Ui) {
        egui::Frame::new()
            .fill(Color32::WHITE)
            .corner_radius(8.0)
            .inner_margin(10.0)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let Some(i) = self.sel_obj_index() else {
                    ui.label(RichText::new("🧩 Objets").strong().size(15.0));
                    ui.label(
                        RichText::new(
                            "Choisissez un objet dans la bibliothèque à gauche pour l'ajouter, \
                             ou cliquez sur un objet du dessin pour le modifier.",
                        )
                        .color(TEXT_SOFT),
                    );
                    return;
                };
                let Some(before) = self.target().and_then(|d| d.objects.get(i)).cloned() else {
                    return;
                };
                let Some(t) = before.template() else {
                    return;
                };
                let mut o = before.clone();
                let ground_cam = self.panel().camera;
                let mut action = 0;
                ui.label(RichText::new(format!("🧩 {}", if !o.model_name.is_empty(){o.model_name.as_str()}else if o.ink.is_empty()||o.link.is_some(){t.name}else{"Croquis en volume"})).strong().size(15.0));
                ui.label(
                    RichText::new(
                        "Sur le dessin : glissez l'objet pour le déplacer, le rond orange pour le \
                         tourner, la flèche verte pour le soulever, le carré pour la taille, les poignées des côtés pour l'étirer, \
                         les ronds bleus pour plier tête et membres.",
                    )
                    .small()
                    .color(TEXT_SOFT),
                );
                if self.mode==Mode::Animation{
                    // Always there: the buttons below must not move while the scene plays.
                    let more=self.sel_frame+1<self.panel().frames.len();
                    ui.add_enabled(more,egui::Checkbox::new(&mut self.follow,"Déplacer aussi dans les images suivantes"))
                        .on_hover_text("Le même changement de place, de taille ou de pose s’applique à toutes les images qui suivent");
                }
                if ui.button("Même apparence dans tout le film")
                    .on_hover_text("Donne la forme, les couleurs et le trait de ce modèle à toutes ses images, sans changer ses poses").clicked(){action=9;}
                ui.horizontal_wrapped(|ui|{
                    ui.strong("Brosse");
                    brush_picker(ui,&mut o.brush);
                });
                if ui.button("✏ Éditer dans l’atelier d’objets").clicked(){
                    self.playing=None;
                    let mut pad=SketchPad::new(ui.ctx());
                    pad.open(&o,Some(i));
                    pad.find_images(ui.ctx());
                    pad.undo.clear();
                    self.pad=Some(pad);
                }
                if !o.ink.is_empty() {
                    mouth_ui::talk(ui,&mut o);
                    ui.add(egui::Slider::new(&mut o.stretch[2],0.45..=1.8).text("Profondeur"));
                    if !o.profile.is_empty(){
                        let mut k=o.profile_strength.unwrap_or(1.);
                        let old=k;
                        {let side=o.sideways();profile_control(ui,&mut k,side);}
                        if k!=old{o.profile_strength=Some(k);}
                    }
                    if o.link.is_none(){ui.add(egui::Slider::new(&mut o.roundness,0.0..=1.).text("Galbe"));}
                    parts::parts_of(ui,&mut o);
                    digits::hands_of(ui,&mut o);
                } else {
                if t.is_studio() || t.id == "tete" {
                    let s = &mut o.style;
                    egui::CollapsingHeader::new("Tête et silhouette").default_open(true).show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            for (name, wide, height, jaw) in [
                                ("Ovale",1.,1.,1.),("Rond",1.14,0.87,1.08),
                                ("Carré",1.12,0.96,1.24),("Fin",0.9,1.14,0.87),
                                ("Cœur",1.12,1.,0.78)
                            ] {
                                if ui.selectable_label((s.wide,s.height,s.jaw)==(wide,height,jaw),name).clicked(){
                                    (s.wide,s.height,s.jaw)=(wide,height,jaw);
                                }
                            }
                        });
                        ui.add(egui::Slider::new(&mut s.head,0.72..=1.65).text("Taille de tête"));
                        ui.add(egui::Slider::new(&mut s.wide,0.76..=1.35).text("Largeur"));
                        ui.add(egui::Slider::new(&mut s.height,0.78..=1.34).text("Hauteur"));
                        ui.add(egui::Slider::new(&mut s.jaw,0.72..=1.28).text("Mâchoire"));
                        if t.id!="tete" {
                            ui.separator();
                            ui.add(egui::Slider::new(&mut s.mass,0.76..=1.45).text("Corpulence"));
                            ui.add(egui::Slider::new(&mut s.waist,0.77..=1.4).text("Tour de taille"));
                        }
                        if ui.small_button("Proportions initiales").clicked(){
                            let d=Object3D::new(t,o.pos,o.color).style;
                            (s.head,s.wide,s.height,s.jaw,s.mass,s.waist)=(d.head,d.wide,d.height,d.jaw,d.mass,d.waist);
                        }
                    });
                    if t.id!="tete" {
                        egui::CollapsingHeader::new("Vêtements").default_open(true).show(ui, |ui| {
                            ui.horizontal_wrapped(|ui|{
                                for (k,name) in ["Sans haut","T-shirt","Chemise","Veste"].iter().enumerate(){
                                    if ui.selectable_value(&mut s.top,k as u8,*name).clicked(){s.sleeves=if k==1{0.42}else{0.97};}
                                }
                            });
                            if s.top!=0{ui.add(egui::Slider::new(&mut s.sleeves,0.15..=1.).text("Manches"));}
                            ui.horizontal_wrapped(|ui|{
                                for (k,name) in ["Sans bas","Pantalon","Short"].iter().enumerate(){
                                    if ui.selectable_value(&mut s.pants,k as u8,*name).clicked(){s.hem=if k==2{0.41}else{0.98};}
                                }
                            });
                            if s.pants!=0{ui.add(egui::Slider::new(&mut s.hem,0.22..=1.).text("Longueur"));}
                            ui.add(egui::Slider::new(&mut s.ease,0.96..=1.28).text("Ampleur"));
                        });
                    }
                }
                if matches!(t.id,"trex"|"raptor") {
                    ui.add(egui::Slider::new(&mut o.face.mouth_open,0.0..=1.0).text("Mâchoire"));
                }
                mouth_ui::talk(ui,&mut o);
                egui::Frame::new().fill(ACCENT_SOFT).corner_radius(6.0).inner_margin(6.0).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if ui
                        .button(RichText::new("✏ Dessiner sur cet objet").strong())
                        .on_hover_text(
                            "Crayon et gomme dessinent sur la surface (habits, cheveux, visage…) : \
                             les traits suivent l'objet quand il tourne ou plie ses membres",
                        )
                        .clicked()
                    {
                        action = 5;
                    }
                    if !o.marks.is_empty() {
                        ui.label(RichText::new(format!("{} trait(s) dessiné(s) sur l'objet", o.marks.len())).small().color(TEXT_SOFT));
                    }
                    if !o.marks.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .small_button("Copier sur les autres images")
                                .on_hover_text(format!(
                                    "Donne ces dessins à tous les « {} » du croquis et des images de cette scène",
                                    t.name
                                ))
                                .clicked()
                            {
                                action = 6;
                            }
                            if ui.small_button("🗑 Effacer les dessins").clicked() {
                                action = 7;
                            }
                        });
                    }
                });
                ui.add_space(4.0);
                egui::Frame::new().fill(Color32::from_rgb(232, 240, 250)).corner_radius(6.0).inner_margin(6.0).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new("🧱 Modeler la forme").strong());
                    let mt = self.model_tool;
                    if ui
                        .add(egui::Button::selectable(mt == Some(ModelTool::Garment), RichText::new("👕 Vêtement dessiné").strong()))
                        .on_hover_text(
                            "Tracez la silhouette d'un vêtement par-dessus le personnage (pantalon, veste, robe, manches…) : \
                             il habille les parties du corps couvertes et plie avec elles",
                        )
                        .clicked()
                    {
                        self.model_tool = Some(ModelTool::Garment);
                    }
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add(egui::Button::selectable(mt == Some(ModelTool::Add(false)), "＋ Ovoïde dessiné"))
                            .on_hover_text("Tracez le contour d'une forme sur l'objet (chignon, nez, jupe…) : elle devient un volume rond")
                            .clicked()
                        {
                            self.model_tool = Some(ModelTool::Add(false));
                        }
                        if ui
                            .add(egui::Button::selectable(mt == Some(ModelTool::Add(true)), "＋ Bloc dessiné"))
                            .on_hover_text("Tracez le contour d'une forme : elle devient un bloc (sac, livre, casquette…)")
                            .clicked()
                        {
                            self.model_tool = Some(ModelTool::Add(true));
                        }
                        if ui
                            .add(egui::Button::selectable(mt == Some(ModelTool::Retouch), "✋ Retoucher"))
                            .on_hover_text("Cliquez un volume de l'objet pour l'élargir, l'allonger, le déplacer ou le supprimer")
                            .clicked()
                        {
                            self.model_tool = Some(ModelTool::Retouch);
                        }
                        if mt.is_some() && ui.button("✔ Terminer").clicked() {
                            self.model_tool = None;
                            self.edit_part = None;
                        }
                    });
                    let hint = match mt {
                        Some(ModelTool::Garment) => "Tracez d'un seul trait la silhouette du vêtement par-dessus le personnage, de face ou de profil : pour un pantalon, de la taille aux chevilles en passant entre les jambes.",
                        Some(ModelTool::Add(_)) => "Tracez un contour fermé sur le dessin : il devient un volume accroché au membre en dessous, qui suit ses mouvements.",
                        Some(ModelTool::Retouch) => "Cliquez un volume sur le dessin pour le choisir, glissez-le pour le déplacer.",
                        None => "Ajoutez des volumes en les dessinant, ou retouchez ceux du modèle. Les changements valent pour cet objet ; « Enregistrer dans la bibliothèque » en fait un nouveau modèle.",
                    };
                    ui.label(RichText::new(hint).small().color(TEXT_SOFT));
                    if let (Some(ModelTool::Retouch), Some(e)) = (mt, self.edit_part) {
                        let parts = o.parts(t);
                        if let Some((pd, _)) = parts.get(e) {
                            let bone = t.bones.get(pd.bone).map(|b| b.name).unwrap_or("?");
                            let added = e >= t.parts.len();
                            let garment = o.garment_of(e).is_some();
                            ui.label(format!(
                                "{} · {}",
                                if garment { "Vêtement" } else if added { "Volume ajouté" } else { "Volume du modèle" },
                                bone
                            ));
                            if garment {
                                ui.checkbox(&mut self.whole_limb, "Tout le vêtement").on_hover_text("Sinon, seulement la pièce choisie");
                            } else {
                                ui.checkbox(&mut self.whole_limb, format!("Tout « {bone} »"))
                                    .on_hover_text("Appliquer aux autres volumes de cette partie du corps");
                            }
                            let group = o.part_group(e, self.whole_limb);
                            let mut sc = o.part_scale(e);
                            let before = sc;
                            for (k, label) in ["Largeur", "Longueur", "Épaisseur"].iter().enumerate() {
                                ui.add(egui::Slider::new(&mut sc[k], 0.2..=3.0).logarithmic(true).custom_formatter(|v, _| format!("× {v:.2}")).text(*label));
                            }
                            if sc != before {
                                // the same change for the whole group, relative to each one's own
                                for &g in &group {
                                    let cur = o.part_scale(g);
                                    let f = [0, 1, 2].map(|k| sc[k] / before[k].max(1e-3));
                                    o.set_part_scale(g, [0, 1, 2].map(|k| cur[k] * f[k]));
                                }
                            }
                            ui.horizontal_wrapped(|ui| {
                                if ui.small_button("↺ Forme d'origine").clicked() {
                                    o.reset_parts(&group);
                                }
                                if ui.small_button("🗑 Supprimer").clicked() {
                                    o.remove_parts(&group);
                                    action = 8;
                                }
                            });
                        }
                    }
                    if !o.added.is_empty() || !o.edits.is_empty() {
                        ui.label(
                            RichText::new(format!(
                                "{} volume(s) ajouté(s), {} retouché(s)",
                                o.added.len(),
                                o.edits.iter().filter(|e| e.part < t.parts.len()).count()
                            ))
                            .small()
                            .color(TEXT_SOFT),
                        );
                    }
                });
                }
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.button("⧉ Dupliquer").clicked() {
                        action = 1;
                    }
                    if ui.button("🗑 Supprimer").on_hover_text("Touche Suppr").clicked() {
                        action = 2;
                    }
                    if ui
                        .button("✏ En trait libre")
                        .on_hover_text("Transforme l'objet en traits normaux, modifiables au crayon et à la gomme")
                        .clicked()
                    {
                        action = 3;
                    }
                    if ui
                        .button("💾 Enregistrer la pose")
                        .on_hover_text(
                            "Garde cet objet, avec sa pose et sa déformation, comme nouveau modèle \
                             (fichier glTF standard, rangé dans « Mes objets »)",
                        )
                        .clicked()
                    {
                        action = 4;
                    }
                });
                egui::CollapsingHeader::new("Orientation et taille")
                    .default_open(true)
                    .show(ui, |ui| {
                        if let Some(h0) = crate::stage::height(&o, &ground_cam) {
                            ui.horizontal(|ui| {
                                if ui
                                    .checkbox(&mut o.grounded, "Aimanté au sol")
                                    .on_hover_text("Le modèle reste posé par terre quand vous le tournez, le pliez ou l'agrandissez")
                                    .changed()
                                {
                                    crate::stage::settle(&mut o, &ground_cam);
                                }
                            });
                            let mut h = h0;
                            let s = egui::Slider::new(&mut h, h0.min(0.0)..=600.0)
                                .custom_formatter(|v, _| format!("{v:.0}"))
                                .text("Hauteur (axe Z)");
                            if ui.add(s).changed() && (h - h0).abs() > 0.01 {
                                o.pos[1] -= h - h0;
                                o.grounded = h.abs() < 0.5;
                            }
                        }
                        ui.checkbox(&mut self.free_turn, "Rotation libre")
                            .on_hover_text("Décoché : sur le dessin, le rond orange tourne le modèle seulement autour de l'axe vertical (Z)");
                        angle_slider(ui, &mut o.rot[0], "Tourner (axe Z)");
                        angle_slider(ui, &mut o.rot[1], "Basculer");
                        angle_slider(ui, &mut o.rot[2], "Incliner");
                        ui.add(egui::Slider::new(&mut o.size, 10.0..=400.0).custom_formatter(|v, _| format!("{v:.0}")).text("Taille"));
                        ui.add(
                            egui::Slider::new(&mut o.depth, -1500.0..=600.0)
                                .custom_formatter(|v, _| format!("{v:.0}"))
                                .text("Devant / derrière (axe Y)"),
                        )
                        .on_hover_text("Les objets placés devant cachent ceux de derrière");
                    });
                egui::CollapsingHeader::new("Déformation").show(ui, |ui| {
                    ui.add(egui::Slider::new(&mut o.stretch[0], 0.2..=3.0).text("Largeur"));
                    ui.add(egui::Slider::new(&mut o.stretch[1], 0.2..=3.0).text("Hauteur"));
                    ui.add(egui::Slider::new(&mut o.stretch[2], 0.2..=3.0).text("Profondeur"));
                    if ui.button("Forme d'origine").clicked() {
                        o.stretch = [1.0, 1.0, 1.0];
                    }
                });
                if t.bones.len() > 1 {
                    egui::CollapsingHeader::new("Squelette : tête et membres")
                        .default_open(true)
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(
                                    "Sur le dessin : le point blanc fait pivoter l'articulation dans le plan ; \
                                     le rond ✥ à côté la tourne de gauche à droite (glisser de côté) \
                                     et vers l'avant ou l'arrière (glisser en haut ou en bas).",
                                )
                                .small()
                                .color(Color32::from_gray(90)),
                            );
                            // The fingers have their own slider above, and each bone is here at the end.
                            let finger=|j:usize|o.link.is_none()&&o.anatomy.free()&&crate::anatomy::unslot(j).and_then(|b|o.anatomy.bones.get(b.0)).is_some_and(|b|b.fold.is_some());
                            let (fingers,limbs):(Vec<_>,Vec<_>)=o.joint_names().into_iter().partition(|j|finger(j.0));
                            let show=|ui:&mut Ui,o:&mut Object3D,list:Vec<(usize,String)>|for (bi, name) in list {
                                egui::CollapsingHeader::new(name)
                                    .id_salt(("bone", bi))
                                    .show(ui, |ui| {
                                        let mut j = o.joint(bi);
                                        angle_slider(ui, &mut j[0], "Pivoter");
                                        angle_slider(ui, &mut j[1], "Basculer");
                                        angle_slider(ui, &mut j[2], "Balancer");
                                        if ui.button("Remettre droit").clicked() {
                                            j = [0.0; 3];
                                        }
                                        if j != o.joint(bi) {
                                            o.set_joint(bi, j);
                                        }
                                    });
                            };
                            show(ui,&mut o,limbs);
                            if !fingers.is_empty(){egui::CollapsingHeader::new("Doigts, os par os").id_salt("fingers").show(ui,|ui|show(ui,&mut o,fingers));}
                            if ui.button("Remettre toute la pose à zéro").clicked() {
                                o.joints = vec![[0.0; 3]; t.bones.len()];
                            }
                        });
                }
                if t.is_studio() && o.ink.is_empty(){ui.checkbox(&mut o.blank_face,"Visage vierge");}
                if t.has_face() && !o.blank_face {
                    egui::CollapsingHeader::new("Visage : yeux et bouche")
                        .default_open(true)
                        .show(ui, |ui| {
                            let f = &mut o.face;
                            if t.eyes.is_some() {
                                ui.add(egui::Slider::new(&mut f.eye_spacing, 0.0..=3.1).text("Écart des yeux"));
                                ui.add(egui::Slider::new(&mut f.eye_height, -0.8..=0.9).text("Hauteur des yeux"));
                                ui.add(egui::Slider::new(&mut f.eye_size, 0.04..=0.5).text("Taille des yeux"));
                                ui.add(egui::Slider::new(&mut f.look[0], -1.0..=1.0).text("Regard ↔"));
                                ui.add(egui::Slider::new(&mut f.look[1], -1.0..=1.0).text("Regard ↕"));
                            }
                            if t.brows {
                                ui.add(egui::Slider::new(&mut f.brow_height, -0.05..=0.6).text("Hauteur des sourcils"));
                                ui.add(egui::Slider::new(&mut f.brow_angle, -1.0..=1.0).text("Sourcils : triste ↔ fâché"));
                            }
                            if t.mouth.is_none() && t.jaw.is_some() && !matches!(t.id,"trex"|"raptor") {
                                ui.add(egui::Slider::new(&mut f.mouth_open, 0.0..=1.0).text("Ouvrir la gueule / le bec"));
                            }
                            if t.mouth.is_some() {
                                ui.add(egui::Slider::new(&mut f.mouth_height, -1.2..=0.4).text("Hauteur de la bouche"));
                                ui.add(egui::Slider::new(&mut f.mouth_width, 0.1..=1.8).text("Largeur de la bouche"));
                                ui.add(egui::Slider::new(&mut f.smile, -1.0..=1.0).text("Sourire"));
                                ui.add(egui::Slider::new(&mut f.mouth_open, 0.0..=1.0).text("Bouche ouverte"));
                            }
                            if ui.button("Visage d'origine").clicked() {
                                *f = t.default_face;
                            }
                        });
                }
                egui::CollapsingHeader::new("Trait").show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Couleur");
                        let mut c = Color32::from_rgba_unmultiplied(o.color[0], o.color[1], o.color[2], 255);
                        egui::color_picker::color_edit_button_srgba(ui, &mut c, egui::color_picker::Alpha::Opaque);
                        o.color = c.to_array();
                    });
                    ui.add(egui::Slider::new(&mut o.width, 0.5..=12.0).text("Épaisseur"));
                });

                // Showing a setting may round it: only what the person does counts as a change.
                let acting = ui.input(|i| {
                    i.pointer.any_down()
                        || i.events.iter().any(|e| {
                            !matches!(e, egui::Event::PointerMoved(_) | egui::Event::PointerGone | egui::Event::MouseMoved(_) | egui::Event::WindowFocused(_))
                        })
                });
                if o != before && acting && self.obj_drag.is_none() {
                    if !self.obj_ui_session {
                        self.push_undo();
                        self.obj_ui_session = true;
                    }
                    crate::stage::settle(&mut o, &ground_cam);
                    if let Some(d) = self.target_mut() {
                        d.objects[i] = o.clone();
                    }
                    self.carry_on(i, &crate::motion::Pose::of(&before));
                    self.dirty = true;
                }
                match action {
                    9 => {
                        self.push_undo();
                        let n = crate::motion::wear_everywhere(&mut self.project, &o);
                        crate::stage::settle_all(&mut self.project, o.uid);
                        if n == 0 { self.undo.pop(); }
                        self.say(ui.ctx(), if n == 0 { "Ce modèle a déjà la même apparence partout.".to_string() } else { format!("Apparence appliquée à {n} image(s).") });
                    }
                    1 => {
                        self.push_undo();
                        let mut c = o.clone();
                        c.uid = crate::motion::new_uid();
                        c.pos[0] += 30.0;
                        c.pos[1] += 20.0;
                        let mut n = None;
                        if let Some(d) = self.target_mut() {
                            d.objects.push(c);
                            n = Some(d.objects.len() - 1);
                        }
                        if let Some(n) = n {
                            self.select_obj(n);
                        }
                    }
                    2 => {
                        self.push_undo();
                        if let Some(d) = self.target_mut() {
                            d.objects.remove(i);
                        }
                        self.sel_obj = None;
                    }
                    3 => {
                        self.push_undo();
                        let cam = self.cam();
                        if let Some(d) = self.target_mut() {
                            let s = obj3d::strokes_of(&d.objects, i, &cam);
                            d.strokes.extend(s);
                            d.objects.remove(i);
                        }
                        self.sel_obj = None;
                    }
                    5 => {
                        self.paint_obj = true;
                        self.model_tool = None;
                        self.tool = Tool::Pen;
                    }
                    8 => {
                        self.edit_part = None;
                    }
                    6 => {
                        let n = self.copy_marks_to_scene();
                        self.say(ui.ctx(), format!("Dessins copiés sur {n} autre(s) « {} » de la scène.", t.name));
                    }
                    7 => {
                        self.push_undo();
                        if let Some(d) = self.target_mut() {
                            d.objects[i].marks.clear();
                        }
                    }
                    4 => {
                        let msg = match crate::library::save_object(&o) {
                            Ok((name, path)) => format!("« {name} » ajouté à la bibliothèque ({}).", path.display()),
                            Err(e) => format!("Enregistrement impossible : {e}"),
                        };
                        self.say(ui.ctx(), msg);
                    }
                    _ => {}
                }
            });
    }

    // ------------------------------------------------------------ moving the models

    /// The next pose: a new image where every model is still in place.
    fn add_pose(&mut self){
        if self.panel().frames.is_empty(){
            // The first pose comes from the storyboard; the second one is there to be changed.
            self.push_undo();
            let objects=self.panel().sketch.objects.clone();
            let first=Frame::new(Drawing{strokes:vec![],objects});
            self.project.panels[self.sel_panel].frames=vec![first.clone(),first];
            self.sel_frame=1;
        }else{
            let keep=std::mem::replace(&mut self.keep_objects,true);
            // After the calculated images of a movement, not in the middle of them.
            if let Some((_,end))=crate::motion::segment(&self.panel().frames,self.sel_frame).filter(|_|self.panel().frames[self.sel_frame].auto){self.sel_frame=end;}
            self.add_frame(false);
            self.keep_objects=keep;
        }
        self.tool=Tool::Object;
    }
    /// Coming to a movement already calculated shows its own number of images.
    fn follow_part(&mut self){
        let part=crate::motion::segment(&self.panel().frames,self.sel_frame).map(|(a,b)|(self.sel_panel,a,b));
        if part==self.seen_part{return}
        self.seen_part=part;
        if let Some((_,a,b))=part.filter(|p|p.2>p.1+1){self.motion.count=b-a-1;}
    }
    /// Fills the space between the two poses around the current image.
    fn make_motion(&mut self)->Option<usize>{
        let frames=&self.panel().frames;
        let (a,b)=crate::motion::segment(frames,self.sel_frame)?;
        let new=crate::motion::tween(&frames[a].drawing,&frames[b].drawing,&self.motion);
        let n=new.len();
        self.push_undo();
        self.project.panels[self.sel_panel].frames.splice(a+1..b,new);
        self.sel_frame=a+1+n;
        Some(n)
    }
    /// Animates this scene from where it stands to the models of the next case.
    fn motion_to_next_case(&mut self)->Option<usize>{
        let i=self.sel_panel;
        let next=self.project.panels.get(i+1)?.sketch.clone();
        let fps=self.project.fps;
        let p=self.panel();
        let start=match p.frames.last(){
            Some(f)=>f.drawing.clone(),
            None=>Drawing{strokes:if self.motion.drawn{p.sketch.strokes.clone()}else{vec![]},objects:p.sketch.objects.clone()},
        };
        let left=(p.planned_images(fps) as usize).saturating_sub(p.animated_images() as usize);
        let count=if p.frames.is_empty(){left.max(3)-2}else if left>1{left-1}else{self.motion.count}.min(400);
        let mut end=Drawing{strokes:if self.motion.drawn{start.strokes.clone()}else{vec![]},objects:start.objects.clone()};
        for (o,k) in end.objects.iter_mut().zip(crate::motion::pair(&start.objects,&next.objects)){
            if let Some(k)=k{let id=o.uid;*o=next.objects[k].clone();o.uid=id;}
        }
        let new=crate::motion::tween(&start,&end,&crate::motion::Motion{count,..self.motion});
        self.push_undo();
        let frames=&mut self.project.panels[i].frames;
        if frames.is_empty(){frames.push(Frame::new(start));}
        frames.extend(new);
        frames.push(Frame::new(end));
        self.mode=Mode::Animation;
        self.playing=None;
        self.sel_frame=self.panel().frames.len()-1;
        Some(count)
    }
    /// Why the models can't go to the next case, if they can't.
    fn next_case_problem(&self)->Option<&'static str>{
        let Some(next)=self.project.panels.get(self.sel_panel+1) else{return Some("Il n’y a pas de case après celle-ci.")};
        let p=self.panel();
        let from=p.frames.last().map_or(&p.sketch,|f|&f.drawing);
        if from.objects.is_empty(){return Some("Posez d’abord un modèle dans cette case.")}
        if crate::motion::pair(&from.objects,&next.sketch.objects).iter().all(|k|k.is_none()){
            return Some("La case suivante ne contient aucun des modèles de celle-ci.")
        }
        (!crate::motion::moves(from,&next.sketch)).then_some("Les modèles sont déjà placés comme dans la case suivante.")
    }
    /// The tools that make models move from one image to the next.
    fn motion_ui(&mut self,ui:&mut Ui){
        let animation=self.mode==Mode::Animation;
        egui::Frame::new().fill(Color32::from_rgb(232,240,250)).corner_radius(8.).inner_margin(10.).show(ui,|ui|{
            ui.set_width(ui.available_width());
            ui.label(RichText::new("🏃 Faire bouger les modèles").strong().size(15.));
            let soft=|ui:&mut Ui,t:&str|{ui.label(RichText::new(t).small().color(TEXT_SOFT));};
            if animation{
                soft(ui,"Ici, une case = une image. Placez les modèles, ajoutez une image, déplacez-les un peu, et ainsi de suite.");
                let b=egui::Button::new(RichText::new("✚ Nouvelle image").strong().color(Color32::WHITE)).fill(ACCENT).min_size(Vec2::new(ui.available_width(),32.));
                if ui.add(b).on_hover_text("Juste après celle-ci (N)").clicked(){self.add_frame(false);}
                ui.checkbox(&mut self.keep_objects,"Une nouvelle image reprend les modèles");
                let prev=self.models_before();
                let first=self.sel_frame==0;
                let label=if first{"Reprendre ceux du storyboard"}else{"Reprendre ceux de l’image précédente"};
                if ui.add_enabled(!prev.is_empty(),egui::Button::new(label))
                    .on_hover_text("Remet ces modèles à la même place dans l’image affichée").clicked(){
                    self.take_models(&prev);
                }
                let mut seen=self.onion_prev>0;
                if ui.checkbox(&mut seen,"Voir leur place dans l’image précédente").changed(){self.onion_prev=seen as u32;}
            }else{
                soft(ui,"Placez les modèles dans cette case, puis dans la suivante : le trajet entre les deux se calcule tout seul.");
                ui.checkbox(&mut self.keep_objects,"Une nouvelle case reprend les modèles");
                let prev=self.sel_panel.checked_sub(1).map(|i|self.project.panels[i].sketch.objects.clone()).unwrap_or_default();
                if ui.add_enabled(!prev.is_empty(),egui::Button::new("Reprendre les modèles de la case précédente"))
                    .on_hover_text("Remet les modèles de la case d’avant à la même place dans celle-ci").clicked(){
                    self.push_undo();
                    if let Some(d)=self.target_mut(){crate::motion::bring(d,&prev);}
                    self.tool=Tool::Object;
                }
                ui.checkbox(&mut self.show_prev_case,"Voir leur place dans la case précédente");
                if ui.checkbox(&mut self.project.flow,"Mouvement continu entre les cases à la lecture")
                    .on_hover_text("Décoché : chaque case reste fixe pendant sa durée").changed(){self.dirty=true;self.playing=None;}
            }
            ui.add_space(2.);
            if animation{
                egui::CollapsingHeader::new("Créer des images intermédiaires").id_salt("between").show(ui,|ui|self.between_ui(ui));
            }else{
                self.between_ui(ui);
            }
        });
    }
    /// The models just before the image on screen: the previous image, or the storyboard.
    fn models_before(&self)->Vec<Object3D>{
        let p=self.panel();
        match self.sel_frame.checked_sub(1).and_then(|i|p.frames.get(i)){
            Some(f)=>f.drawing.objects.clone(),
            None=>p.sketch.objects.clone(),
        }
    }
    /// Puts models in the image on screen, created if the scene has none yet.
    fn take_models(&mut self,from:&[Object3D]){
        self.playing=None;
        self.push_undo();
        if self.panel().frames.is_empty(){
            self.project.panels[self.sel_panel].frames.push(Frame::new(Drawing::default()));
            self.sel_frame=0;
        }
        if let Some(d)=self.target_mut(){crate::motion::bring(d,from);}
        self.tool=Tool::Object;
    }
    /// Rhythm, curve, and the calculation of the images between two others.
    fn between_ui(&mut self,ui:&mut Ui){
        let ctx=ui.ctx().clone();
        let animation=self.mode==Mode::Animation;
        let soft=|ui:&mut Ui,t:&str|{ui.label(RichText::new(t).small().color(TEXT_SOFT));};
        ui.vertical(|ui|{
            if animation{
                self.follow_part();
                soft(ui,"Facultatif : placez les modèles sur deux images, les images entre les deux se créent toutes seules.");
                if ui.button("✚ Nouvelle pose").on_hover_text("Une nouvelle image, avec tous les modèles à leur place").clicked(){self.add_pose();}
            }
            let m=&mut self.motion;
            if animation{
                ui.horizontal(|ui|{
                    ui.add(egui::DragValue::new(&mut m.count).range(1..=200));
                    ui.label("images entre les deux poses");
                });
            }
            egui::ComboBox::from_id_salt("rhythm").width(190.).selected_text(crate::motion::RHYTHMS[m.rhythm]).show_ui(ui,|ui|{
                for (k,r) in crate::motion::RHYTHMS.iter().enumerate(){ui.selectable_value(&mut m.rhythm,k,*r);}
            }).response.on_hover_text("Rythme du mouvement");
            ui.add(egui::Slider::new(&mut m.arc,-200.0..=200.).fixed_decimals(0).text("Courbe (saut)"))
                .on_hover_text("0 : en ligne droite. Vers la droite : le trajet passe plus haut, comme un saut.");
            ui.checkbox(&mut m.drawn,"Garder les traits de crayon de la première image")
                .on_hover_text("Pour un décor dessiné à la main. Les traits identiques sur les deux poses sont toujours gardés.");
            if animation{
                let frames=&self.panel().frames;
                let part=crate::motion::segment(frames,self.sel_frame);
                let ready=part.is_some_and(|(a,b)|crate::motion::moves(&frames[a].drawing,&frames[b].drawing));
                let again=part.is_some_and(|(a,b)|b>a+1);
                let label=if again{"Recalculer le mouvement"}else{"Calculer le mouvement"};
                let b=egui::Button::new(RichText::new(label).strong().color(Color32::WHITE)).fill(ACCENT).min_size(Vec2::new(ui.available_width(),32.));
                let r=ui.add_enabled(ready,b).on_disabled_hover_text("Il faut deux poses différentes : ajoutez une pose, puis déplacez un modèle.");
                if let Some((a,b))=part{
                    if ready{soft(ui,&format!("De l’image {} à l’image {}.",a+1,b+1));}
                }
                if r.clicked(){
                    if let Some(n)=self.make_motion(){self.say(&ctx,format!("{n} images calculées. Espace pour voir la scène."));}
                }
            }
            // The storyboard is played, and exported, with the same rhythm and curve.
            if !animation&&(self.project.rhythm,self.project.arc)!=(self.motion.rhythm,self.motion.arc){
                self.project.rhythm=self.motion.rhythm;self.project.arc=self.motion.arc;self.dirty=true;
            }
            let problem=self.next_case_problem();
            let b=egui::Button::new(if animation{"Aller jusqu’à la case suivante du storyboard"}else{"Animer jusqu’à la case suivante  →"});
            let r=ui.add_enabled(problem.is_none(),b).on_disabled_hover_text(problem.unwrap_or(""))
                .on_hover_text("Crée les images de cette scène, selon sa durée, jusqu’à la place des modèles dans la case suivante");
            if r.clicked(){
                if let Some(n)=self.motion_to_next_case(){self.say(&ctx,format!("{n} images calculées jusqu’à la case suivante. Espace pour voir la scène."));}
            }
        });
    }
    /// The way of the selected model through its scene.
    fn draw_path(&self,clip:&Painter,rect:Rect,scale:f32){
        if self.mode!=Mode::Animation||self.tool!=Tool::Object{return}
        let Some(o)=self.sel_obj_index().and_then(|i|self.target()?.objects.get(i)) else{return};
        let cam=self.cam();
        let way:Vec<(usize,bool,Pos2)>=self.panel().frames.iter().enumerate().filter_map(|(i,f)|{
            let q=f.drawing.objects.iter().find(|q|q.uid==o.uid&&o.uid!=0)?;
            let s=cam.see(q.place())?;
            Some((i,f.auto,rect.min+Vec2::new(s[0],s[1])*scale))
        }).collect();
        if way.len()<2||way.iter().all(|w|w.2.distance(way[0].2)<2.){return}
        clip.line(way.iter().map(|w|w.2).collect(),egui::Stroke::new(1.5,ACCENT.gamma_multiply(0.6)));
        for (i,auto,p) in way{
            let r=if i==self.sel_frame{6.}else if auto{2.5}else{4.5};
            clip.circle_filled(p,r,if auto{ACCENT}else{Color32::WHITE});
            clip.circle_stroke(p,r,egui::Stroke::new(1.5,ACCENT));
        }
    }
    /// Repeats a change of pose on the images that follow.
    fn carry_on(&mut self,i:usize,before:&crate::motion::Pose){
        if !self.follow||self.mode!=Mode::Animation{return}
        let Some(o)=self.target().and_then(|d|d.objects.get(i)) else{return};
        let (id,after)=(o.uid,crate::motion::Pose::of(o));
        if id==0||after==*before{return}
        let from=self.sel_frame+1;
        let cam=self.panel().camera;
        for f in self.project.panels[self.sel_panel].frames.iter_mut().skip(from){
            for o in f.drawing.objects.iter_mut().filter(|o|o.uid==id){crate::motion::carry(before,&after,o);crate::stage::settle(o,&cam);}
        }
    }
    /// A model going from one case to the next (used by the checks).
    pub fn show_motion(&mut self){
        let mut o=Object3D::new(obj3d::find("trex").unwrap(),[250.,300.],[40,43,56,255]);
        o.uid=crate::motion::new_uid();o.size*=0.7;
        let mut p=Project::empty();
        p.panels[0].sketch.objects=vec![o.clone()];
        p.panels.push(Panel::new(2));
        o.pos=[700.,330.];o.size*=1.5;o.rot[0]+=0.5;o.set_joint(2,[0.,0.,0.4]);
        p.panels[1].sketch.objects=vec![o];
        self.project=p;
        self.motion.arc=60.;self.tool=Tool::Object;
        self.sel_panel=0;self.sel_frame=0;
        let animation=self.mode==Mode::Animation;
        self.motion_to_next_case();
        if animation{self.sel_frame=self.panel().frames.len()/2;}else{self.mode=Mode::Storyboard;self.sel_panel=1;}
        self.select_obj(0);
    }

    /// For the preview pictures: a small scene with backdrops, from several places.
    pub fn show_scene(&mut self,view:&str){
        use crate::stage::{settle,Axis,Plane};
        let mut p=Project::empty();
        let mut c=p.panels[0].camera;
        let mut put=|id:&str,x:f32,depth:f32,size:f32,turn:f32|{
            let mut o=Object3D::new(obj3d::find(id).unwrap(),[x,300.],[40,43,56,255]);
            o.uid=crate::motion::new_uid();o.depth=depth;o.size*=size;o.rot[0]+=turn;o.grounded=true;
            settle(&mut o,&c);
            p.panels[0].sketch.objects.push(o);
        };
        put("trex",330.,0.,0.6,0.);put("triceratops",700.,-420.,0.7,0.5);
        let mut sky=Plane::new(Axis::X,&[]);
        sky.at=600.;sky.fill=Some([222,238,248,255]);
        let hill=|h:f32,a:f32|->Vec<[f32;2]>{(0..=80).map(|i|{let x=-400.+i as f32*22.;[x,440.-h-h*0.6*(i as f32*0.19+a).sin()]}).collect()};
        for k in 0..40{sky.strokes.push(crate::model::Stroke{pts:hill(150.-k as f32*3.8,0.).iter().map(|q|[q[0],q[1].min(438.)]).collect(),color:[168,205,160,255],width:9.});}
        sky.strokes.push(crate::model::Stroke{pts:vec![[1000.,60.]],color:[250,205,90,255],width:110.});
        let mut wall=Plane::new(Axis::Y,&[]);
        for t in 0..3{
            let x=60.+t as f32*190.;
            wall.strokes.push(crate::model::Stroke{pts:vec![[x,438.],[x+6.,300.]],color:[120,84,52,255],width:20.});
            for k in 0..5{wall.strokes.push(crate::model::Stroke{pts:vec![[x-50.+k as f32*10.,290.-k as f32*24.],[x+60.-k as f32*10.,290.-k as f32*24.]],color:[70,140,90,255],width:30.});}
        }
        p.panels[0].decor=vec![sky,wall];
        if matches!(view,"piece"|"sol"|"tranche"){
            let mut floor=Plane::new(Axis::Floor,&[]);
            for (x,w) in [(420.,120.),(420.,6.)]{
                floor.strokes.push(crate::model::Stroke{pts:(0..=30).map(|i|{let z=-480.+i as f32*36.;[x+90.*(z*0.006).sin(),z]}).collect(),color:if w>50.{[214,190,150,255]}else{[250,246,236,255]},width:w});
            }
            floor.strokes.push(crate::model::Stroke{pts:vec![[800.,60.]],color:[120,185,225,255],width:220.});
            let mut top=Plane::new(Axis::Z,&[]);
            top.at=500.;
            for k in 0..4{top.strokes.push(crate::model::Stroke{pts:vec![[80.,100.+k as f32*150.],[1180.,100.+k as f32*150.]],color:[150,120,95,255],width:26.});}
            p.panels[0].decor.extend([floor,top]);
        }
        let q=std::f32::consts::FRAC_PI_2;
        match view{
            "coupe"|"tranche"=>{}
            "cote"=>c.yaw=q,
            "dessus"=>{c.pitch=q;c.horizon=270.;c.shift=[0.,-170.,300.];}
            _=>{c.yaw=0.6;c.pitch=0.3;c.horizon=270.;}
        }
        if matches!(view,"brouillard"|"fondu"|"defile"|"effets"|"devant"){
            use crate::haze::{Dissolve,Fog};
            if view!="effets"{c=p.panels[0].camera;}
            let Panel{decor:d,fades,..}=&mut p.panels[0];
            if view=="brouillard"||view=="effets"{
                c.fog=Some(Fog::default());
                // The same trees, farther and farther.
                let trees=d[1].strokes.clone();d.remove(1);
                for k in 0..3{
                    let mut far=Plane::new(Axis::X,&d[..]);
                    far.at=100.+k as f32*250.;far.id=100+k as u64;
                    for t in &trees{let mut t=t.clone();for q in &mut t.pts{q[0]+=k as f32*170.;}far.strokes.push(t);}
                    d.push(far);
                }
                d[0].at=1100.;
            }
            if view=="devant"{
                // The trees come in front of one of the animals.
                let trees=d[1].strokes.clone();
                d[1]=Plane::new(Axis::X,&[]);d[1].at=-60.;d[1].strokes=trees;
                for t in &mut d[1].strokes{for q in &mut t.pts{q[0]+=150.;}}
            }
            if view=="fondu"{*fades=[Some(Dissolve{color:[0;3],secs:0.8}),Some(Dissolve{color:[255,240,200],secs:0.5})];}
            if view=="defile"{
                d[0].scroll=[-300.,0.];
                d[0].now=crate::stage::Now::default();
                p.fps=12;
                let next=p.panels[0].clone();
                p.panels.push(next);
            }
        }
        p.panels[0].camera=c;
        self.load(p);
        self.tool=if view=="modele"{Tool::Object}else{Tool::Scene};
        if view=="modele"{self.select_obj(0);}
        if view=="peindre"{let id=self.panel().decor[0].id;self.paint_plane(id);}
        if view=="sol"{self.paint_floor();}
        if view=="zoom"{self.project.panels[0].camera.zoom=2.2;}
        if view=="defile"{self.sel_panel=1;}
        if view=="oignon"{
            // The next image, one step further: the one before shows through, over the set.
            self.mode=Mode::Animation;
            self.add_frame(false);self.add_frame(false);
            self.sel_frame=1;
            let sketch=self.project.panels[0].sketch.clone();
            let f=&mut self.project.panels[0].frames;
            f[0].drawing=sketch;
            f[1].drawing=f[0].drawing.clone();
            f[1].drawing.objects[0].pos[0]+=90.;f[1].drawing.objects[1].depth-=130.;
            self.show_guide=false;self.tool=Tool::Scene;
        }
    }
    /// For the preview picture: colours and images on the surface of the cases.
    pub fn show_cases(&mut self,view:&str){
        use crate::still::{Picture,Still};
        let photo=image::RgbaImage::from_fn(600,600,|x,y|{
            let d=(x as f32-300.).hypot(y as f32-260.);
            image::Rgba(if d<120.{[250,214,110,255]}else if y>430{[70,(120+x/8) as u8,90,255]}else{[(y/3) as u8+60,90,(200-y/5) as u8,255]})
        });
        let mut title=Panel::new(1);
        title.title="Titre".into();title.still=Some(Still{color:[126,176,214],..Still::blank()});title.camera.ground_line=false;
        for k in 0..3{title.sketch.strokes.push(Stroke{pts:(0..=40).map(|i|[260.+i as f32*11.,220.+k as f32*50.+16.*(i as f32*0.6+k as f32).sin()]).collect(),color:[255;4],width:14.});}
        let mut card=Panel::new(3);
        card.title="Coucher de soleil".into();card.camera.ground_line=false;
        card.still=Picture::new(photo).ok().map(Still::image);
        self.project.panels.insert(0,title);
        self.project.panels.insert(2,card);
        self.renumber();
        self.tool=Tool::Pen;
        self.sel_panel=if view=="fixe"{0}else{2};
        // Half seen, over a colour.
        if view=="voile"{if let Some(s)=&mut self.project.panels[2].still{s.color=[250,190,120];s.alpha=0.6;s.picture_alpha=0.5;}}
        if view=="planche"{self.sb_view=SbView::Sheet;}
    }
    /// For the preview picture: a walk placed by hand, one image per case.
    pub fn show_images(&mut self,all:bool){
        let mut o=Object3D::new(obj3d::find("chat").unwrap(),[230.,300.],[40,43,56,255]);
        o.uid=crate::motion::new_uid();
        self.project=Project::empty();
        self.project.panels[0].sketch.objects=vec![o];
        self.mode=Mode::Animation;self.tool=Tool::Object;
        self.sel_panel=0;self.sel_frame=0;
        for k in 0..6{
            self.add_frame(false);
            if let Some(o)=self.target_mut().and_then(|d|d.objects.first_mut()).filter(|_|k>0){
                o.pos[0]+=90.;o.set_joint(2,[0.,0.,if k%2==0{0.}else{0.35}]);
            }
        }
        self.sel_frame=3;self.select_obj(0);
        if all{self.sb_view=SbView::Sheet;}
    }

    // ------------------------------------------------------------ dialogs

    fn dialogs(&mut self, ctx: &egui::Context) {
        match self.dialog {
            Dialog::None => {}
            Dialog::New => {
                let mut open = true;
                let mut choice = 0;
                egui::Window::new("Nouveau projet")
                    .collapsible(false)
                    .resizable(false)
                    .open(&mut open)
                    .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                    .show(ctx, |ui| {
                        if self.dirty {
                            ui.label(
                                RichText::new("Attention : les modifications non enregistrées seront perdues.")
                                    .color(ACCENT),
                            );
                            ui.add_space(6.0);
                        }
                        ui.horizontal(|ui| {
                            if ui.button("Projet vide").clicked() {
                                choice = 1;
                            }
                            if ui.button("Projet d'exemple").clicked() {
                                choice = 2;
                            }
                            if ui.button("Annuler").clicked() {
                                choice = 3;
                            }
                        });
                    });
                match choice {
                    1 => {
                        self.load(Project::empty());
                        self.mode = Mode::Storyboard;
                        self.dialog = Dialog::None;
                    }
                    2 => {
                        self.load(example_project());
                        self.mode = Mode::Storyboard;
                        self.dialog = Dialog::None;
                    }
                    3 => self.dialog = Dialog::None,
                    _ => {}
                }
                if !open {
                    self.dialog = Dialog::None;
                }
            }
            Dialog::Open => {
                let mut open = true;
                let mut picked: Option<PathBuf> = None;
                let list = list_projects();
                egui::Window::new("Ouvrir un projet")
                    .collapsible(false)
                    .resizable(false)
                    .open(&mut open)
                    .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                    .min_width(360.0)
                    .show(ctx, |ui| {
                        if self.dirty {
                            ui.label(
                                RichText::new("Les modifications non enregistrées du projet actuel seront perdues.")
                                    .color(ACCENT)
                                    .small(),
                            );
                        }
                        if list.is_empty() {
                            ui.label("Aucun projet enregistré pour l'instant.");
                        }
                        ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                            for (name, path) in &list {
                                let b = egui::Button::new(format!("📄 {name}"))
                                    .min_size(Vec2::new(ui.available_width(), 28.0));
                                if ui.add(b).clicked() {
                                    picked = Some(path.clone());
                                }
                            }
                        });
                        ui.add_space(6.0);
                        if ui.button("📁 Voir le dossier des projets").clicked() {
                            let _ = std::fs::create_dir_all(projects_dir());
                            export::open_folder(&projects_dir());
                        }
                    });
                if let Some(path) = picked {
                    match load_project(&path) {
                        Ok(p) => {
                            let name = p.name.clone();
                            self.load(p);
                            self.say(ctx, format!("Projet « {name} » ouvert."));
                        }
                        Err(e) => self.say(ctx, format!("Impossible d'ouvrir : {e}")),
                    }
                    self.dialog = Dialog::None;
                }
                if !open {
                    self.dialog = Dialog::None;
                }
            }
            Dialog::Export => {
                let mut open = true;
                let status = self.export_status.lock().unwrap().clone();
                let mut go = false;
                egui::Window::new("Exporter")
                    .collapsible(false)
                    .resizable(false)
                    .open(&mut open)
                    .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                    .min_width(380.0)
                    .show(ctx, |ui| {
                        ui.radio_value(&mut self.export_kind, ExportKind::Video, "Vidéo MP4 de tout le film (lisible partout)");
                        ui.radio_value(&mut self.export_kind, ExportKind::Gif, "GIF animé de tout le film");
                        ui.radio_value(&mut self.export_kind, ExportKind::Png, "Images PNG, une par image du film");
                        ui.radio_value(&mut self.export_kind, ExportKind::Sheet, "Planche du storyboard (une image PNG)");
                        if self.export_kind != ExportKind::Sheet {
                            ui.horizontal(|ui| {
                                ui.label("Largeur");
                                for w in [480u32, 960, 1920] {
                                    ui.radio_value(&mut self.export_width, w, format!("{w} px"));
                                }
                            });
                            ui.label(
                                RichText::new("Les scènes pas encore animées sont montrées avec leur croquis.")
                                    .small()
                                    .color(TEXT_SOFT),
                            );
                        }
                        ui.add_space(6.0);
                        if ui
                            .add_enabled(!status.running, egui::Button::new("📤 Exporter"))
                            .clicked()
                        {
                            go = true;
                        }
                        if status.running {
                            ui.add(egui::ProgressBar::new(status.progress).show_percentage());
                            ctx.request_repaint();
                        }
                        if !status.message.is_empty() {
                            ui.label(RichText::new(&status.message).small());
                        }
                        if let Some(f) = &status.folder {
                            if !status.running && ui.button("📁 Ouvrir le dossier").clicked() {
                                export::open_folder(f);
                            }
                        }
                    });
                if go {
                    export::start(
                        self.project.clone(),
                        self.export_kind,
                        self.export_width,
                        self.export_status.clone(),
                    );
                }
                if !open {
                    self.dialog = Dialog::None;
                }
            }
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.screenshot_logic(&ctx);
        if !ctx.input(|i| i.pointer.any_down()) {
            self.obj_ui_session = false;
            self.cam_ui_session = false;
        }
        if self.pad.is_some(){
            self.sketch_dialog(ui);
            return;
        }
        self.receive_stills(&ctx);
        self.shortcuts(&ctx);
        self.update_playback(&ctx);
        self.keep_selection();
        if self.on_plane.is_some()
            && (self.playing.is_some() || self.plane_index().is_none() || matches!(self.tool, Tool::Object | Tool::Scene))
        {
            self.stop_plane();
        }

        egui::Panel::top("top")
            .frame(
                egui::Frame::new()
                    .fill(Color32::WHITE)
                    .inner_margin(egui::Margin::symmetric(8, 7)),
            )
            .show(ui, |ui| self.top_bar(ui));

        egui::Panel::left("tools")
            .exact_size(196.0)
            .frame(egui::Frame::new().fill(PANEL_BG).inner_margin(10))
            .show(ui, |ui| {
                ScrollArea::vertical().id_salt("tools_scroll").show(ui, |ui| self.tools(ui));
            });

        egui::Panel::right("details")
            .default_size(300.0)
            .size_range(260.0..=460.0)
            .frame(egui::Frame::new().fill(PANEL_BG).inner_margin(10))
            .show(ui, |ui| {
                ScrollArea::vertical().id_salt("details_scroll").show(ui, |ui| {
                    if self.tool == Tool::Scene {
                        self.camera_ui(ui);
                        ui.add_space(8.0);
                    }
                    if self.tool == Tool::Object {
                        self.motion_ui(ui);
                        ui.add_space(8.0);
                        self.object_editor(ui);
                        ui.add_space(8.0);
                    }
                    match self.mode {
                        Mode::Storyboard => self.storyboard_details(ui),
                        Mode::Animation => self.animation_details(ui),
                    }
                });
            });

        let strip_h = if self.mode == Mode::Storyboard { 192.0 } else { 172.0 };
        egui::Panel::bottom("strip")
            .exact_size(strip_h)
            .frame(egui::Frame::new().fill(PANEL_BG).inner_margin(egui::Margin::symmetric(10, 6)))
            .show(ui, |ui| match self.mode {
                Mode::Storyboard => self.storyboard_strip(ui),
                Mode::Animation => self.animation_strip(ui),
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(DESK).inner_margin(12))
            .show(ui, |ui| self.center(ui));
        if !ctx.input(|i| i.pointer.primary_down()) {
            self.case_drag = None;
        }

        self.dialogs(&ctx);

    }
}

// ---------------------------------------------------------------- painting helpers

fn densify(a: [f32; 2], b: [f32; 2]) -> Vec<[f32; 2]> {
    let d = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
    let n = (d / 3.0).ceil().max(1.0) as usize;
    (0..=n)
        .map(|i| {
            let t = i as f32 / n as f32;
            [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
        })
        .collect()
}

fn tint_color(c: [u8; 4], tint: Option<Color32>, alpha: f32) -> Color32 {
    let (r, g, b) = match tint {
        Some(t) => {
            let m = |x: u8, y: u8| (x as f32 * 0.25 + y as f32 * 0.75) as u8;
            (m(c[0], t.r()), m(c[1], t.g()), m(c[2], t.b()))
        }
        None => (c[0], c[1], c[2]),
    };
    let a = (c[3] as f32 * alpha.clamp(0.0, 1.0)) as u8;
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

/// The whole picture, set included, scaled into `rect`.
fn paint_set(p: &Painter, rect: Rect, d: &Drawing, cam: &obj3d::Camera, decor: &[crate::stage::Plane]) {
    for l in &crate::stage::scene(&d.objects, &[], cam, decor).layers {
        paint_strokes(p, rect, l.strokes.iter(), None, 1.0);
    }
    paint_strokes(p, rect, d.strokes.iter(), None, 1.0);
}
/// Seen through the paper, only the lines matter.
fn lines_only(objects: &[Object3D]) -> std::borrow::Cow<'_, [Object3D]> {
    if objects.iter().all(|o| o.paint.is_empty()) { return objects.into() }
    let mut objects = objects.to_vec();
    for o in &mut objects { o.paint.clear(); }
    objects.into()
}

/// Draws a drawing scaled into `rect`.
fn paint_drawing(p: &Painter, rect: Rect, d: &Drawing, cam: &obj3d::Camera, tint: Option<Color32>, alpha: f32) {
    let objects = if tint.is_some() { lines_only(&d.objects) } else { d.objects.as_slice().into() };
    paint_strokes(p, rect, obj3d::strokes(&objects, cam).iter(), tint, alpha);
    paint_strokes(p, rect, d.strokes.iter(), tint, alpha);
}

/// Draws strokes fitted into `rect` (used for the library previews).
fn paint_fit(p: &Painter, rect: Rect, strokes: &[Stroke]) {
    if let Some((off,s))=fit_in(rect,strokes){draw_fit(p,off,s,strokes);}
}
/// Where the origin of the strokes goes, and their scale, to fill `rect`.
fn fit_in(rect:Rect,strokes:&[Stroke])->Option<(Pos2,f32)>{
    let mut bb = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for st in strokes {
        for q in &st.pts {
            bb[0] = bb[0].min(q[0]);
            bb[1] = bb[1].min(q[1]);
            bb[2] = bb[2].max(q[0]);
            bb[3] = bb[3].max(q[1]);
        }
    }
    if bb[0] > bb[2] {
        return None;
    }
    let s = (rect.width() / (bb[2] - bb[0]).max(1.0)).min(rect.height() / (bb[3] - bb[1]).max(1.0));
    let off = rect.center() - Vec2::new((bb[0] + bb[2]) * 0.5 * s, (bb[1] + bb[3]) * 0.5 * s);
    Some((off,s))
}
/// Fog of the case: everything melts into it with the distance.
fn fog_ui(ui: &mut Ui, c: &mut obj3d::Camera) {
    let mut on = c.fog.is_some();
    if ui.checkbox(&mut on, "🌫 Brouillard d’éloignement").on_hover_text("Plus un fond est loin, plus il se perd dans la brume. Le brouillard vaut pour toute la case.").changed() {
        c.fog = on.then(crate::haze::Fog::default);
    }
    let Some(f) = &mut c.fog else { return };
    ui.indent("fog", |ui| {
        ui.horizontal(|ui| {
            ui.label("Couleur");
            ui.color_edit_button_srgb(&mut f.color);
        });
        ui.add(egui::Slider::new(&mut f.strength, 0.0..=1.0).custom_formatter(|v, _| format!("{:.0} %", v * 100.0)).text("Densité"));
        let whole = |v: f64, _: std::ops::RangeInclusive<usize>| format!("{:.0}", v + 0.0);
        if ui.add(egui::Slider::new(&mut f.from, -400.0..=2000.0).custom_formatter(whole).text("Commence à")).on_hover_text("Même mesure que l’éloignement des fonds X").changed() {
            f.to = f.to.max(f.from + 50.0);
        }
        if ui.add(egui::Slider::new(&mut f.to, -350.0..=4000.0).custom_formatter(whole).text("Le plus épais à")).changed() {
            f.from = f.from.min(f.to - 50.0);
        }
        ui.checkbox(&mut f.models, "Aussi sur les modèles");
    });
}
/// Fog and sliding of one backdrop.
fn plane_effects(ui: &mut Ui, p: &mut crate::stage::Plane, fog: bool) {
    use crate::stage::Axis;
    if fog {
        let mut on = !p.clear;
        ui.checkbox(&mut on, "Dans le brouillard");
        p.clear = !on;
    }
    ui.collapsing("Défilement", |ui| {
        let names = match p.axis {
            Axis::X => ["Défile ↔", "Défile ↕"],
            Axis::Y => ["Défile vers le lointain", "Défile ↕"],
            _ => ["Défile ↔", "Défile vers le lointain"],
        };
        for (k, name) in names.into_iter().enumerate() {
            ui.add(egui::Slider::new(&mut p.scroll[k], -800.0..=800.0).step_by(10.0).custom_formatter(|v, _| format!("{:.0}", v + 0.0)).text(name))
                .on_hover_text("Vitesse par seconde. La peinture sort d’un côté et revient de l’autre, à la lecture et d’une image à l’autre.");
        }
        if p.scroll != [0.0; 2] {
            ui.checkbox(&mut p.mirror, "Raccord en miroir")
                .on_hover_text("La peinture revient retournée : les bords se rejoignent toujours. Décochez si votre dessin se raccorde déjà, ou s’il contient du texte.");
            if ui.button("Arrêter le défilement").clicked() {
                p.scroll = [0.0; 2];
            }
        }
    });
}
/// Filled shapes waiting to be drawn: the many squares of a pattern go in a single batch.
#[derive(Default)]
struct Flats(Vec<(Vec<Pos2>,Color32)>,bool);
impl Flats{
    /// `hard`: cells side by side, with no soft edge that would show the joints.
    fn push(&mut self,p:&Painter,pts:Vec<Pos2>,c:Color32,hard:bool){
        if hard!=self.1{self.flush(p);self.1=hard;}
        self.0.push((pts,c));
    }
    fn flush(&mut self,p:&Painter){
        let list=std::mem::take(&mut self.0);
        if list.is_empty(){return}
        if list.len()<12&&!self.1{
            for (pts,c) in list{p.add(egui::Shape::convex_polygon(pts,c,egui::Stroke::NONE));}
            return
        }
        let mut mesh=egui::Mesh::default();
        for (pts,c) in list{
            let base=mesh.vertices.len() as u32;
            let n=pts.len() as u32;
            for q in pts{mesh.colored_vertex(q,c);}
            for k in 2..n{mesh.add_triangle(base,base+k-1,base+k);}
        }
        p.add(egui::Shape::mesh(mesh));
    }
}
/// A joint that is shown: those of a limb drawn once stand for both flanks.
fn own_joint(once:[bool;2],i:usize)->bool{!(once[0]&&matches!(i,7..=9|18)||once[1]&&matches!(i,13..=15|20))}
fn draw_fit(p:&Painter,off:Pos2,s:f32,strokes:&[Stroke]){
    let mut flats=Flats::default();
    for st in strokes {
        let col = Color32::from_rgba_unmultiplied(st.color[0], st.color[1], st.color[2], st.color[3]);
        let pts: Vec<Pos2> = st.pts.iter().map(|q| off + Vec2::new(q[0] * s, q[1] * s)).collect();
        if st.width<=0.{flats.push(p,pts,col,st.width<0.);continue}
        flats.flush(p);
        if pts.len() == 1 {
            p.circle_filled(pts[0], (st.width * s * 0.5).max(0.5), col);
        } else {
            p.line(pts, egui::Stroke::new((st.width*s).max(0.65), col));
        }
    }
    flats.flush(p);
}

fn paint_strokes<'a>(
    p: &Painter,
    rect: Rect,
    strokes: impl Iterator<Item = &'a Stroke>,
    tint: Option<Color32>,
    alpha: f32,
) {
    let s = rect.width() / CANVAS_W;
    let mut flats = Flats::default();
    for st in strokes {
        if st.pts.is_empty() {
            continue;
        }
        let col = tint_color(st.color, tint, alpha);
        let w = (st.width * s).max(0.7);
        let pts: Vec<Pos2> = st
            .pts
            .iter()
            .map(|q| Pos2::new(rect.min.x + q[0] * s, rect.min.y + q[1] * s))
            .collect();
        if st.width <= 0.0 {
            flats.push(p, pts, col, st.width < 0.0);
            continue;
        }
        flats.flush(p);
        if pts.len() == 1 {
            p.circle_filled(pts[0], w * 0.5, col);
            continue;
        }
        let opaque = col.a() == 255;
        p.line(pts.clone(), egui::Stroke::new(w, col));
        if opaque && w > 2.0 {
            p.circle_filled(pts[0], w * 0.5, col);
            p.circle_filled(*pts.last().unwrap(), w * 0.5, col);
        }
    }
    flats.flush(p);
}

fn thumb(ui: &mut Ui, size: Vec2, selected: bool, paint: impl FnOnce(&Painter, Rect)) -> Response {
    thumb_with(ui, size, selected, Sense::click(), paint)
}
fn thumb_with(ui: &mut Ui, size: Vec2, selected: bool, sense: Sense, paint: impl FnOnce(&Painter, Rect)) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 3.0, Color32::WHITE);
    // Long scenes: only the thumbnails on screen are drawn.
    if ui.is_rect_visible(rect) {
        paint(&painter, rect);
    }
    let stroke = if selected {
        egui::Stroke::new(3.0, ACCENT)
    } else if resp.hovered() {
        egui::Stroke::new(1.5, Color32::from_gray(120))
    } else {
        egui::Stroke::new(1.0, Color32::from_gray(185))
    };
    ui.painter().rect_stroke(rect, 3.0, stroke, StrokeKind::Outside);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn number_badge(p: &Painter, rect: Rect, text: &str) {
    let pos = rect.left_top() + Vec2::new(4.0, 4.0);
    let galley = p.layout_no_wrap(text.to_string(), egui::FontId::proportional(11.0), Color32::WHITE);
    let bg = Rect::from_min_size(pos, galley.size() + Vec2::new(8.0, 2.0));
    p.rect_filled(bg, CornerRadius::same(4), Color32::from_black_alpha(140));
    p.galley(pos + Vec2::new(4.0, 1.0), galley, Color32::WHITE);
}

fn add_card(ui: &mut Ui, size: Vec2, text: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let fill = if resp.hovered() { ACCENT_SOFT } else { Color32::from_rgb(236, 233, 227) };
    ui.painter().rect_filled(rect, 6.0, fill);
    ui.painter().rect_stroke(
        rect,
        6.0,
        egui::Stroke::new(1.5, Color32::from_gray(160)),
        StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        egui::FontId::proportional(14.0),
        TEXT_SOFT,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn fmt_secs(s: f32) -> String {
    format!("{:.1} s", s).replace('.', ",")
}

fn setup_style(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Light);
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = Vec2::new(8.0, 6.0);
        style.spacing.button_padding = Vec2::new(9.0, 4.0);
        style.visuals.panel_fill = PANEL_BG;
        style.visuals.window_fill = Color32::WHITE;
        style.visuals.selection.bg_fill = ACCENT_SOFT;
        style.visuals.selection.stroke = egui::Stroke::new(1.0, Color32::from_rgb(140, 60, 0));
        style.visuals.hyperlink_color = ACCENT;
        for (_, font) in style.text_styles.iter_mut() {
            font.size *= 1.05;
        }
    });
}

fn wrap_angle(a: f32) -> f32 {
    let tau = std::f32::consts::TAU;
    let mut a = (a + std::f32::consts::PI) % tau;
    if a < 0.0 {
        a += tau;
    }
    a - std::f32::consts::PI
}

fn angle_slider(ui: &mut Ui, v: &mut f32, label: &str) -> Response {
    let pi = std::f32::consts::PI;
    ui.add(
        egui::Slider::new(v, -pi..=pi)
            .text(label)
            .custom_formatter(|x, _| format!("{:.0}°", x.to_degrees()))
            .custom_parser(|t| {
                t.trim()
                    .trim_end_matches('°')
                    .trim()
                    .replace(',', ".")
                    .parse::<f64>()
                    .ok()
                    .map(|d| d.to_radians())
            }),
    )
}

#[derive(Clone)]
struct Draft{
    /// The model being made, and its name: going back can lead to another one.
    doc:u32,
    name:String,
    side:Option<crate::solid::profile::FromSide>,
    refs:refs::Pictures,
    paint:crate::paint::Paint,
    /// The mouth, placed on the page of the main drawing.
    mouth:Option<crate::mouth::Mouth>,
    frame:Option<[f32;3]>,
    views:[crate::sketch::Lines;2],
    anatomy:crate::anatomy::Anatomy,
    link:Option<crate::transfer::Link>,
    base:Option<Object3D>,
    editing:Option<usize>,
}
/// A brush stroke being drawn, and its reflection on the other side.
struct Live{last:[f32;2],group:Option<u32>,cur:Option<usize>,twin:Option<usize>,saved:bool}
/// What a drag on the sheet is changing, and the drawing as it was when it began.
struct Grab{
    line:usize,
    /// Handle of the selection frame (-1, 0 or 1 on each axis); (0,0) moves the shape.
    handle:[i8;2],
    push:bool,
    from:[f32;2],
    frame:[f32;4],
    start:Draft,
}
#[cfg(test)]
#[path="paint_tests.rs"]
mod paint_tests;
#[cfg(test)]
#[path="motion_tests.rs"]
mod motion_tests;
#[cfg(test)]
#[path="stage_tests.rs"]
mod stage_tests;
#[cfg(test)]
#[path="play_tests.rs"]
mod play_tests;
#[cfg(test)]
#[path="haze_tests.rs"]
mod haze_tests;
#[cfg(test)]
#[path="workshop_tests.rs"]
mod workshop_tests;
#[path="refs.rs"]
mod refs;
#[path="parts.rs"]
mod parts;
use parts::{APART,HOOK};
#[path="mouth_ui.rs"]
mod mouth_ui;
use mouth_ui::MOUTH;
#[cfg(test)]
#[path="mouth_tests.rs"]
mod mouth_tests;
#[cfg(test)]
#[path="parts_tests.rs"]
mod parts_tests;
#[path="cases.rs"]
mod cases;
#[cfg(test)]
#[path="cases_tests.rs"]
mod cases_tests;
#[path="removal.rs"]
mod removal;
#[path="skeleton_ui.rs"]
mod skeleton_ui;
#[path="digits.rs"]
mod digits;
#[path="eyes.rs"]
mod eyes;
#[cfg(test)]
#[path="eyes_tests.rs"]
mod eyes_tests;
#[cfg(test)]
#[path="digits_tests.rs"]
mod digits_tests;
#[cfg(test)]
#[path="skeleton_tests.rs"]
mod skeleton_tests;
const GALLERY:usize=3;
const MODIFY:u8=3;
const PUSH:u8=4;
const PAINT:u8=5;
/// Placing the picture lying under the drawing, and taking a pattern from it.
const REF:u8=6;
const CUT:u8=7;
/// Camera without perspective, to paint on the drawings.
/// How far the camera of a case zooms, out and in.
const CAM_ZOOM:[f32;2]=[0.25,8.];
const FLAT:obj3d::Camera=obj3d::Camera{focal_mm:4000.,horizon:270.,..obj3d::Camera::PLAIN};
struct SketchPad {
    doc:u32,
    /// The main drawing is the profile (and where each of its shapes goes).
    side:Option<crate::solid::profile::FromSide>,
    /// Limbs drawn only once on the profile (front, hind), for this state of the drawing.
    once:(u64,[bool;2]),
    /// Outlines of the other flank, on the page.
    twins:crate::sketch::Lines,
    /// The profile shows the wing at rest too, for the same state of the drawing.
    fold:bool,
    /// Wings folded.
    folded:bool,
    /// Joints of the parts being tried out, and the part on its sheet.
    trial:Vec<obj3d::V3>,
    part:usize,
    pull:Option<parts::Pull>,
    /// The body seen from above, behind the wing.
    above:Option<(crate::sketch::Lines,f32)>,
    /// Picture lying under each view, the ones already on disk, and the one being chosen.
    refs:refs::Pictures,
    stored:Option<(String,refs::Stored)>,
    waiting:Option<refs::Waiting>,
    full_again:bool,
    cut:Option<[f32;2]>,
    cut_end:[f32;2],
    wheel_at:f64,
    /// Pattern laid by the bucket instead of a colour.
    motif:Option<u16>,
    naming:Option<Naming>,
    removal:removal::Removal,
    paint:crate::paint::Paint,
    mouth:Option<crate::mouth::Mouth>,
    /// The sound being tried out.
    sound:u8,
    desk:mouth_ui::Desk,
    bench:skeleton_ui::Bench,
    /// Fingers to add at the end of a limb.
    digits:digits::Digits,
    /// Middle and scale of a sketch when its colours were laid.
    frame:Option<[f32;3]>,
    pen:u8,
    pen_size:f32,
    tint:[u8;4],
    /// The bucket takes colours back.
    empty:bool,
    /// The brush stays on the shape where it began.
    inside:bool,
    /// Paints the other side of the body too.
    both:bool,
    /// How close each view is.
    eyes:eyes::Eyes,
    live:Option<Live>,
    ring:f32,
    flat_view:Option<(std::rc::Rc<crate::paint::View>,[f32;4])>,
    link:Option<crate::transfer::Link>,
    base:Option<Object3D>,
    picked:Option<usize>,
    grab:Option<Grab>,
    push_radius:f32,
    symmetric:bool,
    together:bool,
    /// Shows the skeleton over the drawings and the volume.
    bones:bool,
    /// Joint being tried out on the volume (the head by default).
    test_bone:Option<usize>,
    test_bend:f32,
    anatomy:crate::anatomy::Anatomy,
    tool:u8,
    tube_radius:f32,
    moving:Option<usize>,
    test_turn:f32,
    test_nod:f32,
    name:String,
    brush:u8,
    wire:bool,
    views:[crate::sketch::Lines;2],
    undo:Vec<Draft>,
    redo:Vec<Draft>,
    tab:usize,
    angle:f32,
    pitch:f32,
    depth:f32,
    zones:[f32;3],
    guide:bool,
    roundness:f32,
    strength:f32,
    editing:Option<usize>,
    preview:Option<Object3D>,
    message:String,
    original_fullscreen:bool,
    fullscreen:bool,
}

impl SketchPad{
    fn new(ctx:&egui::Context)->Self{
        let original_fullscreen=ctx.input(|i|i.viewport().fullscreen.unwrap_or(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
        Self{original_fullscreen,fullscreen:true,..Self::blank()}
    }
    fn blank()->Self{
        Self{doc:0,side:None,once:(0,[false;2]),twins:vec![],fold:false,folded:false,trial:vec![],part:0,pull:None,above:None,refs:Default::default(),stored:None,waiting:None,full_again:false,cut:None,cut_end:[0.;2],wheel_at:-9.,motif:None,naming:None,removal:Default::default(),
            paint:Default::default(),mouth:None,sound:0,desk:Default::default(),bench:Default::default(),digits:Default::default(),frame:None,pen:0,pen_size:24.,tint:[240,140,40,255],empty:false,inside:true,both:false,eyes:Default::default(),live:None,ring:0.,flat_view:None,
            link:None,base:None,picked:None,grab:None,push_radius:28.,symmetric:true,together:true,bones:true,test_bone:None,test_bend:0.,
            anatomy:Default::default(),tool:0,tube_radius:6.,moving:None,test_turn:0.,test_nod:0.,name:String::new(),brush:0,wire:false,views:Default::default(),undo:vec![],redo:vec![],tab:0,angle:-0.68,pitch:0.,
            depth:1.,zones:[0.;3],guide:true,strength:1.,roundness:0.65,editing:None,preview:None,
            message:String::new(),original_fullscreen:false,fullscreen:false}
    }
    fn draft(&self)->Draft{
        Draft{doc:self.doc,name:self.name.clone(),side:self.side.clone(),refs:self.refs.clone(),paint:self.paint.clone(),mouth:self.mouth.clone(),frame:self.frame,views:self.views.clone(),anatomy:self.anatomy.clone(),link:self.link.clone(),base:self.base.clone(),editing:self.editing}
    }
    fn restore(&mut self,d:Draft){
        if d.doc!=self.doc{self.doc=d.doc;self.name=d.name;self.waiting=None;self.eyes.at=Default::default();}
        let seen=self.refs.each_ref().map(|r|r.as_ref().map(|r|r.opacity));
        self.refs=d.refs;self.side=d.side;
        for (r,o) in self.refs.iter_mut().zip(seen){if let (Some(r),Some(o))=(r,o){r.opacity=o;}}
        self.motif=None;self.cut=None;
        self.paint=d.paint;self.mouth=d.mouth;self.frame=d.frame;self.live=None;
        self.views=d.views;self.anatomy=d.anatomy;self.link=d.link;self.base=d.base;self.editing=d.editing;
        self.picked=None;self.grab=None;self.pull=None;self.message.clear();
        if self.piece().is_none(){self.part=0;if self.tab==APART||self.tool==HOOK{self.tab=0;self.tool=0;}}
    }
    /// The main drawing shows the model from its side.
    fn sideways(&self)->bool{self.link.as_ref().map_or(self.side.is_some(),|l|l.sideways)}
    /// Tool in hand when none is chosen.
    fn rest(&self)->u8{if self.link.is_some()||self.tab==2{MODIFY}else{0}}
    fn skeleton(&self,kind:usize)->crate::anatomy::Anatomy{
        use crate::anatomy::Anatomy;
        if kind==0{Default::default()}
        else if kind==crate::anatomy::INSECT{self.insect()}
        else if kind==crate::anatomy::OWN{
            // Kept as it is, whatever the view it was made for.
            let mut a=self.anatomy.clone();
            if self.side.is_none(){for b in &mut a.bones{b.both=false;}}
            a
        }
        else if self.side.is_some(){let mut a=Anatomy::profile(kind);self.seat_tail(&mut a);a}else{Anatomy::preset(kind)}
    }
    /// The bones of the tail go along the one that is drawn, if there is one.
    fn seat_tail(&self,a:&mut crate::anatomy::Anatomy){
        if a.kind!=2||a.free(){return}
        let Some(mut o)=crate::sketch::fit(&self.views[0]) else{return};
        o.side=self.side.clone();o.anatomy=a.normalized(&self.views[0]);
        let Some(t)=crate::solid::profile::tail(&o) else{return};
        let [l,t0,r,b]=crate::sketch::bounds(&self.views[0]);
        let (x,y,k)=((l+r)*0.5,(t0+b)*0.5,(b-t0)/7.65);
        a.set_tail(t.map(|p|[x+p[0]*k,y-p[1]*k]));
    }
    /// Limbs that the profile shows once stand for both sides: no joint of their own.
    fn once(&mut self)->[bool;2]{
        use std::hash::{Hash,Hasher};
        let Some(side)=&self.side else{return [false;2]};
        let mut h=std::collections::hash_map::DefaultHasher::new();
        (&side.places,side.pieces.iter().filter(|p|p.kind==crate::solid::pieces::WING).count(),self.anatomy.kind).hash(&mut h);
        for p in self.views[0].iter().flat_map(|l|l.iter().chain([&[-1.;2]])).chain(&self.anatomy.points){p.map(f32::to_bits).hash(&mut h);}
        let key=h.finish();
        if self.once.0!=key{
            let o=crate::sketch::fit(&self.views[0]).map(|mut o|{o.side=self.side.clone();o.anatomy=self.anatomy.normalized(&self.views[0]);o});
            self.once=(key,o.as_ref().map_or([true;2],crate::solid::profile::once));
            let [l,t,r,b]=crate::sketch::bounds(&self.views[0]);
            let (x,y,k)=((l+r)*0.5,(t+b)*0.5,(b-t)/7.65);
            self.fold=o.as_ref().is_some_and(crate::solid::profile::folds);
            self.twins=o.map_or(vec![],|o|crate::solid::profile::twins(&o,[-12./k,4./k]));
            for p in self.twins.iter_mut().flatten(){*p=[x+p[0]*k,y-p[1]*k];}
        }
        self.once.1
    }
    /// Chooses whether the main drawing is the face or the profile.
    fn set_side(&mut self,on:bool){
        if self.link.is_some()||on==self.side.is_some(){return}
        self.checkpoint();
        // A drawing already made for the other view becomes the main one.
        if !self.views[1].is_empty(){self.views.swap(0,1);self.refs.swap(0,1);self.eyes.at.swap(0,1);self.tab=1-self.tab.min(1);}
        let painted=!self.paint.is_empty();
        let parted=self.piece().is_some();
        let spoke=self.mouth.take().is_some();
        self.side=on.then(Default::default);
        self.paint.wash();self.both=on;
        let kind=if on||self.anatomy.kind!=2{self.anatomy.kind}else{0};
        self.anatomy=self.skeleton(kind);
        self.picked=None;self.preview=None;self.test_bone=None;
        if painted{self.message="Les couleurs suivaient l’autre vue : elles ont été retirées. « Annuler » les rend.".into();}
        if spoke{self.message="La bouche était placée sur l’autre vue : elle a été retirée. « Annuler » la rend.".into();}
        if parted{self.message="Les parties étaient accrochées au profil : elles ont été retirées. « Annuler » les rend.".into();}
    }
    /// Another model from here on.
    fn renew(&mut self){
        self.doc=self.undo.iter().chain(&self.redo).map(|d|d.doc).fold(self.doc,u32::max)+1;
        self.refs=Default::default();self.stored=None;self.waiting=None;self.motif=None;self.cut=None;
        self.eyes.at=Default::default();
    }
    /// The model with the settings of its volume.
    fn finished(&mut self)->Result<Object3D,String>{
        let mut o=self.object()?;
        o.stretch[2]=self.depth;o.roundness=self.roundness;o.profile_strength=Some(self.strength);
        o.depth_zones=self.zones;o.brush=self.brush;o.model_name=self.name.trim().to_owned();
        Ok(o)
    }
    /// Keeps the model and its pictures among the person's objects.
    fn save(&mut self){
        let done=self.finished().and_then(|o|{
            let said=crate::library::save_reference(&o,&self.name)?;
            let name=self.name.trim().to_owned();
            self.store_images(&name)?;
            Ok(said)
        });
        self.message=done.unwrap_or_else(|e|e);
    }
    /// A sample becomes an object of the person's own, under the name they chose.
    fn create(&mut self,sheet:usize,name:&str){
        self.start_sheet(sheet);
        self.name=name.trim().to_owned();
        self.save();
        self.undo.clear();self.redo.clear();
    }
    /// Starts from a sheet drawn by hand (an example or an empty page).
    fn start(&mut self,views:[crate::sketch::Lines;2],kind:usize,side:bool){
        self.checkpoint();self.renew();
        self.side=side.then(Default::default);
        self.paint.clear();self.mouth=None;self.sound=0;self.frame=None;self.both=side;
        self.views=views;
        self.anatomy=self.skeleton(kind);
        self.link=None;self.base=None;self.editing=None;self.picked=None;self.preview=None;
        self.name.clear();self.reset_volume();self.folded=false;
        self.tool=0;self.tab=0;
    }
    fn reset_volume(&mut self){
        self.strength=1.;self.depth=1.;self.zones=[0.;3];self.roundness=0.65;self.test_turn=0.;self.test_nod=0.;self.test_bend=0.;self.test_bone=None;self.trial.clear();
    }
    /// Opens any object as drawings: a sketch as it was drawn, a model of the library
    /// as one outline per piece.
    fn open(&mut self,o:&Object3D,editing:Option<usize>)->bool{
        let place=page_of(o);
        let (views,link)=if let Some(link)=&o.link{
            ([o.ink.iter().map(|l|l.iter().map(|p|link.sheet(0,*p)).collect()).collect(),o.profile.clone()],Some(link.clone()))
        }else if !o.ink.is_empty(){
            let mut lines=o.ink.clone();
            for p in lines.iter_mut().flatten(){*p=[place[0]+p[0]*place[2],place[1]-p[1]*place[2]];}
            ([lines,o.profile.clone()],None)
        }else if let Some((views,link))=crate::transfer::draw(o){(views,Some(link))}
        else{self.message="Ce modèle n’a pas de volume à dessiner.".into();return false};
        self.checkpoint();self.renew();
        self.side=if link.is_none()&&o.sideways(){Some(o.side.clone().unwrap_or_default())}else{None};
        self.anatomy=o.anatomy.clone();
        self.folded=o.folded;
        if link.is_none(){
            for p in self.side.iter_mut().flat_map(|s|&mut s.pieces){*p=p.to_page(place);}
            for p in &mut self.anatomy.points{*p=[place[0]+p[0]*place[2],place[1]-p[1]*place[2]];}
        }
        self.reset_volume();
        self.depth=o.stretch[2];
        self.zones=o.depth_zones;
        if !o.ink.is_empty(){self.roundness=o.roundness;}
        self.strength=o.profile_strength.unwrap_or(1.);
        self.name=if o.link.is_some()||!o.ink.is_empty(){o.model_name.clone()}else{String::new()};
        self.brush=o.brush;
        self.base=link.is_some().then(||{
            let mut b=o.clone();
            // Drawings made on the model are now paint of the workshop.
            b.marks.clear();b.paint.clear();
            b.ink.clear();b.profile.clear();b.link=None;
            b
        });
        self.paint=o.paint.clone();
        if let (true,Some(l))=(o.ink.is_empty(),&link){self.paint=crate::transfer::marks_as_paint(o,l);}
        self.both=link.as_ref().map_or(self.side.is_some(),|l|l.sideways);
        self.views=views;self.link=link;self.editing=editing;
        self.frame=None;
        if self.link.is_none(){
            let [l,t,r,b]=crate::sketch::bounds(&self.views[0]);
            self.frame=Some([(l+r)*0.5,(t+b)*0.5,(b-t)/7.65]);
        }
        let at=self.link.as_ref().map(|l|{let c=l.sheet(0,[0.,0.]);[c[0],c[1],l.scale]}).or(self.frame);
        self.mouth=o.mouth.as_ref().zip(at).map(|(m,at)|m.to_page(at));self.sound=0;
        // Four-legged models from before had no bones in their tail.
        if self.link.is_none()&&self.side.is_some()&&self.anatomy.tail().is_none(){let mut a=self.anatomy.clone();self.seat_tail(&mut a);self.anatomy=a;}
        self.picked=None;self.preview=None;self.tab=0;self.tool=MODIFY;
        true
    }
    fn model(&self)->Option<&'static Template>{self.base.as_ref().and_then(|b|b.template())}
    /// Joint of a transferred model under the pointer, on the current view.
    fn joint_at(&self,p:[f32;2],reach:f32)->Option<usize>{
        let (link,t)=(self.link.as_ref()?,self.model()?);
        let (joints,_)=crate::transfer::skeleton(self.base.as_ref()?,link,&self.views)?;
        (1..t.bones.len()).filter(|&b|!(self.tab==0&&link.far_bone(b)))
            .map(|b|{let q=joints[b];(b,crate::solid::dist(link.sheet(self.tab,[if self.tab==0{q[0]}else{q[2]},q[1]]),p))})
            .filter(|v|v.1<reach).min_by(|a,b|a.1.total_cmp(&b.1)).map(|v|v.0)
    }
    /// Places a joint under the pointer, and its twin across the body.
    fn move_joint(&mut self,bone:usize,p:[f32;2]){
        let view=self.tab;
        let symmetric=self.symmetric;
        let Some(base)=&self.base else{return};
        let Some(link)=&mut self.link else{return};
        let Some((joints,_))=crate::transfer::skeleton(base,link,&self.views) else{return};
        let (q,j)=(link.model(view,p),joints[bone]);
        let d=if view==0{[q[0]-j[0],q[1]-j[1],0.]}else{[0.,q[1]-j[1],q[0]-j[2]]};
        link.shift_joint(bone,d);
        if let Some(t)=link.twin_bone(bone).filter(|_|symmetric){
            let k=if link.sideways{2}else{0};
            let mut m=d;m[k]=-m[k];
            link.shift_joint(t,m);
        }
    }
    fn draw_skeleton(&self,painter:&Painter,pos:&dyn Fn([f32;2])->Pos2,hover:Option<usize>){
        if !self.bones&&self.tool!=2{return}
        let (Some(link),Some(t),Some(base))=(&self.link,self.model(),&self.base) else{return};
        let Some((joints,tips))=crate::transfer::skeleton(base,link,&self.views) else{return};
        let at=|q:obj3d::V3|pos(link.sheet(self.tab,[if self.tab==0{q[0]}else{q[2]},q[1]]));
        let strong=self.tool==2;
        let blue=if strong{Color32::from_rgb(79,142,201)}else{Color32::from_rgb(140,182,219)};
        let lines=link.bone_lines(t,&joints,&tips);
        for far in [true,false]{
            for (b,a,z) in lines.iter().filter(|l|(self.tab==0&&link.far_bone(l.0))==far){
                let c=if far{Color32::from_rgb(205,222,236)}else{blue};
                painter.line_segment([at(*a),at(*z)],egui::Stroke::new(if strong{2.4}else{1.7},c));
                let head=t.bones[*b].name=="Tête";
                let r=if hover==Some(*b){8.}else if strong{6.}else{3.5};
                painter.circle_filled(at(joints[*b]),r,Color32::WHITE);
                painter.circle_stroke(at(joints[*b]),r,egui::Stroke::new(2.,if head&&!far{ACCENT}else{c}));
            }
        }
    }
    /// Bone turned by the head test.
    fn head(&self)->Option<usize>{
        if self.link.is_some(){self.model()?.bone_index("Tête")}
        else if self.anatomy.free(){self.anatomy.skull().map(crate::anatomy::slot)}else{Some(3)}
    }
    /// Closest shape under a point: its outline first, then the smallest shape around it.
    fn shape_at(&self,p:[f32;2],reach:f32)->Option<usize>{
        closest(&self.views[self.tab],&|i:usize|self.tab==0&&self.link.as_ref().is_some_and(|l|l.piece_of(0,i).is_some_and(|k|l.pieces[k].far)),p,reach)
    }
    /// Applies a change to a shape, its twin and what hangs from it. `vertical` is the
    /// same change of height (y → a·y+b), carried over to the other view.
    fn reshape(&mut self,line:usize,together:bool,f:&dyn Fn([f32;2])->[f32;2],vertical:Option<[f32;2]>){
        let view=self.tab;
        let mut moved:Vec<(Vec<[f32;2]>,bool)>=vec![];
        let mut painted:Vec<(u32,bool)>=vec![(crate::paint::LINE+line as u32,false)];
        let mut mirror=0.;
        let piece=self.link.as_ref().and_then(|l|l.piece_of(view,line));
        let flip=|p:[f32;2],m:f32|[2.*m-p[0],p[1]];
        if let (Some(k),Some(t))=(piece,self.model()){
            let link=self.link.as_mut().unwrap();
            let mut set:Vec<(usize,bool)>=if together{link.attached(t,k)}else{vec![k]}.into_iter().map(|k|(k,false)).collect();
            let across=(view==0)!=link.sideways;
            mirror=if view==0{link.sheet(0,[0.,0.])[0]}else{150.};
            if self.symmetric{
                for (k,_) in set.clone(){
                    if let Some(t)=link.pieces[k].twin{if !set.iter().any(|s|s.0==t){set.push((t,across));}}
                }
            }
            painted=set.iter().map(|s|(s.0 as u32,s.1)).collect();
            for (k,mirrored) in set{
                let p=&mut link.pieces[k];
                if let Some(i)=p.lines[view]{
                    let l=&mut self.views[view][i];
                    if view==0{moved.push((l.clone(),mirrored));}
                    for q in l.iter_mut(){*q=if mirrored{flip(f(flip(*q,mirror)),mirror)}else{f(*q)};}
                }
                if let Some([a,b])=vertical{
                    if let Some(i)=p.lines[1-view]{for q in &mut self.views[1-view][i]{q[1]=a*q[1]+b;}}
                    for q in &mut p.rest[1]{q[1]=a*q[1]+b;}
                }
            }
        }else{
            let l=&mut self.views[view][line];
            moved.push((l.clone(),false));
            for q in l.iter_mut(){*q=f(*q);}
        }
        // So do the colours.
        let (link,frame)=(&self.link,self.frame);
        if link.is_some()||view==0&&frame.is_some(){
            let g=frame.unwrap_or([0.,0.,1.]);
            self.paint.each(|d|{
                let Some(&(_,mirrored))=painted.iter().find(|s|s.0==d.piece) else{return};
                let h=if view==0{0}else{2};
                let q=[d.p[h],d.p[1]];
                let q=link.as_ref().map_or([g[0]+q[0]*g[2],g[1]-q[1]*g[2]],|l|l.sheet(view,q));
                let q=if mirrored{flip(f(flip(q,mirror)),mirror)}else{f(q)};
                let q=link.as_ref().map_or([(q[0]-g[0])/g[2],(g[1]-q[1])/g[2]],|l|l.model(view,q));
                d.p[h]=q[0];d.p[1]=q[1];
            });
        }
        if view==0{
            for (m,mirrored) in &moved{
                let mirrored=*mirrored;
                self.follow_mouth(m,&|q|if mirrored{flip(f(flip(q,mirror)),mirror)}else{f(q)});
            }
        }
        // Eyes, mouth, buttons... follow the shape they are drawn on.
        let size=|l:&[[f32;2]]|{let b=crate::solid::bbox(l);(b[2]-b[0]).max(b[3]-b[1])};
        for i in 0..self.views[view].len(){
            if i==line||self.link.as_ref().is_some_and(|l|l.piece_of(view,i).is_some()){continue}
            let l=&mut self.views[view][i];
            let host=moved.iter().find(|(m,_)|m.len()>3&&!l.is_empty()&&size(l)<0.6*size(m)
                &&l.iter().filter(|p|crate::solid::contains(m,**p)).count()*10>=l.len()*9);
            if let Some(&(_,mirrored))=host{
                for q in l.iter_mut(){*q=if mirrored{flip(f(flip(*q,mirror)),mirror)}else{f(*q)};}
            }
        }
    }
    fn remove_picked(&mut self){
        let Some(i)=self.picked.take() else{return};
        self.checkpoint();
        let twin=self.link.as_ref().filter(|_|self.symmetric).and_then(|l|{
            let k=l.piece_of(self.tab,i)?;
            l.pieces[l.pieces[k].twin?].lines[self.tab]
        });
        let mut gone=vec![i];gone.extend(twin);
        gone.sort_unstable_by(|a,b|b.cmp(a));
        for i in gone{
            let piece=self.link.as_ref().and_then(|l|l.piece_of(self.tab,i).map(|k|(k,l.pieces[k].lines[0])));
            if let Some((k,_))=piece{self.paint.drop_piece(k);}
            if let Some(i)=if self.tab==0{Some(i)}else{piece.and_then(|p|p.1)}{self.paint.drop_line(i);}
            crate::transfer::take_out(&mut self.views,&mut self.link,self.tab,i);
            if let (0,Some(s))=(self.tab,&mut self.side){s.drop_line(i);}
        }
        if self.link.is_none(){self.base=None;}
    }
    /// Selecting, moving, resizing and pushing shapes on the sheet.
    fn modify(&mut self,ui:&Ui,resp:&Response,origin:Pos2,s:f32){
        let sheet=|p:Pos2|{let q=(p-origin)/s;[q.x,q.y]};
        let press=ui.input(|i|i.pointer.press_origin()).map(sheet);
        if resp.clicked(){
            self.picked=resp.interact_pointer_pos().and_then(|p|self.shape_at(sheet(p),9./s));
        }
        if let (true,Some(p))=(resp.drag_started(),press){
            let push=self.tool==PUSH;
            let mut handle=None;
            if let (false,Some(i))=(push,self.picked){
                let b=crate::solid::bbox(&self.views[self.tab][i]);
                handle=frame_handles(b).into_iter().find(|h|crate::solid::dist(h.1,p)<11./s).map(|h|h.0);
            }
            if handle.is_none(){
                // A drag that begins on the selected shape keeps it, whatever is above.
                let hold=self.picked.is_some_and(|i|{
                    let l=&self.views[self.tab][i];
                    !push&&l.len()>3&&crate::solid::contains(l,p)
                });
                if !hold{self.picked=self.shape_at(p,if push{self.push_radius}else{9./s});}
                handle=Some([0,0]);
            }
            if let Some(line)=self.picked{
                self.checkpoint();
                let frame=crate::solid::bbox(&self.views[self.tab][line]);
                self.grab=Some(Grab{line,handle:handle.unwrap(),push,from:p,frame,start:self.draft()});
            }
        }
        if let (true,Some(p))=(resp.dragged(),resp.interact_pointer_pos().map(sheet)){self.drag_to(p);}
        if resp.drag_stopped(){self.grab=None;}
    }
    fn drag_to(&mut self,p:[f32;2]){
        let Some(g)=self.grab.take() else{return};
        self.views=g.start.views.clone();self.link=g.start.link.clone();
        self.paint=g.start.paint.clone();self.frame=g.start.frame;self.mouth=g.start.mouth.clone();
        let d=[p[0]-g.from[0],p[1]-g.from[1]];
        if g.push{
            let (c,r)=(g.from,self.push_radius);
            self.reshape(g.line,false,&|q|{
                let w=(-2.*(crate::solid::dist(q,c)/r).powi(2)).exp();
                [q[0]+d[0]*w,q[1]+d[1]*w]
            },None);
        }else if g.handle==[0,0]{
            self.reshape(g.line,self.together,&|q|[q[0]+d[0],q[1]+d[1]],Some([1.,d[1]]));
        }else{
            // Resize from the opposite side of the frame.
            let mut k=[1.,1.];let mut fixed=[0.,0.];
            for a in 0..2{
                let (lo,hi)=(g.frame[a],g.frame[a+2]);
                fixed[a]=if g.handle[a]>0{lo}else{hi};
                if g.handle[a]!=0&&hi-lo>0.5{
                    k[a]=((hi-lo+d[a]*g.handle[a] as f32)/(hi-lo)).clamp(0.08,12.);
                }
            }
            self.reshape(g.line,self.together,&|q|[fixed[0]+(q[0]-fixed[0])*k[0],fixed[1]+(q[1]-fixed[1])*k[1]],Some([k[1],fixed[1]*(1.-k[1])]));
        }
        self.grab=Some(g);
    }
    fn checkpoint(&mut self){
        if self.undo.len()>=60{self.undo.remove(0);}
        self.undo.push(self.draft());
        self.redo.clear();
        self.message.clear();
    }
    /// The model as its drawings stand now, with its colours.
    fn object(&mut self)->Result<Object3D,String>{
        if let (Some(link),Some(base))=(&self.link,&self.base){
            let mut o=base.clone();
            o.ink=self.views[0].iter().map(|l|l.iter().map(|p|link.model(0,*p)).collect()).collect();
            o.profile=self.views[1].clone();
            o.link=Some(link.clone());
            o.joints.fill([0.;3]);
            if crate::solid::build(&o).is_none(){return Err("Il ne reste aucune forme à mettre en volume.".into())}
            o.paint=self.paint.clone();
            o.mouth=self.mouth_for();o.say=0;
            if o.mouth.is_some(){o.face.mouth_open=0.;}
            return Ok(o)
        }
        let Some(mut o)=crate::sketch::fit(&self.views[0]) else {
            return Err(if self.side.is_some(){"Complétez le profil avant de calculer le volume."}else{"Complétez la vue de face avant de calculer le volume."}.into())
        };
        let side=&self.views[1];
        if !side.is_empty(){
            let [l,t,r,b]=crate::sketch::bounds(side);
            if b-t<12. || r-l<3. || r-l>4.*(b-t) {
                return Err(if self.side.is_some(){"Tracez le contour complet de la face ou effacez cette vue."}else{"Tracez le contour complet du profil ou effacez cette vue."}.into())
            }
        }
        o.anatomy=self.anatomy.normalized(&self.views[0]);
        o.profile=side.clone();
        // A sketch is measured from its own bounds: colours stay put when these change.
        let [l,t,r,b]=crate::sketch::bounds(&self.views[0]);
        let now=[(l+r)*0.5,(t+b)*0.5,(b-t)/7.65];
        if let Some(old)=self.frame.filter(|f|*f!=now&&!self.paint.is_blank()){
            let k=old[2]/now[2];
            self.paint.each(|d|d.p=[(old[0]+d.p[0]*old[2]-now[0])/now[2],(now[1]-old[1]+d.p[1]*old[2])/now[2],d.p[2]*k]);
            for s in &mut self.paint.strokes{s.size*=k;s.from*=k;s.total*=k;}
            for t in &mut self.paint.textures{t.moved(k,|p|[(old[0]+p[0]*old[2]-now[0])/now[2],(now[1]-old[1]+p[1]*old[2])/now[2]]);}
        }
        self.frame=Some(now);
        o.sheet=Some(now);
        o.paint=self.paint.clone();
        if self.side.is_some(){
            o.side=self.side.clone();
            for p in o.side.iter_mut().flat_map(|s|&mut s.pieces){*p=p.to_model(now);}
            o.folded=self.folded;
            crate::solid::profile::mirror_skeleton(&mut o);
        }
        o.mouth=self.mouth_for();
        // As it was drawn: colours are laid on the drawing.
        o.face.mouth_open=o.mouth.as_ref().map_or(0.,|m|m.still());
        Ok(o)
    }
    fn generate(&mut self){
        let mut o=match self.object(){Ok(o)=>o,Err(m)=>{self.message=m;return}};
        if self.preview.is_none(){self.angle=if self.sideways(){0.5}else{-0.68};self.pitch=0.;}
        self.picked=None;
        if let Some(old)=&self.preview{o.rot=old.rot;}
        self.preview=Some(o);
        self.tab=2;
        self.message.clear();
    }
    /// The model laid flat behind the current drawing, and how its sheet maps to the page
    /// (x = a·x+b, then the same for y).
    fn flat(&mut self)->Option<(Object3D,[f32;4])>{
        const S:f32=120.;
        let mut o=self.object().ok()?;
        // Open wings and other parts would hide the body.
        o.folded=true;
        if let Some(s)=&mut o.side{s.pieces.retain(|p|p.kind==crate::solid::pieces::WING);}
        let sideways=self.sideways();
        o.pos=[480.,270.];o.depth=0.;o.size=S;o.stretch=[1.;3];
        let quarter=std::f32::consts::FRAC_PI_2;
        o.rot=[if self.tab==0{0.}else if sideways{quarter}else{-quarter},0.,0.];
        let (tab,frame)=(self.tab,self.frame);
        let side=crate::solid::side_frame(&self.views[1]);
        // Seen from the nose, the near flank is on the left; on a profile, the front is on the right.
        let turn=if sideways{1.}else{-1.};
        let page=|h:f32,y:f32|->Option<[f32;2]>{
            if let Some(l)=&o.link{return Some(l.sheet(tab,[h,y]))}
            let f=frame?;
            Some(if tab==0{[f[0]+h*f[2],f[1]-y*f[2]]}
                else if let Some((spine,mid,k))=side{[spine+turn*h/k,mid-y/k]}else{[150.+turn*h*f[2],f[1]-y*f[2]]})
        };
        let (c,d)=(page(0.,0.)?,page(1.,1.)?);
        // Which way the horizontal axis of the drawing goes on the flat sheet.
        let axis=o.global(&FLAT).m[0];
        let k=axis[if tab==0{0}else{2}];
        let (ax,ay)=((d[0]-c[0])/k,-(d[1]-c[1])/S);
        Some((o,[ax,c[0]-480.*ax,ay,c[1]-270.*ay]))
    }
    /// Paints under the pointer. `to` turns a place on screen into the sheet of the view,
    /// `zoom` is the size of its pixels on screen.
    fn brush_input(&mut self,ui:&Ui,resp:&Response,view:&crate::paint::View,to:&dyn Fn(Pos2)->[f32;2],zoom:f32){
        use crate::paint::FILL;
        let size=self.pen_size*0.0015*view.mesh.span();
        let down=resp.is_pointer_button_down_on()&&ui.input(|i|i.pointer.primary_down());
        let at=resp.interact_pointer_pos().or_else(||resp.hover_pos());
        if let (true,Some(p))=(down,at){
            let q=to(p);
            match self.live.as_ref().map(|l|l.last){
                None=>{
                    self.live=Some(Live{last:q,group:None,cur:None,twin:None,saved:false});
                    if self.pen==FILL{self.bucket(view,q);}else{self.dab(view,q,size);}
                }
                Some(a) if self.pen!=FILL&&a!=q=>{
                    let step=(size*view.scale*0.2).max(1.5);
                    let n=((crate::solid::dist(a,q)/step).ceil() as usize).clamp(1,400);
                    for k in 1..=n{
                        let f=k as f32/n as f32;
                        self.dab(view,[a[0]+(q[0]-a[0])*f,a[1]+(q[1]-a[1])*f],size);
                    }
                    if let Some(l)=&mut self.live{l.last=q;}
                }
                _=>{}
            }
        }else{self.live=None;}
        self.ring=size*view.scale*zoom*0.5;
    }
    /// Shows the size of the brush around the pointer.
    fn brush_ring(&self,ui:&Ui,resp:&Response){
        if self.tool!=PAINT||self.pen==crate::paint::FILL{return}
        if let Some(p)=resp.hover_pos(){
            let r=self.ring.max(2.);
            let painter=ui.painter_at(resp.rect);
            painter.circle_stroke(p,r+1.,egui::Stroke::new(1.,Color32::WHITE));
            painter.circle_stroke(p,r,egui::Stroke::new(1.2,if self.pen==crate::paint::ERASE{TEXT_SOFT}else{ACCENT}));
        }
    }
    /// The first change of a gesture can be undone in one step.
    fn before_paint(&mut self,d:Draft){
        if self.live.as_ref().is_none_or(|l|l.saved){return}
        if let Some(l)=&mut self.live{l.saved=true;}
        if self.undo.len()>=60{self.undo.remove(0);}
        self.undo.push(d);
        self.redo.clear();self.message.clear();
    }
    /// The same place on the other side of the body.
    fn across(&self,view:&crate::paint::View,h:&crate::paint::Hit)->Option<([f32;3],usize)>{
        if !self.both{return None}
        let mut p=h.p;
        let k=if self.sideways(){2}else{0};
        p[k]=-p[k];
        let piece=view.mesh.piece(h.part);
        let part=match self.link.as_ref().and_then(|l|l.pieces.get(piece as usize)){
            Some(own)=>own.twin.map_or(Some(h.part),|t|view.mesh.part_of(t as u32)),
            None=>view.mesh.part_near(p),
        };
        part.map(|k|(p,k))
    }
    fn dab(&mut self,view:&crate::paint::View,q:[f32;2],size:f32){
        use crate::paint::{Dab,ERASE,PaintStroke};
        let hit=view.hit(q);
        let far=|a:[f32;3],b:[f32;3]|obj3d::len(obj3d::sub(a,b));
        if self.pen==ERASE{
            let Some(h)=hit else{return};
            let old=self.draft();
            let mut changed=self.paint.erase(h.p,size*0.5);
            if let Some((p,_))=self.across(view,&h){changed|=self.paint.erase(p,size*0.5);}
            if changed{self.before_paint(old);}
            return
        }
        let group=self.live.as_ref().and_then(|l|l.group);
        let Some(h)=hit.filter(|h|!self.inside||group.is_none_or(|g|g==view.mesh.group(h.part))) else{
            if let Some(l)=&mut self.live{l.cur=None;l.twin=None;}
            return
        };
        if self.live.as_ref().is_some_and(|l|!l.saved){let d=self.draft();self.before_paint(d);}
        let twin=self.across(view,&h).filter(|t|far(t.0,h.p)>size*0.35);
        let blank=PaintStroke{brush:self.pen,color:self.tint,size,free:!self.inside,from:0.,total:0.,pts:vec![]};
        let Some(live)=&mut self.live else{return};
        live.group=Some(view.mesh.group(h.part));
        let strokes=&mut self.paint.strokes;
        let mut put=|slot:&mut Option<usize>,p:[f32;3],part:usize|{
            let dab=Dab::new(p,view.mesh.piece(part));
            let last=slot.and_then(|i|strokes.get(i)).and_then(|s|s.pts.last());
            if last.is_some_and(|l|far(l.p,p)<size*0.12){return}
            // A jump in depth starts another stroke.
            if last.is_none_or(|l|far(l.p,p)>(size*0.95).max(5./view.scale)){strokes.push(blank.clone());*slot=Some(strokes.len()-1);}
            strokes[slot.unwrap()].pts.push(dab);
        };
        put(&mut live.cur,h.p,h.part);
        match twin{Some((p,k))=>put(&mut live.twin,p,k),None=>live.twin=None}
    }
    /// Colours the whole shape under the pointer, or the closed detail around it.
    fn bucket(&mut self,view:&crate::paint::View,q:[f32;2]){
        let Some(h)=view.hit(q) else{return};
        let m=&view.mesh;
        let mut list:Vec<(u32,Option<u32>)>=vec![];
        let detail=m.detail(&h).filter(|_|m.piece(h.part)<crate::solid::pieces::PART);
        let mut add=|part:usize,line:Option<u32>|{
            if line.is_some(){list.push((m.piece(part),line));}
            else{list.extend(m.pieces_with(part).into_iter().map(|p|(p,None)));}
        };
        add(h.part,detail);
        if let Some((p,part))=self.across(view,&h){
            if detail.is_none(){add(part,None);}
            else if let Some(l)=m.detail_at(p){add(part,Some(l));}
        }
        let old=self.draft();
        let motif=self.motif.filter(|&m|(m as usize)<self.paint.textures.len());
        let color=(!self.empty).then(||motif.map_or(self.tint,|m|self.paint.textures[m as usize].mean()));
        let mut changed=false;
        for (piece,line) in list{changed|=self.paint.fill(piece,line,color,motif);}
        if changed{self.before_paint(old);}
    }
    /// A few strokes of every brush across the model (used by the checks).
    fn try_brushes(&mut self){
        self.tool=PAINT;self.picked=None;
        let tab=self.tab;
        self.tab=0;
        let Some((o,_))=self.flat() else{return};
        let Some(view)=crate::paint::view(&o,&FLAT) else{return};
        let b=crate::solid::bbox(&o.ink.iter().flatten().map(|p|[480.+p[0]*120.,270.-p[1]*120.]).collect::<Vec<_>>());
        let at=|x:f32,y:f32|[b[0]+(b[2]-b[0])*x,b[1]+(b[3]-b[1])*y];
        let size=self.pen_size*0.0015*view.mesh.span();
        for (k,c) in [[250,200,170],[60,110,200]].iter().enumerate(){
            self.tint=[c[0],c[1],c[2],255];
            for x in 0..12{
                self.live=Some(Live{last:[0.;2],group:None,cur:None,twin:None,saved:true});
                self.bucket(&view,at(x as f32/11.,if k==0{0.1}else{0.85}));
            }
        }
        for pen in 0..6u8{
            self.pen=pen;
            let c=PALETTE[[4,10,8,9,11,7][pen as usize]];
            self.tint=[c[0],c[1],c[2],255];
            self.live=Some(Live{last:[0.;2],group:None,cur:None,twin:None,saved:true});
            let y=0.2+0.1*pen as f32;
            for x in 0..=90{let x=x as f32/90.;self.dab(&view,at(x,y+0.02*(x*20.).sin()),size);}
        }
        self.live=None;self.pen=0;self.tab=tab;
        if tab==2{self.generate();}
    }
    fn undo_step(&mut self,forward:bool){
        let v=if forward{self.redo.pop()}else{self.undo.pop()};
        let Some(v)=v else{return};
        let now=self.draft();
        if forward{self.undo.push(now);}else{self.redo.push(now);}
        self.restore(v);
        if self.tab==2{
            self.generate();
            if !self.message.is_empty(){self.tab=0;self.preview=None;self.message.clear();}
        }
    }
    /// The skeleton of a sketch; a limb drawn once has only its near joints.
    fn draw_anatomy(&mut self,painter:&Painter,pos:&dyn Fn([f32;2])->Pos2){
        if !self.anatomy.active()||self.tab!=0||!self.bones&&self.tool!=2{return}
        if self.anatomy.free(){return self.draw_bones(painter,pos)}
        let once=self.once();
        let own_joint=|once:[bool;2],i:usize|own_joint(once,i)&&!self.spare_joint(i);
        let guide=if self.tool==2||self.views[0].is_empty(){Color32::from_rgb(79,142,201)}else{Color32::from_rgb(125,172,216)};
        for (a,b) in self.anatomy.segments().into_iter().filter(|l|own_joint(once,l.0)&&own_joint(once,l.1)){
            painter.line_segment([pos(self.anatomy.points[a]),pos(self.anatomy.points[b])],egui::Stroke::new(1.7,guide));
        }
        let r=if self.tool==2{6.}else{4.};
        for (i,&q) in self.anatomy.points.iter().enumerate().filter(|v|own_joint(once,v.0)){
            painter.circle_filled(pos(q),r,Color32::WHITE);
            painter.circle_stroke(pos(q),r,egui::Stroke::new(2.,if i==3||i==16{ACCENT}else{guide}));
        }
    }
    /// The other flank, in grey: what the profile will add by itself.
    fn draw_twins(&mut self,painter:&Painter,pos:&dyn Fn([f32;2])->Pos2){
        if self.tab!=0||self.side.is_none(){return}
        self.once();
        for l in &self.twins{painter.line(l.iter().copied().map(pos).collect(),egui::Stroke::new(1.8,Color32::from_gray(178)));}
    }
    /// What to do next, written on the sheet.
    fn hint(&self,painter:&Painter,at:Pos2){
        let kind=self.anatomy.kind;
        let text=if self.link.is_some()||self.tab!=0{return}
            else if self.tool==PAINT&&self.views[0].is_empty(){"Les brosses colorient une forme déjà dessinée.\nDessinez d’abord l’animal ou le personnage avec « Contour » ou « Tube »."}
            else if self.side.is_none()||self.tool==2||self.tool==PAINT{return}
            else if self.views[0].is_empty()&&kind==2{"Dessinez autour du squelette, nez à droite : avec « Contour », le corps et la tête,\npuis avec « Tube », la queue, une patte avant et une patte arrière, en suivant les traits bleus.\nLes deux autres pattes et l’autre œil se font tout seuls."}
            else if self.views[0].is_empty(){"Dessinez le profil, nez à droite. Un membre, une oreille ou un œil se dessine une seule fois."}
            else if !self.twins.is_empty(){"En gris : l’autre flanc, ajouté par symétrie."}
            else{return};
        painter.text(at,Align2::LEFT_TOP,text,egui::FontId::proportional(15.),TEXT_SOFT);
    }
    fn draw(&mut self,ui:&mut Ui){
        let size=ui.available_size();
        let (r,resp)=ui.allocate_exact_size(size,if self.tool>=MODIFY{Sense::click_and_drag()}else{Sense::drag()});
        let painter=ui.painter_at(r);
        painter.rect_filled(r,0.,Color32::WHITE);
        let resp=self.look(ui,resp,r,self.tab.min(1),true);
        let s=(r.height()-20.)/320.;
        let (origin,s)=self.eyes.at[self.tab.min(1)].seen(r,(r.center()-Vec2::new(150.,160.)*s,s));
        let pos=|p:[f32;2]|origin+Vec2::new(p[0],p[1])*s;
        self.receive_image(ui.ctx());
        if let Some(i)=&self.refs[self.tab]{i.show(&painter,&pos,if self.tool==CUT{1.}else{i.opacity});}
        if matches!(self.tool,REF|CUT){
            for line in &self.views[self.tab]{painter.line(line.iter().copied().map(pos).collect(),egui::Stroke::new(1.4,Color32::from_gray(if self.tool==CUT{190}else{90})));}
            self.image_input(ui,&resp,&painter,origin,s);
            resp.on_hover_cursor(if self.tool==CUT{egui::CursorIcon::Crosshair}else{egui::CursorIcon::Move});
            return
        }
        if self.guide{
            let blue=Color32::from_rgb(201,219,231);
            for y in [10.,60.,110.,160.,210.,260.,310.]{
                let y=pos([0.,y]).y;
                painter.hline(r.x_range(),y,egui::Stroke::new(1.,blue));
            }
            painter.vline(pos([150.,0.]).x,r.y_range(),egui::Stroke::new(1.,blue));
            if self.tab==1 && self.link.is_none() {
                for line in &self.views[0]{
                    painter.line(line.iter().copied().map(pos).collect(),egui::Stroke::new(1.6,blue));
                }
            }
        }
        self.draw_twins(&painter,&pos);
        if self.tab==0&&self.tool!=PAINT&&self.paint.is_empty(){self.draw_mouth(&painter,&pos);}
        // Colours, under every line.
        let painting=self.tool==PAINT;
        if painting||!self.paint.is_empty(){
            // A contour being drawn does not count until it is finished.
            if !(self.tool<2&&resp.dragged()){
                self.flat_view=self.flat().and_then(|(mut o,map)|{o.paint.clear();Some((crate::paint::view(&o,&FLAT)?,map))});
            }
            if let Some((view,[ax,bx,ay,by]))=self.flat_view.clone(){
                if painting{
                    let to=|p:Pos2|{let q=(p-origin)/s;[(q.x-bx)/ax,(q.y-by)/ay]};
                    self.brush_input(ui,&resp,&view,&to,ax.abs()*s);
                }
                let mut colours=view.render_at(&self.paint,320.,self.eyes.at[self.tab.min(1)].zoom);
                for st in &mut colours{
                    st.width*=ax.abs();
                    for p in &mut st.pts{*p=[p[0]*ax+bx,p[1]*ay+by];}
                }
                draw_fit(&painter,origin,s,&colours);
                if self.tab==0{self.draw_mouth(&painter,&pos);}
            }else if painting&&resp.is_pointer_button_down_on(){
                self.message=self.object().err().unwrap_or_else(||"Fermez d’abord le contour pour pouvoir le peindre.".into());
            }
        }else{self.flat_view=None;}
        if painting{
            let far=|i:usize|self.tab==0&&self.link.as_ref().is_some_and(|l|l.piece_of(0,i).is_some_and(|k|l.pieces[k].far));
            for pass in [true,false]{for (i,line) in self.views[self.tab].iter().enumerate(){
                if far(i)!=pass{continue}
                let (c,w)=if pass{(Color32::from_gray(205),1.4)}else{(Color32::from_rgb(39,44,55),2.)};
                painter.line(line.iter().copied().map(pos).collect(),egui::Stroke::new(w,c));
            }}
            if self.views[self.tab].is_empty(){
                // No side drawing: the calculated volume stands in for it.
                if let Some((mut o,[ax,bx,ay,by]))=self.flat(){
                    o.paint.clear();
                    let mut lines=obj3d::strokes(std::slice::from_ref(&o),&FLAT).to_vec();
                    for st in &mut lines{st.width=2./s;for p in &mut st.pts{*p=[p[0]*ax+bx,p[1]*ay+by];}}
                    draw_fit(&painter,origin,s,&lines);
                }
            }
            self.draw_anatomy(&painter,&pos);
            self.draw_skeleton(&painter,&pos,None);
            self.hint(&painter,r.left_top()+Vec2::new(18.,14.));
            self.brush_ring(ui,&resp);
            resp.on_hover_cursor(egui::CursorIcon::Crosshair);
            return
        }
        self.hint(&painter,r.left_top()+Vec2::new(18.,14.));
        if self.tab==0{self.draw_hooks(&painter,&pos);}
        if self.anatomy.free()&&self.tab==0{
            if self.tool==2{self.bones_input(ui,&resp,&|p|{let q=(r.clamp(p)-origin)/s;[q.x,q.y]},s);}
            if self.tool!=2{self.draw_anatomy(&painter,&pos);}
        }else if self.anatomy.active() && self.tab==0 {
            let once=self.once();
            let own_joint=|once:[bool;2],i:usize|own_joint(once,i)&&!self.spare_joint(i);
            if self.tool==2 && resp.drag_started(){
                self.moving=ui.input(|i|i.pointer.press_origin()).and_then(|p|
                    self.anatomy.points.iter().enumerate().filter(|v|own_joint(once,v.0))
                        .map(|(i,&q)|(i,p.distance(pos(q))))
                        .filter(|v|v.1<24.).min_by(|a,b|a.1.total_cmp(&b.1)).map(|v|v.0));
                if self.moving.is_some(){self.checkpoint();}
            }
            if self.tool==2 && resp.dragged(){
                if let (Some(i),Some(p))=(self.moving,resp.interact_pointer_pos()){
                    let v=(r.clamp(p)-origin)/s;
                    self.anatomy.points[i]=[v.x,v.y];
                }
            }
            self.draw_anatomy(&painter,&pos);
        }
        if self.link.is_some()&&self.tool==2{
            let sheet=|p:Pos2|{let q=(r.clamp(p)-origin)/s;[q.x,q.y]};
            if resp.drag_started(){
                self.moving=ui.input(|i|i.pointer.press_origin()).and_then(|p|self.joint_at(sheet(p),16./s));
                if self.moving.is_some(){self.checkpoint();}
            }
            if let (true,Some(b),Some(p))=(resp.dragged(),self.moving,resp.interact_pointer_pos()){self.move_joint(b,sheet(p));}
            if resp.drag_stopped(){self.moving=None;}
            for line in &self.views[self.tab]{
                painter.line(line.iter().copied().map(pos).collect(),egui::Stroke::new(1.6,Color32::from_gray(150)));
            }
            let hover=self.moving.or_else(||resp.hover_pos().and_then(|p|self.joint_at(sheet(p),16./s)));
            self.draw_skeleton(&painter,&pos,hover);
            if let Some(name)=hover.and_then(|b|self.model()?.bones.get(b)).map(|b|b.name){
                painter.text(r.left_top()+Vec2::new(18.,16.),Align2::LEFT_TOP,name,egui::FontId::proportional(16.),TEXT_SOFT);
            }
            resp.on_hover_cursor(if hover.is_some(){egui::CursorIcon::Grab}else{egui::CursorIcon::Default});
            return
        }
        if self.tool==HOOK{
            self.hook_input(ui,&resp,&|p|{let q=(p-origin)/s;[q.x,q.y]},14./self.eyes.at[0].zoom);
            for line in &self.views[0]{painter.line(line.iter().copied().map(pos).collect(),egui::Stroke::new(1.8,Color32::from_gray(120)));}
            self.draw_hooks(&painter,&pos);
            resp.on_hover_cursor(if self.pull.is_some(){egui::CursorIcon::Grabbing}else{egui::CursorIcon::Grab});
            return
        }
        if self.tool>=MODIFY{
            self.modify(ui,&resp,origin,s);
            let hover=resp.hover_pos().filter(|_|self.grab.is_none()).and_then(|p|{let q=(p-origin)/s;self.shape_at([q.x,q.y],9./s)});
            // The far side of the body first, so that it never covers the near one.
            let behind=|i:usize|self.tab==0&&self.link.as_ref().is_some_and(|l|l.piece_of(0,i).is_some_and(|k|l.pieces[k].far));
            let mut order:Vec<usize>=(0..self.views[self.tab].len()).collect();
            order.sort_by_key(|&i|!behind(i));
            for i in order{
                let line=&self.views[self.tab][i];
                let piece=self.link.as_ref().and_then(|l|l.piece_of(self.tab,i).map(|k|&l.pieces[k]));
                let far=self.tab==0&&piece.is_some_and(|p|p.far);
                let (c,w)=if self.picked==Some(i){(ACCENT,3.2)}else if hover==Some(i){(Color32::from_rgb(79,142,201),3.)}
                    else if far{(Color32::from_gray(205),1.4)}else{(Color32::from_rgb(39,44,55),2.)};
                painter.line(line.iter().copied().map(pos).collect(),egui::Stroke::new(w,c));
            }
            self.draw_skeleton(&painter,&pos,None);
            if let Some(line)=self.picked.and_then(|i|self.views[self.tab].get(i)){
                let b=crate::solid::bbox(line);
                painter.line(line.iter().copied().map(pos).collect(),egui::Stroke::new(3.2,ACCENT));
                if self.tool==MODIFY{
                    painter.rect_stroke(Rect::from_min_max(pos([b[0],b[1]]),pos([b[2],b[3]])),0.,egui::Stroke::new(1.,ACCENT),StrokeKind::Middle);
                    for (_,p) in frame_handles(b){
                        painter.rect_filled(Rect::from_center_size(pos(p),Vec2::splat(9.)),2.,Color32::WHITE);
                        painter.rect_stroke(Rect::from_center_size(pos(p),Vec2::splat(9.)),2.,egui::Stroke::new(1.5,ACCENT),StrokeKind::Middle);
                    }
                }
            }
            if self.tool==PUSH{if let Some(p)=resp.hover_pos(){painter.circle_stroke(p,self.push_radius*s,egui::Stroke::new(1.,ACCENT));}}
            let name=self.picked.or(hover).and_then(|i|{
                let l=self.link.as_ref()?;
                Some(self.model()?.bones.get(l.pieces[l.piece_of(self.tab,i)?].bone)?.name)
            });
            if let Some(name)=name{painter.text(r.left_top()+Vec2::new(18.,16.),Align2::LEFT_TOP,name,egui::FontId::proportional(16.),TEXT_SOFT);}
            resp.on_hover_cursor(if self.grab.is_some(){egui::CursorIcon::Grabbing}else{egui::CursorIcon::Default});
            return
        }
        if self.tool!=2 && resp.drag_started(){
            self.checkpoint();
            let start=ui.input(|i|i.pointer.press_origin()).map(|p|{let q=(r.clamp(p)-origin)/s;[q.x,q.y]});
            self.views[self.tab].push(start.into_iter().collect());
        }
        if self.tool!=2 && resp.dragged(){
            if let (Some(p),Some(line))=(resp.interact_pointer_pos(),self.views[self.tab].last_mut()){
                let v={let q=(r.clamp(p)-origin)/s;[q.x,q.y]};
                if line.last()!=Some(&v){line.push(v);}
            }
        }
        if self.tool==1 && resp.drag_stopped(){
            if let Some(line)=self.views[self.tab].last_mut(){
                *line=crate::anatomy::tube(line,self.tube_radius);
            }
        }
        for (i,line) in self.views[self.tab].iter().enumerate(){
            let width=if self.tool==1 && resp.dragged() && i+1==self.views[self.tab].len(){self.tube_radius*s*2.}else{2.4};
            painter.line(line.iter().copied().map(pos).collect(),egui::Stroke::new(width,Color32::from_rgb(39,44,55)));
        }
        self.draw_skeleton(&painter,&pos,None);
        // Being changed, the bones are over the drawing.
        if self.tool==2&&self.anatomy.free(){
            self.draw_anatomy(&painter,&pos);
            resp.on_hover_cursor(if self.bench.grow{egui::CursorIcon::Crosshair}else{egui::CursorIcon::Grab});
            return
        }
        resp.on_hover_cursor(egui::CursorIcon::Crosshair);
    }
    fn show_volume(&mut self,ui:&mut Ui){
        let painting=self.tool==PAINT;
        let (r,resp)=ui.allocate_exact_size(ui.available_size(),Sense::click_and_drag());
        // While painting, the right button turns the model.
        let resp=self.look(ui,resp,r,eyes::VOLUME,!painting);
        let eye=self.eyes.at[eyes::VOLUME];
        if resp.dragged()&&(!painting||!resp.dragged_by(egui::PointerButton::Primary)){
            self.angle+=resp.drag_delta().x*0.012;
            self.pitch=(self.pitch+resp.drag_delta().y*0.012).clamp(-1.5,1.5);
        }
        let joint=self.test_bone.or_else(||self.head());
        if let Some(o)=&mut self.preview{
            o.rot=[self.angle,self.pitch,0.];
            o.stretch[2]=self.depth;
            o.roundness=self.roundness;
            o.profile_strength=Some(self.strength);
            o.depth_zones=self.zones;
            o.joints.fill([0.;3]);
            o.folded=self.folded;
            use crate::solid::pieces;
            for (i,j) in self.trial.iter().enumerate().filter(|v|*v.1!=[0.;3]){o.set_joint(i,*j);}
            let test=[self.test_turn,self.test_nod,self.test_bend];
            // The wings of a bird are on its arms: the other sliders hold them already.
            if let Some(h)=joint.filter(|h|test!=[0.;3]||!pieces::WINGS.contains(h)&&self.trial.get(*h).is_none_or(|j|*j==[0.;3])){o.set_joint(h,test);}
            o.brush=self.brush;
            o.model_name=self.name.trim().to_owned();
            let cam=obj3d::Camera::default();
            // Same pen on screen whatever the size of the model.
            let mut shown=o.clone();
            if let Some(l)=&o.link{shown.width=o.width*o.size/l.scale*0.34;}
            // The jaw is painted as it was drawn.
            let sound=if painting&&shown.mouth.as_ref().is_some_and(|m|m.jaw){0}else{self.sound};
            if shown.mouth.is_some()||sound>0{crate::mouth::say(&mut shown,sound);}
            if painting&&shown.link.is_none()&&shown.mouth.as_ref().is_some_and(|m|m.jaw){shown.face.mouth_open=shown.mouth.as_ref().map_or(0.,|m|m.still());}
            // Lines and colours apart: only the colours change while painting.
            shown.paint.clear();
            let mut lines=if self.wire{crate::ink::render_view(&shown,&cam,true)}else{obj3d::strokes(std::slice::from_ref(&shown),&cam).to_vec()};
            let bones=if self.bones{shown.skeleton_lines(&cam)}else{vec![]};
            // The same pen, closer.
            let thin=eye.zoom.powf(-0.8);
            let width=shown.width*thin;
            // Room for the buttons at the bottom.
            if let Some(fit)=fit_in(Rect::from_min_max(r.min+Vec2::splat(30.),r.max-Vec2::new(30.,62.)),&lines){
                let (off,s)=eye.seen(r,fit);
                for l in lines.iter_mut().filter(|l|l.width>0.&&l.color==shown.color){l.width*=thin;}
                if painting||!self.paint.is_empty(){
                    if let Some(view)=crate::paint::view(&shown,&cam){
                        if painting{self.brush_input(ui,&resp,&view,&|p|{let q=(p-off)/s;[q.x,q.y]},s);}
                        draw_fit(&ui.painter_at(r),off,s,&view.render_at(&crate::mouth::colours(&shown,&self.paint),320.,eye.zoom));
                    }
                }
                let painter=ui.painter_at(r);
                draw_fit(&painter,off,s,&lines);
                let blue=[79,142,201,255];
                draw_fit(&painter,off,s,&bones.iter().map(|l|Stroke{pts:l.to_vec(),color:blue,width:width*0.9})
                    .chain(bones.iter().map(|l|Stroke{pts:vec![l[1]],color:blue,width:(width*3.2).min(crate::solid::dist(l[0],l[1])*0.55).max(width*1.3)})).collect::<Vec<_>>());
                self.brush_ring(ui,&resp);
            }
            if let Some(o)=&mut self.preview{if o.paint!=self.paint{o.paint=self.paint.clone();}}
        }
        resp.on_hover_cursor(if painting{egui::CursorIcon::Crosshair}else{egui::CursorIcon::Grab});
    }
}

/// Where a sketch goes on the page of the workshop (middle and scale): where it was drawn,
/// or else in the middle, as large as the page allows with its skeleton.
fn page_of(o:&Object3D)->[f32;3]{
    let mut b=crate::sketch::bounds(&o.ink);
    let hooks:Vec<[f32;2]>=o.side.iter().flat_map(|s|s.pieces.iter().map(|p|p.hook)).collect();
    let bones:&[[f32;2]]=if o.anatomy.active(){&o.anatomy.points}else{&[]};
    for p in bones.iter().chain(&hooks).filter(|p|p.iter().all(|v|v.is_finite())){b=[b[0].min(p[0]),b[1].min(p[1]),b[2].max(p[0]),b[3].max(p[1])];}
    if let Some([x,y,k])=o.sheet.filter(|s|s.iter().all(|v|v.is_finite())&&s[2]>0.){
        // The narrowest window shows this much of the page.
        if x+b[0]*k> -60.&&x+b[2]*k<360.&&y-b[3]*k> -4.&&y-b[1]*k<324.{return [x,y,k]}
    }
    let k=(270./(b[2]-b[0]).max(0.01)).min(290./(b[3]-b[1]).max(0.01));
    [150.-(b[0]+b[2])*0.5*k,160.+(b[1]+b[3])*0.5*k,k]
}

/// Closest line to a point, or else the smallest closed one around it.
fn closest(lines:&crate::sketch::Lines,hidden:&dyn Fn(usize)->bool,p:[f32;2],reach:f32)->Option<usize>{
    use crate::solid::{bbox,contains,dist};
    let away=|l:&Vec<[f32;2]>|l.windows(2).map(|w|{
        let d=[w[1][0]-w[0][0],w[1][1]-w[0][1]];
        let f=(((p[0]-w[0][0])*d[0]+(p[1]-w[0][1])*d[1])/(d[0]*d[0]+d[1]*d[1]).max(1e-6)).clamp(0.,1.);
        dist(p,[w[0][0]+d[0]*f,w[0][1]+d[1]*f])
    }).fold(f32::MAX,f32::min);
    let near=lines.iter().enumerate().filter(|(i,_)|!hidden(*i)).map(|(i,l)|(i,away(l))).min_by(|a,b|a.1.total_cmp(&b.1)).filter(|v|v.1<reach);
    near.map(|v|v.0).or_else(||{
        let area=|l:&Vec<[f32;2]>|{let b=bbox(l);(b[2]-b[0])*(b[3]-b[1])};
        lines.iter().enumerate().filter(|(i,l)|l.len()>3&&!hidden(*i)&&contains(l,p))
            .min_by(|a,b|area(a.1).total_cmp(&area(b.1))).map(|v|v.0)
    })
}

/// Corners and sides of a selection frame.
fn frame_handles(b:[f32;4])->Vec<([i8;2],[f32;2])>{
    let mut v=vec![];
    for y in -1..=1i8{for x in -1..=1i8{
        if x==0&&y==0{continue}
        let at=|k:i8,lo:f32,hi:f32|(lo+hi)*0.5+(hi-lo)*0.5*k as f32;
        v.push(([x,y],[at(x,b[0],b[2]),at(y,b[1],b[3])]));
    }}
    v
}

fn reload_library()->String{
    let (n,errors)=crate::library::reload();
    if errors.is_empty(){format!("Bibliothèque rechargée : {n} modèles lus.")}
    else{format!("Bibliothèque rechargée : {n} modèles lus, {} illisible(s) : {}",errors.len(),errors.join(" ; "))}
}
fn open_library_folder(){
    let d=crate::library::dir();
    let _=std::fs::create_dir_all(&d);
    export::open_folder(&d);
}

/// The object library inside the workshop: choosing a card opens it as drawings.
fn gallery(ui:&mut Ui,pad:&mut SketchPad){
    // Tells if it was chosen, and if its bin was.
    let card=|ui:&mut Ui,name:&str,strokes:&[Stroke],bin:bool|->(bool,bool){
        ui.allocate_ui(Vec2::new(150.,136.),|ui|ui.vertical(|ui|{
            let (rect,resp)=ui.allocate_exact_size(Vec2::new(150.,112.),Sense::click());
            let p=ui.painter_at(rect);
            p.rect_filled(rect,8.,if resp.hovered(){ACCENT_SOFT}else{Color32::WHITE});
            p.rect_stroke(rect,8.,egui::Stroke::new(1.,if resp.hovered(){ACCENT}else{Color32::from_gray(205)}),StrokeKind::Inside);
            if strokes.is_empty(){p.text(rect.center(),Align2::CENTER_CENTER,"✏",egui::FontId::proportional(30.),TEXT_SOFT);}
            paint_fit(&p,rect.shrink(12.),strokes);
            let thrown=bin&&ui.horizontal(|ui|{
                ui.spacing_mut().item_spacing.x=6.;
                let thrown=removal::bin(ui,name);
                ui.add(egui::Label::new(name).truncate());
                thrown
            }).inner;
            if !bin{ui.label(name);}
            (resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked(),thrown)
        }).inner).inner
    };
    let sketch=|lines:&crate::sketch::Lines|lines.iter().map(|l|Stroke{pts:l.clone(),color:[45,45,55,255],width:2.4}).collect::<Vec<_>>();
    ScrollArea::vertical().id_salt("gallery").auto_shrink(false).show(ui,|ui|{
        ui.spacing_mut().item_spacing=Vec2::new(12.,8.);
        let cam=obj3d::Camera::default();
        let small=|t:&'static Template|{
            let mut o=Object3D::new(t,[CANVAS_W*0.5,CANVAS_H*0.5],[45,45,55,255]);
            o.size*=0.6;
            obj3d::strokes(std::slice::from_ref(&o),&cam)
        };
        let own=crate::library::own();
        let mut mine=None;
        let mut sample:Option<(usize,&str)>=None;
        ui.heading("Mes objets");
        if own.is_empty(){ui.label(RichText::new("Rien pour l’instant : partez d’une feuille blanche ou d’un modèle d’exemple.").color(TEXT_SOFT));}
        pad.removal.line(ui);
        ui.with_layout(Layout::left_to_right(Align::TOP).with_main_wrap(true),|ui|for t in &own{
            let (open,bin)=card(ui,t.name,&small(t),true);
            if open{mine=Some(*t);}
            if bin{pad.removal.ask=Some(*t);}
        });
        ui.add_space(10.);
        ui.heading("Nouvel objet");
        ui.label(RichText::new("Dessinez d’abord la face, ou d’abord le profil quand les deux flancs sont pareils. L’autre vue est facultative.").color(TEXT_SOFT));
        ui.horizontal_wrapped(|ui|{
            for (name,side) in [("Feuille blanche : face",false),("Feuille blanche : profil",true)]{
                if card(ui,name,&[],false).0{pad.start(Default::default(),0,side);}
            }
        });
        ui.add_space(10.);
        ui.heading("Modèles d’exemple");
        ui.label(RichText::new("Choisissez-en un et donnez-lui un nom : il devient un de vos objets. L’exemple reste intact.").color(TEXT_SOFT));
        let sheets=sheets();
        ui.horizontal_wrapped(|ui|for name in ["Chat","Oiseau","Automate"]{
            let Some(k)=sheets.iter().position(|s|s.0==name) else{continue};
            let mut lines=sheets[k].1[0].clone();
            // Its mouth is not a line of the drawing.
            if name=="Chat"{lines.push(crate::anatomy::cat().2);}
            if card(ui,name,&sketch(&lines),false).0{sample=Some((k,name));}
        });
        if let Some(t)=mine{
            pad.open(&Object3D::new(t,[CANVAS_W*0.5,CANVAS_H*0.5],[40,43,56,255]),None);
            // Saved from a case, it goes by the name of its card.
            if pad.name.is_empty(){pad.name=t.name.into();}
            pad.find_images(ui.ctx());
        }
        if let Some((sheet,name))=sample{pad.naming=Some(Naming{sheet,name:crate::library::free_name(name),fresh:true});}
    });
    name_window(ui.ctx(),pad);
    pad.removal.window(ui.ctx());
}

/// The name being given to an object taken from a sample sheet.
struct Naming{sheet:usize,name:String,fresh:bool}
/// Drawings to start from: name, views, skeleton, and whether the first view is the profile.
/// Only some of them are shown; the others serve the checks.
fn sheets()->Vec<(&'static str,[crate::sketch::Lines;2],usize,bool)>{
    vec![
        ("Chat",crate::anatomy::cat().0,2,true),
        ("Oiseau",[parts::bird().0,vec![]],3,true),
        ("Chouette",crate::sketch::owl(),3,false),
        ("Automate",[crate::anatomy::lantern(),vec![]],1,false),
        ("Robot",[crate::ink::robot(),vec![]],0,false),
    ]
}
fn name_window(ctx:&egui::Context,pad:&mut SketchPad){
    let Some(mut n)=pad.naming.take() else{return};
    let (mut go,mut stop)=(false,false);
    let shown=egui::Modal::new(egui::Id::unique("object_name")).show(ctx,|ui|{
        ui.set_width(320.);
        ui.heading("Donnez un nom à votre objet");
        ui.add_space(6.);
        let edit=ui.add(egui::TextEdit::singleline(&mut n.name).char_limit(48).desired_width(300.));
        if std::mem::take(&mut n.fresh){
            edit.request_focus();
            // The suggested name is selected: typing replaces it.
            let mut state=egui::TextEdit::load_state(ctx,edit.id).unwrap_or_default();
            state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0),egui::text::CCursor::new(n.name.chars().count()))));
            state.store(ctx,edit.id);
        }
        let taken=crate::library::reference_exists(&n.name);
        let good=!taken&&!n.name.trim().is_empty();
        if taken{ui.colored_label(Color32::from_rgb(162,55,29),"Un de vos objets porte déjà ce nom.");}
        ui.add_space(6.);
        ui.horizontal(|ui|{
            go=ui.add_enabled(good,egui::Button::new(RichText::new("Créer l’objet").strong().color(Color32::WHITE)).fill(ACCENT)).clicked();
            stop=ui.button("Annuler").clicked();
        });
        go|=good&&ui.input(|i|i.key_pressed(Key::Enter));
    });
    if go{pad.create(n.sheet,&n.name);}
    else if !stop&&!shown.should_close(){pad.naming=Some(n);}
}

impl App {
    /// A few objects in memory only, as if the person had made them (used by the checks).
    pub fn pretend_objects(&mut self,ask:bool){
        let list=[("chat","Minou"),("oiseau","Le grand oiseau du jardin"),("voiture","Auto")].into_iter().enumerate().filter_map(|(i,(id,name))|{
            let o=Object3D::new(obj3d::find(id)?,[480.,270.],[0,0,0,255]);
            crate::library::bake(&o,&format!("essai-{i}"),name)
        }).collect();
        obj3d::set_loaded(list);
        if ask{
            let t=crate::library::own().first().copied();
            if let Some(p)=&mut self.pad{p.removal.ask=t;}else{self.removal.ask=t;}
        }
    }
    /// Shows the object library next to the drawing (used by the checks).
    pub fn show_objects(&mut self){self.tool=Tool::Object;}
    /// Opens the workshop on its library, or directly on a model (used by the checks).
    pub fn open_workshop(&mut self,id:Option<&str>,tab:usize,joints:bool,paint:bool){
        let mut pad=SketchPad::blank();
        pad.tab=GALLERY;
        let sheet=match id{
            // An empty page with its skeleton, then the same with each leg drawn once.
            Some("animal")=>Some(("",[vec![],vec![]],2,true)),
            Some("gueule")=>Some(("",[crate::mouth::croc(),vec![]],2,true)),
            Some("humain")=>Some(("",[vec![],vec![]],1,false)),
            Some("humain-profil")=>Some(("",[vec![],vec![]],1,true)),
            Some("insecte")=>Some(("",[vec![],vec![]],4,true)),
            Some("fourmi")=>Some(("",[crate::anatomy::ant(),vec![]],4,true)),
            Some("animal-dessin")=>{let l=crate::anatomy::quadruped();Some(("",[[0,1,2,4,6,7].map(|i|l[i].clone()).to_vec(),vec![]],2,true))}
            _=>id.and_then(|n|sheets().into_iter().find(|s|s.0.to_lowercase()==n.to_lowercase())),
        };
        let known=id.and_then(|n|sheets().iter().position(|s|s.0.to_lowercase()==n.to_lowercase()));
        let model=id.and_then(obj3d::find);
        if model.is_some()||sheet.is_some(){
            if let Some(t)=model{pad.open(&Object3D::new(t,[480.,270.],[40,43,56,255]),None);}
            else if let Some((name,views,kind,side))=sheet{if let Some(k)=known{pad.start_sheet(k);}else{pad.start(views,kind,side);}pad.name=name.into();pad.tool=MODIFY;}
            if tab==2{pad.generate();}else if tab==MOUTH{pad.add_mouth(pad.no_jaw().is_none());}else{pad.tab=tab;}
            pad.picked=(tab<2&&!joints).then_some(0);
            if pad.views[0].is_empty(){pad.picked=None;pad.tool=if paint{PAINT}else{0};}
            else if paint{pad.try_brushes();}
            if joints{pad.tool=2;pad.test_bone=Some(2);pad.test_bend=0.6;}
        }
        // A skeleton made by hand: the main bone, then a neck and a leg pulled from it.
        if id==Some("squelette"){pad.show_own();pad.tab=0;}
        // The robot with a hand that has fingers.
        if id==Some("doigts"){pad.show_hand();if tab==2{pad.generate();}else{pad.tab=0;}}
        self.pad=Some(pad);
    }
    /// Looks closer at the workshop, at one place of the view (used by the checks).
    pub fn look_closer(&mut self,zoom:f32,x:f32,y:f32){
        if let Some(p)=&mut self.pad{p.eyes.at=[eyes::Eye{zoom,shift:Vec2::new(x,y)};5];}
    }
    /// Puts a picture under the drawing, takes a pattern from its middle and lays it on the
    /// largest shape (used by the checks).
    pub fn show_reference(&mut self,ctx:&egui::Context,file:PathBuf){
        let Some(pad)=&mut self.pad else{return};
        let tab=std::mem::take(&mut pad.tab);
        pad.read_image(ctx,file);
        for _ in 0..200{
            std::thread::sleep(std::time::Duration::from_millis(20));
            pad.receive_image(ctx);
            if !pad.waiting(){break}
        }
        if let Err(e)=pad.take_texture([110.,120.],[190.,190.]){pad.message=e;}
        else{for k in [0u32,3,4]{pad.paint.fill(crate::paint::LINE+k,None,Some(pad.paint.textures[0].mean()),Some(0));}}
        pad.tab=tab;
        if tab==2{pad.generate();}
    }
    fn sketch_dialog(&mut self,ui:&mut Ui) {
        let ctx=ui.ctx().clone();
        let mut pad=self.pad.take().unwrap();
        let mut close=false;
        let mut apply=false;
        let naming=pad.naming.is_some();
        egui::Panel::top("atelier_top").frame(egui::Frame::new().fill(Color32::WHITE).inner_margin(10)).show(ui,|ui|{
            ui.horizontal_wrapped(|ui|{
                ui.heading("Atelier d’objets");
                ui.separator();
                if ui.selectable_label(pad.tab==GALLERY,"Bibliothèque").clicked(){pad.tab=GALLERY;pad.preview=None;pad.picked=None;pad.message.clear();}
                let titles=match (pad.sideways(),pad.link.is_some()){
                    (true,true)=>["1   Profil","2   Face"],(false,true)=>["1   Face","2   Profil"],
                    (true,false)=>["1   Profil","2   Face facultative"],(false,false)=>["1   Face","2   Profil facultatif"],
                };
                for (i,title) in titles.iter().enumerate(){
                    if ui.selectable_label(pad.tab==i,*title).clicked(){if pad.tool!=PAINT{pad.tool=if pad.link.is_some(){MODIFY}else{0};}pad.tab=i;pad.preview=None;pad.picked=None;pad.message.clear();}
                }
                parts::tabs(ui,&mut pad);
                if pad.tab!=GALLERY{mouth_ui::tab(ui,&mut pad);}
                if pad.tab<2||pad.tab==APART||pad.tab==MOUTH{
                    if ui.add(egui::Button::new(RichText::new("Calculer la 3D").strong().color(Color32::WHITE)).fill(ACCENT)).clicked(){pad.generate();}
                }else if pad.tab==2{ui.strong(format!("{}   Volume",3+pad.pieces().len()));}
                ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                    close=ui.button("Fermer").clicked();
                    if ui.button(if pad.fullscreen{"Quitter le plein écran"}else{"Plein écran"}).clicked()
                        ||ctx.input(|i|i.key_pressed(Key::F11)||(pad.fullscreen&&!naming&&i.key_pressed(Key::Escape))){
                        pad.fullscreen=!pad.fullscreen;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(pad.fullscreen));
                    }
                });
            });
        });
        egui::Panel::left("atelier_tools").exact_size(220.).frame(egui::Frame::new().fill(PANEL_BG).inner_margin(14)).show(ui,|ui|{
            ScrollArea::vertical().show(ui,|ui|{
                if pad.tab==GALLERY{
                    ui.heading("Bibliothèque");
                    ui.label("Ouvrez un de vos objets, ou créez-en un depuis une feuille blanche ou un modèle d’exemple.");
                    ui.add_space(8.);
                    ui.label("Vos objets apparaissent ensuite dans la bibliothèque, à côté du dessin.");
                    ui.separator();
                    if ui.button("📂 Dossier des modèles").clicked(){open_library_folder();}
                    if ui.button("🔄 Recharger").clicked(){pad.message=reload_library();}
                    if !pad.message.is_empty(){ui.small(&pad.message);}
                }else if pad.tab==APART{
                    parts::part_panel(ui,&mut pad);
                }else if pad.tab==MOUTH{
                    mouth_ui::mouth_panel(ui,&mut pad);
                }else if pad.tab<2{
                    if pad.tool==2 && !pad.anatomy.active() && pad.link.is_none(){pad.tool=0;}
                    save_box(ui,&mut pad);
                    ui.separator();
                    if pad.link.is_none(){
                        ui.strong("Dessin principal");
                        ui.horizontal(|ui|for (on,name,help) in [(false,"Face","Le modèle est vu de face ; un profil peut préciser son épaisseur"),
                            (true,"Profil","Le modèle est vu de côté et ses deux flancs sont pareils ; une face peut préciser sa largeur")]{
                            if ui.selectable_label(pad.side.is_some()==on,name).on_hover_text(help).clicked(){pad.set_side(on);}
                        });
                    }
                    if let Some(t)=pad.model(){
                        ui.strong(t.name);
                        if t.bones.len()>1{
                            ui.checkbox(&mut pad.bones,"Voir le squelette");
                            if ui.selectable_label(pad.tool==2,"Ajuster les articulations").clicked(){
                                pad.tool=if pad.tool==2{MODIFY}else{2};pad.picked=None;
                            }
                            if pad.tool==2{
                                ui.small("Glissez les points bleus : chaque membre pliera à cet endroit. Le point orange est la base de la tête.");
                                ui.checkbox(&mut pad.symmetric,"Symétrie gauche / droite");
                                let moved=pad.link.as_ref().is_some_and(|l|l.offsets.iter().any(|d|*d!=[0.;3]));
                                if ui.add_enabled(moved,egui::Button::new("Squelette d’origine")).clicked(){
                                    pad.checkpoint();
                                    if let Some(l)=&mut pad.link{l.offsets.clear();}
                                }
                            }
                        }
                        ui.add_space(4.);
                    }else if pad.tab==0{
                        skeleton_ui::panel(ui,&mut pad);
                    }
                    parts::parts_box(ui,&mut pad);
                    if pad.tab==APART{return}
                    ui.strong("Outils");
                    ui.horizontal(|ui|{
                        ui.selectable_value(&mut pad.tool,MODIFY,"Modifier").on_hover_text("Choisir une forme, la déplacer, changer sa taille");
                        ui.selectable_value(&mut pad.tool,PUSH,"Pousser").on_hover_text("Déformer un contour en le tirant");
                    });
                    ui.horizontal(|ui|{
                        ui.selectable_value(&mut pad.tool,0,"Contour").on_hover_text("Dessiner une nouvelle forme");
                        ui.selectable_value(&mut pad.tool,1,"Tube").on_hover_text("Dessiner un membre rond d’un seul trait");
                    });
                    if pad.tool==PUSH{ui.add(egui::Slider::new(&mut pad.push_radius,6.0..=80.).text("Rayon"));}
                    if (MODIFY..PAINT).contains(&pad.tool){
                        if pad.link.is_some(){
                            ui.checkbox(&mut pad.symmetric,"Symétrie gauche / droite");
                            if pad.tool==MODIFY{ui.checkbox(&mut pad.together,"Avec les parties attachées");}
                        }
                        if let (0,Some(i),Some(side))=(pad.tab,pad.picked,&pad.side){
                            use crate::solid::profile::{AUTO,BOTH,DETAIL,FOLD,MIDDLE};
                            let mut place=side.place(i);
                            let winged=side.pieces.iter().any(|p|p.kind==crate::solid::pieces::WING);
                            ui.label("Cette forme est :");
                            for (k,name,help) in [(AUTO,"Automatique","Croquade devine sa place"),(MIDDLE,"Au milieu","Corps, tête, queue : une seule fois"),
                                (BOTH,"Des deux côtés","Patte, oreille, aile : une fois sur chaque flanc"),(DETAIL,"Un détail","Œil, tache, couture : dessiné sur chaque flanc"),
                                (FOLD,"L’aile repliée","Montrée quand l’animal est posé, à la place de l’aile ouverte")]{
                                if k==FOLD&&!winged{continue}
                                ui.radio_value(&mut place,k,name).on_hover_text(help);
                            }
                            if place!=side.place(i){
                                pad.checkpoint();
                                // The strokes of a same outline go together.
                                let lines=pad.views[0].clone();
                                if let Some(s)=&mut pad.side{for k in crate::solid::profile::mates(&lines,s,i){s.set(k,place);}}
                            }
                        }
                        let delete=ui.add_enabled(pad.picked.is_some(),egui::Button::new("🗑 Supprimer la forme")).clicked();
                        if delete||(pad.grab.is_none()&&ctx.input(|i|i.key_pressed(Key::Delete)||i.key_pressed(Key::Backspace))){pad.remove_picked();}
                    }
                    if pad.tool==1{
                        ui.add(egui::Slider::new(&mut pad.tube_radius,3.0..=20.).text("Rayon"));
                        ui.small("Un trait forme un membre rond. Reliez-le au corps.");
                    }
                    if pad.tool<PAINT&&pad.tool!=HOOK&&(pad.link.is_none()||pad.tool!=2){ui.label(if pad.tool==MODIFY{"Cliquez sur une forme, puis glissez-la ou tirez les carrés orange."}else if pad.tool==PUSH{"Tirez un contour pour le déformer autour du pointeur."}
                        else if pad.link.is_some(){"Un nouveau contour fermé ajoute un volume. Tracé à l’intérieur d’une forme, il devient un détail."}
                        else if pad.side.is_some(){if pad.tab==0{"Dessinez le modèle de côté, nez vers la droite. Chaque patte, oreille ou œil se retrouve sur l’autre flanc. Fermez les contours et séparez les membres."}
                            else{"Dessinez le modèle vu de face : ses largeurs remplacent celles qui sont calculées. Les deux vues sont alignées selon leur hauteur."}}
                        else if pad.tab==0{"Dessinez la silhouette et ses détails. Fermez les contours et séparez les membres."}else{"Dessinez le contour de côté, nez vers la droite. Les deux vues sont alignées selon leur hauteur."});}
                    ui.add_space(8.);
                    ui.separator();
                    refs::panel(ui,&mut pad);
                    ui.separator();
                    paint_panel(ui,&mut pad);
                    ui.add_space(8.);
                    ui.checkbox(&mut pad.guide,if pad.tab==0||pad.link.is_some(){"Lignes de repère"}else if pad.side.is_some(){"Voir le profil en bleu"}else{"Voir la face en bleu"});
                    ui.separator();
                    history(ui,&mut pad);
                    if ui.button("Effacer cette vue").clicked(){
                        pad.checkpoint();pad.picked=None;
                        pad.views[pad.tab].clear();
                        if pad.tab==0{pad.paint.wash();pad.mouth=None;if let Some(s)=&mut pad.side{s.places.clear();}}
                        if pad.tab==0&&pad.link.is_some(){pad.views[1].clear();pad.link=None;pad.base=None;}
                        // Without its second drawing, a model gets its own depth back.
                        if let Some(l)=&mut pad.link{for p in &mut l.pieces{p.lines[1]=None;}}
                    }
                    if ui.button("Reprendre le dessin actuel").clicked(){
                        if let Some(d)=self.target(){
                            let mut lines:crate::sketch::Lines=d.strokes.iter().map(|s|s.pts.clone()).collect();
                            let [l,t,r,b]=crate::sketch::bounds(&lines);
                            let scale=(280./(r-l).max(1.)).min(300./(b-t).max(1.));
                            for p in lines.iter_mut().flatten(){*p=[150.+(p[0]-(l+r)*0.5)*scale,160.+(p[1]-(t+b)*0.5)*scale];}
                            pad.checkpoint();pad.picked=None;
                            if pad.link.take().is_some(){pad.base=None;pad.views=Default::default();}
                            if pad.tab==0||pad.link.is_none()&&pad.views[0].is_empty(){pad.paint.wash();}
                            if pad.tab==0{pad.mouth=None;}
                            if let (0,Some(s))=(pad.tab,&mut pad.side){s.places.clear();}
                            pad.views[pad.tab]=lines;
                        }
                    }
                    ui.add_space(18.);
                    if ui.add_sized([184.,36.],egui::Button::new(RichText::new("Calculer la 3D").strong().color(Color32::WHITE)).fill(ACCENT)).clicked(){pad.generate();}
                }else{
                    ui.heading("Volume");
                    save_box(ui,&mut pad);
                    ui.separator();
                    paint_panel(ui,&mut pad);
                    history(ui,&mut pad);
                    if pad.tab!=2{return}
                    ui.separator();
                    ui.checkbox(&mut pad.wire,"Voir le maillage");
                    parts::try_parts(ui,&mut pad);
                    digits::try_hands(ui,&mut pad);
                    mouth_ui::try_mouth(ui,&mut pad);
                    let bones=pad.preview.as_ref().map_or(vec![],|o|o.joint_names());
                    if !bones.is_empty()&&(pad.side.is_none()||pad.anatomy.active()){
                        ui.checkbox(&mut pad.bones,"Voir le squelette");
                        ui.collapsing("Tester les articulations",|ui|{
                            ui.spacing_mut().slider_width=88.;
                            let now=pad.test_bone.or_else(||pad.head()).filter(|n|bones.iter().any(|b|b.0==*n)).unwrap_or(bones[0].0);
                            let mut chosen=now;
                            let shown=bones.iter().find(|b|b.0==now).map_or("",|b|&b.1);
                            egui::ComboBox::from_id_salt("test_bone").width(170.).selected_text(shown).show_ui(ui,|ui|{
                                for (i,name) in &bones{ui.selectable_value(&mut chosen,*i,name);}
                            });
                            if chosen!=now||pad.test_bone.is_some_and(|b|b!=now){pad.test_bone=Some(chosen);pad.test_turn=0.;pad.test_nod=0.;pad.test_bend=0.;}
                            angle_slider(ui,&mut pad.test_bend,"Plier");
                            angle_slider(ui,&mut pad.test_turn,"Tourner");
                            angle_slider(ui,&mut pad.test_nod,"Incliner");
                            if ui.button("Remettre droit").clicked(){pad.test_turn=0.;pad.test_nod=0.;pad.test_bend=0.;}
                            ui.small("Essai uniquement, sans modifier la pose enregistrée.");
                        });
                    }
                    ui.strong("Brosse de rendu");
                    ui.horizontal_wrapped(|ui|brush_picker(ui,&mut pad.brush));
                    ui.separator();
                    if pad.tool!=PAINT{ui.label("Glissez sur le personnage pour le tourner ou l’incliner.");}
                    ui.horizontal_wrapped(|ui|{
                        let quarter=std::f32::consts::FRAC_PI_2;
                        for (title,a) in if pad.sideways(){[("Profil",0.),("¾",0.76),("Face",quarter),("Arrière",-quarter)]}
                            else{[("Face",0.),("¾",-0.76),("Profil",-quarter),("Dos",std::f32::consts::PI)]}{
                            if ui.selectable_label((pad.angle-a).abs()<0.01,title).clicked(){pad.angle=a;pad.pitch=0.;}
                        }
                        if ui.selectable_label(pad.pitch==-1.5,"Dessus").clicked(){pad.angle=0.;pad.pitch=-1.5;}
                    });
                    ui.separator();
                    ui.spacing_mut().slider_width=115.;
                    if !pad.views[1].is_empty(){let side=pad.sideways();profile_control(ui,&mut pad.strength,side);}
                    ui.label("Profondeur générale");
                    ui.add(egui::Slider::new(&mut pad.depth,0.45..=1.8));
                    if pad.link.is_none(){
                        ui.label("Galbe");
                        ui.add(egui::Slider::new(&mut pad.roundness,0.0..=1.));
                    }
                    ui.separator();
                    ui.strong("Profondeur par zone");
                    for (j,name) in ["Haut","Milieu","Bas"].iter().enumerate(){
                        ui.label(*name);
                        ui.add(egui::Slider::new(&mut pad.zones[j],-0.65..=1.));
                    }
                    if ui.button("Réinitialiser le volume").clicked(){pad.strength=1.;pad.depth=1.;pad.zones=[0.;3];pad.roundness=0.65;}
                    ui.add_space(12.);
                    if pad.editing.is_some(){
                        ui.checkbox(&mut self.edit_all,"Dans toutes ses images").on_hover_text("Le modèle change dans tout le film, sans perdre ses poses");
                    }
                    apply=ui.add_sized([184.,36.],egui::Button::new(RichText::new(if pad.editing.is_some(){"Appliquer"}else{"Ajouter au dessin"}).color(Color32::WHITE)).fill(ACCENT)).clicked();
                }
            });
        });
        let gap=if pad.tab==GALLERY{18}else{0};
        egui::CentralPanel::default().frame(egui::Frame::new().fill(Color32::WHITE).inner_margin(gap)).show(ui,|ui|{
            if pad.tab==GALLERY{gallery(ui,&mut pad);}else if pad.tab==MOUTH{pad.draw_mouth_sheet(ui);}else{
                let r=ui.available_rect_before_wrap();
                let which=if pad.tab==APART{eyes::PART}else if pad.tab==2{eyes::VOLUME}else{pad.tab};
                if pad.tab==APART{pad.draw_part(ui);}else if pad.tab==2{pad.show_volume(ui);}else{pad.draw(ui);}
                pad.eye_bar(ui,r,which);
            }
        });
        if !close&&!apply{self.pad=Some(pad);return}
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(pad.original_fullscreen));
        if !apply{return}
        if let Some(mut o)=pad.preview{
            o.joints.fill([0.;3]);
            if o.mouth.is_some(){crate::mouth::say(&mut o,0);}
            if let Some(i)=pad.editing{
                self.push_undo();
                if let Some(old)=self.target_mut().and_then(|d|d.objects.get_mut(i)){
                    if old.template!=o.template||old.link.is_some()&&o.link.is_none(){
                        // Redrawn from scratch: only its place on the sheet is kept.
                        o.pos=old.pos;o.depth=old.depth;o.grounded=old.grounded;o.rot=old.rot;o.color=old.color;o.width=old.width;o.uid=old.uid;
                        *old=o.clone();
                        if self.edit_all{crate::motion::wear_everywhere(&mut self.project,&o);}
                        crate::stage::settle_all(&mut self.project,o.uid);
                        return
                    }
                    if old.ink.is_empty(){old.marks.clear();}
                                        if !old.anatomy.alike(&o.anatomy)||old.sideways()!=o.sideways(){old.joints.fill([0.;3]);}
                    old.model_name=o.model_name;old.brush=o.brush;
                    crate::solid::pieces::tidy(&mut old.joints,o.anatomy.kind==3,old.side.as_ref(),o.side.as_ref());
                    old.side=o.side;old.folded=o.folded;
                    old.anatomy=o.anatomy;
                    old.link=o.link;old.paint=o.paint;old.mouth=o.mouth;
                    old.ink=o.ink;old.sheet=o.sheet;old.profile=o.profile;old.depth_zones=o.depth_zones;
                    old.profile_strength=o.profile_strength;old.roundness=o.roundness;old.stretch[2]=o.stretch[2];old.shape=o.shape;
                    let new=old.clone();
                    if self.edit_all{crate::motion::wear_everywhere(&mut self.project,&new);}
                    crate::stage::settle_all(&mut self.project,new.uid);
                }
            }else if let Some(t)=o.template(){
                self.insert_object(t);
                let cam=self.panel().camera;
                if let Some(i)=self.sel_obj_index(){
                    if let Some(d)=self.target_mut(){
                        o.pos=d.objects[i].pos;
                        o.color=d.objects[i].color;
                        o.uid=d.objects[i].uid;
                        o.grounded=true;
                        crate::stage::settle(&mut o,&cam);
                        d.objects[i]=o;
                    }
                }
            }
        }
    }
}

/// Undo and redo, by button or keyboard.
fn history(ui:&mut Ui,pad:&mut SketchPad){
    let key=|k:Key,shift:bool|ui.ctx().input(|i|i.modifiers.command&&i.key_pressed(k)&&i.modifiers.shift==shift);
    let (back,again)=(key(Key::Z,false),key(Key::Y,false)||key(Key::Z,true));
    ui.horizontal(|ui|{
        if ui.add_enabled(!pad.undo.is_empty(),egui::Button::new("Annuler")).clicked()||back{pad.undo_step(false);}
        if ui.add_enabled(!pad.redo.is_empty(),egui::Button::new("Rétablir")).clicked()||again{pad.undo_step(true);}
    });
}

/// Name of the model, and what became of it.
fn save_box(ui:&mut Ui,pad:&mut SketchPad){
    ui.add(egui::TextEdit::singleline(&mut pad.name).hint_text("Nom de l’objet").char_limit(48).desired_width(180.));
    let known=crate::library::reference_exists(&pad.name);
    if ui.add_enabled(!pad.name.trim().is_empty(),egui::Button::new(if known{"Mettre à jour l’objet"}else{"Enregistrer l’objet"}))
        .on_hover_text(if known{"Remplace votre objet de ce nom, couleurs et images de référence comprises. Pour garder les deux, changez le nom."}
            else{"Ajoute l’objet à votre bibliothèque avec ses couleurs, sans la pose"}).clicked(){pad.save();}
    if !pad.message.is_empty(){ui.colored_label(if pad.message.starts_with('«'){Color32::from_rgb(40,120,60)}else{Color32::from_rgb(162,55,29)},&pad.message);}
}

/// The brushes of the workshop, with their size and colour.
fn paint_panel(ui:&mut Ui,pad:&mut SketchPad){
    use crate::paint::{BRUSHES,ERASE,FILL};
    let volume=pad.tab==2;
    let rest=if pad.link.is_some()||volume{MODIFY}else{0};
    ui.strong("Peinture");
    if volume&&ui.selectable_label(pad.tool!=PAINT,"Tourner le modèle").clicked(){pad.tool=rest;}
    egui::Grid::new("paint_tools").spacing([6.,6.]).show(ui,|ui|{
        let tools=BRUSHES.iter().copied().chain([("Remplir","Colorie toute une forme d’un clic"),("Gomme","Efface les coups de pinceau")]);
        for (i,(name,help)) in tools.enumerate(){
            let i=i as u8;
            let (rect,resp)=ui.allocate_exact_size(Vec2::new(88.,46.),Sense::click());
            let on=pad.tool==PAINT&&pad.pen==i;
            let p=ui.painter_at(rect);
            p.rect_filled(rect,6.,if on{ACCENT_SOFT}else{Color32::WHITE});
            p.rect_stroke(rect,6.,egui::Stroke::new(if on{2.}else{1.},if on||resp.hovered(){ACCENT}else{Color32::from_gray(205)}),StrokeKind::Inside);
            let show=Rect::from_min_size(rect.min+Vec2::new(8.,5.),Vec2::new(72.,22.));
            let tint=pad.tint;
            let solid=Color32::from_rgb(tint[0],tint[1],tint[2]);
            if i<FILL{draw_fit(&p,show.min,1.,&crate::paint::sample(i,tint,72.,22.,12.));}
            else if i==FILL{
                p.rect_filled(show.shrink2(Vec2::new(20.,2.)),5.,solid);
                p.rect_stroke(show.shrink2(Vec2::new(20.,2.)),5.,egui::Stroke::new(1.6,Color32::from_rgb(39,44,55)),StrokeKind::Middle);
            }else{
                p.rect_filled(show.shrink2(Vec2::new(0.,6.)),4.,solid);
                p.rect_filled(show.shrink2(Vec2::new(22.,2.)),4.,Color32::WHITE);
                p.rect_stroke(show.shrink2(Vec2::new(22.,2.)),4.,egui::Stroke::new(1.4,TEXT_SOFT),StrokeKind::Middle);
            }
            p.text(rect.center_bottom()-Vec2::new(0.,3.),Align2::CENTER_BOTTOM,name,egui::FontId::proportional(12.),Color32::from_rgb(39,44,55));
            if resp.on_hover_text(help).clicked(){
                if on{pad.tool=rest;}else{pad.tool=PAINT;pad.pen=i;pad.picked=None;}
            }
            if i%2==1{ui.end_row();}
        }
    });
    if pad.tool!=PAINT{return}
    if pad.pen!=FILL{
        ui.spacing_mut().slider_width=98.;
        ui.add(egui::Slider::new(&mut pad.pen_size,2.0..=100.).fixed_decimals(0).text("Taille"));
    }
    if pad.pen!=ERASE{
        ui.scope(|ui|{
            ui.spacing_mut().item_spacing=Vec2::splat(4.);
            for row in PALETTE.chunks(8){ui.horizontal(|ui|for c in row{
                let (rect,resp)=ui.allocate_exact_size(Vec2::splat(19.),Sense::click());
                let on=!pad.empty&&(pad.pen!=FILL||pad.motif.is_none())&&pad.tint[..3]==c[..];
                ui.painter().rect_filled(rect,4.,Color32::from_rgb(c[0],c[1],c[2]));
                ui.painter().rect_stroke(rect,4.,egui::Stroke::new(if on{2.5}else{1.},if on{ACCENT}else{Color32::from_gray(170)}),StrokeKind::Outside);
                if resp.clicked(){pad.tint=[c[0],c[1],c[2],255];pad.empty=false;pad.motif=None;}
            });}
        });
        ui.horizontal(|ui|{
            ui.label("Autre couleur");
            let mut c=Color32::from_rgb(pad.tint[0],pad.tint[1],pad.tint[2]);
            if egui::color_picker::color_edit_button_srgba(ui,&mut c,egui::color_picker::Alpha::Opaque).changed(){pad.tint=c.to_array();pad.empty=false;pad.motif=None;}
        });
    }
    if pad.pen==FILL{textures(ui,pad);}
    if pad.pen==FILL{ui.checkbox(&mut pad.empty,"Retirer la couleur");}
    else if pad.pen!=ERASE{ui.checkbox(&mut pad.inside,"Rester dans la forme").on_hover_text("La couleur ne déborde pas sur les formes voisines");}
    let side=pad.sideways();
    ui.checkbox(&mut pad.both,if side{"Peindre aussi l’autre flanc"}else{"Symétrie gauche / droite"});
    ui.small(if volume{"Peignez avec le bouton gauche. Glissez avec le bouton droit pour tourner le modèle, avec la molette enfoncée pour le déplacer."}
        else{"Peignez directement sur le dessin : la couleur suit le modèle en 3D."});
    if ui.add_enabled(!pad.paint.is_empty(),egui::Button::new("Effacer toute la peinture")).clicked(){pad.checkpoint();pad.paint.wash();}
}

/// Patterns taken from the pictures, laid by the bucket like a colour.
fn textures(ui:&mut Ui,pad:&mut SketchPad){
    ui.label("Textures");
    if pad.paint.textures.is_empty(){
        ui.small("Aucune. Chargez une image de référence dans la vue 1 ou 2, puis « Prélever une texture ».");
        return
    }
    ui.horizontal_wrapped(|ui|{
        ui.spacing_mut().item_spacing=Vec2::splat(6.);
        for i in 0..pad.paint.textures.len(){
            let (rect,resp)=ui.allocate_exact_size(Vec2::splat(40.),Sense::click());
            let on=!pad.empty&&pad.motif==Some(i as u16);
            refs::swatch(ui.painter(),rect,&pad.paint.textures[i]);
            ui.painter().rect_stroke(rect,3.,egui::Stroke::new(if on{3.}else{1.},if on||resp.hovered(){ACCENT}else{Color32::from_gray(170)}),StrokeKind::Outside);
            if resp.on_hover_text("Cliquez ici, puis sur une forme du modèle").clicked(){pad.motif=Some(i as u16);pad.empty=false;}
        }
    });
    let Some(i)=pad.motif.map(|m|m as usize).filter(|&m|m<pad.paint.textures.len()) else{return};
    ui.spacing_mut().slider_width=84.;
    let mut k=pad.paint.textures[i].scale;
    let resp=ui.add(egui::Slider::new(&mut k,0.1..=6.).logarithmic(true).custom_formatter(|v,_|format!("{:.0} %",v*100.)).text("Motif"));
    if resp.drag_started()||resp.changed()&&!resp.dragged(){pad.checkpoint();}
    pad.paint.textures[i].scale=k;
    if ui.button("Supprimer cette texture").clicked(){pad.checkpoint();pad.paint.drop_texture(i);pad.motif=None;}
}

fn brush_picker(ui:&mut Ui,brush:&mut u8){
    for (i,name) in ["Encre","Crayon","Pinceau"].iter().enumerate(){
        ui.selectable_value(brush,i as u8,*name);
    }
}

/// How much the second drawing counts: the face if `sideways`, else the profile.
fn profile_control(ui:&mut Ui,v:&mut f32,sideways:bool){
    ui.strong(if sideways{"Influence de la face"}else{"Influence du profil"});
    ui.add(egui::Slider::new(v,0.0..=1.0).custom_formatter(|n,_|format!("{:.0} %",100.*n)));
    ui.horizontal_wrapped(|ui|{
        for (label,f) in [(if sideways{"Profil seul"}else{"Face seule"},0.),("Doux",0.4),("Complet",1.)]{
            if ui.selectable_label((*v-f).abs()<0.001,label).clicked(){*v=f;}
        }
    });
}

#[test]
fn library_model_is_edited_in_the_workshop(){
    let mut pad=SketchPad::blank();
    let t=obj3d::find("trex").unwrap();
    let placed=Object3D::new(t,[480.,270.],[0,0,0,255]);
    assert!(pad.open(&placed,None));
    let middle=|p:&SketchPad,view:usize,k:usize|{
        let l=p.link.as_ref().unwrap();
        let b=crate::solid::bbox(&p.views[view][l.pieces[k].lines[view].unwrap()]);
        [(b[0]+b[2])*0.5,(b[1]+b[3])*0.5]
    };
    let thigh=t.bone_index("Jambe proche : cuisse").unwrap();
    let link=pad.link.clone().unwrap();
    let k=link.pieces.iter().position(|p|p.bone==thigh).unwrap();
    let twin=link.pieces[k].twin.expect("the other leg");
    let shin=link.pieces.iter().position(|p|p.bone==thigh+1).unwrap();
    let before=[(0,k),(0,twin),(0,shin),(1,k)].map(|(v,k)|middle(&pad,v,k));
    // Moving the thigh takes the lower leg and the other leg along, on both views.
    let line=link.pieces[k].lines[0].unwrap();
    let start=pad.draft();
    pad.checkpoint();
    pad.grab=Some(Grab{line,handle:[0,0],push:false,from:[0.,0.],frame:[0.;4],start});
    pad.drag_to([3.,2.]);
    pad.drag_to([12.,9.]);
    let after=[(0,k),(0,twin),(0,shin),(1,k)].map(|(v,k)|middle(&pad,v,k));
    for i in 0..4{
        assert!((after[i][1]-before[i][1]-9.).abs()<0.01,"{i}");
        assert!((after[i][0]-before[i][0]-if i<3{12.}else{0.}).abs()<0.01,"{i}");
    }
    pad.grab=None;
    pad.generate();
    let o=pad.preview.clone().unwrap();
    assert_eq!(o.template,"trex");
    let cam=obj3d::Camera::default();
    let mut moved=o.clone();moved.set_joint(thigh,[0.,0.,0.6]);
    assert!(crate::ink::render(&o,&cam)!=crate::ink::render(&moved,&cam),"the skeleton still works");
    // It reopens as it was left, and undo goes back.
    let mut again=SketchPad::blank();
    assert!(again.open(&o,Some(0)));
    assert_eq!(again.views[0].len(),pad.views[0].len());
    assert!((middle(&again,0,k)[1]-after[0][1]).abs()<0.01);
    let d=pad.undo.pop().unwrap();pad.restore(d);
    assert!((middle(&pad,0,k)[1]-before[0][1]).abs()<0.01);
    // Pushing bends the outline near the pointer; removing takes both legs.
    pad.tab=0;
    let l=pad.views[0][line].clone();
    let start=pad.draft();
    pad.grab=Some(Grab{line,handle:[0,0],push:true,from:l[0],frame:[0.;4],start});
    pad.drag_to([l[0][0]+10.,l[0][1]]);
    assert!((pad.views[0][line][0][0]-l[0][0]-10.).abs()<0.01);
    pad.grab=None;pad.picked=Some(line);
    let n=pad.views[0].len();
    pad.remove_picked();
    assert_eq!(pad.views[0].len(),n-2);
    // Saved with the library, it comes back with its drawings.
    let baked=crate::library::bake(&o,"essai","Essai").unwrap();
    let copy=Object3D::new(&baked,o.pos,o.color);
    assert!(copy.link==o.link&&copy.ink==o.ink);
}

/// The same tools, used with a real pointer: press, move, release.
#[test]
fn workshop_tools_answer_the_mouse(){
    let ctx=egui::Context::default();
    let mut pad=SketchPad::blank();
    let t=obj3d::find("studio_adulte").unwrap();
    pad.open(&Object3D::new(t,[480.,270.],[0,0,0,255]),None);
    let screen=Rect::from_min_size(Pos2::ZERO,Vec2::new(1000.,820.));
    let mut time=0.;
    let mut play=|pad:&mut SketchPad,events:Vec<egui::Event>|{
        time+=0.05;
        let input=egui::RawInput{screen_rect:Some(screen),time:Some(time),events,..Default::default()};
        let mut area=Rect::NOTHING;
        let mut out=ctx.run_ui(input,|ui|{
            egui::CentralPanel::default().frame(egui::Frame::new()).show(ui,|ui|{area=ui.max_rect();pad.draw(ui);});
        });
        out.textures_delta.clear();
        area
    };
    let area=play(&mut pad,vec![]);
    let s=(area.height()-20.)/320.;
    let screen_of=|p:[f32;2]|area.center()-Vec2::new(150.,160.)*s+Vec2::new(p[0],p[1])*s;
    let button=|pos:Pos2,pressed:bool|egui::Event::PointerButton{pos,button:egui::PointerButton::Primary,pressed,modifiers:Default::default()};
    let mut drag=|pad:&mut SketchPad,a:Pos2,d:Vec2|{
        play(pad,vec![egui::Event::PointerMoved(a)]);
        play(pad,vec![button(a,true)]);
        for k in 1..=5{if d!=Vec2::ZERO{play(pad,vec![egui::Event::PointerMoved(a+d*k as f32/5.)]);}}
        play(pad,vec![button(a+d,false)]);
        play(pad,vec![]);
    };
    let link=pad.link.clone().unwrap();
    let head=link.pieces.iter().find(|p|p.bone==t.bone_index("Tête").unwrap()).unwrap().lines[0].unwrap();
    let frame=|p:&SketchPad|crate::solid::bbox(&p.views[0][head]);
    let b=frame(&pad);
    // A click inside the head selects it.
    drag(&mut pad,screen_of([(b[0]+b[2])*0.5,b[1]+4.]),Vec2::ZERO);
    assert_eq!(pad.picked,Some(head));
    // Pulling the right-hand square widens it; the left side stays put.
    drag(&mut pad,screen_of([b[2],(b[1]+b[3])*0.5]),Vec2::new(10.*s,0.));
    let c=frame(&pad);
    assert!((c[2]-b[2]-10.).abs()<0.1&&(c[0]-b[0]).abs()<0.1,"{b:?} {c:?}");
    // Dragging the shape itself moves it.
    drag(&mut pad,screen_of([(c[0]+c[2])*0.5,(c[1]+c[3])*0.5]),Vec2::new(0.,-6.*s));
    let d=frame(&pad);
    assert!((d[1]-c[1]+6.).abs()<0.1&&(d[2]-c[2]).abs()<0.1,"{c:?} {d:?}");
    // The push tool only bends the outline near the pointer.
    pad.tool=PUSH;pad.push_radius=12.;
    drag(&mut pad,screen_of([(d[0]+d[2])*0.5,d[1]]),Vec2::new(0.,-5.*s));
    let e=frame(&pad);
    assert!(e[1]<d[1]-3.&&(e[3]-d[3]).abs()<0.2,"{d:?} {e:?}");
    // A click on the empty page deselects.
    pad.tool=MODIFY;
    drag(&mut pad,screen_of([10.,10.]),Vec2::ZERO);
    assert_eq!(pad.picked,None);
    assert!(pad.undo.len()>=4);
    // The joint tool moves both knees, and the click falls on the right one.
    pad.tool=2;
    let knee=t.bone_index("Jambe droite").unwrap();
    let joints=|p:&SketchPad|crate::transfer::skeleton(p.base.as_ref().unwrap(),p.link.as_ref().unwrap(),&p.views).unwrap().0;
    let before=joints(&pad);
    let link=pad.link.clone().unwrap();
    let twin=link.twin_bone(knee).unwrap();
    drag(&mut pad,screen_of(link.sheet(0,[before[knee][0],before[knee][1]])),Vec2::new(4.*s,-7.*s));
    let after=joints(&pad);
    let k=link.scale;
    assert!((after[knee][1]-before[knee][1]-7./k).abs()<0.02&&(after[twin][1]-before[twin][1]-7./k).abs()<0.02);
    assert!((after[knee][0]-before[knee][0]-4./k).abs()<0.02&&(after[twin][0]-before[twin][0]+4./k).abs()<0.02);
    pad.generate();
    assert!(pad.preview.is_some()&&pad.message.is_empty());
}
