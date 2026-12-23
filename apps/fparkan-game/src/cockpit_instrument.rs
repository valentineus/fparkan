//! The cockpit instruments use live unit meshes and the original HUD resources.

use super::{
    append_static_preview_component,
    live_factory_scene::SceneOffsets,
    live_root_pose,
    mission_overlay::{add_overlay_sprite, overlay_texture},
    native_msh_cull_mode, native_msh_handedness, static_preview_component_materials, DirectoryVfs,
    DynamicComponentGeometry, EnvironmentGpuRange, LegacyBlendMode, LegacyDepthMode,
    LegacyIron3dEulerTransform, MaterialAnimationBinding, ModelAsset, ModelMaterialStyle,
    NodePoseBuffer, StaticPreviewScene, VulkanNodePose, VulkanSmokeRenderer, VulkanStaticMaterial,
    VulkanStaticMesh, WorldSnapshot,
};
use fparkan_assets::cockpit_instrument::{Images, Readout, Side};
use fparkan_assets::MissionAssets;
use fparkan_platform_winit::text::StringResources;
use fparkan_render::cockpit_lighting::{lamps, LIGHTING_FLOOR};
use fparkan_render_vulkan::{
    project_instrument_msh, VulkanDirectionalLight, VulkanModelPreview, VulkanPreviewCamera,
    VulkanPreviewViewport, VULKAN_DIRECTIONAL_LIGHT_COUNT,
};
use fparkan_runtime::{
    cockpit_instruments::{
        instrument_asset_bounds, instrument_distance, instrument_node_states, instrument_readout,
        instrument_sphere, InstrumentReadout, InstrumentStatus,
    },
    loaded_mission_assets, loaded_mission_object_drafts, Engine, MissionObjectDraft,
    StartingCockpit,
};
use fparkan_world::{ObjectHandle, TransformState};
use fparkan_x87::{
    iron3d::{
        init_sine,
        instrument::{
            init_axis_x_44eb0, init_axis_y_44ed0, init_inverse_sine_41280, instrument_rect_412a0,
            InstrumentPose, PoseInput, PoseSource,
        },
    },
    X87Stack,
};
use std::{collections::HashMap, ops::Range, path::Path, sync::Arc};

pub(super) struct CockpitInstrument {
    images: Images,
    strings: StringResources,
    panels: [Panel; 2],
    models: Vec<InstrumentModel>,
    active_models: [Option<usize>; 2],
    initialized: bool,
    axis_x: [u32; 3],
    axis_y: [u32; 3],
    inverse_sine: u32,
    stack: X87Stack,
    errno: u32,
    pose_logged: [bool; 2],
    rect_logged: [bool; 2],
}

struct Panel {
    side: Side,
    bezel: EnvironmentGpuRange,
    displayed: Option<PanelReadout>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct PanelReadout {
    unit: InstrumentReadout,
    distance: Option<u32>,
}

pub(super) struct InstrumentModel {
    bounds: Option<([f32; 3], f32)>,
    ranges: Range<usize>,
    draws: Vec<ModelDraw>,
    components: Vec<ModelComponent>,
}

type NodeStates = HashMap<(usize, usize), Option<u32>>;

struct ModelDraw {
    count: u32,
    slot: Option<((usize, usize), u32)>,
}

impl ModelDraw {
    fn active_count(&self, states: Option<&NodeStates>) -> u32 {
        let visible = states.is_some_and(|states| {
            self.slot.is_none_or(|(node, stage)| {
                states.get(&node).copied().unwrap_or(Some(0)) == Some(stage)
            })
        });
        if visible {
            self.count
        } else {
            0
        }
    }
}

#[cfg(test)]
#[test]
fn instrument_switches_to_the_current_node_stage_and_hides_detached_parts() {
    let node = (3, 7);
    let intact = ModelDraw {
        count: 9,
        slot: Some((node, 0)),
    };
    let damaged = ModelDraw {
        count: 12,
        slot: Some((node, 1)),
    };
    let mut states = NodeStates::new();
    let counts =
        |states: Option<&NodeStates>| [intact.active_count(states), damaged.active_count(states)];
    assert_eq!(counts(Some(&states)), [9, 0]);
    states.insert(node, Some(1));
    assert_eq!(counts(Some(&states)), [0, 12]);
    states.insert(node, None);
    assert_eq!(counts(Some(&states)), [0, 0]);
    assert_eq!(counts(None), [0, 0]);
}

struct ModelComponent {
    index: usize,
    model: Arc<ModelAsset>,
    vertices: Range<usize>,
}

pub(super) struct LiveModels<'a> {
    pub mesh: &'a mut VulkanStaticMesh,
    pub poses: &'a [Vec<Option<NodePoseBuffer>>],
    pub mounts: &'a [Vec<Option<VulkanNodePose>>],
}

