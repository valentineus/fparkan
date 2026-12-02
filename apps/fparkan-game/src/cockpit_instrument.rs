//! The right instrument uses the live unit mesh and the original HUD resources.

use super::{
    append_environment_gradient_material, clip_from_world_for_view, cross3, live_root_pose,
    mission_overlay::{add_overlay_sprite, overlay_texture},
    normalize3, scale3, sub3, DirectoryVfs, EnvironmentGpuRange, LegacyBlendMode, LegacyDepthMode,
    LegacyIron3dEulerTransform, StaticPreviewScene, VulkanSmokeRenderer, VulkanStaticCamera,
    WorldSnapshot,
};
use fparkan_assets::cockpit_instrument::{Images, FRAME, MODEL};
use fparkan_platform_winit::text::StringResources;
use fparkan_render_vulkan::{
    VulkanDirectionalLight, VulkanModelPreview, VULKAN_DIRECTIONAL_LIGHT_COUNT,
};
use fparkan_runtime::{
    cockpit_instruments::{instrument_sphere, owned_instrument, OwnedInstrument},
    Engine, StartingCockpit,
};
use std::{ops::Range, path::Path};

pub(super) struct CockpitInstrument {
    images: Images,
    strings: StringResources,
    bezel: EnvironmentGpuRange,
    models: Vec<Model>,
    displayed: Option<OwnedInstrument>,
    active_model: Option<usize>,
    initialized: bool,
}

struct Model {
    ranges: Range<usize>,
    counts: Vec<u32>,
}

impl CockpitInstrument {
    pub(super) fn load(root: &Path, scene: &mut StaticPreviewScene) -> Result<Self, String> {
        let images = Images::load(&DirectoryVfs::new(root))?;
        let strings = StringResources::open(&root.join("iron3d.dll"))?;
        let bezel = add_overlay_sprite(
            scene,
            images.paint("", None, 0, None)?,
            FRAME,
            [1.0; 3],
            1.0,
        )?;
        let material = append_environment_gradient_material(&mut scene.materials)?;
        let shading = &mut scene.materials[material];
        shading.sky_far_depth = false;
        shading.unlit = false;
        shading.additive_rgb = [0.52, 0.84, 0.39];
        shading.directional_rgb = [0.22, 0.16, 0.21];
        let material = shading.material_index;
        let mut models = Vec::with_capacity(scene.dynamic_component_geometry.len());
        for components in &scene.dynamic_component_geometry {
            let start = scene.mesh.draw_ranges.len();
            let mut counts = Vec::new();
            for index in components
                .iter()
                .flatten()
                .flat_map(|component| component.base_draws.clone())
            {
                let mut range = scene.mesh.draw_ranges[index];
                if range.index_count == 0 {
                    continue;
                }
                let first = range.first_index as usize;
                let next = scene.mesh.indices.len();
                // The HUD uses a different material and the same animated vertices.
                scene
                    .mesh
                    .indices
                    .extend_from_within(first..first + range.index_count as usize);
                range.first_index =
                    u32::try_from(next).map_err(|_| "cockpit preview index overflow")?;
                range.owner_scope = 0;
                range.lightmap_index = u8::MAX;
                range.material_index = material;
                range.pipeline_state.blend = LegacyBlendMode::Opaque;
                range.pipeline_state.depth = LegacyDepthMode::TestWrite;
                range.pipeline_state.alpha_test = false;
                counts.push(range.index_count);
                scene.mesh.draw_ranges.push(range);
            }
            let ranges = start..scene.mesh.draw_ranges.len();
            models.push(Model { ranges, counts });
        }
        Ok(Self {
            images,
            strings,
            bezel,
            models,
            displayed: None,
            active_model: None,
            initialized: false,
        })
    }

