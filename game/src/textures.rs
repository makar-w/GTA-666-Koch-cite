use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::math::Affine2;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use crate::world::Rng;

// Процедурные текстуры вместо CanvasTexture из roads.js, buildings.js и sea-markings.js.
// Рисуем в RGB-буфер в sRGB (как 2D-canvas), затем собираем Image с повтором по UV.
// TODO: мипмапы и анизотропия (anisotropy 4 и 8 в JS), emissive-карта фасадов.

type Rgb = [f32; 3];

fn hex(c: u32) -> Rgb {
    [((c >> 16) & 0xff) as f32 / 255.0, ((c >> 8) & 0xff) as f32 / 255.0, (c & 0xff) as f32 / 255.0]
}

fn rgb8(r: f32, g: f32, b: f32) -> Rgb {
    [r / 255.0, g / 255.0, b / 255.0]
}

fn hsl(h: f32, s: f32, l: f32) -> Rgb {
    let c = Color::hsl(h, s, l).to_srgba();
    [c.red, c.green, c.blue]
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

/// Длина пересечения отрезков [a0, a1] и [b0, b1].
fn overlap(a0: f32, a1: f32, b0: f32, b1: f32) -> f32 {
    (a1.min(b1) - a0.max(b0)).max(0.0)
}

/// Минимальная замена 2D-canvas: заливка, прямоугольники, линии, эллипсы с альфа-смешиванием.
struct Canvas {
    w: usize,
    h: usize,
    px: Vec<Rgb>,
}

impl Canvas {
    fn new(w: usize, h: usize, c: Rgb) -> Self {
        Self { w, h, px: vec![c; w * h] }
    }

    fn blend(&mut self, x: usize, y: usize, c: Rgb, a: f32) {
        let p = &mut self.px[y * self.w + x];
        *p = mix(*p, c, a.clamp(0.0, 1.0));
    }

    /// fillRect с частичным покрытием пикселей по краям.
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: Rgb, a: f32) {
        let x0 = x.floor().max(0.0) as usize;
        let y0 = y.floor().max(0.0) as usize;
        let x1 = ((x + w).ceil().max(0.0) as usize).min(self.w);
        let y1 = ((y + h).ceil().max(0.0) as usize).min(self.h);
        for py in y0..y1 {
            let cy = overlap(py as f32, py as f32 + 1.0, y, y + h);
            for px in x0..x1 {
                let k = overlap(px as f32, px as f32 + 1.0, x, x + w) * cy;
                if k > 0.0 {
                    self.blend(px, py, c, a * k);
                }
            }
        }
    }

    /// lineTo + stroke: отрезок толщиной width со сглаженным краем.
    fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, c: Rgb, a: f32) {
        let r = width / 2.0;
        let (dx, dy) = (x1 - x0, y1 - y0);
        let len2 = (dx * dx + dy * dy).max(1e-6);
        let bx0 = (x0.min(x1) - r - 1.0).floor().max(0.0) as usize;
        let by0 = (y0.min(y1) - r - 1.0).floor().max(0.0) as usize;
        let bx1 = ((x0.max(x1) + r + 1.0).ceil().max(0.0) as usize).min(self.w);
        let by1 = ((y0.max(y1) + r + 1.0).ceil().max(0.0) as usize).min(self.h);
        for py in by0..by1 {
            for px in bx0..bx1 {
                let (qx, qy) = (px as f32 + 0.5, py as f32 + 0.5);
                let t = (((qx - x0) * dx + (qy - y0) * dy) / len2).clamp(0.0, 1.0);
                let (ex, ey) = (qx - x0 - dx * t, qy - y0 - dy * t);
                let k = (r + 0.5 - (ex * ex + ey * ey).sqrt()).clamp(0.0, 1.0);
                if k > 0.0 {
                    self.blend(px, py, c, a * k);
                }
            }
        }
    }

    /// ellipse(x, y, rx, ry, rot) + fill.
    fn ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, rot: f32, c: Rgb, a: f32) {
        let r = rx.max(ry);
        let x0 = (cx - r).floor().max(0.0) as usize;
        let y0 = (cy - r).floor().max(0.0) as usize;
        let x1 = ((cx + r).ceil().max(0.0) as usize).min(self.w);
        let y1 = ((cy + r).ceil().max(0.0) as usize).min(self.h);
        let (s, co) = rot.sin_cos();
        for py in y0..y1 {
            for px in x0..x1 {
                let (qx, qy) = (px as f32 + 0.5 - cx, py as f32 + 0.5 - cy);
                let u = qx * co + qy * s;
                let v = -qx * s + qy * co;
                if (u / rx) * (u / rx) + (v / ry) * (v / ry) <= 1.0 {
                    self.blend(px, py, c, a);
                }
            }
        }
    }

    /// CanvasTexture с wrapS = wrapT = RepeatWrapping.
    fn into_image(self) -> Image {
        let mut data = Vec::with_capacity(self.w * self.h * 4);
        for p in &self.px {
            for &ch in p.iter() {
                data.push((ch.clamp(0.0, 1.0) * 255.0).round() as u8);
            }
            data.push(255);
        }
        let mut image = Image::new(
            Extent3d { width: self.w as u32, height: self.h as u32, depth_or_array_layers: 1 },
            TextureDimension::D2,
            data,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::RENDER_WORLD,
        );
        let mut sampler = ImageSamplerDescriptor::linear();
        sampler.set_address_mode(ImageAddressMode::Repeat);
        image.sampler = ImageSampler::Descriptor(sampler);
        image
    }
}