impl CockpitInstrument {
    pub(super) fn load(
        root: &Path,
        engine: &Engine,
        scene: &mut StaticPreviewScene,
    ) -> Result<Self, String> {
        let images = Images::load(&DirectoryVfs::new(root))?;
        let strings = StringResources::open(&root.join("iron3d.dll"))?;
        let panels = [
            Panel::load(scene, &images, Side::Left)?,
            Panel::load(scene, &images, Side::Right)?,
        ];
        let assets = loaded_mission_assets(engine).ok_or("instrument has no mission assets")?;
        let drafts =
            loaded_mission_object_drafts(engine).ok_or("instrument has no mission drafts")?;
        let models = InstrumentModel::prepare_objects(
            assets,
            drafts.iter().enumerate(),
            &scene.dynamic_component_geometry,
            LiveModels {
                mesh: &mut scene.mesh,
                poses: &scene.component_pose_buffers,
                mounts: &scene.component_mount_poses,
            },
            &mut scene.materials,
            &mut scene.material_animations,
        )?;
        let mut axis_x = [0; 3];
        let mut axis_y = [0; 3];
        init_axis_x_44eb0(&mut axis_x);
        init_axis_y_44ed0(&mut axis_y);
        let mut sine = 0.0;
        let mut stack = X87Stack::EMPTY;
        init_sine(&mut sine);
        let inverse_sine = init_inverse_sine_41280(&mut stack, sine.to_bits());
        Ok(Self {
            images,
            strings,
            panels,
            models,
            active_models: [None; 2],
            initialized: false,
            axis_x,
            axis_y,
            inverse_sine,
            stack,
            errno: 0,
            pose_logged: [false; 2],
            rect_logged: [false; 2],
        })
    }

    pub(super) fn model_count(&self) -> usize {
        self.models.len()
    }

    pub(super) fn extend_models(&mut self, models: Vec<InstrumentModel>) {
        self.models.extend(models);
    }

