//! MP4 video (H.264) written without any outside program: the pictures are
//! compressed with OpenH264 and packed into a standard MP4 file that any
//! video player or editor can open.

use image::RgbaImage;
use openh264::encoder::{BitRate, Encoder, EncoderConfig, FrameRate, IntraFramePeriod};
use openh264::formats::{RgbaSliceU8, YUVBuffer};
use openh264::OpenH264API;

/// Collects the compressed pictures of one video.
pub struct Mp4Writer {
    enc: Encoder,
    w: u32,
    h: u32,
    fps: u32,
    sps: Vec<u8>,
    pps: Vec<u8>,
    data: Vec<u8>,
    sizes: Vec<u32>,
    durations: Vec<u32>,
    keys: Vec<u32>,
}

/// H.264 needs even picture sizes.
pub fn even(v: u32) -> u32 {
    (v.max(16) / 2) * 2
}

impl Mp4Writer {
    pub fn new(w: u32, h: u32, fps: u32) -> Result<Self, String> {
        let (w, h) = (even(w), even(h));
        let fps = fps.clamp(1, 120);
        // line drawings compress very well: about 0.12 bit per pixel
        let bps = ((w * h) as f32 * fps as f32 * 0.12).clamp(300_000.0, 20_000_000.0) as u32;
        let cfg = EncoderConfig::new()
            .bitrate(BitRate::from_bps(bps))
            .max_frame_rate(FrameRate::from_hz(fps as f32))
            .skip_frames(false)
            .intra_frame_period(IntraFramePeriod::from_num_frames(fps * 2));
        let enc = Encoder::with_api_config(OpenH264API::from_source(), cfg).map_err(|e| e.to_string())?;
        Ok(Self {
            enc,
            w,
            h,
            fps,
            sps: Vec::new(),
            pps: Vec::new(),
            data: Vec::new(),
            sizes: Vec::new(),
            durations: Vec::new(),
            keys: Vec::new(),
        })
    }

    /// Adds one picture (it is cropped or padded to the video size).
    pub fn push(&mut self, img: &RgbaImage) -> Result<(), String> {
        let img = if img.width() != self.w || img.height() != self.h {
            let mut c = RgbaImage::from_pixel(self.w, self.h, image::Rgba([255, 255, 255, 255]));
            image::imageops::overlay(&mut c, img, 0, 0);
            c
        } else {
            img.clone()
        };
        let yuv = YUVBuffer::from_rgb_source(RgbaSliceU8::new(img.as_raw(), (self.w as usize, self.h as usize)));
        let bs = self.enc.encode(&yuv).map_err(|e| e.to_string())?;
        let mut sample = Vec::new();
        let mut key = false;
        for l in 0..bs.num_layers() {
            let Some(layer) = bs.layer(l) else { continue };
            for n in 0..layer.nal_count() {
                let Some(nal) = layer.nal_unit(n) else { continue };
                let nal = strip_start_code(nal);
                if nal.is_empty() {
                    continue;
                }
                match nal[0] & 0x1f {
                    7 => {
                        if self.sps.is_empty() {
                            self.sps = nal.to_vec();
                        }
                    }
                    8 => {
                        if self.pps.is_empty() {
                            self.pps = nal.to_vec();
                        }
                    }
                    t => {
                        if t == 5 {
                            key = true;
                        }
                        sample.extend_from_slice(&(nal.len() as u32).to_be_bytes());
                        sample.extend_from_slice(nal);
                    }
                }
            }
        }
        if sample.is_empty() {
            // nothing came out: show the previous picture longer
            match self.durations.last_mut() {
                Some(d) => *d += 1,
                None => return Ok(()),
            }
            return Ok(());
        }
        self.data.extend_from_slice(&sample);
        self.sizes.push(sample.len() as u32);
        self.durations.push(1);
        if key {
            self.keys.push(self.sizes.len() as u32);
        }
        Ok(())
    }

