//! Resources used by the satellite map overlay.

use crate::{
    mission_pager::{scale, UiFrame},
    ui_configuration::{field, number, object, read},
    ui_sprite::{atlas_region, decode_page, open_atlas},
};
use fparkan_path::{normalize_relative, NormalizedPath, PathPolicy};
use fparkan_texm::RgbaImage;
use fparkan_vfs::Vfs;
use std::sync::Arc;

/// Framed map bounds in the original 640×480 coordinates (iron3d+0x733e0).
pub const MAP_RECT: [u32; 4] = [374, 0, 640, 266];
/// Inset between the frame and the mission image (iron3d+0x74cf0).
pub const MAP_INSET: u32 = 5;

/// Initial satellite background opacity in the GOG HUD.
pub const MAP_INITIAL_ALPHA: u8 = 128;

/// iron3d.dll RVAs 0x749a0 and 0x74a00, partial. Only the UI opacity is returned.
pub fn step_map_alpha(alpha: u8, increase: bool) -> u8 {
    let step = if increase { 12 } else { -12 };
    (i16::from(alpha) + step).clamp(30, 255) as u8
}

fn displayed_map_alpha(alpha: u8) -> u16 {
    (u16::from(alpha) * 100 / 255 / 5 * 5).max(10)
}

const ALPHA_LABELS: usize = 19;
const FONT_EXTENTS: [[u32; 2]; 3] = [[640, 480], [800, 600], [1024, 768]];

/// Precomposed percent strings from the original GAME_FONT profiles.
pub struct MapOpacityLabels {
    pub atlas_size: [u32; 2],
    frames: [[[u32; 3]; ALPHA_LABELS]; FONT_EXTENTS.len()],
}

impl MapOpacityLabels {
    pub fn load(vfs: &dyn Vfs) -> Result<(Self, RgbaImage), String> {
        let mut labels = Vec::new();
        let mut frames = [[[0; 3]; ALPHA_LABELS]; FONT_EXTENTS.len()];
        let (mut width, mut height) = (0, 0);
        for (profile, (extent, frames)) in FONT_EXTENTS.into_iter().zip(&mut frames).enumerate() {
            let [font] =
                crate::game_font::load_profile(vfs, (profile + 1) as u8, extent, &["GAME_FONT"])?;
            for (index, frame) in frames.iter_mut().enumerate() {
                let text = format!("{}%", 10 + index * 5);
                let [w, h] = font.line_metrics(&text)?;
                let label = font.centered_line(&text, w, h)?;
                *frame = [height, label.width, label.height];
                width = width.max(label.width);
                // A transparent row keeps linear sampling away from the next label.
                height += label.height + 1;
                labels.push(label);
            }
        }
        let mut rgba8 = vec![0; (width * height * 4) as usize];
        for ([top, w, _], label) in frames.iter().flatten().copied().zip(labels) {
            let rows = rgba8.chunks_exact_mut((width * 4) as usize);
            for (dest, source) in rows
                .skip(top as usize)
                .zip(label.rgba8.chunks_exact((w * 4) as usize))
            {
                dest[..source.len()].copy_from_slice(source);
            }
        }
        Ok((
            Self {
                atlas_size: [width, height],
                frames,
            },
            RgbaImage {
                width,
                height,
                rgba8,
            },
        ))
    }

    /// Returns the atlas row and unscaled glyph extent for the active resolution.
    pub fn frame(&self, extent: [u32; 2], alpha: u8) -> [u32; 3] {
        let profile = FONT_EXTENTS
            .iter()
            .rposition(|&[width, height]| extent[0] >= width && extent[1] >= height)
            .unwrap_or(0);
        let index = usize::from((displayed_map_alpha(alpha) - 10) / 5);
        self.frames[profile][index]
    }
}

/// The mission map, compass and contact atlas from the installed game.
pub struct SatelliteMapAssets {
    pub frame: RgbaImage,
    pub compass: RgbaImage,
    pub icons: RgbaImage,
}

