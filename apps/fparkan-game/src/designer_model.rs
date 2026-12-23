use super::{
    add3, clip_from_world_for_view, cross3, length3, normalize3, scale3, sub3, StaticPreviewScene,
    VulkanSmokeRenderer, VulkanStaticCamera,
};
use fparkan_assets::designer_screen::MODEL_VIEWPORT;
use fparkan_render::designer_lighting::{light_directions, ELEVATION, LIGHT_RGB};
use fparkan_render_vulkan::{
    VulkanDirectionalLight, VulkanModelPreview, VulkanPreviewCamera, VulkanPreviewViewport,
    VULKAN_DIRECTIONAL_LIGHT_COUNT,
};
use fparkan_runtime::{factory_project_root, factory_project_schemes, Engine};
use std::ops::Range;

const SPIN_RADIANS_PER_MS: f32 = f32::from_bits(0x3a449ba6);
const HALF_FOV: f32 = std::f32::consts::FRAC_PI_6;

pub(super) struct DesignerModels(Vec<Option<DesignerModel>>);

pub(super) struct DesignerModel {
    draws: Range<usize>,
    counts: Vec<u32>,
    center: [f32; 3],
    radius: f32,
}

impl DesignerModels {
    pub(super) fn prepare(engine: &Engine, scene: &mut StaticPreviewScene) -> Result<Self, String> {
        let mut models = Vec::new();
        for scheme in factory_project_schemes(engine) {
            let root = factory_project_root(engine, scheme)
                .ok_or("designer project lost its scene root")?;
            models.resize_with(scheme + 1, || None);
            models[scheme] = DesignerModel::prepare(root, scene)?;
        }
        Ok(Self(models))
    }

    pub(super) fn ranges(&self) -> impl Iterator<Item = usize> + '_ {
        self.0
            .iter()
            .flatten()
            .flat_map(|model| model.draws.clone())
    }

    pub(super) fn draw(
        &self,
        renderer: &mut VulkanSmokeRenderer,
        active: Option<(usize, u32)>,
        viewport: [f32; 2],
    ) -> Result<(), String> {
        self.draw_in(renderer, active, viewport, MODEL_VIEWPORT)
    }

    pub(super) fn draw_in(
        &self,
        renderer: &mut VulkanSmokeRenderer,
        active: Option<(usize, u32)>,
        viewport: [f32; 2],
        rect: [f32; 4],
    ) -> Result<(), String> {
        let preview = active.and_then(|(scheme, elapsed_ms)| {
            let model = self.0.get(scheme)?.as_ref()?;
            Some(model.view_in(elapsed_ms, viewport, rect))
        });
        for (scheme, model) in self.0.iter().enumerate() {
            let Some(model) = model else { continue };
            let visible = active.is_some_and(|(selected, _)| selected == scheme);
            for (index, count) in model.draws.clone().zip(&model.counts) {
                renderer
                    .set_draw_range_index_count(index, if visible { *count } else { 0 })
                    .map_err(|error| error.to_string())?;
            }
        }
        renderer
            .set_model_preview(preview)
            .map_err(|error| error.to_string())
    }
}

impl DesignerModel {
    pub(super) fn uploaded(draws: Range<usize>, center: [f32; 3], radius: f32) -> Self {
        Self {
            draws,
            counts: Vec::new(),
            center,
            radius,
        }
    }
    fn prepare(root: usize, scene: &mut StaticPreviewScene) -> Result<Option<Self>, String> {
        let source = scene.dynamic_component_geometry[root]
            .iter()
            .flatten()
            .flat_map(|component| component.base_draws.clone())
            .map(|index| scene.mesh.draw_ranges[index])
            .filter(|range| range.index_count != 0)
            .collect::<Vec<_>>();
        let referenced = source.iter().flat_map(|range| {
            let first = range.first_index as usize;
            scene.mesh.indices[first..first + range.index_count as usize]
                .iter()
                .copied()
        });
        let Some(([min, max], [lo, hi])) = referenced.fold(None, |bounds, index| {
            let position = scene.mesh.vertices[index as usize].position;
            Some(bounds.map_or(
                ([index; 2], [position; 2]),
                |([min, max], [lo, hi]): Bounds| {
                    (
                        [min.min(index), max.max(index)],
                        [
                            std::array::from_fn(|axis| lo[axis].min(position[axis])),
                            std::array::from_fn(|axis| hi[axis].max(position[axis])),
                        ],
                    )
                },
            ))
        }) else {
            return Ok(None);
        };
        let sphere = scene
            .dynamic_shadow_casters
            .iter()
            .find(|caster| caster.object_index == root)
            .map(|caster| caster.initial_sphere);
        let (center, radius) = sphere.map_or_else(
            || {
                (
                    scale3(add3(lo, hi), 0.5),
                    length3(sub3(hi, lo)).unwrap_or(0.0) * 0.5,
                )
            },
            |sphere| (sphere.center, sphere.radius),
        );
        if !radius.is_finite() || radius <= f32::EPSILON {
            return Ok(None);
        }

        // Keep the designer at its prepared pose even after the factory
        // moves its first live unit out of the reserved world slot.
        let vertex_start = u32::try_from(scene.mesh.vertices.len())
            .map_err(|_| "designer vertex offset exceeds u32")?;
        scene
            .mesh
            .vertices
            .extend_from_within(min as usize..=max as usize);
        let start = scene.mesh.draw_ranges.len();
        let counts = source.iter().map(|range| range.index_count).collect();
        for mut range in source {
            let first = range.first_index as usize;
            let next = scene.mesh.indices.len();
            scene
                .mesh
                .indices
                .extend_from_within(first..first + range.index_count as usize);
            for index in &mut scene.mesh.indices[next..] {
                *index = (*index - min)
                    .checked_add(vertex_start)
                    .ok_or("designer mesh index exceeds u32")?;
            }
            range.first_index =
                u32::try_from(next).map_err(|_| "designer index offset exceeds u32")?;
            range.owner_scope = 0;
            scene.mesh.draw_ranges.push(range);
        }
        Ok(Some(Self {
            draws: start..scene.mesh.draw_ranges.len(),
            counts,
            center,
            radius,
        }))
    }

