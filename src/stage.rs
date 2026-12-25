//! The set around the models: a flat ground, upright backdrops to paint on, and the order
//! in which each thing hides what is behind it.
//!
//! World axes, in sheet pixels: x to the right, y down (the vertical, called Z on screen),
//! z away from the viewer (called Y on screen). The untouched camera looks straight at x/y.

use crate::haze::Fog;
use crate::model::{Drawing, Project, Stroke, CANVAS_H, CANVAS_W};
use crate::obj3d::{self, add, mul, mv, sub, transpose, Camera, Object3D, V3};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

/// Where the ground of a new case is seen on the sheet.
pub const GROUND: f32 = 440.;
/// Half the length of a backdrop, and its height.
const HALF: f32 = 900.;
const HIGH: f32 = 750.;
/// A model this close to the ground (sheet pixels) sticks to it.
const MAGNET: f32 = 14.;
const INK: [u8; 4] = [30, 30, 40, 255];
const GRID: [u8; 4] = [196, 192, 184, 255];

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Axis {
    /// Runs from left to right, facing the viewer.
    X,
    /// Runs away from the viewer, like a side wall.
    Y,
    /// Level, above the scene: a ceiling.
    Z,
    /// Level, and always on the ground.
    Floor,
}

/// Side of the squares of the ground.
pub const CELL: f32 = 100.;
/// The nearest line of the grid (`from` is the place of one of them).
pub fn align(v: f32, from: f32) -> f32 {
    from + ((v - from) / CELL).round() * CELL
}

/// A flat backdrop, upright or level: transparent, except for what is painted on it.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Plane {
    pub id: u64,
    pub axis: Axis,
    /// Distance behind the sheet (X), place from left to right (Y), height above the ground (Z).
    pub at: f32,
    #[serde(default)]
    pub fill: Option<[u8; 4]>,
    #[serde(default)]
    pub hidden: bool,
    /// Along the backdrop, then the height in the world; on a level one, from left to right,
    /// then away from the viewer.
    #[serde(default)]
    pub strokes: Vec<Stroke>,
    /// Its painting slides along it, in units per second, coming back on the other side.
    #[serde(default, skip_serializing_if = "is_still")]
    pub scroll: [f32; 2],
    /// What comes back is turned over, so that the edges always meet.
    #[serde(default = "yes", skip_serializing_if = "Clone::clone")]
    pub mirror: bool,
    /// Stays sharp in the fog.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub clear: bool,
    /// Where all this stands at the image shown (see `Project::decor_at`).
    #[serde(skip)]
    pub now: Now,
}
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Now {
    pub shift: [f32; 2],
}
fn yes() -> bool { true }
fn is_still(v: &[f32; 2]) -> bool { *v == [0.; 2] }

