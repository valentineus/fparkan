//! The shared Terrain.dll CShade frame globals.

/// The contiguous DWORDs at Terrain.dll +0x71f90..+0x71fb0.
/// The count at +0x71f98 is shared by every CShade.
#[repr(C)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShadeGlobals {
    pub word_71f90: u32,
    pub word_71f94: u32,
    pub mesh_render_count_71f98: u32,
    pub word_71f9c: u32,
    pub word_71fa0: u32,
    pub word_71fa4: u32,
    pub word_71fa8: u32,
    pub word_71fac: u32,
    pub word_71fb0: u32,
}

fn clear_words(globals: &mut ShadeGlobals) {
    globals.word_71f90 = 0;
    globals.word_71f94 = 0;
    globals.mesh_render_count_71f98 = 0;
    globals.word_71f9c = 0;
    globals.word_71fa0 = 0;
    globals.word_71fa4 = 0;
    globals.word_71fac = 0;
    globals.word_71fb0 = 0;
    globals.word_71fa8 = 0;
}

/// Terrain.dll RVA 0x28220. Clear the nine shared words, returning EAX zero.
pub fn reset_28220(globals: &mut ShadeGlobals) -> u32 {
    clear_words(globals);
    0
}

/// Terrain.dll RVA 0x276d0. Clear the globals, then register the +0x27710
/// exit callback through the CRT. The registration's raw EAX is returned.
pub fn initialize_276d0(
    globals: &mut ShadeGlobals,
    image: u32,
    atexit: impl FnOnce(&mut ShadeGlobals, u32) -> u32,
) -> u32 {
    clear_words(globals);
    atexit(globals, image.wrapping_add(0x27710))
}

/// Terrain.dll RVA 0x27710 is a single RET and preserves EAX.
pub fn exit_27710(eax: u32) -> u32 {
    eax
}

#[cfg(test)]
mod tests;
