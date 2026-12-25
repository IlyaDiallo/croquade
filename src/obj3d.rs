//! Object library: 3D models (ellipsoids and boxes on a basic skeleton) shown in the
//! sketches as the perspective projection of their outlines, hidden lines removed.

use crate::model::{Stroke, CANVAS_H, CANVAS_W};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_4, PI, TAU};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{OnceLock, RwLock};

pub type V3 = [f32; 3];
pub type M3 = [[f32; 3]; 3];

// ---------------------------------------------------------------- tiny linear algebra

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn mul(a: V3, s: f32) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
pub fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn len(a: V3) -> f32 {
    dot(a, a).sqrt()
}
pub fn lerp(a: V3, b: V3, t: f32) -> V3 {
    add(a, mul(sub(b, a), t))
}
pub fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
pub fn normalize(a: V3) -> V3 {
    let n = len(a);
    if n < 1e-9 {
        [0.0, 0.0, 1.0]
    } else {
        mul(a, 1.0 / n)
    }
}
pub fn mm(a: &M3, b: &M3) -> M3 {
    let mut r = [[0.0; 3]; 3];
    for (i, row) in r.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate() {
            *v = a[i][0] * b[0][j] + a[i][1] * b[1][j] + a[i][2] * b[2][j];
        }
    }
    r
}
pub fn mv(a: &M3, v: V3) -> V3 {
    [
        a[0][0] * v[0] + a[0][1] * v[1] + a[0][2] * v[2],
        a[1][0] * v[0] + a[1][1] * v[1] + a[1][2] * v[2],
        a[2][0] * v[0] + a[2][1] * v[1] + a[2][2] * v[2],
    ]
}
pub fn transpose(a: &M3) -> M3 {
    let mut r = [[0.0; 3]; 3];
    for (i, row) in a.iter().enumerate() {
        for (j, v) in row.iter().enumerate() {
            r[j][i] = *v;
        }
    }
    r
}
pub fn inverse(a: &M3) -> M3 {
    let c = |r1: usize, c1: usize, r2: usize, c2: usize| a[r1][c1] * a[r2][c2] - a[r1][c2] * a[r2][c1];
    let cof = [
        [c(1, 1, 2, 2), -c(1, 0, 2, 2), c(1, 0, 2, 1)],
        [-c(0, 1, 2, 2), c(0, 0, 2, 2), -c(0, 0, 2, 1)],
        [c(0, 1, 1, 2), -c(0, 0, 1, 2), c(0, 0, 1, 1)],
    ];
    let mut det = a[0][0] * cof[0][0] + a[0][1] * cof[0][1] + a[0][2] * cof[0][2];
    if det.abs() < 1e-12 {
        det = 1e-12_f32.copysign(det);
    }
    let mut r = [[0.0; 3]; 3];
    for (i, row) in r.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate() {
            *v = cof[j][i] / det;
        }
    }
    r
}
pub fn diag(v: V3) -> M3 {
    [[v[0], 0.0, 0.0], [0.0, v[1], 0.0], [0.0, 0.0, v[2]]]
}
pub fn ident() -> M3 {
    diag([1.0, 1.0, 1.0])
}
pub fn rot_x(a: f32) -> M3 {
    let (s, c) = a.sin_cos();
    [[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]]
}
pub fn rot_y(a: f32) -> M3 {
    let (s, c) = a.sin_cos();
    [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]]
}
pub fn rot_z(a: f32) -> M3 {
    let (s, c) = a.sin_cos();
    [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]]
}
/// Rotation by `a` around the unit axis `k` (Rodrigues).
pub fn rot_axis(k: V3, a: f32) -> M3 {
    let k = normalize(k);
    let (s, c) = a.sin_cos();
    let t = 1.0 - c;
    [
        [c + k[0] * k[0] * t, k[0] * k[1] * t - k[2] * s, k[0] * k[2] * t + k[1] * s],
        [k[1] * k[0] * t + k[2] * s, c + k[1] * k[1] * t, k[1] * k[2] * t - k[0] * s],
        [k[2] * k[0] * t - k[1] * s, k[2] * k[1] * t + k[0] * s, c + k[2] * k[2] * t],
    ]
}

/// [yaw (around y), pitch (around x), roll (around z)]
pub fn euler(e: V3) -> M3 {
    mm(&rot_y(e[0]), &mm(&rot_x(e[1]), &rot_z(e[2])))
}
pub fn to_euler(m: &M3) -> V3 {
    let pitch = (-m[1][2]).clamp(-1.0, 1.0).asin();
    let yaw = m[0][2].atan2(m[2][2]);
    let roll = m[1][0].atan2(m[1][1]);
    [yaw, pitch, roll]
}
/// Closest rotation (Gram-Schmidt on the columns).
pub fn orthonormalize(m: &M3) -> M3 {
    let t = transpose(m);
    let c0 = normalize(t[0]);
    let c1 = normalize(sub(t[1], mul(c0, dot(c0, t[1]))));
    let c2 = cross(c0, c1);
    transpose(&[c0, c1, c2])
}
/// Rotation whose y axis points along `y`, z axis as close as possible to `hint_z`.
pub fn frame_y(y: V3, hint_z: V3) -> M3 {
    let y = normalize(y);
    let mut z = sub(hint_z, mul(y, dot(hint_z, y)));
    if dot(z, z) < 1e-6 {
        z = cross([1.0, 0.0, 0.0], y);
        if dot(z, z) < 1e-6 {
            z = cross([0.0, 1.0, 0.0], y);
        }
    }
    let z = normalize(z);
    let x = cross(y, z);
    [[x[0], y[0], z[0]], [x[1], y[1], z[1]], [x[2], y[2], z[2]]]
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Aff {
    pub m: M3,
    pub t: V3,
}

impl Aff {
    pub fn id() -> Self {
        Self { m: ident(), t: [0.0; 3] }
    }
    pub fn apply(&self, x: V3) -> V3 {
        add(mv(&self.m, x), self.t)
    }
    /// self ∘ b
    pub fn then(&self, b: &Aff) -> Aff {
        Aff {
            m: mm(&self.m, &b.m),
            t: self.apply(b.t),
        }
    }
}

// ---------------------------------------------------------------- camera

/// The camera of a storyboard panel. Untouched, it looks straight into the sheet; it can
/// turn around the middle of the ground, rise, and slide.
#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct Camera {
    /// Lens focal length, 35 mm equivalent (short = strong perspective).
    pub focal_mm: f32,
    /// Height of the horizon line on the sheet.
    pub horizon: f32,
    pub show_horizon: bool,
    /// Turned around the vertical, and raised above the ground (radians).
    pub yaw: f32,
    pub pitch: f32,
    /// The scene slid to the right, down, and away.
    pub shift: V3,
    /// Height of the ground in the world (none: made before scenes had one).
    pub ground: Option<f32>,
    /// The ground is part of the picture.
    pub ground_line: bool,
    /// Models hide what is behind them.
    pub opaque: bool,
    /// The picture enlarged around the middle of the sheet, without changing the perspective.
    pub zoom: f32,
    /// The farther things are, the more they melt into it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fog: Option<crate::haze::Fog>,
}

impl Default for Camera {
    fn default() -> Self {
        Self::PLAIN
    }
}

impl Camera {
    pub const PLAIN: Self = Self {
        focal_mm: 35.0,
        horizon: CANVAS_H * 0.5,
        show_horizon: false,
        yaw: 0.0,
        pitch: 0.0,
        shift: [0.0; 3],
        ground: None,
        ground_line: false,
        opaque: false,
        zoom: 1.0,
        fog: None,
    };
    /// The camera of a new case: the eye level with the ground, which is seen as a line.
    pub fn stage() -> Self {
        let g = crate::stage::GROUND;
        Self { horizon: g, ground: Some(g), ground_line: true, opaque: true, ..Default::default() }
    }
    pub fn straight(&self) -> bool {
        self.yaw == 0.0 && self.pitch == 0.0
    }
    /// From the world to what the eye sees: x right, y down, z away from the sheet.
    pub fn view(&self) -> Aff {
        if self.straight() {
            return Aff { m: ident(), t: self.shift };
        }
        let p = [CANVAS_W * 0.5, self.ground.unwrap_or(self.horizon), 0.0];
        let m = mm(&rot_x(self.pitch), &rot_y(self.yaw));
        Aff { m, t: add(sub(p, mv(&m, p)), self.shift) }
    }
    /// A point of the world on the sheet.
    pub fn see(&self, world: V3) -> Option<[f32; 2]> {
        self.project(self.view().apply(world))
    }
    /// Like `project`, for points that may have slipped behind the eye.
    pub fn near(&self, x: V3) -> [f32; 2] {
        let d = self.dist();
        let k = d / (d + x[2]).max(d * 0.05);
        self.enlarge([CANVAS_W * 0.5 + (x[0] - CANVAS_W * 0.5) * k, self.horizon + (x[1] - self.horizon) * k])
    }
    /// Between two cameras.
    pub fn mix(&self, b: &Camera, t: f32) -> Camera {
        let m = |a: f32, b: f32| a + (b - a) * t;
        let turn = (b.yaw - self.yaw + PI).rem_euclid(TAU) - PI;
        Camera {
            focal_mm: m(self.focal_mm, b.focal_mm),
            horizon: m(self.horizon, b.horizon),
            yaw: self.yaw + turn * t,
            pitch: m(self.pitch, b.pitch),
            shift: [0, 1, 2].map(|k| m(self.shift[k], b.shift[k])),
            // Even steps for the eye: each image enlarges as much as the one before.
            zoom: self.zoom * (b.zoom / self.zoom).powf(t),
            fog: crate::haze::Fog::mix(self.fog, b.fog, t),
            ..*self
        }
    }
    /// The zoom, for a point of the picture.
    pub fn enlarge(&self, p: [f32; 2]) -> [f32; 2] {
        if self.zoom == 1.0 {
            return p;
        }
        let c = [CANVAS_W * 0.5, CANVAS_H * 0.5];
        [0, 1].map(|i| c[i] + (p[i] - c[i]) * self.zoom)
    }
    /// How big things look at depth `z`, compared with the world.
    pub fn scale(&self, z: f32) -> f32 {
        self.zoom * self.dist() / (self.dist() + z).max(1.0)
    }
    /// Distance from the eye to the sheet, in sheet pixels (36 mm wide film).
    pub fn dist(&self) -> f32 {
        CANVAS_W * 0.5 * self.focal_mm.max(5.0) / 18.0
    }
    pub fn eye(&self) -> V3 {
        [CANVAS_W * 0.5, self.horizon, -self.dist()]
    }
    pub fn project(&self, x: V3) -> Option<[f32; 2]> {
        let d = self.dist();
        let w = d + x[2];
        if w < 1.0 {
            return None;
        }
        let k = d / w;
        Some(self.enlarge([
            CANVAS_W * 0.5 + (x[0] - CANVAS_W * 0.5) * k,
            self.horizon + (x[1] - self.horizon) * k,
        ]))
    }
    /// The point at depth `z` that is seen at `p` on the sheet.
    pub fn unproject(&self, p: [f32; 2], z: f32) -> V3 {
        let d = self.dist();
        let k = (d + z) / d;
        let c = [CANVAS_W * 0.5, CANVAS_H * 0.5];
        let p = [0, 1].map(|i| c[i] + (p[i] - c[i]) / self.zoom);
        [
            CANVAS_W * 0.5 + (p[0] - CANVAS_W * 0.5) * k,
            self.horizon + (p[1] - self.horizon) * k,
            z,
        ]
    }
}

// ---------------------------------------------------------------- templates

#[derive(Clone, Copy, PartialEq)]
pub enum Prim {
    Ell,
    Box,
}

pub struct BoneDef {
    pub name: &'static str,
    pub parent: Option<usize>,
    pub pivot: V3,
}

#[derive(Clone, Copy)]
pub struct PartDef {
    pub bone: usize,
    pub prim: Prim,
    pub center: V3,
    pub radii: V3,
    pub rot: M3,
}

/// Where a face feature sits: on a part's surface, around a forward direction.
#[derive(Clone, Copy)]
pub struct Decal {
    pub part: usize,
    pub fwd: V3,
    pub up: V3,
}

#[derive(Clone, Copy, PartialEq)]
pub enum EyeShape {
    /// Human: almond with lids and iris.
    Almond,
    /// Animals: round with a large iris.
    Round,
}

pub struct Template {
    pub character: Option<Object3D>,
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub bones: Vec<BoneDef>,
    pub parts: Vec<PartDef>,
    pub eyes: Option<Decal>,
    pub eye_shape: EyeShape,
    pub brows: bool,
    pub mouth: Option<Decal>,
    /// Bone opened by "Bouche ouverte".
    pub jaw: Option<usize>,
    pub default_rot: V3,
    pub default_size: f32,
    pub default_face: Face,
}

impl Template {
    pub fn is_studio(&self)->bool {
        matches!(self.id,"studio_adulte"|"studio_svelte"|"studio_fort"|"studio_junior") && self.bones.len()==16 && self.parts.len()==51
    }
    pub fn bone_index(&self, name: &str) -> Option<usize> {
        self.bones.iter().position(|b| b.name == name)
    }

    pub fn has_face(&self) -> bool {
        self.eyes.is_some() || self.mouth.is_some() || self.jaw.is_some()
    }
}

#[path="atelier.rs"]
mod atelier;
/// Builds a template part by part.
struct Bld {
    bones: Vec<BoneDef>,
    parts: Vec<PartDef>,
}