/// Resolves `minimap` through the mission CFG and the compass through the game UI CFG.
pub fn load_satellite_map(
    vfs: Arc<dyn Vfs>,
    mission: &str,
) -> Result<Option<SatelliteMapAssets>, String> {
    // The whole minimap is opened, resolved and uploaded by the services
    // caller through Ngi32. Only project its authored reference here.
    if minimap_reference(vfs.as_ref(), mission)?.is_none() {
        return Ok(None);
    }

    let hq = read(vfs.as_ref(), "ui/hq.cfg")?;
    let hq = String::from_utf8_lossy(&hq);
    let icon = object(&hq, "map_compass_icon").ok_or("missing map_compass_icon in ui/hq.cfg")?;
    let game = read(vfs.as_ref(), "ui/game_resources.cfg")?;
    let game = String::from_utf8_lossy(&game);
    let textures = object(&game, "textures").ok_or("missing textures in ui/game_resources.cfg")?;
    let atlas = field(&textures, "LIBRARY")?;
    let page = field(&icon, "TEXTURE")?.to_ascii_uppercase();
    let pages = open_atlas(vfs.as_ref(), atlas)?;
    let compass = crop(
        &decode_page(&pages, number(&textures, &page)?)?,
        [number(&icon, "OFFSET_X")?, number(&icon, "OFFSET_Y")?],
        [number(&icon, "WIDTH")?, number(&icon, "HEIGHT")?],
    )?;
    let icons = decode_page(&pages, number(&textures, "ICONS")?)?;
    if icons.width != 256 || icons.height != 256 {
        return Err("unexpected satellite icon atlas dimensions".into());
    }
    let [left, top, right, bottom] = MAP_RECT;
    let bounds = [0, 0, right - left, bottom - top];
    let [_, _, width, height] = bounds.map(scale);
    let mut frame = RgbaImage {
        width,
        height,
        rgba8: vec![0; (width * height * 4) as usize],
    };
    UiFrame::load(vfs.as_ref())?.paint(&mut frame, bounds, [0; 4]);
    Ok(Some(SatelliteMapAssets {
        frame,
        compass,
        icons,
    }))
}

fn minimap_reference(
    vfs: &dyn Vfs,
    mission: &str,
) -> Result<Option<(NormalizedPath, String)>, String> {
    let mission = mission.replace('\\', "/");
    let cfg = mission.rsplit_once('/').map_or_else(
        || "mission.cfg".to_owned(),
        |(dir, _)| format!("{dir}/mission.cfg"),
    );
    let bytes = read(vfs, &cfg)?;
    let cfg = String::from_utf8_lossy(&bytes);
    let Some(minimap) = object(&cfg, "minimap") else {
        return Ok(None);
    };
    let archive = normalize_relative(
        field(&minimap, "LIBRARY")?.as_bytes(),
        PathPolicy::StrictLegacy,
    )
    .map_err(|error| error.to_string())?;
    let file = field(&minimap, "MINIMAP")?.to_owned();
    Ok(Some((archive, file)))
}

#[cfg(test)]
mod opacity_tests {
    use super::*;

    #[test]
    fn satellite_opacity_uses_native_steps_and_rounded_label() {
        assert_eq!(step_map_alpha(MAP_INITIAL_ALPHA, true), 140);
        assert_eq!(step_map_alpha(MAP_INITIAL_ALPHA, false), 116);
        assert_eq!(step_map_alpha(30, false), 30);
        assert_eq!(step_map_alpha(32, false), 30);
        assert_eq!(step_map_alpha(248, true), 255);
        assert_eq!(step_map_alpha(255, true), 255);
        assert_eq!(
            [30, 116, 128, 140, 255].map(displayed_map_alpha),
            [10, 45, 50, 50, 100]
        );
    }
}

fn crop(
    image: &RgbaImage,
    [x, y]: [u32; 2],
    [width, height]: [u32; 2],
) -> Result<RgbaImage, String> {
    atlas_region(image, [x, y, width, height])
        .ok_or_else(|| "map compass rectangle is outside the texture atlas".into())
}

#[cfg(test)]
mod tests {
    use super::{load_satellite_map, minimap_reference};
    use fparkan_resource::{resource_name, CachedResourceRepository, ResourceRepository};
    use fparkan_vfs::DirectoryVfs;
    use std::sync::Arc;

    #[test]
    #[ignore = "requires licensed corpus"]
    fn loads_distinct_mission_textures_and_the_shared_compass() {
        let root = std::env::var_os("FPARKAN_CORPUS_PART1_ROOT").expect("licensed corpus");
        let vfs = Arc::new(DirectoryVfs::new(root));
        let load = |mission| {
            load_satellite_map(vfs.clone(), &format!("MISSIONS/{mission}/data.tma"))
                .unwrap()
                .expect("authored map")
        };
        let range = load("CAMPAIGN/CAMPAIGN.00/Mission.01");
        let fortresses = load("Single.01");
        let repo = CachedResourceRepository::new(vfs.clone());
        for (mission, name, index) in [
            ("CAMPAIGN/CAMPAIGN.00/Mission.01", "tut1.tex", 37),
            ("Single.01", "sc3.tex", 26),
        ] {
            let (archive, alias) =
                minimap_reference(vfs.as_ref(), &format!("MISSIONS/{mission}/data.tma"))
                    .unwrap()
                    .unwrap();
            assert_eq!(archive.as_str(), "ui/minimap.lib");
            assert_eq!(alias, name);
            let archive = repo.open_archive(&archive).unwrap();
            let entry = repo.find(archive, &resource_name(&alias)).unwrap().unwrap();
            assert_eq!(entry.local, index);
        }
        assert_eq!([range.compass.width, range.compass.height], [21, 42]);
        assert_eq!([range.frame.width, range.frame.height], [332, 332]);
        assert_eq!(range.frame, fortresses.frame);
        assert!(range.frame.rgba8[..332 * 4]
            .chunks_exact(4)
            .any(|pixel| pixel[3] != 0));
        assert_eq!(range.frame.rgba8[(166 * 332 + 166) * 4 + 3], 0);
        assert_eq!(range.compass, fortresses.compass);
        assert!(range
            .compass
            .rgba8
            .chunks_exact(4)
            .any(|pixel| pixel[3] != 0));
    }
}

