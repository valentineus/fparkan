use crate::{ngi32::Font, TfntDocument};
use encoding_rs::WINDOWS_1251;
use fparkan_texm::{decode_mip_rgba8, RgbaImage};

mod pager;

/// The original bitmap and metrics for the native variable-width text path.
pub struct BitmapFont {
    atlas: RgbaImage,
    glyphs: Box<[Glyph]>,
    glyph_height: usize,
    line_height: usize,
    font: Box<Font>,
}

#[derive(Clone, Copy, Default)]
struct Glyph {
    left: usize,
    top: usize,
    source_width: usize,
    source_height: usize,
    width: usize,
}

impl BitmapFont {
    // Scalar fields initialized by Ngi32.dll RVA 0x10c10.
    /// Prepares source rectangles from the Tfnt UV pairs and common height.
    pub fn prepare(font: &TfntDocument) -> Result<Self, String> {
        let atlas = decode_mip_rgba8(&font.texm, 0).map_err(|error| error.to_string())?;
        let native = Box::new(Font {
            vtable: 0,
            texture: 0,
            colors: [0xff80_8080; 6],
            secondary: [0; 6],
            glyphs: font.glyphs,
            fixed_width_floor: font.header.fixed_width_floor,
            vertical_extent: font.header.vertical_extent,
            spacing: font.header.character_spacing,
            renderer: 0,
            span: font.header.word_0c_bits,
            mode: 1,
            depth: [1.0_f32.to_bits(), 100.0_f32.to_bits(), 0, 1.0_f32.to_bits()],
        });
        let glyph_height = usize::try_from(native.height())
            .ok()
            .filter(|&height| height < atlas.height as usize)
            .ok_or("invalid Tfnt height")?
            + 1;
        usize::try_from(native.spacing)
            .ok()
            .filter(|&spacing| spacing < atlas.width as usize)
            .ok_or("invalid Tfnt spacing")?;
        let v_span = f32::from_bits(native.span);
        // Several HUD widgets keep multiple prepared fonts on the window thread.
        let mut glyphs = vec![Glyph::default(); native.glyphs.len()].into_boxed_slice();
        for (glyph, record) in glyphs.iter_mut().zip(&native.glyphs) {
            let top_v = f32::from_bits(record.word2);
            let left = texel(f32::from_bits(record.word0), atlas.width)?;
            let right = texel(f32::from_bits(record.word1), atlas.width)?;
            let top = texel(top_v, atlas.height)?;
            let bottom = texel(top_v + v_span, atlas.height)?;
            let width = usize::try_from(record.advance)
                .ok()
                .filter(|&advance| advance < atlas.width as usize)
                .ok_or("invalid Tfnt glyph advance")?
                + 1;
            *glyph = Glyph {
                left,
                top,
                source_width: right.checked_sub(left).ok_or("reversed Tfnt U interval")?,
                source_height: bottom.checked_sub(top).ok_or("reversed Tfnt V interval")?,
                width,
            };
        }
        Ok(Self {
            atlas,
            glyphs,
            glyph_height,
            line_height: glyph_height + 1,
            font: native,
        })
    }

    /// Sets the native glyph index mode for measurement and drawing.
    pub fn set_mode(&mut self, mode: u32) {
        self.font.set_mode(mode);
    }