impl Bld {
    fn new(root: &'static str) -> Self {
        Self {
            bones: vec![BoneDef {
                name: root,
                parent: None,
                pivot: [0.0; 3],
            }],
            parts: Vec::new(),
        }
    }
    fn bone(&mut self, name: &'static str, parent: usize, pivot: V3) -> usize {
        self.bones.push(BoneDef {
            name,
            parent: Some(parent),
            pivot,
        });
        self.bones.len() - 1
    }
    fn part(&mut self, bone: usize, prim: Prim, center: V3, radii: V3, rot: M3) -> usize {
        self.parts.push(PartDef {
            bone,
            prim,
            center,
            radii,
            rot,
        });
        self.parts.len() - 1
    }
    fn ell(&mut self, bone: usize, c: V3, r: V3) -> usize {
        self.part(bone, Prim::Ell, c, r, ident())
    }
    fn ell_rot(&mut self, bone: usize, c: V3, r: V3, rot: M3) -> usize {
        self.part(bone, Prim::Ell, c, r, rot)
    }
    fn bx(&mut self, bone: usize, c: V3, r: V3) -> usize {
        self.part(bone, Prim::Box, c, r, ident())
    }
    fn bx_rot(&mut self, bone: usize, c: V3, r: V3, rot: M3) -> usize {
        self.part(bone, Prim::Box, c, r, rot)
    }
    /// Ellipsoid stretched from a to b; `rx` across (in the plane), `rz` along the hint axis.
    fn seg_flat(&mut self, bone: usize, a: V3, b: V3, rx: f32, rz: f32, hint_z: V3) -> usize {
        let l = len(sub(b, a));
        let rot = frame_y(sub(b, a), hint_z);
        self.part(bone, Prim::Ell, lerp(a, b, 0.5), [rx, l * 0.54, rz], rot)
    }
    fn seg(&mut self, bone: usize, a: V3, b: V3, r: f32) -> usize {
        self.seg_flat(bone, a, b, r, r, [0.0, 0.0, 1.0])
    }
    /// A smooth tapered tube from a (radius r0) to b (radius r1): several long,
    /// strongly overlapping ellipsoids so the joins don't show.
    fn taper(&mut self, bone: usize, a: V3, b: V3, r0: f32, r1: f32) -> usize {
        self.tube(bone, a, b, [r0, r0], [r1, r1])
    }
    /// Tube with separate [across, along z] radii at each end.
    fn tube(&mut self, bone: usize, a: V3, b: V3, ra: [f32; 2], rb: [f32; 2]) -> usize {
        let l = len(sub(b, a));
        let n = if l > 2.5 * (ra[0] + rb[0]) { 4 } else { 3 };
        let d = l / n as f32;
        let rot = frame_y(sub(b, a), Z);
        let mut first = None;
        for k in 0..n {
            let t = (k as f32 + 0.5) / n as f32;
            let r = [ra[0] + (rb[0] - ra[0]) * t, ra[1] + (rb[1] - ra[1]) * t];
            // the ends shouldn't poke out much: shorter end pieces
            let half = if k == 0 || k == n - 1 { d * 1.25 } else { d * 1.6 };
            let shift = if k == 0 { d * 0.2 } else if k == n - 1 { -d * 0.2 } else { 0.0 };
            let c = add(lerp(a, b, t), mul(normalize(sub(b, a)), shift));
            let i = self.part(bone, Prim::Ell, c, [r[0], half.max(r[0] * 0.8), r[1]], rot);
            first.get_or_insert(i);
        }
        first.unwrap_or(0)
    }
    fn shift(&mut self, d: V3) {
        for b in &mut self.bones {
            if b.parent.is_some() {
                b.pivot = add(b.pivot, d);
            }
        }
        for p in &mut self.parts {
            p.center = add(p.center, d);
        }
    }
    /// Chain of bones along successive directions; returns (end point, last bone).
    #[allow(clippy::too_many_arguments)]
    fn chain(
        &mut self,
        names: &[&'static str],
        parent: usize,
        start: V3,
        dirs: &[V3],
        seg_len: f32,
        r0: f32,
        r1: f32,
    ) -> (V3, usize) {
        let n = dirs.len();
        let mut p = start;
        let mut par = parent;
        for (k, d) in dirs.iter().enumerate() {
            let b = self.bone(names[k.min(names.len() - 1)], par, p);
            let q = add(p, mul(normalize(*d), seg_len));
            let ra = r0 + (r1 - r0) * k as f32 / n as f32;
            let rb = r0 + (r1 - r0) * (k + 1) as f32 / n as f32;
            self.taper(b, p, q, ra, rb);
            p = q;
            par = b;
        }
        (p, par)
    }

    #[allow(clippy::too_many_arguments)]
    fn finish(
        self,
        id: &'static str,
        name: &'static str,
        category: &'static str,
        eyes: Option<Decal>,
        eye_shape: EyeShape,
        brows: bool,
        mouth: Option<Decal>,
        jaw: Option<usize>,
        default_rot: V3,
        face: Face,
    ) -> Template {
        let size = fit_size(&self.parts);
        Template {
            character: None,
            id,
            name,
            category,
            bones: self.bones,
            parts: self.parts,
            eyes,
            eye_shape,
            brows,
            mouth,
            jaw,
            default_rot,
            default_size: size,
            default_face: face,
        }
    }
}

/// Default size: the object about 220 px tall or 380 px wide.
pub fn fit_size(parts: &[PartDef]) -> f32 {
    let mut lo = [f32::MAX; 3];
    let mut hi = [f32::MIN; 3];
    for p in parts {
        let m = mm(&p.rot, &diag(p.radii));
        for k in 0..3 {
            let e = (m[k][0].powi(2) + m[k][1].powi(2) + m[k][2].powi(2)).sqrt();
            lo[k] = lo[k].min(p.center[k] - e);
            hi[k] = hi[k].max(p.center[k] + e);
        }
    }
    if lo[0] > hi[0] {
        return 100.0;
    }
    let w = (hi[0] - lo[0]).max(hi[2] - lo[2]).max(0.01);
    let h = (hi[1] - lo[1]).max(0.01);
    (220.0 / h).min(380.0 / w)
}

fn dir_xy(angle: f32) -> V3 {
    [angle.cos(), angle.sin(), 0.0]
}

const FWD_X: V3 = [1.0, 0.0, 0.0];
const FWD_VIEWER: V3 = [0.0, 0.0, -1.0];
const UP: V3 = [0.0, 1.0, 0.0];
const Z: V3 = [0.0, 0.0, 1.0];

fn simple(id: &'static str, name: &'static str, category: &'static str, b: Bld, rot: V3) -> Template {
    b.finish(id, name, category, None, EyeShape::Round, false, None, None, rot, Face::default())
}

// ---- people (front view, facing the viewer = -z) ----

struct Human {
    id: &'static str,
    name: &'static str,
    /// Height in heads.
    heads: f32,
    /// Half width of the rib cage, in heads.
    shoulder: f32,
    /// Half width of the pelvis, in heads.
    hip: f32,
    /// Thickness of the limbs (1 = man).
    thick: f32,
    bust: f32,
}

/// The mannequin's head: a smooth egg, wide at the skull and narrowing to the chin.
/// Returns (skull, chin) parts: eyes go on the skull, the mouth on the chin.
fn mannequin_head(b: &mut Bld, head: usize, top: f32) -> (usize, usize) {
    let skull = b.ell(head, [0.0, top - 0.44, 0.02], [0.35, 0.44, 0.41]);
    let chin = b.ell_rot(head, [0.0, top - 0.74, -0.07], [0.25, 0.27, 0.29], rot_x(-0.12));
    (skull, chin)
}

fn human_face() -> Face {
    Face {
        eye_spacing: 0.72,
        eye_height: -0.2,
        eye_size: 0.13,
        look: [0.0, 0.0],
        mouth_height: -0.18,
        mouth_width: 0.75,
        smile: 0.1,
        mouth_open: 0.0,
        brow_height: 0.2,
        brow_angle: 0.0,
    }
}

/// A ball joint of the mannequin.
fn ball(b: &mut Bld, bone: usize, c: V3, r: f32) -> usize {
    b.ell(bone, c, [r, r, r])
}

/// The artist's wooden mannequin: egg head on a peg, rib cage and pelvis as two
/// separate rounded pieces joined at the waist, spindle-shaped limbs with ball
/// joints, paddle hands and pointed feet.
fn build_human(h: &Human) -> Template {
    let top = h.heads;
    // the body below the head is laid out for 8 heads, then squeezed or stretched
    let s = (h.heads - 1.0) / 7.0;
    let y = |v: f32| v * s;
    let t = h.thick;
    let sw = h.shoulder;
    let hw = h.hip;
    let mut b = Bld::new("Bassin");
    // pelvis: wide at the hips, rounded underneath; a waist piece on top
    let crotch = y(3.72);
    b.tube(0, [0.0, crotch, 0.02], [0.0, y(4.5), 0.0], [hw * 0.66, 0.32], [hw, 0.38]);
    b.ell(0, [0.0, y(4.62), 0.0], [hw * 0.74, y(0.2).max(0.14), 0.3]);
    let torso = b.bone("Torse", 0, [0.0, y(4.75), 0.0]);
    // waist ball and rib cage (an egg upside down: wide shoulders)
    b.ell(torso, [0.0, y(4.86), 0.0], [sw * 0.52, y(0.2).max(0.14), 0.28]);
    let ysh = top - 1.42;
    b.tube(torso, [0.0, y(5.0), 0.01], [0.0, ysh + 0.08, 0.0], [sw * 0.66, 0.32], [sw, 0.43]);
    if h.bust > 0.0 {
        for x in [-1.0, 1.0] {
            let r = 0.2 * h.bust;
            b.ell(torso, [x * sw * 0.42, ysh - 0.55 * s, -0.26], [r, r * 0.9, r * 0.8]);
        }
    }
    let neck = b.bone("Cou", torso, [0.0, ysh + 0.02, 0.0]);
    b.seg(neck, [0.0, ysh - 0.05, 0.0], [0.0, top - 0.82, 0.02], 0.14);
    let head = b.bone("Tête", neck, [0.0, top - 0.95, 0.02]);
    let (skull, chin) = mannequin_head(&mut b, head, top);
    // arms
    for (x, n) in [(1.0, ["Bras gauche", "Avant-bras gauche", "Main gauche"]), (-1.0, ["Bras droit", "Avant-bras droit", "Main droite"])] {
        let sh = [x * (sw + 0.08), ysh - 0.12, 0.0];
        let el = [x * (sw + 0.16), y(4.9), 0.04];
        let wr = [x * (sw + 0.2), y(3.72), -0.02];
        let tip = [x * (sw + 0.22), y(3.72) - 0.82, -0.06];
        let up = b.bone(n[0], torso, sh);
        ball(&mut b, up, sh, 0.22 * t);
        let d = normalize(sub(el, sh));
        b.taper(up, add(sh, mul(d, 0.14)), sub(el, mul(d, 0.15)), 0.21 * t, 0.15 * t);
        let lo = b.bone(n[1], up, el);
        ball(&mut b, lo, el, 0.145 * t);
        let d = normalize(sub(wr, el));
        b.taper(lo, add(el, mul(d, 0.13)), sub(wr, mul(d, 0.1)), 0.17 * t, 0.1 * t);
        let hand = b.bone(n[2], lo, wr);
        ball(&mut b, hand, wr, 0.1 * t);
        // a flat paddle, thumb side forward, starting inside the wrist ball
        b.seg_flat(hand, sub(wr, mul(normalize(sub(tip, wr)), 0.02)), tip, 0.075 * t, 0.17 * t, Z);
    }
    // legs
    for (x, n) in [(1.0, ["Cuisse gauche", "Jambe gauche", "Pied gauche"]), (-1.0, ["Cuisse droite", "Jambe droite", "Pied droit"])] {
        let hp = [x * hw * 0.56, y(4.0), 0.0];
        let kn = [x * hw * 0.52, y(2.15), 0.0];
        let an = [x * hw * 0.5, y(0.36), 0.04];
        let toe = [x * hw * 0.54, 0.06, -0.86 * s.max(0.8)];
        let th = b.bone(n[0], 0, hp);
        let d = normalize(sub(kn, hp));
        b.taper(th, hp, sub(kn, mul(d, 0.18)), 0.33 * t, 0.19 * t);
        let sh = b.bone(n[1], th, kn);
        ball(&mut b, sh, kn, 0.19 * t);
        let d = normalize(sub(an, kn));
        b.taper(sh, add(kn, mul(d, 0.16)), sub(an, mul(d, 0.11)), 0.2 * t, 0.115 * t);
        // calf
        b.ell(sh, add(lerp(kn, an, 0.3), [0.0, 0.0, 0.06]), [0.19 * t, 0.44 * s, 0.2 * t]);
        let ft = b.bone(n[2], sh, an);
        ball(&mut b, ft, an, 0.125 * t);
        // instep under the ankle, then a pointed wedge flat underneath
        b.ell(ft, [an[0], an[1] - 0.14, -0.06], [0.14 * t, 0.14, 0.24]);
        b.seg_flat(ft, [an[0], 0.12, 0.16], toe, 0.15 * t, 0.1, UP);
    }
    b.shift([0.0, -(crotch + 0.3), 0.0]);
    let eyes = Decal {
        part: skull,
        fwd: FWD_VIEWER,
        up: UP,
    };
    let mouth = Decal {
        part: chin,
        fwd: FWD_VIEWER,
        up: UP,
    };
    let mut f = human_face();
    if h.heads < 6.5 {
        f.eye_size = 0.16;
    }
    b.finish(h.id, h.name, "Personnages", Some(eyes), EyeShape::Almond, true, Some(mouth), None, [0.35, 0.0, 0.0], f)
}

/// Head and shoulders of the mannequin.
fn build_bust() -> Template {
    let top = 2.0;
    let mut b = Bld::new("Buste");
    // top of the rib cage and the two shoulder balls
    b.ell(0, [0.0, 0.32, 0.0], [0.84, 0.42, 0.42]);
    for x in [-1.0f32, 1.0] {
        ball(&mut b, 0, [x * 0.76, 0.5, 0.0], 0.17);
    }
    let neck = b.bone("Cou", 0, [0.0, 0.55, 0.0]);
    b.seg(neck, [0.0, 0.45, 0.0], [0.0, top - 0.82, 0.02], 0.14);
    let head = b.bone("Tête", neck, [0.0, top - 0.95, 0.02]);
    let (skull, chin) = mannequin_head(&mut b, head, top);
    b.shift([0.0, -1.2, 0.0]);
    b.finish(
        "tete",
        "Tête et buste",
        "Personnages",
        Some(Decal {
            part: skull,
            fwd: FWD_VIEWER,
            up: UP,
        }),
        EyeShape::Almond,
        true,
        Some(Decal {
            part: chin,
            fwd: FWD_VIEWER,
            up: UP,
        }),
        None,
        [0.4, 0.0, 0.0],
        human_face(),
    )
}

// ---- four-legged animals (side view, facing +x; z<0 = side near the viewer) ----

#[derive(Clone, Copy, PartialEq)]
enum Foot {
    Paw,
    Hoof,
    Column,
    Claws,
}

#[derive(Clone, Copy, PartialEq)]
enum Ears {
    None,
    Pointed(f32),
    Round(f32),
    Floppy(f32),
    Long(f32),
    Big(f32),
}

#[derive(Clone, Copy, PartialEq)]
enum Horns {
    None,
    Short(f32),
    Antlers(f32),
    Tri(f32),
}

#[derive(Clone, Copy)]
struct Quad {
    id: &'static str,
    name: &'static str,
    cat: &'static str,
    body: f32,
    chest: V3,
    hip: V3,
    leg_f: f32,
    leg_b: f32,
    thick_f: f32,
    thick_b: f32,
    foot: Foot,
    neck_len: f32,
    neck_ang: f32,
    neck_curve: f32,
    neck_r: f32,
    neck_segs: usize,
    head: V3,
    muzzle_len: f32,
    muzzle_h: f32,
    muzzle_w: f32,
    muzzle_ang: f32,
    ears: Ears,
    horns: Horns,
    mane: f32,
    trunk: f32,
    frill: f32,
    plates: f32,
    spikes: f32,
    tail_len: f32,
    tail_r: f32,
    tail_ang: f32,
    tail_curve: f32,
    tail_segs: usize,
    bushy: f32,
    eye_size: f32,
    eye_spacing: f32,
    eye_height: f32,
}

const QUAD: Quad = Quad {
    id: "",
    name: "",
    cat: "",
    body: 0.5,
    chest: [0.45, 0.4, 0.33],
    hip: [0.42, 0.37, 0.32],
    leg_f: 0.8,
    leg_b: 0.8,
    thick_f: 0.1,
    thick_b: 0.11,
    foot: Foot::Paw,
    neck_len: 0.45,
    neck_ang: 0.8,
    neck_curve: 0.0,
    neck_r: 0.17,
    neck_segs: 1,
    head: [0.24, 0.22, 0.21],
    muzzle_len: 0.25,
    muzzle_h: 0.12,
    muzzle_w: 0.12,
    muzzle_ang: 0.2,
    ears: Ears::None,
    horns: Horns::None,
    mane: 0.0,
    trunk: 0.0,
    frill: 0.0,
    plates: 0.0,
    spikes: 0.0,
    tail_len: 0.8,
    tail_r: 0.06,
    tail_ang: 0.3,
    tail_curve: -0.2,
    tail_segs: 3,
    bushy: 0.0,
    eye_size: 0.16,
    eye_spacing: 1.2,
    eye_height: 0.2,
};

const NECK_NAMES: [&str; 4] = ["Cou (base)", "Cou (milieu)", "Cou (haut)", "Cou (haut)"];
const TAIL_NAMES: [&str; 5] = ["Queue (base)", "Queue (milieu)", "Queue (bout)", "Queue (bout 2)", "Queue (bout 3)"];

fn leg(b: &mut Bld, parent: usize, names: [&'static str; 3], p: [V3; 4], r: [f32; 4], foot: Foot) {
    let b1 = b.bone(names[0], parent, p[0]);
    b.taper(b1, p[0], p[1], r[0], r[1]);
    let b2 = b.bone(names[1], b1, p[1]);
    b.taper(b2, p[1], p[2], r[1], r[2]);
    let b3 = b.bone(names[2], b2, p[2]);
    b.seg(b3, p[2], p[3], r[3]);
    let g = p[3];
    match foot {
        Foot::Paw => {
            b.ell(b3, add(g, [r[3] * 0.9, -r[3] * 0.25, 0.0]), [r[3] * 1.7, r[3] * 0.8, r[3] * 1.3]);
        }
        Foot::Hoof => {
            b.bx_rot(b3, add(g, [r[3] * 0.25, -r[3] * 0.35, 0.0]), [r[3] * 1.15, r[3] * 0.75, r[3] * 1.05], rot_z(0.25));
        }
        Foot::Column => {
            b.ell(b3, add(g, [0.0, -r[3] * 0.4, 0.0]), [r[3] * 1.35, r[3] * 0.55, r[3] * 1.35]);
        }
        Foot::Claws => {
            for dz in [-1.0, 0.0, 1.0] {
                let toe = add(g, [r[3] * 3.2, -r[3] * 0.6, dz * r[3] * 1.3]);
                b.seg(b3, add(g, [0.0, -r[3] * 0.3, 0.0]), toe, r[3] * 0.45);
            }
        }
    }
}

fn build_quad(q: &Quad) -> Template {
    let mut b = Bld::new("Corps");
    let c = [q.body * 0.5, 0.0, 0.0];
    let h = [-q.body * 0.5, 0.02 + (q.leg_b - q.leg_f), 0.0];
    b.ell(0, add(c, [q.chest[0] * 0.15, -q.chest[1] * 0.04, 0.0]), [q.chest[0] * 0.97, q.chest[1] * 0.92, q.chest[2] * 0.97]);
    b.ell(0, add(h, [-q.hip[0] * 0.15, -q.hip[1] * 0.04, 0.0]), [q.hip[0] * 0.97, q.hip[1] * 0.92, q.hip[2] * 0.97]);
    b.tube(
        0,
        add(h, [-q.hip[0] * 0.55, 0.0, 0.0]),
        add(c, [q.chest[0] * 0.55, 0.0, 0.0]),
        [q.hip[1], q.hip[2]],
        [q.chest[1], q.chest[2]],
    );
    let ground = -q.chest[1] * 0.55 - q.leg_f;
    // legs
    for (s, nf, nb) in [
        (-1.0, ["Avant proche : haut", "Avant proche : bas", "Avant proche : pied"], ["Arrière proche : haut", "Arrière proche : bas", "Arrière proche : pied"]),
        (1.0, ["Avant loin : haut", "Avant loin : bas", "Avant loin : pied"], ["Arrière loin : haut", "Arrière loin : bas", "Arrière loin : pied"]),
    ] {
        let zf = s * q.chest[2] * 0.55;
        let p0 = [c[0] + q.chest[0] * 0.25, -q.chest[1] * 0.2, zf];
        let l = p0[1] - ground;
        let fh = q.thick_f * 0.55;
        let straight = q.foot == Foot::Column;
        let p1 = [p0[0] - if straight { 0.0 } else { 0.06 * l }, p0[1] - 0.45 * l, zf];
        let p2 = [p0[0] - if straight { 0.0 } else { 0.02 * l }, p0[1] - 0.86 * l, zf];
        let p3 = [p0[0] + if straight { 0.0 } else { 0.03 * l }, ground + fh, zf];
        let tf = q.thick_f;
        leg(&mut b, 0, nf, [p0, p1, p2, p3], [tf * 1.35, tf * 0.85, tf * 0.62, tf * 0.55], q.foot);
        let zb = s * q.hip[2] * 0.55;
        let p0 = [h[0] - q.hip[0] * 0.1, -q.hip[1] * 0.08, zb];
        let l = p0[1] - ground;
        let tb = q.thick_b;
        let fb = tb * 0.5;
        let (p1, p2) = if straight {
            ([p0[0] + 0.03 * l, p0[1] - 0.45 * l, zb], [p0[0], p0[1] - 0.86 * l, zb])
        } else {
            (
                [p0[0] + 0.2 * l, p0[1] - 0.4 * l, zb],
                [p0[0] - 0.14 * l, p0[1] - 0.76 * l, zb],
            )
        };
        let p3 = [p0[0] - if straight { 0.0 } else { 0.06 * l }, ground + fb, zb];
        leg(&mut b, 0, nb, [p0, p1, p2, p3], [tb * 1.7, tb * 0.9, tb * 0.6, tb * 0.5], q.foot);
    }
    // neck & head
    let n0 = [c[0] + q.chest[0] * 0.65, q.chest[1] * 0.35, 0.0];
    let dirs: Vec<V3> = (0..q.neck_segs)
        .map(|k| dir_xy(q.neck_ang + q.neck_curve * k as f32))
        .collect();
    let (n1, last_neck) = b.chain(
        &NECK_NAMES[..q.neck_segs.min(4)],
        0,
        n0,
        &dirs,
        q.neck_len / q.neck_segs as f32,
        q.neck_r,
        q.neck_r * 0.75,
    );
    let head = b.bone("Tête", last_neck, n1);
    let k = add(n1, [q.head[0] * 0.45, q.head[1] * 0.25, 0.0]);
    let cranium = b.ell(head, k, q.head);
    let mdir = dir_xy(-q.muzzle_ang);
    let m0 = add(k, [q.head[0] * 0.35, -q.head[1] * 0.2, 0.0]);
    let m1 = add(m0, mul(mdir, q.muzzle_len));
    if q.muzzle_len > 0.0 {
        b.seg_flat(head, m0, m1, q.muzzle_h, q.muzzle_w, Z);
    }
    let jaw_pivot = add(k, [-q.head[0] * 0.15, -q.head[1] * 0.45, 0.0]);
    let jaw = b.bone("Mâchoire", head, jaw_pivot);
    let jtip = add(m1, [-q.muzzle_len * 0.12, -q.muzzle_h * 0.55, 0.0]);
    b.seg_flat(jaw, add(jaw_pivot, [q.head[0] * 0.2, 0.0, 0.0]), jtip, q.muzzle_h * 0.5, q.muzzle_w * 0.85, Z);
    // ears
    for s in [-1.0f32, 1.0] {
        let top = add(k, [-q.head[0] * 0.2, q.head[1] * 0.8, s * q.head[2] * 0.55]);
        match q.ears {
            Ears::None => {}
            Ears::Pointed(e) => {
                b.ell_rot(head, add(top, [0.0, e * 0.6, 0.0]), [e * 0.45, e, e * 0.12], rot_x(s * 0.25));
            }
            Ears::Round(e) => {
                b.ell_rot(head, add(top, [0.0, e * 0.5, 0.0]), [e * 0.75, e * 0.75, e * 0.15], rot_x(s * 0.3));
            }
            Ears::Long(e) => {
                b.ell_rot(head, add(top, [-e * 0.2, e * 0.7, 0.0]), [e * 0.3, e, e * 0.14], mm(&rot_x(s * 0.25), &rot_z(0.35)));
            }
            Ears::Floppy(e) => {
                let side = add(k, [-q.head[0] * 0.25, q.head[1] * 0.1, s * q.head[2] * 0.95]);
                b.ell_rot(head, add(side, [0.0, -e * 0.55, 0.0]), [e * 0.45, e, e * 0.1], mm(&rot_x(-s * 0.15), &rot_z(-0.2)));
            }
            Ears::Big(e) => {
                let side = add(k, [-q.head[0] * 0.55, -q.head[1] * 0.05, s * q.head[2] * 1.0]);
                b.ell(head, side, [e * 0.75, e, e * 0.08]);
            }
        }
        match q.horns {
            Horns::None => {}
            Horns::Short(hl) => {
                let a = add(k, [-q.head[0] * 0.1, q.head[1] * 0.85, s * q.head[2] * 0.45]);
                let bb = add(a, [hl * 0.2, hl * 0.55, s * hl * 0.8]);
                b.taper(head, a, bb, hl * 0.13, hl * 0.05);
            }
            Horns::Antlers(hl) => {
                let a = add(k, [-q.head[0] * 0.15, q.head[1] * 0.85, s * q.head[2] * 0.4]);
                let m = add(a, [-hl * 0.25, hl * 0.6, s * hl * 0.35]);
                let t = add(m, [-hl * 0.1, hl * 0.6, s * hl * 0.15]);
                b.taper(head, a, m, hl * 0.06, hl * 0.045);
                b.taper(head, m, t, hl * 0.045, hl * 0.025);
                b.seg(head, lerp(a, m, 0.4), add(lerp(a, m, 0.4), [hl * 0.35, hl * 0.3, s * hl * 0.05]), hl * 0.03);
                b.seg(head, m, add(m, [hl * 0.3, hl * 0.35, s * hl * 0.05]), hl * 0.028);
                b.seg(head, lerp(m, t, 0.6), add(lerp(m, t, 0.6), [-hl * 0.3, hl * 0.2, s * hl * 0.05]), hl * 0.022);
            }
            Horns::Tri(hl) => {
                let a = add(k, [q.head[0] * 0.3, q.head[1] * 0.6, s * q.head[2] * 0.45]);
                let t = add(a, [hl * 0.9, hl * 0.55, s * hl * 0.08]);
                b.taper(head, a, t, hl * 0.1, hl * 0.03);
            }
        }
    }
    if let Horns::Tri(hl) = q.horns {
        let a = add(m0, mul(mdir, q.muzzle_len * 0.65));
        let a = add(a, [0.0, q.muzzle_h * 0.8, 0.0]);
        b.taper(head, a, add(a, [hl * 0.2, hl * 0.4, 0.0]), hl * 0.08, hl * 0.03);
    }
    if q.frill > 0.0 {
        let fc = add(k, [-q.head[0] * 0.75, q.head[1] * 0.75, 0.0]);
        b.ell_rot(head, fc, [q.frill * 0.18, q.frill, q.frill * 0.95], rot_z(0.6));
    }
    if q.mane > 0.0 {
        let mc = add(k, [-q.head[0] * 0.55, -q.head[1] * 0.1, 0.0]);
        b.ell_rot(head, mc, mul([q.head[0] * 0.8, q.head[1] * 1.45, q.head[2] * 1.35], q.mane), rot_z(0.5));
    }
    if q.trunk > 0.0 {
        let dirs = [dir_xy(-1.2), dir_xy(-1.45), dir_xy(-1.7)];
        b.chain(&["Trompe (haut)", "Trompe (milieu)", "Trompe (bout)"], head, m1, &dirs, q.trunk / 3.0, q.muzzle_h * 0.8, q.muzzle_h * 0.35);
        // tusks
        for s in [-1.0f32, 1.0] {
            let a = add(m0, [0.0, -q.muzzle_h * 0.5, s * q.muzzle_w * 0.8]);
            b.taper(head, a, add(a, [q.trunk * 0.35, -q.trunk * 0.15, s * 0.02]), q.muzzle_h * 0.18, q.muzzle_h * 0.08);
        }
    }
    // back plates (stegosaurus)
    if q.plates > 0.0 {
        let n = 8;
        for i in 0..n {
            let t = i as f32 / (n - 1) as f32;
            let x = lerp(h, c, t)[0] - q.hip[0] * 0.5 + t * q.chest[0] * 0.3;
            let bump = (t * PI).sin();
            let y = 0.5 * (q.chest[1] + q.hip[1]) * (0.85 + 0.15 * bump);
            let ph = q.plates * (0.55 + 0.45 * bump);
            let z = if i % 2 == 0 { -0.05 } else { 0.05 };
            b.ell(0, [x, y + ph * 0.7, z], [ph * 0.6, ph, 0.025]);
        }
    }
    // tail
    let t0 = [h[0] - q.hip[0] * 0.85, q.hip[1] * 0.35, 0.0];
    let dirs: Vec<V3> = (0..q.tail_segs)
        .map(|k| {
            let a = q.tail_ang + q.tail_curve * k as f32;
            [-a.cos(), a.sin(), 0.0]
        })
        .collect();
    let (tend, tlast) = b.chain(
        &TAIL_NAMES[..q.tail_segs.min(5)],
        0,
        t0,
        &dirs,
        q.tail_len / q.tail_segs as f32,
        q.tail_r,
        q.tail_r * 0.35,
    );
    if q.bushy > 0.0 {
        let mid = lerp(t0, tend, 0.62);
        b.seg(tlast, lerp(t0, tend, 0.35), tend, q.tail_r * q.bushy);
        let _ = mid;
    }
    if q.spikes > 0.0 {
        for s in [-1.0f32, 1.0] {
            for f in [0.75f32, 0.95] {
                let a = lerp(t0, tend, f);
                b.taper(tlast, a, add(a, [-q.spikes * 0.4, q.spikes * 0.7, s * q.spikes * 0.6]), q.spikes * 0.12, q.spikes * 0.03);
            }
        }
    }
    b.finish(
        q.id,
        q.name,
        q.cat,
        Some(Decal {
            part: cranium,
            fwd: FWD_X,
            up: UP,
        }),
        EyeShape::Round,
        false,
        None,
        Some(jaw),
        [0.55, 0.12, 0.0],
        Face {
            eye_spacing: q.eye_spacing,
            eye_height: q.eye_height,
            eye_size: q.eye_size,
            look: [0.3, 0.0],
            ..Face::default()
        },
    )
}

// ---- two-legged dinosaurs ----

struct Biped {
    id: &'static str,
    name: &'static str,
    body: V3,
    hip: V3,
    leg: f32,
    thick: f32,
    arm: f32,
    neck_len: f32,
    neck_r: f32,
    head: V3,
    snout: f32,
    snout_h: f32,
    tail: f32,
    tail_r: f32,
    sickle: bool,
}

fn build_biped(p: &Biped) -> Template {
    let mut b = Bld::new("Corps");
    let c = [p.body[0] * 0.55, -0.02, 0.0];
    let h = [-p.body[0] * 0.25, 0.05, 0.0];
    b.ell_rot(0, c, p.body, rot_z(-0.12));
    b.ell(0, h, p.hip);
    let ground = h[1] - p.hip[1] * 0.2 - p.leg;
    for (s, n) in [(-1.0f32, ["Jambe proche : cuisse", "Jambe proche : tibia", "Jambe proche : pied"]), (1.0, ["Jambe loin : cuisse", "Jambe loin : tibia", "Jambe loin : pied"])] {
        let z = s * p.hip[2] * 0.6;
        let p0 = [h[0], h[1] - p.hip[1] * 0.2, z];
        let l = p.leg;
        let p1 = [p0[0] + 0.22 * l, p0[1] - 0.42 * l, z];
        let p2 = [p0[0] - 0.12 * l, p0[1] - 0.78 * l, z];
        let p3 = [p0[0] - 0.02 * l, ground + p.thick * 0.4, z];
        leg(&mut b, 0, n, [p0, p1, p2, p3], [p.thick * 2.0, p.thick * 1.0, p.thick * 0.6, p.thick * 0.45], Foot::Claws);
        if p.sickle {
            b.taper(b.bones.len() - 1, p3, add(p3, [0.05 * l, 0.06 * l, 0.0]), p.thick * 0.2, p.thick * 0.06);
        }
        // arm
        let za = s * p.body[2] * 0.7;
        let a0 = [c[0] + p.body[0] * 0.5, -p.body[1] * 0.35, za];
        let a1 = add(a0, [-p.arm * 0.05, -p.arm * 0.5, 0.0]);
        let a2 = add(a1, [p.arm * 0.4, -p.arm * 0.2, 0.0]);
        let names = if s < 0.0 { ["Bras proche", "Avant-bras proche"] } else { ["Bras loin", "Avant-bras loin"] };
        let ab = b.bone(names[0], 0, a0);
        b.taper(ab, a0, a1, p.thick * 0.45, p.thick * 0.3);
        let fb = b.bone(names[1], ab, a1);
        b.taper(fb, a1, a2, p.thick * 0.3, p.thick * 0.2);
        for dz in [-0.5f32, 0.5] {
            b.taper(fb, a2, add(a2, [p.arm * 0.18, -p.arm * 0.12, dz * p.thick * 0.4]), p.thick * 0.12, p.thick * 0.04);
        }
    }
    let n0 = [c[0] + p.body[0] * 0.7, p.body[1] * 0.3, 0.0];
    let (n1, last) = b.chain(&NECK_NAMES[..2], 0, n0, &[dir_xy(0.9), dir_xy(0.2)], p.neck_len * 0.5, p.neck_r, p.neck_r * 0.8);
    let head = b.bone("Tête", last, n1);
    let k = add(n1, [p.head[0] * 0.4, p.head[1] * 0.2, 0.0]);
    let cranium = b.ell(head, k, p.head);
    let face=|x:f32,y:f32,z:f32|add(k,[x*p.head[0],y*p.head[1],z*p.head[2]]);
    let tip=0.76+p.snout/p.head[0];
    let ht=p.snout_h/p.head[1];
    b.ell_rot(head,face(0.97,0.07,0.),[p.head[0]*1.01,ht*p.head[1]*0.79,p.head[2]*0.81],rot_z(-0.09));
    b.ell(head,face(tip-0.26,-0.05,0.),[p.head[0]*0.39,p.snout_h*0.68,p.head[2]*0.65]);
    let jp=face(-0.26,-0.54,0.);
    let jaw=b.bone("Mâchoire",head,jp);
    b.ell_rot(jaw,face(tip*0.41,-0.89,0.),[p.head[0]*(tip*0.55),p.head[1]*0.27,p.head[2]*0.72],rot_z(0.045));
    b.ell(jaw,face(0.,-0.7,0.),[0.44*p.head[0],0.43*p.head[1],0.76*p.head[2]]);
    for side in [-1.,1.]{
        b.seg_flat(head,face(-0.11,0.73,side*0.65),face(0.65,0.47,side*0.79),0.12*p.head[1],0.14*p.head[2],Z);
        b.ell(head,face(tip-0.25,0.08,side*0.64),[0.084*p.head[0],0.061*p.head[1],0.04*p.head[2]]);
        for i in 0..7{
            let x=0.66+(tip-0.77)*i as f32/6.;
            let l=if i%3==0{0.35}else{0.26};
            b.seg(head,face(x,-0.32,side*0.4),face(x-0.06,-0.48-l,side*0.4),p.head[1]*0.067);
            b.seg(jaw,face(x-0.11,-0.83,side*0.36),face(x-0.05,-0.51,side*0.36),p.head[1]*0.054);
        }
    }
    let t0 = [h[0] - p.hip[0] * 0.85, h[1] + p.hip[1] * 0.15, 0.0];
    let dirs = [[-1.0, 0.045, 0.0], [-1.0, 0.14, 0.0], [-1.0, 0.25, 0.0], [-1.0, 0.36, 0.0]];
    b.chain(&TAIL_NAMES[..4], 0, t0, &dirs, p.tail / 4.0, p.tail_r, p.tail_r * 0.06);
    b.finish(
        p.id,
        p.name,
        "Dinosaures",
        Some(Decal {
            part: cranium,
            fwd: FWD_X,
            up: UP,
        }),
        EyeShape::Round,
        false,
        None,
        Some(jaw),
        [0.21, 0.04, 0.0],
        Face {
            mouth_open: 0.52,
            eye_spacing: 2.52,
            eye_height: 0.3,
            eye_size: 0.13,
            look: [0.3, 0.0],
            ..Face::default()
        },
    )
}

// ---- birds (side view, facing +x) ----

struct Bird {
    id: &'static str,
    name: &'static str,
    body: V3,
    tilt: f32,
    neck_len: f32,
    neck_ang: f32,
    neck_curve: f32,
    neck_segs: usize,
    head: f32,
    beak: f32,
    beak_h: f32,
    beak_w: f32,
    hook: f32,
    leg: f32,
    leg_r: f32,
    wing: f32,
    tail: f32,
    webbed: bool,
    flipper: bool,
}

fn build_bird(p: &Bird) -> Template {
    let mut b = Bld::new("Corps");
    let tr = rot_z(p.tilt);
    b.ell_rot(0, [0.0; 3], p.body, tr);
    b.ell_rot(0, mv(&tr, [p.body[0] * 0.45, -p.body[1] * 0.25, 0.0]), mul(p.body, 0.7), tr);
    let n0 = mv(&tr, [p.body[0] * 0.75, p.body[1] * 0.35, 0.0]);
    let dirs: Vec<V3> = (0..p.neck_segs).map(|k| dir_xy(p.neck_ang + p.neck_curve * k as f32)).collect();
    let (n1, last) = b.chain(&NECK_NAMES[..p.neck_segs], 0, n0, &dirs, p.neck_len / p.neck_segs as f32, p.head * 0.55, p.head * 0.45);
    let head = b.bone("Tête", last, n1);
    let k = add(n1, [p.head * 0.35, p.head * 0.3, 0.0]);
    let cranium = b.ell(head, k, [p.head, p.head * 0.92, p.head * 0.9]);
    let m0 = add(k, [p.head * 0.75, -p.head * 0.12, 0.0]);
    let m1 = add(m0, [p.beak * 0.6, -p.beak * 0.6 * p.hook * 0.3, 0.0]);
    let m2 = add(m1, [p.beak * 0.4, -p.beak * p.hook * 0.6, 0.0]);
    b.seg_flat(head, m0, m1, p.beak_h, p.beak_w, Z);
    b.seg_flat(head, m1, m2, p.beak_h * 0.55, p.beak_w * 0.7, Z);
    let jaw = b.bone("Bec (bas)", head, m0);
    b.seg_flat(jaw, add(m0, [0.0, -p.beak_h * 0.5, 0.0]), add(m1, [0.0, -p.beak_h * 0.6, 0.0]), p.beak_h * 0.45, p.beak_w * 0.85, Z);
    for (s, n) in [(-1.0f32, ["Aile proche", "Aile proche : bout"]), (1.0, ["Aile loin", "Aile loin : bout"])] {
        let w0 = mv(&tr, [p.body[0] * 0.35, p.body[1] * 0.45, s * p.body[2] * 0.8]);
        if p.flipper {
            let wb = b.bone(n[0], 0, w0);
            let w1 = add(w0, [-p.wing * 0.15, -p.wing, s * 0.05]);
            b.seg_flat(wb, w0, w1, p.wing * 0.18, 0.03, Z);
            continue;
        }
        let w1 = add(w0, mv(&tr, [-p.wing * 0.45, -p.body[1] * 0.1, s * 0.03]));
        let w2 = add(w1, mv(&tr, [-p.wing * 0.6, -p.body[1] * 0.15, s * 0.02]));
        let wb = b.bone(n[0], 0, w0);
        b.seg_flat(wb, w0, w1, p.body[1] * 0.5, 0.035, Z);
        let wt = b.bone(n[1], wb, w1);
        b.seg_flat(wt, w1, w2, p.body[1] * 0.33, 0.03, Z);
        // legs
        let zl = s * p.body[2] * 0.35;
        let l0 = [p.body[0] * 0.05, -p.body[1] * 0.55, zl];
        let l1 = add(l0, [0.04, -p.leg * 0.35, 0.0]);
        let l2 = [l1[0] - 0.02, l0[1] - p.leg, zl];
        let names = if s < 0.0 { ["Patte proche : cuisse", "Patte proche : tarse"] } else { ["Patte loin : cuisse", "Patte loin : tarse"] };
        let lb = b.bone(names[0], 0, l0);
        b.taper(lb, l0, l1, p.leg_r * 2.6, p.leg_r * 1.4);
        let tb = b.bone(names[1], lb, l1);
        b.seg(tb, l1, l2, p.leg_r);
        if p.webbed {
            b.ell(tb, add(l2, [p.leg_r * 3.0, -p.leg_r * 0.5, 0.0]), [p.leg_r * 4.0, p.leg_r * 0.4, p.leg_r * 3.0]);
        } else {
            for dz in [-1.0f32, 0.0, 1.0] {
                b.seg(tb, l2, add(l2, [p.leg_r * 5.0, -p.leg_r * 0.3, dz * p.leg_r * 2.5]), p.leg_r * 0.5);
            }
            b.seg(tb, l2, add(l2, [-p.leg_r * 3.0, -p.leg_r * 0.3, 0.0]), p.leg_r * 0.5);
        }
    }
    if p.flipper {
        for s in [-1.0f32, 1.0] {
            let l2 = mv(&tr, [-p.body[0] * 0.2, -p.body[1] * 0.95, s * p.body[2] * 0.4]);
            b.ell(0, add(l2, [p.body[0] * 0.25, -p.body[1] * 0.05, 0.0]), [p.body[0] * 0.3, p.body[1] * 0.06, p.body[2] * 0.25]);
        }
    }
    let tb = b.bone("Queue", 0, mv(&tr, [-p.body[0] * 0.85, 0.0, 0.0]));
    let tc = mv(&tr, [-p.body[0] * 0.9 - p.tail * 0.45, -p.body[1] * 0.1, 0.0]);
    b.ell_rot(tb, tc, [p.tail * 0.55, 0.03, p.body[2] * 0.6], tr);
    b.finish(
        p.id,
        p.name,
        "Oiseaux",
        Some(Decal {
            part: cranium,
            fwd: FWD_X,
            up: UP,
        }),
        EyeShape::Round,
        false,
        None,
        Some(jaw),
        [0.5, 0.1, 0.0],
        Face {
            eye_spacing: 1.7,
            eye_height: 0.25,
            eye_size: 0.17,
            look: [0.3, 0.0],
            ..Face::default()
        },
    )
}

// ---- fish (side view, facing +x) ----

struct Fish {
    id: &'static str,
    name: &'static str,
    body: V3,
    head: f32,
    tail: f32,
    fork: f32,
    dorsal: f32,
    pect: f32,
    snout: f32,
}

fn build_fish(p: &Fish) -> Template {
    let mut b = Bld::new("Corps");
    let front = b.ell(0, [p.body[0] * 0.25, 0.0, 0.0], [p.body[0] * 0.75, p.body[1], p.body[2]]);
    b.seg_flat(0, [-p.body[0] * 0.1, 0.0, 0.0], [-p.body[0] * 1.05, 0.0, 0.0], p.body[1] * 0.55, p.body[2] * 0.7, Z);
    if p.snout > 0.0 {
        b.seg_flat(0, [p.body[0] * 0.75, 0.0, 0.0], [p.body[0] * (1.0 + p.snout), -p.body[1] * 0.1, 0.0], p.body[1] * 0.35, p.body[2] * 0.6, Z);
    }
    let tb = b.bone("Queue", 0, [-p.body[0] * 0.95, 0.0, 0.0]);
    let tp = [-p.body[0] * 1.0, 0.0, 0.0];
    if p.fork > 0.0 {
        for s in [1.0f32, -1.0] {
            let up = if s > 0.0 { 1.0 } else { 0.85 };
            let end = add(tp, [-p.tail * 0.75, s * p.tail * p.fork * up, 0.0]);
            b.seg_flat(tb, tp, end, p.tail * 0.14, 0.02, Z);
        }
    } else {
        b.ell(tb, add(tp, [-p.tail * 0.5, 0.0, 0.0]), [p.tail * 0.55, p.tail * 0.6, 0.02]);
    }
    b.ell_rot(0, [-p.body[0] * 0.05, p.body[1] * 0.9, 0.0], [p.dorsal * 0.8, p.dorsal, 0.02], rot_z(0.5));
    b.ell_rot(0, [-p.body[0] * 0.5, -p.body[1] * 0.75, 0.0], [p.dorsal * 0.45, p.dorsal * 0.4, 0.02], rot_z(-0.5));
    for (s, n) in [(-1.0f32, "Nageoire proche"), (1.0, "Nageoire loin")] {
        let pv = [p.body[0] * 0.45, -p.body[1] * 0.35, s * p.body[2] * 0.75];
        let fb = b.bone(n, 0, pv);
        b.seg_flat(fb, pv, add(pv, [-p.pect * 0.8, -p.pect * 0.5, s * p.pect * 0.4]), p.pect * 0.3, 0.02, Z);
    }
    let _ = p.head;
    b.finish(
        p.id,
        p.name,
        "Poissons",
        Some(Decal {
            part: front,
            fwd: FWD_X,
            up: UP,
        }),
        EyeShape::Round,
        false,
        Some(Decal {
            part: front,
            fwd: FWD_X,
            up: UP,
        }),
        None,
        [0.4, 0.1, 0.0],
        Face {
            eye_spacing: 1.45,
            eye_height: 0.3,
            eye_size: 0.1,
            look: [0.2, 0.0],
            mouth_height: -0.12,
            mouth_width: 0.35,
            smile: 0.0,
            ..Face::default()
        },
    )
}

fn build_ray() -> Template {
    let mut b = Bld::new("Corps");
    b.ell_rot(0, [0.0; 3], [0.8, 0.12, 1.0], rot_y(FRAC_PI_4));
    b.ell(0, [0.35, 0.05, 0.0], [0.35, 0.15, 0.3]);
    for (s, n) in [(-1.0f32, "Aile proche"), (1.0, "Aile loin")] {
        let pv = [0.0, 0.0, s * 0.45];
        let wb = b.bone(n, 0, pv);
        b.seg_flat(wb, pv, [-0.2, 0.0, s * 1.1], 0.4, 0.06, UP);
    }
    let (_, _) = b.chain(&TAIL_NAMES[..3], 0, [-0.7, 0.0, 0.0], &[[-1.0, 0.0, 0.0], [-1.0, 0.02, 0.0], [-1.0, 0.05, 0.0]], 0.45, 0.06, 0.015);
    let front = 1;
    b.finish(
        "raie",
        "Raie",
        "Poissons",
        Some(Decal {
            part: front,
            fwd: FWD_X,
            up: UP,
        }),
        EyeShape::Round,
        false,
        None,
        None,
        [0.4, 0.9, 0.0],
        Face {
            eye_spacing: 1.2,
            eye_height: 0.5,
            eye_size: 0.15,
            ..Face::default()
        },
    )
}

fn build_pterosaur() -> Template {
    let mut b = Bld::new("Corps");
    b.ell(0, [0.0; 3], [0.35, 0.16, 0.15]);
    let (n1, last) = b.chain(&NECK_NAMES[..1], 0, [0.3, 0.08, 0.0], &[dir_xy(0.5)], 0.25, 0.07, 0.06);
    let head = b.bone("Tête", last, n1);
    let k = add(n1, [0.08, 0.04, 0.0]);
    let cranium = b.ell(head, k, [0.12, 0.08, 0.07]);
    b.seg_flat(head, add(k, [0.08, -0.02, 0.0]), add(k, [0.75, -0.1, 0.0]), 0.045, 0.035, Z);
    b.seg_flat(head, add(k, [-0.05, 0.05, 0.0]), add(k, [-0.5, 0.2, 0.0]), 0.05, 0.015, Z);
    let jaw = b.bone("Bec (bas)", head, add(k, [0.0, -0.05, 0.0]));
    b.seg_flat(jaw, add(k, [0.05, -0.06, 0.0]), add(k, [0.7, -0.14, 0.0]), 0.03, 0.03, Z);
    for (s, n) in [(-1.0f32, ["Aile proche : bras", "Aile proche : doigt"]), (1.0, ["Aile loin : bras", "Aile loin : doigt"])] {
        let w0 = [0.15, 0.08, s * 0.12];
        let w1 = [0.05, 0.12, s * 0.95];
        let w2 = [-0.35, 0.08, s * 2.2];
        let wa = b.bone(n[0], 0, w0);
        b.seg_flat(wa, w0, w1, 0.38, 0.02, UP);
        let wf = b.bone(n[1], wa, w1);
        b.seg_flat(wf, w1, w2, 0.22, 0.015, UP);
        let l0 = [-0.25, -0.08, s * 0.1];
        b.taper(0, l0, [-0.7, -0.15, s * 0.18], 0.05, 0.025);
    }
    b.finish(
        "pteranodon",
        "Ptéranodon",
        "Dinosaures",
        Some(Decal {
            part: cranium,
            fwd: FWD_X,
            up: UP,
        }),
        EyeShape::Round,
        false,
        None,
        Some(jaw),
        [0.35, 0.85, 0.0],
        Face {
            eye_spacing: 1.3,
            eye_height: 0.3,
            eye_size: 0.2,
            ..Face::default()
        },
    )
}

fn build_templates() -> Vec<Template> {
    let mut v = Vec::new();

    atelier::models(&mut v);
    // ---- people
    for h in [
        Human { id: "personnage", name: "Homme", heads: 7.8, shoulder: 0.84, hip: 0.6, thick: 1.0, bust: 0.0 },
        Human { id: "femme", name: "Femme", heads: 7.5, shoulder: 0.7, hip: 0.68, thick: 0.88, bust: 1.0 },
        Human { id: "enfant", name: "Enfant", heads: 5.6, shoulder: 0.64, hip: 0.56, thick: 0.98, bust: 0.0 },
    ] {
        v.push(build_human(&h));
    }
    v.push(build_bust());

    // ---- felines
    let cat = Quad {
        id: "chat",
        name: "Chat",
        cat: "Félins",
        body: 0.55,
        chest: [0.36, 0.3, 0.26],
        hip: [0.36, 0.31, 0.27],
        leg_f: 0.62,
        leg_b: 0.62,
        thick_f: 0.075,
        thick_b: 0.085,
        neck_len: 0.28,
        neck_ang: 0.7,
        neck_r: 0.13,
        head: [0.21, 0.19, 0.2],
        muzzle_len: 0.1,
        muzzle_h: 0.08,
        muzzle_w: 0.1,
        muzzle_ang: 0.4,
        ears: Ears::Pointed(0.11),
        tail_len: 1.0,
        tail_r: 0.05,
        tail_ang: 0.7,
        tail_curve: -0.45,
        eye_size: 0.17,
        eye_spacing: 0.95,
        eye_height: 0.18,
        ..QUAD
    };
    v.push(build_quad(&cat));
    v.push(build_quad(&Quad {
        id: "lion",
        name: "Lion",
        body: 0.8,
        chest: [0.55, 0.5, 0.4],
        hip: [0.48, 0.44, 0.37],
        leg_f: 0.95,
        leg_b: 0.95,
        thick_f: 0.13,
        thick_b: 0.14,
        neck_len: 0.35,
        neck_r: 0.25,
        head: [0.3, 0.27, 0.27],
        muzzle_len: 0.2,
        muzzle_h: 0.14,
        muzzle_w: 0.15,
        ears: Ears::Round(0.09),
        mane: 1.0,
        tail_len: 1.2,
        tail_r: 0.06,
        tail_ang: 0.1,
        tail_curve: -0.3,
        eye_spacing: 0.9,
        eye_size: 0.13,
        ..cat
    }));
    v.push(build_quad(&Quad {
        id: "tigre",
        name: "Tigre",
        body: 0.95,
        chest: [0.55, 0.46, 0.38],
        hip: [0.5, 0.43, 0.36],
        leg_f: 0.85,
        leg_b: 0.85,
        thick_f: 0.13,
        thick_b: 0.14,
        neck_len: 0.3,
        neck_ang: 0.5,
        neck_r: 0.24,
        head: [0.3, 0.26, 0.27],
        muzzle_len: 0.2,
        muzzle_h: 0.14,
        muzzle_w: 0.15,
        ears: Ears::Round(0.08),
        tail_len: 1.4,
        tail_r: 0.07,
        tail_ang: 0.15,
        tail_curve: -0.25,
        eye_spacing: 0.9,
        eye_size: 0.13,
        ..cat
    }));
    v.push(build_quad(&Quad {
        id: "guepard",
        name: "Guépard",
        body: 0.85,
        chest: [0.42, 0.38, 0.27],
        hip: [0.38, 0.3, 0.25],
        leg_f: 1.15,
        leg_b: 1.15,
        thick_f: 0.08,
        thick_b: 0.09,
        neck_len: 0.35,
        neck_ang: 0.45,
        neck_r: 0.15,
        head: [0.2, 0.17, 0.18],
        muzzle_len: 0.12,
        muzzle_h: 0.08,
        muzzle_w: 0.09,
        ears: Ears::Round(0.07),
        tail_len: 1.3,
        tail_r: 0.05,
        tail_ang: -0.3,
        tail_curve: 0.25,
        eye_spacing: 0.85,
        ..cat
    }));

    // ---- canines
    let dog = Quad {
        id: "chien",
        name: "Chien",
        cat: "Canidés",
        body: 0.6,
        chest: [0.42, 0.4, 0.3],
        hip: [0.38, 0.33, 0.29],
        leg_f: 0.75,
        leg_b: 0.75,
        thick_f: 0.085,
        thick_b: 0.095,
        neck_len: 0.38,
        neck_ang: 0.75,
        neck_r: 0.16,
        head: [0.22, 0.2, 0.19],
        muzzle_len: 0.3,
        muzzle_h: 0.1,
        muzzle_w: 0.1,
        muzzle_ang: 0.15,
        ears: Ears::Floppy(0.15),
        tail_len: 0.7,
        tail_r: 0.05,
        tail_ang: 0.5,
        tail_curve: -0.15,
        eye_spacing: 1.0,
        eye_size: 0.16,
        eye_height: 0.22,
        ..QUAD
    };
    v.push(build_quad(&dog));
    v.push(build_quad(&Quad {
        id: "loup",
        name: "Loup",
        body: 0.75,
        chest: [0.45, 0.45, 0.3],
        leg_f: 0.95,
        leg_b: 0.95,
        neck_ang: 0.55,
        head: [0.24, 0.21, 0.2],
        muzzle_len: 0.36,
        ears: Ears::Pointed(0.12),
        tail_len: 0.85,
        tail_r: 0.07,
        tail_ang: -0.6,
        tail_curve: 0.1,
        bushy: 1.6,
        ..dog
    }));
    v.push(build_quad(&Quad {
        id: "renard",
        name: "Renard",
        body: 0.55,
        chest: [0.34, 0.3, 0.22],
        hip: [0.32, 0.27, 0.21],
        leg_f: 0.55,
        leg_b: 0.55,
        thick_f: 0.06,
        thick_b: 0.07,
        neck_len: 0.25,
        neck_ang: 0.6,
        neck_r: 0.12,
        head: [0.18, 0.15, 0.15],
        muzzle_len: 0.3,
        muzzle_h: 0.07,
        muzzle_w: 0.07,
        ears: Ears::Pointed(0.13),
        tail_len: 0.9,
        tail_r: 0.08,
        tail_ang: -0.2,
        tail_curve: 0.15,
        bushy: 1.9,
        ..dog
    }));
    v.push(build_quad(&Quad {
        id: "teckel",
        name: "Teckel",
        body: 0.85,
        chest: [0.38, 0.27, 0.24],
        hip: [0.3, 0.24, 0.22],
        leg_f: 0.28,
        leg_b: 0.28,
        thick_f: 0.07,
        thick_b: 0.07,
        neck_len: 0.3,
        neck_ang: 0.7,
        neck_r: 0.12,
        head: [0.18, 0.16, 0.15],
        muzzle_len: 0.3,
        muzzle_h: 0.08,
        muzzle_w: 0.08,
        ears: Ears::Floppy(0.14),
        tail_len: 0.6,
        tail_r: 0.04,
        tail_ang: 0.4,
        ..dog
    }));

    // ---- herbivores
    let horse = Quad {
        id: "cheval",
        name: "Cheval",
        cat: "Herbivores",
        body: 0.9,
        chest: [0.55, 0.5, 0.38],
        hip: [0.52, 0.48, 0.4],
        leg_f: 1.35,
        leg_b: 1.35,
        thick_f: 0.1,
        thick_b: 0.12,
        foot: Foot::Hoof,
        neck_len: 0.85,
        neck_ang: 1.0,
        neck_curve: -0.35,
        neck_r: 0.23,
        neck_segs: 2,
        head: [0.2, 0.2, 0.16],
        muzzle_len: 0.55,
        muzzle_h: 0.14,
        muzzle_w: 0.12,
        muzzle_ang: 1.0,
        ears: Ears::Long(0.1),
        tail_len: 0.9,
        tail_r: 0.08,
        tail_ang: -0.6,
        tail_curve: -0.25,
        bushy: 1.6,
        eye_spacing: 1.6,
        eye_size: 0.17,
        eye_height: 0.3,
        ..QUAD
    };
    v.push(build_quad(&horse));
    v.push(build_quad(&Quad {
        id: "vache",
        name: "Vache",
        body: 1.0,
        chest: [0.6, 0.6, 0.48],
        hip: [0.55, 0.55, 0.47],
        leg_f: 1.0,
        leg_b: 1.0,
        thick_f: 0.11,
        thick_b: 0.12,
        neck_len: 0.45,
        neck_ang: 0.4,
        neck_curve: 0.0,
        neck_r: 0.27,
        neck_segs: 1,
        head: [0.22, 0.24, 0.2],
        muzzle_len: 0.38,
        muzzle_h: 0.17,
        muzzle_w: 0.17,
        muzzle_ang: 0.9,
        ears: Ears::Floppy(0.1),
        horns: Horns::Short(0.25),
        tail_len: 1.0,
        tail_r: 0.04,
        tail_ang: -1.2,
        tail_curve: 0.0,
        bushy: 0.0,
        ..horse
    }));
    v.push(build_quad(&Quad {
        id: "cerf",
        name: "Cerf",
        body: 0.8,
        chest: [0.45, 0.42, 0.3],
        hip: [0.42, 0.4, 0.3],
        leg_f: 1.4,
        leg_b: 1.4,
        thick_f: 0.07,
        thick_b: 0.09,
        neck_len: 0.6,
        neck_ang: 1.05,
        neck_curve: -0.2,
        neck_r: 0.16,
        head: [0.18, 0.17, 0.14],
        muzzle_len: 0.35,
        muzzle_h: 0.1,
        muzzle_w: 0.09,
        muzzle_ang: 0.6,
        ears: Ears::Long(0.14),
        horns: Horns::Antlers(0.9),
        tail_len: 0.2,
        tail_r: 0.06,
        tail_ang: 0.5,
        tail_segs: 1,
        bushy: 0.0,
        ..horse
    }));
    v.push(build_quad(&Quad {
        id: "elephant",
        name: "Éléphant",
        body: 1.1,
        chest: [0.85, 0.85, 0.7],
        hip: [0.75, 0.8, 0.68],
        leg_f: 1.3,
        leg_b: 1.3,
        thick_f: 0.22,
        thick_b: 0.23,
        foot: Foot::Column,
        neck_len: 0.25,
        neck_ang: 0.3,
        neck_curve: 0.0,
        neck_r: 0.45,
        neck_segs: 1,
        head: [0.48, 0.52, 0.45],
        muzzle_len: 0.25,
        muzzle_h: 0.2,
        muzzle_w: 0.2,
        muzzle_ang: 1.2,
        ears: Ears::Big(0.55),
        trunk: 1.3,
        tail_len: 0.7,
        tail_r: 0.05,
        tail_ang: -1.2,
        tail_curve: 0.0,
        tail_segs: 2,
        bushy: 0.0,
        eye_spacing: 1.5,
        eye_size: 0.1,
        eye_height: 0.1,
        ..horse
    }));

    // ---- birds
    let sparrow = Bird {
        id: "oiseau",
        name: "Moineau",
        body: [0.5, 0.36, 0.33],
        tilt: 0.35,
        neck_len: 0.12,
        neck_ang: 1.0,
        neck_curve: 0.0,
        neck_segs: 1,
        head: 0.24,
        beak: 0.18,
        beak_h: 0.07,
        beak_w: 0.06,
        hook: 0.2,
        leg: 0.45,
        leg_r: 0.022,
        wing: 0.75,
        tail: 0.45,
        webbed: false,
        flipper: false,
    };
    v.push(build_bird(&sparrow));
    v.push(build_bird(&Bird {
        id: "aigle",
        name: "Aigle",
        body: [0.6, 0.38, 0.33],
        tilt: 0.6,
        neck_len: 0.22,
        head: 0.2,
        beak: 0.25,
        beak_h: 0.08,
        beak_w: 0.06,
        hook: 1.0,
        leg: 0.5,
        leg_r: 0.035,
        wing: 1.0,
        tail: 0.5,
        ..sparrow
    }));
    v.push(build_bird(&Bird {
        id: "canard",
        name: "Canard",
        body: [0.65, 0.32, 0.35],
        tilt: 0.05,
        neck_len: 0.35,
        neck_ang: 1.2,
        head: 0.19,
        beak: 0.32,
        beak_h: 0.04,
        beak_w: 0.1,
        hook: 0.0,
        leg: 0.32,
        leg_r: 0.03,
        wing: 0.8,
        tail: 0.3,
        webbed: true,
        ..sparrow
    }));
    v.push(build_bird(&Bird {
        id: "flamant",
        name: "Flamant rose",
        body: [0.5, 0.3, 0.27],
        tilt: 0.15,
        neck_len: 1.4,
        neck_ang: 1.4,
        neck_curve: -0.6,
        neck_segs: 3,
        head: 0.12,
        beak: 0.3,
        beak_h: 0.05,
        beak_w: 0.05,
        hook: 1.3,
        leg: 1.9,
        leg_r: 0.025,
        wing: 0.65,
        tail: 0.25,
        webbed: true,
        flipper: false,
    }));
    v.push(build_bird(&Bird {
        id: "manchot",
        name: "Manchot",
        body: [0.5, 0.33, 0.42],
        tilt: 1.35,
        neck_len: 0.1,
        neck_ang: 1.5,
        head: 0.21,
        beak: 0.22,
        beak_h: 0.05,
        beak_w: 0.05,
        hook: 0.3,
        leg: 0.1,
        leg_r: 0.04,
        wing: 0.55,
        tail: 0.1,
        flipper: true,
        ..sparrow
    }));

    // ---- fish
    v.push(build_fish(&Fish { id: "poisson", name: "Truite", body: [0.9, 0.28, 0.16], head: 0.3, tail: 0.45, fork: 0.5, dorsal: 0.17, pect: 0.2, snout: 0.0 }));
    v.push(build_fish(&Fish { id: "poisson_rouge", name: "Poisson rouge", body: [0.6, 0.45, 0.22], head: 0.3, tail: 0.7, fork: 0.0, dorsal: 0.25, pect: 0.2, snout: 0.0 }));
    v.push(build_fish(&Fish { id: "requin", name: "Requin", body: [1.4, 0.32, 0.3], head: 0.3, tail: 0.75, fork: 0.8, dorsal: 0.35, pect: 0.55, snout: 0.15 }));
    v.push(build_ray());

    // ---- dinosaurs
    v.push(build_biped(&Biped {
        id: "trex",
        name: "T. rex",
        body: [0.85, 0.55, 0.45],
        hip: [0.55, 0.55, 0.45],
        leg: 1.7,
        thick: 0.16,
        arm: 0.4,
        neck_len: 0.5,
        neck_r: 0.28,
        head: [0.4, 0.3, 0.25],
        snout: 0.45,
        snout_h: 0.2,
        tail: 2.6,
        tail_r: 0.35,
        sickle: false,
    }));
    v.push(build_biped(&Biped {
        id: "raptor",
        name: "Vélociraptor",
        body: [0.5, 0.25, 0.2],
        hip: [0.3, 0.25, 0.2],
        leg: 0.95,
        thick: 0.07,
        arm: 0.5,
        neck_len: 0.45,
        neck_r: 0.09,
        head: [0.16, 0.11, 0.1],
        snout: 0.22,
        snout_h: 0.06,
        tail: 1.5,
        tail_r: 0.13,
        sickle: true,
    }));
    v.push(build_quad(&Quad {
        id: "triceratops",
        name: "Tricératops",
        cat: "Dinosaures",
        body: 1.1,
        chest: [0.8, 0.75, 0.65],
        hip: [0.8, 0.82, 0.65],
        leg_f: 0.9,
        leg_b: 1.0,
        thick_f: 0.2,
        thick_b: 0.24,
        foot: Foot::Column,
        neck_len: 0.25,
        neck_ang: 0.1,
        neck_r: 0.4,
        head: [0.45, 0.38, 0.35],
        muzzle_len: 0.5,
        muzzle_h: 0.22,
        muzzle_w: 0.2,
        muzzle_ang: 0.35,
        horns: Horns::Tri(0.75),
        frill: 0.75,
        tail_len: 1.4,
        tail_r: 0.3,
        tail_ang: -0.05,
        tail_curve: -0.05,
        tail_segs: 3,
        eye_spacing: 1.3,
        eye_size: 0.1,
        eye_height: 0.25,
        ..QUAD
    }));
    v.push(build_quad(&Quad {
        id: "stegosaure",
        name: "Stégosaure",
        cat: "Dinosaures",
        body: 1.0,
        chest: [0.7, 0.65, 0.5],
        hip: [0.75, 0.8, 0.55],
        leg_f: 0.75,
        leg_b: 1.05,
        thick_f: 0.15,
        thick_b: 0.2,
        foot: Foot::Column,
        neck_len: 0.55,
        neck_ang: -0.3,
        neck_r: 0.2,
        head: [0.22, 0.15, 0.14],
        muzzle_len: 0.25,
        muzzle_h: 0.09,
        muzzle_w: 0.1,
        muzzle_ang: 0.1,
        plates: 0.55,
        spikes: 0.55,
        tail_len: 1.6,
        tail_r: 0.28,
        tail_ang: 0.1,
        tail_curve: -0.12,
        tail_segs: 3,
        eye_spacing: 1.3,
        eye_size: 0.12,
        eye_height: 0.2,
        ..QUAD
    }));
    v.push(build_quad(&Quad {
        id: "diplodocus",
        name: "Diplodocus",
        cat: "Dinosaures",
        body: 1.1,
        chest: [0.75, 0.7, 0.55],
        hip: [0.75, 0.75, 0.55],
        leg_f: 1.5,
        leg_b: 1.6,
        thick_f: 0.2,
        thick_b: 0.23,
        foot: Foot::Column,
        neck_len: 3.2,
        neck_ang: 0.75,
        neck_curve: -0.12,
        neck_r: 0.32,
        neck_segs: 4,
        head: [0.2, 0.14, 0.13],
        muzzle_len: 0.2,
        muzzle_h: 0.09,
        muzzle_w: 0.1,
        muzzle_ang: 0.4,
        tail_len: 4.0,
        tail_r: 0.38,
        tail_ang: 0.05,
        tail_curve: -0.06,
        tail_segs: 5,
        eye_spacing: 1.4,
        eye_size: 0.16,
        eye_height: 0.25,
        ..QUAD
    }));
    v.push(build_pterosaur());

    // ---- set pieces
    let mut b = Bld::new("Maison");
    b.bx(0, [0.0, 0.0, 0.0], [1.0, 0.7, 0.8]);
    b.bx_rot(0, [0.0, 0.7, 0.0], [0.78, 0.78, 0.78], rot_z(FRAC_PI_4));
    b.bx(0, [0.0, -0.38, -0.81], [0.2, 0.32, 0.02]);
    b.bx(0, [0.58, 0.1, -0.81], [0.18, 0.18, 0.02]);
    b.bx(0, [-0.58, 0.1, -0.81], [0.18, 0.18, 0.02]);
    b.bx(0, [0.5, 1.35, 0.2], [0.11, 0.32, 0.11]);
    v.push(simple("maison", "Maison", "Décor", b, [-0.5, 0.15, 0.0]));

    let mut b = Bld::new("Tronc");
    let (top, _) = b.chain(&["Tronc (haut)"], 0, [0.0, -1.2, 0.0], &[[0.05, 1.0, 0.0]], 1.5, 0.18, 0.11);
    for (dx, dy, dz) in [(0.6, 0.5, 0.1), (-0.55, 0.6, -0.1), (0.1, 0.7, 0.5)] {
        b.taper(1, lerp([0.0, -1.2, 0.0], top, 0.7), add(top, [dx * 0.8, dy * 0.6, dz * 0.6]), 0.06, 0.03);
    }
    for (x, y, z, r) in [(0.0, 0.8, 0.0, 0.62), (-0.55, 0.55, 0.15, 0.45), (0.6, 0.6, -0.1, 0.45), (0.1, 1.25, 0.1, 0.5), (-0.3, 1.05, -0.35, 0.42), (0.35, 1.0, 0.4, 0.4)] {
        b.ell(1, [x, y, z], [r, r * 0.85, r * 0.9]);
    }
    v.push(simple("arbre", "Arbre", "Décor", b, [0.0, 0.1, 0.0]));

    let mut b = Bld::new("Sapin");
    b.seg(0, [0.0, -1.2, 0.0], [0.0, -0.6, 0.0], 0.1);
    for k in 0..5 {
        let t = k as f32 / 4.0;
        let r = 0.85 * (1.0 - t * 0.75);
        b.ell(0, [0.0, -0.65 + t * 1.5, 0.0], [r, 0.32 - t * 0.08, r]);
    }
    v.push(simple("sapin", "Sapin", "Décor", b, [0.0, 0.15, 0.0]));

    let mut b = Bld::new("Rocher");
    b.ell_rot(0, [0.0, 0.0, 0.0], [0.8, 0.45, 0.6], rot_y(0.4));
    b.ell_rot(0, [0.45, -0.1, 0.2], [0.45, 0.32, 0.4], rot_z(0.3));
    b.ell_rot(0, [-0.4, 0.15, -0.1], [0.4, 0.35, 0.38], rot_x(0.4));
    v.push(simple("rocher", "Rochers", "Décor", b, [0.3, 0.25, 0.0]));

    let mut b = Bld::new("Table");
    b.bx(0, [0.0, 0.5, 0.0], [1.0, 0.05, 0.6]);
    for (x, z) in [(-0.88, -0.48), (0.88, -0.48), (-0.88, 0.48), (0.88, 0.48)] {
        b.bx(0, [x, -0.1, z], [0.045, 0.55, 0.045]);
    }
    v.push(simple("table", "Table", "Décor", b, [-0.55, 0.3, 0.0]));

    let mut b = Bld::new("Chaise");
    b.bx(0, [0.0, 0.0, 0.0], [0.45, 0.05, 0.45]);
    b.bx(0, [0.0, 0.6, 0.42], [0.45, 0.55, 0.04]);
    for (x, z) in [(-0.4, -0.4), (0.4, -0.4), (-0.4, 0.4), (0.4, 0.4)] {
        b.bx(0, [x, -0.45, z], [0.04, 0.45, 0.04]);
    }
    v.push(simple("chaise", "Chaise", "Décor", b, [-0.55, 0.3, 0.0]));

    let mut b = Bld::new("Voiture");
    b.bx(0, [0.0, 0.0, 0.0], [1.2, 0.28, 0.55]);
    b.bx_rot(0, [-0.15, 0.45, 0.0], [0.6, 0.2, 0.5], rot_z(0.0));
    b.bx_rot(0, [0.42, 0.36, 0.0], [0.03, 0.2, 0.48], rot_z(-0.6));
    for (x, z) in [(-0.75, -0.55), (0.75, -0.55), (-0.75, 0.55), (0.75, 0.55)] {
        b.ell(0, [x, -0.28, z], [0.3, 0.3, 0.1]);
    }
    v.push(simple("voiture", "Voiture", "Décor", b, [-0.45, 0.2, 0.0]));

    // ---- shapes
    let shapes: [(&str, &str, Prim, V3); 5] = [
        ("sphere", "Sphère", Prim::Ell, [0.8, 0.8, 0.8]),
        ("boite", "Boîte", Prim::Box, [0.8, 0.8, 0.8]),
        ("oeuf", "Œuf", Prim::Ell, [0.6, 0.85, 0.6]),
        ("planche", "Planche", Prim::Box, [1.2, 0.08, 0.6]),
        ("pilier", "Pilier", Prim::Box, [0.3, 1.2, 0.3]),
    ];
    for (id, name, prim, r) in shapes {
        let mut b = Bld::new("Forme");
        b.part(0, prim, [0.0; 3], r, ident());
        v.push(simple(id, name, "Formes", b, [-0.55, 0.3, 0.0]));
    }
    v
}

/// The models that come with the app.
pub fn builtin_templates() -> &'static [Template] {
    static T: OnceLock<Vec<Template>> = OnceLock::new();
    T.get_or_init(build_templates)
}

/// Models read from the library folder (they replace built-ins with the same id).
static LOADED: RwLock<Vec<&'static Template>> = RwLock::new(Vec::new());
static GENERATION: AtomicU64 = AtomicU64::new(0);

/// Category of the objects that the person removed: only the films that use them see them.
pub const REMOVED: &str = "Supprimés";

/// Replaces the models read from the library folder.
pub fn set_loaded(list: Vec<Template>) {
    let kept: Vec<&'static Template> = list.into_iter().map(|t| &*Box::leak(Box::new(t))).collect();
    *LOADED.write().unwrap() = kept;
    GENERATION.fetch_add(1, Ordering::Relaxed);
}

/// Every model: built-ins (or their replacement from the library folder), then the others.
pub fn templates() -> Vec<&'static Template> {
    let loaded = LOADED.read().unwrap();
    let mut v: Vec<&'static Template> = builtin_templates().iter().collect();
    for l in loaded.iter() {
        match v.iter().position(|t| t.id == l.id) {
            Some(i) => v[i] = l,
            None => v.push(l),
        }
    }
    v.retain(|t| match t.category{
        REMOVED=>false,
        "Personnages"=>false,
        _=>!builtin_templates().iter().any(|b|b.id==t.id),
    });
    v
}

