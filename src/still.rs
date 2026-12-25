//! The surface of a case, under its drawing: a colour and an image, each more or less see-through.
//! The image is kept inside the project, so that nothing is lost when its file moves.
use crate::model::{CANVAS_H, CANVAS_W};
use image::{Rgba, RgbaImage};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::hash::Hasher;
use std::sync::Arc;

/// Longest side kept, in pixels.
pub const LONGEST: u32 = 1920;
/// Beyond this size a photo is kept as a JPEG.
const HEAVY: usize = 1_500_000;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Still {
    pub color: [u8; 3],
    /// From 0, the white of the paper, to 1.
    #[serde(default = "full", skip_serializing_if = "is_full")]
    pub alpha: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<Picture>,
    /// The same for the image, over the colour.
    #[serde(default = "full", skip_serializing_if = "is_full")]
    pub picture_alpha: f32,
    /// The image covers the whole screen, even if its edges are cut.
    #[serde(default)]
    pub fill: bool,
}
fn full() -> f32 { 1. }
fn is_full(v: &f32) -> bool { *v == 1. }
impl Still {
    /// White paper: what a case has when nothing was chosen.
    pub fn blank() -> Self {
        Self { color: [255; 3], alpha: 1., picture: None, picture_alpha: 1., fill: false }
    }
    pub fn image(picture: Picture) -> Self {
        Self { color: [0; 3], picture: Some(picture), ..Self::blank() }
    }
    /// Where the image goes on a screen of size 1 × 1, and the part of it that is seen:
    /// left, top, right, bottom.
    pub fn place(&self, img: &RgbaImage) -> ([f32; 4], [f32; 4]) {
        let k = (img.width() as f32 / img.height() as f32) / (CANVAS_W / CANVAS_H);
        let middle = |w: f32, h: f32| [0.5 - w * 0.5, 0.5 - h * 0.5, 0.5 + w * 0.5, 0.5 + h * 0.5];
        let all = [0., 0., 1., 1.];
        if self.fill { (all, middle((1. / k).min(1.), k.min(1.))) } else { (middle(k.min(1.), (1. / k).min(1.)), all) }
    }
    /// Lays it on a part of a picture.
    pub fn lay(&self, to: &mut RgbaImage, [x, y, w, h]: [u32; 4]) {
        let a = self.alpha.clamp(0., 1.);
        for j in y..(y + h).min(to.height()) {
            for i in x..(x + w).min(to.width()) {
                let p = to.get_pixel_mut(i, j);
                let mix = |k: usize| (self.color[k] as f32 * a + p.0[k] as f32 * (1. - a)).round() as u8;
                *p = Rgba([mix(0), mix(1), mix(2), 255]);
            }
        }
        let Some(p) = &self.picture else { return };
        let img = p.pixels();
        let (dst, src) = self.place(img);
        let on = |v: f32, size: u32| (v * size as f32).round() as u32;
        let (l, t) = (on(src[0], img.width()), on(src[1], img.height()));
        let part = image::imageops::crop_imm(img, l, t, (on(src[2], img.width()) - l).max(1), (on(src[3], img.height()) - t).max(1)).to_image();
        let (l, t) = (on(dst[0], w), on(dst[1], h));
        let mut part = image::imageops::resize(&part, (on(dst[2], w) - l).max(1), (on(dst[3], h) - t).max(1), image::imageops::FilterType::Triangle);
        if self.picture_alpha < 1. {
            for p in part.pixels_mut() { p.0[3] = (p.0[3] as f32 * self.picture_alpha.max(0.)).round() as u8; }
        }
        image::imageops::overlay(to, &part, (x + l) as i64, (y + t) as i64);
    }
}

/// An image, shared by all the copies of the case that shows it.
#[derive(Clone)]
pub struct Picture(Arc<Inner>);
struct Inner { file: Vec<u8>, img: RgbaImage, id: u64 }

impl Picture {
    pub fn new(img: RgbaImage) -> Result<Self, String> {
        let bad = |e: image::ImageError| format!("Cette image n’a pas pu être gardée : {e}");
        let mut file = std::io::Cursor::new(vec![]);
        img.write_to(&mut file, image::ImageFormat::Png).map_err(bad)?;
        let mut file = file.into_inner();
        if file.len() > HEAVY && img.pixels().all(|p| p.0[3] == 255) {
            file = vec![];
            let flat = image::DynamicImage::ImageRgba8(img.clone()).to_rgb8();
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut file, 92).encode_image(&flat).map_err(bad)?;
        }
        Ok(Self::from(file, img))
    }
    fn from(file: Vec<u8>, img: RgbaImage) -> Self {
        let mut h = crate::motion::Mix(11);
        h.write(&file);
        let id = h.finish();
        Self(Arc::new(Inner { file, img, id }))
    }
    pub fn pixels(&self) -> &RgbaImage { &self.0.img }
    /// The same number for the same image.
    pub fn id(&self) -> u64 { self.0.id }
}
impl PartialEq for Picture {
    fn eq(&self, o: &Self) -> bool { Arc::ptr_eq(&self.0, &o.0) || self.0.id == o.0.id && self.0.file == o.0.file }
}
impl Serialize for Picture {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&crate::library::b64(&self.0.file))
    }
}
impl<'de> Deserialize<'de> for Picture {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let file = unb64(&String::deserialize(d)?);
        // A damaged image must not keep the rest of the project from opening.
        let img = image::load_from_memory(&file).map(|i| i.to_rgba8()).unwrap_or_else(|_| RgbaImage::new(1, 1));
        Ok(Self::from(file, img))
    }
}
fn unb64(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut n) = (0u32, 0);
    for c in text.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        bits = bits << 6 | v as u32;
        n += 6;
        if n >= 8 { n -= 8; out.push((bits >> n) as u8); }
    }
    out
}
