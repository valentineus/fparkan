//! Separately uploaded geometry for the model viewport.

use super::{
    create_static_mesh_index_buffer, create_static_mesh_vertex_buffer, create_static_texture_image,
    create_swapchain_resources, deduplicate_texture_sources, destroy_allocated_buffer,
    destroy_allocated_image, destroy_swapchain_resources, resolve_draw_texture_indices, vk,
    RollbackOnDrop, VulkanLogicalDeviceProbe, VulkanSmokeRenderer, VulkanSmokeRendererError,
    VulkanStaticMaterial,
};
use crate::ffi::smoke_types::VulkanPreviewMesh;
use crate::ffi::{
    VulkanPreviewCamera, VulkanPreviewViewport, VulkanStaticMesh, VulkanStaticTexture,
    MODEL_PREVIEWS_PER_FRAME,
};
use std::ops::Range;

impl VulkanPreviewMesh {
    pub(super) fn destroy(self, device: &VulkanLogicalDeviceProbe) {
        destroy_allocated_buffer(device, &self.vertex);
        destroy_allocated_buffer(device, &self.index);
        for image in &self.images {
            destroy_allocated_image(device, image);
        }
    }
}

impl VulkanSmokeRenderer {
    /// Selects the model to draw over the interface with its own camera and
    /// depth buffer region. Only the main pass draws these ranges.
    pub fn set_model_preview(
        &mut self,
        preview: Option<crate::ffi::VulkanModelPreview>,
    ) -> Result<(), VulkanSmokeRendererError> {
        self.set_model_previews(preview)
    }

    /// Assigns separate camera and depth regions to disjoint preview draw ranges.
    pub fn set_model_previews(
        &mut self,
        previews: impl IntoIterator<Item = crate::ffi::VulkanModelPreview>,
    ) -> Result<(), VulkanSmokeRendererError> {
        let mut next = Vec::<crate::ffi::VulkanModelPreview>::new();
        for model in previews {
            if next.len() == MODEL_PREVIEWS_PER_FRAME
                || next.iter().any(|assigned| {
                    assigned.ranges.start < model.ranges.end
                        && model.ranges.start < assigned.ranges.end
                })
            {
                return Err(VulkanSmokeRendererError::InvalidStaticMesh {
                    context: "model previews must fit in distinct frame view slots",
                });
            }
            let finite = match model.camera {
                VulkanPreviewCamera::Static(camera) => model.frame_uniforms(camera).is_finite(),
                VulkanPreviewCamera::Instrument { side, matrix, fov } => {
                    if side >= 2 || model.draw_before.is_some() || next.iter().any(|assigned| {
                        matches!(assigned.camera, VulkanPreviewCamera::Instrument { side: assigned_side, .. } if assigned_side == side)
                    }) {
                        return Err(VulkanSmokeRendererError::InvalidStaticCamera {
                            context: "invalid instrument side or draw placement",
                        });
                    }
                    f32::from_bits(fov).is_finite()
                        && matrix.into_iter().map(f32::from_bits).all(f32::is_finite)
                        && model
                            .eye
                            .into_iter()
                            .chain(model.lighting_floor.into_iter().flatten())
                            .chain(model.lights.into_iter().flat_map(|light| {
                                light
                                    .direction
                                    .into_iter()
                                    .chain(light.rgb)
                                    .chain(light.coefficients)
                            }))
                            .all(f32::is_finite)
                }
            };
            if !finite {
                return Err(VulkanSmokeRendererError::InvalidStaticCamera {
                    context: "non-finite model preview camera or lighting",
                });
            }
            if model.ranges.is_empty() || model.ranges.end > self.draw_ranges.len() {
                return Err(VulkanSmokeRendererError::InvalidStaticMesh {
                    context: "invalid model preview draw ranges",
                });
            }
            let scene_ranges = self
                .preview_mesh
                .as_ref()
                .map_or(self.draw_ranges.len(), |mesh| mesh.range_start);
            let valid_ranges = match model.draw_before {
                Some(anchor) => anchor < scene_ranges && model.ranges.start == scene_ranges,
                None => model.ranges.end <= scene_ranges,
            };
            if !valid_ranges {
                return Err(VulkanSmokeRendererError::InvalidStaticMesh {
                    context: "preview draw placement does not match its geometry",
                });
            }
            let valid_viewport = match (model.camera, model.viewport) {
                (
                    VulkanPreviewCamera::Static(_),
                    VulkanPreviewViewport::Relative([left, top, right, bottom]),
                ) => {
                    left >= 0.0
                        && top >= 0.0
                        && right <= 1.0
                        && bottom <= 1.0
                        && left < right
                        && top < bottom
                }
                (
                    VulkanPreviewCamera::Instrument { .. },
                    VulkanPreviewViewport::Pixels([left, top, right, bottom]),
                ) => {
                    left < right
                        && top < bottom
                        && self
                            .back_buffer_extent()
                            .is_some_and(|(width, height)| right <= width && bottom <= height)
                }
                _ => false,
            };
            if !valid_viewport {
                return Err(VulkanSmokeRendererError::InvalidStaticCamera {
                    context: "invalid model preview viewport",
                });
            }
            next.push(model);
        }
        self.model_previews = next;
        Ok(())
    }