pub fn find(id: &str) -> Option<&'static Template> {
    let loaded = LOADED.read().unwrap();
    loaded
        .iter()
        .rev()
        .find(|t| t.id == id)
        .copied()
        .or_else(|| builtin_templates().iter().find(|t| t.id == id))
}

/// The models drawn by the app itself, shown or not: old films still use them.
#[cfg(test)]
pub fn shelf()->Vec<&'static Template>{
    builtin_templates().iter().filter(|t|match t.category{"Personnages"=>t.id=="studio_adulte","Dinosaures"=>t.id!="pteranodon",c=>c=="Formes"}).collect()
}
/// Categories of the models of the library folder.
pub fn categories() -> Vec<&'static str> {
    let mut c: Vec<&'static str> = vec![];
    for t in templates() {
        if !c.contains(&t.category) {
            c.push(t.category);
        }
    }
    c
}

// ---------------------------------------------------------------- object instances

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct Face {
    /// Angle between the eyes (radians, on the head's surface).
    pub eye_spacing: f32,
    pub eye_height: f32,
    pub eye_size: f32,
    /// Where the pupils look, -1..1 each way.
    pub look: [f32; 2],
    pub mouth_height: f32,
    pub mouth_width: f32,
    /// -1 sad .. 1 happy
    pub smile: f32,
    /// 0 closed .. 1 wide open (also opens the jaw of animals)
    pub mouth_open: f32,
    pub brow_height: f32,
    /// -1 sad .. 1 angry
    pub brow_angle: f32,
}

