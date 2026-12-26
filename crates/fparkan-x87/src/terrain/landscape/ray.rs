//! Terrain landscape ray and face queries.

pub mod face;

use crate::{crt::floor::floor_583b3, terrain::world::ray::RayHit, X87Stack};

/// The grid words used by Terrain.dll's landscape collision provider.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RayGrid {
    pub origin: [u32; 2],
    pub step: [u32; 2],
    pub inverse: [u32; 2],
    pub counts: [u32; 2],
}

impl RayGrid {
    /// Terrain.dll RVA 0xf23f..0xf290. Each step is stored before division.
    pub fn from_bounds(
        stack: &mut X87Stack,
        origin: [u32; 2],
        lower: [u32; 2],
        upper: [u32; 2],
        counts: [u32; 2],
    ) -> Self {
        let mut step = [0; 2];
        let mut inverse = [0; 2];
        for i in 0..2 {
            stack.fld_m32(upper[i]);
            stack.fsub_m32(lower[i]);
            step[i] = stack.fstp_m32();
        }
        for i in 0..2 {
            stack.fld_m32(0x3f80_0000);
            stack.fdiv_m32(step[i]);
            inverse[i] = stack.fstp_m32();
        }
        Self {
            origin,
            step,
            inverse,
            counts,
        }
    }
}

/// The borrowed values of a face returned by the landscape's slot +0x10.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FaceView {
    pub flags: u32,
    pub normal: [u32; 3],
    pub offset: u32,
    pub vertices: [[u32; 3]; 3],
}

/// Landscape storage and calls made by Terrain.dll RVA 0x14b20.
pub trait LandscapeRayHost {
    type Face: Copy;
    type StaticCell: Copy;
    type Error;

    fn flags(&self) -> u32;
    fn grid(&self) -> RayGrid;
    fn static_cell(&mut self, cell: u32) -> Result<Option<Self::StaticCell>, Self::Error>;
    fn static_bounds(&mut self, cell: Self::StaticCell) -> Result<(u16, u16), Self::Error>;
    fn dynamic_count(&mut self, cell: u32) -> Result<i32, Self::Error>;
    fn dynamic_ordinal(&mut self, cell: u32, index: u32) -> Result<u32, Self::Error>;
    fn face_lookup(
        &mut self,
        ordinal: u32,
        selector: u32,
        stack: &mut X87Stack,
    ) -> Result<Option<Self::Face>, Self::Error>;
    fn face_view(&mut self, face: Self::Face) -> Result<FaceView, Self::Error>;
    fn face_id(&mut self, face: Self::Face, stack: &mut X87Stack) -> Result<u32, Self::Error>;
    fn axis_error(&mut self, axis: u32, stack: &mut X87Stack) -> Result<(), Self::Error>;

