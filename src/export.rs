//! Turns drawings into pictures: MP4 video, animated GIF, PNG image sequence, storyboard sheet.

use crate::model::{Drawing, Project, CANVAS_H, CANVAS_W};
use crate::obj3d::Camera;
use image::{Rgba, RgbaImage};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
pub struct ExportStatus {
    pub running: bool,
    pub progress: f32,
    pub message: String,
    pub folder: Option<PathBuf>,
}

/// Paints a drawing on a picture (scaled to the picture's size).
#[cfg(test)]
pub fn render(img: &mut RgbaImage, d: &Drawing, cam: &Camera, ox: u32, oy: u32, w: u32, h: u32) {
    render_set(img, d, cam, &[], ox, oy, w, h);
}

/// A filled shape, with soft edges.
fn fill_shape(img: &mut RgbaImage, pts: &[[f32; 2]], color: [u8; 4], area: [f32; 4]) {
    const SUB: usize = 4;
    let y = |f: fn(f32, f32) -> f32, z: f32| pts.iter().map(|p| p[1]).fold(z, f);
    let y0 = y(f32::min, f32::MAX).max(area[1]).floor() as i64;
    let y1 = y(f32::max, f32::MIN).min(area[3]).ceil() as i64;
    let (x0, x1) = (area[0] as usize, area[2] as usize);
    let mut cov = vec![0f32; x1 - x0];
    for row in y0..y1 {
        cov.fill(0.0);
        for k in 0..SUB {
            let yy = row as f32 + (k as f32 + 0.5) / SUB as f32;
            let mut cross: Vec<f32> = (0..pts.len())
                .filter_map(|i| {
                    let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
                    ((a[1] <= yy) != (b[1] <= yy)).then(|| a[0] + (b[0] - a[0]) * (yy - a[1]) / (b[1] - a[1]))
                })
                .collect();
            cross.sort_by(f32::total_cmp);
            for c in cross.chunks_exact(2) {
                let (a, b) = (c[0].max(area[0]), c[1].min(area[2]));
                if b <= a {
                    continue;
                }
                for x in a as usize..(b.ceil() as usize).min(x1) {
                    let inside = (b.min(x as f32 + 1.0) - a.max(x as f32)).clamp(0.0, 1.0);
                    cov[x - x0] += inside / SUB as f32;
                }
            }
        }
        for (i, c) in cov.iter().enumerate().filter(|(_, c)| **c > 0.0) {
            let c = c.min(1.0) * color[3] as f32 / 255.0;
            let px = img.get_pixel_mut((x0 + i) as u32, row as u32);
            for k in 0..3 {
                px.0[k] = (px.0[k] as f32 * (1.0 - c) + color[k] as f32 * c).round() as u8;
            }
        }
    }
}

/// A cell of a faded backdrop: each point of the picture belongs to one cell only.
fn fill_cell(img: &mut RgbaImage, pts: &[[f32; 2]], color: [u8; 4], area: [f32; 4]) {
    let (lo, hi) = pts.iter().fold((f32::MAX, f32::MIN), |m, p| (m.0.min(p[1]), m.1.max(p[1])));
    let near = |v: f32, k: usize| (v.max(area[k]).min(area[k + 2]) - 0.5).ceil().max(0.0) as u32;
    let c = color[3] as f32 / 255.0;
    for row in near(lo, 1)..near(hi, 1) {
        let y = row as f32 + 0.5;
        let mut x = (f32::MAX, f32::MIN);
        for i in 0..pts.len() {
            let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
            if (a[1] <= y) != (b[1] <= y) {
                let v = a[0] + (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]);
                x = (x.0.min(v), x.1.max(v));
            }
        }
        if x.0 >= x.1 {
            continue;
        }
        for col in near(x.0, 0)..near(x.1, 0) {
            let px = img.get_pixel_mut(col, row);
            for k in 0..3 {
                px.0[k] = (px.0[k] as f32 * (1.0 - c) + color[k] as f32 * c).round() as u8;
            }
        }
    }
}

