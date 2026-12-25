//! Fog with the distance, and scenes that come out of a colour or go into one. A backdrop
//! in the fog is laid down as a single sheet of colour, so that its own strokes never show
//! through each other.
use crate::model::{Stroke, CANVAS_H, CANVAS_W};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Fog of a scene. Distances are measured away from the sheet, wherever the camera slides.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Fog {
    pub color: [u8; 3],
    /// Where it begins, and where it is thickest.
    pub from: f32,
    pub to: f32,
    /// How much it hides at its thickest.
    pub strength: f32,
    /// The models disappear in it too.
    pub models: bool,
}
impl Default for Fog {
    fn default() -> Self {
        Self { color: [222, 229, 236], from: 0., to: 1500., strength: 0.9, models: true }
    }
}
impl Fog {
    pub fn at(&self, z: f32) -> f32 {
        ((z - self.from) / (self.to - self.from).max(1.)).clamp(0., 1.) * self.strength
    }
    pub fn tint(&self, c: [u8; 4], k: f32) -> [u8; 4] {
        let m = |i: usize| (c[i] as f32 + (self.color[i] as f32 - c[i] as f32) * k).round() as u8;
        [m(0), m(1), m(2), c[3]]
    }
    /// From one case to the next, it comes and goes little by little.
    pub fn mix(a: Option<Fog>, b: Option<Fog>, t: f32) -> Option<Fog> {
        let none = |f: Fog| Fog { strength: 0., ..f };
        let (a, b) = match (a, b) { (None, None) => return None, (Some(a), None) => (a, none(a)), (None, Some(b)) => (none(b), b), (Some(a), Some(b)) => (a, b) };
        let m = |a: f32, b: f32| a + (b - a) * t;
        Some(Fog {
            color: [0, 1, 2].map(|k| m(a.color[k] as f32, b.color[k] as f32).round() as u8),
            from: m(a.from, b.from), to: m(a.to, b.to), strength: m(a.strength, b.strength),
            models: if t < 0.5 { a.models } else { b.models },
        })
    }
}

/// A scene that comes out of a colour, or goes into it, little by little.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Dissolve {
    pub color: [u8; 3],
    /// How long it takes.
    pub secs: f32,
}

type Span = (f32, f32, [u8; 4]);

pub fn over(top: [u8; 4], under: [u8; 4]) -> [u8; 4] {
    let (a, b) = (top[3] as f32 / 255., under[3] as f32 / 255.);
    let all = a + b * (1. - a);
    let m = |k: usize| ((top[k] as f32 * a + under[k] as f32 * b * (1. - a)) / all.max(1e-4)).round() as u8;
    [m(0), m(1), m(2), (all * 255.).round() as u8]
}
/// Lays intervals of one colour over a line of the picture.
fn cover(line: &mut Vec<Span>, mut new: Vec<(f32, f32)>, color: [u8; 4]) {
    new.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut runs: Vec<(f32, f32)> = vec![];
    for (a, b) in new {
        match runs.last_mut() { Some(r) if a <= r.1 => r.1 = r.1.max(b), _ => runs.push((a, b)) }
    }
    let mut out: Vec<Span> = vec![];
    let mut put = |a: f32, b: f32, c: [u8; 4]| {
        if b - a < 1e-4 { return }
        match out.last_mut() { Some(l) if l.2 == c && a - l.1 < 1e-3 => l.1 = b, _ => out.push((a, b, c)) }
    };
    let old = std::mem::take(line);
    let mut cuts: Vec<f32> = old.iter().flat_map(|s| [s.0, s.1]).chain(runs.iter().flat_map(|r| [r.0, r.1])).collect();
    cuts.sort_by(f32::total_cmp);
    let (mut i, mut j) = (0, 0);
    for w in cuts.windows(2) {
        let m = (w[0] + w[1]) * 0.5;
        while i < old.len() && old[i].1 <= m { i += 1; }
        while j < runs.len() && runs[j].1 <= m { j += 1; }
        let under = old.get(i).filter(|s| s.0 <= m).map(|s| s.2);
        let top = runs.get(j).is_some_and(|r| r.0 <= m);
        match (top, under) {
            (true, Some(u)) if color[3] < 255 => put(w[0], w[1], over(color, u)),
            (true, _) => put(w[0], w[1], color),
            (false, Some(u)) => put(w[0], w[1], u),
            _ => {}
        }
    }
    *line = out;
}
/// The part of a thick line that crosses the height `y`.
fn capsule(a: [f32; 2], b: [f32; 2], r: f32, y: f32) -> Option<(f32, f32)> {
    let mut m = (f32::MAX, f32::MIN);
    let mut add = |x: f32| m = (m.0.min(x), m.1.max(x));
    for p in [a, b] {
        let h = r * r - (y - p[1]).powi(2);
        if h > 0. { add(p[0] - h.sqrt()); add(p[0] + h.sqrt()); }
    }
    let d = [b[0] - a[0], b[1] - a[1]];
    let l = d[0].hypot(d[1]);
    if l > 1e-5 && d[1].abs() > 1e-5 {
        for s in [-r, r] {
            let n = [-d[1] / l * s, d[0] / l * s];
            let t = (y - a[1] - n[1]) / d[1];
            if (0. ..=1.).contains(&t) { add(a[0] + n[0] + d[0] * t); }
        }
    }
    (m.0 < m.1).then_some(m)
}