    /// The finished MP4 file.
    pub fn finish(self) -> Result<Vec<u8>, String> {
        if self.sizes.is_empty() || self.sps.len() < 4 || self.pps.is_empty() {
            return Err("la vidéo est vide".into());
        }
        let total: u32 = self.durations.iter().sum();
        let mut out = Vec::new();
        out.extend(bx(b"ftyp", &[b"isom".as_slice(), &512u32.to_be_bytes(), b"isomiso2avc1mp41"].concat()));
        let mdat_offset = out.len() as u32 + 8;
        out.extend(bx(b"mdat", &self.data));
        out.extend(self.moov(total, mdat_offset));
        Ok(out)
    }

    fn moov(&self, total: u32, chunk_offset: u32) -> Vec<u8> {
        let ms = (total as u64 * 1000 / self.fps as u64) as u32;
        let matrix: [u32; 9] = [0x10000, 0, 0, 0, 0x10000, 0, 0, 0, 0x4000_0000];
        let mut mvhd = vec![0u8; 4];
        put(&mut mvhd, &[0, 0, 1000, ms]);
        put(&mut mvhd, &[0x10000]);
        mvhd.extend([0x01, 0x00, 0, 0]);
        mvhd.extend([0u8; 8]);
        put(&mut mvhd, &matrix);
        mvhd.extend([0u8; 24]);
        put(&mut mvhd, &[2]);

        let mut tkhd = vec![0, 0, 0, 3];
        put(&mut tkhd, &[0, 0, 1, 0, ms]);
        tkhd.extend([0u8; 8]);
        tkhd.extend([0u8; 8]); // layer, group, volume, reserved
        put(&mut tkhd, &matrix);
        put(&mut tkhd, &[self.w << 16, self.h << 16]);

        let mut mdhd = vec![0u8; 4];
        put(&mut mdhd, &[0, 0, self.fps, total]);
        mdhd.extend([0x55, 0xc4, 0, 0]);

        let mut hdlr = vec![0u8; 8];
        hdlr.extend(b"vide");
        hdlr.extend([0u8; 12]);
        hdlr.extend(b"Croquade\0");

        let vmhd = [0u8, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0];
        let url = bx(b"url ", &[0, 0, 0, 1]);
        let mut dref = vec![0u8; 4];
        put(&mut dref, &[1]);
        dref.extend(url);
        let dinf = bx(b"dinf", &bx(b"dref", &dref));

        // avcC: the decoder settings
        let mut avcc = vec![1, self.sps[1], self.sps[2], self.sps[3], 0xff, 0xe1];
        avcc.extend((self.sps.len() as u16).to_be_bytes());
        avcc.extend(&self.sps);
        avcc.push(1);
        avcc.extend((self.pps.len() as u16).to_be_bytes());
        avcc.extend(&self.pps);
        if matches!(self.sps[1], 100 | 110 | 122 | 144) {
            avcc.extend([0xfd, 0xf8, 0xf8, 0]);
        }
        let mut avc1 = vec![0u8; 6];
        avc1.extend([0, 1]);
        avc1.extend([0u8; 16]);
        avc1.extend((self.w as u16).to_be_bytes());
        avc1.extend((self.h as u16).to_be_bytes());
        put(&mut avc1, &[0x0048_0000, 0x0048_0000, 0]);
        avc1.extend([0, 1]);
        let mut name = [0u8; 32];
        let n = b"H.264";
        name[0] = n.len() as u8;
        name[1..=n.len()].copy_from_slice(n);
        avc1.extend(name);
        avc1.extend([0x00, 0x18, 0xff, 0xff]);
        avc1.extend(bx(b"avcC", &avcc));
        let mut stsd = vec![0u8; 4];
        put(&mut stsd, &[1]);
        stsd.extend(bx(b"avc1", &avc1));

        // durations, run-length coded
        let mut runs: Vec<(u32, u32)> = Vec::new();
        for &d in &self.durations {
            match runs.last_mut() {
                Some((n, dd)) if *dd == d => *n += 1,
                _ => runs.push((1, d)),
            }
        }
        let mut stts = vec![0u8; 4];
        put(&mut stts, &[runs.len() as u32]);
        for (n, d) in runs {
            put(&mut stts, &[n, d]);
        }
        let mut stss = vec![0u8; 4];
        put(&mut stss, &[self.keys.len() as u32]);
        put(&mut stss, &self.keys);
        let mut stsc = vec![0u8; 4];
        put(&mut stsc, &[1, 1, self.sizes.len() as u32, 1]);
        let mut stsz = vec![0u8; 4];
        put(&mut stsz, &[0, self.sizes.len() as u32]);
        put(&mut stsz, &self.sizes);
        let mut stco = vec![0u8; 4];
        put(&mut stco, &[1, chunk_offset]);

        let stbl = bx(
            b"stbl",
            &[bx(b"stsd", &stsd), bx(b"stts", &stts), bx(b"stss", &stss), bx(b"stsc", &stsc), bx(b"stsz", &stsz), bx(b"stco", &stco)].concat(),
        );
        let minf = bx(b"minf", &[bx(b"vmhd", &vmhd), dinf, stbl].concat());
        let mdia = bx(b"mdia", &[bx(b"mdhd", &mdhd), bx(b"hdlr", &hdlr), minf].concat());
        let trak = bx(b"trak", &[bx(b"tkhd", &tkhd), mdia].concat());
        bx(b"moov", &[bx(b"mvhd", &mvhd), trak].concat())
    }
}

