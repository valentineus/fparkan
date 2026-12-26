//! Borrowed source geometry for Terrain's landscape ray queries.

use crate::TerrainWorld;
use fparkan_terrain_format::{LandMeshDocument, TerrainFace28};
use fparkan_x87::X87Stack;
use std::ops::Range;

pub mod trace;

/// The authored inputs to the landscape's grid initialization.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CollisionGridSource {
    pub origin: [u32; 2],
    pub cell_min: [u32; 2],
    pub cell_max: [u32; 2],
    pub total: u32,
    pub width: u32,
}

/// A view of the same land mesh retained by the mission's terrain world.
pub struct LandscapeCollision<'a> {
    source: &'a LandMeshDocument,
}

impl TerrainWorld {
    pub fn landscape_collision(&self) -> Option<LandscapeCollision<'_>> {
        self.source_mesh()
            .map(|source| LandscapeCollision { source })
    }
}

impl<'a> LandscapeCollision<'a> {
    /// iron3d.dll RVA 0x60855..0x6086d and 0xa39d1..0xa39dc.
    /// The first 24 words of mesh type 2 are published by Terrain 0x11240.
    pub fn probe_top(&self, stack: &mut X87Stack) -> Option<u32> {
        let header = &self.source.slots.header_raw;
        stack.fld_m32(word(header, 17 * 4)?);
        stack.fsub_m32(word(header, 2 * 4)?);
        Some(stack.fstp_m32())
    }

    /// Terrain.dll RVA 0x0f0cf..0x0f290. The bounds at type-2 +0x94
    /// start eight bytes into the first slot after the 0x8c-byte header.
    pub fn grid_source(&self) -> Option<CollisionGridSource> {
        let type1 = self
            .source
            .streams
            .iter()
            .find(|entry| entry.type_id == 1)?;
        let header = &self.source.slots.header_raw;
        let corners = self.source.slots.slots_raw.first()?;
        Some(CollisionGridSource {
            origin: [word(header, 0)?, word(header, 4)?],
            cell_min: [word(corners, 8)?, word(corners, 12)?],
            cell_max: [word(corners, 20)?, word(corners, 24)?],
            total: type1.attributes.attr1,
            width: type1.attributes.attr2,
        })
    }

    /// Terrain.dll RVA 0x14df6..0x14e36, the static span of a cell.
    pub fn static_face_span(&self, cell: u32) -> Option<Range<u32>> {
        let node_slot = usize::try_from(cell)
            .ok()?
            .checked_mul(38)?
            .checked_add(8)?;
        let slot = usize::from(halfword(&self.source.nodes_raw, node_slot)?);
        let descriptor = self.source.slots.slots_raw.get(slot)?;
        let first = u32::from(halfword(descriptor, 0)?);
        let count = u32::from(halfword(descriptor, 2)?);
        let end = first + count;
        (end <= u32::try_from(self.source.faces.len()).ok()?).then_some(first..end)
    }

    pub fn static_face(&self, index: u32) -> Option<&'a TerrainFace28> {
        self.source.faces.get(index as usize)
    }

    pub fn vertex(&self, index: u16) -> Option<[u32; 3]> {
        self.source
            .positions
            .get(usize::from(index))
            .map(|vertex| vertex.map(f32::to_bits))
    }
}

fn word(bytes: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        bytes.get(offset..offset + 4)?.try_into().ok()?,
    ))
}

fn halfword(bytes: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        bytes.get(offset..offset + 2)?.try_into().ok()?,
    ))
}

#[cfg(test)]
mod tests;