impl Plane {
    pub fn new(axis: Axis, decor: &[Plane]) -> Self {
        let n = decor.iter().filter(|p| p.axis == axis).count();
        let at = match axis {
            Axis::X => 300. + 200. * n as f32,
            // One on the left, one on the right, then further out.
            Axis::Y => CANVAS_W * 0.5 + (if n % 2 == 0 { -1. } else { 1. }) * (400. + CELL * (n / 2) as f32),
            Axis::Z => 400. + CELL * n as f32,
            Axis::Floor => 0.,
        };
        Self { id: crate::motion::new_uid(), axis, at, fill: None, hidden: false, strokes: vec![], scroll: [0.; 2], mirror: true, clear: false, now: Now::default() }
    }
    /// It is not the same from one image of the case to the next.
    pub fn moves(&self) -> bool {
        !self.hidden && self.scroll != [0.; 2]
    }
    /// The painting alone, still, to paint on it.
    pub fn bare(&self) -> Self {
        Plane { scroll: [0.; 2], now: Now::default(), ..self.clone() }
    }
    pub fn is_level(&self) -> bool {
        matches!(self.axis, Axis::Z | Axis::Floor)
    }
    /// The world axis this backdrop is crossed along, and the two it is painted along.
    fn through(&self) -> usize {
        match self.axis { Axis::X => 2, Axis::Y => 0, Axis::Z | Axis::Floor => 1 }
    }
    fn along(&self) -> [usize; 2] {
        match self.axis { Axis::X => [0, 1], Axis::Y => [2, 1], Axis::Z | Axis::Floor => [0, 2] }
    }
    /// Its place along the axis it is crossed along.
    fn place(&self, ground: f32) -> f32 {
        match self.axis { Axis::X | Axis::Y => self.at, Axis::Z => ground - self.at, Axis::Floor => ground }
    }
    pub fn point(&self, uv: [f32; 2], ground: f32) -> V3 {
        let mut p = [0.; 3];
        let [a, b] = self.along();
        p[self.through()] = self.place(ground);
        p[a] = uv[0];
        p[b] = uv[1];
        p
    }
    /// From where to where it goes, along its two directions. All these edges are lines of the grid.
    pub fn span(&self, ground: f32) -> [[f32; 2]; 2] {
        let x = [CANVAS_W * 0.5 - HALF, CANVAS_W * 0.5 + HALF];
        let z = [400. - HALF, 400. + HALF];
        match self.axis { Axis::X => [x, [ground - HIGH, ground]], Axis::Y => [z, [ground - HIGH, ground]], Axis::Z | Axis::Floor => [x, z] }
    }
    fn corners(&self, ground: f32, [u, v]: [[f32; 2]; 2]) -> [V3; 4] {
        [[u[0], v[1]], [u[1], v[1]], [u[1], v[0]], [u[0], v[0]]].map(|q| self.point(q, ground))
    }
    /// Its edges on the sheet.
    pub fn frame(&self, cam: &Camera) -> Vec<[f32; 2]> {
        let g = floor(cam);
        flat(&self.corners(g, self.span(g)), cam)
    }
    /// The point of the backdrop seen at `q`, and how much smaller things look there.
    pub fn hit(&self, q: [f32; 2], cam: &Camera) -> Option<([f32; 2], f32)> {
        let (e, d) = ray(q, cam);
        let g = floor(cam);
        let c = self.through();
        if d[c].abs() < 1e-6 { return None }
        let t = (self.place(g) - e[c]) / d[c];
        if t <= 0. { return None }
        let p = add(e, mul(d, t));
        let uv = self.along().map(|k| p[k]);
        let s = self.span(g);
        (0..2).all(|k| uv[k] >= s[k][0] && uv[k] <= s[k][1]).then(|| (uv, 1. / shrink(cam.view().apply(p), cam)))
    }
    /// The camera brought in front of this backdrop (above it, for a level one), to paint on it.
    pub fn facing(&self, cam: &Camera) -> Camera {
        let g = floor(cam);
        let quarter = std::f32::consts::FRAC_PI_2;
        let level = self.is_level();
        let yaw = match self.axis { Axis::Y => if self.at < CANVAS_W * 0.5 { quarter } else { -quarter }, _ => 0. };
        let mut c = Camera { yaw, pitch: if level { quarter } else { 0. }, shift: [0.; 3], fog: None, horizon: if level { CANVAS_H * 0.5 } else { g }, zoom: 1., ..*cam };
        let [u, v] = self.span(g);
        // The middle of a level one in the middle of the sheet; an upright one stands at the bottom.
        let p = c.view().apply(self.point([(u[0] + u[1]) * 0.5, if level { (v[0] + v[1]) * 0.5 } else { g }], g));
        let (k, y) = if level { (0.28, CANVAS_H * 0.5) } else { (0.5, 510.) };
        c.shift = [CANVAS_W * 0.5 - p[0], c.horizon + (y - c.horizon) / k - p[1], c.dist() / k - c.dist() - p[2]];
        c
    }
}

fn floor(cam: &Camera) -> f32 {
    cam.ground.unwrap_or(CANVAS_H)
}
fn shrink(p: V3, cam: &Camera) -> f32 {
    cam.scale(p[2])
}
/// The line of sight through a point of the sheet, in the world: the eye and a direction.
pub fn ray(q: [f32; 2], cam: &Camera) -> (V3, V3) {
    let v = cam.view();
    let back = transpose(&v.m);
    let e = cam.eye();
    (mv(&back, sub(e, v.t)), mv(&back, sub(cam.unproject(q, 0.), e)))
}
/// Where the line of sight meets the level plane at height `y`.
pub fn level(q: [f32; 2], y: f32, cam: &Camera) -> Option<V3> {
    let (e, d) = ray(q, cam);
    if d[1].abs() < 1e-6 { return None }
    let t = (y - e[1]) / d[1];
    (t > 0. && t < 40.).then(|| add(e, mul(d, t)))
}

// ---------------------------------------------------------------- models on the ground