    pub(super) fn ranges(&self) -> impl Iterator<Item = usize> + '_ {
        self.panels
            .iter()
            .map(|panel| panel.bezel.range_index)
            .chain(self.models.iter().flat_map(InstrumentModel::ranges))
    }

    pub(super) fn draw(
        &mut self,
        renderer: &mut VulkanSmokeRenderer,
        live: Option<(&Engine, StartingCockpit, &WorldSnapshot)>,
        selected: Option<ObjectHandle>,
        mut live_models: LiveModels<'_>,
    ) -> Result<[Option<VulkanModelPreview>; 2], String> {
        if !self.initialized {
            for model in &self.models {
                model.show_states(renderer, None)?;
            }
            self.initialized = true;
        }
        let mut views = [None, None];
        let mut active = [None; 2];
        let sphere = |engine, subject, object_index| {
            let model = self.models.get(object_index)?;
            instrument_sphere(engine, subject, object_index, model.bounds)
        };
        for (index, panel) in self.panels.iter_mut().enumerate() {
            let mut model_pose = None;
            let mut view_error = None;
            let rect = if live.is_some() {
                let mode = renderer.display_mode()?;
                let observing = panel.side == Side::Left;
                let rect = instrument_rect_412a0(&mut self.stack, mode, u32::from(!observing));
                if !self.rect_logged[index] {
                    let side = if observing { "left" } else { "right" };
                    eprintln!("ngi32_coverage instrument_rect side={side} mode={mode:08x?} rect={rect:08x?} status={:08x}", self.stack.status);
                    self.rect_logged[index] = true;
                }
                Some(rect)
            } else {
                None
            };
            let reading = live.and_then(|(engine, cockpit, snapshot)| {
                let observing = panel.side == Side::Left;
                let subject = if observing {
                    selected.filter(|&target| target != cockpit.handle)?
                } else {
                    cockpit.handle
                };
                let unit = instrument_readout(engine, cockpit, subject)?;
                let subject_sphere = sphere(engine, subject, unit.object_index);
                let observer = if observing {
                    sphere(engine, cockpit.handle, cockpit.object_index)
                } else {
                    None
                };
                let centers = subject_sphere.zip(observer);
                let distance = if observing {
                    centers
                        .and_then(|((center, _), (origin, _))| instrument_distance(origin, center))
                } else {
                    None
                };
                views[index] = (|| {
                    let (center, radius) = subject_sphere?;
                    let pose = live_root_pose(subject, snapshot)?;
                    model_pose = Some((engine, subject, pose));
                    let orientation_radians = pose.orientation.map(f32::from_bits);
                    let model = self.models.get(unit.object_index)?;
                    if model.ranges.is_empty() {
                        return None;
                    }
                    let matrix;
                    let source = if observing {
                        let (origin, _) = observer?;
                        let Some(kind) = unit.native_kind else {
                            view_error = Some("iron3d.dll RVA 0x412a0: missing observed object class from slot +0x2c".to_string());
                            return None;
                        };
                        PoseSource::Other { origin: origin.map(f32::to_bits), kind }
                    } else {
                        let orientation = LegacyIron3dEulerTransform {
                            translation: pose.position.map(f32::from_bits),
                            orientation_radians,
                        };
                        matrix = orientation.try_row_major()?.map(f32::to_bits);
                        PoseSource::Same(&matrix)
                    };
                    let result = renderer.instrument_pose(
                        PoseInput {
                            source,
                            center: center.map(f32::to_bits),
                            radius: radius.to_bits(),
                            inverse: self.inverse_sine,
                            axis_x: self.axis_x,
                            axis_y: self.axis_y,
                        },
                        &mut self.stack,
                        &mut self.errno,
                        if observing { "left" } else { "right" },
                        unit.native_kind,
                        &mut self.pose_logged[index],
                    );
                    let pose = match result {
                        Ok(pose) => pose?,
                        Err(error) => {
                            view_error = Some(error);
                            return None;
                        }
                    };
                    model.view(panel.side, rect?, pose, orientation_radians)
                })();
                if views[index].is_some() {
                    active[index] = Some(unit.object_index);
                }
                Some(PanelReadout { unit, distance })
            });
            if let Some(error) = view_error {
                return Err(error);
            }
            panel.draw(
                renderer,
                &self.images,
                &self.strings,
                live.is_some(),
                reading,
            )?;
            if let (Some(object), Some((engine, subject, pose))) = (active[index], model_pose) {
                let model = &self.models[object];
                model.update_geometry(&mut live_models, object, pose)?;
                let states = instrument_node_states(engine, subject).collect();
                model.show_states(renderer, Some(&states))?;
            }
        }
        for previous in self.active_models.into_iter().flatten() {
            if !active.contains(&Some(previous)) {
                self.models[previous].show_states(renderer, None)?;
            }
        }
        self.active_models = active;
        Ok(views)
    }
}

