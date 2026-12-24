//! Settings shared with the installed game's `Iron_3D.ini` profile.

use fparkan_path::{normalize_relative, PathPolicy};
use fparkan_vfs::{Vfs, VfsError};
use fparkan_x87::{iron3d::volume::volume_percent_5bf59, X87Stack};
use std::sync::Arc;

/// The original game's profile. A missing INI supplies no overrides.
#[derive(Default)]
pub struct GameSettings(Arc<[u8]>);

impl GameSettings {
    /// Reads the installed profile through the same VFS as the game data.
    pub fn load(vfs: &dyn Vfs) -> Result<Self, VfsError> {
        let path = normalize_relative(b"Iron_3D.ini", PathPolicy::StrictLegacy)
            .map_err(|_| VfsError::Path)?;
        match vfs.read(&path) {
            Ok(bytes) => Ok(Self(bytes)),
            Err(VfsError::NotFound(_)) => Ok(Self::default()),
            Err(error) => Err(error),
        }
    }

    /// The value of `key` in the case-insensitive `[CS]` section as
    /// GetPrivateProfileStringA returns it: without the blanks around it and
    /// without one pair of enclosing quotation marks. `None` when the key is
    /// missing.
    fn cs_value(&self, key: &str) -> Option<Vec<u8>> {
        let mut controls = false;
        for line in self.0.split(|&byte| byte == b'\n').map(<[u8]>::trim_ascii) {
            if let Some(section) = line.strip_prefix(b"[") {
                controls = section
                    .iter()
                    .position(|&byte| byte == b']')
                    .is_some_and(|end| section[..end].eq_ignore_ascii_case(b"CS"));
                continue;
            }
            if controls {
                if let Some(equals) = line.iter().position(|&byte| byte == b'=') {
                    if line[..equals]
                        .trim_ascii()
                        .eq_ignore_ascii_case(key.as_bytes())
                    {
                        let value = line[equals + 1..].trim_ascii();
                        let value = match value {
                            [quote @ (b'"' | b'\''), inner @ .., last] if last == quote => inner,
                            value => value,
                        };
                        return Some(value.to_vec());
                    }
                }
            }
        }
        None
    }

    /// The original's read of a `[CS]` integer: GetPrivateProfileStringA
    /// with the default "error" and buffer size 0x80, then atol (services.dll
    /// 0x4100 @0x4197..0x41aa, iron3d.dll 0x5400 @0x5497..0x54aa).
    /// A missing key or a value without leading digits gives 0.
    pub fn cs_atol(&self, key: &str) -> i32 {
        let value = self.cs_value(key);
        let value = value.as_deref().unwrap_or(b"error");
        atol(&value[..value.len().min(127)])
    }

    /// iron3d.dll RVA 0x5bbc0 @0x5bdbd, 0x5be54, 0x5bf13 and 0x5bfeb.
    /// The profile read uses a 0x80-byte buffer and the sentinel "__default__".
    pub fn cs_volume_present(&self, key: &str) -> bool {
        let Some(value) = self.cs_value(key) else {
            return false;
        };
        let value = &value[..value.len().min(127)];
        value.split(|&byte| byte == 0).next() != Some(b"__default__")
    }

    /// Reads an integer from the case-insensitive `[CS]` section: the whole
    /// value must be a decimal number, a missing key is `None`. The reads
    /// that use the original's atol go through [`GameSettings::cs_atol`].
    pub fn integer(&self, key: &str) -> Option<i32> {
        let value = self.cs_value(key)?;
        std::str::from_utf8(&value).ok()?.parse().ok()
    }