    pub(super) fn ranges(&self) -> impl Iterator<Item = usize> + '_ {
        std::iter::once(self.bezel.range_index)
            .chain(self.models.iter().flat_map(|model| model.ranges.clone()))
    }

    pub(super) fn draw(
        &mut self,
        renderer: &mut VulkanSmokeRenderer,
        live: Option<(&Engine, StartingCockpit, &WorldSnapshot)>,
        drawable: [f32; 2],
    ) -> Result<Option<VulkanModelPreview>, String> {
        let reading = live.and_then(|(engine, cockpit, _)| owned_instrument(engine, cockpit));
        renderer
            .set_draw_range_index_count(
                self.bezel.range_index,
                if reading.is_some() { 6 } else { 0 },
            )
            .map_err(|error| error.to_string())?;
        if let Some(value) = reading.filter(|value| self.displayed != Some(*value)) {
            let mut name = self
                .strings
                .get(value.object.name_label)
                .unwrap_or_default();
            if let Some((prefix, serial)) = value.object.callsign {
                let prefix: String = prefix.into_iter().collect();
                name = format!("{prefix}-{serial} {name}");
            }
            let image = self.images.paint(
                &name,
                value.object.durability_percent,
                value.energy_percent,
                value.shield,
            )?;
            renderer
                .update_material_texture(self.bezel.material_index, 0, &overlay_texture(image))
                .map_err(|error| error.to_string())?;
            self.displayed = Some(value);
        }
        let view = live
            .filter(|_| reading.is_some())
            .and_then(|(engine, cockpit, snapshot)| {
                let model = self.models.get(cockpit.object_index)?;
                let pose = live_root_pose(cockpit.handle, snapshot)?;
                let (center, radius) = instrument_sphere(engine, cockpit)?;
                let orientation = LegacyIron3dEulerTransform {
                    translation: [0.0; 3],
                    orientation_radians: pose.orientation.map(f32::from_bits),
                };
                let forward = orientation.try_transform_scaled_point([0.0, 1.0, 0.0], [1.0; 3])?;
                let preview = model.view(center, radius, forward, drawable)?;
                Some((cockpit.object_index, preview))
            });
        let active = view.as_ref().map(|(object, _)| *object);
        if !self.initialized {
            for model in &self.models {
                model.set_visible(renderer, false)?;
            }
            self.initialized = true;
        }
        if self.active_model != active {
            if let Some(previous) = self.active_model {
                self.models[previous].set_visible(renderer, false)?;
            }
            if let Some(object) = active {
                self.models[object].set_visible(renderer, true)?;
            }
            self.active_model = active;
        }
        Ok(view.map(|(_, preview)| preview))
    }
}

impl Model {
    fn set_visible(&self, renderer: &mut VulkanSmokeRenderer, visible: bool) -> Result<(), String> {
        for (range, count) in self.ranges.clone().zip(self.counts.iter()) {
            renderer
                .set_draw_range_index_count(range, if visible { *count } else { 0 })
                .map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    fn view(
        &self,
        center: [f32; 3],
        radius: f32,
        forward: [f32; 3],
        drawable: [f32; 2],
    ) -> Option<VulkanModelPreview> {
        let near = 0.5;
        let far = 300.0;
        if self.ranges.is_empty()
            || radius <= 0.0
            || !radius.is_finite()
            || radius * 2.0 >= far - near
        {
            return None;
        }
        let distance = (2.0 * radius).clamp(near + radius, far - radius);
        let eye = sub3(center, scale3(forward, distance));
        let right = normalize3(cross3(forward, [0.0, 0.0, 1.0]))?;
        let up = cross3(right, forward);
        let [left, top, right_edge, bottom] = MODEL;
        let viewport = [
            left / 640.0,
            top / 480.0,
            right_edge / 640.0,
            bottom / 480.0,
        ];
        let aspect = super::preview_aspect((drawable[0] / 640.0) / (drawable[1] / 480.0));
        let fov = ((0.6_f32).tan() / aspect).atan() * 2.0;
        let camera = VulkanStaticCamera {
            clip_from_world: clip_from_world_for_view(
                eye, forward, right, up, fov, near, far, aspect,
            ),
        };
        let mut lights = [VulkanDirectionalLight::default(); VULKAN_DIRECTIONAL_LIGHT_COUNT];
        lights[0] = VulkanDirectionalLight {
            direction: [0.0, 0.0, -1.0],
            rgb: [1.0; 3],
            active: true,
            ..VulkanDirectionalLight::default()
        };
        Some(VulkanModelPreview {
            ranges: self.ranges.clone(),
            draw_before: None,
            viewport,
            camera,
            eye,
            lights,
        })
    }
}
