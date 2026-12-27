use crate::ffi::terrain_buffers::shade::get_shade_27720;

use super::{Dx7, Ngi};

// Terrain.dll RVA 0xe8a0 @0xfdc0..0xfde9, publish the shared CShade.
pub(super) fn publish_fdc6(ngi: &mut Ngi, dx7: &mut Dx7, base: u32) {
    ngi.heap.set_word(base.wrapping_add(0x7c90), 0, 0xfdc0);
    // World3D acquires CShade before loading the landscape. The cold
    // constructor requires the external material callbacks of that owner.
    assert_ne!(
        ngi.terrain_buffers.shade_flag_72048, 0,
        "Terrain.dll RVA 0xfdc6 -> 0x27720: cold CShade construction needs the World3D owner"
    );
    let shade = get_shade_27720(
        &mut (&mut *ngi, &mut *dx7),
        |(ngi, dx7)| (&mut **ngi, &mut **dx7),
        |_, _, _| Err("Terrain.dll RVA 0x27720: missing CShade owner".into()),
    )
    .expect("Terrain.dll RVA 0xfdc6: GetShade failed");
    ngi.heap.set_word(base.wrapping_add(0x7c18), shade, 0xfdd2);
    ngi.heap.set_word(base.wrapping_add(0x7c20), 0, 0xfdd9);
    ngi.heap.set_word(base.wrapping_add(0x7c24), 0x10, 0xfddf);
    ngi.heap.set_word(base.wrapping_add(0x7c94), 2, 0xfde9);
}

#[cfg(test)]
mod tests;