    pub(super) fn material_image_views(
        &self,
        preview: Option<&VulkanPreviewMesh>,
    ) -> (Vec<vk::ImageView>, Vec<usize>) {
        let mut views = self
            .textures
            .iter()
            .map(|image| image.view)
            .collect::<Vec<_>>();
        let mut slots = self.texture_slot_indices.clone();
        if let Some(preview) = preview {
            let offset = views.len();
            views.extend(preview.images.iter().map(|image| image.view));
            slots.extend(preview.slots.iter().map(|&index| offset + index));
        }
        (views, slots)
    }

    /// Points the logical slots bound to Ngi32 textures
    /// ([`VulkanSmokeRenderer::bind_ngi_texture`]) at their images: each
    /// image's view is appended to `views` once, after every other view, so
    /// the indices already in `slots` stay valid. For the vectors handed to
    /// `create_swapchain_resources` only, never for the stored slots.
    pub(super) fn apply_ngi_overrides(&self, views: &mut Vec<vk::ImageView>, slots: &mut [usize]) {
        let mut appended = std::collections::BTreeMap::new();
        for (&logical, &surface) in &self.ngi_slot_overrides {
            let index = *appended.entry(surface).or_insert_with(|| {
                views.push(self.ngi_images[&surface].image.view);
                views.len() - 1
            });
            slots[logical] = index;
        }
    }