    /// The display the original's services.dll 0x1340 reads: DISPLAY_WIDTH,
    /// DISPLAY_HEIGHT, BITDEPTH and WINDOW_MODE through [`GameSettings::cs_atol`],
    /// so a missing BITDEPTH is 0 bits and a missing WINDOW_MODE fullscreen.
    ///
    /// A missing or non-positive DISPLAY_WIDTH or DISPLAY_HEIGHT is an
    /// error: the original passes that value on, and 0x1340 sizes the window
    /// to its frame alone (MoveWindow with width 0 + 2·SM_CXFRAME), which the
    /// port does not model.
    pub fn display(&self) -> Result<DisplaySettings, String> {
        let side = |key: &str| {
            let value = self.cs_atol(key);
            u32::try_from(value)
                .ok()
                .filter(|&n| n != 0)
                .ok_or_else(|| match self.cs_value(key) {
                    None => format!(
                        "Iron_3D.ini [CS] has no {key}: the original reads atol(\"error\") = 0 and \
                         services.dll 0x1340 sizes the window to its frame alone (MoveWindow), \
                         which is not modelled"
                    ),
                    Some(_) => format!(
                        "Iron_3D.ini [CS] {key} reads as {value} (atol): services.dll 0x1340 \
                         would size the window from it (MoveWindow), which is not modelled"
                    ),
                })
        };
        Ok(DisplaySettings {
            extent: [side("DISPLAY_WIDTH")?, side("DISPLAY_HEIGHT")?],
            // The int the original passes on, as the unsigned word 0x2120
            // and Ngi32 take it.
            bit_depth: self.cs_atol("BITDEPTH") as u32,
            windowed: self.cs_atol("WINDOW_MODE") != 0,
        })
    }

    /// CURRENT_D3DCARD as iron3d 0x5400 reads it: atol of the default
    /// "error" gives card 0 when the key is missing.
    pub fn d3d_card(&self) -> i32 {
        self.cs_atol("CURRENT_D3DCARD")
    }

    /// RENDER_QUALITY as iron3d 0x61800 reads it (0x5400 @0x6188d, atol
    /// @0x61895, stored @0x618a1): 0 when the key is missing. 0x61800
    /// switches on it @0x61be0: 0, 1 and 2 call World3D's settings manager
    /// slot +0x20 (0xa600) with 3, 2 and 1, which calls 0xb130; any other
    /// value calls nothing.
    pub fn render_quality(&self) -> i32 {
        self.cs_atol("RENDER_QUALITY")
    }

    /// EMBOSS_BUMP as iron3d 0x61800 reads it (0x5400 and atol after the
    /// key @0x618aa): 0 when the key is missing. 0x61800 passes
    /// `EMBOSS_BUMP != 0` to World3D's SetOption(0xa, 0x6d) @0x61c5f.
    pub fn emboss_bump(&self) -> i32 {
        self.cs_atol("EMBOSS_BUMP")
    }

    /// EMBM as iron3d.dll RVA 0x61800 reads it @0x618f2/0x618fa.
    pub fn embm(&self) -> i32 {
        self.cs_atol("EMBM")
    }

    /// REFLECTIONS as iron3d.dll RVA 0x61800 reads it @0x61953/0x6195b,
    /// yielding the boolean at 0x61983. A missing key gives false.
    pub fn water_reflections(&self) -> bool {
        self.cs_atol("REFLECTIONS") != 0
    }

    /// Reads separate wave and CD volume settings from the original profile.
    pub fn audio(&self) -> AudioSettings {
        let gain = |key| {
            self.cs_volume_present(key).then(|| {
                let mut stack = X87Stack::EMPTY;
                let bits = volume_percent_5bf59(&mut stack, self.cs_atol(key));
                f32::from_bits(bits).clamp(0.0, 1.0)
            })
        };
        AudioSettings {
            effects_gain: gain("SFX_VOLUME"),
            cd_gain: gain("CD_VOLUME"),
            play_cd: self.integer("PLAY_CD_MUSIC").unwrap_or_default() != 0,
        }
    }

    /// Replaces selected `[CS]` integers, preserving the other profile bytes.
    pub fn with_cs_integers(&self, updates: &[(&str, i32)]) -> Vec<u8> {
        let mut bytes = self.0.to_vec();
        let newline = if bytes.windows(2).any(|pair| pair == b"\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        for &(key, value) in updates {
            write_cs_integer(&mut bytes, key, value, newline);
        }
        bytes
    }
}