    /// Draw a CP1251 caption using the atlas, preserving explicit line breaks.
    /// Returns the occupied height and a fixed-size RGBA image.
    pub fn caption(&self, text: &str, width: u16, height: u16) -> Result<(u32, Vec<u8>), String> {
        const PADDING: usize = 12;
        let (width, height) = (usize::from(width), usize::from(height));
        if width <= 2 * PADDING || height < 2 * PADDING + self.glyph_height {
            return Err("caption image is too small".into());
        }
        let (bytes, _, unmappable) = WINDOWS_1251.encode(text);
        if unmappable {
            return Err("mission caption contains characters outside CP1251".into());
        }
        let limit = width - PADDING;
        let bottom = height - PADDING;
        let bytes_len = width
            .checked_mul(height)
            .and_then(|area| area.checked_mul(4))
            .filter(|&len| len <= isize::MAX as usize)
            .ok_or("caption image is too large")?;
        let mut pixels = vec![0; bytes_len];
        for pixel in pixels.chunks_exact_mut(4) {
            pixel[3] = 192;
        }
        let mut y = PADDING;
        let mut occupied = PADDING + self.glyph_height;
        'paragraphs: for paragraph in bytes.split(|&byte| byte == b'\n') {
            let mut x = PADDING;
            for word in paragraph
                .split(u8::is_ascii_whitespace)
                .filter(|word| !word.is_empty())
            {
                let advance = self.measure(word)?;
                if x != PADDING {
                    if x + self.advance(b' ') + advance > limit {
                        x = PADDING;
                        y += self.line_height;
                    } else {
                        x += self.advance(b' ');
                    }
                }
                for &byte in word {
                    let glyph = self.glyphs[self.font.glyph_index(byte)];
                    if x + glyph.width > limit && x != PADDING {
                        x = PADDING;
                        y += self.line_height;
                    }
                    if y + self.glyph_height > bottom {
                        break 'paragraphs;
                    }
                    self.draw_glyph(glyph, &mut pixels, width, [x, y], limit - x);
                    x = (x + self.advance(byte)).min(limit);
                    occupied = y + self.glyph_height;
                }
            }
            y += self.line_height;
        }
        Ok(((occupied + PADDING) as u32, pixels))
    }

    /// Renders a single line centered in a transparent RGBA image.
    pub fn centered_line(&self, text: &str, width: u16, height: u16) -> Result<RgbaImage, String> {
        let (bytes, _, unmappable) = WINDOWS_1251.encode(text);
        if unmappable {
            return Err("game text contains characters outside CP1251".into());
        }
        self.centered_line_bytes(&bytes, width, height)
    }

    /// Text extent in native atlas pixels, including character spacing.
    pub fn line_metrics(&self, text: &str) -> Result<[u16; 2], String> {
        let (bytes, _, unmappable) = WINDOWS_1251.encode(text);
        if unmappable {
            return Err("game text contains characters outside CP1251".into());
        }
        self.line_metrics_bytes(&bytes)
    }

    /// Measures an original CP1251 string in atlas pixels.
    pub fn line_metrics_bytes(&self, bytes: &[u8]) -> Result<[u16; 2], String> {
        let width = self.measure(bytes)?;
        let width = u16::try_from(width).map_err(|_| "game text is too wide")?;
        let height = u16::try_from(self.glyph_height).map_err(|_| "game font is too tall")?;
        Ok([width, height])
    }

    /// Wraps pager tokens by their atlas advances. A newline starts a row
    /// when it opens a token, while spaces inside a row retain their width.
    pub fn wrap_pager_lines(&self, mut text: &str, max_width: u16) -> Result<Vec<String>, String> {
        let mut lines = Vec::new();
        let mut line = String::new();
        let mut width = 0;
        while !text.is_empty() {
            if let Some(after) = text.strip_prefix('\n') {
                lines.push(std::mem::take(&mut line));
                text = after;
                width = 0;
                continue;
            }
            let is_space = text.starts_with(' ');
            let end = if is_space {
                text.len() - text.trim_start_matches(' ').len()
            } else {
                text.find(' ').unwrap_or(text.len())
            };
            let token = &text[..end];
            text = &text[end..];
            let advance = usize::from(self.line_metrics(token)?[0]);
            if !line.is_empty() && width + advance > usize::from(max_width) {
                lines.push(std::mem::take(&mut line));
                width = 0;
            }
            if !is_space || !line.is_empty() {
                line.push_str(token);
                width += advance;
            }
        }
        if !line.is_empty() {
            lines.push(line);
        }
        Ok(lines)
    }

    // iron3d.dll RVA 0x933b0, with token reader at RVA 0x92d20.
    /// Wraps at the native logical width and display scale. Returns None when
    /// the native function returns -1 without changing its output.
    pub fn wrap_pager_lines_at_scale(
        &self,
        text: &str,
        logical_width: i32,
        display_scale: f32,
    ) -> Result<Option<Vec<String>>, String> {
        pager::wrap_at_scale(self, text, logical_width, display_scale)
    }

    // Bitmap adapter for part of Ngi32.dll RVA 0x10e40.
    /// Composes a single line from a game resource's original CP1251 bytes.
    pub fn centered_line_bytes(
        &self,
        bytes: &[u8],
        width: u16,
        height: u16,
    ) -> Result<RgbaImage, String> {
        let (width, height) = (usize::from(width), usize::from(height));
        if height < self.glyph_height || width == 0 {
            return Err("game text rectangle is too small".into());
        }
        let len = width
            .checked_mul(height)
            .and_then(|area| area.checked_mul(4))
            .filter(|&len| len <= isize::MAX as usize)
            .ok_or("game text rectangle is too large")?;
        let mut pixels = vec![0; len];
        let advance = self.measure(bytes)?;
        let mut x = width.saturating_sub(advance) / 2;
        let y = (height - self.glyph_height) / 2;
        for &byte in bytes.iter() {
            self.draw_glyph(
                self.glyphs[self.font.glyph_index(byte)],
                &mut pixels,
                width,
                [x, y],
                width - x,
            );
            x = (x + self.advance(byte)).min(width);
        }
        Ok(RgbaImage {
            width: width as u32,
            height: height as u32,
            rgba8: pixels,
        })
    }

    fn measure(&self, bytes: &[u8]) -> Result<usize, String> {
        let count = i32::try_from(bytes.len()).map_err(|_| "game text is too wide")?;
        usize::try_from(self.font.measure(bytes, count)).map_err(|_| "game text is too wide".into())
    }

    fn advance(&self, byte: u8) -> usize {
        self.font.measure(&[byte], 1) as usize
    }

    fn draw_glyph(
        &self,
        glyph: Glyph,
        pixels: &mut [u8],
        stride: usize,
        [x, y]: [usize; 2],
        available: usize,
    ) {
        if glyph.source_width == 0 || glyph.source_height == 0 {
            return;
        }
        let atlas_width = self.atlas.width as usize;
        for row in 0..self.glyph_height {
            let source_y = glyph.top + row * glyph.source_height / self.glyph_height;
            for col in 0..glyph.width.min(available) {
                let source_x = glyph.left + col * glyph.source_width / glyph.width;
                let source = (source_y * atlas_width + source_x) * 4;
                let dest = ((y + row) * stride + x + col) * 4;
                let rgb = &self.atlas.rgba8[source..source + 3];
                for (output, &component) in pixels[dest..dest + 3].iter_mut().zip(rgb) {
                    *output = (*output).max(component);
                }
                pixels[dest + 3] = pixels[dest + 3].max(*rgb.iter().max().unwrap());
            }
        }
    }
}

fn texel(coordinate: f32, extent: u32) -> Result<usize, String> {
    if !(0.0..=1.0).contains(&coordinate) {
        return Err("Tfnt coordinate is outside the texture atlas".into());
    }
    Ok((coordinate * extent as f32).round() as usize)
}
