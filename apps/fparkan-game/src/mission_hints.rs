use super::{
    append_environment_gradient_material, append_environment_range, audio, environment_vertex,
    quad_indices, screen_tl_quad_vertices_pixels, world_pipeline_state, DirectoryVfs,
    EnvironmentGpuRange, LegacyBlendMode, LegacyDepthMode, StaticPreviewScene, Vfs,
    VulkanSmokeRenderer, VulkanStaticMesh, VulkanStaticTexture,
};
use fparkan_assets::{mission_pager::MissionPager, RgbaImage};
use fparkan_path::{normalize_relative, PathPolicy};
use fparkan_platform_winit::text::{caption, StringResources};
use fparkan_runtime::MissionScriptOutcome;
use fparkan_vfs::VfsError;
use std::{path::Path, sync::Arc};

const WIDTH: u16 = 640;
const HEIGHT: u16 = 384;
const UV: [[f32; 2]; 4] = [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]];
const PAGER_DURATION_MS: u32 = 20_000;
const CENTRAL_COMPUTER: u32 = 0x605;
const INSTRUCTOR: u32 = 0x0bf1;
const INFORMATION_SYSTEM: u32 = 0x1846;

pub(super) struct MissionHints {
    messages: Option<MessageResources>,
    sender_strings: Option<StringResources>,
    pager: Option<MissionPager>,
    overflow_hint: String,
    range: EnvironmentGpuRange,
    pending: Option<PagerMessage>,
    active: Option<RenderedMessage>,
    outcome: Option<(MissionScriptOutcome, u32)>,
}

struct PagerMessage {
    index: u32,
    sender: String,
    body: String,
    posted_ms: u32,
}

struct RenderedMessage {
    posted_ms: u32,
    bounds: [f32; 4],
    extent: [u32; 2],
    shown: bool,
}

impl RenderedMessage {
    fn visible(&self, clock: u32) -> bool {
        self.shown && pager_visible(self.posted_ms, clock)
    }
}

struct MessageResources {
    config: Arc<[u8]>,
    catalog: Arc<[u8]>,
    strings: StringResources,
}

impl MissionHints {
    pub(super) fn range_index(&self) -> usize {
        self.range.range_index
    }

    pub(super) fn load(
        root: &Path,
        mission: &str,
        preview: &mut StaticPreviewScene,
    ) -> Result<Self, String> {
        let messages = MessageResources::load(root, mission).unwrap_or_else(|error| {
            eprintln!("sim_coverage mission_text_unavailable=1 reason={error}");
            None
        });
        let sender_strings = match StringResources::open(&root.join("iron3d.dll")) {
            Ok(strings) => Some(strings),
            Err(error) => {
                eprintln!("sim_coverage mission_text_unavailable=1 resource=iron3d.dll field=sender reason={error}");
                None
            }
        };
        let overflow_hint = sender_strings
            .as_ref()
            .and_then(|strings| strings.get(0x1840))
            .map(|text| text.replace("%s", "F1"))
            .unwrap_or_default();
        let pager = MissionPager::load(&DirectoryVfs::new(root))
            .map(Some)
            .unwrap_or_else(|error| {
                eprintln!("sim_coverage mission_text_unavailable=1 reason={error}");
                None
            });
        eprintln!("sim_coverage mission_outcome_display_approx=1");
        let material = append_environment_gradient_material(&mut preview.materials)?;
        preview.materials[material].screen_tl = true;
        preview.materials[material].sky_far_depth = false;
        preview.materials[material].texture =
            texture(vec![0; usize::from(WIDTH) * usize::from(HEIGHT) * 4]);
        let range = append_environment_range(
            &mut preview.mesh,
            material,
            vec![environment_vertex([0.0; 3], [1.0; 3], [0.0; 2]); 4],
            quad_indices(1)?,
            world_pipeline_state(LegacyBlendMode::SourceAlpha, LegacyDepthMode::Disabled),
        )?;
        // Keep the degenerate reservation until the renderer receives live caption vertices.
        Ok(Self {
            messages,
            sender_strings,
            pager,
            overflow_hint,
            range,
            pending: None,
            active: None,
            outcome: None,
        })
    }