/// The lowest point of a model, as a height in the world.
pub fn foot(o: &Object3D) -> Option<f32> {
    thread_local! {static CACHE: RefCell<HashMap<u64, Option<f32>>> = RefCell::new(HashMap::new());}
    let mut h = crate::motion::Mix(1);
    let mut o0 = o.clone();
    // The place itself doesn't matter: a model that only travels is measured once.
    o0.pos = [0.; 2];
    o0.depth = 0.;
    crate::motion::digest(&o0, &mut h);
    let key = h.finish();
    let f = CACHE.with(|c| c.borrow().get(&key).copied()).unwrap_or_else(|| {
        // From very far away, heights on the sheet are heights in the world.
        let far = Camera { focal_mm: 2e5, horizon: 0., ..Default::default() };
        let f = if o0.ink.is_empty() {
            o0.pose(&far).and_then(|w| w.iter().filter(|w| w.active).map(|w| w.hi[1]).reduce(f32::max))
        } else {
            crate::paint::placed(&o0, &far).and_then(|v| v.iter().map(|p| p[1]).reduce(f32::max))
        };
        CACHE.with(|c| {
            let mut c = c.borrow_mut();
            if c.len() > 4000 { c.clear(); }
            c.insert(key, f);
        });
        f
    });
    Some(f? + o.pos[1])
}
/// Puts a model that belongs on the ground back on it.
pub fn settle(o: &mut Object3D, cam: &Camera) {
    if let (true, Some(g)) = (o.grounded, cam.ground) {
        if let Some(f) = foot(o) { o.pos[1] += g - f; }
    }
}
/// Height above the ground.
pub fn height(o: &Object3D, cam: &Camera) -> Option<f32> {
    Some(cam.ground? - foot(o)?)
}
/// A model moved to the height `y` by hand: near the ground it sticks to it.
pub fn drop_at(o: &mut Object3D, y: f32, was: bool, cam: &Camera) {
    o.pos[1] = y;
    let Some(h) = height(o, cam) else { return };
    o.grounded = h.abs() <= MAGNET || was && h < 0.;
    settle(o, cam);
}
/// Every image where this model stands on the ground (all the models when `uid` is 0).
pub fn settle_all(p: &mut Project, uid: u64) {
    for p in &mut p.panels {
        let cam = p.camera;
        for d in std::iter::once(&mut p.sketch).chain(p.frames.iter_mut().map(|f| &mut f.drawing)) {
            for o in d.objects.iter_mut().filter(|o| uid == 0 || o.uid == uid) { settle(o, &cam); }
        }
    }
}

/// Projects made before the scene had a ground: nothing moves on the sheet, the ground goes
/// under the models that are already there.
pub fn upgrade(p: &mut Project) {
    for d in p.panels.iter_mut().flat_map(|p| &mut p.decor) {
        // Only those still where they were first put, between two lines.
        match d.axis {
            Axis::Y if [60., -60., -180., 960., 1080.].contains(&d.at) => d.at = align(d.at, CANVAS_W * 0.5),
            Axis::X if [450., 750., 1050.].contains(&d.at) => d.at = align(d.at, 0.),
            _ => {}
        }
    }
    if p.panels.iter().all(|p| p.camera.ground.is_some()) { return }
    for p in p.panels.iter_mut().filter(|p| p.camera.ground.is_none()) {
        let cam = p.camera;
        for d in std::iter::once(&mut p.sketch).chain(p.frames.iter_mut().map(|f| &mut f.drawing)) {
            for o in d.objects.iter_mut().filter(|o| o.depth != 0.) {
                let q = cam.unproject(o.pos, -o.depth.min(cam.dist() - 20.));
                o.pos = [q[0], q[1]];
            }
        }
    }
    let low = p.panels.iter().find_map(|p| p.sketch.objects.iter().filter_map(foot).reduce(f32::max));
    let g = low.filter(|g| (200. ..CANVAS_H - 5.).contains(g)).unwrap_or(GROUND);
    for p in p.panels.iter_mut().filter(|p| p.camera.ground.is_none()) {
        p.camera.ground = Some(g);
        for d in std::iter::once(&mut p.sketch).chain(p.frames.iter_mut().map(|f| &mut f.drawing)) {
            for o in &mut d.objects { o.grounded = foot(o).is_some_and(|f| (f - g).abs() < 6.); }
        }
    }
}

// ---------------------------------------------------------------- from the world to the sheet

