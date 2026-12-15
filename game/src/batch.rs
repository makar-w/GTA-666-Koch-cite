use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues};
use bevy::prelude::*;

use crate::world::CELL;

const CHUNK_CELLS: f32 = 6.0;

#[derive(Default)]
struct Buffers {
    pos: Vec<[f32; 3]>,
    nrm: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    idx: Vec<u32>,
}

#[derive(Default)]
pub struct StaticBatch {
    groups: HashMap<(i32, i32, AssetId<StandardMaterial>), (Handle<StandardMaterial>, Buffers)>,
}

impl StaticBatch {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self, mesh: &Mesh, mat: &Handle<StandardMaterial>, t: Transform) -> bool {
        if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
            return false;
        }
        let Some(VertexAttributeValues::Float32x3(pos)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
            return false;
        };
        let chunk = CELL * CHUNK_CELLS;
        let key = (
            (t.translation.x / chunk).floor() as i32,
            (t.translation.z / chunk).floor() as i32,
            mat.id(),
        );
        let (_, b) = self.groups.entry(key).or_insert_with(|| (mat.clone(), Buffers::default()));

        let m = t.compute_affine();
        let nm = Mat3::from(m.matrix3).inverse().transpose();
        let base = b.pos.len() as u32;
        let n = pos.len();

        b.pos.extend(pos.iter().map(|p| m.transform_point3(Vec3::from(*p)).to_array()));
        match mesh.attribute(Mesh::ATTRIBUTE_NORMAL) {
            Some(VertexAttributeValues::Float32x3(v)) => {
                b.nrm.extend(v.iter().map(|q| (nm * Vec3::from(*q)).normalize_or_zero().to_array()));
            }
            _ => b.nrm.extend(std::iter::repeat_n([0.0, 1.0, 0.0], n)),
        }
        match mesh.attribute(Mesh::ATTRIBUTE_UV_0) {
            Some(VertexAttributeValues::Float32x2(v)) => b.uv.extend_from_slice(v),
            _ => b.uv.extend(std::iter::repeat_n([0.0, 0.0], n)),
        }
        match mesh.indices() {
            Some(Indices::U16(i)) => b.idx.extend(i.iter().map(|&k| base + u32::from(k))),
            Some(Indices::U32(i)) => b.idx.extend(i.iter().map(|&k| base + k)),
            None => b.idx.extend(base..base + n as u32),
        }
        true
    }

    pub fn spawn(self, commands: &mut Commands, meshes: &mut Assets<Mesh>) {
        for (_, (mat, b)) in self.groups {
            if b.idx.is_empty() {
                continue;
            }
            let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
                .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, b.pos)
                .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, b.nrm)
                .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, b.uv)
                .with_inserted_indices(Indices::U32(b.idx));
            commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(mat), Transform::IDENTITY));
        }
    }
}