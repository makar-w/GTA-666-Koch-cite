use std::collections::HashMap;
use std::f32::consts::PI;

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

#[derive(Default, Clone)]
pub struct Geo {
    pub pos: Vec<[f32; 3]>,
    pub nrm: Vec<[f32; 3]>,
    pub idx: Vec<u32>,
}

const R2: f32 = std::f32::consts::FRAC_1_SQRT_2;
const COS4: [f32; 5] = [0.0, 0.382_683_4, R2, 0.923_879_5, 1.0];
const SIN4: [f32; 5] = [-1.0, -0.923_879_5, -R2, -0.382_683_4, 0.0];
const COS4P: [f32; 5] = [1.0, 0.923_879_5, R2, 0.382_683_4, 0.0];
const SIN4P: [f32; 5] = [0.0, 0.382_683_4, R2, 0.923_879_5, 1.0];
const SIN3: [f32; 4] = [0.0, 0.5, 0.866_025_4, 1.0];
const COS3: [f32; 4] = [1.0, 0.866_025_4, 0.5, 0.0];

fn sphere(r: f32, ws: u32, hs: u32, theta_len: f32) -> Geo {
    sphere_impl(r, ws, hs, theta_len, true)
}

fn sphere_impl(r: f32, ws: u32, hs: u32, theta_len: f32, normals: bool) -> Geo {
    let ws = ws.max(3);
    let hs = hs.max(2);
    let theta_end = theta_len.min(PI);
    let row = ws as usize + 1;
    let wsu = ws as usize;
    let hsu = hs as usize;
    let verts = (hsu + 1).saturating_mul(row);
    let tri_rows = (hsu - 1) + if theta_end < PI { hsu } else { hsu - 1 };
    let mut g = Geo {
        pos: Vec::with_capacity(verts),
        nrm: Vec::with_capacity(verts),
        idx: Vec::with_capacity(wsu.saturating_mul(3).saturating_mul(tri_rows)),
    };
    for iy in 0..=hs {
        let v = iy as f32 / hs as f32;
        let th = v * theta_len;
        let (st, ct) = (th.sin(), th.cos());
        for ix in 0..=ws {
            let u = ix as f32 / ws as f32;
            let phi = u * 2.0 * PI;
            let p = Vec3::new(-r * phi.cos() * st, r * ct, r * phi.sin() * st);
            g.pos.push(p.to_array());
            if normals {
                g.nrm.push(p.normalize_or_zero().to_array());
            }
        }
    }
    for iy in 0..hsu {
        let top = iy != 0;
        let bot = iy != hsu - 1 || theta_end < PI;
        let r0 = iy * row;
        let r1 = r0 + row;
        for ix in 0..wsu {
            let a = (r0 + ix + 1) as u32;
            let b = (r0 + ix) as u32;
            let c = (r1 + ix) as u32;
            let d = (r1 + ix + 1) as u32;
            if top {
                g.idx.extend([a, b, d]);
            }
            if bot {
                g.idx.extend([b, c, d]);
            }
        }
    }
    g
}

#[inline]
fn lathe_prof(pts: &[Vec2], j: usize, n: usize) -> Vec2 {
    let t = pts[(j + 1).min(n - 1)] - pts[j.saturating_sub(1)];
    Vec2::new(t.y, -t.x).normalize_or_zero()
}

fn lathe(pts: &[Vec2], segs: u32) -> Geo {
    let n = pts.len();
    let verts = (segs as usize).saturating_add(1).saturating_mul(n);
    let idx_cap = if n >= 1 {
        (segs as usize).saturating_mul(n - 1).saturating_mul(6)
    } else {
        0
    };
    let mut g = Geo {
        pos: Vec::with_capacity(verts),
        nrm: Vec::with_capacity(verts),
        idx: Vec::with_capacity(idx_cap),
    };
    let (s0, c0) = (0 as f32 / segs as f32 * 2.0 * PI).sin_cos();
    for j in 0..n {
        let (p, pn) = (pts[j], lathe_prof(pts, j, n));
        g.pos.push([p.x * s0, p.y, p.x * c0]);
        g.nrm.push([pn.x * s0, pn.y, pn.x * c0]);
    }
    let reuse = c0 == 1.0;
    for i in 1..=segs {
        let (s, c) = (i as f32 / segs as f32 * 2.0 * PI).sin_cos();
        for j in 0..n {
            let p = pts[j];
            let pn = if reuse {
                let q = g.nrm[j];
                Vec2::new(q[2], q[1])
            } else {
                lathe_prof(pts, j, n)
            };
            g.pos.push([p.x * s, p.y, p.x * c]);
            g.nrm.push([pn.x * s, pn.y, pn.x * c]);
        }
    }
    let n32 = n as u32;
    for i in 0..segs {
        for j in 0..n32 - 1 {
            let base = j + i * n32;
            let (a, b, c, d) = (base, base + n32, base + n32 + 1, base + 1);
            g.idx.extend([a, b, d, c, d, b]);
        }
    }
    g
}

