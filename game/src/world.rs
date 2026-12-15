use bevy::prelude::*;

pub const N: usize = 36;
pub const CELL: f32 = 60.0;
pub const RD: f32 = 20.0;
pub const WS: f32 = N as f32 * CELL;

const NN: usize = N * N;

const MASK: [&str; N] = [
    "....................................",
    "..hm.....hm..mmhh..........hmb......",
    "..mhpmmhhmh..mhhpmmhhhp....hmb......",
    "bm.hmttmh.ib.mttbmmmhhh.....hmb.....",
    "bm.mttttm.ib.mttbmtttmm.....hmb.....",
    "bmumttttmuibumttbmtttmmuuuuuhmb.....",
    "bm.mmppmm.ib.mmpbmmttmh.....ttb.hhh.",
    "bm.hmmmmh.i..hhpbmmmhhp....ttb..hhh.",
    "bssssmiim....iiibmmmhhh....ttb.hhhhh",
    ".sssssii.....iii.mmiiih...ttbuuhhhhh",
    ".ssss.iiuuhm..mh.mmiiii..ttb....hhhh",
    "..ss..ii..mh..hm.mmmmhh..hmb....hhh.",
    "......ii.........mmhhhp.hmb.....hh..",
    "...mmmiimmm......mmmhhhuhmb.........",
    "..hhmmppmmhh.....mmppmh.hmb.........",
    "..hmmttttmmh.....mmhhhb.hpb.........",
    "...mbbbbbbbm.....bbbbbb..hmb........",
    "..........mm.............hmb.....k..",
    "..........mm............hmb.........",
    "..........mm..k........hmb..........",
    "..........mm..........hmb...........",
    "..........hh.........hhb............",
    ".k........hh.......hhhb.............",
    "..........hhh...hhhhhhhhhh..........",
    "..........hhh..hhhmmmmmmmhhh........",
    "............hhhhmmmppmmmmmmh........",
    "......h......hhhmmmtttttmmmhuuuuuuhh",
    ".....hh......hhmmmmtttttmmmmhhh...mm",
    "hh..hhhh.....hhhmmmtttttmmmhhhh.....",
    "hhuuhhhhuuuuuiiimmmmmmmmmmmhhb......",
    "hh..hhhh......iibhmmmmmmphhhbh......",
    ".....hh..........bhhbhhhbh..........",
    "...................h.hbb............",
    "....................................",
    "...k........................k.......",
    "....................................",
];

const SHOPS_BEFORE_HOME: [(i32, i32, bool); 6] = [
    (6, 6, false), (4, 4, false), (8, 6, false), (4, 5, false), (5, 2, false), (10, 4, false),
];
const SHOPS_AFTER_HOME: [(i32, i32, bool); 39] = [
    (10, 23, false), (6, 29, false), (28, 8, false), (29, 6, false), (29, 3, false),
    (25, 18, false), (26, 10, false), (33, 9, false), (27, 29, false), (13, 28, false),
    (25, 23, false), (17, 27, false), (23, 31, false), (19, 24, false), (34, 26, false),
    (32, 7, false), (34, 10, false), (32, 12, false), (1, 4, false), (1, 28, false),
    (7, 28, false), (35, 27, false), (30, 28, false), (21, 32, false), (19, 3, false),
    (0, 28, true),
    (14, 10, false), (15, 10, false), (14, 11, false), (15, 11, false), (14, 8, false),
    (13, 6, false), (15, 5, false), (18, 8, false), (19, 6, false), (20, 13, false),
    (18, 14, false), (21, 10, false), (17, 12, false),
];
const HOME_CELL: (i32, i32) = (3, 3);
const RONI_OFFSETS: [(i32, i32); 8] = [(0, 1), (1, 0), (-1, 0), (0, -1), (1, 1), (-1, 1), (2, 0), (0, 2)];

pub(crate) struct Rng(pub(crate) u32);

impl Rng {
    pub(crate) fn next(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x >> 8) as f32 / (1u32 << 24) as f32
    }
    pub(crate) fn range(&mut self, a: f32, b: f32) -> f32 {
        a + self.next() * (b - a)
    }
}

fn road_cell(t: u8) -> bool {
    !b".suk".contains(&t)
}