/// texture.repeat.set(rx, ry) для StandardMaterial::uv_transform.
pub fn uv_repeat(rx: f32, ry: f32) -> Affine2 {
    Affine2::from_scale(Vec2::new(rx, ry))
}

/// Асфальт at из roads.js: 128x128, крошка, трещины, пятна.
pub fn asphalt(rng: &mut Rng) -> Image {
    let mut c = Canvas::new(128, 128, hex(0x2b2d36));
    for _ in 0..1400 {
        let v = (20.0 + rng.next() * 34.0).floor();
        let a = 0.25 + rng.next() * 0.4;
        let x = rng.next() * 128.0;
        let y = rng.next() * 128.0;
        let w = 1.0 + rng.next() * 2.0;
        let h = 1.0 + rng.next() * 2.0;
        c.rect(x, y, w, h, rgb8(v + 8.0, v + 8.0, v + 16.0), a);
    }
    let crack = rgb8(10.0, 10.0, 14.0);
    for _ in 0..5 {
        let mut px = rng.next() * 128.0;
        let mut py = rng.next() * 128.0;
        for _ in 0..6 {
            let nx = px + rng.range(-14.0, 14.0);
            let ny = py + rng.range(-14.0, 14.0);
            c.line(px, py, nx, ny, 0.8, crack, 0.55);
            px = nx;
            py = ny;
        }
    }
    let stain = rgb8(15.0, 15.0, 20.0);
    for _ in 0..3 {
        let x = rng.next() * 128.0;
        let y = rng.next() * 128.0;
        let rx = rng.range(6.0, 14.0);
        let ry = rng.range(3.0, 8.0);
        let rot = rng.next() * 3.0;
        c.ellipse(x, y, rx, ry, rot, stain, 0.35);
    }
    c.into_image()
}

/// Плитка тротуара tt из roads.js: 64x64, шум и швы через 32 px.
pub fn sidewalk_tile(rng: &mut Rng) -> Image {
    let mut c = Canvas::new(64, 64, hex(0xb9b9c2));
    for _ in 0..300 {
        let col = if rng.next() < 0.5 { [1.0; 3] } else { [0.0; 3] };
        let x = rng.next() * 64.0;
        let y = rng.next() * 64.0;
        c.rect(x, y, 2.0, 2.0, col, 0.06);
    }
    let joint = rgb8(60.0, 60.0, 70.0);
    for p in [0.0f32, 32.0] {
        c.rect(p, 0.0, 1.5, 64.0, joint, 0.55);
        c.rect(0.0, p, 64.0, 1.5, joint, 0.55);
    }
    c.into_image()
}