    /// Uploads a single model for the separate viewport and returns its draw handles.
    ///
    /// The model uses its own geometry and texture images. Replacing it keeps
    /// scene ranges, textures and their current settings intact.
    pub fn upload_preview_mesh(
        &mut self,
        mesh: &VulkanStaticMesh,
        materials: &[VulkanStaticMaterial],
    ) -> Result<Range<usize>, VulkanSmokeRendererError> {
        let invalid = |context| VulkanSmokeRendererError::InvalidStaticMesh { context };
        mesh.validate().map_err(invalid)?;
        let local_materials =
            resolve_draw_texture_indices(&mesh.draw_ranges, materials).map_err(invalid)?;
        if materials.is_empty() || mesh.draw_ranges.is_empty() {
            return Err(invalid(
                "uploaded preview has no model batches or materials",
            ));
        }
        let (range_start, material_start) = self.preview_mesh.as_ref().map_or(
            (self.draw_ranges.len(), self.material_alphas.len()),
            |mesh| (mesh.range_start, mesh.material_start),
        );
        let detail = detail_texture();
        let overlay = overlay_texture();
        let (sources, slots) = material_texture_sources(materials, &detail, &overlay);
        let mut pipeline_states = self.draw_range_base_pipeline_states[..range_start].to_vec();
        pipeline_states.extend(mesh.draw_ranges.iter().map(|range| range.pipeline_state));
        let (preview, resources) = {
            let instance = self.instance_ref()?;
            let device = self.device_ref()?;
            // SAFETY: Outstanding graphics and presentation work must finish
            // before replacing the render-pass resources for the live swapchain.
            unsafe { device.device().device_wait_idle() }.map_err(|result| {
                VulkanSmokeRendererError::VulkanOperation {
                    context: "vkDeviceWaitIdle(preview material installation)",
                    result,
                }
            })?;
            let vertex = RollbackOnDrop::new(
                create_static_mesh_vertex_buffer(instance, device, mesh)?,
                |buffer| destroy_allocated_buffer(device, &buffer),
            );
            let index = create_static_mesh_index_buffer(instance, device, mesh)?;
            let mut preview = RollbackOnDrop::new(
                VulkanPreviewMesh {
                    vertex: vertex.commit(),
                    index,
                    images: Vec::with_capacity(sources.len()),
                    slots,
                    range_start,
                    material_start,
                },
                |mesh: VulkanPreviewMesh| mesh.destroy(device),
            );
            let pending = preview.value.as_mut().expect("uncommitted preview");
            for source in sources {
                pending.images.push(create_static_texture_image(
                    instance,
                    device,
                    self.command_pool,
                    source,
                )?);
            }
            let (mut views, mut slots) = self.material_image_views(Some(pending));
            self.apply_ngi_overrides(&mut views, &mut slots);
            let resources = create_swapchain_resources(
                instance,
                device,
                self.back_buffer_ref()?,
                self.command_pool,
                self.pipeline_cache,
                self.vertex_buffer_ref()?,
                self.index_buffer_ref()?,
                &views,
                &slots,
                &pipeline_states,
                self.draw_ranges[..range_start]
                    .iter()
                    .any(|range| range.terrain_reflection),
                self.depth_request,
            )?;
            (preview.commit(), resources)
        };

        let old_resources = self.swapchain_resources.replace(resources);
        let old_preview = self.preview_mesh.replace(preview);
        let device = self.device_ref()?;
        if let Some(resources) = old_resources {
            destroy_swapchain_resources(device, resources);
        }
        if let Some(preview) = old_preview {
            preview.destroy(device);
        }
        self.images_in_flight.fill(vk::Fence::null());
        self.model_previews.clear();
        self.material_specular_dirty = true;
        self.draw_order_dirty = true;

        self.draw_ranges.truncate(range_start);
        self.draw_ranges.extend(&mesh.draw_ranges);
        self.replace_draw_state(
            range_start,
            material_start,
            &mesh.draw_ranges,
            local_materials,
        );
        self.draw_range_base_pipeline_states = pipeline_states;
        self.replace_material_state(material_start, materials);
        Ok(range_start..self.draw_ranges.len())
    }

    pub(super) fn replace_draw_state(
        &mut self,
        range_start: usize,
        material_start: usize,
        ranges: &[crate::ffi::VulkanStaticDrawRange],
        local_materials: Vec<usize>,
    ) {
        self.draw_range_capacities.truncate(range_start);
        self.draw_range_capacities
            .extend(ranges.iter().map(|range| range.index_count));
        self.draw_texture_indices.truncate(range_start);
        self.draw_texture_indices.extend(
            local_materials
                .into_iter()
                .map(|index| material_start + index),
        );
        self.reflection_planes.truncate(range_start);
        self.reflection_planes.resize(self.draw_ranges.len(), None);
        self.draw_range_sort_inputs.truncate(range_start);
        self.draw_range_sort_inputs
            .resize(self.draw_ranges.len(), None);
        self.terrain_effect_ranges.truncate(range_start);
        self.terrain_effect_ranges
            .resize(self.draw_ranges.len(), None);
        self.draw_range_world_queue.truncate(range_start);
        self.draw_range_world_queue
            .resize(self.draw_ranges.len(), None);
        self.draw_range_diffuse_alpha_overrides
            .truncate(range_start);
        self.draw_range_diffuse_alpha_overrides
            .resize(self.draw_ranges.len(), None);
    }

