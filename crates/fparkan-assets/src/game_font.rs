//! Original game text font used by the mission pager.

use crate::ui_configuration::{field, number, object, read};
use fparkan_font::decode_tfnt;
pub use fparkan_font::BitmapFont;
use fparkan_nres::{decode, EntryId, ReadProfile};
use fparkan_vfs::Vfs;
use std::sync::Arc;

/// Load the `GAME_FONT` for the 800×600 pager profile witnessed in the original.
pub fn load_game_font(vfs: &dyn Vfs) -> Result<BitmapFont, String> {
    load_profile(vfs, 2, [800, 600], &["GAME_FONT"]).map(|[font]| font)
}

/// Load the font for composing controls in the original 640×480 layout space.
pub fn load_layout_font(vfs: &dyn Vfs) -> Result<BitmapFont, String> {
    load_profile(vfs, 1, [640, 480], &["GAME_FONT"]).map(|[font]| font)
}

/// Load the menu caption font for the original 800×600 font profile.
pub fn load_menu_font(vfs: &dyn Vfs) -> Result<BitmapFont, String> {
    load_profile_from(vfs, "ui/menu_resources.cfg", 2, [800, 600], &["MENU_FONT"])
        .map(|[font]| font)
}

/// The shipped sizes of the font used for tooltips.
pub const TOOL_FONT_EXTENTS: [[u32; 2]; 3] = [[640, 480], [800, 600], [1024, 768]];

/// Loads the original `TOOL_FONT` for one of the three screen profiles.
pub fn load_tool_font(vfs: &dyn Vfs, profile: usize) -> Result<BitmapFont, String> {
    let extent = *TOOL_FONT_EXTENTS
        .get(profile)
        .ok_or("unknown tool font profile")?;
    load_profile(vfs, (profile + 1) as u8, extent, &["TOOL_FONT"]).map(|[font]| font)
}

/// services.dll RVA 0x92a0, font aliases and resource selection only.
pub(crate) fn load_profile<const N: usize>(
    vfs: &dyn Vfs,
    profile: u8,
    dimensions: [u32; 2],
    names: &[&str; N],
) -> Result<[BitmapFont; N], String> {
    load_profile_from(vfs, "ui/game_resources.cfg", profile, dimensions, names)
}

fn load_profile_from<const N: usize>(
    vfs: &dyn Vfs,
    config: &str,
    profile: u8,
    dimensions: [u32; 2],
    names: &[&str; N],
) -> Result<[BitmapFont; N], String> {
    let bytes = read(vfs, config)?;
    let cfg = String::from_utf8_lossy(&bytes);
    let aliases =
        object(&cfg, &format!("font_substitutes{profile}")).ok_or("missing game font profile")?;
    if [
        number(&aliases, "DIMENSION_X")?,
        number(&aliases, "DIMENSION_Y")?,
    ] != dimensions
    {
        return Err("unexpected dimensions for the game font profile".into());
    }
    let fonts = object(&cfg, "fonts").ok_or("missing font catalog")?;
    let archive = decode(read(vfs, field(&fonts, "LIBRARY")?)?, ReadProfile::Strict)
        .map_err(|error| error.to_string())?;
    let load = |name: &&str| {
        let key = field(&aliases, name)?.to_ascii_uppercase();
        let id = EntryId(number(&fonts, &key)?);
        // services.dll 0x99b3..0x99c8 passes 1 to slot +0x18 before asking for the size.
        let payload = archive
            .payload_with_touch(id, 1)
            .map_err(|error| error.to_string())?;
        let font = decode_tfnt(Arc::from(payload)).map_err(|error| error.to_string())?;
        let mut prepared = BitmapFont::prepare(&font)?;
        // services.dll RVA 0x99e9 calls font slot +0x20 with zero.
        prepared.set_mode(0);
        Ok::<_, String>(prepared)
    };
    let fonts = names.iter().map(load).collect::<Result<Vec<_>, _>>()?;
    fonts.try_into().map_err(|_| "invalid font count".into())
}

#[cfg(test)]
mod tests {
    use super::{load_game_font, load_menu_font};
    use fparkan_path::{normalize_relative, PathPolicy};
    use fparkan_vfs::{DirectoryVfs, MemoryVfs};
    use std::sync::Arc;

    #[test]
    fn menu_and_game_fonts_read_their_own_resource_catalogs() {
        let mut vfs = MemoryVfs::default();
        for (path, library) in [
            ("ui/menu_resources.cfg", "ui/menu-only.lib"),
            ("ui/game_resources.cfg", "ui/game-only.lib"),
        ] {
            let config = format!(
                "object font_substitutes2\nDIMENSION_X = 800\nDIMENSION_Y = 600\nMENU_FONT = \"menu\"\nGAME_FONT = \"game\"\nend\nobject fonts\nLIBRARY = \"{library}\"\nmenu = 5\ngame = 3\nend\n"
            );
            vfs.insert(
                normalize_relative(path.as_bytes(), PathPolicy::StrictLegacy).unwrap(),
                Arc::from(config.into_bytes()),
            );
        }
        let menu_error = load_menu_font(&vfs).err().expect("missing menu archive");
        let game_error = load_game_font(&vfs).err().expect("missing game archive");
        assert!(menu_error.contains("ui/menu-only.lib"), "{menu_error}");
        assert!(game_error.contains("ui/game-only.lib"), "{game_error}");
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn shell_menu_catalog_renders_the_original_800_profile_glyphs() {
        let root = std::env::var_os("FPARKAN_CORPUS_PART1_ROOT").expect("licensed corpus");
        let vfs = DirectoryVfs::new(root);
        let menu = load_menu_font(&vfs).unwrap();
        let archive = fparkan_nres::decode(
            super::read(&vfs, "ui/font.lib").unwrap(),
            fparkan_nres::ReadProfile::Strict,
        )
        .unwrap();
        let payload = archive
            .payload_with_touch(fparkan_nres::EntryId(5), 1)
            .unwrap();
        let tfnt = fparkan_font::decode_tfnt(Arc::from(payload)).unwrap();
        let mut expected = fparkan_font::BitmapFont::prepare(&tfnt).unwrap();
        expected.set_mode(0);
        assert_eq!(
            menu.line_metrics("AП").unwrap(),
            expected.line_metrics("AП").unwrap()
        );
        assert_eq!(
            menu.centered_line("AП", 64, 32).unwrap().rgba8,
            expected.centered_line("AП", 64, 32).unwrap().rgba8,
        );
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn draws_russian_and_latin_glyphs_from_the_original_game_font() {
        let root = std::env::var_os("FPARKAN_CORPUS_PART1_ROOT").expect("licensed corpus");
        let font = load_game_font(&DirectoryVfs::new(root)).unwrap();
        assert_eq!(font.line_metrics("AП").unwrap(), [16, 10]);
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