    pub(super) fn post(&mut self, index: u32, clock: u32) -> Result<(&str, &str), String> {
        let messages = self
            .messages
            .as_ref()
            .ok_or("missing mission message resources")?;
        let config = String::from_utf8_lossy(&messages.config);
        let fields = audio::message_fields(&config, index)
            .ok_or_else(|| format!("missing message {index}"))?;
        let resource = fields
            .get("TEXT_RESOURCE")
            .ok_or_else(|| format!("missing TEXT_RESOURCE for message {index}"))?;
        let symbol = audio::parse_cfg_value(resource)?.to_ascii_uppercase();
        let text = String::from_utf8_lossy(&messages.catalog);
        let id = audio::config_objects(&text)
            .find_map(|object| object.get(&symbol).and_then(|value| value.parse().ok()))
            .ok_or_else(|| format!("missing string ID for {symbol}"))?;
        let body = messages
            .strings
            .get(id)
            .filter(|text| !text.trim().is_empty())
            .ok_or_else(|| format!("missing string {id} for {symbol}"))?;
        let sender_id = sender_resource_id(&fields);
        let sender = self
            .sender_strings
            .as_ref()
            .and_then(|strings| strings.get(sender_id));
        if sender.is_none() {
            eprintln!("sim_coverage mission_text_unavailable=1 sender={sender_id} index={index}");
        }
        Ok(self.enqueue(index, sender.unwrap_or_default(), body, clock))
    }

    pub(super) fn post_computer(&mut self, id: u32, clock: u32) -> Result<(&str, &str), String> {
        let strings = self
            .sender_strings
            .as_ref()
            .ok_or("missing iron3d.dll strings")?;
        let sender = strings
            .get(CENTRAL_COMPUTER)
            .ok_or("missing central computer caption")?;
        let body = strings
            .get(id)
            .ok_or_else(|| format!("missing iron3d.dll string {id:#06x}"))?;
        Ok(self.enqueue(id, sender, body, clock))
    }

    fn enqueue(&mut self, index: u32, sender: String, body: String, clock: u32) -> (&str, &str) {
        let pending = self.pending.insert(PagerMessage {
            index,
            sender,
            body,
            posted_ms: clock,
        });
        (&pending.sender, &pending.body)
    }

    pub(super) fn toggle_current(&mut self) {
        if let Some(message) = self.active.as_mut() {
            message.shown = !message.shown;
        }
    }