    pub(super) fn replace_material_state(
        &mut self,
        material_start: usize,
        materials: &[VulkanStaticMaterial],
    ) {
        self.material_alphas.truncate(material_start);
        self.material_lighting.truncate(material_start);
        self.material_uv_transforms.truncate(material_start);
        self.material_unlit.truncate(material_start);
        self.material_specular.truncate(material_start);
        self.material_selectors.truncate(material_start);
        for material in materials {
            self.material_alphas.push([
                material.diffuse_alpha,
                material.overlay_diffuse_alpha.unwrap_or(0.0),
            ]);
            self.material_lighting.push([
                material.directional_rgb,
                material.additive_rgb,
                material.overlay_directional_rgb.unwrap_or([1.0; 3]),
                material.overlay_additive_rgb.unwrap_or([0.0; 3]),
            ]);
            self.material_uv_transforms.push([
                material.uv_transform,
                material.detail_uv_transform,
                material
                    .overlay_uv_transform
                    .unwrap_or([0.0, 0.0, 1.0, 1.0]),
                material
                    .overlay_detail_uv_transform
                    .unwrap_or([0.0, 0.0, 1.0, 1.0]),
            ]);
            let base = material.specular_rgb;
            let overlay = material.overlay_specular_rgb.unwrap_or([0.0; 3]);
            self.material_specular.push([
                [
                    base[0],
                    base[1],
                    base[2],
                    f32::from(material.specular_power),
                ],
                [
                    overlay[0],
                    overlay[1],
                    overlay[2],
                    f32::from(material.overlay_specular_power.unwrap_or(0)),
                ],
            ]);
            self.material_selectors.push(material.material_index);
            self.material_unlit.push(material.encoded_material_mode());
        }
    }
}

pub(super) fn detail_texture() -> VulkanStaticTexture {
    neutral_texture([128, 128, 128, 255])
}

pub(super) fn overlay_texture() -> VulkanStaticTexture {
    neutral_texture([255, 255, 255, 0])
}

fn neutral_texture(rgba8: [u8; 4]) -> VulkanStaticTexture {
    VulkanStaticTexture {
        width: 1,
        height: 1,
        rgba8: rgba8.to_vec(),
        mip_levels: Vec::new(),
    }
}

pub(super) fn material_texture_sources<'a>(
    materials: &'a [VulkanStaticMaterial],
    detail: &'a VulkanStaticTexture,
    overlay: &'a VulkanStaticTexture,
) -> (Vec<&'a VulkanStaticTexture>, Vec<usize>) {
    let sources = materials
        .iter()
        .flat_map(|material| {
            [
                &material.texture,
                material.detail_texture.as_ref().unwrap_or(detail),
                material.overlay_texture.as_ref().unwrap_or(overlay),
                material.overlay_detail_texture.as_ref().unwrap_or(detail),
            ]
        })
        .collect::<Vec<_>>();
    deduplicate_texture_sources(&sources)
}

pub(super) fn preview_rect(
    (width, height): (u32, u32),
    viewport: VulkanPreviewViewport,
) -> vk::Rect2D {
    let [x, y, right, bottom] = match viewport {
        VulkanPreviewViewport::Relative([left, top, right, bottom]) => {
            let x = (left * width as f32).round() as u32;
            let y = (top * height as f32).round() as u32;
            let x = x.min(width - 1);
            let y = y.min(height - 1);
            let right = ((right * width as f32).round() as u32).clamp(x + 1, width);
            let bottom = ((bottom * height as f32).round() as u32).clamp(y + 1, height);
            [x, y, right, bottom]
        }
        VulkanPreviewViewport::Pixels(rect) => rect,
    };
    vk::Rect2D {
        offset: vk::Offset2D {
            x: x as i32,
            y: y as i32,
        },
        extent: vk::Extent2D {
            width: right - x,
            height: bottom - y,
        },
    }
}

#[cfg(test)]
#[test]
fn preview_rect_preserves_pixel_edges_and_relative_scaling() {
    let pixels = VulkanPreviewViewport::Pixels([11, 394, 171, 554]);
    let relative = VulkanPreviewViewport::Relative([0.1, 0.1, 0.4, 0.6]);
    for extent in [(800, 600), (1280, 1024)] {
        let rect = preview_rect(extent, pixels);
        assert_eq!([rect.offset.x, rect.offset.y], [11, 394]);
        assert_eq!([rect.extent.width, rect.extent.height], [160, 160]);
    }
    let rect = preview_rect((800, 600), relative);
    assert_eq!([rect.offset.x, rect.offset.y], [80, 60]);
    assert_eq!([rect.extent.width, rect.extent.height], [240, 300]);
    let rect = preview_rect((1280, 1024), relative);
    assert_eq!([rect.offset.x, rect.offset.y], [128, 102]);
    assert_eq!([rect.extent.width, rect.extent.height], [384, 512]);
}