/// A flat shape on the sheet, cut where it would pass behind the eye.
fn flat(world: &[V3], cam: &Camera) -> Vec<[f32; 2]> {
    let v = cam.view();
    let pts: Vec<V3> = world.iter().map(|p| v.apply(*p)).collect();
    let near = cam.dist() * 0.06 - cam.dist();
    let mut out = vec![];
    for (i, &a) in pts.iter().enumerate() {
        let b = pts[(i + 1) % pts.len()];
        if a[2] >= near { out.push(a); }
        if (a[2] >= near) != (b[2] >= near) {
            out.push(obj3d::lerp(a, b, (near - a[2]) / (b[2] - a[2])));
        }
    }
    out.into_iter().filter_map(|p| cam.project(p)).collect()
}
/// A line of the world. On a backdrop (crossed along the axis `on`), its width is the one of
/// real paint: it shrinks with the distance, and flattens when seen at a slant.
fn line(out: &mut Vec<Stroke>, world: &[V3], color: [u8; 4], width: f32, on: Option<usize>, cam: &Camera) {
    let v = cam.view();
    let near = cam.dist() * 0.06 - cam.dist();
    let across = on.map(|c| [0, 1, 2].map(|k| v.m[k][c]));
    if let [p] = world {
        let p = v.apply(*p);
        if p[2] < near { return }
        let Some(c) = on else {
            out.extend(cam.project(p).map(|q| Stroke { pts: vec![q], color, width }));
            return
        };
        // A dot of paint is a disc lying on the backdrop.
        let [a, b] = [(c + 1) % 3, (c + 2) % 3].map(|c| [0, 1, 2].map(|k| v.m[k][c] * width * 0.5));
        let pts: Vec<_> = (0..28).map(|i| {
            let (s, c) = (i as f32 / 28. * std::f32::consts::TAU).sin_cos();
            cam.near(add(p, add(mul(a, c), mul(b, s))))
        }).collect();
        shape(out, pts, color);
        return
    }
    if let (Some(c), Some(n)) = (on, across) {
        // Broad paint seen at a slant: each stretch lies flat, with its round ends.
        let nearest = world.iter().map(|p| shrink(v.apply(*p), cam)).filter(|k| *k > 0.05).fold(f32::MAX, f32::min);
        if n[2].abs() < 0.995 && color[3] == 255 && width / nearest > 3. {
            return ribbon(out, world, color, width, c, cam);
        }
    }
    let size = |a: V3, b: V3| {
        let Some(n) = across else { return width };
        let side = mul(obj3d::normalize(obj3d::cross(n, sub(b, a))), width * 0.5);
        let m = obj3d::lerp(a, b, 0.5);
        let (p, q) = (cam.near(add(m, side)), cam.near(sub(m, side)));
        let (a, b) = (cam.near(a), cam.near(b));
        let (t, n) = ([b[0] - a[0], b[1] - a[1]], [q[0] - p[0], q[1] - p[1]]);
        (t[0] * n[1] - t[1] * n[0]).abs() / t[0].hypot(t[1]).max(1e-4)
    };
    let mut run: Vec<[f32; 2]> = vec![];
    let (mut first, mut last) = (1f32, 1f32);
    let mut close = |run: &mut Vec<[f32; 2]>, a: f32, b: f32| {
        let pts = std::mem::take(run);
        let w = (a * b).sqrt();
        // Seen edge-on, paint has no thickness.
        if pts.len() > 1 && w > 0.12 { out.push(Stroke { pts, color, width: w.max(0.3) }); }
    };
    for w in world.windows(2) {
        let (mut a, mut b) = (v.apply(w[0]), v.apply(w[1]));
        if obj3d::len(sub(b, a)) < 1e-5 { continue }
        if a[2] < near && b[2] < near { close(&mut run, first, last); continue }
        let cut = |a: V3, b: V3| obj3d::lerp(a, b, (near - a[2]) / (b[2] - a[2]));
        let leaving = b[2] < near;
        if a[2] < near { close(&mut run, first, last); a = cut(a, b); } else if leaving { b = cut(a, b); }
        let n = if on.is_some() { (((shrink(a, cam) / shrink(b, cam)).ln().abs() / 0.15).ceil() as usize).clamp(1, 24) } else { 1 };
        for i in 0..n {
            let (c, d) = (obj3d::lerp(a, b, i as f32 / n as f32), obj3d::lerp(a, b, (i + 1) as f32 / n as f32));
            let w = size(c, d);
            if !run.is_empty() && (w.max(1e-3) / first.max(1e-3)).ln().abs() > 0.2 { close(&mut run, first, last); }
            if run.is_empty() { first = w; run.push(cam.near(c)); }
            run.push(cam.near(d));
            last = w;
        }
        if leaving { close(&mut run, first, last); }
    }
    close(&mut run, first, last);
}
/// Broad paint lying on a backdrop, as it is seen: one flat shape for each stretch.
fn ribbon(out: &mut Vec<Stroke>, world: &[V3], color: [u8; 4], width: f32, c: usize, cam: &Camera) {
    let v = cam.view();
    let near = cam.dist() * 0.06 - cam.dist();
    let mut a = world[0];
    for (i, &b) in world.iter().enumerate().skip(1) {
        let d = sub(b, a);
        let long = obj3d::len(d);
        // Points very close together add nothing to broad paint.
        if long < 1e-4 || long < width * 0.06 && i + 1 < world.len() { continue }
        let t = mul(d, width * 0.5 / long);
        let mut n = [0.; 3];
        n[c] = 1.;
        let side = obj3d::cross(n, t);
        let round: Vec<V3> = (0..26).map(|k| {
            let (end, k) = if k < 13 { (b, k) } else { (a, k - 1) };
            let (s, c) = (k as f32 / 12. * std::f32::consts::PI - std::f32::consts::FRAC_PI_2).sin_cos();
            v.apply(add(end, add(mul(t, c), mul(side, s))))
        }).collect();
        // Only the part in front of the eye.
        let mut pts = vec![];
        for (k, &p) in round.iter().enumerate() {
            let q = round[(k + 1) % round.len()];
            if p[2] >= near { pts.push(cam.near(p)); }
            if (p[2] < near) != (q[2] < near) { pts.push(cam.near(obj3d::lerp(p, q, (near - p[2]) / (q[2] - p[2])))); }
        }
        shape(out, pts, color);
        a = b;
    }
}
/// A filled shape, unless it is seen edge-on.
fn shape(out: &mut Vec<Stroke>, pts: Vec<[f32; 2]>, color: [u8; 4]) {
    let area: f32 = pts.iter().zip(pts.iter().cycle().skip(1)).map(|(a, b)| a[0] * b[1] - a[1] * b[0]).sum();
    if pts.len() > 2 && area.abs() > 1. { out.push(Stroke { pts, color, width: 0. }); }
}