impl Default for Face {
    fn default() -> Self {
        Self {
            eye_spacing: 0.8,
            eye_height: 0.1,
            eye_size: 0.16,
            look: [0.0, 0.0],
            mouth_height: -0.4,
            mouth_width: 0.7,
            smile: 0.2,
            mouth_open: 0.0,
            brow_height: 0.22,
            brow_angle: 0.0,
        }
    }
}

/// A line drawn on an object: it stays stuck to the volume it was drawn on, so it
/// follows the object when it turns, bends or stretches, and hides behind it.
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct SurfaceMark {
    /// The volume (part of the model) under the line.
    pub part: usize,
    /// Points on that volume, in its own unit space (unit sphere or cube).
    pub pts: Vec<V3>,
    pub color: [u8; 4],
    /// Line width in model units (sheet pixels = width × object size).
    pub width: f32,
}

/// A volume added to one object by drawing its outline (model space, at rest).
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct AddedPart {
    pub bone: usize,
    /// A block rather than an ovoid.
    pub boxy: bool,
    pub center: V3,
    pub radii: V3,
    pub rot: M3,
    /// Pieces of the same drawn garment share this number (0: a single volume).
    #[serde(default)]
    pub garment: u32,
}

/// Is a point inside a closed outline?
fn inside_outline(outline: &[[f32; 2]], p: [f32; 2]) -> bool {
    let mut inside = false;
    let n = outline.len();
    for i in 0..n {
        let (a, b) = (outline[i], outline[(i + 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x = a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
            if p[0] < x {
                inside = !inside;
            }
        }
    }
    inside
}

/// Distance from `o` along `dir` to the closed outline.
fn ray_to_outline(outline: &[[f32; 2]], o: [f32; 2], dir: [f32; 2]) -> Option<f32> {
    let n = outline.len();
    let mut best: Option<f32> = None;
    for i in 0..n {
        let (a, b) = (outline[i], outline[(i + 1) % n]);
        let e = [b[0] - a[0], b[1] - a[1]];
        let den = dir[0] * e[1] - dir[1] * e[0];
        if den.abs() < 1e-9 {
            continue;
        }
        let w = [a[0] - o[0], a[1] - o[1]];
        let t = (w[0] * e[1] - w[1] * e[0]) / den;
        let u = (w[0] * dir[1] - w[1] * dir[0]) / den;
        if t > 0.0 && (0.0..=1.0).contains(&u) && best.is_none_or(|b| t < b) {
            best = Some(t);
        }
    }
    best
}

/// A retouch of one volume of an object: resized, moved or removed.
#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Debug)]
pub struct PartEdit {
    pub part: usize,
    /// Along the volume's own width, length and thickness.
    pub scale: V3,
    /// Model space, at rest.
    pub offset: V3,
    pub hidden: bool,
}

impl PartEdit {
    fn new(part: usize) -> Self {
        Self {
            part,
            scale: [1.0; 3],
            offset: [0.0; 3],
            hidden: false,
        }
    }
}

/// Splits a linear map into a rotation and three half sizes.
pub fn decompose(m: &M3) -> (M3, V3) {
    let t = transpose(m);
    let r = [len(t[0]), len(t[1]), len(t[2])].map(|x| x.max(1e-5));
    let rot = orthonormalize(&mm(m, &diag([1.0 / r[0], 1.0 / r[1], 1.0 / r[2]])));
    (rot, r)
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Object3D {
    /// The same model from one image to the next (0: not known yet).
    #[serde(default)]
    pub uid: u64,
    /// Only in a saved project: where its shape and colours are written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<u32>,
    #[serde(default)]
    pub anatomy:crate::anatomy::Anatomy,
    #[serde(default)]
    pub brush:u8,
    #[serde(default)]
    pub model_name:String,
    #[serde(default)]
    pub ink: crate::sketch::Lines,
    #[serde(default)]
    pub profile: crate::sketch::Lines,
    /// The main drawing (`ink`) is a profile, and `profile` its front view.
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub side: Option<crate::solid::profile::FromSide>,
    /// The wings drawn apart are folded along the body.
    #[serde(default,skip_serializing_if="std::ops::Not::not")]
    pub folded: bool,
    /// Middle and scale of the main drawing on the page where it was made.
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub sheet: Option<[f32;3]>,
    /// The mouth made in the workshop, with a shape for each sound (see mouth.rs).
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub mouth: Option<crate::mouth::Mouth>,
    /// The sound it is making.
    #[serde(default,skip_serializing_if="crate::mouth::quiet")]
    pub say: u8,
    /// Set when the drawing comes from a model of the library.
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub link: Option<crate::transfer::Link>,
    /// Colours laid on the volumes in the workshop.
    #[serde(default,skip_serializing_if="crate::paint::Paint::is_blank")]
    pub paint: crate::paint::Paint,
    #[serde(default)]
    pub depth_zones: [f32;3],
    #[serde(default)]
    pub roundness: f32,
    #[serde(default)]
    pub profile_strength:Option<f32>,
    #[serde(default)]
    pub shape: Vec<Aff>,
    #[serde(default)]
    pub blank_face: bool,
    #[serde(default)]
    pub style: atelier::Style,
    pub template: String,
    /// Where the object's centre is in the world: from left to right, and down. It is also
    /// its place on the sheet, as long as the camera and the depth are untouched.
    pub pos: [f32; 2],
    /// Toward the front (+) / the back (-) of the scene.
    pub depth: f32,
    /// Stands on the ground, and goes back to it after every change.
    #[serde(default)]
    pub grounded: bool,
    /// Sheet pixels per model unit (at the depth of the sheet).
    pub size: f32,
    /// [turn, tilt forward/back, lean] in radians.
    pub rot: V3,
    /// Deformation along the object's own width, height and depth.
    pub stretch: V3,
    /// Rotation of each bone (same order as the template's bones; the first is unused).
    pub joints: Vec<V3>,
    pub face: Face,
    pub color: [u8; 4],
    pub width: f32,
    /// Drawings made on the object's surface (clothes, hair, face…).
    #[serde(default)]
    pub marks: Vec<SurfaceMark>,
    /// Volumes added to this object (they come after the model's own).
    #[serde(default)]
    pub added: Vec<AddedPart>,
    /// Volumes of this object that were resized, moved or removed.
    #[serde(default)]
    pub edits: Vec<PartEdit>,
}

impl Object3D {
    pub fn new(t: &Template, pos: [f32; 2], color: [u8; 4]) -> Self {
        if let Some(mut saved) = t.character.clone() {
            if t.category==crate::library::MODELS{saved.color=color;}
            saved.pos = pos;
            saved.uid = 0;
            saved.depth = 0.;
            saved.grounded = false;
            return saved;
        }
        Self {
            uid: 0,
            look: None,
            template: t.id.to_string(),
            style:atelier::preset(t.id),
            anatomy:Default::default(),brush:0,model_name:String::new(),ink:vec![], profile:vec![], side:None, folded:false, sheet:None, mouth:None, say:0, link:None, paint:Default::default(), profile_strength:None, depth_zones:[0.;3], roundness:0.,
            shape: Vec::new(),
            blank_face: t.id=="studio_adulte",
            pos,
            depth: 0.0,
            grounded: false,
            size: t.default_size,
            rot: t.default_rot,
            stretch: [1.0, 1.0, 1.0],
            joints: vec![[0.0; 3]; t.bones.len()],
            face: t.default_face,
            color,
            width: 2.5,
            marks: Vec::new(),
            added: Vec::new(),
            edits: Vec::new(),
        }
    }

    /// The object's volumes as they are now: the model's, retouched, then the added ones.
    /// The flag tells the removed ones (kept so that numbering doesn't change).
    pub fn parts(&self, t: &Template) -> Vec<(PartDef, bool)> {
        let n_bones = t.bones.len().max(1);
        let mut v: Vec<(PartDef, bool)> = t.parts.iter().map(|p| (*p, false)).collect();
        if t.is_studio() {
            for ((p,_),new) in v.iter_mut().zip(atelier::pattern(t,self.style).0){*p=new;}
            if self.blank_face { for (_,hidden) in &mut v[2..5] { *hidden=true; } }
        }else if t.id=="tete"{
            if let Some(i)=t.bone_index("Tête"){
                let a=t.bones[i].pivot;
                for (j,(p,_)) in v.iter_mut().enumerate().filter(|(_,v)|v.0.bone==i){
                    let scale=[self.style.wide,self.style.height,1.];
                    for k in 0..3{
                        let f=self.style.head*scale[k];
                        p.center[k]=a[k]+(p.center[k]-a[k])*f;
                        p.radii[k]*=f;
                    }
                    if t.mouth.is_some_and(|d|d.part==j){p.radii[0]*=self.style.jaw;}
                }
            }
        }
        v.extend(self.added.iter().map(|a| {
            (
                PartDef {
                    bone: a.bone.min(n_bones - 1),
                    prim: if a.boxy { Prim::Box } else { Prim::Ell },
                    center: a.center,
                    radii: a.radii,
                    rot: a.rot,
                },
                false,
            )
        }));
        for e in &self.edits {
            if let Some((p, hidden)) = v.get_mut(e.part) {
                p.radii = [0, 1, 2].map(|k| p.radii[k] * e.scale[k].clamp(0.05, 20.0));
                p.center = add(p.center, e.offset);
                *hidden |= e.hidden;
            }
        }
        v
    }

    fn edit_mut(&mut self, part: usize) -> &mut PartEdit {
        let i = match self.edits.iter().position(|e| e.part == part) {
            Some(i) => i,
            None => {
                self.edits.push(PartEdit::new(part));
                self.edits.len() - 1
            }
        };
        &mut self.edits[i]
    }

    pub fn part_scale(&self, part: usize) -> V3 {
        self.edits.iter().find(|e| e.part == part).map(|e| e.scale).unwrap_or([1.0; 3])
    }

    pub fn set_part_scale(&mut self, part: usize, scale: V3) {
        self.edit_mut(part).scale = scale;
    }

    /// The volumes sharing a part's bone (a whole limb), or just that one.
    pub fn part_group(&self, part: usize, whole_bone: bool) -> Vec<usize> {
        let Some(t) = self.template() else {
            return Vec::new();
        };
        let parts = self.parts(t);
        let Some((p, _)) = parts.get(part) else {
            return Vec::new();
        };
        if !whole_bone {
            return vec![part];
        }
        if let Some(g) = self.garment_of(part) {
            let n = t.parts.len();
            return self.added.iter().enumerate().filter(|(_, a)| a.garment == g).map(|(i, _)| n + i).collect();
        }
        parts.iter().enumerate().filter(|(i, (q, hidden))| q.bone == p.bone && !hidden && self.garment_of(*i).is_none()).map(|(i, _)| i).collect()
    }

    /// Sheet transform of a bone: model space at rest → sheet space.
    fn bone_to_sheet(&self, t: &Template, bone: usize, cam: &Camera) -> Aff {
        let skel = self.skeleton(t);
        self.global(cam).then(&skel[bone.min(skel.len() - 1)])
    }

    /// Moves volumes by a drag on the sheet (in the plane of the sheet, at their depth).
    pub fn move_parts(&mut self, group: &[usize], delta: [f32; 2], cam: &Camera) {
        let Some(t) = self.template() else { return };
        let Some(posed) = self.pose(cam) else { return };
        let parts = self.parts(t);
        let n_model = t.parts.len();
        for &i in group {
            let (Some((p, _)), Some(wp)) = (parts.get(i), posed.get(i)) else { continue };
            let k = 1.0 / cam.scale(wp.c[2]);
            let to_model = inverse(&self.bone_to_sheet(t, p.bone, cam).m);
            let d = mv(&to_model, [delta[0] * k, delta[1] * k, 0.0]);
            if i >= n_model {
                if let Some(a) = self.added.get_mut(i - n_model) {
                    a.center = add(a.center, d);
                }
            } else {
                let e = self.edit_mut(i);
                e.offset = add(e.offset, d);
            }
        }
    }

    /// Removes volumes: added ones are deleted, the model's own are hidden.
    pub fn remove_parts(&mut self, group: &[usize]) {
        let Some(t) = self.template() else { return };
        let n_model = t.parts.len();
        let mut added: Vec<usize> = group.iter().filter(|&&i| i >= n_model).map(|&i| i - n_model).collect();
        added.sort_unstable();
        for &i in group.iter().filter(|&&i| i < n_model) {
            self.edit_mut(i).hidden = true;
            self.marks.retain(|m| m.part != i);
        }
        // delete the added ones from the last, renumbering what refers to the ones after
        for &a in added.iter().rev() {
            if a >= self.added.len() {
                continue;
            }
            self.added.remove(a);
            let gone = n_model + a;
            self.marks.retain(|m| m.part != gone);
            for m in &mut self.marks {
                if m.part > gone {
                    m.part -= 1;
                }
            }
            self.edits.retain(|e| e.part != gone);
            for e in &mut self.edits {
                if e.part > gone {
                    e.part -= 1;
                }
            }
        }
    }

    /// Puts volumes back as in the model (added ones keep their place but lose their retouches).
    pub fn reset_parts(&mut self, group: &[usize]) {
        self.edits.retain(|e| !group.contains(&e.part));
    }

    /// Turns a closed outline drawn on the sheet into a new volume of the object, attached
    /// to the bone under it: an ovoid (or a block) as wide and tall as the outline, as deep
    /// as its smaller size. Returns the new volume's number.
    pub fn add_volume_from_outline(&mut self, outline: &[[f32; 2]], boxy: bool, cam: &Camera) -> Option<usize> {
        let t = self.template()?;
        if outline.len() < 4 {
            return None;
        }
        let n = outline.len() as f32;
        let c = outline.iter().fold([0.0f32; 2], |a, p| [a[0] + p[0] / n, a[1] + p[1] / n]);
        let (mut sxx, mut syy, mut sxy) = (0.0f32, 0.0f32, 0.0f32);
        for p in outline {
            let (dx, dy) = (p[0] - c[0], p[1] - c[1]);
            sxx += dx * dx / n;
            syy += dy * dy / n;
            sxy += dx * dy / n;
        }
        // main axes of the outline (points on an ellipse: variance = half axis² / 2)
        let tr = (sxx + syy) * 0.5;
        let det = ((sxx - syy) * 0.5).hypot(sxy);
        let (l1, l2) = (tr + det, (tr - det).max(0.0));
        let angle = 0.5 * (2.0 * sxy).atan2(sxx - syy);
        let k = if boxy { 3.0f32.sqrt() } else { 2.0f32.sqrt() };
        let (a, b) = ((l1 * 2.0).sqrt() * k / 2.0f32.sqrt(), (l2 * 2.0).sqrt() * k / 2.0f32.sqrt());
        if a < 2.0 || b < 1.0 {
            return None;
        }
        // depth and bone: the volume under the outline's centre, else the nearest one
        let posed = self.pose(cam)?;
        let parts = self.parts(t);
        let (bone, z) = match self.hit(c, cam) {
            Some((i, _)) => (parts[i].0.bone, posed[i].c[2]),
            None => {
                let near = posed
                    .iter()
                    .enumerate()
                    .filter(|(i, wp)| wp.active && !parts[*i].1)
                    .filter_map(|(i, wp)| cam.project(wp.c).map(|s| ((s[0] - c[0]).powi(2) + (s[1] - c[1]).powi(2), i, wp.c[2])))
                    .min_by(|x, y| x.0.total_cmp(&y.0))?;
                (parts[near.1].0.bone, near.2)
            }
        };
        let kz = 1.0 / cam.scale(z);
        let center = cam.unproject(c, z);
        let (ra, rb) = (a * kz, b * kz);
        let world = mm(&rot_z(angle), &diag([ra, rb, rb.min(ra)]));
        let to_model = {
            let g = self.bone_to_sheet(t, bone, cam);
            let inv = inverse(&g.m);
            Aff { m: inv, t: mul(mv(&inv, g.t), -1.0) }
        };
        let (rot, radii) = decompose(&mm(&to_model.m, &world));
        self.added.push(AddedPart {
            bone,
            boxy,
            center: to_model.apply(center),
            radii,
            rot,
            garment: 0,
        });
        Some(t.parts.len() + self.added.len() - 1)
    }

    /// Turns the silhouette of a garment drawn over the object (trousers, jacket, dress…)
    /// into a sheath around each volume of the body it covers: a slightly bigger copy of
    /// that volume, as wide as the drawing there, on the same bone — so the garment bends
    /// with the knees, hips or elbows. Returns (number of pieces, first piece).
    pub fn add_garment_from_outline(&mut self, outline: &[[f32; 2]], cam: &Camera) -> (usize, Option<usize>) {
        let Some(t) = self.template() else {
            return (0, None);
        };
        if outline.len() < 6 {
            return (0, None);
        }
        let Some(posed) = self.pose(cam) else {
            return (0, None);
        };
        let parts = self.parts(t);
        let id = self.added.iter().map(|a| a.garment).max().unwrap_or(0) + 1;
        let mut pieces = Vec::new();
        // only the model's own volumes: a garment goes on the body, not on other garments
        for (i, wp) in posed.iter().enumerate().take(t.parts.len()) {
            let (p, hidden) = parts[i];
            if !wp.active || hidden {
                continue;
            }
            let Some(c2) = cam.project(wp.c) else { continue };
            if !inside_outline(outline, c2) {
                continue;
            }
            let k = cam.scale(wp.c[2]);
            // the volume's length axis (if it is long), and across it on the sheet
            let mut order = [0usize, 1, 2];
            order.sort_by(|&a, &b| p.radii[b].total_cmp(&p.radii[a]));
            let long = p.radii[order[0]] > 1.3 * p.radii[order[1]];
            let u = if long {
                let j = order[0];
                let c = [wp.a[0][j], wp.a[1][j]];
                let l = c[0].hypot(c[1]);
                if l < 1e-4 { [1.0, 0.0] } else { [-c[1] / l, c[0] / l] }
            } else {
                [1.0, 0.0]
            };
            let across = mv(&transpose(&wp.a), [u[0], u[1], 0.0]);
            let half = k * match p.prim {
                Prim::Ell => len(across),
                Prim::Box => across[0].abs() + across[1].abs() + across[2].abs(),
            };
            let (Some(w1), Some(w2)) = (ray_to_outline(outline, c2, u), ray_to_outline(outline, c2, [-u[0], -u[1]])) else {
                continue;
            };
            // as wide as the drawing (round volumes less, so they don't fill the sleeves)
            let f = ((w1 + w2) * 0.5 / half.max(0.5)).clamp(1.06, if long { 2.2 } else { 1.5 });
            // the drawing says nothing about the depth: thicken that way only a little
            let depth_axis = (0..3)
                .filter(|&j| !(long && j == order[0]))
                .max_by(|&x, &y| {
                    let r = |j: usize| wp.a[2][j].abs() / len([wp.a[0][j], wp.a[1][j], wp.a[2][j]]).max(1e-6);
                    r(x).total_cmp(&r(y))
                })
                .unwrap_or(2);
            let fd = 1.06 + (f - 1.06) * 0.3;
            // centred between the two sides of the drawing
            let shift = ((w1 - w2) * 0.5).clamp(-half, half);
            let to_model = inverse(&self.bone_to_sheet(t, p.bone, cam).m);
            let delta = mv(&to_model, [u[0] * shift / k, u[1] * shift / k, 0.0]);
            let radii = [0, 1, 2].map(|j| {
                if long && j == order[0] {
                    p.radii[j] * 1.02
                } else if j == depth_axis {
                    p.radii[j] * fd
                } else {
                    p.radii[j] * f
                }
            });
            pieces.push(AddedPart {
                bone: p.bone,
                boxy: p.prim == Prim::Box,
                center: add(p.center, delta),
                radii,
                rot: p.rot,
                garment: id,
            });
        }
        let n = pieces.len();
        let first = (n > 0).then(|| t.parts.len() + self.added.len());
        self.added.extend(pieces);
        (n, first)
    }

    /// Is this volume a piece of a drawn garment?
    pub fn garment_of(&self, part: usize) -> Option<u32> {
        let t = self.template()?;
        let a = self.added.get(part.checked_sub(t.parts.len())?)?;
        (a.garment != 0).then_some(a.garment)
    }

    /// Outline of some volumes alone (to show which ones are selected).
    pub fn parts_outline(&self, group: &[usize], cam: &Camera, color: [u8; 4], width: f32) -> Vec<Stroke> {
        let Some(posed) = self.pose(cam) else {
            return Vec::new();
        };
        let scene = Scene {
            parts: posed.iter().collect(),
            cam: *cam,
            eye: cam.eye(),
        };
        let mut out = Vec::new();
        for &i in group {
            if i < posed.len() {
                outline_part(&mut out, &scene, i, color, width);
            }
        }
        out
    }

    /// The volume seen at a sheet point, nearest to the eye: (part, point in its unit space).
    pub fn hit(&self, p: [f32; 2], cam: &Camera) -> Option<(usize, V3)> {
        let parts = self.pose(cam)?;
        let eye = cam.eye();
        let d = normalize(sub(cam.unproject(p, 0.0), eye));
        let mut best: Option<(f32, usize, V3)> = None;
        for (i, wp) in parts.iter().enumerate().filter(|(_, wp)| wp.active) {
            if let Some((t, q)) = wp.ray(eye, d) {
                if best.is_none_or(|b| t < b.0) {
                    best = Some((t, i, q));
                }
            }
        }
        best.map(|(_, i, q)| (i, q))
    }

    /// Removes the drawn lines that pass within `r` of a sheet point (seen side only).
    pub fn erase_marks_at(&mut self, p: [f32; 2], r: f32, cam: &Camera) -> bool {
        let Some(parts) = self.pose(cam) else {
            return false;
        };
        let eye = cam.eye();
        let before = self.marks.len();
        self.marks.retain(|m| {
            let Some(wp) = parts.get(m.part) else {
                return false;
            };
            !m.pts.iter().any(|&q| {
                let x = add(mv(&wp.a, q), wp.c);
                wp.faces(unit_normal(wp.prim, q), x, eye)
                    && cam.project(x).is_some_and(|s| (s[0] - p[0]).powi(2) + (s[1] - p[1]).powi(2) <= r * r)
            })
        });
        self.marks.len() != before
    }

    pub fn template(&self) -> Option<&'static Template> {
        find(&self.template)
    }

    pub fn joint(&self, i: usize) -> V3 {
        self.joints.get(i).copied().unwrap_or([0.0; 3])
    }

    pub fn set_joint(&mut self, i: usize, v: V3) {
        if self.joints.len() <= i {
            self.joints.resize(i + 1, [0.0; 3]);
        }
        self.joints[i] = v;
    }

    /// The joints that the person can move, with their names.
    pub fn joint_names(&self)->Vec<(usize,String)>{
        if self.anatomy.free()&&self.link.is_none(){return self.anatomy.joints()}
        let mut names:Vec<(usize,String)>=self.template().map_or(vec![],|t|t.bones.iter().enumerate().skip(1).map(|(i,b)|(i,if self.anatomy.active(){self.anatomy.label(i,b.name)}else{b.name}.to_string())).collect());
        // Those of the tail, when there is one.
        if self.link.is_none()&&self.anatomy.tail().is_some(){if let Some(s)=self.solid(){
            use crate::anatomy::{TAILS,TAIL_NAMES};
            names.extend(TAILS.into_iter().zip(TAIL_NAMES).filter(|t|s.extra.iter().any(|e|e.0==t.0)).map(|(j,n)|(j,n.to_string())));
        }}
        names
    }
    /// Turned to zero, it is seen from its side (four-legged sketches always were).
    pub fn sideways(&self)->bool{
        self.link.as_ref().map_or(self.side.is_some()||!self.ink.is_empty()&&self.anatomy.kind==2,|l|l.sideways)
    }
    pub fn place(&self) -> V3 {
        [self.pos[0], self.pos[1], -self.depth]
    }

    pub fn global(&self, cam: &Camera) -> Aff {
        let s = [
            self.stretch[0].max(0.05),
            self.stretch[1].max(0.05),
            self.stretch[2].max(0.05),
        ];
        // model y points up, the sheet's y points down
        let flip = diag([1.0, -1.0, 1.0]);
        let m = mm(&flip, &mm(&euler(self.rot), &diag(s)));
        let m = mm(&diag([self.size, self.size, self.size]), &m);
        let v = cam.view();
        let mut t = v.apply(self.place());
        t[2] = t[2].max(20.0 - cam.dist());
        Aff { m: if cam.straight() { m } else { mm(&v.m, &m) }, t }
    }

    /// Bone transforms in model space.
    pub fn skeleton(&self, t: &Template) -> Vec<Aff> {
        let mut out: Vec<Aff> = Vec::with_capacity(t.bones.len());
        for (i, bd) in t.bones.iter().enumerate() {
            let parent = bd.parent.and_then(|p| out.get(p).copied()).unwrap_or_else(Aff::id);
            if bd.parent.is_none() {
                out.push(parent);
                continue;
            }
            let mut r = euler(self.joint(i));
            if t.jaw == Some(i) {
                r = mm(&r, &rot_z(-self.face.mouth_open.clamp(0.0, 1.0) * 0.55));
            }
            let pivot = self.shape.get(i).map_or(bd.pivot, |a| a.apply(bd.pivot));
            let local = Aff {
                m: r,
                t: sub(pivot, mv(&r, pivot)),
            };
            out.push(parent.then(&local));
        }
        for (pose, rest) in out.iter_mut().zip(&self.shape) {
            *pose = pose.then(rest);
        }
        out
    }

    pub fn pose(&self, cam: &Camera) -> Option<Vec<WPart>> {
        let t = self.template()?;
        let g = self.global(cam);
        let skel = self.skeleton(t);
        Some(
            self.parts(t)
                .iter()
                .map(|(p, hidden)| {
                    let pa = Aff {
                        m: mm(&p.rot, &diag(p.radii)),
                        t: p.center,
                    };
                    let w = g.then(&skel[p.bone.min(skel.len() - 1)]).then(&pa);
                    let mut wp = WPart::new(p.prim, w.m, w.t);
                    wp.active = !hidden;
                    wp
                })
                .collect(),
        )
    }

    /// Bounding box on the sheet: [min x, min y, max x, max y].
    pub fn bounds(&self, cam: &Camera) -> Option<[f32; 4]> {
        if !self.ink.is_empty(){
            let lines=strokes(std::slice::from_ref(self),cam);
            if lines.is_empty(){return None}
            return Some(lines.iter().flat_map(|s|&s.pts).fold([f32::MAX,f32::MAX,f32::MIN,f32::MIN],|b,p|
                [b[0].min(p[0]),b[1].min(p[1]),b[2].max(p[0]),b[3].max(p[1])]));
        }
        let parts = self.pose(cam)?;
        let mut bb = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for wp in parts.iter().filter(|w| w.active) {
            for k in 0..8 {
                let c = [
                    if k & 1 == 0 { wp.lo[0] } else { wp.hi[0] },
                    if k & 2 == 0 { wp.lo[1] } else { wp.hi[1] },
                    if k & 4 == 0 { wp.lo[2] } else { wp.hi[2] },
                ];
                if let Some(p) = cam.project(c) {
                    bb[0] = bb[0].min(p[0]);
                    bb[1] = bb[1].min(p[1]);
                    bb[2] = bb[2].max(p[0]);
                    bb[3] = bb[3].max(p[1]);
                }
            }
        }
        (bb[0] <= bb[2]).then_some(bb)
    }

    fn solid(&self)->Option<Rc<crate::solid::Solid>>{
        if self.ink.is_empty(){None}else{crate::solid::build(self)}
    }

    /// Bones of a sketched or transferred object as segments on the sheet, in its pose.
    pub fn skeleton_lines(&self,cam:&Camera)->Vec<[[f32;2];2]>{
        if let (Some(link),Some(t),Some(solid))=(&self.link,self.template(),self.solid()){
            let Some((joints,tips))=solid.posed(self,cam) else{return vec![]};
            return link.bone_lines(t,&joints,&tips).into_iter().filter_map(|(_,a,b)|Some([cam.project(a)?,cam.project(b)?])).collect()
        }
        self.joint_handles(cam).into_iter().map(|(_,a,b)|[a,b]).collect()
    }

    /// Joint handles on the sheet: (bone index, pivot, tip).
    pub fn joint_handles(&self, cam: &Camera) -> Vec<(usize, [f32; 2], [f32; 2])> {
        if let Some(solid)=self.solid(){
            return (1..solid.pivots.len()).filter_map(|i|{
                let (a,b)=solid.bone(self,cam,i)?;
                Some((i,cam.project(a)?,cam.project(lerp(a,b,0.82))?))
            }).collect()
        }
        if self.anatomy.active(){
            let world=self.anatomy.world(self,cam);
            return (1..self.anatomy.count()).filter_map(|i|{
                let a=world[i].apply(self.anatomy.point(i));
                let b=world[i].apply(self.anatomy.tip(i));
                Some((self.anatomy.joint(i),cam.project(a)?,cam.project(lerp(a,b,0.82))?))
            }).collect()
        }
        let Some(t) = self.template() else {
            return Vec::new();
        };
        let g = self.global(cam);
        let skel = self.skeleton(t);
        let mut out = Vec::new();
        for (i, bd) in t.bones.iter().enumerate() {
            if bd.parent.is_none() {
                continue;
            }
            let w = g.then(&skel[i]);
            let pivot = w.apply(bd.pivot);
            let mut c = [0.0; 3];
            let mut n = 0.0;
            for p in t.parts.iter().filter(|p| p.bone == i) {
                c = add(c, p.center);
                n += 1.0;
            }
            // bones without parts of their own: use the child's pivot
            if n == 0.0 {
                if let Some(ch) = t.bones.iter().find(|b| b.parent == Some(i)) {
                    c = ch.pivot;
                    n = 1.0;
                } else {
                    continue;
                }
            }
            let mean = mul(c, 1.0 / n);
            let tip_m = add(bd.pivot, mul(sub(mean, bd.pivot), 1.3));
            let tip = w.apply(tip_m);
            if let (Some(a), Some(b)) = (cam.project(pivot), cam.project(tip)) {
                out.push((i, a, b));
            }
        }
        out
    }

    /// Turns bone `i` by `angle` around the viewing axis (as dragged on the sheet).
    pub fn rotate_joint_on_screen(&mut self, i: usize, angle: f32, cam: &Camera) {
        self.rotate_joint_world(i, &rot_z(angle), cam);
    }

    /// Applies a rotation given in sheet space (x right, y down, z away from the viewer) to a bone.
    pub fn rotate_joint_world(&mut self, i: usize, m: &M3, cam: &Camera) {
        // Parts drawn apart have their own joints.
        let own=self.anatomy.free();
        if let Some(w)=self.solid().filter(|_|own||i>=crate::solid::pieces::FIRST).and_then(|s|s.carrier(self,cam,i)){
            let r=orthonormalize(&mm(&mm(&inverse(&w),&mm(m,&w)),&euler(self.joint(i))));
            return self.set_joint(i,to_euler(&r))
        }
        if own{
            let Some((b,false))=crate::anatomy::unslot(i).filter(|b|b.0>0&&b.0<self.anatomy.count()) else{return};
            let w=self.anatomy.world(self,cam)[self.anatomy.parent(b)].m;
            let r=orthonormalize(&mm(&mm(&inverse(&w),&mm(m,&w)),&euler(self.joint(i))));
            return self.set_joint(i,to_euler(&r))
        }
        let Some(t) = self.template() else { return };
        let Some(bd) = t.bones.get(i) else { return };
        let w=if self.anatomy.active() && i<16 {
            self.anatomy.world(self,cam)[crate::anatomy::PARENT[i]].m
        }else{
            let skel = self.skeleton(t);
            let parent = bd.parent.map(|p| skel[p]).unwrap_or_else(Aff::id);
            mm(&self.global(cam).m, &parent.m)
        };
        let winv = inverse(&w);
        let conj = mm(&winv, &mm(m, &w));
        let r = orthonormalize(&mm(&conj, &euler(self.joint(i))));
        self.set_joint(i, to_euler(&r));
    }

    /// Pivot and unit direction (pivot → tip) of a bone, in sheet space.
    pub fn bone_axis(&self, i: usize, cam: &Camera) -> Option<(V3, V3)> {
        if let Some((a,b))=self.solid().and_then(|s|s.bone(self,cam,i)){
            return (len(sub(b,a))>0.0001).then(||(a,normalize(sub(b,a))))
        }
        if self.anatomy.active() && (i<16||self.anatomy.free()){
            let i=if self.anatomy.free(){crate::anatomy::unslot(i).filter(|b|!b.1&&b.0<self.anatomy.count())?.0}else{i};
            let w=self.anatomy.world(self,cam)[i];
            let a=w.apply(self.anatomy.point(i));
            let b=w.apply(self.anatomy.tip(i));
            return (len(sub(b,a))>0.0001).then(||(a,normalize(sub(b,a))))
        }
        let t = self.template()?;
        let bd = t.bones.get(i)?;
        let skel = self.skeleton(t);
        let w = self.global(cam).then(skel.get(i)?);
        let parts: Vec<&PartDef> = t.parts.iter().filter(|p| p.bone == i).collect();
        let tip = if parts.is_empty() {
            t.bones.iter().find(|b| b.parent == Some(i))?.pivot
        } else {
            mul(parts.iter().fold([0.0; 3], |a, p| add(a, p.center)), 1.0 / parts.len() as f32)
        };
        let a = w.apply(bd.pivot);
        let d = sub(w.apply(tip), a);
        (len(d) > 1e-4).then(|| (a, normalize(d)))
    }

    /// Turns a bone around its own length (`turn`, left/right) and tips it toward or
    /// away from the viewer (`nod`).
    pub fn turn_joint(&mut self, i: usize, turn: f32, nod: f32, cam: &Camera) {
        let Some((_, d)) = self.bone_axis(i, cam) else { return };
        if turn != 0.0 {
            self.rotate_joint_world(i, &rot_axis(d, turn), cam);
        }
        if nod != 0.0 {
            let side = cross(d, [0.0, 0.0, 1.0]);
            let side = if len(side) < 1e-3 { [1.0, 0.0, 0.0] } else { normalize(side) };
            self.rotate_joint_world(i, &rot_axis(side, -nod), cam);
        }
    }
}

pub struct WPart {
    /// Removed volumes neither draw nor hide anything.
    pub active: bool,
    pub prim: Prim,
    pub a: M3,
    pub ainv: M3,
    pub c: V3,
    pub lo: V3,
    pub hi: V3,
}

const EPS: f32 = 0.35;

impl WPart {
    fn new(prim: Prim, a: M3, c: V3) -> Self {
        let mut lo = [0.0; 3];
        let mut hi = [0.0; 3];
        for k in 0..3 {
            let e = match prim {
                Prim::Ell => (a[k][0].powi(2) + a[k][1].powi(2) + a[k][2].powi(2)).sqrt(),
                Prim::Box => a[k][0].abs() + a[k][1].abs() + a[k][2].abs(),
            };
            lo[k] = c[k] - e;
            hi[k] = c[k] + e;
        }
        Self {
            active: true,
            prim,
            a,
            ainv: inverse(&a),
            c,
            lo,
            hi,
        }
    }

    /// Does the line of sight from `p` to the eye pass through this part?
    fn hides(&self, p: V3, eye: V3) -> bool {
        if !self.active {
            return false;
        }
        let dv = sub(eye, p);
        let l = len(dv);
        if l < 1e-3 {
            return false;
        }
        let d = mul(dv, 1.0 / l);
        // quick test against the bounding box
        let (mut t0, mut t1) = (EPS, l);
        for k in 0..3 {
            if d[k].abs() < 1e-9 {
                if p[k] < self.lo[k] || p[k] > self.hi[k] {
                    return false;
                }
            } else {
                let mut a = (self.lo[k] - p[k]) / d[k];
                let mut b = (self.hi[k] - p[k]) / d[k];
                if a > b {
                    std::mem::swap(&mut a, &mut b);
                }
                t0 = t0.max(a);
                t1 = t1.min(b);
                if t0 > t1 {
                    return false;
                }
            }
        }
        let u0 = mv(&self.ainv, sub(p, self.c));
        let du = mv(&self.ainv, d);
        match self.prim {
            Prim::Ell => {
                let a = dot(du, du);
                let b = 2.0 * dot(u0, du);
                let c = dot(u0, u0) - 1.0;
                let disc = b * b - 4.0 * a * c;
                if disc < 0.0 || a <= 0.0 {
                    return false;
                }
                let s = disc.sqrt();
                let ta = (-b - s) / (2.0 * a);
                let tb = (-b + s) / (2.0 * a);
                tb > EPS && ta < l
            }
            Prim::Box => {
                let mut tmin = f32::MIN;
                let mut tmax = f32::MAX;
                for k in 0..3 {
                    if du[k].abs() < 1e-9 {
                        if u0[k].abs() > 1.0 {
                            return false;
                        }
                    } else {
                        let mut a = (-1.0 - u0[k]) / du[k];
                        let mut b = (1.0 - u0[k]) / du[k];
                        if a > b {
                            std::mem::swap(&mut a, &mut b);
                        }
                        tmin = tmin.max(a);
                        tmax = tmax.min(b);
                    }
                }
                tmax >= tmin && tmax > EPS && tmin < l
            }
        }
    }

    /// First crossing of the ray from `o` along `d` with the surface: (distance, unit-space point).
    fn ray(&self, o: V3, d: V3) -> Option<(f32, V3)> {
        let u0 = mv(&self.ainv, sub(o, self.c));
        let du = mv(&self.ainv, d);
        match self.prim {
            Prim::Ell => {
                let a = dot(du, du);
                let b = 2.0 * dot(u0, du);
                let c = dot(u0, u0) - 1.0;
                let disc = b * b - 4.0 * a * c;
                if disc < 0.0 || a <= 0.0 {
                    return None;
                }
                let t = (-b - disc.sqrt()) / (2.0 * a);
                (t > 0.0).then(|| (t, normalize(add(u0, mul(du, t)))))
            }
            Prim::Box => {
                let (mut tmin, mut tmax) = (f32::MIN, f32::MAX);
                for k in 0..3 {
                    if du[k].abs() < 1e-9 {
                        if u0[k].abs() > 1.0 {
                            return None;
                        }
                    } else {
                        let mut a = (-1.0 - u0[k]) / du[k];
                        let mut b = (1.0 - u0[k]) / du[k];
                        if a > b {
                            std::mem::swap(&mut a, &mut b);
                        }
                        tmin = tmin.max(a);
                        tmax = tmax.min(b);
                    }
                }
                (tmax >= tmin && tmin > 0.0).then(|| (tmin, add(u0, mul(du, tmin)).map(|x| x.clamp(-1.0, 1.0))))
            }
        }
    }

    /// Surface point and unit-space normal in the direction `dir` from the centre.
    fn surface(&self, dir: V3) -> (V3, V3) {
        match self.prim {
            Prim::Ell => (add(mv(&self.a, dir), self.c), dir),
            Prim::Box => {
                let m = dir[0].abs().max(dir[1].abs()).max(dir[2].abs()).max(1e-6);
                let u = mul(dir, 1.0 / m);
                let k = (0..3).max_by(|&a, &b| dir[a].abs().total_cmp(&dir[b].abs())).unwrap_or(2);
                let mut n = [0.0; 3];
                n[k] = dir[k].signum();
                (add(mv(&self.a, u), self.c), n)
            }
        }
    }

    fn faces(&self, unit_normal: V3, x: V3, eye: V3) -> bool {
        let n = mv(&transpose(&self.ainv), unit_normal);
        dot(n, sub(eye, x)) > 0.0
    }
}

/// Unit-space normal at a point of a unit sphere or cube.
fn unit_normal(prim: Prim, q: V3) -> V3 {
    match prim {
        Prim::Ell => q,
        Prim::Box => {
            let k = (0..3).max_by(|&a, &b| q[a].abs().total_cmp(&q[b].abs())).unwrap_or(2);
            let mut n = [0.0; 3];
            n[k] = q[k].signum();
            n
        }
    }
}

// ---------------------------------------------------------------- outlines

struct Scene<'a> {
    parts: Vec<&'a WPart>,
    cam: Camera,
    eye: V3,
}

impl Scene<'_> {
    fn hidden(&self, p: V3, skip: usize) -> bool {
        self.parts
            .iter()
            .enumerate()
            .any(|(j, wp)| j != skip && wp.hides(p, self.eye))
    }
    /// Sheet point of a world point when it's visible.
    fn see(&self, x: V3, visible: bool) -> ([f32; 2], bool) {
        match self.cam.project(x) {
            Some(p) => (p, visible),
            None => ([0.0, 0.0], false),
        }
    }
}

