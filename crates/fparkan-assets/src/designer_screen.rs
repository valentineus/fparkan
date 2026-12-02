//! Project selection and the installed parts of the selected Unit DAT.

use crate::{
    factory_projects::PROJECT_SLOTS,
    game_font::{load_game_font, BitmapFont},
    mission_pager::{copy_sprite, scale, UiFrame},
    object_descriptions::ObjectDescriptions,
    ui_sprite::{atlas_region, load_ui_page},
    RgbaImage,
};
use encoding_rs::WINDOWS_1251;
use fparkan_prototype::{unit_component_tree, UnitComponentRecord};
use fparkan_vfs::Vfs;

const SEND: [u32; 4] = [194, 437, 229, 480];
const EXIT: [u32; 4] = [405, 437, 446, 480];
const SAVE: [u32; 4] = [269, 437, 304, 480];
const LOAD: [u32; 4] = [304, 437, 339, 480];
const NAME_BOX: [u32; 4] = [270, 410, 370, 430];
const PART_TOP: u32 = 46;
const ROW_HEIGHT: u32 = 10;
const VARIANT_PANE: [u32; 4] = [2, 2, 177, 265];
/// Extent of the designer's original font profile.
pub const EXTENT: [u32; 2] = [800, 600];
/// Native inset used to frame the assembled robot, in 640×480 coordinates.
pub const MODEL_VIEWPORT: [f32; 4] = [195.0, 10.0, 445.0, 300.0];
/// Number of part rows in the project viewport.
pub const PART_ROWS: usize = 18;
/// Number of visible projects in the original file picker.
pub const FILE_ROWS: usize = 4;

/// Controls in logical 640×480 coordinates.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DesignerAction {
    /// Restore a recent project in the designer.
    Project(usize),
    /// Choose the installed mount to inspect.
    Part(usize),
    /// Install a researched variant at the inspected mount.
    Variant(usize),
    /// Assign the currently open project to the factory.
    Send,
    /// Open the save name field.
    Save,
    /// Open the list of saved projects.
    Load,
    /// Return to the factory panel.
    Exit,
}

/// Original strings that label the currently supported designer actions.
pub struct DesignerLabels {
    /// Constructor title.
    pub title: String,
    /// Recent project list.
    pub recent: String,
    /// Transfer to the connected factory.
    pub send: String,
    /// Save project command.
    pub save: String,
    /// Load project command.
    pub load: String,
    /// Prompt next to the save name field.
    pub filename: String,
    /// Close the designer.
    pub exit: String,
}

/// Original UI resources required by the project view of the designer.
pub struct DesignerScreen {
    font: BitmapFont,
    frame: UiFrame,
    descriptions: ObjectDescriptions,
    recent: RgbaImage,
    send: RgbaImage,
    send_frame: RgbaImage,
    save: RgbaImage,
    load: RgbaImage,
    load_frame: RgbaImage,
    exit: RgbaImage,
    exit_frame: RgbaImage,
    labels: DesignerLabels,
}

/// Selection and scroll state to compose on the screen.
pub struct DesignerPicture<'a> {
    /// Number of populated history slots.
    pub count: usize,
    /// Previewed project name and parts, when a slot has been opened.
    pub project: Option<(usize, &'a str, &'a [UnitComponentRecord])>,
    /// First component row in the pane.
    pub first_part: usize,
    /// Selected record and the available equipment for it.
    pub variants: Option<(usize, &'a [String])>,
    /// Action whose original tooltip is shown.
    pub hover: Option<DesignerAction>,
    /// Active project file control.
    pub file_dialog: Option<DesignerFileView<'a>>,
    /// Result of the last file operation.
    pub file_status: Option<&'a str>,
    /// Whether the displayed model is connected to a production scheme.
    pub buildable: bool,
}

/// View of the name editor or the current page of saved projects.
pub enum DesignerFileView<'a> {
    /// Project name typed by the player.
    Save(&'a str),
    /// Project names in the four visible rows.
    Load(&'a [&'a str]),
}

