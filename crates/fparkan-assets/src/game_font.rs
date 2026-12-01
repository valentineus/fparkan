//! Original game text font used by the mission pager.

use crate::ui_configuration::{field, number, object, read};
use fparkan_font::decode_tfnt;
pub use fparkan_font::BitmapFont;
use fparkan_nres::{decode, EntryId, ReadProfile};
use fparkan_vfs::Vfs;
use std::sync::Arc;

/// Load the `GAME_FONT` for the 800×600 pager profile witnessed in the original.
pub fn load_game_font(vfs: &dyn Vfs) -> Result<BitmapFont, String> {
    let bytes = read(vfs, "ui/game_resources.cfg")?;
    let cfg = String::from_utf8_lossy(&bytes);
    let aliases = object(&cfg, "font_substitutes2").ok_or("missing 800×600 font profile")?;
    if [
        number(&aliases, "DIMENSION_X")?,
        number(&aliases, "DIMENSION_Y")?,
    ] != [800, 600]
    {
        return Err("unexpected dimensions for the 800×600 font profile".into());
    }
    let key = field(&aliases, "GAME_FONT")?.to_ascii_uppercase();
    let fonts = object(&cfg, "fonts").ok_or("missing font catalog")?;
    let id = EntryId(number(&fonts, &key)?);
    let archive = decode(read(vfs, field(&fonts, "LIBRARY")?)?, ReadProfile::Strict)
        .map_err(|error| error.to_string())?;
    let payload = archive.payload(id).map_err(|error| error.to_string())?;
    let font = decode_tfnt(Arc::from(payload)).map_err(|error| error.to_string())?;
    BitmapFont::prepare(&font)
}

#[cfg(test)]
mod tests {
    use super::load_game_font;
    use fparkan_vfs::DirectoryVfs;

    #[test]
    #[ignore = "requires licensed corpus"]
    fn draws_russian_and_latin_glyphs_from_the_original_game_font() {
        let root = std::env::var_os("FPARKAN_CORPUS_PART1_ROOT").expect("licensed corpus");
        let font = load_game_font(&DirectoryVfs::new(root)).unwrap();
        let (height, latin) = font.caption("A", 96, 80).unwrap();
        let (russian_height, russian) = font.caption("П", 96, 80).unwrap();
        assert_eq!(height, 34);
        assert_eq!(russian_height, height);
        assert_ne!(latin, russian);
        for image in [&latin, &russian] {
            assert!(image.chunks_exact(4).any(|pixel| pixel[0] == 255));
            assert!(image.chunks_exact(4).any(|pixel| pixel[0] == 64));
        }
        let (multiline, _) = font.caption("Курсант\nA", 96, 80).unwrap();
        assert_eq!(multiline, 45);
    }
}