#[cfg(test)]
mod atlas_equivalence_tests {
    use super::*;
    use fparkan_nres::{decode, EntryId, ReadProfile};
    use fparkan_texm::{decode_mip_rgba8, decode_texm};
    use fparkan_vfs::{DirectoryVfs, MemoryVfs, VfsEntry, VfsError, VfsMetadata};
    use std::sync::Mutex;

    struct RecordingVfs {
        inner: Arc<dyn Vfs>,
        reads: Mutex<Vec<String>>,
    }

    impl RecordingVfs {
        fn new(inner: Arc<dyn Vfs>) -> Self {
            Self {
                inner,
                reads: Mutex::new(Vec::new()),
            }
        }

        fn reads(&self) -> Vec<String> {
            self.reads.lock().unwrap().clone()
        }
    }

    impl Vfs for RecordingVfs {
        fn metadata(&self, path: &NormalizedPath) -> Result<VfsMetadata, VfsError> {
            self.inner.metadata(path)
        }

        fn read(&self, path: &NormalizedPath) -> Result<Arc<[u8]>, VfsError> {
            self.reads.lock().unwrap().push(path.as_str().to_owned());
            self.inner.read(path)
        }

        fn list(&self, path: &NormalizedPath) -> Result<Vec<VfsEntry>, VfsError> {
            self.inner.list(path)
        }
    }

    // The previous page and crop path, retained independently for comparison.
    fn legacy_texture(bytes: &[u8]) -> Result<RgbaImage, String> {
        let document = decode_texm(Arc::from(bytes)).map_err(|error| error.to_string())?;
        decode_mip_rgba8(&document, 0).map_err(|error| error.to_string())
    }

    fn legacy_crop(
        image: &RgbaImage,
        [x, y]: [u32; 2],
        [width, height]: [u32; 2],
    ) -> Result<RgbaImage, String> {
        let right = x
            .checked_add(width)
            .filter(|&right| right <= image.width && width != 0);
        let bottom = y
            .checked_add(height)
            .filter(|&bottom| bottom <= image.height && height != 0);
        let (Some(right), Some(bottom)) = (right, bottom) else {
            return Err("map compass rectangle is outside the texture atlas".into());
        };
        let stride = image.width as usize * 4;
        let mut rgba8 = Vec::new();
        for row in y as usize..bottom as usize {
            rgba8.extend_from_slice(
                &image.rgba8[row * stride + x as usize * 4..row * stride + right as usize * 4],
            );
        }
        Ok(RgbaImage {
            width,
            height,
            rgba8,
        })
    }

    fn legacy_pages(
        vfs: &dyn Vfs,
        mission: &str,
    ) -> Result<Option<(RgbaImage, RgbaImage)>, String> {
        if minimap_reference(vfs, mission)?.is_none() {
            return Ok(None);
        }
        let hq = read(vfs, "ui/hq.cfg")?;
        let hq = String::from_utf8_lossy(&hq);
        let icon =
            object(&hq, "map_compass_icon").ok_or("missing map_compass_icon in ui/hq.cfg")?;
        let game = read(vfs, "ui/game_resources.cfg")?;
        let game = String::from_utf8_lossy(&game);
        let textures =
            object(&game, "textures").ok_or("missing textures in ui/game_resources.cfg")?;
        let atlas = field(&textures, "LIBRARY")?;
        let page = field(&icon, "TEXTURE")?.to_ascii_uppercase();
        let pages =
            decode(read(vfs, atlas)?, ReadProfile::Strict).map_err(|error| error.to_string())?;
        let page = pages
            .payload(EntryId(number(&textures, &page)?))
            .map_err(|error| error.to_string())?;
        let compass = legacy_crop(
            &legacy_texture(page)?,
            [number(&icon, "OFFSET_X")?, number(&icon, "OFFSET_Y")?],
            [number(&icon, "WIDTH")?, number(&icon, "HEIGHT")?],
        )?;
        let icon_page = pages
            .payload(EntryId(number(&textures, "ICONS")?))
            .map_err(|error| error.to_string())?;
        let icons = legacy_texture(icon_page)?;
        if icons.width != 256 || icons.height != 256 {
            return Err("unexpected satellite icon atlas dimensions".into());
        }
        Ok(Some((compass, icons)))
    }