fn nz(x: f32, z: f32) -> f32 {
    (x * 0.043 + 1.3).sin() * (z * 0.051).sin() * 0.5 + (x * 0.11 + z * 0.083).sin() * 0.3
}

pub fn on_dk(z: f32) -> bool {
    (z % CELL - 10.0).abs() < 9.2
}

fn push_lamp(lamps: &mut Vec<(i32, i32, Vec2)>, x: f32, z: f32) {
    lamps.push(((x / 8.0).floor() as i32, (z / 8.0).floor() as i32, Vec2::new(x, z)));
}

fn push_shop(rects: &mut Vec<[f32; 4]>, i: i32, j: i32, home: bool) {
    let cx = i as f32 * CELL + RD + 20.0;
    let z0 = j as f32 * CELL + RD + 37.3;
    let w = if home { 13.0 } else { 12.0 };
    rects.push([cx - w / 2.0 - 0.1, z0 - 7.2, cx + w / 2.0 + 0.1, z0 + 0.5]);
}

fn shop_taken(i: i32, j: i32) -> bool {
    (i, j) == HOME_CELL || SHOPS_BEFORE_HOME.iter().any(|&(a, b, _)| a == i && b == j)
}

fn rect_cells(r: &[f32; 4]) -> (usize, usize, usize, usize) {
    let x0 = (r[0] / CELL) as usize;
    let z0 = (r[1] / CELL) as usize;
    let x1 = ((r[2] / CELL) as usize).min(N - 1);
    let z1 = ((r[3] / CELL) as usize).min(N - 1);
    (x0, x1, z0, z1)
}

#[derive(Resource)]
pub struct WorldMap {
    zones: [[u8; N]; N],
    rect_start: [u32; NN + 1],
    rects: Vec<[f32; 4]>,
    lamp_x0: i32,
    lamp_rows: Vec<u32>,
    lamp_pts: Vec<(i32, Vec2)>,
}

impl WorldMap {
    pub fn generate() -> Self {
        let mut zones = [[b'.'; N]; N];
        for (j, row) in MASK.iter().enumerate() {
            for (i, c) in row.bytes().enumerate().take(N) {
                zones[i][j] = c;
            }
        }
        let mut map = WorldMap {
            zones,
            rect_start: [0; NN + 1],
            rects: Vec::new(),
            lamp_x0: 0,
            lamp_rows: Vec::new(),
            lamp_pts: Vec::new(),
        };
        let (rect_cap, lamp_cap) = map.capacity_hint();
        let mut rects = Vec::with_capacity(rect_cap);
        let mut lamps = Vec::with_capacity(lamp_cap);
        map.build_cells(&mut rects, &mut lamps);
        map.build_shops(&mut rects);
        map.build_road_lamps(&mut lamps);
        map.index_rects(rects);
        map.index_lamps(lamps);
        map
    }

    fn zone(&self, i: i32, j: i32) -> Option<u8> {
        if i < 0 || j < 0 || i >= N as i32 || j >= N as i32 {
            None
        } else {
            Some(self.zones[i as usize][j as usize])
        }
    }

    pub fn zone_at(&self, x: f32, z: f32) -> u8 {
        self.ct(x, z)
    }

    pub fn road_at(&self, x: f32, z: f32) -> bool {
        road_cell(self.ct(x, z))
    }

    pub fn wild(&self, i: i32, j: i32) -> bool {
        match self.zone(i, j) {
            Some(t) => !road_cell(t),
            None => true,
        }
    }

    pub fn road_or_bridge_at(&self, x: f32, z: f32) -> bool {
        let q = self.ct(x, z);
        road_cell(q) || q == b'u'
    }

    fn ct(&self, x: f32, z: f32) -> u8 {
        if x < 0.0 || z < 0.0 || x >= WS || z >= WS {
            b'.'
        } else {
            self.zones[(x / CELL) as usize][(z / CELL) as usize]
        }
    }

    fn lms(&self, i: i32, j: i32) -> f32 {
        match self.zone(i, j) {
            Some(t) if t == b'k' || road_cell(t) => 1.0,
            _ => 0.0,
        }
    }