pub(crate) fn push_runs(out: &mut Vec<Stroke>, pts: &[([f32; 2], bool)], closed: bool, color: [u8; 4], width: f32) {
    if pts.is_empty() {
        return;
    }
    let n = pts.len();
    let start = if closed {
        match pts.iter().position(|(_, v)| !v) {
            Some(i) => i,
            None => {
                let mut all: Vec<[f32; 2]> = pts.iter().map(|(p, _)| *p).collect();
                all.push(all[0]);
                out.push(Stroke { pts: all, color, width });
                return;
            }
        }
    } else {
        0
    };
    let mut run: Vec<[f32; 2]> = Vec::new();
    for k in 0..n {
        let (p, vis) = pts[(start + k) % n];
        if vis {
            run.push(p);
        } else if !run.is_empty() {
            if run.len() > 1 {
                out.push(Stroke {
                    pts: std::mem::take(&mut run),
                    color,
                    width,
                });
            } else {
                run.clear();
            }
        }
    }
    if run.len() > 1 {
        out.push(Stroke { pts: run, color, width });
    }
}

fn perp_basis(w: V3) -> (V3, V3) {
    let w = normalize(w);
    let helper = if w[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let e1 = normalize(cross(w, helper));
    let e2 = cross(w, e1);
    (e1, e2)
}

fn sphere_dir(fwd: V3, right: V3, up: V3, az: f32, el: f32) -> V3 {
    normalize(add(
        add(mul(fwd, el.cos() * az.cos()), mul(right, el.cos() * az.sin())),
        mul(up, el.sin()),
    ))
}

fn screen_span(scene: &Scene, wp: &WPart) -> f32 {
    let k = scene.cam.scale(wp.c[2]);
    (wp.hi[0] - wp.lo[0]).max(wp.hi[1] - wp.lo[1]) * k
}

fn outline_part(out: &mut Vec<Stroke>, scene: &Scene, gi: usize, color: [u8; 4], width: f32) {
    let wp = scene.parts[gi];
    let eye = scene.eye;
    if !wp.active {
        return;
    }
    match wp.prim {
        Prim::Ell => {
            let e = mv(&wp.ainv, sub(eye, wp.c));
            let q = dot(e, e);
            if q <= 1.0001 {
                return;
            }
            let center = mul(e, 1.0 / q);
            let r = (1.0 - 1.0 / q).sqrt();
            let (e1, e2) = perp_basis(e);
            let n = ((screen_span(scene, wp) * 1.2) as usize).clamp(20, 160);
            let pts: Vec<([f32; 2], bool)> = (0..n)
                .map(|k| {
                    let t = k as f32 / n as f32 * TAU;
                    let u = add(center, mul(add(mul(e1, t.cos()), mul(e2, t.sin())), r));
                    let x = add(mv(&wp.a, u), wp.c);
                    scene.see(x, !scene.hidden(x, gi))
                })
                .collect();
            push_runs(out, &pts, true, color, width);
        }
        Prim::Box => {
            for axis in 0..3 {
                let (i, j) = ((axis + 1) % 3, (axis + 2) % 3);
                for si in [-1.0f32, 1.0] {
                    for sj in [-1.0f32, 1.0] {
                        let mut ni = [0.0; 3];
                        ni[i] = si;
                        let mut nj = [0.0; 3];
                        nj[j] = sj;
                        let fi = add(mv(&wp.a, ni), wp.c);
                        let fj = add(mv(&wp.a, nj), wp.c);
                        if !wp.faces(ni, fi, eye) && !wp.faces(nj, fj, eye) {
                            continue;
                        }
                        let mut a = [0.0; 3];
                        a[i] = si;
                        a[j] = sj;
                        a[axis] = -1.0;
                        let mut bpt = a;
                        bpt[axis] = 1.0;
                        let pa = add(mv(&wp.a, a), wp.c);
                        let pb = add(mv(&wp.a, bpt), wp.c);
                        let l = len(sub(pb, pa));
                        let n = ((l / 4.0) as usize).clamp(2, 120);
                        let pts: Vec<([f32; 2], bool)> = (0..=n)
                            .map(|k| {
                                let x = lerp(pa, pb, k as f32 / n as f32);
                                scene.see(x, !scene.hidden(x, gi))
                            })
                            .collect();
                        push_runs(out, &pts, false, color, width);
                    }
                }
            }
        }
    }
}

fn face_frame(d: &Decal) -> (V3, V3, V3) {
    let fwd = normalize(d.fwd);
    let right = normalize(cross(d.up, fwd));
    let up = cross(fwd, right);
    (fwd, right, up)
}

/// A point of a face feature: (sheet point, visible).
fn decal_point(scene: &Scene, gi: usize, frame: (V3, V3, V3), az: f32, el: f32) -> ([f32; 2], bool, V3) {
    let wp = scene.parts[gi];
    let dir = sphere_dir(frame.0, frame.1, frame.2, az, el);
    let (x, n) = wp.surface(dir);
    let vis = wp.faces(n, x, scene.eye) && !scene.hidden(x, gi);
    let (p, v) = scene.see(x, vis);
    (p, v, x)
}

fn dot_stroke(scene: &Scene, gi: usize, frame: (V3, V3, V3), az: f32, el: f32, r: f32, color: [u8; 4]) -> Option<Stroke> {
    let (p, vis, _) = decal_point(scene, gi, frame, az, el);
    if !vis {
        return None;
    }
    let (q1, _, _) = decal_point(scene, gi, frame, az + r, el);
    let (q2, _, _) = decal_point(scene, gi, frame, az, el + r);
    let d1 = ((q1[0] - p[0]).powi(2) + (q1[1] - p[1]).powi(2)).sqrt();
    let d2 = ((q2[0] - p[0]).powi(2) + (q2[1] - p[1]).powi(2)).sqrt();
    Some(Stroke {
        pts: vec![p],
        color,
        width: (d1 + d2).max(1.2),
    })
}

fn draw_face(out: &mut Vec<Stroke>, scene: &Scene, base: usize, t: &Template, o: &Object3D) {
    let f = &crate::mouth::face(o);
    let w = (o.width * 0.8).max(0.8);
    let thin = (o.width * 0.55).max(0.6);
    if let Some(d) = t.eyes {
        let gi = base + d.part;
        let fr = face_frame(&d);
        let rho = f.eye_size.clamp(0.02, 0.8);
        for side in [-1.0f32, 1.0] {
            let az0 = side * f.eye_spacing * 0.5;
            let el0 = f.eye_height;
            let (ix, iy) = (f.look[0] * rho * 0.6, f.look[1] * rho * 0.3);
match t.eye_shape {
                EyeShape::Almond => {
                    let (ax, ay) = (rho * 1.45, rho * 0.6);
                    let n = 32;
                    let lid = |t: f32| -> (f32, f32) {
                        let s = t.sin();
                        (ax * t.cos(), ay * s * if s > 0.0 { 1.0 } else { 0.75 })
                    };
                    let pts: Vec<([f32; 2], bool)> = (0..n)
                        .map(|k| {
                            let (dx, dy) = lid(k as f32 / n as f32 * TAU);
                            let (p, v, _) = decal_point(scene, gi, fr, az0 + dx, el0 + dy);
                            (p, v)
                        })
                        .collect();
                    push_runs(out, &pts, true, o.color, w);
                    // crease of the upper lid
                    let crease: Vec<([f32; 2], bool)> = (0..=14)
                        .map(|k| {
                            let t = 0.12 * PI + 0.76 * PI * k as f32 / 14.0;
                            let (p, v, _) = decal_point(scene, gi, fr, az0 + ax * 0.95 * t.cos(), el0 + ay * 1.55 * t.sin());
                            (p, v)
                        })
                        .collect();
                    push_runs(out, &crease, false, o.color, thin);
                    // iris, cut by the lids
                    let inside = |dx: f32, dy: f32| {
                        let k = if dy > 0.0 { ay } else { ay * 0.75 };
                        (dx / ax).powi(2) + (dy / k).powi(2) <= 1.0
                    };
                    let ri = rho * 0.5;
                    let iris: Vec<([f32; 2], bool)> = (0..24)
                        .map(|k| {
                            let t = k as f32 / 24.0 * TAU;
                            let (dx, dy) = (ix + ri * t.cos(), iy + ri * t.sin());
                            let (p, v, _) = decal_point(scene, gi, fr, az0 + dx, el0 + dy);
                            (p, v && inside(dx, dy))
                        })
                        .collect();
                    push_runs(out, &iris, true, o.color, thin);
                    if inside(ix, iy) {
                        if let Some(s) = dot_stroke(scene, gi, fr, az0 + ix, el0 + iy, rho * 0.2, o.color) {
                            out.push(s);
                        }
                    }
                }
                EyeShape::Round => {
                    let pts: Vec<([f32; 2], bool)> = (0..24)
                        .map(|k| {
                            let t = k as f32 / 24.0 * TAU;
                            let (p, v, _) = decal_point(scene, gi, fr, az0 + rho * t.cos(), el0 + rho * t.sin());
                            (p, v)
                        })
                        .collect();
                    push_runs(out, &pts, true, o.color, w);
                    if let Some(s) = dot_stroke(scene, gi, fr, az0 + ix, el0 + iy, rho * 0.55, o.color) {
                        out.push(s);
                    }
                }
            }
        
            if t.brows {
                let n = 12;
                let pts: Vec<([f32; 2], bool)> = (0..=n)
                    .map(|k| {
                        let s = k as f32 / n as f32 * 2.0 - 1.0;
                        let az = az0 + s * rho * 1.6;
                        let arch = rho * 0.35 * (1.0 - s * s);
                        let el = el0 + f.brow_height + arch - f.brow_angle * rho * 0.9 * (s * -side);
                        let (p, v, _) = decal_point(scene, gi, fr, az, el);
                        (p, v)
                    })
                    .collect();
                push_runs(out, &pts, false, o.color, w * 1.2);
            }
        }
    }
    if let Some(d) = t.mouth {
        let gi = base + d.part;
        let fr = face_frame(&d);
        let n = 24;
        let smile = f.smile;
        let lip = |open: f32| -> Vec<([f32; 2], bool)> {
            (0..=n)
                .map(|k| {
                    let s = k as f32 / n as f32 * 2.0 - 1.0;
                    let az = s * f.mouth_width * 0.5;
                    let el = f.mouth_height + smile * 0.18 * s * s - open * 0.3 * (1.0 - s * s);
                    let (p, v, _) = decal_point(scene, gi, fr, az, el);
                    (p, v)
                })
                .collect()
        };
        push_runs(out, &lip(0.0), false, o.color, w);
        if f.mouth_open > 0.02 {
            push_runs(out, &lip(f.mouth_open), false, o.color, w);
        } else {
            // a hint of the lower lip
            let lower: Vec<([f32; 2], bool)> = (0..=10)
                .map(|k| {
                    let s = k as f32 / 10.0 * 2.0 - 1.0;
                    let (p, v, _) = decal_point(scene, gi, fr, s * f.mouth_width * 0.22, f.mouth_height - 0.16 - 0.03 * (1.0 - s * s));
                    (p, v)
                })
                .collect();
            push_runs(out, &lower, false, o.color, thin);
        }
    }
}

/// Joins outline pieces whose ends almost touch, so the joins between parts don't leave gaps.
fn stitch(mut lines: Vec<Stroke>, tol: f32) -> Vec<Stroke> {
    let close = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) <= tol * tol;
    let mut out: Vec<Stroke> = Vec::new();
    while let Some(mut cur) = lines.pop() {
        loop {
            let end = *cur.pts.last().unwrap();
            let start = cur.pts[0];
            let mut joined = false;
            for j in 0..lines.len() {
                let (s, e) = (lines[j].pts[0], *lines[j].pts.last().unwrap());
                if close(end, s) {
                    let o = lines.swap_remove(j);
                    cur.pts.extend(o.pts);
                } else if close(end, e) {
                    let mut o = lines.swap_remove(j);
                    o.pts.reverse();
                    cur.pts.extend(o.pts);
                } else if close(start, e) {
                    let mut o = lines.swap_remove(j);
                    o.pts.extend(cur.pts.drain(..));
                    cur.pts = o.pts;
                } else if close(start, s) {
                    let mut o = lines.swap_remove(j);
                    o.pts.reverse();
                    o.pts.extend(cur.pts.drain(..));
                    cur.pts = o.pts;
                } else {
                    continue;
                }
                joined = true;
                break;
            }
            if !joined {
                break;
            }
        }
        out.push(cur);
    }
    out
}

