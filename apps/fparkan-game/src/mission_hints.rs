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
    shown: bool,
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
            shown: true,
        });
        (&pending.sender, &pending.body)
    }

    pub(super) fn toggle_current(&mut self) {
        if let Some(message) = self.pending.as_mut() {
            message.shown = !message.shown;
        } else if let Some(message) = self.active.as_mut() {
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
                    shown: message.shown,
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
        let Some(config) = read_message_config(&vfs, mission)? else {
            return Ok(None);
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

fn read_message_config(vfs: &dyn Vfs, mission: &str) -> Result<Option<Arc<[u8]>>, String> {
    let path =
        audio::mission_sibling_path(mission, "messages.cfg").map_err(|error| error.to_string())?;
    match vfs.read(&path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(VfsError::NotFound(_)) => Ok(None),
        Err(error) => Err(error.to_string()),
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

    fn fixture_path(path: &str) -> fparkan_path::NormalizedPath {
        normalize_relative(path.as_bytes(), PathPolicy::StrictLegacy).unwrap()
    }

    fn fixture_file(vfs: &mut fparkan_vfs::MemoryVfs, path: &str, bytes: &[u8]) {
        vfs.insert(fixture_path(path), Arc::from(bytes));
    }

    #[test]
    fn mission_message_and_voice_paths_preserve_legacy_directories() {
        let mut vfs = fparkan_vfs::MemoryVfs::default();
        let root = b"object message\nmessage_index=14\ntext_resource=\"ROOT\"\nvoice_resource=\"ROOT\"\nend\n";
        let parent = b"object message\nmessage_index=14\ntext_resource=\"PARENT\"\nvoice_resource=\"PARENT\"\nend\n";
        let mission = b"object message\nmessage_index=14\ntext_resource=\"MISSION\"\nvoice_resource=\"MISSION\"\nend\n";
        fixture_file(&mut vfs, "messages.cfg", root);
        fixture_file(
            &mut vfs,
            "MISSIONS/CAMPAIGN/CAMPAIGN.00/messages.cfg",
            parent,
        );
        fixture_file(
            &mut vfs,
            "MISSIONS/CAMPAIGN/CAMPAIGN.00/Mission.01/messages.cfg",
            mission,
        );
        for input in [
            "MISSIONS/CAMPAIGN/CAMPAIGN.00/Mission.01/data.tma",
            r"MISSIONS\CAMPAIGN\CAMPAIGN.00\Mission.01\data.tma",
            r"MISSIONS/CAMPAIGN/CAMPAIGN.00/Mission.01\data.tma",
        ] {
            let args = super::super::Args::parse(&["--mission".into(), input.into()]).unwrap();
            assert_eq!(args.mission, input);
            let config = read_message_config(&vfs, &args.mission).unwrap().unwrap();
            let voice_cfg = audio::mission_sibling_path(
                audio::mission_cfg_path(&args.mission).unwrap().as_str(),
                "messages.cfg",
            )
            .unwrap();
            assert_eq!(
                voice_cfg.as_str(),
                "MISSIONS/CAMPAIGN/CAMPAIGN.00/Mission.01/messages.cfg"
            );
            let voice = vfs.read(&voice_cfg).unwrap();
            assert_eq!(&*config, mission);
            assert_eq!(&*voice, mission);
            assert_eq!(
                audio::message_symbol(&config, 14, "TEXT_RESOURCE")
                    .unwrap()
                    .as_deref(),
                Some("MISSION")
            );
            assert_eq!(
                audio::message_symbol(&voice, 14, "VOICE_RESOURCE")
                    .unwrap()
                    .as_deref(),
                Some("MISSION")
            );
        }
        assert_eq!(
            &*read_message_config(&vfs, "data.tma").unwrap().unwrap(),
            root
        );
        assert!(read_message_config(&vfs, r"missing\data.tma")
            .unwrap()
            .is_none());
        assert!(read_message_config(&vfs, r"MISSIONS\..\data.tma").is_err());
        assert!(audio::mission_cfg_path(r"MISSIONS\..\data.tma").is_err());
    }

    #[test]
    fn message_config_propagates_vfs_errors_other_than_absence() {
        let mut vfs = fparkan_vfs::MemoryVfs::default();
        fixture_file(&mut vfs, "mission/messages.cfg", b"first");
        fixture_file(&mut vfs, "MISSION/messages.cfg", b"second");
        assert!(read_message_config(&vfs, "mission/data.tma").is_err());
    }

    #[test]
    #[ignore = "requires installed GOG resources; set FPARKAN_GAME_ROOT"]
    fn gog_single_mission_message_paths_select_the_same_text_and_voice() {
        let root = std::env::var_os("FPARKAN_GAME_ROOT")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
        let senders = StringResources::open(&root.join("iron3d.dll")).expect("sender resources");
        let mut reference = None;
        for mission in [
            "MISSIONS/CAMPAIGN/CAMPAIGN.00/Mission.01/data.tma",
            r"MISSIONS\CAMPAIGN\CAMPAIGN.00\Mission.01\data.tma",
            r"MISSIONS/CAMPAIGN/CAMPAIGN.00/Mission.01\data.tma",
        ] {
            let resources = MessageResources::load(&root, mission)
                .expect("load message resources")
                .expect("mission messages exist");
            let cfg_path = audio::mission_cfg_path(mission).expect("mission config path");
            let voice_path = audio::mission_sibling_path(cfg_path.as_str(), "messages.cfg")
                .expect("voice config path");
            let voice_config = DirectoryVfs::new(&root)
                .read(&voice_path)
                .expect("voice config");
            let config = String::from_utf8_lossy(&resources.config);
            let catalog = String::from_utf8_lossy(&resources.catalog);
            let mut selected = Vec::new();
            for index in [11, 14] {
                let fields = audio::message_fields(&config, index).expect("message fields");
                let symbol =
                    audio::parse_cfg_value(fields.get("TEXT_RESOURCE").expect("text field"))
                        .expect("text symbol")
                        .to_ascii_uppercase();
                if index == 14 {
                    assert_eq!(symbol, "T01_H02");
                }
                let id = audio::config_objects(&catalog)
                    .find_map(|object| object.get(&symbol).and_then(|value| value.parse().ok()))
                    .expect("text resource ID");
                let body = resources.strings.get(id).expect("text resource");
                assert!(!body.trim().is_empty(), "empty message {index}");
                let sender_id = sender_resource_id(&fields);
                let sender = senders.get(sender_id).expect("sender resource");
                assert!(!sender.trim().is_empty(), "empty sender {index}");
                let voice = audio::message_symbol(&voice_config, index, "VOICE_RESOURCE")
                    .expect("parse voice field")
                    .expect("voice field");
                assert!(!voice.trim().is_empty(), "empty voice symbol {index}");
                selected.push((index, symbol, body, sender_id, sender, voice));
            }
            if let Some(expected) = &reference {
                assert!(&selected == expected, "message selection differs by path");
            } else {
                reference = Some(selected);
            }
        }
    }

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
    fn f2_toggles_the_latest_post_even_before_it_is_drawn() {
        let mut hints = MissionHints {
            messages: None,
            sender_strings: None,
            pager: None,
            overflow_hint: String::new(),
            range: EnvironmentGpuRange {
                range_index: 0,
                vertex_start: 0,
                vertex_capacity: 0,
                material_index: 0,
            },
            pending: None,
            active: Some(RenderedMessage {
                posted_ms: 1,
                bounds: [0.0; 4],
                extent: [0; 2],
                shown: true,
            }),
            outcome: None,
        };
        let posted = u32::MAX - 500;
        hints.enqueue(1, "sender".into(), "first".into(), posted);
        hints.toggle_current();
        let pending = hints.pending.as_ref().unwrap();
        assert_eq!(pending.index, 1);
        assert!(!pending.shown);
        assert_eq!(pending.posted_ms, posted);
        assert!(hints.active.as_ref().unwrap().shown);

        // A replacement is visible by default and starts its own lifetime.
        hints.enqueue(2, "sender".into(), "second".into(), posted.wrapping_add(10));
        let pending = hints.pending.as_ref().unwrap();
        assert_eq!(pending.index, 2);
        assert!(pending.shown);
        assert_eq!(pending.posted_ms, posted.wrapping_add(10));
        hints.toggle_current();
        hints.toggle_current();
        let pending = hints.pending.as_ref().unwrap();
        assert!(pending.shown);
        assert!(pager_visible(
            pending.posted_ms,
            pending.posted_ms.wrapping_add(19_999)
        ));
        assert!(!pager_visible(
            pending.posted_ms,
            pending.posted_ms.wrapping_add(20_000)
        ));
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