    pub fn lf(&self, x: f32, z: f32) -> f32 {
        let gx = x / CELL - 0.5;
        let gz = z / CELL - 0.5;
        let (fi, fj) = (gx.floor(), gz.floor());
        let (a, b) = (gx - fi, gz - fj);
        let (i, j) = (fi as i32, fj as i32);
        (self.lms(i, j) * (1.0 - a) + self.lms(i + 1, j) * a) * (1.0 - b)
            + (self.lms(i, j + 1) * (1.0 - a) + self.lms(i + 1, j + 1) * a) * b
            + nz(x, z) * 0.08
    }

    /// LMw из map-zones.js: 1 для болота 's', иначе 0.
    fn lmw(&self, i: i32, j: i32) -> f32 {
        match self.zone(i, j) {
            Some(b's') => 1.0,
            _ => 0.0,
        }
    }

    /// lfs = lf(x, z, LMw) из map-zones.js.
    pub fn lfs(&self, x: f32, z: f32) -> f32 {
        let gx = x / CELL - 0.5;
        let gz = z / CELL - 0.5;
        let (fi, fj) = (gx.floor(), gz.floor());
        let (a, b) = (gx - fi, gz - fj);
        let (i, j) = (fi as i32, fj as i32);
        (self.lmw(i, j) * (1.0 - a) + self.lmw(i + 1, j) * a) * (1.0 - b)
            + (self.lmw(i, j + 1) * (1.0 - a) + self.lmw(i + 1, j + 1) * a) * b
            + nz(x, z) * 0.08
    }

    pub fn water(&self, x: f32, z: f32) -> bool {
        if x >= 0.0 && z >= 0.0 && x < WS && z < WS && self.ct(x, z) == b'u' {
            return !on_dk(z);
        }
        self.lf(x, z) < 0.28
    }

    pub fn blocked(&self, x: f32, z: f32) -> bool {
        if x < -520.0 || z < -520.0 || x > WS + 520.0 || z > WS + 520.0 {
            return true;
        }
        if x < 0.0 || z < 0.0 || x >= WS || z >= WS {
            return false;
        }
        let ix = (x / CELL) as usize;
        let iz = (z / CELL) as usize;
        match self.zones[ix][iz] {
            b'.' | b's' => false,
            b'u' => !on_dk(z),
            _ => {
                let c = ix * N + iz;
                let s = self.rect_start[c] as usize;
                let e = self.rect_start[c + 1] as usize;
                self.rects[s..e].iter().any(|c| x > c[0] && x < c[2] && z > c[1] && z < c[3])
            }
        }
    }

    pub fn hit(&self, x: f32, z: f32, r: f32) -> bool {
        self.blocked(x + r, z) || self.blocked(x - r, z) || self.blocked(x, z + r) || self.blocked(x, z - r)
    }

    /// Проверяет, перекрыта ли линия видимости между (x0, z0) и (x1, z1) зданием (rect).
    pub fn occluded(&self, x0: f32, z0: f32, x1: f32, z1: f32) -> bool {
        let dx = x1 - x0;
        let dz = z1 - z0;
        let dist = (dx * dx + dz * dz).sqrt();
        if dist < 4.0 {
            return false;
        }
        let step = 3.0;
        let inv = 1.0 / dist;
        let sx = dx * inv;
        let sz = dz * inv;
        let mut t = 2.0;
        let end = dist - 1.5;
        while t < end {
            let x = x0 + sx * t;
            let z = z0 + sz * t;
            if x >= 0.0 && z >= 0.0 && x < WS && z < WS {
                let ix = (x / CELL) as usize;
                let iz = (z / CELL) as usize;
                if !matches!(self.zones[ix][iz], b'.' | b's' | b'u') {
                    let c = ix * N + iz;
                    let s = self.rect_start[c] as usize;
                    let e = self.rect_start[c + 1] as usize;
                    if self.rects[s..e].iter().any(|r| x > r[0] && x < r[2] && z > r[1] && z < r[3]) {
                        return true;
                    }
                }
            }
            t += step;
        }
        false
    }

    /// Видимость объекта из камеры: дистанция, конус обзора и перекрытие домами.
    pub fn is_visible_from_camera(&self, cam: &Transform, target: Vec3, max_dist_sq: f32) -> bool {
        let dx = target.x - cam.translation.x;
        let dz = target.z - cam.translation.z;
        let d2 = dx * dx + dz * dz;
        if d2 >= max_dist_sq {
            return false;
        }
        if d2 > 25.0 {
            let to = (target - cam.translation).normalize_or_zero();
            if to.dot(cam.forward().as_vec3()) < 0.30 {
                return false;
            }
        }
        !self.occluded(cam.translation.x, cam.translation.z, target.x, target.z)
    }