impl DesignerScreen {
    /// Reads the original sheets, display font and prototype descriptions.
    pub fn load(vfs: &dyn Vfs, labels: DesignerLabels) -> Result<Self, String> {
        let icons = load_ui_page(vfs, "icons")?;
        let frames = load_ui_page(vfs, "page4")?;
        let sprite = |page: &RgbaImage, [x, y, width, height]: [u32; 4]| {
            atlas_region(page, [x, y, width, height])
                .ok_or_else(|| format!("designer sprite outside its page at {x},{y}"))
        };
        Ok(Self {
            font: load_game_font(vfs)?,
            frame: UiFrame::load(vfs)?,
            descriptions: ObjectDescriptions::load(vfs)?,
            recent: sprite(&icons, [216, 96, 24, 24])?,
            send: sprite(&icons, [176, 231, 24, 24])?,
            send_frame: sprite(&frames, [84, 169, 35, 43])?,
            save: sprite(&icons, [152, 231, 24, 24])?,
            load: sprite(&icons, [128, 231, 24, 24])?,
            load_frame: sprite(&frames, [119, 169, 35, 43])?,
            exit: sprite(&icons, [192, 72, 24, 24])?,
            exit_frame: sprite(&frames, [141, 213, 41, 43])?,
            labels,
        })
    }

    /// Paints the opaque panes that sit behind the rotating model.
    pub fn paint_background(&self) -> RgbaImage {
        let [width, height] = EXTENT;
        let mut image = RgbaImage {
            width,
            height,
            rgba8: vec![0; (width * height * 4) as usize],
        };
        for pixel in image.rgba8.chunks_exact_mut(4) {
            pixel[3] = 255;
        }
        self.frame
            .paint(&mut image, [185, 2, 455, 480], [0, 48, 0, 255]);
        self.frame
            .paint(&mut image, [462, 2, 637, 265], [0, 48, 0, 255]);
        image
    }

    /// Paints project actions over the model and part descriptions in Unit DAT order.
    pub fn paint(&self, view: DesignerPicture<'_>) -> Result<RgbaImage, String> {
        let [width, height] = EXTENT;
        let mut image = RgbaImage {
            width,
            height,
            rgba8: vec![0; (width * height * 4) as usize],
        };
        self.text(&mut image, &self.labels.title, [469, 10, 630, 26], [255; 3])?;
        self.text(
            &mut image,
            &self.labels.recent,
            [199, 250, 350, 268],
            [100, 255, 100],
        )?;
        let selected = view.project.map(|(index, _, _)| index);
        for index in 0..view.count.min(PROJECT_SLOTS) {
            let tint = if selected == Some(index) {
                [255; 3]
            } else {
                [160; 3]
            };
            sprite(&mut image, &self.recent, recent_slot(index), tint);
        }
        if let Some((_, name, records)) = view.project {
            self.text(&mut image, name, [469, 27, 630, 42], [255, 255, 100])?;
            self.paint_parts(
                &mut image,
                records,
                view.first_part,
                view.variants.map(|v| v.0),
            )?;
            if let Some((record, variants)) = view.variants.and_then(|(mount, variants)| {
                records
                    .get(mount)
                    .filter(|_| !variants.is_empty())
                    .map(|record| (record, variants))
            }) {
                self.frame.paint(&mut image, VARIANT_PANE, [0, 48, 0, 255]);
                let active = field(&record.resource_raw);
                for (row, resource) in variants.iter().take(PART_ROWS).enumerate() {
                    let label = self.part_label(resource.as_bytes(), resource.as_bytes());
                    let tint = if active.eq_ignore_ascii_case(resource.as_bytes()) {
                        [255, 255, 100]
                    } else {
                        [255; 3]
                    };
                    self.paint_row(&mut image, label, 9, 170, row, tint)?;
                }
            }
            if view.buildable {
                sprite(&mut image, &self.send_frame, SEND, [255; 3]);
                sprite(&mut image, &self.send, [201, 450, 225, 474], [255; 3]);
                sprite(&mut image, &self.send_frame, SAVE, [255; 3]);
                sprite(&mut image, &self.save, [278, 450, 302, 474], [255; 3]);
            }
        }
        sprite(&mut image, &self.load_frame, LOAD, [255; 3]);
        sprite(&mut image, &self.load, [308, 450, 332, 474], [255; 3]);
        sprite(&mut image, &self.exit_frame, EXIT, [255; 3]);
        sprite(&mut image, &self.exit, [413, 450, 437, 474], [255; 3]);
        if let Some(message) = view.file_status {
            self.text(&mut image, message, [194, 365, 446, 386], [255, 255, 100])?;
        }
        if let Some(dialog) = view.file_dialog {
            match dialog {
                DesignerFileView::Save(name) => {
                    self.text(
                        &mut image,
                        &self.labels.filename,
                        [194, 389, 446, 407],
                        [255; 3],
                    )?;
                    self.frame.paint(&mut image, NAME_BOX, [0, 24, 0, 255]);
                    self.text(&mut image, &format!("{name}_"), NAME_BOX, [255; 3])?;
                }
                DesignerFileView::Load(files) => {
                    self.frame
                        .paint(&mut image, [262, 352, 378, 432], [0, 24, 0, 255]);
                    for (row, filename) in files.iter().take(FILE_ROWS).enumerate() {
                        self.text(&mut image, filename, file_row(row), [255; 3])?;
                    }
                }
            }
            return Ok(image);
        }
        let hint = match view.hover {
            Some(DesignerAction::Send) => &self.labels.send,
            Some(DesignerAction::Save) => &self.labels.save,
            Some(DesignerAction::Load) => &self.labels.load,
            Some(DesignerAction::Exit) => &self.labels.exit,
            _ => return Ok(image),
        };
        self.text(&mut image, hint, [194, 418, 446, 436], [255; 3])?;
        Ok(image)
    }