fn hrcyl(a: f32, b: f32, h: f32, segs: u32) -> Geo {
    let rc = (h * 0.5).min(a.min(b) * 0.85);
    let hh = h * 0.5;
    let (brc, arc, y0, y1) = (b - rc, a - rc, -hh + rc, hh - rc);
    let mut p = [Vec2::ZERO; 12];
    p[0] = Vec2::new(0.0, -hh);
    for i in 0..5 {
        p[1 + i] = Vec2::new((brc + rc * COS4[i]).max(1e-4), y0 + rc * SIN4[i]);
    }
    for i in 0..5 {
        p[6 + i] = Vec2::new((arc + rc * COS4P[i]).max(1e-4), y1 + rc * SIN4P[i]);
    }
    p[11] = Vec2::new(0.0, hh);
    lathe(&p, segs)
}

fn hgq(a: f32, b: f32, h: f32, segs: u32) -> Geo {
    let d = (0.4 * a.min(b)).min(0.3 * h);
    let hh = h * 0.5;
    let (bd, ad, ab, hd) = (b - d, a - d, a - b, h - 2.0 * d);
    let mut p = [Vec2::ZERO; 12];
    p[0] = Vec2::new(0.0, -hh);
    for k in 0..=3 {
        p[k + 1] = Vec2::new(bd + d * SIN3[k], -hh + d * (1.0 - COS3[k]));
    }
    let y1 = -hh + d + hd / 3.0;
    let u1 = (y1 + hh) / h;
    let y2 = -hh + d + hd * (2.0 / 3.0);
    let u2 = (y2 + hh) / h;
    p[5] = Vec2::new((b + ab * u1) * (1.0 + 0.035 * (PI * u1).sin()), y1);
    p[6] = Vec2::new((b + ab * u2) * (1.0 + 0.035 * (PI * u2).sin()), y2);
    for k in (0..=3).rev() {
        p[10 - k] = Vec2::new(ad + d * SIN3[k], hh - d * (1.0 - COS3[k]));
    }
    p[11] = Vec2::new(0.0, hh);
    lathe(&p, segs)
}

fn spline_points(pts: &[Vec2], out: &mut [Vec2]) {
    let n = pts.len();
    let div = out.len() - 1;
    for (k, o) in out.iter_mut().enumerate() {
        let p = (n - 1) as f32 * (k as f32 / div as f32);
        let ip = (p.floor() as usize).min(n - 1);
        let t = p - ip as f32;
        let p0 = pts[if ip == 0 { 0 } else { ip - 1 }];
        let p1 = pts[ip];
        let p2 = pts[(ip + 1).min(n - 1)];
        let p3 = pts[(ip + 2).min(n - 1)];
        let v0 = (p2 - p0) * 0.5;
        let v1 = (p3 - p1) * 0.5;
        let (t2, t3) = (t * t, t * t * t);
        *o = (2.0 * p1 - 2.0 * p2 + v0 + v1) * t3 + (-3.0 * p1 + 3.0 * p2 - 2.0 * v0 - v1) * t2 + v0 * t + p1;
    }
}

#[allow(clippy::approx_constant)]
fn hrtor() -> Geo {
    let pts = [
        (1e-4, -0.375), (0.2, -0.372), (0.3, -0.33), (0.296, -0.2),
        (0.318, -0.05), (0.352, 0.1), (0.378, 0.22), (0.382, 0.3),
        (0.34, 0.365), (0.22, 0.398), (0.1, 0.41), (1e-4, 0.412),
    ]
    .map(|(x, y)| Vec2::new(x, y));
    let mut c = [Vec2::ZERO; 35];
    spline_points(&pts, &mut c);
    for p in c.iter_mut() {
        p.x = p.x.max(1e-4);
    }
    lathe(&c, 22)
}