impl Panel {
    fn load(scene: &mut StaticPreviewScene, images: &Images, side: Side) -> Result<Self, String> {
        let bezel = add_overlay_sprite(
            scene,
            images.paint(side, None)?,
            side.frame(),
            [1.0; 3],
            1.0,
        )?;
        Ok(Self {
            side,
            bezel,
            displayed: None,
        })
    }

    fn draw(
        &mut self,
        renderer: &mut VulkanSmokeRenderer,
        images: &Images,
        strings: &StringResources,
        visible: bool,
        reading: Option<PanelReadout>,
    ) -> Result<(), String> {
        renderer
            .set_draw_range_index_count(self.bezel.range_index, if visible { 6 } else { 0 })
            .map_err(|error| error.to_string())?;
        if !visible || self.displayed == reading {
            return Ok(());
        }
        let name = reading
            .and_then(|value| value.unit.object)
            .map_or_else(String::new, |object| {
                let name = strings.get(object.name_label).unwrap_or_default();
                if let Some((prefix, serial)) = object.callsign {
                    let prefix: String = prefix.into_iter().collect();
                    format!("{prefix}-{serial} {name}")
                } else {
                    name
                }
            });
        let status = reading.and_then(|value| match value.unit.status? {
            InstrumentStatus::Order(label) => {
                Some((format!("[{}]", strings.get(label)?), [255; 3]))
            }
            InstrumentStatus::Dangerous => Some((strings.get(0x186f)?, [200, 0, 0])),
        });
        let distance = reading.and_then(|value| value.distance).map(|distance| {
            let metres = strings.get(0x1822).unwrap_or_default();
            format!("{distance} {metres}")
        });
        let image = images.paint(
            self.side,
            reading.map(|value| Readout {
                name: &name,
                status: status.as_ref().map(|(label, tint)| (label.as_str(), *tint)),
                distance: distance.as_deref(),
                durability: value
                    .unit
                    .object
                    .and_then(|object| object.durability_percent),
                energy: value.unit.energy_percent,
                shield: value.unit.shield,
            }),
        )?;
        renderer
            .update_material_texture(self.bezel.material_index, 0, &overlay_texture(image))
            .map_err(|error| error.to_string())?;
        self.displayed = reading;
        Ok(())
    }
}

impl InstrumentModel {
    pub(super) fn ranges(&self) -> Range<usize> {
        self.ranges.clone()
    }

