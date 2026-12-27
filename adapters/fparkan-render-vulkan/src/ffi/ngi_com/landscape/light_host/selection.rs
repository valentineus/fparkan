//! The CShade selection call within Terrain.dll's landscape frame.

use fparkan_terrain::{
    light::LightError,
    shade_lights::selection::{select_2abb0, SelectionHost},
};

use super::{shade_table, word, Bound, Dx7, Ngi};

impl SelectionHost for Bound<'_> {}

/// Terrain.dll +0x113e1..+0x11426. The +0x16620 thunk adjusts the
/// landscape's secondary interface to primary base +0x138. The enclosing
/// +0x11340 owns the initialization guard and the remaining frame work.
/// `argument` is its first stack word after the receiver, unused by +0x2abb0.
#[allow(dead_code)]
pub(in crate::ffi::ngi_com::landscape) fn select_113e1(
    ngi: &mut Ngi,
    dx7: &mut Dx7,
    receiver: u32,
    argument: u32,
) -> Result<u32, LightError> {
    let shade = word(&ngi.heap, receiver.wrapping_add(0x7ae0), 0x113e1)?;
    shade_table(&ngi.heap, shade, 0x11421, 0x58)?;
    // NEG/SBB masks the adjusted receiver when receiver - 0x138 is zero.
    let focus = if receiver == 0x138 { 0 } else { receiver };
    let outputs = [0x7b04, 0x7b08, 0x7b0c].map(|offset| receiver.wrapping_add(offset));
    let count = select_2abb0(
        &mut Bound { dx7 },
        &mut ngi.heap,
        shade,
        focus,
        argument,
        0,
        outputs,
    )?;
    ngi.heap
        .try_store_u32(receiver.wrapping_add(0x7b00), count)
        .map_err(|address| LightError::Write {
            rva: 0x11426,
            address,
        })?;
    Ok(count)
}

#[cfg(test)]
mod frame_prepare_tests;
#[cfg(test)]
mod tests;