/// The original's CRT `atol` (MSVC 6, linked into services.dll at 0x127c9
/// and into iron3d.dll at 0xb479b): blanks (space, `\t`..`\r`) are skipped,
/// one `+` or `-` is taken, then decimal digits up to the first other
/// byte; no digits give 0. The sum is not checked for overflow and wraps
/// as the 32-bit `10 * total + digit` of the original.
pub fn atol(text: &[u8]) -> i32 {
    let mut bytes = text
        .iter()
        .copied()
        .skip_while(|&byte| byte == b' ' || (b'\t'..=b'\r').contains(&byte))
        .peekable();
    let negative = match bytes.peek() {
        Some(b'-') => {
            bytes.next();
            true
        }
        Some(b'+') => {
            bytes.next();
            false
        }
        _ => false,
    };
    let mut total = 0i32;
    for byte in bytes {
        if !byte.is_ascii_digit() {
            break;
        }
        total = total.wrapping_mul(10).wrapping_add(i32::from(byte - b'0'));
    }
    if negative {
        total.wrapping_neg()
    } else {
        total
    }
}

fn write_cs_integer(bytes: &mut Vec<u8>, key: &str, value: i32, newline: &str) {
    let mut offset = 0;
    let mut in_cs = false;
    let mut insert_at = None;
    for line in bytes.split_inclusive(|&byte| byte == b'\n') {
        let trimmed = line.trim_ascii();
        if let Some(section) = trimmed.strip_prefix(b"[") {
            in_cs = section
                .iter()
                .position(|&byte| byte == b']')
                .is_some_and(|end| section[..end].eq_ignore_ascii_case(b"CS"));
        } else if in_cs {
            if let Some(equals) = line.iter().position(|&byte| byte == b'=') {
                if line[..equals]
                    .trim_ascii()
                    .eq_ignore_ascii_case(key.as_bytes())
                {
                    let field = &line[equals + 1..];
                    let content = field.trim_ascii_end();
                    let start =
                        offset + equals + 1 + content.len() - content.trim_ascii_start().len();
                    let end = offset + equals + 1 + content.len();
                    bytes.splice(start..end, value.to_string().bytes());
                    return;
                }
            }
        }
        offset += line.len();
        if in_cs {
            insert_at = Some(offset);
        }
    }

    let at = insert_at.unwrap_or(bytes.len());
    let separator = if at > 0 && bytes[at - 1] != b'\n' {
        newline
    } else {
        ""
    };
    let entry = match insert_at {
        Some(_) => format!("{separator}{key}={value}{newline}"),
        None => format!("{separator}[CS]{newline}{key}={value}{newline}"),
    };
    bytes.splice(at..at, entry.bytes());
}

/// The size, color depth and display mode requested by the legacy profile.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DisplaySettings {
    pub extent: [u32; 2],
    pub bit_depth: u32,
    pub windowed: bool,
}

impl DisplaySettings {
    /// The original mode selector gives each pixel of difference a weight of 100.
    pub fn mode_distance(self, extent: [u32; 2], bit_depth: u32) -> u64 {
        let [width, height] = self.extent;
        (u64::from(width.abs_diff(extent[0])) + u64::from(height.abs_diff(extent[1]))) * 100
            + u64::from(self.bit_depth.abs_diff(bit_depth))
    }
}

/// Initial gains by sound source. Omitted controls leave the mixer defaults.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AudioSettings {
    pub effects_gain: Option<f32>,
    pub cd_gain: Option<f32>,
    pub play_cd: bool,
}

#[cfg(test)]
#[test]
fn reads_the_original_display_profile_and_scores_video_modes() {
    let settings = GameSettings(Arc::from(
        &b"[OTHER]\nDISPLAY_WIDTH=1\n[cs]\n display_width=800\n DISPLAY_HEIGHT = 600\nBITDEPTH=16\nWINDOW_MODE=0"[..],
    ));
    let display = settings.display().unwrap();
    assert_eq!(display.extent, [800, 600]);
    assert!(!display.windowed);
    assert_eq!(display.mode_distance([800, 600], 32), 16);
    assert_eq!(display.mode_distance([799, 601], 16), 200);
    let error = GameSettings::default().display().unwrap_err();
    assert!(
        error.contains("no DISPLAY_WIDTH") && error.contains("0x1340"),
        "{error}"
    );
    let settings = GameSettings(Arc::from(&b"[CS]\nDISPLAY_WIDTH=800\nDISPLAY_HEIGHT=x"[..]));
    let error = settings.display().unwrap_err();
    assert!(error.contains("DISPLAY_HEIGHT reads as 0"), "{error}");
}