    fn paint_parts(
        &self,
        image: &mut RgbaImage,
        records: &[UnitComponentRecord],
        first: usize,
        active: Option<usize>,
    ) -> Result<(), String> {
        let tree = unit_component_tree(records).map_err(|error| error.to_string())?;
        let mut depth = Vec::with_capacity(tree.len());
        for node in tree {
            depth.push(node.parent_index.map_or(0_u32, |parent| depth[parent] + 1));
        }
        for (row, record) in records.iter().skip(first).take(PART_ROWS).enumerate() {
            let key = field(&record.resource_raw);
            let label = self.part_label(key, field(&record.description_raw));
            let left = 471 + depth[first + row].min(8) * 6;
            let tint = if active == Some(first + row) {
                [255, 255, 100]
            } else {
                [255; 3]
            };
            self.paint_row(image, label, left, 630, row, tint)?;
        }
        Ok(())
    }

    fn part_label<'a>(&'a self, key: &'a [u8], description: &'a [u8]) -> &'a [u8] {
        self.descriptions
            .short_name(key)
            .filter(|name| !name.is_empty())
            .unwrap_or(if description.is_empty() {
                key
            } else {
                description
            })
    }

    fn paint_row(
        &self,
        image: &mut RgbaImage,
        text: &[u8],
        left: u32,
        right: u32,
        row: usize,
        tint: [u8; 3],
    ) -> Result<(), String> {
        let [width, glyph_height] = self.font.line_metrics_bytes(text)?;
        let left = scale(left);
        let top = scale(PART_TOP + ROW_HEIGHT * row as u32);
        let width = width.min((scale(right) - left) as u16);
        if width != 0 {
            let glyphs = self.font.centered_line_bytes(text, width, glyph_height)?;
            copy_sprite(
                image,
                &glyphs,
                [
                    left,
                    top,
                    left + u32::from(width),
                    top + u32::from(glyph_height),
                ],
                [false; 2],
                tint,
            );
        }
        Ok(())
    }

    fn text(
        &self,
        image: &mut RgbaImage,
        text: &str,
        bounds: [u32; 4],
        tint: [u8; 3],
    ) -> Result<(), String> {
        let [l, t, r, b] = bounds.map(scale);
        let (bytes, _, _) = WINDOWS_1251.encode(text);
        let labels = self
            .font
            .centered_line_bytes(&bytes, (r - l) as u16, (b - t) as u16)?;
        copy_sprite(image, &labels, [l, t, r, b], [false; 2], tint);
        Ok(())
    }
}

