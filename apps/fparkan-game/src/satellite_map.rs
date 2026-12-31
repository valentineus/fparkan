use super::{
    mission_overlay::{add_overlay_sprite, overlay_texture, reserve_overlay_sprite},
    screen_tl_quad_vertices_pixels,
    strategic_view::ActiveCommandView,
    EnvironmentGpuRange, StaticPreviewScene, VulkanSmokeRenderer, VulkanStaticMesh,
};
use fparkan_assets::{
    satellite_map::{
        load_satellite_map, step_map_alpha, MapOpacityLabels, MAP_INITIAL_ALPHA, MAP_INSET,
        MAP_RECT,
    },
    RgbaImage,
};
use fparkan_runtime::{satellite_contacts, Engine, StartingCockpit};
use fparkan_vfs::DirectoryVfs;
use fparkan_world::ObjectHandle;
use std::{
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};
use winit::keyboard::KeyCode;

// Native initial background colour, iron3d+0x74cf0.
const MAP_TINT: [f32; 3] = [55.0 / 255.0, 1.0, 55.0 / 255.0];
const MAP_SIZE: usize = 256;
// iron3d+0x733e0 gives the mode-2 map its own frame, below the command readouts.
const COMMAND_TOP: u32 = 63;
const COMMAND_FRAME_SHIFT: f32 = COMMAND_TOP as f32 * (2.0 / 480.0);

pub(super) struct SatelliteMap {
    frame: EnvironmentGpuRange,
    background: EnvironmentGpuRange,
    compass: EnvironmentGpuRange,
    contact_layer: EnvironmentGpuRange,
    opacity: OpacityHud,
    icons: RgbaImage,
    extent: Option<f32>,
    buildings: Vec<satellite_contacts::BuildingContact>,
    units: Vec<satellite_contacts::UnitContact>,
    visible: bool,
    command_layout: bool,
    #[cfg(windows)]
    chrome: Option<super::satellite_map_chrome::SatelliteMapChrome>,
}

impl SatelliteMap {
    // iron3d.dll RVAs 0x733e0 and 0x74cf0, partial. Creates the frame and inset layers.
    pub(super) fn load(
        root: &Path,
        mission: &str,
        engine: &Engine,
        _command_enabled: bool,
        preview: &mut StaticPreviewScene,
    ) -> Result<Option<Self>, String> {
        let vfs = Arc::new(DirectoryVfs::new(root));
        let Some(assets) = load_satellite_map(vfs.clone(), mission)? else {
            return Ok(None);
        };
        let bounds = MAP_RECT.map(|axis| axis as f32);
        let [left, top, right, bottom] = bounds;
        let inset = MAP_INSET as f32;
        let image = [left + inset, top + inset, right - inset, bottom - inset];
        let [compass_right, compass_bottom] = [image[2] - 1.0, image[3] - 1.0];
        let compass = [
            compass_right - assets.compass.width as f32,
            compass_bottom - assets.compass.height as f32,
            compass_right,
            compass_bottom,
        ];
        let frame = add_overlay_sprite(preview, assets.frame, bounds, [1.0; 3], 1.0)?;
        let background = reserve_overlay_sprite(preview, image, MAP_TINT, 1.0)?;
        let opacity = OpacityHud::load(vfs.as_ref(), preview)?;
        let compass = add_overlay_sprite(preview, assets.compass, compass, [1.0; 3], 1.0)?;
        let contact_layer = add_overlay_sprite(preview, empty_layer(), image, [1.0; 3], 1.0)?;
        #[cfg(windows)]
        let chrome = _command_enabled
            .then(|| {
                super::satellite_map_chrome::SatelliteMapChrome::load(
                    root,
                    assets.icons.clone(),
                    preview,
                )
            })
            .and_then(|result| {
                result
                    .inspect_err(|error| {
                        eprintln!("satellite_map_chrome_unavailable reason={error}")
                    })
                    .ok()
            });
        Ok(Some(Self {
            frame,
            background,
            compass,
            contact_layer,
            opacity,
            icons: assets.icons,
            extent: satellite_contacts::landscape_extent(engine),
            buildings: Vec::new(),
            units: Vec::new(),
            visible: false,
            command_layout: false,
            #[cfg(windows)]
            chrome,
        }))
    }