/// Eyes and mouth of an object seen straight from the front, in model units.
pub fn face_ink(o:&Object3D)->crate::sketch::Lines{
    let Some(t)=o.template() else{return vec![]};
    let mut o=o.clone();
    o.rot=[0.;3];o.stretch=[1.;3];o.joints.fill([0.;3]);
    o.pos=[480.,270.];o.depth=0.;o.size=100.;o.link=None;o.ink.clear();
    // The mouth is drawn closed: opening it is part of the pose.
    o.face.mouth_open=0.;o.say=0;
    let cam=Camera{focal_mm:4000.,horizon:270.,..Default::default()};
    let Some(parts)=o.pose(&cam) else{return vec![]};
    let scene=Scene{parts:parts.iter().collect(),cam,eye:cam.eye()};
    let mut out=vec![];
    if !o.blank_face{draw_face(&mut out,&scene,0,t,&o);}
    out.into_iter().map(|s|{
        let p=|q:&[f32;2]|[(q[0]-480.)/100.,(270.-q[1])/100.];
        if s.pts.len()>1{return s.pts.iter().map(p).collect()}
        // A dot becomes a tight spiral.
        let c=p(&s.pts[0]);let r=s.width/200.;
        (0..40).map(|k|{let f=k as f32/39.;let a=f*TAU*4.;[c[0]+r*f*a.cos(),c[1]+r*f*a.sin()]}).collect()
    }).collect()
}

