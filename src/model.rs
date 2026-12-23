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
            camera: crate::obj3d::Camera::default(),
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
            self.case_shots(i, p.planned_images(self.fps), &mut seq);
        }
        seq
    }

    /// A case for its planned length: its models go to their place in the next one.
    fn case_shots(&self, panel: usize, n: u32, seq: &mut Vec<Shot>) {
        let moving = self.flow
            && self
                .panels
                .get(panel + 1)
                .is_some_and(|next| crate::motion::moves(&self.panels[panel].sketch, &next.sketch));
        for k in 0..n {
            seq.push(Shot { panel, frame: None, way: moving.then_some((k, n)) });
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
                    });
                }
            }
        }
        seq
    }

    /// The whole film: animated scenes, and sketches for scenes not animated yet.
    pub fn film_sequence(&self) -> Vec<Shot> {
        (0..self.panels.len())
            .flat_map(|i| self.scene_sequence(i))
            .collect()
    }

    pub fn camera_for(&self, shot: Shot) -> crate::obj3d::Camera {
        let mut c = self.panels.get(shot.panel).map(|p| p.camera).unwrap_or_default();
        if let (Some((k, n)), Some(next)) = (shot.way, self.panels.get(shot.panel + 1)) {
            let t = k as f32 / n as f32;
            c.focal_mm += (next.camera.focal_mm - c.focal_mm) * t;
            c.horizon += (next.camera.horizon - c.horizon) * t;
        }
        c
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