    // iron3d.dll RVA 0x739a0 @0x73b06: caller stand-in for the map texture binding.
    pub(super) fn services_binding(&self) -> (usize, &'static [u8]) {
        (self.background.material_index, b"minimap")
    }

    pub(super) fn ranges(&self) -> impl Iterator<Item = usize> + '_ {
        let ranges = self.map_ranges().into_iter().chain(self.opacity.ranges());
        #[cfg(windows)]
        let ranges = ranges.chain(self.chrome.iter().flat_map(|chrome| chrome.ranges()));
        ranges
    }

    fn map_ranges(&self) -> [usize; 4] {
        [
            self.frame.range_index,
            self.background.range_index,
            self.compass.range_index,
            self.contact_layer.range_index,
        ]
    }

    pub(super) fn handle_key(&mut self, key: KeyCode, repeat: bool) {
        match key {
            KeyCode::KeyM if !repeat => self.toggle(),
            KeyCode::BracketLeft | KeyCode::BracketRight if self.visible => {
                self.opacity.alpha =
                    step_map_alpha(self.opacity.alpha, key == KeyCode::BracketRight);
                self.opacity.changed_at = Some(Instant::now());
            }
            _ => {}
        }
    }

    pub(super) fn toggle(&mut self) {
        if self.visible {
            self.hide();
        } else {
            self.show();
        }
    }

    pub(super) fn show(&mut self) {
        self.visible = true;
    }

    pub(super) fn is_visible(&self) -> bool {
        self.visible
    }

    pub(super) fn hide(&mut self) -> bool {
        self.opacity.changed_at = None;
        std::mem::replace(&mut self.visible, false)
    }

    pub(super) fn command_destination(&self, point: [f32; 2]) -> Option<[f32; 2]> {
        let extent = self.extent.filter(|_| self.visible)?;
        let x = point[0] - (MAP_RECT[0] + MAP_INSET) as f32;
        let y = point[1] - (MAP_RECT[1] + MAP_INSET + COMMAND_TOP) as f32;
        let size = MAP_SIZE as f32;
        ((0.0..size).contains(&x) && (0.0..size).contains(&y))
            .then_some([x * extent / size, (size - y) * extent / size])
    }

    pub(super) fn covers_command_point(&self, [x, y]: [f32; 2]) -> bool {
        let [left, top, right, bottom] = MAP_RECT.map(|value| value as f32);
        let y = y - COMMAND_TOP as f32;
        self.visible && (left..right).contains(&x) && (top..bottom).contains(&y)
    }

    pub(super) fn chrome_at(&self, _pointer: [f32; 2]) -> bool {
        #[cfg(windows)]
        return self.visible
            && self.chrome.is_some()
            && fparkan_assets::satellite_map_chrome::covers_pointer(_pointer);
        #[cfg(not(windows))]
        false
    }

    pub(super) fn close_command_at(&mut self, _pointer: [f32; 2]) -> bool {
        #[cfg(windows)]
        if self.visible
            && self.chrome.is_some()
            && fparkan_assets::satellite_map_chrome::close_at(_pointer)
        {
            return self.hide();
        }
        false
    }

    pub(super) fn draw(
        &mut self,
        renderer: &mut VulkanSmokeRenderer,
        mesh: &mut VulkanStaticMesh,
        player: Option<(&Engine, StartingCockpit, Option<ObjectHandle>)>,
        automatic: bool,
        command: Option<&ActiveCommandView>,
    ) -> Result<(), String> {
        let visible = self.visible || automatic;
        let count = if visible { 6 } else { 0 };
        for index in self.map_ranges() {
            renderer
                .set_draw_range_index_count(index, count)
                .map_err(|error| error.to_string())?;
        }
        let command_layout = command.is_some();
        self.opacity.draw(renderer, mesh, visible, command_layout)?;
        #[cfg(windows)]
        {
            let contact = command
                .and_then(ActiveCommandView::pointer)
                .and_then(|point| self.command_destination(point))
                .zip(player)
                .and_then(|(xy, (engine, cockpit, _))| {
                    fparkan_runtime::strategic_map_readout::contact_at(engine, cockpit, xy)
                });
            if let Some(chrome) = &mut self.chrome {
                chrome.draw(renderer, visible && command_layout, contact)?;
            }
        }
        if !visible {
            return Ok(());
        }
        renderer
            .set_draw_range_diffuse_alpha_override(
                self.background.range_index,
                Some(f32::from(self.opacity.alpha) / 255.0),
            )
            .map_err(|error| error.to_string())?;
        if self.command_layout != command_layout {
            self.command_layout = command_layout;
            let shift = if command_layout {
                COMMAND_FRAME_SHIFT
            } else {
                -COMMAND_FRAME_SHIFT
            };
            for range in [
                self.frame,
                self.background,
                self.compass,
                self.contact_layer,
            ] {
                let start = range.vertex_start;
                for vertex in &mut mesh.vertices[start..start + 4] {
                    vertex.position[1] += shift;
                }
            }
        }
        self.update_contacts(
            renderer,
            player,
            command.and_then(ActiveCommandView::route_draft),
        )?;
        Ok(())
    }

    fn update_contacts(
        &mut self,
        renderer: &mut VulkanSmokeRenderer,
        player: Option<(&Engine, StartingCockpit, Option<ObjectHandle>)>,
        draft: Option<&[[f32; 2]]>,
    ) -> Result<(), String> {
        let (buildings, units) = player.zip(self.extent).map_or_else(
            || (Vec::new(), Vec::new()),
            |((engine, cockpit, selected), extent)| {
                (
                    satellite_contacts::visible_buildings(engine, cockpit, extent, selected)
                        .collect(),
                    satellite_contacts::visible_units(engine, cockpit, extent, selected)
                        .map(|mut unit| {
                            if let Some(points) = draft
                                .filter(|_| unit.heading.is_some_and(|heading| heading.selected))
                            {
                                unit.route = points
                                    .iter()
                                    .filter_map(|&point| satellite_contacts::project(point, extent))
                                    .collect();
                            }
                            unit
                        })
                        .collect(),
                )
            },
        );
        if buildings != self.buildings || units != self.units {
            let mut layer = empty_layer();
            for building in &buildings {
                paint_building(&self.icons, &mut layer, *building);
            }
            for unit in &units {
                paint_unit(&mut layer, unit);
            }
            renderer
                .update_material_texture(
                    self.contact_layer.material_index,
                    0,
                    &overlay_texture(layer),
                )
                .map_err(|error| error.to_string())?;
            self.buildings = buildings;
            self.units = units;
        }
        Ok(())
    }
}