    pub fn lamp_blocks(&self, x: f32, z: f32, ox: f32, oz: f32) -> bool {
        let (cx, cz) = ((x / 8.0).floor() as i32, (z / 8.0).floor() as i32);
        for i in -1..=1 {
            let row = self.lamp_row(cx + i);
            for j in -1..=1 {
                let kz = cz + j;
                for (_, p) in Self::lamps_in_row(row, kz) {
                    let (dx, dz) = (x - p.x, z - p.y);
                    let d2 = dx * dx + dz * dz;
                    if d2 < 0.3025 {
                        let (ex, ez) = (ox - p.x, oz - p.y);
                        if d2 < ex * ex + ez * ez {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }

    fn lamp_row(&self, kx: i32) -> &[(i32, Vec2)] {
        let r = i64::from(kx) - i64::from(self.lamp_x0);
        let rows = self.lamp_rows.len().saturating_sub(1);
        if r < 0 || r >= rows as i64 {
            return &[];
        }
        let r = r as usize;
        &self.lamp_pts[self.lamp_rows[r] as usize..self.lamp_rows[r + 1] as usize]
    }

    fn lamps_in_row(row: &[(i32, Vec2)], kz: i32) -> &[(i32, Vec2)] {
        let lo = row.partition_point(|e| e.0 < kz);
        let hi = lo + row[lo..].partition_point(|e| e.0 == kz);
        &row[lo..hi]
    }

    fn capacity_hint(&self) -> (usize, usize) {
        let mut cells = 0usize;
        let mut rects = SHOPS_BEFORE_HOME.len() + 2 + 1 + SHOPS_AFTER_HOME.len();
        for i in 0..N {
            for j in 0..N {
                let zn = self.zones[i][j];
                if !road_cell(zn) {
                    continue;
                }
                cells += 1;
                rects += match zn {
                    b't' | b'b' => 1,
                    b'h' if i == 3 && j == 3 => 0,
                    b'h' => 4,
                    b'i' => 6,
                    b'g' | b'd' | b'p' => 0,
                    _ => 2,
                };
            }
        }
        (rects, cells * 5)
    }

    fn build_cells(&self, rects: &mut Vec<[f32; 4]>, lamps: &mut Vec<(i32, i32, Vec2)>) {
        let mut rng = Rng(0x9e37_79b9);
        for i in 0..N {
            for j in 0..N {
                let zn = self.zones[i][j];
                if matches!(zn, b'.' | b's' | b'u' | b'k') {
                    continue;
                }
                let bx = i as f32 * CELL + RD;
                let bz = j as f32 * CELL + RD;
                let (cx, cz) = (bx + 20.0, bz + 20.0);
                push_lamp(lamps, bx + 1.5, bz + 1.5);
                match zn {
                    b't' => {
                        let w = rng.range(22.0, 30.0);
                        rects.push([cx - w / 2.0 - 0.1, cz - w / 2.0 - 0.1, cx + w / 2.0 + 0.1, cz + w / 2.0 + 0.1]);
                    }
                    b'h' if i == 3 && j == 3 => {}
                    b'h' => {
                        for a in 0..4 {
                            let ox = if a % 2 == 1 { 10.5 } else { -10.5 };
                            let oz = if a >> 1 == 1 { 10.5 } else { -10.5 };
                            rects.push([cx + ox - 4.8, cz + oz - 4.8, cx + ox + 4.8, cz + oz + 4.8]);
                        }
                    }
                    b'b' => rects.push([cx - 13.0, cz - 10.0, cx + 3.0, cz + 2.0]),
                    b'i' => {
                        rects.push([cx - 15.1, cz - 17.1, cx + 15.1, cz - 2.9]);
                        rects.push([cx - 15.1, cz + 3.9, cx + 15.1, cz + 16.1]);
                        rects.push([cx + 10.4, cz - 1.6, cx + 13.6, cz + 1.6]);
                        for k in 0..3 {
                            let k = k as f32;
                            rects.push([cx - 13.2 + k * 8.0, cz - 0.8, cx - 6.8 + k * 8.0, cz + 1.8]);
                        }
                    }
                    b'g' | b'd' | b'p' => {}
                    _ => {
                        rects.push([cx - 16.6, cz - 14.1, cx - 1.4, cz + 14.1]);
                        rects.push([cx + 1.4, cz - 14.1, cx + 16.6, cz + 14.1]);
                    }
                }
            }
        }
    }

    fn build_shops(&self, rects: &mut Vec<[f32; 4]>) {
        for &(i, j, home) in &SHOPS_BEFORE_HOME {
            push_shop(rects, i, j, home);
        }
        let (hi, hj) = HOME_CELL;
        let bx = hi as f32 * CELL + RD;
        let bz = hj as f32 * CELL + RD;
        rects.push([bx + 3.0, bz + 22.0, bx + 23.0, bz + 36.2]);
        rects.push([bx + 26.0, bz + 4.0, bx + 38.0, bz + 16.0]);
        for (di, dj) in RONI_OFFSETS {
            let (i, j) = (hi + di, hj + dj);
            if let Some(t) = self.zone(i, j) {
                if road_cell(t) && !shop_taken(i, j) {
                    push_shop(rects, i, j, false);
                    break;
                }
            }
        }
        for &(i, j, home) in &SHOPS_AFTER_HOME {
            push_shop(rects, i, j, home);
        }
    }

    fn build_road_lamps(&self, lamps: &mut Vec<(i32, i32, Vec2)>) {
        for i in 0..N as i32 {
            for j in 0..N as i32 {
                if !road_cell(self.zones[i as usize][j as usize]) {
                    continue;
                }
                for o in [26.0f32, 50.0] {
                    let odd = (i + j + if o > 30.0 { 1 } else { 0 }) & 1 == 1;
                    let sd = if odd { 11.4 } else { -11.4 };
                    let (x, z) = (i as f32 * CELL + o, j as f32 * CELL + 10.0 + sd);
                    if !self.water(x, z) {
                        push_lamp(lamps, x, z);
                    }
                    let (x, z) = (i as f32 * CELL + 10.0 + sd, j as f32 * CELL + o);
                    if !self.water(x, z) {
                        push_lamp(lamps, x, z);
                    }
                }
            }
        }
    }

    fn index_rects(&mut self, rects: Vec<[f32; 4]>) {
        let start = &mut self.rect_start;
        for r in &rects {
            let (x0, x1, z0, z1) = rect_cells(r);
            for ix in x0..=x1 {
                for iz in z0..=z1 {
                    start[ix * N + iz] += 1;
                }
            }
        }
        let mut acc = 0u32;
        for s in start[..NN].iter_mut() {
            acc += *s;
            *s = acc;
        }
        start[NN] = acc;
        let mut out = vec![[0.0f32; 4]; acc as usize];
        for r in &rects {
            let (x0, x1, z0, z1) = rect_cells(r);
            for ix in x0..=x1 {
                for iz in z0..=z1 {
                    let c = ix * N + iz;
                    start[c] -= 1;
                    out[start[c] as usize] = *r;
                }
            }
        }
        self.rects = out;
    }

    fn index_lamps(&mut self, mut lamps: Vec<(i32, i32, Vec2)>) {
        lamps.sort_unstable_by_key(|&(kx, kz, _)| (kx, kz));
        let (x0, x1) = match (lamps.first(), lamps.last()) {
            (Some(a), Some(b)) => (a.0, b.0),
            _ => {
                self.lamp_x0 = 0;
                self.lamp_rows = vec![0];
                self.lamp_pts = Vec::new();
                return;
            }
        };
        let rows = (i64::from(x1) - i64::from(x0)) as usize + 1;
        let mut offs = vec![0u32; rows + 1];
        for &(kx, _, _) in &lamps {
            offs[(i64::from(kx) - i64::from(x0)) as usize + 1] += 1;
        }
        for r in 0..rows {
            offs[r + 1] += offs[r];
        }
        self.lamp_x0 = x0;
        self.lamp_rows = offs;
        self.lamp_pts = lamps.into_iter().map(|(_, kz, p)| (kz, p)).collect();
    }
}

pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(WorldMap::generate());
    }
}
