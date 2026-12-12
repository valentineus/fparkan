use crate::TfntGlyph;

/// Native Ngi32.dll font layout. Pointer fields hold 32-bit native values.
#[repr(C)]
pub struct Font {
    pub vtable: u32,
    pub texture: u32,
    pub colors: [u32; 6],
    pub secondary: [u32; 6],
    pub glyphs: [TfntGlyph; 256],
    pub fixed_width_floor: i32,
    pub vertical_extent: i32,
    pub spacing: i32,
    pub renderer: u32,
    pub span: u32,
    pub mode: u32,
    pub depth: [u32; 4],
}

// Ngi32.dll RVA 0x36e50.
const MODE_1_GLYPHS: [i16; 256] = {
    let mut glyphs = [0; 256];
    let mut index = 0;
    while index < glyphs.len() {
        glyphs[index] = index as i16;
        index += 1;
    }
    glyphs[0xa8] = 0xf0;
    glyphs[0xb8] = 0xf1;
    index = 0xc0;
    while index < 0xf0 {
        glyphs[index] -= 0x40;
        index += 1;
    }
    while index < glyphs.len() {
        glyphs[index] -= 0x10;
        index += 1;
    }
    glyphs
};

impl Font {
    // Ngi32.dll RVA 0x10d60.
    pub fn query<'a>(&'a self, id: u32, out: &mut Option<&'a Self>) -> u32 {
        if id == 0x104 || id == 0 {
            *out = Some(self);
            1
        } else {
            0
        }
    }

    // Ngi32.dll RVA 0x10cc0.
    pub fn set_colors(&mut self, first: Option<&[u32; 6]>, second: Option<&[u32; 6]>) -> &mut Self {
        if let Some(first) = first {
            for (output, &word) in self.colors.iter_mut().zip(first) {
                *output = word | 0xff00_0000;
            }
        }
        if let Some(second) = second {
            self.secondary = *second;
        }
        self
    }

    // Ngi32.dll RVA 0x10d50.
    pub fn height(&self) -> i32 {
        self.vertical_extent
    }

    // Ngi32.dll RVA 0x10dd0.
    pub fn width_floor(&self) -> i32 {
        self.fixed_width_floor
    }

    // Ngi32.dll RVA 0x10db0.
    pub fn set_spacing(&mut self, spacing: i32) -> &mut Self {
        self.spacing = spacing;
        self
    }

    // Ngi32.dll RVA 0x11380.
    pub fn set_mode(&mut self, mode: u32) -> &mut Self {
        self.mode = mode;
        self
    }

    // Ngi32.dll RVA 0x10de0.
    /// Measures `count` bytes. A positive count must fit inside `text`.
    /// A zero count scans for a NUL and treats the slice end as a terminator.
    pub fn measure(&self, text: &[u8], count: i32) -> i32 {
        let count = if count == 0 {
            text.iter()
                .position(|&byte| byte == 0)
                .unwrap_or(text.len()) as i32
        } else {
            count
        };
        let mut extent = self.spacing.wrapping_mul(count);
        if count > 0 {
            for &byte in &text[..count as usize] {
                extent = extent.wrapping_add(self.glyphs[self.glyph_index(byte)].advance);
            }
        }
        extent
    }

    pub(crate) fn glyph_index(&self, byte: u8) -> usize {
        let index = usize::from(byte);
        if self.mode == 1 {
            MODE_1_GLYPHS[index] as usize
        } else {
            index
        }
    }
}