/// The same with the backdrops of the scene.
#[allow(clippy::too_many_arguments)]
pub fn render_set(img: &mut RgbaImage, d: &Drawing, cam: &Camera, decor: &[crate::stage::Plane], ox: u32, oy: u32, w: u32, h: u32) {
    let scale = w as f32 / CANVAS_W;
    for s in &crate::stage::picture(d, cam, decor) {
        if s.pts.is_empty() {
            continue;
        }
        if s.width <= 0.0 {
            let pts: Vec<[f32; 2]> = s.pts.iter().map(|p| [ox as f32 + p[0] * scale, oy as f32 + p[1] * scale]).collect();
            let fill = if s.width < 0. { fill_cell } else { fill_shape };
            fill(img, &pts, s.color, [ox as f32, oy as f32, (ox + w) as f32, (oy + h) as f32]);
            continue;
        }
        let r = (s.width * scale * 0.5).max(0.5);
        let pts: Vec<[f32; 2]> = s
            .pts
            .iter()
            .map(|p| [ox as f32 + p[0] * scale, oy as f32 + p[1] * scale])
            .collect();
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for p in &pts {
            x0 = x0.min(p[0]);
            y0 = y0.min(p[1]);
            x1 = x1.max(p[0]);
            y1 = y1.max(p[1]);
        }
        let bx0 = ((x0 - r - 1.0).floor().max(ox as f32)) as i64;
        let by0 = ((y0 - r - 1.0).floor().max(oy as f32)) as i64;
        let bx1 = ((x1 + r + 1.0).ceil().min((ox + w) as f32 - 1.0)) as i64;
        let by1 = ((y1 + r + 1.0).ceil().min((oy + h) as f32 - 1.0)) as i64;
        if bx1 < bx0 || by1 < by0 {
            continue;
        }
        let bw = (bx1 - bx0 + 1) as usize;
        let bh = (by1 - by0 + 1) as usize;
        let mut cov = vec![0f32; bw * bh];
        let segs: Vec<([f32; 2], [f32; 2])> = if pts.len() == 1 {
            vec![(pts[0], pts[0])]
        } else {
            pts.windows(2).map(|w| (w[0], w[1])).collect()
        };
        for (a, b) in segs {
            let sx0 = ((a[0].min(b[0]) - r - 1.0).floor() as i64).max(bx0);
            let sy0 = ((a[1].min(b[1]) - r - 1.0).floor() as i64).max(by0);
            let sx1 = ((a[0].max(b[0]) + r + 1.0).ceil() as i64).min(bx1);
            let sy1 = ((a[1].max(b[1]) + r + 1.0).ceil() as i64).min(by1);
            let abx = b[0] - a[0];
            let aby = b[1] - a[1];
            let len2 = abx * abx + aby * aby;
            for y in sy0..=sy1 {
                for x in sx0..=sx1 {
                    let px = x as f32 + 0.5;
                    let py = y as f32 + 0.5;
                    let t = if len2 > 0.0 {
                        (((px - a[0]) * abx + (py - a[1]) * aby) / len2).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let dx = px - (a[0] + abx * t);
                    let dy = py - (a[1] + aby * t);
                    let dist = (dx * dx + dy * dy).sqrt();
                    let c = (r + 0.5 - dist).clamp(0.0, 1.0);
                    if c > 0.0 {
                        let i = (y - by0) as usize * bw + (x - bx0) as usize;
                        if c > cov[i] {
                            cov[i] = c;
                        }
                    }
                }
            }
        }
        let alpha = s.color[3] as f32 / 255.0;
        for yy in 0..bh {
            for xx in 0..bw {
                let c = cov[yy * bw + xx] * alpha;
                if c <= 0.0 {
                    continue;
                }
                let px = img.get_pixel_mut((bx0 as usize + xx) as u32, (by0 as usize + yy) as u32);
                for k in 0..3 {
                    px.0[k] = (px.0[k] as f32 * (1.0 - c) + s.color[k] as f32 * c).round() as u8;
                }
            }
        }
    }
}

pub fn white(w: u32, h: u32) -> RgbaImage {
    RgbaImage::from_pixel(w, h, Rgba([255, 255, 255, 255]))
}

#[cfg(test)]
pub fn render_image(d: &Drawing, cam: &Camera, w: u32) -> RgbaImage {
    render_scene(d, cam, &[], w)
}

#[cfg(test)]
pub fn render_scene(d: &Drawing, cam: &Camera, decor: &[crate::stage::Plane], w: u32) -> RgbaImage {
    let h = (w as f32 * CANVAS_H / CANVAS_W).round() as u32;
    let mut img = white(w, h);
    render_set(&mut img, d, cam, decor, 0, 0, w, h);
    img
}

/// One image of the film.
pub fn render_shot(p: &Project, shot: crate::model::Shot, w: u32) -> RgbaImage {
    let d = p.drawing_for(shot).unwrap_or_default();
    let h = (w as f32 * CANVAS_H / CANVAS_W).round() as u32;
    let mut img = white(w, h);
    if let Some(s) = p.panels.get(shot.panel).and_then(|p| p.still.as_ref()) {
        s.lay(&mut img, [0, 0, w, h]);
    }
    render_set(&mut img, &d, &p.camera_for(shot), &p.decor_for(shot), 0, 0, w, h);
    if let Some(v) = p.veil_for(shot) {
        let (w, h) = (img.width() as f32, img.height() as f32);
        fill_cell(&mut img, &[[0., 0.], [w, 0.], [w, h], [0., h]], v.color, [0., 0., w, h]);
    }
    img
}

#[derive(Clone, Copy, PartialEq)]
pub enum ExportKind {
    Video,
    Gif,
    Png,
    Sheet,
}

pub fn start(project: Project, kind: ExportKind, width: u32, status: Arc<Mutex<ExportStatus>>) {
    {
        let mut s = status.lock().unwrap();
        *s = ExportStatus {
            running: true,
            progress: 0.0,
            message: "Exportation en cours…".into(),
            folder: None,
        };
    }
    std::thread::spawn(move || {
        let res = match kind {
            ExportKind::Video => export_video(&project, width, &status),
            ExportKind::Gif => export_gif(&project, width, &status),
            ExportKind::Png => export_png(&project, width, &status),
            ExportKind::Sheet => export_sheet(&project, &status),
        };
        let mut s = status.lock().unwrap();
        s.running = false;
        s.progress = 1.0;
        match res {
            Ok((msg, folder)) => {
                s.message = msg;
                s.folder = Some(folder);
            }
            Err(e) => s.message = format!("L'exportation a échoué : {e}"),
        }
    });
}

fn out_dir() -> Result<PathBuf, String> {
    let d = crate::model::projects_dir().join("Exports");
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    Ok(d)
}

fn set_progress(status: &Arc<Mutex<ExportStatus>>, p: f32) {
    status.lock().unwrap().progress = p;
}

/// The whole film as an MP4 video (H.264), one picture per film image.
fn export_video(p: &Project, width: u32, status: &Arc<Mutex<ExportStatus>>) -> Result<(String, PathBuf), String> {
    let dir = out_dir()?;
    let path = dir.join(format!("{}.mp4", crate::model::safe_file_name(&p.name)));
    let seq = p.film_sequence();
    if seq.is_empty() {
        return Err("le film est vide".into());
    }
    let w = crate::video::even(width);
    let h = crate::video::even((w as f32 * CANVAS_H / CANVAS_W).round() as u32);
    let mut mp4 = crate::video::Mp4Writer::new(w, h, p.fps)?;
    let total = seq.len();
    let mut last: Option<(crate::model::Shot, RgbaImage)> = None;
    for (i, shot) in seq.iter().enumerate() {
        if !matches!(&last, Some((s, _)) if s == shot) {
            last = Some((*shot, render_shot(p, *shot, w)));
        }
        if let Some((_, img)) = &last {
            mp4.push(img)?;
        }
        set_progress(status, (i + 1) as f32 / total as f32 * 0.98);
    }
    let bytes = mp4.finish()?;
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok((format!("Vidéo MP4 enregistrée : {}", path.display()), dir))
}

fn export_gif(
    p: &Project,
    width: u32,
    status: &Arc<Mutex<ExportStatus>>,
) -> Result<(String, PathBuf), String> {
    use image::codecs::gif::{GifEncoder, Repeat};
    use image::{Delay, Frame};
    let dir = out_dir()?;
    let path = dir.join(format!("{}.gif", crate::model::safe_file_name(&p.name)));
    let seq = p.film_sequence();
    if seq.is_empty() {
        return Err("le film est vide".into());
    }
    // merge identical consecutive images into one longer GIF frame
    let mut groups: Vec<(crate::model::Shot, u32)> = Vec::new();
    for s in seq {
        match groups.last_mut() {
            Some((last, n)) if *last == s => *n += 1,
            _ => groups.push((s, 1)),
        }
    }
    let file = std::fs::File::create(&path).map_err(|e| e.to_string())?;
    let mut enc = GifEncoder::new_with_speed(std::io::BufWriter::new(file), 10);
    enc.set_repeat(Repeat::Infinite).map_err(|e| e.to_string())?;
    let total = groups.len();
    for (i, (shot, n)) in groups.iter().enumerate() {
        let img = render_shot(p, *shot, width);
        let delay = Delay::from_numer_denom_ms(1000 * n, p.fps.max(1));
        enc.encode_frame(Frame::from_parts(img, 0, 0, delay))
            .map_err(|e| e.to_string())?;
        set_progress(status, (i + 1) as f32 / total as f32);
    }
    Ok((format!("GIF enregistré : {}", path.display()), dir))
}

fn export_png(
    p: &Project,
    width: u32,
    status: &Arc<Mutex<ExportStatus>>,
) -> Result<(String, PathBuf), String> {
    let dir = out_dir()?.join(format!("{} - images", crate::model::safe_file_name(&p.name)));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let seq = p.film_sequence();
    if seq.is_empty() {
        return Err("le film est vide".into());
    }
    let total = seq.len();
    let mut last: Option<(crate::model::Shot, RgbaImage)> = None;
    for (i, shot) in seq.iter().enumerate() {
        let img = match &last {
            Some((s, img)) if s == shot => img.clone(),
            _ => {
                render_shot(p, *shot, width)
            }
        };
        img.save(dir.join(format!("image_{:04}.png", i + 1)))
            .map_err(|e| e.to_string())?;
        last = Some((*shot, img));
        set_progress(status, (i + 1) as f32 / total as f32);
    }
    Ok((
        format!("{total} images enregistrées dans : {}", dir.display()),
        dir,
    ))
}

/// The storyboard as one printable sheet: 3 panels per row.
fn export_sheet(p: &Project, status: &Arc<Mutex<ExportStatus>>) -> Result<(String, PathBuf), String> {
    let dir = out_dir()?;
    let path = dir.join(format!("{} - planche.png", crate::model::safe_file_name(&p.name)));
    let cols = 3u32;
    let cw = 480u32;
    let ch = 270u32;
    let gap = 30u32;
    let rows = (p.panels.len() as u32).div_ceil(cols).max(1);
    let w = cols * cw + (cols + 1) * gap;
    let h = rows * ch + (rows + 1) * gap;
    let mut img = RgbaImage::from_pixel(w, h, Rgba([238, 236, 230, 255]));
    for (i, panel) in p.panels.iter().enumerate() {
        let c = i as u32 % cols;
        let r = i as u32 / cols;
        let x = gap + c * (cw + gap);
        let y = gap + r * (ch + gap);
        for yy in y.saturating_sub(2)..(y + ch + 2).min(h) {
            for xx in x.saturating_sub(2)..(x + cw + 2).min(w) {
                img.put_pixel(xx, yy, Rgba([40, 40, 50, 255]));
            }
        }
        for yy in y..y + ch {
            for xx in x..x + cw {
                img.put_pixel(xx, yy, Rgba([255, 255, 255, 255]));
            }
        }
        if let Some(s) = &panel.still {
            s.lay(&mut img, [x, y, cw, ch]);
        }
        render_set(&mut img, &panel.sketch, &panel.camera, &p.decor_at(i, None), x, y, cw, ch);
        set_progress(status, (i + 1) as f32 / p.panels.len() as f32);
    }
    img.save(&path).map_err(|e| e.to_string())?;
    Ok((format!("Planche enregistrée : {}", path.display()), dir))
}

pub fn open_folder(path: &std::path::Path) {
    #[cfg(target_os = "windows")]
    let cmd = "explorer";
    #[cfg(target_os = "macos")]
    let cmd = "open";
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    let cmd = "xdg-open";
    let _ = std::process::Command::new(cmd).arg(path).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::example_project;

    #[test]
    fn renders_and_encodes_gif() {
        let p = example_project();
        let img = render_image(&p.panels[0].frames[0].drawing, &Camera::default(), 480);
        assert_eq!(img.width(), 480);
        assert!(img.pixels().any(|px| px.0[0] < 200));
        let mut buf = Vec::new();
        {
            let mut enc = image::codecs::gif::GifEncoder::new(&mut buf);
            enc.encode_frame(image::Frame::new(img)).unwrap();
        }
        assert!(buf.len() > 100);
        assert_eq!(p.film_sequence().len(), 24 + 18 + 24);
    }

    #[test]
    fn eraser_splits_strokes() {
        let mut d = crate::model::Drawing::default();
        d.strokes.push(crate::model::Stroke {
            pts: (0..10).map(|i| [i as f32 * 10.0, 0.0]).collect(),
            color: [0, 0, 0, 255],
            width: 2.0,
        });
        assert!(d.erase_at([45.0, 0.0], 6.0));
        assert_eq!(d.strokes.len(), 2);
    }
}

#[cfg(test)]
mod preview {
    /// Renders every library object large (run with `cargo test -- --ignored`).
    #[test]
    #[ignore]
    fn library_sheet() {
        use crate::obj3d::*;
        let ts = templates();
        let cols = 6u32;
        let (cw, ch) = (320u32, 180u32);
        let rows = (ts.len() as u32).div_ceil(cols);
        let mut img = super::white(cols * cw, rows * ch);
        for (k, t) in ts.iter().enumerate() {
            let mut o = Object3D::new(t, [480.0, 290.0], [20, 20, 30, 255]);
            o.size = t.default_size * 1.7;
            o.width = 4.0;
            let d = crate::model::Drawing { strokes: vec![], objects: vec![o] };
            let mut tile = super::white(960, 540);
            super::render(&mut tile, &d, &Camera::default(), 0, 0, 960, 540);
            let small = image::imageops::resize(&tile, cw, ch, image::imageops::FilterType::Triangle);
            image::imageops::overlay(&mut img, &small, ((k as u32 % cols) * cw) as i64, ((k as u32 / cols) * ch) as i64);
        }
        std::fs::create_dir_all("shots").unwrap();
        img.save("shots/library.png").unwrap();
    }

    #[test]
    #[ignore]
    fn drawn_on_mannequin() {
        use crate::obj3d::*;
        let cam = Camera::default();
        let t = find("personnage").unwrap();
        let mut o = Object3D::new(t, [480.0, 270.0], [20, 20, 30, 255]);
        o.size = 470.0 / 8.0;
        o.rot = [0.0, 0.0, 0.0];
        // draw like the pencil does: follow screen polylines, one mark per volume crossed
        let draw = |o: &mut Object3D, line: &[[f32; 2]], color: [u8; 4]| {
            let mut cur: Option<usize> = None;
            for w in line.windows(2) {
                for k in 0..20 {
                    let f = k as f32 / 20.0;
                    let p = [w[0][0] + (w[1][0] - w[0][0]) * f, w[0][1] + (w[1][1] - w[0][1]) * f];
                    match o.hit(p, &cam) {
                        None => cur = None,
                        Some((part, u)) => match cur.filter(|&m| o.marks[m].part == part) {
                            Some(m) => o.marks[m].pts.push(u),
                            None => {
                                o.marks.push(SurfaceMark { part, pts: vec![u], color, width: 3.0 / o.size });
                                cur = Some(o.marks.len() - 1);
                            }
                        },
                    }
                }
            }
        };
        let bb = o.bounds(&cam).unwrap();
        let (cx, top, h) = ((bb[0] + bb[2]) * 0.5, bb[1], bb[3] - bb[1]);
        let y = |f: f32| top + h * f;
        // fringe of hair, V-neck, belt, trouser seams
        draw(&mut o, &[[cx - 22.0, y(0.06)], [cx - 8.0, y(0.045)], [cx + 8.0, y(0.05)], [cx + 22.0, y(0.065)]], [120, 70, 30, 255]);
        draw(&mut o, &[[cx - 30.0, y(0.17)], [cx, y(0.27)], [cx + 30.0, y(0.17)]], [40, 90, 200, 255]);
        draw(&mut o, &[[cx - 40.0, y(0.43)], [cx + 40.0, y(0.43)]], [180, 40, 40, 255]);
        let mut img = super::white(960 * 3, 540);
        let mut poses = vec![o.clone()];
        let mut o2 = o.clone();
        o2.rot = [0.7, 0.0, 0.0];
        poses.push(o2);
        let mut o3 = o.clone();
        o3.rot = [-0.5, 0.0, 0.0];
        let tb = |n: &str| t.bone_index(n).unwrap();
        o3.set_joint(tb("Tête"), [0.6, 0.2, 0.0]);
        o3.set_joint(tb("Torse"), [0.4, 0.0, 0.0]);
        o3.set_joint(tb("Bras droit"), [0.0, 0.0, -2.4]);
        poses.push(o3);
        for (k, o) in poses.into_iter().enumerate() {
            let d = crate::model::Drawing { strokes: vec![], objects: vec![o] };
            let mut tile = super::white(960, 540);
            super::render(&mut tile, &d, &cam, 0, 0, 960, 540);
            image::imageops::overlay(&mut img, &tile, (k * 960) as i64, 0);
        }
        img.save("shots/dessin_objet.png").unwrap();
    }

    #[test]
    #[ignore]
    fn modeled_mannequin() {
        use crate::obj3d::*;
        let cam = Camera::default();
        let t = find("femme").unwrap();
        let mut o = Object3D::new(t, [480.0, 270.0], [20, 20, 30, 255]);
        o.size = 470.0 / 8.0;
        o.rot = [0.0, 0.0, 0.0];
        let bb = o.bounds(&cam).unwrap();
        let (cx, top, h) = ((bb[0] + bb[2]) * 0.5, bb[1], bb[3] - bb[1]);
        let ellipse = |x: f32, y: f32, rx: f32, ry: f32| -> Vec<[f32; 2]> {
            (0..32).map(|k| {
                let a = k as f32 / 32.0 * std::f32::consts::TAU;
                [x + rx * a.cos(), y + ry * a.sin()]
            }).collect()
        };
        // a bun on top of the head, a skirt around the hips, a bag in the right hand
        o.add_volume_from_outline(&ellipse(cx, top + 4.0, 14.0, 10.0), false, &cam).unwrap();
        o.add_volume_from_outline(&ellipse(cx, top + h * 0.5, 44.0, 40.0), false, &cam).unwrap();
        let hand = t.bone_index("Main droite").unwrap();
        let hp = o.pose(&cam).unwrap()[t.parts.iter().rposition(|p| p.bone == hand).unwrap()].c;
        let hs = cam.project(hp).unwrap();
        let bag = vec![[hs[0] - 14.0, hs[1] + 6.0], [hs[0] + 14.0, hs[1] + 6.0], [hs[0] + 14.0, hs[1] + 34.0], [hs[0] - 14.0, hs[1] + 34.0], [hs[0] - 14.0, hs[1] + 6.0]];
        let mut dense = Vec::new();
        for w in bag.windows(2) {
            for k in 0..8 {
                let f = k as f32 / 8.0;
                dense.push([w[0][0] + (w[1][0] - w[0][0]) * f, w[0][1] + (w[1][1] - w[0][1]) * f]);
            }
        }
        o.add_volume_from_outline(&dense, true, &cam).unwrap();
        // heavier thighs
        let thigh = t.parts.iter().position(|p| p.bone == t.bone_index("Cuisse gauche").unwrap()).unwrap();
        for g in o.part_group(thigh, true) {
            o.set_part_scale(g, [1.4, 1.0, 1.4]);
        }
        let mut img = super::white(960 * 3, 540);
        let mut poses = vec![o.clone()];
        let mut o2 = o.clone();
        o2.rot = [0.8, 0.1, 0.0];
        poses.push(o2);
        let mut o3 = o.clone();
        o3.rot = [-0.4, 0.0, 0.0];
        let tb = |n: &str| t.bone_index(n).unwrap();
        o3.set_joint(tb("Tête"), [0.0, 0.0, 0.4]);
        o3.set_joint(tb("Bras droit"), [0.0, -1.2, 0.0]);
        o3.set_joint(tb("Cuisse gauche"), [0.0, -0.8, 0.0]);
        o3.set_joint(tb("Jambe gauche"), [0.0, 1.0, 0.0]);
        poses.push(o3);
        for (k, o) in poses.into_iter().enumerate() {
            let d = crate::model::Drawing { strokes: vec![], objects: vec![o] };
            let mut tile = super::white(960, 540);
            super::render(&mut tile, &d, &cam, 0, 0, 960, 540);
            image::imageops::overlay(&mut img, &tile, (k * 960) as i64, 0);
        }
        img.save("shots/modele.png").unwrap();
    }

    #[test]
    #[ignore]
    fn dressed_mannequin() {
        use crate::obj3d::*;
        let cam = Camera::default();
        let t = find("personnage").unwrap();
        let mut o = Object3D::new(t, [480.0, 270.0], [20, 20, 30, 255]);
        o.size = 470.0 / 8.0;
        o.rot = [0.0, 0.0, 0.0];
        let bb = o.bounds(&cam).unwrap();
        let (cx, top, h) = ((bb[0] + bb[2]) * 0.5, bb[1], bb[3] - bb[1]);
        let y = |f: f32| top + h * f;
        let dense = |corners: &[[f32; 2]]| -> Vec<[f32; 2]> {
            let mut v = Vec::new();
            for i in 0..corners.len() {
                let (a, b) = (corners[i], corners[(i + 1) % corners.len()]);
                for k in 0..12 {
                    let f = k as f32 / 12.0;
                    v.push([a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]);
                }
            }
            v
        };
        let hw = 26.0;
        let trousers = dense(&[
            [cx - hw, y(0.40)], [cx + hw, y(0.40)], [cx + hw + 3.0, y(0.52)], [cx + hw - 1.0, y(0.94)],
            [cx + 3.0, y(0.94)], [cx + 1.0, y(0.53)], [cx - 1.0, y(0.53)], [cx - 3.0, y(0.94)],
            [cx - hw + 1.0, y(0.94)], [cx - hw - 3.0, y(0.52)],
        ]);
        let (n1, _) = o.add_garment_from_outline(&trousers, &cam);
        // top with short sleeves: shoulders to the hips, sleeves to mid upper arm
        let sw = 62.0;
        let top_ = dense(&[
            [cx - 16.0, y(0.155)], [cx + 16.0, y(0.155)], [cx + sw, y(0.18)], [cx + sw + 4.0, y(0.30)],
            [cx + sw - 16.0, y(0.31)], [cx + 34.0, y(0.25)], [cx + 32.0, y(0.45)], [cx - 32.0, y(0.45)],
            [cx - 34.0, y(0.25)], [cx - sw + 16.0, y(0.31)], [cx - sw - 4.0, y(0.30)], [cx - sw, y(0.18)],
        ]);
        let (n2, _) = o.add_garment_from_outline(&top_, &cam);
        eprintln!("trousers {n1} pieces, top {n2} pieces");
        let mut img = super::white(960 * 3, 540);
        let mut poses = vec![o.clone()];
        let mut o2 = o.clone();
        o2.rot = [0.8, 0.1, 0.0];
        poses.push(o2);
        let mut o3 = o.clone();
        o3.rot = [1.4, 0.1, 0.0];
        let tb = |n: &str| t.bone_index(n).unwrap();
        o3.set_joint(tb("Cuisse gauche"), [0.0, -0.7, 0.0]);
        o3.set_joint(tb("Jambe gauche"), [0.0, 0.8, 0.0]);
        o3.set_joint(tb("Cuisse droite"), [0.0, 0.4, 0.0]);
        o3.set_joint(tb("Jambe droite"), [0.0, 0.5, 0.0]);
        o3.set_joint(tb("Bras gauche"), [0.0, 0.6, 0.0]);
        o3.set_joint(tb("Bras droit"), [0.0, -0.6, 0.0]);
        o3.set_joint(tb("Avant-bras droit"), [0.0, -0.8, 0.0]);
        poses.push(o3);
        for (k, o) in poses.into_iter().enumerate() {
            let d = crate::model::Drawing { strokes: vec![], objects: vec![o] };
            let mut tile = super::white(960, 540);
            super::render(&mut tile, &d, &cam, 0, 0, 960, 540);
            image::imageops::overlay(&mut img, &tile, (k * 960) as i64, 0);
        }
        img.save("shots/habille.png").unwrap();
    }

    #[test]
    #[ignore]
    fn example_video() {
        let p = crate::model::example_project();
        let mut w = crate::video::Mp4Writer::new(960, 540, p.fps).unwrap();
        for shot in p.film_sequence() {
            let d = p.drawing_for(shot).map(|d| d.into_owned()).unwrap_or_default();
            w.push(&super::render_image(&d, &p.camera_for(shot), 960)).unwrap();
        }
        std::fs::write("shots/exemple.mp4", w.finish().unwrap()).unwrap();
    }

    #[test]
    #[ignore]
    fn closeups() {
        use crate::obj3d::*;
        // the three mannequins, then posed like an artist's model, then animals
        let mut img = super::white(960 * 3, 540 * 3);
        let set = |o: &mut Object3D, name: &str, v: V3| {
            let t = o.template().unwrap();
            o.set_joint(t.bone_index(name).unwrap(), v);
        };
        let mut tiles: Vec<Object3D> = Vec::new();
        for id in ["personnage", "femme", "enfant"] {
            let t = find(id).unwrap();
            let mut o = Object3D::new(t, [480.0, 270.0], [20, 20, 30, 255]);
            o.size = 470.0 / 8.0;
            o.width = 2.5;
            tiles.push(o);
        }
        // pushing, walking, arms up
        let mut o = tiles[0].clone();
        o.rot = [1.2, 0.0, 0.0];
        set(&mut o, "Bras droit", [0.0, -1.5, 0.0]);
        set(&mut o, "Avant-bras droit", [0.0, -0.2, 0.0]);
        set(&mut o, "Main droite", [0.0, 0.9, 0.0]);
        tiles.push(o);
        let mut o = tiles[0].clone();
        o.rot = [1.4, 0.15, 0.0];
        set(&mut o, "Torse", [0.0, 0.35, 0.0]);
        set(&mut o, "Cuisse gauche", [0.0, -0.9, 0.0]);
        set(&mut o, "Jambe gauche", [0.0, 0.9, 0.0]);
        set(&mut o, "Cuisse droite", [0.0, 0.5, 0.0]);
        set(&mut o, "Jambe droite", [0.0, 0.6, 0.0]);
        set(&mut o, "Bras gauche", [0.0, 0.7, 0.0]);
        set(&mut o, "Bras droit", [0.0, -0.9, 0.0]);
        set(&mut o, "Avant-bras droit", [0.0, -0.9, 0.0]);
        set(&mut o, "Tête", [0.4, 0.0, 0.0]);
        tiles.push(o);
        let mut o = tiles[1].clone();
        o.rot = [0.3, 0.0, 0.0];
        set(&mut o, "Bras gauche", [0.0, 0.0, 2.7]);
        set(&mut o, "Bras droit", [0.0, 0.0, -2.7]);
        set(&mut o, "Avant-bras gauche", [0.0, 0.0, 0.2]);
        set(&mut o, "Avant-bras droit", [0.0, 0.0, -0.2]);
        tiles.push(o);
        for id in ["tete", "chat", "cheval"] {
            let t = find(id).unwrap();
            let mut o = Object3D::new(t, [480.0, 270.0], [20, 20, 30, 255]);
            o.size = t.default_size * 1.9;
            o.width = 2.5;
            tiles.push(o);
        }
        for (k, o) in tiles.into_iter().enumerate() {
            let d = crate::model::Drawing { strokes: vec![], objects: vec![o] };
            let mut tile = super::white(960, 540);
            super::render(&mut tile, &d, &Camera::default(), 0, 0, 960, 540);
            image::imageops::overlay(&mut img, &tile, ((k % 3) * 960) as i64, ((k / 3) * 540) as i64);
        }
        img.save("shots/closeups.png").unwrap();
    }
}