    pub(super) fn draw(
        &mut self,
        renderer: &mut VulkanSmokeRenderer,
        mesh: &mut VulkanStaticMesh,
        clock: u32,
        viewport: [f32; 2],
        outcome: MissionScriptOutcome,
    ) -> Result<(), String> {
        if let Some(body) = outcome_text(outcome) {
            let occupied =
                if let Some((_, height)) = self.outcome.filter(|&(last, _)| last == outcome) {
                    height
                } else {
                    let (height, rgba) = caption(body, WIDTH, HEIGHT)?;
                    renderer
                        .update_material_texture(self.range.material_index, 0, &texture(rgba))
                        .map_err(|error| error.to_string())?;
                    self.outcome = Some((outcome, height));
                    self.active = None;
                    self.pending = None;
                    eprintln!("mission_outcome_text outcome={outcome:?} queue_time_ms={clock}");
                    height
                };
            self.place_caption(mesh, viewport, occupied);
            return renderer
                .set_draw_range_index_count(self.range.range_index, 6)
                .map_err(|error| error.to_string());
        }
        self.outcome = None;
        if let (Some(message), Some(pager)) = (self.pending.take(), &self.pager) {
            self.active = None;
            if pager_visible(message.posted_ms, clock) {
                let index = message.index;
                let (extent, bounds, texture) = match pager
                    .paint(&message.sender, &message.body, &self.overflow_hint)
                    .and_then(|(image, bounds)| {
                        Ok(([image.width, image.height], bounds, panel_texture(image)?))
                    }) {
                    Ok(caption) => caption,
                    Err(error) => {
                        eprintln!(
                            "sim_coverage mission_text_unavailable=1 index={index} reason={error}"
                        );
                        return renderer
                            .set_draw_range_index_count(self.range.range_index, 0)
                            .map_err(|error| error.to_string());
                    }
                };
                renderer
                    .update_material_texture(self.range.material_index, 0, &texture)
                    .map_err(|error| error.to_string())?;
                let posted_ms = message.posted_ms;
                self.active = Some(RenderedMessage {
                    posted_ms,
                    bounds,
                    extent,
                    shown: true,
                });
                eprintln!(
                    "mission_text index={index} queue_time_ms={posted_ms} duration_ms={PAGER_DURATION_MS}"
                );
            }
        }
        self.active = self
            .active
            .take()
            .filter(|message| pager_visible(message.posted_ms, clock));
        let current = self
            .active
            .as_ref()
            .filter(|message| message.visible(clock));
        if let Some(message) = current {
            let [x, y, w, h] = message.bounds;
            let [scale_x, scale_y] = [viewport[0] / 640.0, viewport[1] / 480.0];
            let [u, v] = [
                message.extent[0] as f32 / f32::from(WIDTH),
                message.extent[1] as f32 / f32::from(HEIGHT),
            ];
            let vertices = screen_tl_quad_vertices_pixels(
                [(x + w * 0.5) * scale_x, (y + h * 0.5) * scale_y],
                w * scale_x * 0.5,
                h * scale_y * 0.5,
                viewport,
                [1.0; 3],
                1.0,
                [[0.0, 0.0], [0.0, v], [u, v], [u, 0.0]],
            );
            mesh.vertices[self.range.vertex_start..self.range.vertex_start + vertices.len()]
                .copy_from_slice(&vertices);
        }
        renderer
            .set_draw_range_index_count(
                self.range.range_index,
                if current.is_some() { 6 } else { 0 },
            )
            .map_err(|error| error.to_string())
    }

    fn place_caption(&self, mesh: &mut VulkanStaticMesh, viewport: [f32; 2], occupied: u32) {
        let scale = ((viewport[0] - 32.0) / f32::from(WIDTH)).clamp(0.01, 1.0);
        let [width, height] = [f32::from(WIDTH) * scale, occupied as f32 * scale];
        let mut uv = UV;
        uv[1][1] = occupied as f32 / f32::from(HEIGHT);
        uv[2][1] = uv[1][1];
        let vertices = screen_tl_quad_vertices_pixels(
            [viewport[0] * 0.5, 16.0 + height * 0.5],
            width * 0.5,
            height * 0.5,
            viewport,
            [1.0; 3],
            1.0,
            uv,
        );
        mesh.vertices[self.range.vertex_start..self.range.vertex_start + vertices.len()]
            .copy_from_slice(&vertices);
    }
}

impl MessageResources {
    fn load(root: &Path, mission: &str) -> Result<Option<Self>, String> {
        let vfs = DirectoryVfs::new(root);
        let path = mission.rsplit_once('/').map_or_else(
            || "messages.cfg".into(),
            |(dir, _)| format!("{dir}/messages.cfg"),
        );
        let config = match vfs.read(
            &normalize_relative(path.as_bytes(), PathPolicy::StrictLegacy)
                .map_err(|error| error.to_string())?,
        ) {
            Ok(bytes) => bytes,
            Err(VfsError::NotFound(_)) => return Ok(None),
            Err(error) => return Err(error.to_string()),
        };
        let catalog_path =
            normalize_relative(b"DATA/TextRes.cfg", PathPolicy::StrictLegacy).unwrap();
        let catalog = vfs.read(&catalog_path).map_err(|error| error.to_string())?;
        let text = String::from_utf8_lossy(&catalog);
        let library = audio::config_objects(&text)
            .find_map(|object| object.get("LIBRARY").copied())
            .ok_or_else(|| "missing text resource library".to_owned())?;
        let library = audio::parse_cfg_value(library)?;
        let library = normalize_relative(library.as_bytes(), PathPolicy::StrictLegacy)
            .map_err(|error| error.to_string())?;
        let strings = StringResources::open(&root.join(library.as_str()))?;
        eprintln!("sim_coverage mission_text_display_approx=1");
        Ok(Some(Self {
            config,
            catalog,
            strings,
        }))
    }
}