    /// A replaced virtual slot may intercept the recursive dispatch.
    fn trace_override(
        &mut self,
        _stack: &mut X87Stack,
        _errno: &mut u32,
        _mode: u32,
        _origin: &[u32; 3],
        _filter: &[u32; 8],
        _hit: &mut RayHit<'_>,
    ) -> Result<Option<u32>, Self::Error> {
        Ok(None)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LandscapeRayError<E> {
    Host(E),
    InvalidAxis { rva: u32, axis: u32 },
    UninitializedDistance { rva: u32 },
}

fn expand_filter(high: u32, low: u32) -> u32 {
    const HIGH: [u32; 6] = [0x100, 0x8000, 0x10000, 0x40000, 0x80000, 0x80];
    const LOW: [u32; 16] = [
        1, 8, 0x10, 0x20, 0x1000, 0x4000, 2, 0x400, 0x800, 0x20000, 0x2000, 0x200, 4, 0x40, 0,
        0x200000,
    ];
    let mut result = 0;
    for (i, bit) in HIGH.into_iter().enumerate() {
        if high & (1 << i) != 0 {
            result |= bit;
        }
    }
    for (i, bit) in LOW.into_iter().enumerate() {
        if low & (1 << i) != 0 {
            result |= bit;
        }
    }
    result
}

fn grid_index(stack: &mut X87Stack, errno: &mut u32, value: u32, origin: u32, inverse: u32) -> i32 {
    stack.fld_m32(value);
    stack.fsub_m32(origin);
    stack.fmul_m32(inverse);
    let bits = stack.fstp_m64();
    floor_583b3(stack, errno, bits);
    stack.fistp_m64() as i32
}

// Terrain.dll RVA 0x2910, followed by the two FCOM/FCOMP tests.
fn inside_face(
    stack: &mut X87Stack,
    vertices: [[u32; 3]; 3],
    origin: &[u32; 3],
    x: usize,
    y: usize,
) -> bool {
    stack.fld_m32(origin[y]);
    stack.fld_m32(origin[x]);
    let origin_x = stack.fstp_m32();
    let origin_y = stack.fstp_m32();
    let mut nonnegative = true;
    let mut nonpositive = true;
    for i in 0..3 {
        let next = (i + 1) % 3;
        let a = vertices[i];
        let b = vertices[next];
        stack.fld_m32(a[y]);
        stack.fld_m32(a[x]);
        let a_x = stack.fstp_m32();
        let a_y = stack.fstp_m32();
        stack.fld_m32(origin_y);
        stack.fsub_m32(a_y);
        stack.fld_m32(b[x]);
        stack.fsub_m32(a_x);
        stack.fmulp_st(1);
        stack.fld_m32(b[y]);
        stack.fsub_m32(a_y);
        stack.fld_m32(origin_x);
        stack.fsub_m32(a_x);
        stack.fmulp_st(1);
        stack.fsubp_st1();
        nonnegative &= stack.fcom_m32(0) & 0x0100 == 0;
        nonpositive &= stack.fcomp_m32(0) & 0x4100 != 0;
        if !nonnegative && !nonpositive {
            return false;
        }
    }
    true
}

fn copy_hit(from: &RayHit<'_>, to: &mut RayHit<'_>) {
    for i in [0, 1, 2, 3, 4, 5, 6, 8, 7] {
        if i < 5 {
            to.prefix[i] = from.prefix[i];
        } else {
            to.tail[i - 5] = from.tail[i - 5];
        }
    }
}

fn split_ray<H: LandscapeRayHost>(
    host: &mut H,
    stack: &mut X87Stack,
    errno: &mut u32,
    mode: u32,
    origin: &[u32; 3],
    filter: &[u32; 8],
    hit: &mut RayHit<'_>,
) -> Result<u32, LandscapeRayError<H::Error>> {
    let mut best_prefix = [0, 0xffff_fffe, u32::MAX, u32::MAX, u32::MAX];
    let mut best_tail = [None, None, None, Some(0x7f7f_ffff)];
    let mut best = RayHit::new(&mut best_prefix, &mut best_tail);
    let mut local = *filter;
    let mut found = false;
    for pass in 0..2 {
        local[5] = if pass == 0 {
            filter[5] | 0x200
        } else {
            (filter[5] & !0x200) | 0x400
        };
        let result = match host
            .trace_override(stack, errno, mode, origin, &local, hit)
            .map_err(LandscapeRayError::Host)?
        {
            Some(result) => result,
            None => landscape_ray_14b20(host, stack, errno, mode, origin, &local, hit)?,
        };
        if result != 0 {
            found = true;
            let distance = hit
                .word(8)
                .ok_or(LandscapeRayError::UninitializedDistance {
                    rva: if pass == 0 { 0x14c18 } else { 0x14c87 },
                })?;
            stack.fld_m32(distance);
            let best_distance = best.word(8).unwrap();
            if stack.fcomp_m32(best_distance) & 0x0100 != 0 {
                copy_hit(hit, &mut best);
            }
        }
    }
    if found {
        copy_hit(&best, hit);
    }
    Ok(u32::from(found))
}

// The selected face's plane and direction tests at Terrain.dll RVA 0x15014.
fn plane_hit(
    stack: &mut X87Stack,
    face: FaceView,
    origin: &[u32; 3],
    mode: u32,
    hit: &mut RayHit<'_>,
) -> bool {
    stack.fld_m32(face.normal[1]);
    stack.fmul_m32(origin[1]);
    stack.fld_m32(face.normal[0]);
    stack.fmul_m32(origin[0]);
    stack.faddp_st1();
    stack.fadd_m32(face.offset);
    stack.fdiv_m32(face.normal[2]);
    stack.fchs();
    stack.fld_st(0);
    hit.set_word(7, stack.fstp_m32());
    stack.fsub_m32(origin[2]);
    hit.set_word(8, stack.fst_m32());
    if mode & 4 != 0 && stack.fcom_m32(0) & 0x0100 != 0 {
        stack.fstp_st0();
        return false;
    }
    if mode & 8 != 0 {
        if stack.fcomp_m32(0) & 0x4100 == 0 {
            return false;
        }
    } else {
        stack.fstp_st0();
    }
    true
}

fn accept_face<H: LandscapeRayHost>(
    host: &mut H,
    stack: &mut X87Stack,
    face: H::Face,
    ordinal: u32,
    origin: &[u32; 3],
    hit: &mut RayHit<'_>,
) -> Result<(), LandscapeRayError<H::Error>> {
    hit.set_word(5, origin[0]);
    hit.set_word(6, origin[1]);
    let id = host.face_id(face, stack).map_err(LandscapeRayError::Host)?;
    hit.set_word(0, id);
    hit.set_word(1, u32::MAX);
    hit.set_word(2, ordinal);
    hit.set_word(3, 0);
    hit.set_word(4, ordinal);
    let distance = hit.word(8).unwrap();
    stack.fld_m32(distance);
    stack.fld_st(0);
    stack.fmul_st0_st1();
    hit.set_word(8, stack.fstp_m32());
    stack.fstp_st0();
    Ok(())
}

/// Terrain.dll RVA 0x14b20. The static list precedes the dynamic list.
#[allow(clippy::too_many_arguments)]
pub fn landscape_ray_14b20<H: LandscapeRayHost>(
    host: &mut H,
    stack: &mut X87Stack,
    errno: &mut u32,
    mode: u32,
    origin: &[u32; 3],
    filter: &[u32; 8],
    hit: &mut RayHit<'_>,
) -> Result<u32, LandscapeRayError<H::Error>> {
    let flags = host.flags();
    if filter[1] & flags != filter[1] || filter[2] & flags != 0 {
        return Ok(0);
    }
    if filter[4] == 0 && filter[5] & 0x600 == 0 {
        return split_ray(host, stack, errno, mode, origin, filter, hit);
    }
    let grid = host.grid();
    let x = grid_index(stack, errno, origin[0], grid.origin[0], grid.inverse[0]);
    let y = grid_index(stack, errno, origin[1], grid.origin[1], grid.inverse[1]);
    if x < 0 || y < 0 || x >= grid.counts[0] as i32 || y >= grid.counts[1] as i32 {
        return Ok(0);
    }
    let cell = (x as u32)
        .wrapping_mul(grid.counts[1])
        .wrapping_add(y as u32);
    let required = expand_filter(filter[6], filter[4]);
    let excluded = expand_filter(filter[7], filter[5]);
    let axis = mode & !0xc;
    let check = |host: &mut H,
                 stack: &mut X87Stack,
                 face: H::Face|
     -> Result<Option<FaceView>, LandscapeRayError<H::Error>> {
        let view = host.face_view(face).map_err(LandscapeRayError::Host)?;
        if view.flags & required != required || view.flags & excluded != 0 {
            return Ok(None);
        }
        let Some(&normal) = view.normal.get(axis as usize) else {
            return Err(LandscapeRayError::InvalidAxis { rva: 0x14e8b, axis });
        };
        stack.fld_m32(normal);
        if stack.fcomp_m32(0) & 0x4000 != 0 {
            return Ok(None);
        }
        let x = ((axis + 1) % 3) as usize;
        let y = ((axis + 2) % 3) as usize;
        if !inside_face(stack, view.vertices, origin, x, y) {
            return Ok(None);
        }
        if axis != 2 {
            host.axis_error(axis, stack)
                .map_err(LandscapeRayError::Host)?;
            return Ok(None);
        }
        Ok(Some(view))
    };
    if let Some(cell_handle) = host.static_cell(cell).map_err(LandscapeRayError::Host)? {
        let (first, count) = host
            .static_bounds(cell_handle)
            .map_err(LandscapeRayError::Host)?;
        let mut index = u32::from(first);
        let mut end = index + u32::from(count);
        while index & 0xffff < end {
            let ordinal = index & 0xffff;
            if let Some(face) = host
                .face_lookup(ordinal, 0x13, stack)
                .map_err(LandscapeRayError::Host)?
            {
                if let Some(view) = check(host, stack, face)? {
                    if plane_hit(stack, view, origin, mode, hit) {
                        accept_face(host, stack, face, ordinal, origin, hit)?;
                        return Ok(1);
                    }
                    break;
                }
            }
            index = index.wrapping_add(1);
            let (first, count) = host
                .static_bounds(cell_handle)
                .map_err(LandscapeRayError::Host)?;
            end = u32::from(first) + u32::from(count);
        }
    }
    let mut index = 0u32;
    let mut count = host.dynamic_count(cell).map_err(LandscapeRayError::Host)?;
    while (index as i32) < count {
        let ordinal = host
            .dynamic_ordinal(cell, index)
            .map_err(LandscapeRayError::Host)?;
        if let Some(face) = host
            .face_lookup(ordinal, 3, stack)
            .map_err(LandscapeRayError::Host)?
        {
            if let Some(view) = check(host, stack, face)? {
                if !plane_hit(stack, view, origin, mode, hit) {
                    return Ok(0);
                }
                accept_face(host, stack, face, ordinal, origin, hit)?;
                return Ok(1);
            }
        }
        index = index.wrapping_add(1);
        count = host.dynamic_count(cell).map_err(LandscapeRayError::Host)?;
    }
    Ok(0)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod height_tests;