    fn compare_paths(vfs: Arc<dyn Vfs>, mission: &str) -> bool {
        let old = RecordingVfs::new(vfs.clone());
        let new = Arc::new(RecordingVfs::new(vfs));
        let before = legacy_pages(&old, mission);
        let after = load_satellite_map(new.clone(), mission);
        let old_reads = old.reads();
        let new_reads = new.reads();
        match (before, after) {
            (Ok(Some((compass, icons))), Ok(Some(assets))) => {
                assert_eq!(assets.compass, compass);
                assert_eq!(assets.icons, icons);
                assert_eq!(new_reads[..old_reads.len()], old_reads);
                assert_eq!(
                    new_reads[old_reads.len()..],
                    [
                        "ui/compaund.cfg".to_owned(),
                        "ui/game_resources.cfg".to_owned(),
                        old_reads.last().unwrap().clone(),
                    ]
                );
                true
            }
            (Ok(None), Ok(None)) => {
                assert_eq!(new_reads, old_reads);
                false
            }
            (Err(expected), Err(actual)) => {
                assert_eq!(actual, expected);
                assert_eq!(new_reads, old_reads);
                false
            }
            _ => panic!("old and new page loaders disagree"),
        }
    }

    #[test]
    fn crop_preserves_edges_empty_and_overflow_errors() {
        let image = RgbaImage {
            width: 3,
            height: 2,
            rgba8: (0..24).collect(),
        };
        for ([x, y], [w, h]) in [
            ([0, 0], [3, 2]),
            ([1, 0], [2, 2]),
            ([2, 1], [1, 1]),
            ([3, 0], [1, 1]),
            ([0, 2], [1, 1]),
            ([0, 0], [0, 1]),
            ([0, 0], [1, 0]),
            ([u32::MAX, 0], [1, 1]),
            ([0, u32::MAX], [1, 1]),
        ] {
            assert_eq!(
                crop(&image, [x, y], [w, h]),
                legacy_crop(&image, [x, y], [w, h])
            );
        }
    }

    #[test]
    fn page_loading_keeps_error_and_read_order() {
        fn insert(vfs: &mut MemoryVfs, path: &str, bytes: &[u8]) {
            let path = normalize_relative(path.as_bytes(), PathPolicy::StrictLegacy).unwrap();
            vfs.insert(path, Arc::from(bytes));
        }

        let malformed = decode(Arc::from(b"bad archive".as_slice()), ReadProfile::Strict)
            .err()
            .expect("invalid archive")
            .to_string();
        let errors = [
            "missing map_compass_icon in ui/hq.cfg",
            "missing textures in ui/game_resources.cfg",
            "not found: atlas.lib",
            malformed.as_str(),
        ];
        for (index, (hq, game, atlas, reads)) in [
            ("", "", None, 2),
            ("object map_compass_icon\nTEXTURE = PAGE\nend", "", None, 3),
            (
                "object map_compass_icon\nTEXTURE = PAGE\nend",
                "object textures\nLIBRARY = atlas.lib\nPAGE = invalid\nend",
                None,
                4,
            ),
            (
                "object map_compass_icon\nTEXTURE = PAGE\nend",
                "object textures\nLIBRARY = atlas.lib\nPAGE = invalid\nend",
                Some(b"bad archive".as_slice()),
                4,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let mut vfs = MemoryVfs::default();
            insert(
                &mut vfs,
                "missions/test/mission.cfg",
                b"object minimap\nLIBRARY = minimap.lib\nMINIMAP = test.tex\nend",
            );
            insert(&mut vfs, "ui/hq.cfg", hq.as_bytes());
            insert(&mut vfs, "ui/game_resources.cfg", game.as_bytes());
            if let Some(atlas) = atlas {
                insert(&mut vfs, "atlas.lib", atlas);
            }
            let vfs = Arc::new(vfs);
            assert!(!compare_paths(vfs.clone(), "missions/test/data.tma"));
            let observed = Arc::new(RecordingVfs::new(vfs));
            let error = load_satellite_map(observed.clone(), "missions/test/data.tma")
                .err()
                .expect("invalid fixture must fail");
            assert_eq!(error, errors[index]);
            assert_eq!(observed.reads().len(), reads);
        }
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn two_missions_match_previous_pages_and_archive_reads() {
        let root = std::env::var_os("FPARKAN_CORPUS_PART1_ROOT").expect("licensed corpus");
        let vfs = Arc::new(DirectoryVfs::new(root));
        for mission in [
            "MISSIONS/CAMPAIGN/CAMPAIGN.00/Mission.01/data.tma",
            "MISSIONS/Single.01/data.tma",
        ] {
            assert!(compare_paths(vfs.clone(), mission), "{mission}");
        }
    }
}