fn sender_resource_id(fields: &std::collections::BTreeMap<String, &str>) -> u32 {
    if fields.contains_key("INFO_SYSTEM") {
        INFORMATION_SYSTEM
    } else {
        INSTRUCTOR
    }
}

fn pager_visible(posted_ms: u32, clock: u32) -> bool {
    clock.wrapping_sub(posted_ms) < PAGER_DURATION_MS
}

fn outcome_text(outcome: MissionScriptOutcome) -> Option<&'static str> {
    // shortcut: use the caption panel until the native result dialog and its controls are reproduced.
    match outcome {
        MissionScriptOutcome::Active => None,
        MissionScriptOutcome::Completed => Some("Миссия выполнена"),
        MissionScriptOutcome::Failed => Some("Миссия не выполнена"),
    }
}

fn texture(rgba8: Vec<u8>) -> VulkanStaticTexture {
    VulkanStaticTexture {
        width: u32::from(WIDTH),
        height: u32::from(HEIGHT),
        rgba8,
        mip_levels: Vec::new(),
    }
}

fn panel_texture(panel: RgbaImage) -> Result<VulkanStaticTexture, String> {
    if panel.width > u32::from(WIDTH) || panel.height > u32::from(HEIGHT) {
        return Err("mission pager exceeds its texture extent".into());
    }
    let row_len = panel.width as usize * 4;
    let stride = usize::from(WIDTH) * 4;
    let mut rgba8 = vec![0; stride * usize::from(HEIGHT)];
    for (src, dst) in panel
        .rgba8
        .chunks_exact(row_len)
        .zip(rgba8.chunks_exact_mut(stride))
    {
        dst[..row_len].copy_from_slice(src);
    }
    Ok(texture(rgba8))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn information_sender_is_selected_by_the_presence_of_the_field() {
        let config = "object first\nmessage_index=1\nend\n\
                      object second\nmessage_index=2\ninfo_system=false\nend\n";
        assert_eq!(
            sender_resource_id(&audio::message_fields(config, 1).unwrap()),
            INSTRUCTOR
        );
        assert_eq!(
            sender_resource_id(&audio::message_fields(config, 2).unwrap()),
            INFORMATION_SYSTEM
        );
    }

    #[test]
    fn pager_expires_twenty_seconds_after_posting_across_clock_wrap() {
        let posted = u32::MAX - 500;
        assert!(pager_visible(posted, posted));
        assert!(pager_visible(posted, posted.wrapping_add(19_999)));
        assert!(!pager_visible(posted, posted.wrapping_add(20_000)));
    }

    #[test]
    fn toggled_message_keeps_its_original_expiry() {
        let mut message = RenderedMessage {
            posted_ms: 10,
            bounds: [230.0, 0.0, 182.0, 60.0],
            extent: [228, 75],
            shown: true,
        };
        assert!(message.visible(15));
        message.shown = false;
        assert!(!message.visible(17));
        message.shown = true;
        assert!(message.visible(20_009));
        assert!(!message.visible(20_010));
    }

    #[test]
    fn outcome_captions_only_show_for_terminal_states() {
        assert!(outcome_text(MissionScriptOutcome::Active).is_none());
        let victory = outcome_text(MissionScriptOutcome::Completed).unwrap();
        let defeat = outcome_text(MissionScriptOutcome::Failed).unwrap();
        assert_ne!(victory, defeat);
        for text in [victory, defeat] {
            let (height, rgba) = caption(text, WIDTH, HEIGHT).unwrap();
            assert!(height > 24);
            assert!(rgba.chunks_exact(4).any(|pixel| pixel[0] != 0));
        }
    }
}