#[cfg(test)]
#[test]
fn reads_the_display_as_the_original_atol_does() {
    for (text, value) in [
        (&b"error"[..], 0),
        (b"", 0),
        (b"  \t\x0b\x0c\r-12x", -12),
        (b"+640 480", 640),
        (b"- 5", 0),
        (b"32bit", 32),
        (b"2147483647", i32::MAX),
        (b"2147483648", i32::MIN),
        (b"-2147483648", i32::MIN),
        (b"4294967297", 1),
    ] {
        assert_eq!(atol(text), value, "{:?}", String::from_utf8_lossy(text));
    }
    // A missing BITDEPTH or WINDOW_MODE is atol("error") = 0: 0 bits,
    // fullscreen; the value is read up to its first non-digit.
    let settings = GameSettings(Arc::from(
        &b"[CS]\nDISPLAY_WIDTH= 1280px\nDISPLAY_HEIGHT=\"1024\"\nCURRENT_D3DCARD=1;"[..],
    ));
    let display = settings.display().unwrap();
    assert_eq!(display.extent, [1280, 1024]);
    assert_eq!(display.bit_depth, 0);
    assert!(!display.windowed);
    assert_eq!(settings.d3d_card(), 1);
    assert_eq!(settings.cs_atol("WINDOW_MODE"), 0);
    let settings = GameSettings(Arc::from(&b"[CS]\nBITDEPTH=-16\nWINDOW_MODE=2"[..]));
    assert_eq!(settings.cs_atol("BITDEPTH") as u32, 0xffff_fff0);
    assert_eq!(settings.cs_atol("WINDOW_MODE"), 2);
    assert_eq!(GameSettings::default().d3d_card(), 0);
    // The port's own reader keeps a missing or non-numeric value apart.
    assert_eq!(settings.integer("BITDEPTH"), Some(-16));
    assert_eq!(settings.integer("REFLECTIONS"), None);
}

#[cfg(test)]
#[test]
fn reads_water_reflections_independently_of_embm() {
    let settings = GameSettings(Arc::from(&b"[CS]\nREFLECTIONS=0\nEMBM=1"[..]));
    assert!(!settings.water_reflections());
    let settings = GameSettings(Arc::from(&b"[CS]\nREFLECTIONS=1\nEMBM=0"[..]));
    assert!(settings.water_reflections());
    assert!(!GameSettings::default().water_reflections());
    for (value, expected) in [("256", 256), ("2147483648", i32::MIN), ("error", 0)] {
        let settings = GameSettings(Arc::from(
            format!("[CS]\nREFLECTIONS=0\nEMBM={value}").into_bytes(),
        ));
        assert_eq!(settings.embm(), expected);
        assert!(!settings.water_reflections());
    }
    assert_eq!(GameSettings::default().embm(), 0);
}

#[cfg(test)]
#[test]
fn reflection_profile_matches_original_atol_vectors() {
    // s7j4-option.txt: iron3d.dll 0x5400 and 0xb479b, 28 profiles in order.
    let mut profiles = vec![
        ("[CS]\r\n".to_string(), 0),
        ("[CS]\r\nEMBOSS_BUMP=1\r\n".to_string(), 0),
    ];
    for (value, expected) in [
        ("", 0),
        ("0", 0),
        ("1", 1),
        ("2", 2),
        ("256", 256),
        ("-1", -1),
        ("-2147483648", i32::MIN),
        ("4294967296", 0),
        ("4294967297", 1),
        ("error", 0),
        ("true", 0),
        ("1abc", 1),
        ("0.5", 0),
        ("  +007  ;x", 7),
        ("  \" -3x\"  ", -3),
        ("' +2 '", 2),
        ("-+1", 0),
    ] {
        profiles.push((format!("[CS]\r\nREFLECTIONS={value}\r\n"), expected));
    }
    for (value, expected) in [
        ("1".repeat(126), 0xc71c71c7u32 as i32),
        (format!("{}2", "0".repeat(126)), 2),
        (format!("{}2", "0".repeat(127)), 0),
        (format!("\"{}1\"", "0".repeat(126)), 1),
        (format!("\"{}1\"", "0".repeat(127)), 0),
        ("\"1\" ;x".to_string(), 0),
    ] {
        profiles.push((format!("[CS]\r\nREFLECTIONS={value}\r\n"), expected));
    }
    profiles.extend([
        ("[cS]\r\n   rEFlEctIONs \t =03\r\n".to_string(), 3),
        ("[CS]\r\nREFLECTIONS=1\r\nREFLECTIONS=0\r\n".to_string(), 1),
        (
            "[CS]\r\nREFLECTIONS=0\r\n[CS]\r\nREFLECTIONS=1\r\n".to_string(),
            0,
        ),
    ]);
    assert_eq!(profiles.len(), 28);
    for (index, (profile, expected)) in profiles.into_iter().enumerate() {
        let settings = GameSettings(Arc::from(profile.into_bytes()));
        assert_eq!(settings.cs_atol("REFLECTIONS"), expected, "profile {index}");
        assert_eq!(
            settings.water_reflections(),
            expected != 0,
            "profile {index}"
        );
    }
}