/// How far from the sheet a place is, once the camera has turned.
fn deep(p: V3, cam: &Camera) -> f32 {
    cam.view().apply(p)[2] - cam.shift[2]
}

/// The ground: a line when the eye is level with it, a grid when it is seen from above.
pub fn ground(cam: &Camera, guide: Option<[u8; 4]>) -> Vec<Stroke> {
    let mut out = vec![];
    let Some(g) = cam.ground else { return out };
    let up = g - ray([0.; 2], cam).0[1];
    let line_only = up < 1.5 || guide.is_some() && cam.straight();
    if line_only {
        let side = mul(transpose(&cam.view().m).map(|r| r[0]), 6000.);
        let p = [CANVAS_W * 0.5, g, 0.];
        line(&mut out, &[sub(p, side), add(p, side)], guide.unwrap_or(INK), if guide.is_some() { 1.5 } else { 2.5 }, None, cam);
        return out;
    }
    let color = guide.unwrap_or(GRID);
    for i in -12..=12 {
        let x = CANVAS_W * 0.5 + i as f32 * CELL;
        let z = 400. + i as f32 * CELL;
        for (a, b) in [([x, g, -800.], [x, g, 1600.]), ([CANVAS_W * 0.5 - 1200., g, z], [CANVAS_W * 0.5 + 1200., g, z])] {
            let Some(fog) = cam.fog.filter(|_| guide.is_none()) else { line(&mut out, &[a, b], color, 1., None, cam); continue };
            // In short lengths, each in its own mist.
            for k in 0..24 {
                let (p, q) = (obj3d::lerp(a, b, k as f32 / 24.), obj3d::lerp(a, b, (k + 1) as f32 / 24.));
                line(&mut out, &[p, q], fog.tint(color, fog.at(deep(obj3d::lerp(p, q, 0.5), cam))), 1., None, cam);
            }
        }
    }
    out
}

// ---------------------------------------------------------------- the whole picture

fn hull(mut p: Vec<[f32; 2]>) -> Vec<[f32; 2]> {
    p.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    let turn = |o: [f32; 2], a: [f32; 2], b: [f32; 2]| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let half = |it: &mut dyn Iterator<Item = [f32; 2]>| {
        let mut h: Vec<[f32; 2]> = vec![];
        for q in it {
            while h.len() > 1 && turn(h[h.len() - 2], h[h.len() - 1], q) <= 0. { h.pop(); }
            h.push(q);
        }
        h.pop();
        h
    };
    let mut a = half(&mut p.iter().copied());
    a.extend(half(&mut p.iter().rev().copied()));
    a
}
/// White paper in the shape of a model, so that it hides what is behind it.
fn cutout(o: &Object3D, cam: &Camera) -> Vec<Stroke> {
    let white = [255; 4];
    if !o.ink.is_empty() { return crate::paint::silhouette(o, cam, white) }
    let paper = |pts: Vec<V3>| Stroke { pts: hull(pts.into_iter().map(|p| cam.near(p)).collect()), color: white, width: 0. };
    o.pose(cam).unwrap_or_default().iter().filter(|w| w.active).map(|w| {
        let mut pts = vec![];
        if w.prim == obj3d::Prim::Box {
            for k in 0..8 {
                let s = |b: usize| if k >> b & 1 == 0 { -1. } else { 1. };
                pts.push(add(mv(&w.a, [s(0), s(1), s(2)]), w.c));
            }
        } else {
            for i in 0..=10 {
                let (s, c) = (std::f32::consts::PI * i as f32 / 10.).sin_cos();
                for j in 0..20 {
                    let (sa, ca) = (std::f32::consts::TAU * j as f32 / 20.).sin_cos();
                    pts.push(add(mv(&w.a, [s * ca, c, s * sa]), w.c));
                }
            }
        }
        paper(pts)
    }).filter(|s| s.pts.len() > 2).collect()
}