    pub(super) fn prepare_objects<'a>(
        assets: &MissionAssets,
        mut objects: impl Iterator<Item = (usize, &'a MissionObjectDraft)>,
        geometry: &[Vec<Option<DynamicComponentGeometry>>],
        live: LiveModels<'_>,
        materials: &mut Vec<VulkanStaticMaterial>,
        animations: &mut Vec<MaterialAnimationBinding>,
    ) -> Result<Vec<Self>, String> {
        let mut models = Vec::with_capacity(geometry.len());
        for (local, components) in geometry.iter().enumerate() {
            let (asset_row, draft) = objects.next().ok_or("missing instrument draft")?;
            let start = live.mesh.draw_ranges.len();
            let mut draws = Vec::new();
            let mut projected = Vec::new();
            for (index, component) in components.iter().enumerate() {
                let Some(component) = component else { continue };
                let (mut mesh, stages) = project_instrument_msh(
                    &component.model,
                    component.root_transform,
                    component.owner_scale,
                    live.poses[local][index].as_ref(),
                    live.mounts[local][index],
                )
                .map_err(|error| format!("project instrument mesh {asset_row}:{index}: {error}"))?;
                if mesh.draw_ranges.is_empty() {
                    continue;
                }
                let handedness =
                    native_msh_handedness(component.root_transform, component.owner_scale);
                let first_draw = draws.len();
                for range in &mut mesh.draw_ranges {
                    range.lightmap_index = u8::MAX;
                    range.pipeline_state.blend = LegacyBlendMode::Opaque;
                    range.pipeline_state.depth = LegacyDepthMode::TestWrite;
                    range.pipeline_state.alpha_test = false;
                    range.pipeline_state.cull = native_msh_cull_mode(range.batch_flags, handedness);
                    draws.push(ModelDraw {
                        count: range.index_count,
                        slot: None,
                    });
                }
                for stage in stages {
                    for draw in
                        &mut draws[first_draw + stage.ranges.start..first_draw + stage.ranges.end]
                    {
                        draw.slot = Some(((index, stage.node), u32::from(stage.stage)));
                    }
                }
                let visuals = assets.visuals_for_object(asset_row);
                let visual = visuals
                    .get(index)
                    .and_then(|&id| assets.visual_by_id(id))
                    .ok_or_else(|| format!("instrument has no visual for {asset_row}:{index}"))?;
                let selectors = static_preview_component_materials(
                    assets,
                    visual,
                    &mesh,
                    None,
                    materials,
                    animations,
                    ModelMaterialStyle::Instrument,
                )?;
                let first = live.mesh.vertices.len();
                append_static_preview_component(live.mesh, mesh, &selectors, Some(animations))?;
                projected.push(ModelComponent {
                    index,
                    model: component.model.clone(),
                    vertices: first..live.mesh.vertices.len(),
                });
            }
            let ranges = start..live.mesh.draw_ranges.len();
            models.push(Self {
                bounds: instrument_asset_bounds(assets, draft, asset_row),
                ranges,
                draws,
                components: projected,
            });
        }
        Ok(models)
    }

    pub(super) fn offset_geometry(&mut self, offsets: SceneOffsets) {
        offsets.ranges(&mut self.ranges);
        for component in &mut self.components {
            offsets.vertices(&mut component.vertices);
        }
    }

    fn update_geometry(
        &self,
        scene: &mut LiveModels<'_>,
        object: usize,
        pose: TransformState,
    ) -> Result<(), String> {
        let transform = LegacyIron3dEulerTransform {
            translation: pose.position.map(f32::from_bits),
            orientation_radians: pose.orientation.map(f32::from_bits),
        };
        let scale = pose.scale.map(f32::from_bits);
        for component in &self.components {
            let index = component.index;
            let (preview, _) = project_instrument_msh(
                &component.model,
                transform,
                scale,
                scene.poses[object][index].as_ref(),
                scene.mounts[object][index],
            )
            .map_err(|error| format!("update instrument mesh {object}:{index}: {error}"))?;
            if preview.vertices.len() != component.vertices.len() {
                return Err(format!(
                    "instrument mesh {object}:{index} changed vertex count"
                ));
            }
            scene.mesh.vertices[component.vertices.clone()].copy_from_slice(&preview.vertices);
        }
        Ok(())
    }