#[cfg(test)]
#[test]
fn reads_render_quality_and_emboss_bump_through_atol() {
    let settings = GameSettings(Arc::from(
        &b"[CS]\nRENDER_QUALITY=2\nEMBOSS_BUMP=0\nEMBM=1"[..],
    ));
    assert_eq!((settings.render_quality(), settings.emboss_bump()), (2, 0));
    let settings = GameSettings(Arc::from(&b"[CS]\nRENDER_QUALITY=1x\nEMBOSS_BUMP= 7 "[..]));
    assert_eq!((settings.render_quality(), settings.emboss_bump()), (1, 7));
    // A missing key is atol("error") = 0.
    let settings = GameSettings(Arc::from(&b"[CS]"[..]));
    assert_eq!((settings.render_quality(), settings.emboss_bump()), (0, 0));
}

#[cfg(test)]
#[test]
fn reads_separate_effects_and_cd_controls() {
    let settings = GameSettings(Arc::from(
        &b"[CS]\nSFX_VOLUME=20\nCD_VOLUME=120\nPLAY_CD_MUSIC=0\n[OTHER]\nSFX_VOLUME=60"[..],
    ));
    let audio = settings.audio();
    assert_eq!(audio.effects_gain.map(f32::to_bits), Some(0x3e4ccccc));
    assert_eq!(audio.cd_gain, Some(1.0));
    assert!(!audio.play_cd);
    assert_eq!(GameSettings::default().audio().effects_gain, None);
    let music = GameSettings(Arc::from(&b"[CS]\nCD_VOLUME=0\nPLAY_CD_MUSIC=1"[..]));
    assert_eq!(music.audio().cd_gain, Some(0.0));
    assert!(music.audio().play_cd);
}