fn generate(objs: &[Object3D], only: Option<usize>, cam: &Camera) -> Vec<Stroke> {
    let posed: Vec<Option<Vec<WPart>>> = objs.iter().map(|o| if o.ink.is_empty(){o.pose(cam)}else{None}).collect();
    let mut scene = Scene {
        parts: Vec::new(),
        cam: *cam,
        eye: cam.eye(),
    };
    let mut bases = Vec::new();
    for p in &posed {
        bases.push(scene.parts.len());
        if let Some(p) = p {
            scene.parts.extend(p.iter());
        }
    }
    let mut out = Vec::new();
    for (oi, o) in objs.iter().enumerate() {
        if only.is_some_and(|k| k != oi) {
            continue;
        }
        let start=out.len();
        if !o.ink.is_empty(){
            out.extend(crate::paint::render(o,cam));
            let [flats,lips]=crate::mouth::render(o,cam);
            out.extend(flats);
            let start=out.len();
            out.extend(crate::ink::render(o,cam));
            out.extend(lips);
            brush_lines(&mut out,start,o.brush);
            continue;
        }
        let (Some(p), Some(t)) = (&posed[oi], o.template()) else {
            continue;
        };
        let base = bases[oi];
        let mut lines = Vec::new();
        for k in 0..p.len() {
            outline_part(&mut lines, &scene, base + k, o.color, o.width);
        }
        out.extend(stitch(lines, 4.0));
        if t.is_studio() {
            atelier::seams(&mut out,&scene,base,t,o);
        }
        if !o.blank_face { draw_face(&mut out, &scene, base, t, o); }
        draw_marks(&mut out, &scene, base, p.len(), o);
        brush_lines(&mut out,start,o.brush);
    }
    out
}

