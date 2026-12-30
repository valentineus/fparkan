use super::{scaled_width, token, wrap, BitmapFont, Token};
use crate::{ngi32::Font, TfntGlyph};
use fparkan_texm::RgbaImage;

fn unit_font() -> BitmapFont {
    let glyphs = [TfntGlyph {
        advance: 1,
        ..TfntGlyph::default()
    }; 256];
    BitmapFont {
        atlas: RgbaImage {
            width: 0,
            height: 0,
            rgba8: Vec::new(),
        },
        glyphs: vec![super::super::Glyph::default(); 256].into_boxed_slice(),
        glyph_height: 1,
        line_height: 2,
        font: Box::new(Font {
            vtable: 0,
            texture: 0,
            colors: [0; 6],
            secondary: [0; 6],
            glyphs,
            fixed_width_floor: 0,
            vertical_extent: 0,
            spacing: 0,
            renderer: 0,
            span: 0,
            mode: 1,
            depth: [0; 4],
        }),
    }
}

#[test]
fn token_boundaries_follow_iron3d_92d20() {
    for (input, expected, consumed) in [
        (&b"\nabc"[..], &b""[..], 1),
        (&b"abc\nxyz tail"[..], &b"abc\nxyz"[..], 7),
        (&b"<<a b>>tail"[..], &b"a b"[..], 7),
        (&b"<<unfinished"[..], &b"unfinished"[..], 12),
        (&b"abc<<br>>"[..], &b"abc"[..], 3),
        (&b"   abc"[..], &b"   "[..], 3),
        (&b"<"[..], &b"<"[..], 1),
    ] {
        let (actual, length) = token(input);
        let bytes = match actual {
            Token::Newline => &b""[..],
            Token::Spaces(bytes) | Token::Text(bytes) => bytes,
        };
        assert_eq!((bytes, length), (expected, consumed));
    }
}

#[test]
fn pager_rows_preserve_space_and_retry_whole_tokens() {
    let font = unit_font();
    for (text, width, rows) in [
        ("", 4, vec![]),
        ("abc def", 4, vec!["abc ", "def"]),
        ("ab  cd", 4, vec!["ab  ", "cd"]),
        ("   ab   ", 4, vec!["ab", ""]),
        ("\n\n", 4, vec!["", ""]),
        ("ab \ncd", 4, vec!["ab ", "cd"]),
        ("ab\ncd", 5, vec!["ab\ncd"]),
        ("ab<<br>>cd", 4, vec!["abbr", "cd"]),
        ("<<>>", 4, vec![""]),
        ("<<unfinished", 20, vec!["unfinished"]),
        ("a\0b", 3, vec!["a\0b"]),
    ] {
        assert_eq!(
            wrap(&font, text, i32::from(width)).unwrap(),
            rows,
            "{text:?}"
        );
    }
}

#[test]
fn pager_uses_cp1251_glyph_mode_spacing_and_signed_measurement() {
    let mut font = unit_font();
    font.font.glyphs[0x80].advance = 2;
    font.font.glyphs[0xef].advance = 3;
    font.font.glyphs[0xc0].advance = 9;
    font.font.glyphs[0xff].advance = 7;
    assert_eq!(wrap(&font, "А я", 3).unwrap(), ["А ", "я"]);
    font.set_mode(0);
    assert!(wrap(&font, "А я", 3).is_err());
    font.set_mode(1);
    font.font.spacing = 1;
    assert_eq!(wrap(&font, "А я", 5).unwrap(), ["А ", "я"]);
}

#[test]
fn pager_rejects_unmappable_or_nonadvancing_input() {
    let font = unit_font();
    assert!(wrap(&font, "🙂", 20).is_err());
    assert!(wrap(&font, "abcde", 4).is_err());
    assert!(wrap(&font, "a abcde", 4).is_err());
    assert_eq!(wrap(&font, "abcd", 4).unwrap(), ["abcd"]);
}

#[test]
#[ignore = "requires licensed GOG font corpus"]
fn pager_wraps_original_game_font_metrics() {
    use crate::decode_tfnt;
    use fparkan_nres::{decode, ReadProfile};
    use std::sync::Arc;

    let root = std::env::var_os("FPARKAN_CORPUS_PART1_ROOT").expect("licensed corpus");
    let bytes = std::fs::read(std::path::Path::new(&root).join("ui/font.lib")).unwrap();
    let archive = decode(Arc::from(bytes), ReadProfile::Strict).unwrap();
    let id = archive.find("gf_800.tft").unwrap();
    let document = decode_tfnt(Arc::from(archive.payload(id).unwrap())).unwrap();
    let mut font = BitmapFont::prepare(&document).unwrap();
    font.set_mode(0);
    let width = font.line_metrics("База ").unwrap()[0];
    assert_eq!(
        wrap(&font, "  База База \n<<br>>", i32::from(width)).unwrap(),
        ["База ", "База ", "br"]
    );
}

#[test]
fn native_logical_widths_and_early_return_match_saved_pager_vectors() {
    let mut font = unit_font();
    font.font.glyphs[b'a' as usize].advance = 3;
    font.font.glyphs[b' ' as usize].advance = 2;
    assert_eq!(scaled_width(172, 1.25), 211);
    assert_eq!(scaled_width(256, 1.25), 314);
    assert_eq!(scaled_width(628, 1.25), 769);
    let words = "a ".repeat(43);
    assert_eq!(
        font.wrap_pager_lines_at_scale(&words, 172, 1.25)
            .unwrap()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        font.wrap_pager_lines_at_scale(&words, 256, 1.25)
            .unwrap()
            .unwrap()
            .len(),
        1
    );
    let journal = "a ".repeat(153);
    assert_eq!(
        font.wrap_pager_lines_at_scale(&journal, 628, 1.25)
            .unwrap()
            .unwrap(),
        [journal]
    );
    assert_eq!(font.wrap_pager_lines_at_scale("a", 8, 1.25).unwrap(), None);
    assert_eq!(font.wrap_pager_lines_at_scale("", 172, 1.25).unwrap(), None);
    assert!(font
        .wrap_pager_lines_at_scale(&"a".repeat(71), 172, 1.25)
        .is_err());
    assert_eq!(
        font.wrap_pager_lines_at_scale(&"a".repeat(71), 256, 1.25)
            .unwrap()
            .unwrap()
            .len(),
        1
    );
}