struct OpacityHud {
    background: EnvironmentGpuRange,
    text: EnvironmentGpuRange,
    labels: MapOpacityLabels,
    alpha: u8,
    changed_at: Option<Instant>,
}

impl OpacityHud {
    fn load(vfs: &DirectoryVfs, preview: &mut StaticPreviewScene) -> Result<Self, String> {
        let (labels, atlas) = MapOpacityLabels::load(vfs)?;
        let solid = RgbaImage {
            width: 1,
            height: 1,
            rgba8: vec![0, 115, 0, 255],
        };
        Ok(Self {
            background: add_overlay_sprite(preview, solid, [0.0; 4], [1.0; 3], 1.0)?,
            text: add_overlay_sprite(preview, atlas, [0.0; 4], MAP_TINT, 1.0)?,
            labels,
            alpha: MAP_INITIAL_ALPHA,
            changed_at: None,
        })
    }

    fn ranges(&self) -> [usize; 2] {
        [self.background.range_index, self.text.range_index]
    }

    // iron3d.dll RVA 0x74a90, partial. Positions and expires the opacity label.
    fn draw(
        &mut self,
        renderer: &mut VulkanSmokeRenderer,
        mesh: &mut VulkanStaticMesh,
        visible: bool,
        command_layout: bool,
    ) -> Result<(), String> {
        let change = self.changed_at.filter(|_| visible);
        for range in self.ranges() {
            renderer
                .set_draw_range_index_count(range, if change.is_some() { 6 } else { 0 })
                .map_err(|error| error.to_string())?;
        }
        let Some(change) = change else {
            return Ok(());
        };
        // The native draw clears the label after drawing the first frame past one second.
        if change.elapsed() > Duration::from_secs(1) {
            self.changed_at = None;
        }
        let extent: [u32; 2] = renderer.report().swapchain_extent.into();
        let [scale_x, scale_y] = [
            extent[0].max(1) as f32 / 640.0,
            extent[1].max(1) as f32 / 480.0,
        ];
        let [row, width, height] = self.labels.frame(extent, self.alpha);
        let [atlas_width, atlas_height] = self.labels.atlas_size.map(|n| n as f32);
        // iron3d+0x74a90 anchors the readout to the lower-left inner corner.
        let x = (MAP_RECT[0] + MAP_INSET + 6) as f32;
        let bottom = MAP_RECT[3] - MAP_INSET + if command_layout { COMMAND_TOP } else { 0 };
        let y = (bottom as f32 - 6.0 - (height + 1) as f32 / scale_y).round_ties_even();
        let right = x + width as f32 / scale_x;
        let bottom = y + height as f32 / scale_y;
        let u = width as f32 / atlas_width;
        let v0 = row as f32 / atlas_height;
        let v1 = (row + height) as f32 / atlas_height;
        let background = [
            x - 3.0,
            y - 3.0,
            (right + 2.0).round_ties_even(),
            (bottom + 4.0).round_ties_even(),
        ];
        for (range, [l, t, r, b], color, uv) in [
            (
                self.background,
                background,
                [1.0; 3],
                [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]],
            ),
            (
                self.text,
                [x, y, right, bottom],
                MAP_TINT,
                [[0.0, v0], [0.0, v1], [u, v1], [u, v0]],
            ),
        ] {
            let vertices = screen_tl_quad_vertices_pixels(
                [(l + r) * 0.5, (t + b) * 0.5],
                (r - l) * 0.5,
                (b - t) * 0.5,
                [640.0, 480.0],
                color,
                1.0,
                uv,
            );
            mesh.vertices[range.vertex_start..range.vertex_start + 4].copy_from_slice(&vertices);
        }
        Ok(())
    }
}