    fn show_states(
        &self,
        renderer: &mut VulkanSmokeRenderer,
        states: Option<&NodeStates>,
    ) -> Result<(), String> {
        for (range, draw) in self.ranges.clone().zip(&self.draws) {
            renderer
                .set_draw_range_index_count(range, draw.active_count(states))
                .map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    fn view(
        &self,
        side: Side,
        rect: [u32; 4],
        pose: InstrumentPose,
        orientation_radians: [f32; 3],
    ) -> Option<VulkanModelPreview> {
        let eye = [pose.matrix[3], pose.matrix[7], pose.matrix[11]].map(f32::from_bits);
        let camera = VulkanPreviewCamera::Instrument {
            side: usize::from(side == Side::Right),
            matrix: pose.matrix,
            fov: pose.fov,
        };
        let mut lights = [VulkanDirectionalLight::default(); VULKAN_DIRECTIONAL_LIGHT_COUNT];
        for (light, (direction, intensity)) in lights.iter_mut().zip(lamps(orientation_radians)?) {
            *light = VulkanDirectionalLight {
                direction,
                rgb: [intensity; 3],
                active: true,
                specular_enabled: false,
                preserve_direction_length: true,
                ..VulkanDirectionalLight::default()
            };
        }
        Some(VulkanModelPreview {
            ranges: self.ranges.clone(),
            draw_before: None,
            viewport: VulkanPreviewViewport::Pixels(rect),
            camera,
            eye,
            lights,
            lighting_floor: Some(LIGHTING_FLOOR),
        })
    }
}

#[cfg(test)]
#[test]
fn targeter_projection_and_lighting_are_shared_by_both_panels() {
    use fparkan_x87::iron3d::instrument::pose_412a0;

    let model = InstrumentModel {
        bounds: None,
        ranges: 0..1,
        draws: Vec::new(),
        components: Vec::new(),
    };
    let mut sine = 0.0;
    let mut stack = X87Stack::EMPTY;
    init_sine(&mut sine);
    let inverse = init_inverse_sine_41280(&mut stack, sine.to_bits());
    let mut errno = 0;
    let mut cell = 0;
    let mut mxcsr = 0x1f80;
    let mut axis_x = [0; 3];
    let mut axis_y = [0; 3];
    init_axis_x_44eb0(&mut axis_x);
    init_axis_y_44ed0(&mut axis_y);
    let matrix = LegacyIron3dEulerTransform {
        translation: [0.0; 3],
        orientation_radians: [0.0; 3],
    }
    .try_row_major()
    .unwrap()
    .map(f32::to_bits);
    let mut dispatch = [0; 197];
    dispatch[0x98 / 4] = 0x1001_df50;
    let mut mode = [0; 6];
    fparkan_x87::services::set_dimensions(&mut stack, &mut mode, 800, 600, 32);
    for (side, expected_rect) in [
        (Side::Left, [11, 394, 171, 554]),
        (Side::Right, [629, 394, 789, 554]),
    ] {
        let rect = instrument_rect_412a0(&mut stack, &mode, u32::from(side == Side::Right));
        assert_eq!(rect, expected_rect);
        let pose = pose_412a0(
            &mut stack,
            &mut errno,
            &mut mxcsr,
            &mut cell,
            &dispatch,
            PoseInput {
                source: PoseSource::Same(&matrix),
                center: [0; 3],
                radius: 0x40000000,
                inverse,
                axis_x,
                axis_y,
            },
            || Some([0x3f000000, 0x442f0000]),
        )
        .unwrap()
        .unwrap();
        assert_eq!(pose.distance, 0x40800000);
        assert_eq!(pose.fov, 0x3fa78d36);
        assert_eq!(pose.forward, [0, 0x3f800000, 0]);
        assert_eq!(
            pose.matrix,
            [
                0, 0xbf7ff800, 0, 0, 0x3f800000, 0, 0x80000000, 0xc0800000, 0, 0, 0x3f7ff800, 0, 0,
                0, 0, 0x3f800000,
            ]
        );
        let expected_camera = VulkanPreviewCamera::Instrument {
            side: usize::from(side == Side::Right),
            matrix: pose.matrix,
            fov: pose.fov,
        };
        let view = model.view(side, rect, pose, [0.0; 3]).unwrap();
        assert_eq!(view.viewport, VulkanPreviewViewport::Pixels(expected_rect));
        assert_eq!(view.camera, expected_camera);
        assert_eq!(view.eye.map(f32::to_bits), [0, 0xc0800000, 0]);
        assert!(view
            .lights
            .iter()
            .all(|light| light.active && !light.specular_enabled));
        assert_eq!(view.lighting_floor, Some(LIGHTING_FLOOR));
        if side == Side::Right {
            let views = [None, Some(view)];
            assert_eq!(
                views.into_iter().flatten().next().unwrap().camera,
                expected_camera
            );
        }
    }
}
