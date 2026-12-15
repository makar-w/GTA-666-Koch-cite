use std::cmp::Ordering;
use std::collections::BinaryHeap;

use bevy::prelude::*;

use crate::world::{WorldMap, CELL, N};

// Road graph and routing ported from js/gameplay/police.js: NV (560-576), nvX/nvZ, clearL (579-596),
// the turn-penalised Dijkstra _tdijRun (597-680), tnodes and navPath (710-771).
// TODO: roadRoute/_nearestRoad/simpR (used by other modules, not by the police).

const NN: usize = N * N;
/// TPEN in police.js: extra cost for changing direction at a node.
const TPEN: f32 = 90.0;

pub fn nv_x(k: usize) -> f32 {
    (k / N) as f32 * CELL + 10.0
}

pub fn nv_z(k: usize) -> f32 {
    (k % N) as f32 * CELL + 10.0
}

#[derive(Clone, Copy, PartialEq)]
struct Item {
    c: f32,
    s: usize,
}

impl Eq for Item {}

impl Ord for Item {
    // Reversed so BinaryHeap pops the smallest cost first.
    fn cmp(&self, o: &Self) -> Ordering {
        o.c.partial_cmp(&self.c).unwrap_or(Ordering::Equal)
    }
}

impl PartialOrd for Item {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

/// NV in police.js: road-cell adjacency, node k = i * N + j at (i * CELL + 10, j * CELL + 10).
#[derive(Resource)]
pub struct NavGrid {
    adj: Vec<Vec<usize>>,
}

impl NavGrid {
    pub fn build(world: &WorldMap) -> Self {
        let center = |i: usize, j: usize| (i as f32 * CELL + CELL * 0.5, j as f32 * CELL + CELL * 0.5);
        let rc = |i: usize, j: usize| {
            if i >= N || j >= N {
                return false;
            }
            let (x, z) = center(i, j);
            world.road_or_bridge_at(x, z)
        };
        let road = |i: usize, j: usize| {
            let (x, z) = center(i, j);
            world.road_at(x, z)
        };
        let mut adj = vec![Vec::new(); NN];
        let mut ln = |a: usize, b: usize| {
            adj[a].push(b);
            adj[b].push(a);
        };
        for i in 0..N {
            for j in 0..N {
                if rc(i, j) && rc(i + 1, j) {
                    ln(i * N + j, (i + 1) * N + j);
                }
                if road(i, j) && rc(i, j + 1) {
                    ln(i * N + j, i * N + j + 1);
                }
            }
        }
        Self { adj }
    }

    fn linked(&self, a: i64, b: i64) -> bool {
        a >= 0 && (a as usize) < NN && self.adj[a as usize].contains(&(b as usize))
    }

    #[allow(clippy::too_many_arguments)]
    fn seed(&self, k: i64, sx: f32, sz: f32, hx: f32, hz: f32, d: &mut [f32], heap: &mut BinaryHeap<Item>) {
        if k < 0 || k as usize >= NN || self.adj[k as usize].is_empty() {
            return;
        }
        let k = k as usize;
        let (dx, dz) = (nv_x(k) - sx, nv_z(k) - sz);
        let c = dx.hypot(dz) + if dx * hx + dz * hz < -4.0 { 24.0 } else { 0.0 };
        let s = k * 5 + 4;
        if c < d[s] {
            d[s] = c;
            heap.push(Item { c, s });
        }
    }