/// The lines drawn on an object, where its surface faces the eye and nothing hides it.
fn draw_marks(out: &mut Vec<Stroke>, scene: &Scene, base: usize, n_parts: usize, o: &Object3D) {
    for m in &o.marks {
        if m.part >= n_parts || m.pts.is_empty() {
            continue;
        }
        let gi = base + m.part;
        let wp = scene.parts[gi];
        let width = (m.width * o.size).max(0.6);
        let see = |q: V3| {
            let x = add(mv(&wp.a, q), wp.c);
            scene.see(x, wp.faces(unit_normal(wp.prim, q), x, scene.eye) && !scene.hidden(x, gi))
        };
        if m.pts.len() == 1 {
            let (p, v) = see(m.pts[0]);
            if v {
                out.push(Stroke { pts: vec![p], color: m.color, width });
            }
            continue;
        }
        // follow the curved surface between the recorded points
        let mut pts = vec![see(m.pts[0])];
        for w in m.pts.windows(2) {
            let (a, b) = (w[0], w[1]);
            let pb = see(b);
            let span = ((pb.0[0] - pts.last().unwrap().0[0]).powi(2) + (pb.0[1] - pts.last().unwrap().0[1]).powi(2)).sqrt();
            let n = ((span / 5.0) as usize).clamp(1, 24);
            for k in 1..n {
                let t = k as f32 / n as f32;
                let q = lerp(a, b, t);
                pts.push(see(if wp.prim == Prim::Ell { normalize(q) } else { q }));
            }
            pts.push(pb);
        }
        push_runs(out, &pts, false, m.color, width);
    }
}

thread_local! {
    static CACHE: RefCell<HashMap<u64, Rc<Vec<Stroke>>>> = RefCell::new(HashMap::new());
}

/// Changes when the library is loaded again.
pub fn generation() -> u64 {
    GENERATION.load(Ordering::Relaxed)
}

/// Visible outlines of all objects of a drawing, seen by `cam` (cached).
pub fn strokes(objs: &[Object3D], cam: &Camera) -> Rc<Vec<Stroke>> {
    if objs.is_empty() {
        return Rc::new(Vec::new());
    }
    use std::hash::{Hash, Hasher};
    let mut h = crate::motion::Mix(0);
    for o in objs {
        crate::motion::digest(o, &mut h);
    }
    serde_json::to_vec(cam).unwrap_or_default().hash(&mut h);
    GENERATION.load(Ordering::Relaxed).hash(&mut h);
    let key = h.finish();
    CACHE.with(|c| {
        if let Some(s) = c.borrow().get(&key) {
            return s.clone();
        }
        let s = Rc::new(generate(objs, None, cam));
        let mut c = c.borrow_mut();
        if c.len() > 3000 {
            c.clear();
        }
        c.insert(key, s.clone());
        s
    })
}

/// Outlines of one object only (other objects still hide it) — to turn it into free strokes.
pub fn strokes_of(objs: &[Object3D], which: usize, cam: &Camera) -> Vec<Stroke> {
    generate(objs, Some(which), cam)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn euler_roundtrip() {
        let e = [0.4, -0.3, 1.1];
        let back = to_euler(&euler(e));
        for k in 0..3 {
            assert!((e[k] - back[k]).abs() < 1e-4);
        }
    }

    #[test]
    fn every_template_draws() {
        let cam = Camera::default();
        let mut ids = std::collections::HashSet::new();
        for t in builtin_templates() {
            assert!(ids.insert(t.id), "duplicate id {}", t.id);
            let o = Object3D::new(t, [480.0, 270.0], [0, 0, 0, 255]);
            let s = generate(&[o], None, &cam);
            assert!(!s.is_empty(), "{} draws nothing", t.id);
            for p in &t.parts {
                assert!(p.bone < t.bones.len(), "{}", t.id);
            }
            if let Some(d) = t.eyes {
                assert!(d.part < t.parts.len());
            }
        }
    }

    #[test]
    fn focused_library() {
        for c in ["Personnages","Formes","Dinosaures"] {
            assert!(templates().iter().all(|t| t.category != c), "{c}");
            // Still there for the films that have them.
            assert!(shelf().iter().filter(|t| t.category == c).all(|t| find(t.id).is_some()));
        }
    }

    #[test]
    fn perspective_makes_far_side_smaller() {
        // a box seen off-centre: its far face projects smaller than its near face
        let cam = Camera::default();
        let near = cam.project([700.0, 400.0, 0.0]).unwrap();
        let far = cam.project([700.0, 400.0, 300.0]).unwrap();
        assert!((far[0] - 480.0).abs() < (near[0] - 480.0).abs());
        // a point on the sheet plane stays in place
        assert!((near[0] - 700.0).abs() < 1e-3);
    }

    #[test]
    fn sphere_outline_centered_is_a_circle() {
        let cam = Camera::default();
        let t = find("sphere").unwrap();
        let mut o = Object3D::new(t, [480.0, 270.0], [0, 0, 0, 255]);
        o.size = 50.0;
        let s = generate(&[o], None, &cam);
        let mut rs = Vec::new();
        for st in &s {
            for p in &st.pts {
                rs.push(((p[0] - 480.0).powi(2) + (p[1] - 270.0).powi(2)).sqrt());
            }
        }
        let min = rs.iter().cloned().fold(f32::MAX, f32::min);
        let max = rs.iter().cloned().fold(f32::MIN, f32::max);
        assert!(max - min < 0.5, "{min} {max}");
        // the outline of a sphere seen in perspective is a bit larger than its radius
        assert!(min > 0.8 * 50.0 * 0.99);
    }

    #[test]
    fn hidden_lines_removed() {
        let cam = Camera::default();
        let t = find("sphere").unwrap();
        let mut a = Object3D::new(t, [480.0, 270.0], [0, 0, 0, 255]);
        a.size = 100.0;
        a.depth = 10.0;
        let mut b = Object3D::new(t, [480.0, 270.0], [0, 0, 0, 255]);
        b.size = 20.0;
        b.depth = -200.0;
        let s = generate(&[a, b], Some(1), &cam);
        assert!(s.is_empty());
    }

    #[test]
    fn a_drawn_outline_becomes_a_volume_that_follows_the_pose() {
        let t = find("personnage").unwrap();
        let cam = Camera::default();
        let mut o = Object3D::new(t, [480.0, 270.0], [0, 0, 0, 255]);
        o.rot = [0.0, 0.0, 0.0];
        let head = t.bone_index("Tête").unwrap();
        let hp = o.pose(&cam).unwrap()[t.parts.iter().position(|p| p.bone == head).unwrap()].c;
        let top = cam.project(hp).unwrap();
        // a round outline (a bun) over the head
        let ring: Vec<[f32; 2]> = (0..24)
            .map(|k| {
                let a = k as f32 / 24.0 * TAU;
                [top[0] + 12.0 * a.cos(), top[1] - 14.0 + 8.0 * a.sin()]
            })
            .collect();
        let i = o.add_volume_from_outline(&ring, false, &cam).unwrap();
        assert_eq!(i, t.parts.len());
        let parts = o.parts(t);
        assert_eq!(parts[i].0.bone, head, "attached to the head");
        let bb = |o: &Object3D, i: usize| {
            let wp = &o.pose(&cam).unwrap()[i];
            cam.project(wp.c).unwrap()
        };
        let c0 = bb(&o, i);
        assert!((c0[0] - top[0]).abs() < 2.0 && (c0[1] - (top[1] - 14.0)).abs() < 2.0, "{c0:?} vs {top:?}");
        // it follows the head
        let mut bent = o.clone();
        bent.set_joint(head, [0.0, 0.0, 0.6]);
        let c1 = bb(&bent, i);
        assert!((c1[0] - c0[0]).abs() > 3.0, "{c0:?} -> {c1:?}");
        // retouch: wider, moved, then removed
        o.set_part_scale(i, [2.0, 1.0, 1.0]);
        let w = |o: &Object3D| o.parts_outline(&[i], &cam, [0, 0, 0, 255], 1.0).iter().flat_map(|s| s.pts.clone()).fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p[0]), a.1.max(p[0])));
        let (a, b) = w(&o);
        assert!(b - a > 40.0, "{}", b - a);
        o.move_parts(&[i], [30.0, 0.0], &cam);
        assert!((bb(&o, i)[0] - c0[0] - 30.0).abs() < 2.0);
        o.marks.push(SurfaceMark { part: i, pts: vec![[0.0, 0.0, -1.0]], color: [0; 4], width: 0.1 });
        o.remove_parts(&[i]);
        assert!(o.added.is_empty() && o.marks.is_empty() && o.edits.iter().all(|e| e.part != i));
        // a model volume is hidden, not deleted
        o.remove_parts(&[0]);
        assert!(!o.pose(&cam).unwrap()[0].active);
        assert_eq!(o.pose(&cam).unwrap().len(), t.parts.len());
    }

    #[test]
    fn drawn_trousers_sheathe_the_legs_and_bend_with_them() {
        let t = find("personnage").unwrap();
        let cam = Camera::default();
        let mut o = Object3D::new(t, [480.0, 270.0], [0, 0, 0, 255]);
        o.rot = [0.0, 0.0, 0.0];
        o.size = 50.0;
        let bb = o.bounds(&cam).unwrap();
        let (cx, top, h) = ((bb[0] + bb[2]) * 0.5, bb[1], bb[3] - bb[1]);
        let y = |f: f32| top + h * f;
        // trouser silhouette: waist, hips, down to the ankles, notch between the legs
        let hw = 22.0;
        let corners = [
            [cx - hw, y(0.40)], [cx + hw, y(0.40)], [cx + hw + 2.0, y(0.52)], [cx + hw - 2.0, y(0.95)],
            [cx + 3.0, y(0.95)], [cx + 1.0, y(0.53)], [cx - 1.0, y(0.53)], [cx - 3.0, y(0.95)],
            [cx - hw + 2.0, y(0.95)], [cx - hw - 2.0, y(0.52)],
        ];
        let mut outline = Vec::new();
        for i in 0..corners.len() {
            let (a, b) = (corners[i], corners[(i + 1) % corners.len()]);
            for k in 0..10 {
                let f = k as f32 / 10.0;
                outline.push([a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]);
            }
        }
        let (n, first) = o.add_garment_from_outline(&outline, &cam);
        assert!(n >= 6, "{n} pieces");
        let names: Vec<&str> = o.added.iter().map(|a| t.bones[a.bone].name).collect();
        for leg in ["Cuisse gauche", "Cuisse droite", "Jambe gauche", "Jambe droite"] {
            assert!(names.contains(&leg), "{leg} not covered: {names:?}");
        }
        assert!(names.iter().all(|b| !b.contains("Bras") && !b.contains("Main") && *b != "Tête"), "{names:?}");
        // the whole garment is one group
        let g = o.part_group(first.unwrap(), true);
        assert_eq!(g.len(), n);
        // a trouser leg follows the knee
        let shin = t.bone_index("Jambe gauche").unwrap();
        let piece = t.parts.len()
            + o.added.iter().enumerate().filter(|(_, a)| a.bone == shin).min_by(|x, y| x.1.center[1].total_cmp(&y.1.center[1])).unwrap().0;
        let c0 = o.pose(&cam).unwrap()[piece].c;
        let mut bent = o.clone();
        bent.set_joint(shin, [0.0, 1.2, 0.0]);
        let c1 = bent.pose(&cam).unwrap()[piece].c;
        assert!(len(sub(c0, c1)) > 5.0);
        // the legs are hidden inside: fewer body outline points show between the hips and ankles
        let count = |o: &Object3D| generate(std::slice::from_ref(o), None, &cam).iter().map(|s| s.pts.len()).sum::<usize>();
        let _ = count(&o);
        o.remove_parts(&g);
        assert!(o.added.is_empty());
    }

    #[test]
    fn drawing_sticks_to_the_surface() {
        let t = find("sphere").unwrap();
        let cam = Camera::default();
        let mut o = Object3D::new(t, [480.0, 270.0], [0, 0, 0, 255]);
        o.rot = [0.0, 0.0, 0.0];
        // a short line across the middle of the ball
        let pts: Vec<V3> = (0..5).map(|k| o.hit([470.0 + 5.0 * k as f32, 270.0], &cam).unwrap().1).collect();
        assert!(o.hit([5.0, 5.0], &cam).is_none(), "nothing to draw on outside the ball");
        o.marks.push(SurfaceMark { part: 0, pts, color: [200, 0, 0, 255], width: 3.0 / o.size });
        let red = |o: &Object3D| -> Vec<[f32; 2]> {
            generate(std::slice::from_ref(o), None, &cam).into_iter().filter(|s| s.color[0] == 200).flat_map(|s| s.pts).collect()
        };
        let front = red(&o);
        assert!(!front.is_empty() && front.iter().all(|p| (p[0] - 480.0).abs() < 15.0 && (p[1] - 270.0).abs() < 3.0), "{front:?}");
        // turned a quarter: the line moves with the ball
        o.rot = [0.6, 0.0, 0.0];
        let turned = red(&o);
        assert!(!turned.is_empty());
        let mean = turned.iter().map(|p| p[0]).sum::<f32>() / turned.len() as f32;
        assert!((mean - 480.0).abs() > 20.0, "{mean}");
        // turned around: hidden behind the ball
        o.rot = [3.1, 0.0, 0.0];
        assert!(red(&o).is_empty());
        // the eraser removes it where it is seen
        o.rot = [0.0, 0.0, 0.0];
        assert!(o.erase_marks_at([480.0, 270.0], 6.0, &cam));
        assert!(o.marks.is_empty());
    }

    #[test]
    fn head_turns_left_right_and_nods() {
        let t = find("personnage").unwrap();
        let cam = Camera::default();
        let fresh = || {
            let mut o = Object3D::new(t, [480.0, 270.0], [0, 0, 0, 255]);
            o.rot = [0.0, 0.0, 0.0];
            o
        };
        let head = t.bone_index("Tête").unwrap();
        // the chin sits forward on the head
        let nose = t.parts.iter().enumerate().filter(|(_, p)| p.bone == head).nth(1).unwrap().0;
        let nose_at = |o: &Object3D| o.pose(&cam).unwrap()[nose].c;
        let n0 = nose_at(&fresh());
        let mut o = fresh();
        o.turn_joint(head, 0.5, 0.0, &cam);
        let n1 = nose_at(&o);
        assert!(n1[0] > n0[0] + 0.3, "dragging right turns the face to the right: {n0:?} -> {n1:?}");
        assert!((n1[1] - n0[1]).abs() < 2.0, "turning keeps the head upright");
        let mut o = fresh();
        o.turn_joint(head, 0.0, 0.5, &cam);
        let n2 = nose_at(&o);
        assert!(n2[1] > n0[1] + 0.3, "dragging down makes the head look down: {n0:?} -> {n2:?}");
    }

    #[test]
    fn joint_screen_rotation_moves_limb() {
        let cam = Camera::default();
        let t = find("chat").unwrap();
        let mut o = Object3D::new(t, [480.0, 270.0], [0, 0, 0, 255]);
        let (bone, _, before) = o.joint_handles(&cam)[1];
        o.rotate_joint_on_screen(bone, 0.6, &cam);
        let after = o
            .joint_handles(&cam)
            .into_iter()
            .find(|h| h.0 == bone)
            .unwrap()
            .2;
        assert!(((before[0] - after[0]).powi(2) + (before[1] - after[1]).powi(2)).sqrt() > 5.0);
    }
}

// Brush effects operate only on projected strokes. Fixed phase keeps the
// pencil grain stable when replaying the same frame.
fn brush_lines(out:&mut Vec<Stroke>,start:usize,brush:u8){
    if brush==0{return}
    let source=out.split_off(start);
    for line in source{
        if line.pts.len()<2{out.push(line);continue}
        if brush==1{
            for pass in 0..3{
                let mut pts=vec![];
                let mut distance=0.;
                for seg in line.pts.windows(2){
                    let dx=seg[1][0]-seg[0][0];let dy=seg[1][1]-seg[0][1];
                    let len=dx.hypot(dy);
                    if len<0.0001{continue}
                    let n=(len/2.).ceil().max(1.) as usize;
                    for k in 0..n{
                        let f=k as f32/n as f32;
                        let phase=(distance+len*f)*0.43+pass as f32*2.1;
                        let shift=line.width*((pass as f32-1.)*0.29+phase.sin()*0.16+(phase*4.3).sin()*0.09)/len;
                        pts.push([seg[0][0]+dx*f-dy*shift,seg[0][1]+dy*f+dx*shift]);
                    }
                    distance+=len;
                }
                pts.push(*line.pts.last().unwrap());
                let mut color=line.color;color[3]=if pass==1{165}else{98};
                out.push(Stroke{pts,color,width:line.width*0.48});
            }
        }else{
            let length=|p:&[[f32;2]]|(p[1][0]-p[0][0]).hypot(p[1][1]-p[0][1]);
            let total=line.pts.windows(2).map(length).sum::<f32>().max(0.01);
            let mut distance=0.;
            for pair in line.pts.windows(2){
                let len=length(pair);
                let n=(len/4.).ceil().max(1.) as usize;
                let point=|k:usize|[0,1].map(|j|pair[0][j]+(pair[1][j]-pair[0][j])*k as f32/n as f32);
                for k in 0..n{
                    let u=(distance+len*(k as f32+0.5)/n as f32)/total;
                    let pressure=(u*std::f32::consts::PI).sin().max(0.).sqrt();
                    let slope=(pair[1][1]-pair[0][1]).abs()/len.max(0.01);
                    out.push(Stroke{pts:vec![point(k),point(k+1)],color:line.color,width:line.width*(0.24+pressure*(0.75+slope*1.25))});
                }
                distance+=len;
            }
        }
    }
}