fn box_geo(w: f32, h: f32, d: f32, seg: u32) -> Geo {
    let planes: [(usize, usize, usize, f32, f32, f32, f32, f32); 6] = [
        (2, 1, 0, -1.0, -1.0, d, h, w),
        (2, 1, 0, 1.0, -1.0, d, h, -w),
        (0, 2, 1, 1.0, 1.0, w, d, h),
        (0, 2, 1, 1.0, -1.0, w, d, -h),
        (0, 1, 2, 1.0, -1.0, w, h, d),
        (0, 1, 2, -1.0, -1.0, w, h, -d),
    ];
    let s1 = (seg as usize).saturating_add(1);
    let verts = s1.saturating_mul(s1).saturating_mul(6);
    let segu = seg as usize;
    let mut g = Geo {
        pos: Vec::with_capacity(verts),
        nrm: Vec::with_capacity(verts),
        idx: Vec::with_capacity(segu.saturating_mul(segu).saturating_mul(36)),
    };
    let gx1 = seg + 1;
    for (u, v, wi, ud, vd, pw, ph, pd) in planes {
        let start = g.pos.len() as u32;
        let mut nn = [0.0; 3];
        nn[wi] = if pd > 0.0 { 1.0 } else { -1.0 };
        let half_d = pd * 0.5;
        for iy in 0..=seg {
            let y = iy as f32 * ph / seg as f32 - ph * 0.5;
            let yv = y * vd;
            for ix in 0..=seg {
                let x = ix as f32 * pw / seg as f32 - pw * 0.5;
                let mut p = [0.0; 3];
                p[u] = x * ud;
                p[v] = yv;
                p[wi] = half_d;
                g.pos.push(p);
                g.nrm.push(nn);
            }
        }
        for iy in 0..seg {
            for ix in 0..seg {
                let a = start + ix + gx1 * iy;
                let b = start + ix + gx1 * (iy + 1);
                let c = start + ix + 1 + gx1 * (iy + 1);
                let d = start + ix + 1 + gx1 * iy;
                g.idx.extend([a, b, d, b, c, d]);
            }
        }
    }
    g
}

fn compute_normals(g: &mut Geo) {
    let len = g.pos.len();
    g.nrm.clear();
    g.nrm.resize(len, [0.0; 3]);
    for t in g.idx.chunks_exact(3) {
        let (a, b, c) = (t[0] as usize, t[1] as usize, t[2] as usize);
        let (pa, pb, pc) = (Vec3::from(g.pos[a]), Vec3::from(g.pos[b]), Vec3::from(g.pos[c]));
        let n = (pc - pb).cross(pa - pb);
        for k in [a, b, c] {
            let mut acc = Vec3::from(g.nrm[k]);
            acc += n;
            g.nrm[k] = acc.to_array();
        }
    }
    for x in g.nrm.iter_mut() {
        *x = Vec3::from(*x).normalize_or_zero().to_array();
    }
}

fn hrbox(w: f32, h: f32, d: f32) -> Geo {
    let mut g = sphere_impl(1.0, 10, 7, PI, false);
    let half = [w * 0.5, h * 0.5, d * 0.5];
    for p in g.pos.iter_mut() {
        for k in 0..3 {
            p[k] = p[k].signum() * p[k].abs().powf(0.55) * half[k];
        }
    }
    compute_normals(&mut g);
    g
}

fn rbox(w: f32, h: f32, d: f32) -> Geo {
    let m = w.min(h).min(d);
    let sg = if w.max(h).max(d) > 0.2 { 3 } else { 2 };
    let mut g = box_geo(w, h, d, sg);
    let r = m * 0.38;
    let lim = Vec3::new(w * 0.5 - r, h * 0.5 - r, d * 0.5 - r);
    for (p, n) in g.pos.iter_mut().zip(g.nrm.iter_mut()) {
        let v = Vec3::from(*p);
        let i = v.clamp(-lim, lim);
        let dv = v - i;
        let l = dv.length();
        if l > 1e-6 {
            *p = (i + dv / l * r).to_array();
            *n = (dv / l).to_array();
        }
    }
    g
}

