//! Project data: storyboard panels, their animation frames and drawings.

use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::path::{Path, PathBuf};

/// Logical canvas size (16:9). Every drawing is stored in these coordinates.
pub const CANVAS_W: f32 = 960.0;
pub const CANVAS_H: f32 = 540.0;

pub const SHOTS: [&str; 8] = [
    "Plan d'ensemble",
    "Plan large",
    "Plan moyen",
    "Plan américain",
    "Gros plan",
    "Très gros plan",
    "Plongée",
    "Contre-plongée",
];

#[derive(Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Stroke {
    pub pts: Vec<[f32; 2]>,
    pub color: [u8; 4],
    pub width: f32,
}

#[derive(Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Drawing {
    pub strokes: Vec<Stroke>,
    /// Objects from the 3D library, drawn as their projected outlines.
    #[serde(default)]
    pub objects: Vec<crate::obj3d::Object3D>,
}

impl Drawing {
    pub fn is_empty(&self) -> bool {
        self.strokes.is_empty() && self.objects.is_empty()
    }

    /// Everything to paint: object outlines first, then the free strokes.
    #[cfg(test)]
    pub fn visible_strokes(&self, cam: &crate::obj3d::Camera) -> Vec<Stroke> {
        let mut v: Vec<Stroke> = crate::obj3d::strokes(&self.objects, cam).as_ref().clone();
        v.extend(self.strokes.iter().cloned());
        v
    }

    /// Removes every part of a stroke that lies under the eraser circle.
    /// Returns true when something was erased.
    pub fn erase_at(&mut self, p: [f32; 2], radius: f32) -> bool {
        let mut changed = false;
        let mut out = Vec::with_capacity(self.strokes.len());
        for s in self.strokes.drain(..) {
            let r = radius + s.width * 0.5;
            let r2 = r * r;
            let hit = |q: &[f32; 2]| {
                let dx = q[0] - p[0];
                let dy = q[1] - p[1];
                dx * dx + dy * dy <= r2
            };
            if !s.pts.iter().any(hit) {
                out.push(s);
                continue;
            }
            changed = true;
            let mut run: Vec<[f32; 2]> = Vec::new();
            for q in &s.pts {
                if hit(q) {
                    if !run.is_empty() {
                        out.push(Stroke {
                            pts: std::mem::take(&mut run),
                            color: s.color,
                            width: s.width,
                        });
                    }
                } else {
                    run.push(*q);
                }
            }
            if !run.is_empty() {
                out.push(Stroke {
                    pts: run,
                    color: s.color,
                    width: s.width,
                });
            }
        }
        self.strokes = out;
        changed
    }
}

fn yes() -> bool {
    true
}

fn one() -> u32 {
    1
}

#[derive(Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Frame {
    pub drawing: Drawing,
    /// How many images this drawing stays on screen (1 = "on ones", 2 = "on twos").
    #[serde(default = "one")]
    pub hold: u32,
    /// Calculated between two poses, not placed by hand.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub auto: bool,
}

