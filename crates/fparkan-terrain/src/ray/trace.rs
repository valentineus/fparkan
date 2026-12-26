//! Terrain.dll RVA 0x14b20 on the retained landscape geometry.

use super::{CollisionGridSource, LandscapeCollision};
use fparkan_x87::{
    terrain::{
        landscape::ray::{
            face::decode_face_plane_10910, landscape_ray_14b20, FaceView, LandscapeRayError,
            LandscapeRayHost, RayGrid,
        },
        world::ray::RayHit,
    },
    X87Stack,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LandscapeTraceError {
    GridDivision { rva: u32, total: u32, width: u32 },
    StaticCell { rva: u32, cell: u32 },
    FaceVertex { rva: u32, ordinal: u32 },
    Selector { rva: u32, selector: u32 },
    Axis { rva: u32, axis: u32 },
    DynamicRow { rva: u32, cell: u32 },
    DynamicOrdinal { rva: u32, cell: u32, index: u32 },
}

impl CollisionGridSource {
    /// Build the grid once at landscape initialization, with that call's x87 state.
    pub fn ray_grid(self, stack: &mut X87Stack) -> Result<RayGrid, LandscapeTraceError> {
        let height = (self.total as i32).checked_div(self.width as i32).ok_or(
            LandscapeTraceError::GridDivision {
                rva: 0xf14f,
                total: self.total,
                width: self.width,
            },
        )?;
        Ok(RayGrid::from_bounds(
            stack,
            self.origin,
            self.cell_min,
            self.cell_max,
            [self.width, height as u32],
        ))
    }
}

/// The initialized landscape and its registered scene ID.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LandscapeTraceState {
    pub grid: RayGrid,
    pub flags: u32,
    pub scene_id: u32,
    pub normal_scale: u32,
}

/// Read the live alternate face rows at landscape +0x7b64. The header count
/// is signed. Each entry carries a face ordinal in the first of two words.
pub trait DynamicFaceRows {
    fn count(&mut self, cell: u32) -> Result<i32, LandscapeTraceError>;
    fn ordinal(&mut self, cell: u32, index: u32) -> Result<u32, LandscapeTraceError>;
}

pub struct LandscapeRayProvider<'source, 'rows, R: ?Sized> {
    source: LandscapeCollision<'source>,
    state: LandscapeTraceState,
    rows: &'rows mut R,
}

impl<'source> LandscapeCollision<'source> {
    pub fn ray_provider<'rows, R: DynamicFaceRows + ?Sized>(
        &self,
        state: LandscapeTraceState,
        rows: &'rows mut R,
    ) -> LandscapeRayProvider<'source, 'rows, R> {
        LandscapeRayProvider {
            source: LandscapeCollision {
                source: self.source,
            },
            state,
            rows,
        }
    }
}

impl<R: DynamicFaceRows + ?Sized> LandscapeRayProvider<'_, '_, R> {
    pub fn trace(
        &mut self,
        stack: &mut X87Stack,
        errno: &mut u32,
        mode: u32,
        origin: &[u32; 3],
        filter: &[u32; 8],
        hit: &mut RayHit<'_>,
    ) -> Result<u32, LandscapeRayError<LandscapeTraceError>> {
        landscape_ray_14b20(self, stack, errno, mode, origin, filter, hit)
    }
}

impl<R: DynamicFaceRows + ?Sized> LandscapeRayHost for LandscapeRayProvider<'_, '_, R> {
    type Face = FaceView;
    type StaticCell = (u16, u16);
    type Error = LandscapeTraceError;

    fn flags(&self) -> u32 {
        self.state.flags
    }

    fn grid(&self) -> RayGrid {
        self.state.grid
    }

    fn static_cell(&mut self, cell: u32) -> Result<Option<Self::StaticCell>, Self::Error> {
        let span = self
            .source
            .static_face_span(cell)
            .ok_or(LandscapeTraceError::StaticCell { rva: 0x14e03, cell })?;
        Ok(Some((span.start as u16, (span.end - span.start) as u16)))
    }

    fn static_bounds(&mut self, cell: Self::StaticCell) -> Result<(u16, u16), Self::Error> {
        Ok(cell)
    }

    fn dynamic_count(&mut self, cell: u32) -> Result<i32, Self::Error> {
        self.rows.count(cell)
    }

    fn dynamic_ordinal(&mut self, cell: u32, index: u32) -> Result<u32, Self::Error> {
        self.rows.ordinal(cell, index)
    }

    fn face_lookup(
        &mut self,
        ordinal: u32,
        selector: u32,
        stack: &mut X87Stack,
    ) -> Result<Option<Self::Face>, Self::Error> {
        if !matches!(selector, 3 | 0x13) {
            return Err(LandscapeTraceError::Selector {
                rva: 0x10910,
                selector,
            });
        }
        let Some(face) = self.source.static_face(ordinal) else {
            return Ok(None);
        };
        let [Some(a), Some(b), Some(c)] = face.vertices.map(|index| self.source.vertex(index))
        else {
            return Err(LandscapeTraceError::FaceVertex {
                rva: 0x10980,
                ordinal,
            });
        };
        let packed = std::array::from_fn(|index| {
            i16::from_le_bytes([face.tail_raw[index * 2], face.tail_raw[index * 2 + 1]])
        });
        let (normal, offset) = decode_face_plane_10910(stack, packed, self.state.normal_scale, a);
        Ok(Some(FaceView {
            flags: face.flags.0,
            normal,
            offset,
            vertices: [a, b, c],
        }))
    }

    fn face_view(&mut self, face: Self::Face) -> Result<FaceView, Self::Error> {
        Ok(face)
    }

    fn face_id(&mut self, _face: Self::Face, _stack: &mut X87Stack) -> Result<u32, Self::Error> {
        Ok(self.state.scene_id)
    }

    fn axis_error(&mut self, axis: u32, _stack: &mut X87Stack) -> Result<(), Self::Error> {
        Err(LandscapeTraceError::Axis { rva: 0x14db2, axis })
    }
}

#[cfg(test)]
mod tests;