/// Models of another image, seen through the paper: hidden by the backdrops in front of them.
pub struct Ghost<'a> { pub objects: Cow<'a, [Object3D]>, pub cam: Camera }
/// A part of the picture; `ghost`: the other image it comes from.
pub struct Layer { pub strokes: Rc<Vec<Stroke>>, pub ghost: Option<usize> }
/// The set and the models, from the farthest to the nearest.
pub struct Set {
    pub layers: Vec<Layer>,
    /// No backdrop comes after this place.
    pub cut: usize,
}

struct Painter<'a> {
    objects: &'a [Object3D],
    ghosts: &'a [Ghost<'a>],
    decor: &'a [Plane],
    cam: &'a Camera,
    eye: V3,
    /// One number for each backdrop, that changes with its look.
    marks: Vec<u64>,
    /// Lines only, as long as there is nothing to hide.
    bare: bool,
    set: Set,
    out: Vec<Stroke>,
}
/// A backdrop, or the piece of it on one side of another one.
#[derive(Clone, Copy)]
struct Piece { plane: usize, span: [[f32; 2]; 2] }

impl Painter<'_> {
    /// The image a model belongs to: the ghosts, then the present one.
    fn image(&self, g: usize) -> &[Object3D] {
        self.ghosts.get(g).map_or(self.objects, |g| &g.objects)
    }
    /// From the farthest to the nearest: each backdrop parts what is behind from what is in front.
    /// A model is given by its image and its number in it.
    fn paint(&mut self, pieces: &[Piece], models: &[(usize, usize)]) {
        let Some((first, rest)) = pieces.split_first() else { return self.leaf(models) };
        let p = &self.decor[first.plane];
        let g = floor(self.cam);
        let (c, at) = (p.through(), p.place(g));
        let mine = self.eye[c] > at;
        let mut sides: [(Vec<Piece>, Vec<(usize, usize)>); 2] = Default::default();
        let side = |v: f32| ((v > at) == mine) as usize;
        for r in rest {
            let q = &self.decor[r.plane];
            let Some(k) = q.along().iter().position(|&a| a == c) else { sides[side(q.place(g))].0.push(*r); continue };
            for part in [[r.span[k][0], r.span[k][1].min(at)], [r.span[k][0].max(at), r.span[k][1]]] {
                if part[1] <= part[0] { continue }
                let mut span = r.span;
                span[k] = part;
                sides[side((part[0] + part[1]) * 0.5)].0.push(Piece { span, ..*r });
            }
        }
        for &(g, i) in models { sides[side(self.image(g)[i].place()[c])].1.push((g, i)); }
        let [far, near] = sides;
        self.paint(&far.0, &far.1);
        let mut h = crate::motion::Mix(2);
        (self.marks[first.plane], first.span.map(|s| s.map(f32::to_bits))).hash(&mut h);
        serde_json::to_vec(self.cam).unwrap_or_default().hash(&mut h);
        let strokes = kept(h.finish(), || { self.piece(first); std::mem::take(&mut self.out) });
        self.set.layers.push(Layer { strokes, ghost: None });
        self.set.cut = self.set.layers.len();
        self.paint(&near.0, &near.1);
    }
    /// Models with no backdrop between them.
    fn leaf(&mut self, models: &[(usize, usize)]) {
        for g in 0..=self.ghosts.len() {
            let list: Vec<usize> = models.iter().filter(|m| m.0 == g).map(|m| m.1).collect();
            if list.is_empty() { continue }
            let ghost = self.ghosts.get(g);
            let (objects, cam) = ghost.map_or((self.objects, self.cam), |g| (&g.objects, &g.cam));
            let strokes = if (ghost.is_some() || self.bare) && list.len() == objects.len() { obj3d::strokes(objects, cam) } else {
                let mut h = crate::motion::Mix(3 + ghost.is_some() as u64);
                for o in objects { crate::motion::digest(o, &mut h); }
                (&list, obj3d::generation()).hash(&mut h);
                serde_json::to_vec(cam).unwrap_or_default().hash(&mut h);
                kept(h.finish(), || {
                    if ghost.is_some() { return list.iter().flat_map(|&i| obj3d::strokes_of(objects, i, cam)).collect() }
                    self.models(&list);
                    std::mem::take(&mut self.out)
                })
            };
            self.set.layers.push(Layer { strokes, ghost: ghost.map(|_| g) });
        }
    }
    fn piece(&mut self, piece: &Piece) {
        let p = &self.decor[piece.plane];
        let g = floor(self.cam);
        let cam = self.cam;
        self.paper(piece);
        let Some(fog) = cam.fog.filter(|_| !p.clear) else { return };
        // The fog is the same everywhere on it when all its corners are as far.
        let far = p.corners(g, piece.span).map(|q| deep(q, cam));
        let (lo, hi) = far.iter().fold((f32::MAX, f32::MIN), |m, z| (m.0.min(*z), m.1.max(*z)));
        if hi <= fog.from || lo >= fog.to || hi - lo < 4. {
            let k = fog.at(lo);
            for s in &mut self.out { s.color = fog.tint(s.color, k); }
            return
        }
        let c = p.through();
        let (eye, at) = (ray([0.; 2], cam).0, p.place(g));
        let look = |q: [f32; 2]| {
            let d = ray(q, cam).1;
            let t = (at - eye[c]) / d[c];
            // Toward the horizon, as thick as it gets.
            if !t.is_finite() || t <= 0. { return fog.strength }
            fog.at(deep(add(eye, mul(d, t)), cam))
        };
        self.out = crate::haze::sheet(&self.out, &fog, &look);
    }
    /// The colour and the painting of a backdrop, as they are.
    fn paper(&mut self, piece: &Piece) {
        let p = &self.decor[piece.plane];
        let g = floor(self.cam);
        if let Some(color) = p.fill {
            shape(&mut self.out, flat(&p.corners(g, piece.span), self.cam), color);
        }
        let inside = |q: &[f32; 2]| (0..2).all(|k| q[k] >= piece.span[k][0] && q[k] <= piece.span[k][1]);
        let on = Some(p.through());
        // What slides out on one side comes back on the other.
        // Each copy: a direction (-1 when turned over) and a distance.
        let turns = [0, 1].map(|k| {
            let [a, b] = p.span(g)[k];
            let (size, shift) = (b - a, p.now.shift[k]);
            if shift == 0. { return vec![(1., 0.)] }
            let d = shift.rem_euclid(size);
            let odd = p.mirror && (shift / size).floor().rem_euclid(2.) == 1.;
            let copy = |odd: bool, d: f32| if odd { (-1., a + b + d) } else { (1., d) };
            vec![copy(odd, d), copy(odd != p.mirror, d - size)]
        });
        let copies: Vec<[(f32, f32); 2]> = turns[1].iter().flat_map(|v| turns[0].iter().map(move |u| [*u, *v])).collect();
        for (s, d) in p.strokes.iter().flat_map(|s| copies.iter().map(move |d| (s, *d))) {
            let by = |q: [f32; 2]| [q[0] * d[0].0 + d[0].1, q[1] * d[1].0 + d[1].1];
            if let [q] = s.pts[..] {
                let q = by(q);
                if inside(&q) { line(&mut self.out, &[p.point(q, g)], s.color, s.width, on, self.cam); }
                continue;
            }
            let mut run: Vec<V3> = vec![];
            for w in s.pts.windows(2) {
                let (a, b) = (by(w[0]), by(w[1]));
                // The part of this stretch that lies on this piece.
                let (mut t0, mut t1) = (0f32, 1f32);
                for k in 0..2 {
                    let d = b[k] - a[k];
                    let [lo, hi] = piece.span[k];
                    if d.abs() < 1e-6 {
                        if a[k] < lo || a[k] > hi { t1 = -1.; }
                    } else {
                        let (x, y) = ((lo - a[k]) / d, (hi - a[k]) / d);
                        t0 = t0.max(x.min(y));
                        t1 = t1.min(x.max(y));
                    }
                }
                let at = |t: f32| p.point([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t], g);
                if t1 >= t0 {
                    if t0 > 0. || run.is_empty() {
                        if run.len() > 1 { line(&mut self.out, &run, s.color, s.width, on, self.cam); }
                        run = vec![at(t0)];
                    }
                    run.push(at(t1));
                }
                if t1 < 1. {
                    if run.len() > 1 { line(&mut self.out, &run, s.color, s.width, on, self.cam); }
                    run.clear();
                }
            }
            if run.len() > 1 { line(&mut self.out, &run, s.color, s.width, on, self.cam); }
        }
    }
    fn models(&mut self, models: &[usize]) {
        let v = self.cam.view();
        let deep = |i: usize| v.apply(self.objects[i].place())[2];
        let mut order: Vec<usize> = models.to_vec();
        order.sort_by(|&a, &b| deep(b).total_cmp(&deep(a)));
        for i in order {
            // Behind the eye there is nothing to see.
            if !self.cam.straight() && deep(i) + self.cam.dist() < 40. { continue }
            let from = self.out.len();
            self.out.extend(cutout(&self.objects[i], self.cam));
            self.out.extend(obj3d::strokes_of(self.objects, i, &Camera { fog: None, ..*self.cam }));
            if let Some(f) = self.cam.fog.filter(|f| f.models) {
                let k = f.at(deep(i) - self.cam.shift[2]);
                if k > 0. { for s in &mut self.out[from..] { s.color = f.tint(s.color, k); } }
            }
        }
    }
}