impl Frame {
    pub fn new(drawing: Drawing) -> Self {
        Self { drawing, hold: 1, auto: false }
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct Panel {
    pub title: String,
    pub action: String,
    pub dialogue: String,
    pub shot: usize,
    /// Planned length of the shot in seconds.
    pub duration: f32,
    pub sketch: Drawing,
    pub frames: Vec<Frame>,
    /// Camera of this shot: perspective used by the 3D objects.
    #[serde(default)]
    pub camera: crate::obj3d::Camera,
    /// Upright backdrops, the same for every image of the scene.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub decor: Vec<crate::stage::Plane>,
    /// The colour the scene comes out of, and the one it goes into.
    #[serde(default, skip_serializing_if = "plain")]
    pub fades: [Option<crate::haze::Dissolve>; 2],
    /// Its surface, under everything else; white paper without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub still: Option<crate::still::Still>,
}

fn plain(f: &[Option<crate::haze::Dissolve>; 2]) -> bool {
    *f == [None; 2]
}

impl Panel {
    pub fn new(n: usize) -> Self {
        Self {
            title: format!("Case {n}"),
            action: String::new(),
            dialogue: String::new(),
            shot: 1,
            duration: 2.0,
            sketch: Drawing::default(),
            frames: Vec::new(),
            camera: crate::obj3d::Camera::stage(),
            decor: Vec::new(),
            fades: [None; 2],
            still: None,
        }
    }

    /// Number of images the animated scene lasts (holds included).
    pub fn animated_images(&self) -> u32 {
        self.frames.iter().map(|f| f.hold.max(1)).sum()
    }

    pub fn planned_images(&self, fps: u32) -> u32 {
        ((self.duration * fps as f32).round() as u32).max(1)
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct Project {
    pub name: String,
    pub fps: u32,
    pub panels: Vec<Panel>,
    /// Only in the file: shapes and colours shared by several images (see motion.rs).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub looks: Vec<crate::motion::Look>,
    /// Models go smoothly from one case to the next when the storyboard is played.
    #[serde(default = "yes")]
    pub flow: bool,
    /// Rhythm of these movements, and how high their path curves.
    #[serde(default)]
    pub rhythm: usize,
    #[serde(default)]
    pub arc: f32,
}

/// One image of the played-back film.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Shot {
    pub panel: usize,
    /// None = the storyboard sketch is shown (scene not animated yet).
    pub frame: Option<usize>,
    /// Image `.0` out of `.1` on the way to the next case.
    pub way: Option<(u32, u32)>,
    /// Image `.0` out of `.1` of the case, when a backdrop moves in it or a colour covers it.
    pub tick: Option<(u32, u32)>,
}

impl Project {
    pub fn empty() -> Self {
        Self {
            name: "Nouveau projet".into(),
            fps: 12,
            panels: vec![Panel::new(1)],
            looks: Vec::new(),
            flow: true,
            rhythm: 0,
            arc: 0.0,
        }
    }

    /// Storyboard played as an animatic: each sketch held for its planned duration.
    pub fn animatic_sequence(&self) -> Vec<Shot> {
        let mut seq = Vec::new();
        for (i, p) in self.panels.iter().enumerate() {
            let (from, n) = (seq.len(), p.planned_images(self.fps));
            if p.frames.is_empty() {
                self.case_shots(i, n, &mut seq);
                self.number(i, &mut seq[from..]);
                continue;
            }
            // Already animated: its images, the last one staying until the planned end.
            seq.extend(self.scene_sequence(i));
            let last = seq[seq.len() - 1];
            seq.resize(seq.len().max(from + n as usize), last);
            self.number(i, &mut seq[from..]);
        }
        seq
    }

    /// A case for its planned length: its models go to their place in the next one.
    fn case_shots(&self, panel: usize, n: u32, seq: &mut Vec<Shot>) {
        let moving = self.flow
            && self
                .panels
                .get(panel + 1)
                .is_some_and(|next| {
                    let (a, b) = (&self.panels[panel], next);
                    let view = |c: &crate::obj3d::Camera| (c.yaw, c.pitch, c.shift, c.zoom);
                    crate::motion::moves(&a.sketch, &b.sketch)
                        // the camera alone may travel, around the same models
                        || view(&a.camera) != view(&b.camera)
                            && crate::motion::pair(&a.sketch.objects, &b.sketch.objects).iter().any(|k| k.is_some())
                });
        for k in 0..n {
            seq.push(Shot { panel, frame: None, way: moving.then_some((k, n)), tick: None });
        }
    }

    /// One scene's animation (or its sketch if it has no frames yet).
    pub fn scene_sequence(&self, panel: usize) -> Vec<Shot> {
        let mut seq = Vec::new();
        let Some(p) = self.panels.get(panel) else {
            return seq;
        };
        if p.frames.is_empty() {
            self.case_shots(panel, p.planned_images(self.fps), &mut seq);
        } else {
            for (fi, f) in p.frames.iter().enumerate() {
                for _ in 0..f.hold.max(1) {
                    seq.push(Shot {
                        panel,
                        frame: Some(fi),
                        way: None,
                        tick: None,
                    });
                }
            }
        }
        self.number(panel, &mut seq);
        seq
    }
    /// The images of a case where a backdrop moves, or of a fade, are all different.
    fn number(&self, panel: usize, shots: &mut [Shot]) {
        let n = shots.len() as u32;
        let moving = self.panels[panel].decor.iter().any(|p| p.moves());
        for (k, s) in shots.iter_mut().enumerate() {
            let tick = (k as u32, n);
            s.tick = (moving || self.veil(panel, tick).is_some()).then_some(tick);
        }
    }
    /// The colour laid over an image of a case: whole on the first image when the scene comes
    /// out of it, whole on the last one when it goes into it.
    fn veil(&self, panel: usize, (k, n): (u32, u32)) -> Option<[u8; 4]> {
        // A single image has no time to fade.
        if n < 2 { return None }
        let fades = &self.panels.get(panel)?.fades;
        let cover = |f: &Option<crate::haze::Dissolve>, from: u32| {
            let f = f.as_ref()?;
            let long = ((f.secs * self.fps as f32).round() as u32).clamp(1, n - 1);
            let a = ((1. - from as f32 / long as f32) * 255.).round();
            (a > 0.).then_some([f.color[0], f.color[1], f.color[2], a as u8])
        };
        match (cover(&fades[0], k), cover(&fades[1], (n - 1).saturating_sub(k))) {
            (Some(a), Some(b)) => Some(crate::haze::over(b, a)),
            (a, b) => a.or(b),
        }
    }
    /// The same, as a sheet of colour over the whole picture.
    pub fn veil_for(&self, shot: Shot) -> Option<Stroke> {
        let color = self.veil(shot.panel, shot.tick?)?;
        Some(Stroke { pts: vec![[0., 0.], [CANVAS_W, 0.], [CANVAS_W, CANVAS_H], [0., CANVAS_H]], color, width: -1. })
    }

    /// The whole film: animated scenes, and sketches for scenes not animated yet.
    pub fn film_sequence(&self) -> Vec<Shot> {
        (0..self.panels.len())
            .flat_map(|i| self.scene_sequence(i))
            .collect()
    }

    pub fn camera_for(&self, shot: Shot) -> crate::obj3d::Camera {
        let c = self.panels.get(shot.panel).map(|p| p.camera).unwrap_or_default();
        match (shot.way, self.panels.get(shot.panel + 1)) {
            (Some((k, n)), Some(next)) if k > 0 => c.mix(&next.camera, k as f32 / n as f32),
            _ => c,
        }
    }

    pub fn decor_for(&self, shot: Shot) -> Cow<'_, [crate::stage::Plane]> {
        self.decor_at(shot.panel, shot.tick)
    }
    /// The backdrops of a case at one of its images: where they have slid to since they are
    /// there (they go on from one case to the next).
    pub fn decor_at(&self, panel: usize, tick: Option<(u32, u32)>) -> Cow<'_, [crate::stage::Plane]> {
        let Some(p) = self.panels.get(panel) else { return Cow::Borrowed(&[]) };
        let fps = self.fps.max(1) as f32;
        let now = |q: &crate::stage::Plane| {
            let mut shift = [0f32; 2];
            let mut add = |v: [f32; 2], images: u32| for k in 0..2 { shift[k] += v[k] * images as f32 / fps; };
            for before in self.panels[..panel].iter().rev() {
                let Some(same) = before.decor.iter().find(|d| d.id == q.id) else { break };
                add(same.scroll, if before.frames.is_empty() { before.planned_images(self.fps) } else { before.animated_images() });
            }
            if let Some((k, _)) = tick { add(q.scroll, k); }
            crate::stage::Now { shift }
        };
        let list: Vec<_> = p.decor.iter().map(now).collect();
        if list.iter().all(|n| n.shift == [0.; 2]) { return Cow::Borrowed(&p.decor) }
        Cow::Owned(p.decor.iter().zip(list).map(|(d, now)| crate::stage::Plane { now, ..d.clone() }).collect())
    }
    /// The same, at an image of the animated scene.
    pub fn decor_of(&self, panel: usize, frame: usize) -> Cow<'_, [crate::stage::Plane]> {
        let tick = self.panels.get(panel).filter(|p| p.decor.iter().any(|d| d.moves()) && frame < p.frames.len())
            .map(|p| (p.frames[..frame].iter().map(|f| f.hold.max(1)).sum(), p.animated_images()));
        self.decor_at(panel, tick)
    }