fn strip_start_code(n: &[u8]) -> &[u8] {
    if n.starts_with(&[0, 0, 0, 1]) {
        &n[4..]
    } else if n.starts_with(&[0, 0, 1]) {
        &n[3..]
    } else {
        n
    }
}

fn put(v: &mut Vec<u8>, words: &[u32]) {
    for w in words {
        v.extend(w.to_be_bytes());
    }
}

fn bx(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(body.len() + 8);
    v.extend(((body.len() + 8) as u32).to_be_bytes());
    v.extend(kind);
    v.extend(body);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_a_playable_mp4() {
        let mut w = Mp4Writer::new(161, 90, 12).unwrap();
        assert_eq!((w.w, w.h), (160, 90));
        for k in 0..30u32 {
            let mut img = RgbaImage::from_pixel(160, 90, image::Rgba([255, 255, 255, 255]));
            for y in 30..60 {
                for x in (k * 4)..(k * 4 + 20).min(160) {
                    img.put_pixel(x, y, image::Rgba([20, 20, 30, 255]));
                }
            }
            w.push(&img).unwrap();
        }
        let n = w.sizes.len();
        assert!(n >= 25, "{n} samples");
        // decode the stored samples back, as a player would
        {
            let mut dec = openh264::decoder::Decoder::new().unwrap();
            let mut annexb = vec![0, 0, 0, 1];
            annexb.extend(&w.sps);
            annexb.extend([0, 0, 0, 1]);
            annexb.extend(&w.pps);
            dec.decode(&annexb).unwrap();
            let mut at = 0usize;
            let mut pictures = 0;
            for &sz in &w.sizes {
                let sample = &w.data[at..at + sz as usize];
                at += sz as usize;
                let mut pkt = Vec::new();
                let mut k = 0;
                while k < sample.len() {
                    let l = u32::from_be_bytes(sample[k..k + 4].try_into().unwrap()) as usize;
                    pkt.extend([0, 0, 0, 1]);
                    pkt.extend(&sample[k + 4..k + 4 + l]);
                    k += 4 + l;
                }
                if dec.decode(&pkt).unwrap().is_some() {
                    pictures += 1;
                }
            }
            pictures += dec.flush_remaining().unwrap().len();
            assert_eq!(pictures, n);
        }
        let mp4 = w.finish().unwrap();
        assert_eq!(&mp4[4..8], b"ftyp");
        // the top-level boxes chain up to the end of the file
        let mut at = 0usize;
        let mut kinds = Vec::new();
        while at < mp4.len() {
            let len = u32::from_be_bytes(mp4[at..at + 4].try_into().unwrap()) as usize;
            kinds.push(String::from_utf8_lossy(&mp4[at + 4..at + 8]).to_string());
            at += len;
        }
        assert_eq!(at, mp4.len());
        assert_eq!(kinds, ["ftyp", "mdat", "moov"]);
    }
}
