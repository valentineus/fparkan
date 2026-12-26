//! Control.dll surface support query.

use crate::X87Stack;

/// The nine-word world reply. The last four words begin uninitialized.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SupportReply {
    pub key: [u32; 5],
    pub hit: [Option<u32>; 3],
    pub distance: Option<u32>,
}

/// Calls made by Control.dll RVA 0x195a0. `published` exposes the current
/// caller output to callbacks that observe it through their shared owner.
pub trait SupportHost {
    type Error;

    fn query(
        &mut self,
        stack: &mut X87Stack,
        selector: u32,
        point: &[u32; 3],
        zero: u32,
        request: &mut [u32; 8],
        reply: &mut SupportReply,
        published: &[u32; 5],
    ) -> Result<u32, Self::Error>;

    fn scene_extent(
        &mut self,
        stack: &mut X87Stack,
        mode: u32,
        extent: &mut [u32; 4],
        published: &[u32; 5],
    ) -> Result<u32, Self::Error>;
}

/// An unavailable host call or a successful first query without a written Z.
#[derive(Debug, PartialEq, Eq)]
pub enum SupportError<E> {
    Host(E),
    MissingHitZ,
}

/// Control.dll RVA 0x195a0. The first reply is published before the scene
/// callback. A failed second query leaves that publication in place.
pub fn surface_support_195a0<H: SupportHost>(
    stack: &mut X87Stack,
    host: &mut H,
    point: &[u32; 3],
    published: &mut [u32; 5],
) -> Result<(), SupportError<H::Error>> {
    let mut request = [0x0a, 0, 2, 0, 0, 0x208, 0, 8];
    let mut reply = SupportReply {
        key: [0, 0xffff_fffe, u32::MAX, u32::MAX, u32::MAX],
        hit: [None; 3],
        distance: None,
    };
    let first = host
        .query(stack, 6, point, 0, &mut request, &mut reply, published)
        .map_err(SupportError::Host)?;
    if first != 0 {
        *published = reply.key;
        let mut extent = [0; 4];
        host.scene_extent(stack, 2, &mut extent, published)
            .map_err(SupportError::Host)?;
        let hit_z = reply.hit[2].ok_or(SupportError::MissingHitZ)?;
        stack.fld_m32(hit_z);
        stack.fsub_m32(point[2]);
        if stack.fcomp_m32(extent[3]) & 0x0100 != 0 {
            return Ok(());
        }
    }
    let second = host
        .query(stack, 10, point, 0, &mut request, &mut reply, published)
        .map_err(SupportError::Host)?;
    if second != 0 {
        *published = reply.key;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