    pub fn drawing_for(&self, shot: Shot) -> Option<Cow<'_, Drawing>> {
        let p = self.panels.get(shot.panel)?;
        match shot.frame {
            Some(f) => p.frames.get(f).map(|f| Cow::Borrowed(&f.drawing)),
            None => Some(match (shot.way, self.panels.get(shot.panel + 1)) {
                (Some((k, n)), Some(next)) if k > 0 => {
                    Cow::Owned(crate::motion::on_the_way(&p.sketch, &next.sketch, k as f32 / n as f32, self.rhythm, self.arc))
                }
                _ => Cow::Borrowed(&p.sketch),
            }),
        }
    }
}

// ---------------------------------------------------------------- files

pub fn projects_dir() -> PathBuf {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let docs = home.join("Documents");
    let base = if docs.is_dir() { docs } else { home };
    base.join("Animations Storyboard")
}

pub const EXT: &str = "anim.json";

pub fn safe_file_name(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let s = s.trim().to_string();
    if s.is_empty() {
        "projet".into()
    } else {
        s
    }
}

pub fn project_path(name: &str) -> PathBuf {
    projects_dir().join(format!("{}.{EXT}", safe_file_name(name)))
}

pub fn save_project(p: &Project) -> Result<PathBuf, String> {
    let dir = projects_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = project_path(&p.name);
    let json = serde_json::to_string(&crate::motion::fold(p)).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, json).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    let _ = std::fs::write(dir.join(".dernier-projet"), path.to_string_lossy().as_bytes());
    Ok(path)
}