#[cfg(test)]
#[test]
fn volume_profile_matches_original_atol_and_gain_vectors() {
    // s7m18-volume.log, vectors 0..24 (zero-based). Tag 0x41 holds the
    // converted CD volume before the mixer or AudioSettings limits it.
    for (profile, integer, volume, gain) in [
        ("", 0, None, None),
        ("CD_VOLUME=__default__", 0, None, None),
        ("CD_VOLUME=", 0, Some(0), Some(0)),
        ("CD_VOLUME=20", 20, Some(0x3e4ccccc), Some(0x3e4ccccc)),
        ("CD_VOLUME=100", 100, Some(0x3f800000), Some(0x3f800000)),
        ("CD_VOLUME=0", 0, Some(0), Some(0)),
        ("CD_VOLUME=10", 10, Some(0x3dcccccc), Some(0x3dcccccc)),
        ("CD_VOLUME=-20", -20, Some(0xbe4ccccc), Some(0)),
        ("CD_VOLUME=120", 120, Some(0x3f999999), Some(0x3f800000)),
        ("CD_VOLUME=2junk", 2, Some(0x3ca3d70a), Some(0x3ca3d70a)),
        ("CD_VOLUME=+13", 13, Some(0x3e051eb8), Some(0x3e051eb8)),
        ("CD_VOLUME=abc", 0, Some(0), Some(0)),
        (
            "CD_VOLUME=2147483647",
            i32::MAX,
            Some(0x4ba3d70a),
            Some(0x3f800000),
        ),
        ("CD_VOLUME=-2147483648", i32::MIN, Some(0xcba3d70a), Some(0)),
        (
            "CD_VOLUME=4294967297",
            1,
            Some(0x3c23d70a),
            Some(0x3c23d70a),
        ),
        ("CD_VOLUME=__DEFAULT__", 0, Some(0), Some(0)),
        ("CD_VOLUME=  +0010a", 10, Some(0x3dcccccc), Some(0x3dcccccc)),
        ("CD_VOLUME=01", 1, Some(0x3c23d70a), Some(0x3c23d70a)),
        ("CD_VOLUME=50", 50, Some(0x3f000000), Some(0x3f000000)),
        ("CD_VOLUME=90", 90, Some(0x3f666666), Some(0x3f666666)),
        ("CD_VOLUME=-1", -1, Some(0xbc23d70a), Some(0)),
        ("CD_VOLUME=1", 1, Some(0x3c23d70a), Some(0x3c23d70a)),
        ("CD_VOLUME=99", 99, Some(0x3f7d70a3), Some(0x3f7d70a3)),
        ("CD_VOLUME=101", 101, Some(0x3f8147ae), Some(0x3f800000)),
        ("CD_VOLUME=0.25", 0, Some(0), Some(0)),
    ] {
        let settings = GameSettings(Arc::from(format!("[CS]\n{profile}").into_bytes()));
        let key = "CD_VOLUME";
        let present = settings.cs_volume_present(key);
        let actual = settings.cs_atol(key);
        assert_eq!(actual, integer, "{profile}");
        assert_eq!(present, volume.is_some(), "{profile}");
        let mut stack = X87Stack::EMPTY;
        assert_eq!(
            present.then(|| volume_percent_5bf59(&mut stack, actual)),
            volume,
            "{profile}",
        );
        assert_eq!(
            settings.audio().cd_gain.map(f32::to_bits),
            gain,
            "{profile}"
        );
    }
}

#[cfg(test)]
#[test]
fn volume_profile_respects_quotes_and_buffer_terminators() {
    let settings = GameSettings(Arc::from(
        &b"[cs]\n sfx_volume = ' +0010a ' \nCD_VOLUME=\"__default__\""[..],
    ));
    assert!(settings.cs_volume_present("SFX_VOLUME"));
    assert_eq!(settings.cs_atol("SFX_VOLUME"), 10);
    assert_eq!(
        settings.audio().effects_gain.map(f32::to_bits),
        Some(0x3dcccccc)
    );
    assert!(!settings.cs_volume_present("CD_VOLUME"));
    assert_eq!(settings.audio().cd_gain, None);
    let settings = GameSettings(Arc::from(
        format!(
            "[CS]\nSFX_VOLUME=__default__\0ignored\nCD_VOLUME={}2",
            "0".repeat(127)
        )
        .into_bytes(),
    ));
    assert!(!settings.cs_volume_present("SFX_VOLUME"));
    assert!(settings.cs_volume_present("CD_VOLUME"));
    assert_eq!(settings.cs_atol("CD_VOLUME"), 0);
    assert_eq!(settings.audio().cd_gain.map(f32::to_bits), Some(0));
}

#[cfg(test)]
#[test]
fn updates_only_the_chosen_cs_entries() {
    let settings = GameSettings(Arc::from(
        &b";\xef\xf0\xe8\xec\xe5\xf0\r\n[cs]\r\n sfx_volume = 20 \r\n[NETWORK]\r\nSFX_VOLUME=5"[..],
    ));
    assert_eq!(
        settings.with_cs_integers(&[("SFX_VOLUME", 48), ("PLAY_CD_MUSIC", 1)]),
        b";\xef\xf0\xe8\xec\xe5\xf0\r\n[cs]\r\n sfx_volume = 48 \r\nPLAY_CD_MUSIC=1\r\n[NETWORK]\r\nSFX_VOLUME=5"
    );
    assert_eq!(
        GameSettings::default().with_cs_integers(&[("CD_VOLUME", 33)]),
        b"[CS]\nCD_VOLUME=33\n"
    );
}