    pub(super) fn view_in(
        &self,
        elapsed_ms: u32,
        drawable: [f32; 2],
        rect: [f32; 4],
    ) -> VulkanModelPreview {
        let yaw = elapsed_ms as f64 * f64::from(SPIN_RADIANS_PER_MS);
        let (sin_yaw, cos_yaw) = yaw.sin_cos();
        let (sin_elevation, cos_elevation) = ELEVATION.sin_cos();
        let outward = [
            -cos_elevation * cos_yaw as f32,
            cos_elevation * sin_yaw as f32,
            sin_elevation,
        ];
        let radius = self.radius;
        let near = 0.5;
        let distance = (radius / HALF_FOV.sin()).max(radius + near);
        let horizontal_half = (radius / distance).asin();
        let eye = add3(self.center, scale3(outward, distance));
        let forward = scale3(outward, -1.0);
        let right = normalize3(cross3(forward, [0.0, 0.0, 1.0]))
            .expect("designer elevation avoids the pole");
        let up = cross3(right, forward);
        let [l, t, r, b] = rect;
        let viewport = [l / 640.0, t / 480.0, r / 640.0, b / 480.0];
        let aspect = super::preview_aspect(
            ((r - l) / 640.0 * drawable[0]) / ((b - t) / 480.0 * drawable[1]),
        );
        let vertical_fov = (horizontal_half.tan() / aspect).atan() * 2.0;
        let far = 300.0_f32.max(distance + radius);
        let camera = VulkanStaticCamera {
            clip_from_world: clip_from_world_for_view(
                eye,
                forward,
                right,
                up,
                vertical_fov,
                near,
                far,
                aspect,
            ),
        };
        let mut lights = [VulkanDirectionalLight::default(); VULKAN_DIRECTIONAL_LIGHT_COUNT];
        for (light, direction) in lights.iter_mut().zip(light_directions(yaw)) {
            *light = VulkanDirectionalLight {
                direction,
                rgb: LIGHT_RGB,
                active: true,
                ..VulkanDirectionalLight::default()
            };
        }
        VulkanModelPreview {
            ranges: self.draws.clone(),
            draw_before: None,
            viewport: VulkanPreviewViewport::Relative(viewport),
            camera: VulkanPreviewCamera::Static(camera),
            eye,
            lights,
            lighting_floor: None,
        }
    }
}

type Bounds = ([u32; 2], [[f32; 3]; 2]);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn designer_camera_orbits_the_same_project_center() {
        let model = DesignerModel {
            draws: 2..3,
            counts: vec![3],
            center: [8.0, -2.0, 5.0],
            radius: 4.0,
        };
        let initial = model.view_in(0, [1280.0, 720.0], MODEL_VIEWPORT);
        let later = model.view_in(1000, [1280.0, 720.0], MODEL_VIEWPORT);
        let relative = sub3(initial.eye, model.center);
        let rotated = sub3(later.eye, model.center);
        assert!((relative[1]).abs() < 1.0e-5);
        assert!((length3(relative).unwrap() - 8.0).abs() < 1.0e-5);
        assert!((relative[2] - rotated[2]).abs() < 1.0e-5);
        assert!((rotated[1].atan2(-rotated[0]) - 0.75).abs() < 1.0e-5);
        assert_eq!(initial.viewport, later.viewport);
        assert!(matches!(initial.camera, VulkanPreviewCamera::Static(_)));
        assert!(matches!(later.camera, VulkanPreviewCamera::Static(_)));
        assert_ne!(initial.camera, later.camera);
    }
}