pub fn load_project(path: &Path) -> Result<Project, String> {
    let s = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let mut p: Project = serde_json::from_str(&s).map_err(|e| e.to_string())?;
    crate::motion::unfold(&mut p)?;
    crate::motion::identify(&mut p);
    let _ = std::fs::write(
        projects_dir().join(".dernier-projet"),
        path.to_string_lossy().as_bytes(),
    );
    Ok(p)
}

pub fn last_project() -> Option<Project> {
    let s = std::fs::read_to_string(projects_dir().join(".dernier-projet")).ok()?;
    load_project(Path::new(s.trim())).ok()
}

/// Saved projects, most recent first.
pub fn list_projects() -> Vec<(String, PathBuf)> {
    let mut v: Vec<(std::time::SystemTime, String, PathBuf)> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(projects_dir()) {
        for e in rd.flatten() {
            let path = e.path();
            let name = e.file_name().to_string_lossy().to_string();
            if let Some(stem) = name.strip_suffix(&format!(".{EXT}")) {
                let t = e
                    .metadata()
                    .and_then(|m| m.modified())
                    .unwrap_or(std::time::UNIX_EPOCH);
                v.push((t, stem.to_string(), path));
            }
        }
    }
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v.into_iter().map(|(_, n, p)| (n, p)).collect()
}

// ---------------------------------------------------------------- example

#[path="coast.rs"]
mod coast;
pub use coast::example_project;
