//! Terrain.dll's shared frustum at +0x71910..+0x7197c.

/// The pointer, untouched words, matrix and trailing frustum fields share one
/// image. The frame-bounds call passes the address of its first word.
#[repr(C)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FrustumGlobals {
    words: [u32; 27],
}

impl FrustumGlobals {
    /// The complete mapped range, starting at Terrain.dll +0x71910.
    pub fn words(&self) -> &[u32; 27] {
        &self.words
    }

    /// Mutations remain visible to every user of the shared frustum.
    pub fn words_mut(&mut self) -> &mut [u32; 27] {
        &mut self.words
    }
}

/// Terrain.dll RVA 0x11cc0. Initialize the identity and frustum fields, then
/// register +0x11df0 through the CRT. The registration's EAX is returned.
/// `image` is the loaded PE base, which is aligned to 64 KiB.
pub fn initialize_11cc0(
    globals: &mut FrustumGlobals,
    image: u32,
    atexit: impl FnOnce(&mut FrustumGlobals, u32) -> u32,
) -> u32 {
    assert_eq!(image & 0xffff, 0, "Terrain.dll PE image base");
    globals.words[0] = image.wrapping_add(0x71920) & !15;
    for offset in [0x50, 0x58, 0x5c, 0x54, 0x64, 0x60] {
        globals.words[offset / 4] = 0x3f80_0000;
    }
    globals.words[0x68 / 4] = 0x0001_0000;

    let mut matrix = [0; 16];
    for i in [0, 5, 10, 15] {
        matrix[i] = 0x3f80_0000;
    }
    globals.words[4..20].copy_from_slice(&matrix);
    atexit(globals, image.wrapping_add(0x11df0))
}

/// Terrain.dll RVA 0x11df0 is a single RET and preserves EAX.
pub fn exit_11df0(eax: u32) -> u32 {
    eax
}

#[cfg(test)]
mod tests;