/// Фасад с окнами mkTex(h) из buildings.js: 128x128, градиент стены, сетка окон 4x4.
pub fn facade(hue: f32, rng: &mut Rng) -> Image {
    const S: usize = 128;
    let sf = S as f32;
    let wl = if hue == 0.0 { 0.34 } else { 0.26 };
    let top = hsl(hue, 0.22, wl + 0.04);
    let bottom = hsl(hue, 0.26, wl - 0.03);
    let mut c = Canvas::new(S, S, top);
    for y in 0..S {
        let row = mix(top, bottom, (y as f32 + 0.5) / sf);
        c.rect(0.0, y as f32, sf, 1.0, row, 1.0);
    }
    let black = [0.0f32; 3];
    let white = [1.0f32; 3];
    c.rect(0.0, 0.0, sf, 2.0, black, 0.2);
    c.rect(0.0, sf / 2.0 - 1.0, sf, 2.0, black, 0.2);
    c.rect(0.0, 0.0, 2.0, sf, black, 0.2);
    c.rect(sf / 2.0 - 1.0, 0.0, 2.0, sf, black, 0.2);

    let frame = hex(0x0d0f14);
    let warm = hex(0xffd98a);
    let cold = hex(0x9ff0ff);
    let curtain = rgb8(120.0, 70.0, 40.0);
    let (g0, g1, g2) = (hex(0x5a7a9a), hex(0x2a3d52), hex(0x1a2433));
    let (w, hh) = (22.0f32, 20.0f32);
    for i in 0..4 {
        for j in 0..4 {
            let x = i as f32 * 32.0 + 5.0;
            let y = j as f32 * 32.0 + 6.0;
            c.rect(x - 1.0, y - 1.0, w + 2.0, hh + 2.0, frame, 1.0);
            if rng.next() < 0.6 {
                let lit = if rng.next() < 0.72 { warm } else { cold };
                c.rect(x, y, w, hh, lit, 1.0);
                // Блик: градиент от rgba(255,255,255,.35) к rgba(0,0,0,.25) сверху вниз.
                for k in 0..hh as usize {
                    let t = (k as f32 + 0.5) / hh;
                    c.rect(x, y + k as f32, w, 1.0, mix(white, black, t), 0.35 - 0.1 * t);
                }
                if rng.next() < 0.5 {
                    let cw = w * (0.3 + rng.next() * 0.3);
                    c.rect(x, y, cw, hh, curtain, 0.55);
                }
            } else {
                // Тёмное стекло: диагональный градиент от (X, Y) к (X + w, Y + hh).
                let l2 = w * w + hh * hh;
                for py in 0..hh as usize {
                    for px in 0..w as usize {
                        let (qx, qy) = (px as f32 + 0.5, py as f32 + 0.5);
                        let t = ((qx * w + qy * hh) / l2).clamp(0.0, 1.0);
                        let col = if t < 0.5 { mix(g0, g1, t * 2.0) } else { mix(g1, g2, (t - 0.5) * 2.0) };
                        c.rect(x + px as f32, y + py as f32, 1.0, 1.0, col, 1.0);
                    }
                }
            }
            c.rect(x + w / 2.0 - 0.5, y, 1.0, hh, black, 0.45);
            c.rect(x, y + hh / 2.0 - 0.5, w, 1.0, black, 0.45);
            c.rect(x - 2.0, y + hh + 1.0, w + 4.0, 2.0, white, 0.18);
        }
    }
    c.into_image()
}