fn empty_layer() -> RgbaImage {
    RgbaImage {
        width: MAP_SIZE as u32,
        height: MAP_SIZE as u32,
        rgba8: vec![0; MAP_SIZE * MAP_SIZE * 4],
    }
}

fn paint_unit(layer: &mut RgbaImage, unit: &satellite_contacts::UnitContact) {
    let mut from = unit.pixel;
    for &point in &unit.route {
        paint_line(layer, from, point, [100, 200, 100, 255]);
        for dy in -1..=1 {
            for dx in -1..=1 {
                paint_unit_pixel(layer, point, [dx, dy], [200, 200, 100, 255]);
            }
        }
        from = point;
    }
    let radius = if unit.cross { 2 } else { 1 };
    let [r, g, b] = unit.tint;
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            if !unit.cross || dx == 0 || dy == 0 {
                paint_unit_pixel(layer, unit.pixel, [dx, dy], [r, g, b, 255]);
            }
        }
    }

    let Some(heading) = unit.heading else {
        return;
    };
    let color = if heading.selected {
        [255; 4]
    } else {
        [0, 255, 0, 255]
    };
    let border = radius + 2;
    for offset in -border..=border {
        for point in [
            [offset, -border],
            [offset, border],
            [-border, offset],
            [border, offset],
        ] {
            paint_unit_pixel(layer, unit.pixel, point, color);
        }
    }
    let tip = std::array::from_fn(|axis| unit.pixel[axis].saturating_add(heading.tip_offset[axis]));
    paint_line(layer, unit.pixel, tip, color);
}

fn paint_line(layer: &mut RgbaImage, from: [i32; 2], to: [i32; 2], color: [u8; 4]) {
    let [dx, dy] = std::array::from_fn(|axis| i128::from(to[axis]) - i128::from(from[axis]));
    let major = usize::from(dy.abs() > dx.abs());
    let minor = 1 - major;
    let span = [dx, dy][major].abs();
    if span == 0 {
        paint_unit_pixel(layer, from, [0, 0], color);
        return;
    }
    // Intersect the major-axis interval with the map before rasterizing. Off-map
    // orders retain the direction of the original segment without a long loop.
    let start = from[major].min(to[major]).max(0);
    let end = from[major].max(to[major]).min(MAP_SIZE as i32 - 1);
    let rise = [dx, dy][minor];
    for coordinate in start..=end {
        let step = (i128::from(coordinate) - i128::from(from[major])).abs();
        let offset = ((step * rise.abs() + span / 2) / span) * rise.signum();
        let mut point = from;
        point[major] = coordinate;
        point[minor] = (i128::from(from[minor]) + offset) as i32;
        paint_unit_pixel(layer, point, [0, 0], color);
    }
}