/// Lays the strokes over some lines of the picture, from the line `first` on.
fn lay(strokes: &[Stroke], first: usize, lines: &mut [Vec<Span>]) {
    // A hair below each line of pixels, so that level edges fall on one side.
    let height = |i: usize| (first + i) as f32 + 0.003;
    let count = lines.len();
    let mut new: Vec<Vec<(f32, f32)>> = vec![vec![]; count];
    for s in strokes {
        let r = (s.width * 0.5).max(0.);
        // Numbered within this group of lines.
        let rows = |a: f32, b: f32| (((a - r).max(0.).floor() as usize).max(first) - first)..(((b + r).max(-1.).ceil() + 1.) as usize).saturating_sub(first).min(count);
        let (lo, hi) = s.pts.iter().fold((f32::MAX, f32::MIN), |m, p| (m.0.min(p[1]), m.1.max(p[1])));
        if hi + r < 0. || lo - r > CANVAS_H { continue }
        if s.width <= 0. {
            for i in rows(lo, hi) {
                let y = height(i);
                let mut x: Vec<f32> = (0..s.pts.len()).filter_map(|k| {
                    let (a, b) = (s.pts[k], s.pts[(k + 1) % s.pts.len()]);
                    ((a[1] <= y) != (b[1] <= y)).then(|| a[0] + (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]))
                }).collect();
                x.sort_by(f32::total_cmp);
                new[i].extend(x.chunks_exact(2).map(|c| (c[0], c[1])));
            }
        } else {
            for k in 0..s.pts.len().max(2) - 1 {
                let (a, b) = (s.pts[k], s.pts[(k + 1).min(s.pts.len() - 1)]);
                for i in rows(a[1].min(b[1]), a[1].max(b[1])) { new[i].extend(capsule(a, b, r, height(i))); }
            }
        }
        for i in rows(lo, hi) {
            let mut v = std::mem::take(&mut new[i]);
            v.retain_mut(|v| { *v = (v.0.max(0.), v.1.min(CANVAS_W)); v.0 < v.1 });
            if !v.is_empty() { cover(&mut lines[i], v, s.color); }
        }
    }
}

/// Turns the strokes of a backdrop into one sheet of colour, without overlaps, as deep
/// in the fog as `look` says at each place. The cells have a width of -1: filled, side by side,
/// with hard edges.
pub fn sheet(strokes: &[Stroke], fog: &Fog, look: &dyn Fn([f32; 2]) -> f32) -> Vec<Stroke> {
    const ROWS: usize = CANVAS_H as usize;
    const STEP: f32 = 12.;
    const LEVELS: f32 = 72.;
    let mut lines: Vec<Vec<Span>> = vec![vec![]; ROWS + 1];
    // The lines don't depend on each other: a big painting is shared out.
    let hands = if strokes.len() < 12 { 1 } else { std::thread::available_parallelism().map_or(1, |n| n.get().clamp(1, 6)) };
    let share = (ROWS + 1).div_ceil(hands);
    std::thread::scope(|all| {
        for (k, part) in lines.chunks_mut(share).enumerate() {
            if hands == 1 { lay(strokes, k * share, part); } else { all.spawn(move || lay(strokes, k * share, part)); }
        }
    });
    let mut out: Vec<Stroke> = vec![];
    // Cells that go straight down are the same as the one above.
    let mut open: HashMap<(u32, u32, [u8; 4]), (usize, f32)> = HashMap::new();
    // `l`, `r`: its left and right edges, at the top then at the bottom.
    let mut cell = |l: (f32, f32), r: (f32, f32), y: (f32, f32), c: [u8; 4]| {
        let straight = l.0 == l.1 && r.0 == r.1;
        let key = (l.0.to_bits(), r.0.to_bits(), c);
        if let Some((i, end)) = open.get_mut(&key).filter(|o| straight && o.1 == y.0) {
            out[*i].pts[2][1] = y.1;
            out[*i].pts[3][1] = y.1;
            *end = y.1;
            return
        }
        if straight { open.insert(key, (out.len(), y.1)); }
        out.push(Stroke { pts: vec![[l.0, y.0], [r.0, y.0], [r.1, y.1], [l.1, y.1]], color: c, width: -1. });
    };
    let mut band = |top: &[Span], low: &[Span], y: (f32, f32)| {
        let mid = (y.0 + y.1) * 0.5;
        for (t, l) in top.iter().zip(low) {
            let level = |x: f32| (look([x, mid]) * LEVELS).round() as i32;
            let ink = |f: i32| fog.tint(t.2, f as f32 / LEVELS);
            let (first, last) = (t.0.min(l.0), t.1.max(l.1));
            let (inner, outer) = (t.0.max(l.0), t.1.min(l.1));
            let mut from = (t.0, l.0);
            let mut now = level((first + inner.min(last)) * 0.5);
            let mut x = (inner / STEP).floor() * STEP + STEP;
            while x < outer {
                let next = level((x + STEP * 0.5).min(outer));
                if next != now {
                    let c = ink(now);
                    if c[3] > 0 { cell(from, (x, x), y, c); }
                    from = (x, x);
                    now = next;
                }
                x += STEP;
            }
            let c = ink(now);
            if c[3] > 0 { cell(from, (t.1, l.1), y, c); }
        }
    };
    for i in 0..ROWS {
        let (a, b) = (&lines[i], &lines[i + 1]);
        let y = i as f32;
        let same = a.len() == b.len() && a.iter().zip(b).all(|(p, q)| p.2 == q.2 && p.0 < q.1 && q.0 < p.1);
        if same { band(a, b, (y, y + 1.)); } else { band(a, a, (y, y + 0.5)); band(b, b, (y + 0.5, y + 1.)); }
    }
    out
}