/// Волны wt из sea-markings.js: белый фон и 8 кривых Безье rgba(120,190,230,.7) толщиной 2.
pub fn waves(rng: &mut Rng) -> Image {
    let mut c = Canvas::new(64, 64, [1.0; 3]);
    let col = rgb8(120.0, 190.0, 230.0);
    for _ in 0..8 {
        let p0 = Vec2::new(rng.range(0.0, 64.0), 0.0);
        let p1 = Vec2::new(rng.range(0.0, 64.0), 20.0);
        let p2 = Vec2::new(rng.range(0.0, 64.0), 44.0);
        let p3 = Vec2::new(rng.range(0.0, 64.0), 64.0);
        let mut prev = p0;
        for k in 1..=24 {
            let t = k as f32 / 24.0;
            let u = 1.0 - t;
            let p = p0 * (u * u * u) + p1 * (3.0 * u * u * t) + p2 * (3.0 * u * t * t) + p3 * (t * t * t);
            c.line(prev.x, prev.y, p.x, p.y, 2.0, col, 0.7);
            prev = p;
        }
    }
    c.into_image()
}


/// Маркер состояния бандита gMark (combat/stealth.js:211-231): жёлтый '?' и
/// красный '!' с чёрной обводкой, 64x64, RGBA. В JS — CanvasTexture со шрифтом
/// системного UI; здесь глифы задаются фигурами.
pub fn alert_mark(exclaim: bool) -> Image {
    let glyph: Rgb = if exclaim { rgb8(255.0, 48.0, 48.0) } else { rgb8(255.0, 216.0, 74.0) };
    let black: Rgb = [0.0; 3];

    // Множество фигур глифа; d — расстояние от точки до ближайшей из них.
    // '!': планка (32,8)-(32,38) r=4 и точка (32,52) r=5.
    // '?': кольцевая дуга радиуса 11 (трубка 3.5) от левого края через верх
    // до правого низа, хвост в центр и точка (32,52).
    let seg = |qx: f32, qy: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32| -> f32 {
        let (dx, dy) = (x1 - x0, y1 - y0);
        let len2 = dx * dx + dy * dy;
        let t = (((qx - x0) * dx + (qy - y0) * dy) / len2).clamp(0.0, 1.0);
        ((qx - x0 - dx * t).hypot(qy - y0 - dy * t) - r).max(0.0)
    };
    let dist = |qx: f32, qy: f32| -> f32 {
        if exclaim {
            seg(qx, qy, 32.0, 8.0, 32.0, 38.0, 4.0).min((qx - 32.0).hypot(qy - 52.0) - 5.0)
        } else {
            let (dx, dy) = (qx - 32.0, qy - 24.0);
            let d = dx.hypot(dy);
            let ring = (d - 11.0).abs() - 3.5;
            let ang = dy.atan2(dx);
            let arc = if ang <= 15f32.to_radians() { ring } else { f32::MAX };
            arc.min(seg(qx, qy, 40.0, 28.0, 33.0, 40.0, 3.5))
                .min((qx - 32.0).hypot(qy - 52.0) - 4.5)
        }
    };

    let outline = 3.0;
    let mut data = Vec::with_capacity(64 * 64 * 4);
    for y in 0..64 {
        for x in 0..64 {
            let (qx, qy) = (x as f32 + 0.5, y as f32 + 0.5);
            let d = dist(qx, qy);
            let a_out = (outline - d).clamp(0.0, 1.0);
            let a_in = (0.5 - d).clamp(0.0, 1.0);
            let [r, g, b, a] = if a_out <= 0.0 {
                [0.0, 0.0, 0.0, 0.0]
            } else {
                // Внутри глифа — цвет, в обводке — чёрный; фон прозрачный.
                let frac = if a_out > 0.0 { (a_in / a_out).clamp(0.0, 1.0) } else { 0.0 };
                [
                    black[0] + (glyph[0] - black[0]) * frac,
                    black[1] + (glyph[1] - black[1]) * frac,
                    black[2] + (glyph[2] - black[2]) * frac,
                    a_out,
                ]
            };
            data.push((r.clamp(0.0, 1.0) * 255.0).round() as u8);
            data.push((g.clamp(0.0, 1.0) * 255.0).round() as u8);
            data.push((b.clamp(0.0, 1.0) * 255.0).round() as u8);
            data.push((a * 255.0).round() as u8);
        }
    }
    let mut image = Image::new(
        Extent3d { width: 64, height: 64, depth_or_array_layers: 1 },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::linear();
    image
}