    /// navPath in police.js:710-771: road waypoints from (sx, sz) heading hd towards (px, pz).
    pub fn nav_path(&self, sx: f32, sz: f32, hd: f32, px: f32, pz: f32) -> Vec<(f32, f32)> {
        let (hx, hz) = hd.sin_cos();
        let mut d = vec![1e9f32; NN * 5];
        let mut pv = vec![usize::MAX; NN * 5];
        let mut heap = BinaryHeap::new();

        let n = N as i64;
        let i0 = ((sx - 10.0) / CELL).floor() as i64;
        let j0 = ((sz - 10.0) / CELL).floor() as i64;
        let ir = ((sx - 10.0) / CELL).round() as i64;
        let jr = ((sz - 10.0) / CELL).round() as i64;
        let on_h = i0 >= 0
            && i0 + 1 < n
            && jr >= 0
            && jr < n
            && (sz - (jr as f32 * CELL + 10.0)).abs() < 9.0
            && self.linked(i0 * n + jr, (i0 + 1) * n + jr);
        let on_v = j0 >= 0
            && j0 + 1 < n
            && ir >= 0
            && ir < n
            && (sx - (ir as f32 * CELL + 10.0)).abs() < 9.0
            && self.linked(ir * n + j0, ir * n + j0 + 1);
        if on_h {
            self.seed(i0 * n + jr, sx, sz, hx, hz, &mut d, &mut heap);
            self.seed((i0 + 1) * n + jr, sx, sz, hx, hz, &mut d, &mut heap);
        }
        if on_v {
            self.seed(ir * n + j0, sx, sz, hx, hz, &mut d, &mut heap);
            self.seed(ir * n + j0 + 1, sx, sz, hx, hz, &mut d, &mut heap);
        }
        if !on_h && !on_v {
            for k in 0..NN {
                if !self.adj[k].is_empty() && (nv_x(k) - sx).hypot(nv_z(k) - sz) < 80.0 {
                    self.seed(k as i64, sx, sz, hx, hz, &mut d, &mut heap);
                }
            }
        }

        // _tdijRun: state s = node * 5 + arrival direction (4 = none yet).
        while let Some(Item { c, s }) = heap.pop() {
            if c > d[s] {
                continue;
            }
            let (k, dir) = (s / 5, s % 5);
            for &q in &self.adj[k] {
                let nd = if q == k + N {
                    0
                } else if q + N == k {
                    1
                } else if q == k + 1 {
                    2
                } else {
                    3
                };
                let nc = c + CELL + if dir != 4 && dir != nd { TPEN } else { 0.0 };
                let ns = q * 5 + nd;
                if nc < d[ns] {
                    d[ns] = nc;
                    pv[ns] = s;
                    heap.push(Item { c: nc, s: ns });
                }
            }
        }

        let mut gs = None;
        let mut bs = 1e9f32;
        for k in 0..NN {
            let mut bc = 1e9f32;
            let mut b = 0;
            for dd in 0..5 {
                let v = d[k * 5 + dd];
                if v < bc {
                    bc = v;
                    b = k * 5 + dd;
                }
            }
            if bc < 1e8 {
                let s = bc + 1.15 * (nv_x(k) - px).hypot(nv_z(k) - pz);
                if s < bs {
                    bs = s;
                    gs = Some(b);
                }
            }
        }
        let Some(mut s) = gs else {
            return Vec::new();
        };
        // tnodes: follow the predecessors back to a seed.
        let mut out = Vec::new();
        loop {
            let k = s / 5;
            out.push((nv_x(k), nv_z(k)));
            if pv[s] == usize::MAX {
                break;
            }
            s = pv[s];
        }
        out.reverse();
        out
    }
}

/// clearL in police.js:579-596: straight line free of buildings and water, optionally w metres wide.
pub fn clear_l(world: &WorldMap, x1: f32, z1: f32, x2: f32, z2: f32, w: f32) -> bool {
    let (dx, dz) = (x2 - x1, z2 - z1);
    let d = dx.hypot(dz);
    let n = ((d / 3.0).ceil() as i32).max(1);
    let (ox, oz) = if d > 0.0 { (-dz / d * w, dx / d * w) } else { (0.0, 0.0) };
    for i in 1..=n {
        let t = i as f32 / n as f32;
        let (x, z) = (x1 + dx * t, z1 + dz * t);
        if world.blocked(x, z) || world.water(x, z) {
            return false;
        }
        if w != 0.0 && (world.blocked(x + ox, z + oz) || world.blocked(x - ox, z - oz)) {
            return false;
        }
    }
    true
}

pub struct NavPlugin;

impl Plugin for NavPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, build_nav);
    }
}

fn build_nav(mut commands: Commands, world: Res<WorldMap>) {
    commands.insert_resource(NavGrid::build(&world));
}