/// Maps pointer input to a populated history slot or available command.
pub fn hit_test([x, y]: [f32; 2], count: usize, has_project: bool) -> Option<DesignerAction> {
    let hit =
        |[l, t, r, b]: [u32; 4]| x >= l as f32 && x < r as f32 && y >= t as f32 && y < b as f32;
    if hit(EXIT) {
        return Some(DesignerAction::Exit);
    }
    if has_project && hit(SEND) {
        return Some(DesignerAction::Send);
    }
    if has_project && hit(SAVE) {
        return Some(DesignerAction::Save);
    }
    if hit(LOAD) {
        return Some(DesignerAction::Load);
    }
    (0..count.min(PROJECT_SLOTS))
        .find(|&index| hit(recent_slot(index)))
        .map(DesignerAction::Project)
}

fn file_row(row: usize) -> [u32; 4] {
    let top = 354 + 18 * row as u32;
    [270, top, 370, top + 18]
}

/// Converts a pointer position to a populated file row.
pub fn project_file_hit([x, y]: [f32; 2], visible: usize) -> Option<usize> {
    (0..visible.min(FILE_ROWS)).find(|&row| {
        let [l, t, r, b] = file_row(row).map(|coordinate| coordinate as f32);
        (l..r).contains(&x) && (t..b).contains(&y)
    })
}

/// Hits a populated mount or variant row using the coordinates used to paint it.
pub fn equipment_hit(
    [x, y]: [f32; 2],
    first: usize,
    parts: usize,
    variants: usize,
) -> Option<DesignerAction> {
    let top = PART_TOP as f32;
    if !(top..top + (ROW_HEIGHT as usize * PART_ROWS) as f32).contains(&y) {
        return None;
    }
    let row = ((y - top) / ROW_HEIGHT as f32) as usize;
    if (VARIANT_PANE[0] as f32..VARIANT_PANE[2] as f32).contains(&x) && row < variants {
        Some(DesignerAction::Variant(row))
    } else if (462.0..637.0).contains(&x) && first.saturating_add(row) < parts {
        Some(DesignerAction::Part(first + row))
    } else {
        None
    }
}

fn recent_slot(index: usize) -> [u32; 4] {
    let left = 200 + 30 * index as u32;
    [left, 270, left + 24, 294]
}

fn field(raw: &[u8; 32]) -> &[u8] {
    raw.split(|&byte| byte == 0).next().unwrap_or_default()
}

fn sprite(image: &mut RgbaImage, source: &RgbaImage, rect: [u32; 4], tint: [u8; 3]) {
    copy_sprite(image, source, rect.map(scale), [false; 2], tint);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_picker_uses_populated_slots_and_needs_a_project_to_send() {
        assert_eq!(
            hit_test([240.0, 278.0], 2, false),
            Some(DesignerAction::Project(1))
        );
        assert_eq!(hit_test([240.0, 278.0], 1, false), None);
        assert_eq!(hit_test([201.0, 455.0], 2, false), None);
        assert_eq!(
            hit_test([201.0, 455.0], 2, true),
            Some(DesignerAction::Send)
        );
        assert_eq!(
            hit_test([420.0, 455.0], 0, false),
            Some(DesignerAction::Exit)
        );
    }

    #[test]
    fn equipment_click_addresses_the_scrolled_mount_or_a_populated_variant() {
        assert_eq!(
            equipment_hit([500.0, 46.0], 7, 9, 1),
            Some(DesignerAction::Part(7))
        );
        assert_eq!(
            equipment_hit([500.0, 56.0], 7, 9, 1),
            Some(DesignerAction::Part(8))
        );
        assert_eq!(equipment_hit([500.0, 66.0], 7, 9, 1), None);
        assert_eq!(
            equipment_hit([30.0, 46.0], 7, 9, 1),
            Some(DesignerAction::Variant(0))
        );
        assert_eq!(equipment_hit([30.0, 56.0], 7, 9, 1), None);
    }
}