fn torus(r: f32, t: f32, radial: u32, tubular: u32) -> Geo {
    let verts = (radial as usize)
        .saturating_add(1)
        .saturating_mul((tubular as usize).saturating_add(1));
    let mut g = Geo {
        pos: Vec::with_capacity(verts),
        nrm: Vec::with_capacity(verts),
        idx: Vec::with_capacity((radial as usize).saturating_mul(tubular as usize).saturating_mul(6)),
    };
    for j in 0..=radial {
        let v = j as f32 / radial as f32 * 2.0 * PI;
        let (cv, sv) = (v.cos(), v.sin());
        let rr = r + t * cv;
        let z = t * sv;
        for i in 0..=tubular {
            let u = i as f32 / tubular as f32 * 2.0 * PI;
            let (cu, su) = (u.cos(), u.sin());
            let p = Vec3::new(rr * cu, rr * su, z);
            let c = Vec3::new(r * cu, r * su, 0.0);
            g.pos.push(p.to_array());
            g.nrm.push((p - c).normalize_or_zero().to_array());
        }
    }
    let row = tubular + 1;
    for j in 1..=radial {
        for i in 1..=tubular {
            let a = row * j + i - 1;
            let b = row * (j - 1) + i - 1;
            let c = row * (j - 1) + i;
            let d = row * j + i;
            g.idx.extend([a, b, d, b, c, d]);
        }
    }
    g
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Key {
    S(u32, u32, u32),
    C(u32, u32, u32, u32),
    X(u32, u32, u32),
    Q(u32, u32, u32, u32),
    Rb(u32, u32, u32),
    Tor,
    T(u32, u32, u32, u32),
    Cap,
    Hel,
}

#[inline]
fn fk(x: f32) -> u32 {
    if x.is_nan() {
        f32::NAN.to_bits()
    } else {
        x.to_bits()
    }
}

pub struct Shapes {
    pub hqk: f32,
    cache: HashMap<Key, Geo>,
}

impl Shapes {
    pub fn new(hqk: f32) -> Self {
        Self { hqk, cache: HashMap::new() }
    }

    fn get(&mut self, key: Key, f: impl FnOnce() -> Geo) -> &Geo {
        self.cache.entry(key).or_insert_with(f)
    }

    pub fn s(&mut self, r: f32, w: u32, h: u32) -> &Geo {
        let (ws, hs) = ((w as f32 * self.hqk).round() as u32, (h as f32 * self.hqk).round() as u32);
        self.get(Key::S(fk(r), ws, hs), || sphere(r, ws, hs, PI))
    }

    pub fn c(&mut self, a: f32, b: f32, h: f32, n: u32) -> &Geo {
        let segs = ((n as f32 * self.hqk * 0.8).round() as u32).clamp(8, 22);
        self.get(Key::C(fk(a), fk(b), fk(h), segs), || hrcyl(a, b, h, segs))
    }

    pub fn x(&mut self, w: f32, h: f32, d: f32) -> &Geo {
        self.get(Key::X(fk(w), fk(h), fk(d)), || hrbox(w, h, d))
    }

    pub fn q(&mut self, a: f32, b: f32, h: f32, n: u32) -> &Geo {
        if a.min(b) < 0.02 || h < 0.03 {
            return self.c(a, b, h, n);
        }
        let segs = ((n as f32 * self.hqk).round() as u32).max(8);
        self.get(Key::Q(fk(a), fk(b), fk(h), segs), || hgq(a, b, h, segs))
    }

    pub fn rb(&mut self, w: f32, h: f32, d: f32) -> &Geo {
        if w.min(h).min(d) < 0.03 {
            return self.x(w, h, d);
        }
        self.get(Key::Rb(fk(w), fk(h), fk(d)), || rbox(w, h, d))
    }

    pub fn tor(&mut self) -> &Geo {
        self.get(Key::Tor, hrtor)
    }

    pub fn t(&mut self, r: f32, t: f32, a: u32, b: u32) -> &Geo {
        self.get(Key::T(fk(r), fk(t), a, b), || torus(r, t, a, b))
    }

    pub fn cap(&mut self) -> &Geo {
        self.get(Key::Cap, || sphere(0.272, 16, 10, PI * 0.55))
    }

    pub fn hel(&mut self) -> &Geo {
        self.get(Key::Hel, || sphere(0.3, 16, 10, PI * 0.58))
    }
}

fn hash3(p: Vec3) -> f32 {
    let x = p.dot(Vec3::new(12.9898, 78.233, 37.719)).sin() * 43758.5453;
    x - x.floor()
}

fn value_noise(p: Vec3) -> f32 {
    let i = p.floor();
    let f = p - i;
    let f = f * f * (Vec3::splat(3.0) - 2.0 * f);
    let h = |x: f32, y: f32, z: f32| hash3(i + Vec3::new(x, y, z));
    let h000 = h(0.0, 0.0, 0.0);
    let h100 = h(1.0, 0.0, 0.0);
    let h010 = h(0.0, 1.0, 0.0);
    let h110 = h(1.0, 1.0, 0.0);
    let h001 = h(0.0, 0.0, 1.0);
    let h101 = h(1.0, 0.0, 1.0);
    let h011 = h(0.0, 1.0, 1.0);
    let h111 = h(1.0, 1.0, 1.0);
    let x00 = h000 + (h100 - h000) * f.x;
    let x10 = h010 + (h110 - h010) * f.x;
    let x01 = h001 + (h101 - h001) * f.x;
    let x11 = h011 + (h111 - h011) * f.x;
    let y0 = x00 + (x10 - x00) * f.y;
    let y1 = x01 + (x11 - x01) * f.y;
    y0 + (y1 - y0) * f.z
}

#[derive(Default)]
pub struct Bld {
    pos: Vec<[f32; 3]>,
    nrm: Vec<[f32; 3]>,
    col: Vec<[f32; 4]>,
    idx: Vec<u32>,
}

impl Bld {
    pub fn add(&mut self, g: &Geo, color: u32, pos: Vec3, rot: Vec3, scale: Vec3) {
        let q = Quat::from_euler(EulerRot::XYZ, rot.x, rot.y, rot.z);
        let m = Mat4::from_scale_rotation_translation(scale, q, pos);
        let r = Mat3::from_quat(q);
        let inv_s = scale.recip();
        let lin = Color::srgb_u8((color >> 16) as u8, (color >> 8) as u8, color as u8).to_linear();
        let c = [lin.red, lin.green, lin.blue, 1.0];
        let off = self.pos.len() as u32;
        let k = g.pos.len().min(g.nrm.len());
        self.pos.reserve(k);
        self.nrm.reserve(k);
        self.col.reserve(k);
        self.idx.reserve(g.idx.len());
        for (p, n) in g.pos.iter().zip(g.nrm.iter()) {
            self.pos.push(m.transform_point3(Vec3::from(*p)).to_array());
            self.nrm.push((r * (Vec3::from(*n) * inv_s)).normalize_or_zero().to_array());
            self.col.push(c);
        }
        self.idx.extend(g.idx.iter().map(|i| i + off));
    }

    pub fn is_empty(&self) -> bool {
        self.idx.is_empty()
    }

    pub fn into_mesh(self, humtex: bool) -> Mesh {
        let Bld { pos, nrm, mut col, idx } = self;
        if humtex {
            for ((c, p), n) in col.iter_mut().zip(pos.iter()).zip(nrm.iter()) {
                let p = Vec3::from(*p);
                let hy = n[1] * 0.5 + 0.5;
                let mo = value_noise(p * 7.0) * 0.5 + value_noise(p * 19.0) * 0.3;
                let k = (0.74 + 0.26 * hy) * (0.9 + 0.14 * mo);
                c[0] *= k;
                c[1] *= k;
                c[2] *= k;
            }
        }
        let indices = if pos.len() <= u16::MAX as usize {
            Indices::U16(idx.into_iter().map(|i| i as u16).collect())
        } else {
            Indices::U32(idx)
        };
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nrm)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
            .with_inserted_indices(indices)
    }
}

pub fn human_material(materials: &mut Assets<StandardMaterial>) -> Handle<StandardMaterial> {
    materials.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.92,
        reflectance: 0.3,
        double_sided: true,
        cull_mode: None,
        ..default()
    })
}