fn paint_unit_pixel(layer: &mut RgbaImage, center: [i32; 2], offset: [i32; 2], color: [u8; 4]) {
    let [x, y] = std::array::from_fn(|axis| center[axis].saturating_add(offset[axis]));
    if (0..MAP_SIZE as i32).contains(&x) && (0..MAP_SIZE as i32).contains(&y) {
        let dst = (y as usize * MAP_SIZE + x as usize) * 4;
        layer.rgba8[dst..dst + 4].copy_from_slice(&color);
    }
}

fn paint_building(
    atlas: &RgbaImage,
    layer: &mut RgbaImage,
    building: satellite_contacts::BuildingContact,
) {
    let [left, top] = building.pixel.map(|center| center.saturating_sub(10));
    // Native 24×24 icon tile, displayed as a 20×20 square.
    for dy in 0..20 {
        let y = top.saturating_add(dy);
        if !(0..MAP_SIZE as i32).contains(&y) {
            continue;
        }
        for dx in 0..20 {
            let x = left.saturating_add(dx);
            if !(0..MAP_SIZE as i32).contains(&x) {
                continue;
            }
            let src_x = building.icon_origin[0] as usize + (dx as usize * 24 + 12) / 20;
            let src_y = building.icon_origin[1] as usize + (dy as usize * 24 + 12) / 20;
            let src = (src_y * atlas.width as usize + src_x) * 4;
            let dst = (y as usize * MAP_SIZE + x as usize) * 4;
            let alpha = u32::from(atlas.rgba8[src + 3]);
            if alpha == 0 {
                continue;
            }
            let retained = u32::from(layer.rgba8[dst + 3]) * (255 - alpha) / 255;
            let coverage = alpha + retained;
            for (axis, tint) in building.tint.into_iter().enumerate() {
                let source = u32::from(atlas.rgba8[src + axis]) * u32::from(tint) / 255;
                let under = u32::from(layer.rgba8[dst + axis]);
                layer.rgba8[dst + axis] = ((source * alpha + under * retained) / coverage) as u8;
            }
            layer.rgba8[dst + 3] = coverage as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{empty_layer, paint_building, satellite_contacts, RgbaImage, MAP_SIZE};

    fn pixel(image: &RgbaImage, x: usize, y: usize) -> [u8; 4] {
        let start = (y * image.width as usize + x) * 4;
        image.rgba8[start..start + 4].try_into().unwrap()
    }

    #[test]
    fn building_tiles_use_both_atlas_coordinates_and_clip_at_map_edge() {
        let mut atlas = RgbaImage {
            width: 256,
            height: 256,
            rgba8: Vec::new(),
        };
        for y in 0..256 {
            for x in 0..256 {
                atlas.rgba8.extend_from_slice(&[x as u8, y as u8, 200, 255]);
            }
        }
        let warehouse = satellite_contacts::BuildingContact {
            pixel: [10, 10],
            icon_origin: [48, 0],
            tint: [255; 3],
        };
        let laboratory = satellite_contacts::BuildingContact {
            icon_origin: [48, 24],
            ..warehouse
        };
        let mut a = empty_layer();
        let mut b = empty_layer();
        paint_building(&atlas, &mut a, warehouse);
        paint_building(&atlas, &mut b, laboratory);
        assert_eq!(pixel(&a, 0, 0), [48, 0, 200, 255]);
        assert_eq!(pixel(&b, 0, 0), [48, 24, 200, 255]);
        assert_eq!(pixel(&a, 19, 19), [71, 23, 200, 255]);
        assert_eq!(pixel(&b, 19, 19), [71, 47, 200, 255]);
        assert_eq!(pixel(&a, 20, 19), [0; 4]);
        assert_ne!(a.rgba8, b.rgba8);

        let mut clipped = empty_layer();
        paint_building(
            &atlas,
            &mut clipped,
            satellite_contacts::BuildingContact {
                pixel: [0, 0],
                ..warehouse
            },
        );
        assert_eq!(pixel(&clipped, 0, 0), [60, 12, 200, 255]);
        assert_eq!(pixel(&clipped, 9, 9), [71, 23, 200, 255]);
        assert_eq!(pixel(&clipped, 10, 9), [0; 4]);
        assert_eq!(pixel(&clipped, 9, 10), [0; 4]);
        assert_eq!(clipped.rgba8.len(), MAP_SIZE * MAP_SIZE * 4);
    }

    #[test]
    #[ignore = "requires licensed mission resources"]
    fn two_fortresses_paints_warehouse_and_laboratory_from_live_contacts() {
        use fparkan_runtime::{
            create, frame, load_gameplay_mission, loaded_mission_object_drafts,
            mission_object_handle, starting_cockpit, strategic_buildings, EngineServices,
            MissionMode, MissionRequest, MissionStartupInput,
        };
        use fparkan_vfs::DirectoryVfs;
        use std::sync::Arc;

        let root = std::env::var_os("FPARKAN_CORPUS_PART1_ROOT").expect("licensed corpus");
        let vfs = Arc::new(DirectoryVfs::new(root));
        let assets = fparkan_assets::satellite_map::load_satellite_map(
            vfs.clone(),
            "MISSIONS/Single.01/data.tma",
        )
        .unwrap()
        .expect("authored map");
        let mut engine = create(EngineServices::new(vfs)).unwrap();
        load_gameplay_mission(
            &mut engine,
            MissionRequest {
                key: "MISSIONS/Single.01/data.tma".into(),
                mode: MissionMode::SingleMission,
            },
            MissionStartupInput {
                queue_time_ms: 0,
                research_creation_gate: false,
            },
            None,
        )
        .unwrap();
        frame(&mut engine, 1).unwrap();
        let cockpit = starting_cockpit(&engine).unwrap();
        let rows = strategic_buildings::building_rows(
            &engine,
            cockpit,
            strategic_buildings::BuildingSection::Other,
        );
        let extent = satellite_contacts::landscape_extent(&engine).unwrap();
        let contacts: Vec<_> =
            satellite_contacts::visible_buildings(&engine, cockpit, extent, None).collect();
        let drafts = loaded_mission_object_drafts(&engine).unwrap();
        let mut rendered = Vec::new();
        let mut positions = Vec::new();
        for (label, class, origin) in [
            (0x1794, 0x8000_0008, [48, 0]),
            (0x179e, 0x8000_0400, [48, 24]),
        ] {
            let row = rows
                .iter()
                .find(|row| row.label == label)
                .expect("building row");
            assert_eq!(row.class, class);
            // Resolve the row's own handle to its authored position independently
            // of the contact crop. These buildings are stationary in this frame.
            let draft = drafts
                .iter()
                .find(|draft| {
                    draft
                        .original_id
                        .and_then(|id| mission_object_handle(&engine, id))
                        == Some(row.handle)
                })
                .expect("mission draft for building row");
            assert_eq!(draft.unit_dat_header_flags, Some(class));
            let position =
                satellite_contacts::project([draft.position[0], draft.position[1]], extent)
                    .unwrap();
            positions.push(position);
            let mut matches = contacts.iter().filter(|contact| contact.pixel == position);
            let contact = matches.next().expect("contact at building position");
            assert!(
                matches.next().is_none(),
                "ambiguous contact at {position:?}"
            );
            assert_eq!(contact.icon_origin, origin);
            assert_eq!(contact.tint, [128, 128, 255]);
            // Paint at the same position so the comparison measures the crop alone.
            let contact = satellite_contacts::BuildingContact {
                pixel: [10, 10],
                ..*contact
            };
            let mut layer = empty_layer();
            paint_building(&assets.icons, &mut layer, contact);
            for dy in 0..20 {
                for dx in 0..20 {
                    let sx = origin[0] as usize + (dx * 24 + 12) / 20;
                    let sy = origin[1] as usize + (dy * 24 + 12) / 20;
                    let source = pixel(&assets.icons, sx, sy);
                    let expected = if source[3] == 0 {
                        [0; 4]
                    } else {
                        [
                            (u16::from(source[0]) * 128 / 255) as u8,
                            (u16::from(source[1]) * 128 / 255) as u8,
                            source[2],
                            source[3],
                        ]
                    };
                    assert_eq!(pixel(&layer, dx, dy), expected, "{label:#x} {dx},{dy}");
                }
            }
            rendered.push(layer.rgba8);
        }
        assert_ne!(positions[0], positions[1]);
        assert_ne!(rendered[0], rendered[1]);
    }
}