fn shown(decor: &[Plane]) -> impl Iterator<Item = (usize, &Plane)> {
    decor.iter().enumerate().filter(|(_, p)| !p.hidden && (p.fill.is_some() || !p.strokes.is_empty()))
}
fn mark(p: &Plane) -> u64 {
    let mut h = crate::motion::Mix(5);
    (p.axis as u8, p.at.to_bits(), p.fill, p.strokes.len(), p.now.shift.map(f32::to_bits), p.clear, p.mirror).hash(&mut h);
    for s in &p.strokes {
        (s.color, s.width.to_bits(), s.pts.len()).hash(&mut h);
        for q in &s.pts { h.write_u64((q[0].to_bits() as u64) << 32 | q[1].to_bits() as u64); }
    }
    h.finish()
}
fn kept(key: u64, make: impl FnOnce() -> Vec<Stroke>) -> Rc<Vec<Stroke>> {
    thread_local! {static CACHE: RefCell<(HashMap<u64, Rc<Vec<Stroke>>>, usize)> = RefCell::default();}
    if let Some(v) = CACHE.with(|c| c.borrow().0.get(&key).cloned()) { return v }
    let v = Rc::new(make());
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        // A backdrop that changes at every image must not fill the memory.
        if c.0.len() > 3000 || c.1 > 400_000 { *c = Default::default(); }
        c.1 += v.len();
        c.0.insert(key, v.clone());
    });
    v
}
fn sky(f: &Fog) -> Stroke {
    Stroke { pts: vec![[0., 0.], [CANVAS_W, 0.], [CANVAS_W, CANVAS_H], [0., CANVAS_H]], color: f.tint([255; 4], f.strength), width: 0. }
}
/// The ground, the backdrops, the models and those of other images: each hides what is behind it.
/// A stroke of width 0 is a filled shape.
pub fn scene(objects: &[Object3D], ghosts: &[Ghost], cam: &Camera, decor: &[Plane]) -> Set {
    let pieces: Vec<Piece> = shown(decor).map(|(plane, p)| Piece { plane, span: p.span(floor(cam)) }).collect();
    let mut p = Painter {
        objects, ghosts, decor, cam,
        eye: ray([0.; 2], cam).0,
        marks: decor.iter().map(mark).collect(),
        bare: pieces.is_empty() && !cam.opaque && cam.fog.is_none(),
        set: Set { layers: vec![], cut: 0 },
        out: vec![],
    };
    // Beyond everything, there is only fog.
    let mut far: Vec<Stroke> = cam.fog.filter(|f| f.strength > 0.).iter().map(sky).collect();
    if cam.ground_line { far.extend(ground(cam, None)); }
    if !far.is_empty() {
        p.set.layers.push(Layer { strokes: Rc::new(far), ghost: None });
        p.set.cut = 1;
    }
    let models: Vec<(usize, usize)> = (0..=ghosts.len()).flat_map(|g| (0..p.image(g).len()).map(move |i| (g, i))).collect();
    p.paint(&pieces, &models);
    p.set
}
/// The same with the pencil lines on top, as in the film.
pub fn picture(d: &Drawing, cam: &Camera, decor: &[Plane]) -> Vec<Stroke> {
    let set = scene(&d.objects, &[], cam, decor);
    let mut v: Vec<Stroke> = set.layers.iter().flat_map(|l| l.strokes.iter().cloned()).collect();
    v.extend(d.strokes.iter().cloned());
    v
}
