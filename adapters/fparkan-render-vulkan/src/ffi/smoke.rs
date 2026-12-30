#![allow(unsafe_code)]

use ash::vk;
use fparkan_render::{LegacyBlendMode, LegacyDepthMode, LegacyPipelineState, RawCameraTransform};
use fparkan_terrain::packet_queue::{EffectLayer, PacketCounts, SortedPackets};
use fparkan_terrain::shade_frame::finish_pages_2a6b0;
use fparkan_world::registry::{network_interface_55e0, LIMIT_WORD};
use fparkan_x87::iron3d::instrument::instrument_rect_412a0;
use fparkan_x87::ngi32::construct::CtorCom;
use fparkan_x87::ngi32::cpu::NativeProcessor;
use fparkan_x87::ngi32::create::{renderer_mut, renderer_ref, RENDERER_VTABLE};
use fparkan_x87::ngi32::driver::Heap;
use fparkan_x87::ngi32::font_object::{release_10d80, FONT_VTABLE};
use fparkan_x87::ngi32::palette::{release_11430, PALETTE_VTABLE};
use fparkan_x87::ngi32::render::{
    begin_scene_6f70, clear_7ca0, end_scene_6fc0, present_6d00, set_world_8090,
    technique_available_8940, Globals,
};
use fparkan_x87::ngi32::resfile::{
    data_11f80, entry_size_11f50, find_11e60, get_res_path_11700, open_res_file_11a70,
    open_res_file_ex_11a80, release_12060, release_path_11770, set_paths_11800, LIBRARY_VTABLE,
    PATH_VTABLE,
};
use fparkan_x87::ngi32::texture::{bind_texture, release, Texture};
use fparkan_x87::ngi32::texture_object::{release_heap, TEXTURE_VTABLE};
use fparkan_x87::{Real, X87Stack};

use super::dx7::Dx7;
use super::ngi_com::{native_window, BltResult, Ngi, NgiComState, PendingClear};
use super::ngi_startup;
use super::ngi_texture::{
    create_ngi_texture_image, ngi_level_alpha, ngi_level_bytes, ngi_vk_format, NgiAlphaPlane,
    NgiImage,
};

/// The alpha of the Ngi32 texture bound to a scene material slot: the
/// texture's surface handle and the alpha plane of its top level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NgiSlotAlpha {
    pub surface: u32,
    pub plane: NgiAlphaPlane,
}
use super::smoke_types::{
    resolve_draw_texture_indices, CockpitLayers, CockpitTerrainProjection, TerrainCameraSample,
    VulkanStaticMaterial,
};
use super::swapchain_resources::{surface_format, z_buffer_depth};
use super::terrain_buffers::shade::{
    construct_shade_278e0, destroy_shade_28370, get_shade_27720, release_shade_28860,
};
use super::terrain_view::WorldView;
use super::update_material_texture_descriptor;

// World3D.dll RVA 0x13be5..0x13c34, set the camera before its listener.
pub(super) fn select_world_camera_13be5(ngi: &mut Ngi, dx7: &mut Dx7) -> Option<u32> {
    let result = ngi.set_current_main_camera_13be5(dx7);
    ngi.activate_world_listener_13c34();
    result
}

// World3D.dll stdCloseGame @0x1439c..0x143eb. The formatter writes the
// same diagnostic buffer used by GetIGObject and the other World3D callers.
fn close_world_diagnostic_1439c(ngi: &mut Ngi) -> Result<(), String> {
    fn write_diagnostic(destination: &mut [u8; 128], text: &str) {
        let bytes = text.as_bytes();
        destination[..bytes.len()].copy_from_slice(bytes);
        destination[bytes.len()] = 0;
    }

    let groups = &ngi.groups_1554a8;
    let count = *groups
        .get(LIMIT_WORD)
        .ok_or("World3D.dll RVA 0x1439c: no world group table")?;
    let mut found = 0u32;
    let mut index = 0u32;
    const STAMP_WORD: usize = (0x158388 - 0x1554a8) / 4;
    while (index as i32) < (count as i32) {
        let object = *groups
            .get(index as usize)
            .ok_or("World3D.dll RVA 0x143a9: unmapped group slot")?;
        if object != 0 {
            let stamp = *groups
                .get(STAMP_WORD + index as usize)
                .ok_or("World3D.dll RVA 0x143b2: unmapped group stamp")?;
            found = found.wrapping_add(1);
            write_diagnostic(
                &mut ngi.world_diagnostic_13d520,
                &format!("stdCloseGame: Queue has not deleted object ({stamp:x})!\n"),
            );
        }
        index = index.wrapping_add(1);
    }
    if found != 0 {
        write_diagnostic(
            &mut ngi.world_diagnostic_13d520,
            &format!(
                "stdCloseGame: Queue has not deleted objects ({})!",
                found as i32
            ),
        );
    }
    Ok(())
}

fn close_world_start_14396(ngi: &mut Ngi, dx7: &mut Dx7) -> Result<(), String> {
    dx7.release_cursor_clip();
    close_world_diagnostic_1439c(ngi)
}

// World3D.dll stdCloseGame @0x1448f..0x144a5. The queue's ownership byte
// governs its later Release, and has no bearing on this Stop call.
fn stop_world_net_144a5(ngi: &mut Ngi, dx7: &mut Dx7) -> Result<(), String> {
    let queue = ngi.world_queue_79516c;
    if queue == 0 {
        return Err("World3D.dll RVA 0x14495: no world queue".into());
    }
    let table = ngi.heap.word(queue, 0x14495);
    if table != 0x1002_0a18
        || !ngi.heap.mapped(table + 0x90)
        || ngi.heap.word(table + 0x90, 0x14497) != 0x1000_55e0
    {
        return Err("World3D.dll RVA 0x14497: unknown queue interface".into());
    }
    let owner = network_interface_55e0(&ngi.heap, queue);
    if owner != 0 {
        ngi.net_stop_4eb0(dx7, owner).map_err(|rva| {
            if rva == 0x144a5 {
                // The adapter reports the caller's RVA for an unknown slot.
                "World3D.dll RVA 0x144a5: unknown Net interface".into()
            } else {
                format!("World3D.dll RVA 0x144a5: Net.dll RVA {rva:#x}")
            }
        })?;
    }
    Ok(())
}

// World3D.dll RVA 0x14390 @0x144a8..0x144b6.
fn reset_world_mode_144b6(mode: &mut u32) {
    if *mode != u32::MAX && *mode != 2 {
        *mode = u32::MAX;
    }
}
use super::{
    create_back_buffer, create_command_pool, create_frame_sync, create_index_buffer,
    create_static_mesh_index_buffer, create_static_mesh_vertex_buffer, create_static_texture_image,
    create_swapchain_images, create_swapchain_resources, create_validation_messenger,
    create_vertex_buffer, create_vulkan_instance_probe,
    create_vulkan_logical_device_probe_for_request, create_vulkan_surface_probe,
    create_vulkan_swapchain_probe_for_extent, destroy_allocated_buffer, destroy_allocated_image,
    destroy_back_buffer, destroy_swapchain_images, destroy_swapchain_resources,
    ensure_point_light_capacity, plan_vulkan_surface, readback_buffer_bytes,
    update_static_texture_image, write_frame_uniform, write_material_specular_buffer,
    write_point_light_buffer, write_static_mesh_index_buffer, write_static_mesh_vertex_buffer,
    Ngi32DisplaySettings, VulkanAllocatedBuffer, VulkanInstanceConfig, VulkanInstanceProbe,
    VulkanInstrumentFrame, VulkanLogicalDeviceProbe, VulkanModelPreview, VulkanPreviewCamera,
    VulkanPreviewViewport, VulkanReadbackArtifact, VulkanSmokeFrameOutcome, VulkanSmokeRenderer,
    VulkanSmokeRendererCreateInfo, VulkanSmokeRendererError, VulkanSmokeRendererReport,
    VulkanSmokeShutdownReport, VulkanSurfaceProbe, VulkanSwapchainProbe, VulkanSwapchainResources,
    VulkanValidationMessenger, VulkanValidationReport,
};
use crate::policy::KHR_PORTABILITY_SUBSET_EXTENSION;
use crate::shader::validate_triangle_shaders;
use std::ops::Range;

mod camera_shader;
mod landscape;
mod packet_distance;
#[path = "preview_mesh.rs"]
mod preview_mesh;
#[path = "scene_append.rs"]
mod scene_append;
use preview_mesh::preview_rect;

#[derive(Default)]
struct InstrumentFrameView {
    world: Option<WorldView>,
    clears: [Option<PendingClear>; 2],
}

fn instrument_side(side: usize) -> &'static str {
    ["left", "right"][side]
}

// One object per logical image binding. A descriptor owns its reference even
// when several bindings share a VkImage or an upload replaces the image view.
fn descriptor_textures(materials: usize) -> Vec<Texture> {
    let count = u32::try_from(materials * 4).expect("validated Vulkan texture count");
    (1..=count)
        .map(|binding| {
            let mut texture = [0; 24];
            texture[1] = 1;
            texture[0x34 / 4] = binding;
            texture
        })
        .collect()
}

// A Vulkan set binds all four image descriptors together. Changes to the view
// offset require a bind even when Ngi32.dll +0x8bf0 skips every SetTexture.
fn material_descriptor_change(
    renderer: &mut [u32; 267],
    textures: &mut [Texture],
    material: usize,
    frame_offset: u32,
    previous_offset: &mut Option<u32>,
) -> Option<usize> {
    let mut changed = None;
    let mut hresult = 0;
    for stage in 0..4 {
        let binding = material as u32 * 4 + stage + 1;
        bind_texture(
            renderer,
            textures,
            stage,
            binding,
            binding,
            &mut hresult,
            |_, _, _| unreachable!("Ngi32.dll RVA 0x10120: descriptor still owns the texture"),
            |stage, surface, _| {
                debug_assert_eq!((surface - 1) % 4, stage);
                changed = Some(((surface - 1) / 4) as usize);
                0
            },
        );
    }
    let view_changed = previous_offset.replace(frame_offset) != Some(frame_offset);
    changed.or(view_changed.then_some(material))
}

#[cfg(test)]
fn take_runtime_owners_in_dependency_order<Instance, Validation, Surface, Device, Swapchain>(
    instance: &mut Option<Instance>,
    validation: &mut Option<Validation>,
    surface: &mut Option<Surface>,
    device: &mut Option<Device>,
    swapchain: &mut Option<Swapchain>,
) {
    swapchain.take();
    device.take();
    surface.take();
    validation.take();
    instance.take();
}

fn take_runtime_children_with_validation_snapshot<
    Surface,
    Device,
    Swapchain,
    Validation,
    Snapshot,
    Capture,
>(
    surface: &mut Option<Surface>,
    device: &mut Option<Device>,
    swapchain: &mut Option<Swapchain>,
    validation: Option<&Validation>,
    capture: Capture,
) -> Option<Snapshot>
where
    Capture: FnOnce(&Validation) -> Snapshot,
{
    swapchain.take();
    device.take();
    surface.take();
    validation.map(capture)
}

struct RollbackOnDrop<T, F>
where
    F: FnOnce(T),
{
    value: Option<T>,
    rollback: Option<F>,
}

impl<T, F> RollbackOnDrop<T, F>
where
    F: FnOnce(T),
{
    fn new(value: T, rollback: F) -> Self {
        Self {
            value: Some(value),
            rollback: Some(rollback),
        }
    }

    fn commit(mut self) -> T {
        self.rollback.take();
        match self.value.take() {
            Some(value) => value,
            None => unreachable!("rollback guard must hold a value until commit"),
        }
    }
}

impl<T, F> Drop for RollbackOnDrop<T, F>
where
    F: FnOnce(T),
{
    fn drop(&mut self) {
        if let (Some(value), Some(rollback)) = (self.value.take(), self.rollback.take()) {
            rollback(value);
        }
    }
}

impl VulkanSmokeRenderer {
    /// Creates an uninitialized renderer for testing calls across the game adapter.
    #[cfg(feature = "test-support")]
    #[doc(hidden)]
    pub fn for_dispatch_test() -> Self {
        Self {
            instance: None,
            validation: None,
            surface: None,
            device: None,
            swapchain: None,
            command_pool: vk::CommandPool::null(),
            pipeline_cache: vk::PipelineCache::null(),
            swapchain_resources: None,
            back_buffer: None,
            swapchain_images: None,
            vertex_buffer: None,
            index_buffer: None,
            texture_slot_indices: Vec::new(),
            textures: Vec::new(),
            ngi_images: Default::default(),
            ngi_slot_overrides: Default::default(),
            vertex_count: 0,
            index_capacity: 0,
            draw_range_capacities: Vec::new(),
            draw_ranges: Vec::new(),
            reflection_planes: Vec::new(),
            draw_texture_indices: Vec::new(),
            draw_order: Vec::new(),
            scene_append_order: None,
            draw_range_sort_inputs: Vec::new(),
            terrain_queues: std::array::from_fn(|_| SortedPackets::new_1f8b0()),
            terrain_sorted_counts: [0; 3],
            terrain_effect_ranges: Vec::new(),
            draw_order_dirty: false,
            draw_range_world_queue: Vec::new(),
            draw_range_diffuse_alpha_overrides: Vec::new(),
            world_transparent_background_ranges: Vec::new(),
            draw_range_base_pipeline_states: Vec::new(),
            material_alphas: Vec::new(),
            material_lighting: Vec::new(),
            material_uv_transforms: Vec::new(),
            material_specular: Vec::new(),
            material_selectors: Vec::new(),
            material_specular_dirty: false,
            material_unlit: Vec::new(),
            readback_enabled: false,
            camera: super::VulkanStaticCamera::default(),
            terrain_camera: None,
            terrain_view_logged: false,
            sky_screen_range: None,
            terrain_sky_logged: false,
            terrain_scene_clear_logged: false,
            terrain_sky_draws_logged: false,
            terrain_sorted_logged: [false; 3],
            terrain_effect_draws_logged: [false; 2],
            frame_uniforms: super::VulkanFrameUniforms::default(),
            cockpit_layers: None,
            terrain_near_logged: [false; 2],
            terrain_near_draws_logged: [false; 2],
            instrument_view_logged: [false; 2],
            instrument_draws_logged: [false; 2],
            instrument_clears_logged: [[false; 2]; 2],
            model_previews: Vec::new(),
            preview_mesh: None,
            point_lights: Vec::new(),
            point_lights_explicit: false,
            frame_sync: Vec::new(),
            images_in_flight: Vec::new(),
            current_frame: 0,
            readback_ready: false,
            depth_request: fparkan_platform::RenderRequest::conservative().depth,
            pending_extent: None,
            swapchain_recreate_count: 0,
            report: super::VulkanSmokeRendererReport {
                portability_enumeration: false,
                portability_subset_enabled: false,
                device_name: String::new(),
                graphics_queue_family: 0,
                present_queue_family: 0,
                enabled_extension_count: 0,
                swapchain_extent: (0, 0),
                swapchain_image_count: 0,
                swapchain_image_format: 0,
                swapchain_image_usage: 0,
                readback_copy_count: 0,
                readback_byte_count: 0,
                readback_fnv1a64: 0,
                mesh_vertex_upload_bytes: 0,
                mesh_index_upload_bytes: 0,
                mesh_full_upload_bytes: 0,
                initial_texture_image_count: 0,
                texture_detach_count: 0,
                pipeline_creation_count: 0,
            },
            ngi: None,
            ngi_com: NgiComState::new(Dx7::captured()),
        }
    }

    /// World3D.dll stdCloseGame @0x14396..0x143eb, before texture releases.
    pub fn ngi_world3d_close_start_14396(&mut self) -> Result<(), String> {
        let ngi = self
            .ngi
            .as_mut()
            .ok_or("World3D.dll RVA 0x14396: no Ngi32 state")?;
        close_world_start_14396(ngi, &mut self.ngi_com.dx7)
    }

    /// Creates a live Vulkan smoke renderer bound to a live native window.
    ///
    /// # Errors
    ///
    /// Returns [`VulkanSmokeRendererError`] when Vulkan bootstrap, pipeline creation,
    /// memory allocation, or synchronization resource creation fails.

    pub fn new(
        create_info: &VulkanSmokeRendererCreateInfo,
    ) -> Result<Self, VulkanSmokeRendererError> {
        Self::new_with_terrain(create_info, None)
    }

    /// Creates the renderer with the Terrain.dll settings and CRT cells
    /// prepared at module attach by the game.
    pub fn new_with_terrain(
        create_info: &VulkanSmokeRendererCreateInfo,
        terrain: Option<(
            fparkan_terrain::settings::Settings,
            fparkan_terrain::shade_config::ErrorCells,
        )>,
    ) -> Result<Self, VulkanSmokeRendererError> {
        create_info
            .mesh
            .validate()
            .map_err(|context| VulkanSmokeRendererError::InvalidStaticMesh { context })?;
        if !create_info.camera.is_finite() {
            return Err(VulkanSmokeRendererError::InvalidStaticCamera {
                context: "non-finite clip_from_world matrix",
            });
        }
        let draw_texture_indices =
            resolve_draw_texture_indices(&create_info.mesh.draw_ranges, &create_info.materials)
                .map_err(|context| VulkanSmokeRendererError::InvalidStaticMesh { context })?;
        let bootstrap_progress = create_info.bootstrap_progress.as_ref();
        validate_triangle_shaders().map_err(VulkanSmokeRendererError::Shader)?;
        let surface_plan = plan_vulkan_surface(Some(create_info.native_handles))
            .map_err(VulkanSmokeRendererError::Surface)?;
        let mut instance_config = VulkanInstanceConfig::smoke(&create_info.application_name);
        instance_config
            .required_extensions
            .clone_from(&surface_plan.required_instance_extensions);
        instance_config.enable_validation = create_info.enable_validation;
        let instance = create_vulkan_instance_probe(&instance_config)
            .map_err(VulkanSmokeRendererError::Instance)?;
        if let Some(progress) = bootstrap_progress {
            progress.mark_loader_available();
            progress.mark_instance_created();
        }
        let validation = if create_info.enable_validation {
            Some(create_validation_messenger(&instance)?)
        } else {
            None
        };
        let surface = create_vulkan_surface_probe(&instance, Some(create_info.native_handles))
            .map_err(VulkanSmokeRendererError::Surface)?;
        if let Some(progress) = bootstrap_progress {
            progress.mark_surface_created();
        }
        let device = create_vulkan_logical_device_probe_for_request(
            &instance,
            &surface,
            create_info.drawable_extent,
            create_info.render_request,
        )
        .map_err(VulkanSmokeRendererError::LogicalDevice)?;
        if let Some(progress) = bootstrap_progress {
            progress.mark_logical_device_created();
        }
        // SAFETY: The physical device belongs to this live instance.
        let gpu = unsafe {
            instance
                .instance
                .get_physical_device_properties(device.physical_device())
        };
        let dx7 = Dx7::live(
            native_window(&create_info.native_handles),
            (gpu.vendor_id, gpu.device_id),
            create_info.ngi32_display.window_mode,
        )
        .map_err(|reason| VulkanSmokeRendererError::Ngi32Startup { reason })?;
        let swapchain = create_vulkan_swapchain_probe_for_extent(
            &instance,
            &surface,
            &device,
            create_info.drawable_extent,
            vk::SwapchainKHR::null(),
        )
        .map_err(VulkanSmokeRendererError::Swapchain)?;
        if let Some(progress) = bootstrap_progress {
            progress.mark_swapchain_created();
        }
        let command_pool = create_command_pool(&device)?;
        let vertex_buffer =
            match create_static_mesh_vertex_buffer(&instance, &device, &create_info.mesh) {
                Ok(buffer) => buffer,
                Err(error) => {
                    // SAFETY: The command pool belongs to this live logical device and is destroyed on setup failure.
                    unsafe { device.device().destroy_command_pool(command_pool, None) };
                    return Err(error);
                }
            };
        let index_buffer =
            match create_static_mesh_index_buffer(&instance, &device, &create_info.mesh) {
                Ok(buffer) => buffer,
                Err(error) => {
                    // SAFETY: The command pool belongs to this live logical device and is destroyed on setup failure.
                    unsafe { device.device().destroy_command_pool(command_pool, None) };
                    destroy_allocated_buffer(&device, &vertex_buffer);
                    return Err(error);
                }
            };
        // Keep the compatibility triangle path valid: a white base texel,
        // neutral detail texels and a transparent white overlay make the
        // additional terrain stages mathematically transparent.
        let fallback_texture = super::VulkanStaticTexture {
            width: 1,
            height: 1,
            rgba8: vec![255, 255, 255, 255],
            mip_levels: Vec::new(),
        };
        let fallback_detail_texture = super::VulkanStaticTexture {
            width: 1,
            height: 1,
            rgba8: vec![128, 128, 128, 255],
            mip_levels: Vec::new(),
        };
        let fallback_overlay_texture = super::VulkanStaticTexture {
            width: 1,
            height: 1,
            rgba8: vec![255, 255, 255, 0],
            mip_levels: Vec::new(),
        };
        // Equal source pixels and authored mip chains can share one image.
        // Dynamic updates detach their slot before changing a shared image.
        let texture_sources = if create_info.materials.is_empty() {
            vec![
                &fallback_texture,
                &fallback_detail_texture,
                &fallback_overlay_texture,
                &fallback_detail_texture,
            ]
        } else {
            let mut sources = Vec::with_capacity(create_info.materials.len() * 4);
            for material in &create_info.materials {
                sources.push(&material.texture);
                sources.push(
                    material
                        .detail_texture
                        .as_ref()
                        .unwrap_or(&fallback_detail_texture),
                );
                sources.push(
                    material
                        .overlay_texture
                        .as_ref()
                        .unwrap_or(&fallback_overlay_texture),
                );
                sources.push(
                    material
                        .overlay_detail_texture
                        .as_ref()
                        .unwrap_or(&fallback_detail_texture),
                );
            }
            sources
        };
        let (unique_sources, texture_slot_indices) = deduplicate_texture_sources(&texture_sources);
        let mut textures = Vec::with_capacity(unique_sources.len());
        for texture_source in unique_sources {
            let image =
                match create_static_texture_image(&instance, &device, command_pool, texture_source)
                {
                    Ok(image) => image,
                    Err(error) => {
                        for texture in &textures {
                            destroy_allocated_image(&device, texture);
                        }
                        // SAFETY: These resources belong to this live device and are rolled back before it drops.
                        unsafe { device.device().destroy_command_pool(command_pool, None) };
                        destroy_allocated_buffer(&device, &index_buffer);
                        destroy_allocated_buffer(&device, &vertex_buffer);
                        return Err(error);
                    }
                };
            textures.push(image);
        }
        let initial_texture_image_count = textures.len() as u64;
        let material_alphas = if create_info.materials.is_empty() {
            vec![[1.0, 0.0]]
        } else {
            create_info
                .materials
                .iter()
                .map(|material| {
                    [
                        material.diffuse_alpha,
                        material.overlay_diffuse_alpha.unwrap_or(0.0),
                    ]
                })
                .collect()
        };
        let material_lighting = if create_info.materials.is_empty() {
            vec![[[1.0; 3], [0.0; 3], [1.0; 3], [0.0; 3]]]
        } else {
            create_info
                .materials
                .iter()
                .map(|material| {
                    [
                        material.directional_rgb,
                        material.additive_rgb,
                        material.overlay_directional_rgb.unwrap_or([1.0; 3]),
                        material.overlay_additive_rgb.unwrap_or([0.0; 3]),
                    ]
                })
                .collect()
        };
        let material_uv_transforms = if create_info.materials.is_empty() {
            vec![[[0.0, 0.0, 1.0, 1.0]; 4]]
        } else {
            create_info
                .materials
                .iter()
                .map(|material| {
                    [
                        material.uv_transform,
                        material.detail_uv_transform,
                        material
                            .overlay_uv_transform
                            .unwrap_or([0.0, 0.0, 1.0, 1.0]),
                        material
                            .overlay_detail_uv_transform
                            .unwrap_or([0.0, 0.0, 1.0, 1.0]),
                    ]
                })
                .collect()
        };
        let material_unlit = if create_info.materials.is_empty() {
            vec![0.0]
        } else {
            create_info
                .materials
                .iter()
                .map(VulkanStaticMaterial::encoded_material_mode)
                .collect()
        };
        let material_specular = if create_info.materials.is_empty() {
            vec![[[0.0; 4]; 2]]
        } else {
            create_info
                .materials
                .iter()
                .map(|material| {
                    [
                        [
                            material.specular_rgb[0],
                            material.specular_rgb[1],
                            material.specular_rgb[2],
                            f32::from(material.specular_power),
                        ],
                        [
                            material.overlay_specular_rgb.unwrap_or([0.0; 3])[0],
                            material.overlay_specular_rgb.unwrap_or([0.0; 3])[1],
                            material.overlay_specular_rgb.unwrap_or([0.0; 3])[2],
                            f32::from(material.overlay_specular_power.unwrap_or(0)),
                        ],
                    ]
                })
                .collect()
        };
        let material_selectors = if create_info.materials.is_empty() {
            vec![0]
        } else {
            create_info
                .materials
                .iter()
                .map(|material| material.material_index)
                .collect()
        };
        let reflection_planes = super::reflection::mesh_reflection_planes(&create_info.mesh);
        let unsupported_nonplanar = create_info
            .mesh
            .draw_ranges
            .iter()
            .zip(&reflection_planes)
            .filter(|(range, plane)| range.terrain_reflection && plane.is_none())
            .count();
        let mut plane_heights = reflection_planes
            .iter()
            .flatten()
            .map(|z| z.to_bits())
            .collect::<Vec<_>>();
        plane_heights.sort_unstable();
        plane_heights.dedup();
        if !plane_heights.is_empty() {
            eprintln!("render_coverage planar_reflection_render_context_approx={} (native shifted window, depth range, sky center, target size and bump UV; remaining sky/fog/FX context is not matched; non-perspective cameras use mirror fallback)", plane_heights.len());
            // shortcut: Reuse main-view geometry until native reflected terrain selection is matched.
            eprintln!("render_coverage planar_reflection_geometry_approx={} (main-view terrain primitives reused; native reflected geometry selection not matched)", plane_heights.len());
            eprintln!("render_coverage planar_reflection_other_planes_unsupported={} (nearest active plane is reflected)", plane_heights.len().saturating_sub(1));
        }
        if unsupported_nonplanar != 0 {
            eprintln!("render_coverage planar_reflection_nonplanar_unsupported={unsupported_nonplanar} (ordinary terrain fallback)");
        }
        let mut frame_uniforms = super::VulkanFrameUniforms::from_camera(create_info.camera);
        if let Some(bounds) = super::reflection::mesh_reflection_bounds(&create_info.mesh) {
            frame_uniforms.embm_bounds = bounds;
            eprintln!("render_reflection embm_bounds={bounds:?}");
        }
        let mut renderer = Self {
            instance: Some(instance),
            validation,
            surface: Some(surface),
            device: Some(device),
            swapchain: Some(swapchain),
            command_pool,
            pipeline_cache: vk::PipelineCache::null(),
            swapchain_resources: None,
            back_buffer: None,
            swapchain_images: None,
            vertex_buffer: Some(vertex_buffer),
            index_buffer: Some(index_buffer),
            texture_slot_indices,
            textures,
            ngi_images: std::collections::BTreeMap::new(),
            ngi_slot_overrides: std::collections::BTreeMap::new(),
            vertex_count: create_info.mesh.vertices.len(),
            index_capacity: create_info.mesh.indices.len(),
            draw_range_capacities: create_info
                .mesh
                .draw_ranges
                .iter()
                .map(|range| range.index_count)
                .collect(),
            draw_ranges: create_info.mesh.draw_ranges.clone(),
            reflection_planes,
            draw_texture_indices,
            draw_order: (0..create_info.mesh.draw_ranges.len()).collect(),
            draw_range_sort_inputs: vec![None; create_info.mesh.draw_ranges.len()],
            terrain_queues: std::array::from_fn(|_| SortedPackets::new_1f8b0()),
            terrain_sorted_counts: [0; 3],
            terrain_effect_ranges: vec![None; create_info.mesh.draw_ranges.len()],
            draw_order_dirty: false,
            scene_append_order: None,
            draw_range_world_queue: vec![None; create_info.mesh.draw_ranges.len()],
            draw_range_diffuse_alpha_overrides: vec![None; create_info.mesh.draw_ranges.len()],
            world_transparent_background_ranges: Vec::new(),
            draw_range_base_pipeline_states: create_info
                .mesh
                .draw_ranges
                .iter()
                .map(|range| range.pipeline_state)
                .collect(),
            material_alphas,
            material_lighting,
            material_uv_transforms,
            material_unlit,
            material_specular,
            material_selectors,
            material_specular_dirty: true,
            readback_enabled: false,
            camera: create_info.camera,
            terrain_camera: None,
            terrain_view_logged: false,
            sky_screen_range: None,
            terrain_sky_logged: false,
            terrain_scene_clear_logged: false,
            terrain_sky_draws_logged: false,
            terrain_sorted_logged: [false; 3],
            terrain_effect_draws_logged: [false; 2],
            frame_uniforms,
            cockpit_layers: None,
            terrain_near_logged: [false; 2],
            terrain_near_draws_logged: [false; 2],
            instrument_view_logged: [false; 2],
            instrument_draws_logged: [false; 2],
            instrument_clears_logged: [[false; 2]; 2],
            model_previews: Vec::new(),
            preview_mesh: None,
            point_lights: Vec::new(),
            point_lights_explicit: false,
            frame_sync: Vec::new(),
            images_in_flight: Vec::new(),
            current_frame: 0,
            readback_ready: false,
            depth_request: create_info.render_request.depth,
            pending_extent: None,
            swapchain_recreate_count: 0,
            ngi: None,
            ngi_com: NgiComState::new(dx7),
            report: VulkanSmokeRendererReport {
                portability_enumeration: instance_config.enable_portability_enumeration,
                portability_subset_enabled: false,
                device_name: String::new(),
                graphics_queue_family: 0,
                present_queue_family: 0,
                enabled_extension_count: 0,
                swapchain_extent: (0, 0),
                swapchain_image_count: 0,
                swapchain_image_format: 0,
                swapchain_image_usage: 0,
                readback_copy_count: 0,
                readback_byte_count: 0,
                readback_fnv1a64: 0,
                mesh_vertex_upload_bytes: 0,
                mesh_index_upload_bytes: 0,
                mesh_full_upload_bytes: 0,
                initial_texture_image_count,
                texture_detach_count: 0,
                pipeline_creation_count: 0,
            },
        };
        // SAFETY: This cache is owned by the renderer and only used from its
        // exclusive methods; it outlives every pipeline creation and swapchain.
        renderer.pipeline_cache = unsafe {
            renderer
                .device_ref()?
                .device()
                .create_pipeline_cache(&vk::PipelineCacheCreateInfo::default(), None)
        }
        .map_err(|result| VulkanSmokeRendererError::VulkanOperation {
            context: "vkCreatePipelineCache",
            result,
        })?;
        let ngi = renderer.start_ngi32(&create_info.ngi32_display, terrain)?;
        renderer.ngi = Some(Box::new(ngi));
        renderer.realize_ngi32_surfaces()?;
        renderer.rebuild_swapchain_resources()?;
        renderer.rebuild_swapchain_images()?;
        let device_ref = renderer.device_ref()?;
        let swapchain_ref = renderer.swapchain_ref()?;
        renderer.report = VulkanSmokeRendererReport {
            portability_enumeration: renderer
                .instance
                .as_ref()
                .is_some_and(|instance| instance.report.create_flags != 0),
            portability_subset_enabled: device_ref
                .report
                .enabled_extensions
                .iter()
                .any(|extension| extension == KHR_PORTABILITY_SUBSET_EXTENSION),
            device_name: device_ref.report.device_name.clone(),
            graphics_queue_family: device_ref.report.graphics_queue_family,
            present_queue_family: device_ref.report.present_queue_family,
            enabled_extension_count: device_ref
                .report
                .enabled_extensions
                .len()
                .try_into()
                .unwrap_or(u32::MAX),
            swapchain_extent: swapchain_ref.report.plan.extent,
            swapchain_image_count: swapchain_ref.report.image_count,
            swapchain_image_format: swapchain_ref.report.plan.format.format,
            swapchain_image_usage: swapchain_ref.report.plan.image_usage,
            readback_copy_count: 0,
            readback_byte_count: 0,
            readback_fnv1a64: 0,
            mesh_vertex_upload_bytes: 0,
            mesh_index_upload_bytes: 0,
            mesh_full_upload_bytes: 0,
            initial_texture_image_count,
            texture_detach_count: 0,
            pipeline_creation_count: renderer.report.pipeline_creation_count,
        };
        Ok(renderer)
    }

    /// Returns the current bootstrap report.
    #[must_use]
    pub const fn report(&self) -> &VulkanSmokeRendererReport {
        &self.report
    }

    /// Returns measured validation counters and VUIDs.
    #[must_use]
    pub fn validation_report(&self) -> VulkanValidationReport {
        self.validation.as_ref().map_or(
            VulkanValidationReport {
                warning_count: 0,
                error_count: 0,
                vuids: Vec::new(),
            },
            VulkanValidationMessenger::report,
        )
    }

    /// Returns the measured swapchain recreation count.
    #[must_use]
    pub const fn swapchain_recreate_count(&self) -> u32 {
        self.swapchain_recreate_count
    }

    /// Returns the camera that will be uploaded for the next recorded frame.
    #[must_use]
    pub const fn camera(&self) -> super::VulkanStaticCamera {
        self.camera
    }

    /// Returns the frame state uploaded before the next recorded frame.
    #[must_use]
    pub const fn frame_uniforms(&self) -> super::VulkanFrameUniforms {
        self.frame_uniforms
    }

    fn active_reflection_plane(&self) -> Option<f32> {
        // shortcut: one target serves the nearest active water height; add per-plane targets
        // when accepting maps whose visible water surfaces have different heights.
        self.draw_ranges
            .iter()
            .zip(&self.reflection_planes)
            .filter(|(range, _)| range.index_count != 0)
            .filter_map(|(_, plane)| *plane)
            .filter(|&z| z < self.frame_uniforms.camera_position[2])
            .min_by(|a, b| {
                (self.frame_uniforms.camera_position[2] - a)
                    .abs()
                    .total_cmp(&(self.frame_uniforms.camera_position[2] - b).abs())
            })
    }

    /// Replaces the camera for subsequent frames without recreating GPU resources.
    ///
    /// # Errors
    ///
    /// Returns [`VulkanSmokeRendererError::InvalidStaticCamera`] when a matrix
    /// element is non-finite. The caller must update only between
    /// [`Self::draw_frame`] calls on the renderer-owning thread.
    pub fn set_camera(
        &mut self,
        camera: super::VulkanStaticCamera,
    ) -> Result<(), VulkanSmokeRendererError> {
        if !camera.is_finite() {
            return Err(VulkanSmokeRendererError::InvalidStaticCamera {
                context: "non-finite clip_from_world matrix",
            });
        }
        self.draw_order_dirty |= self.terrain_camera.is_some();
        self.terrain_camera = None;
        self.camera = camera;
        self.frame_uniforms.clip_from_world = camera.clip_from_world;
        Ok(())
    }

    /// Submits the mission camera sample for the next Terrain renderer calls.
    pub fn set_terrain_camera(
        &mut self,
        transform: RawCameraTransform,
        fov: f32,
        use_reflections: u32,
        first_overlay: usize,
        cockpit_projection: Option<CockpitTerrainProjection>,
    ) -> Result<(), VulkanSmokeRendererError> {
        let fov = cockpit_projection.map_or(fov, |projection| f32::from_bits(projection.words[2]));
        if !transform
            .words
            .iter()
            .all(|&word| f32::from_bits(word).is_finite())
            || !fov.is_finite()
            || fov <= 0.0
            || fov >= std::f32::consts::PI
        {
            return Err(VulkanSmokeRendererError::InvalidStaticCamera {
                context: "Terrain.dll RVA 0x4d3d0: invalid camera matrix or field of view",
            });
        }
        if first_overlay > self.draw_ranges.len() {
            return Err(VulkanSmokeRendererError::InvariantViolation {
                context: "Terrain.dll RVA 0x1e870: first overlay range is outside the scene",
            });
        }
        self.draw_order_dirty |= self.terrain_camera.is_none();
        self.terrain_camera = Some(TerrainCameraSample {
            transform,
            fov,
            use_reflections,
            first_overlay,
            cockpit_projection,
        });
        Ok(())
    }

    /// Activates the group-4 range mapping. Row 0 follows the ordinary
    /// primary world queue; rows 9 and 10 follow the Terrain near layers.
    pub fn set_cockpit_layers(
        &mut self,
        active: Option<(std::ops::Range<usize>, &[u8], usize)>,
    ) -> Result<(), VulkanSmokeRendererError> {
        if let Some((ranges, rows, draw_before)) = &active {
            if ranges.is_empty()
                || ranges.end > self.draw_ranges.len()
                || rows.len() != ranges.len()
                || *draw_before > self.draw_ranges.len()
                || rows.iter().any(|row| !matches!(row, 0 | 9 | 10))
            {
                return Err(VulkanSmokeRendererError::InvalidStaticMesh {
                    context: "Terrain.dll RVA 0x296f0: invalid active cockpit layer mapping",
                });
            }
        }
        let unchanged = match (&self.cockpit_layers, &active) {
            (None, None) => true,
            (Some(current), Some((ranges, rows, draw_before))) => {
                current.ranges == *ranges
                    && current.rows == *rows
                    && current.draw_before == *draw_before
            }
            _ => false,
        };
        if !unchanged {
            self.cockpit_layers = active.map(|(ranges, rows, draw_before)| CockpitLayers {
                ranges,
                rows: rows.to_vec(),
                draw_before,
            });
            self.draw_order_dirty = true;
        }
        // Selection is applied after world range updates. Those updates may
        // have assigned world transparencies to the newly selected component.
        if let Some(active) = &self.cockpit_layers {
            for (range, &row) in active.ranges.clone().zip(&active.rows) {
                if row != 0 {
                    self.draw_ranges[range].pipeline_state.depth =
                        self.draw_range_base_pipeline_states[range].depth;
                }
            }
        }
        Ok(())
    }

    /// Replaces lighting, fog, camera-position and matrix state for
    /// subsequent frames without recreating GPU resources.
    ///
    /// # Errors
    ///
    /// Returns [`VulkanSmokeRendererError::InvalidStaticCamera`] when any
    /// submitted value is non-finite. The caller must update only between
    /// [`Self::draw_frame`] calls on the renderer-owning thread.
    pub fn set_frame_uniforms(
        &mut self,
        frame_uniforms: super::VulkanFrameUniforms,
    ) -> Result<(), VulkanSmokeRendererError> {
        if !frame_uniforms.is_finite() {
            return Err(VulkanSmokeRendererError::InvalidStaticCamera {
                context: "non-finite frame uniform",
            });
        }
        self.camera.clip_from_world = frame_uniforms.clip_from_world;
        if self.terrain_camera.is_none()
            && self.frame_uniforms.camera_position.map(f32::to_bits)
                != frame_uniforms.camera_position.map(f32::to_bits)
        {
            self.draw_order_dirty = true;
        }
        self.frame_uniforms = frame_uniforms;
        Ok(())
    }

    /// Replaces the complete dynamic point-light set for subsequent frames.
    ///
    /// The storage buffer grows on demand and rejects counts beyond the
    /// device's `maxStorageBufferRange`; it never truncates scene lights.
    /// Values are uploaded to the current fence-safe frame slot by
    /// [`Self::draw_frame`].
    pub fn set_point_lights(
        &mut self,
        point_lights: &[super::VulkanPointLight],
    ) -> Result<(), VulkanSmokeRendererError> {
        let max_count = self.resources_ref()?.max_point_light_count;
        if point_lights.len() > max_count {
            return Err(VulkanSmokeRendererError::InvalidPointLights {
                context: "point-light count exceeds maxStorageBufferRange",
            });
        }
        if point_lights.iter().any(|light| {
            !light
                .position
                .into_iter()
                .chain(light.rgb)
                .chain([light.range])
                .chain(light.coefficients)
                .all(f32::is_finite)
        }) {
            return Err(VulkanSmokeRendererError::InvalidPointLights {
                context: "non-finite point-light field",
            });
        }
        self.point_lights.clear();
        self.point_lights.extend_from_slice(point_lights);
        self.point_lights_explicit = true;
        Ok(())
    }

    /// Enables the optional back-buffer copy used by screenshot/readback
    /// callers. Runtime frames leave it disabled to avoid a transfer every
    /// frame.
    pub fn set_readback_enabled(&mut self, enabled: bool) {
        self.readback_enabled = enabled;
        if !enabled {
            self.readback_ready = false;
        }
    }

    /// Replaces the shared vertex allocation between frames.
    ///
    /// The initial mesh owns enough vertices for the scene's dynamic slots;
    /// callers update those slots in place as camera-relative environment
    /// geometry moves. Submitted readers finish before the host-visible write so
    /// no submitted command can observe a partial update.
    pub fn update_vertices(
        &mut self,
        vertices: &[super::VulkanStaticVertex],
    ) -> Result<(), VulkanSmokeRendererError> {
        if vertices.len() != self.vertex_count {
            return Err(VulkanSmokeRendererError::InvalidStaticMesh {
                context: "updated static mesh vertex count differs from allocation",
            });
        }
        self.wait_for_submitted_frames()?;
        write_static_mesh_vertex_buffer(self.device_ref()?, self.vertex_buffer_ref()?, 0, vertices)
    }

    /// Uploads the current shared mesh while retaining dynamic draw state.
    ///
    /// Environment geometry and projected shadow geometry share the original
    /// vertex/index allocations. `geometry_ranges` carries only the ranges
    /// whose index segment changed; material selection, blend/depth state,
    /// transparency classification, and active counts owned by other setters
    /// remain untouched. The allocations grow to the largest submitted frame
    /// and never grow for a frame that fits the retained capacity.
    /// `unchanged_vertices` and `unchanged_indices` retain prefixes already
    /// uploaded by the caller; only the remaining suffixes are written. A
    /// growing allocation receives the full slice, including its prefix.
    ///
    /// A range with `index_count == 0` is valid and disables that range for the
    /// frame. The mesh itself still needs at least one vertex and one index so
    /// Vulkan never receives a zero-sized allocation.
    pub fn update_mesh_geometry(
        &mut self,
        vertices: &[super::VulkanStaticVertex],
        indices: &[u32],
        geometry_ranges: &[super::VulkanDynamicDrawRange],
        unchanged_vertices: usize,
        unchanged_indices: usize,
    ) -> Result<(), VulkanSmokeRendererError> {
        validate_geometry_upload(
            vertices,
            indices,
            &self.draw_ranges[..self
                .preview_mesh
                .as_ref()
                .map_or(self.draw_ranges.len(), |mesh| mesh.range_start)],
            geometry_ranges,
            self.vertex_count,
            self.index_capacity,
        )?;
        let vertex_upload =
            geometry_upload_range(vertices.len(), unchanged_vertices, self.vertex_count)?;
        let index_upload =
            geometry_upload_range(indices.len(), unchanged_indices, self.index_capacity)?;

        let vertex_grew = vertices.len() > self.vertex_count;
        let index_grew = indices.len() > self.index_capacity;

        if !vertex_upload.is_empty() || !index_upload.is_empty() {
            self.wait_for_submitted_frames()?;
        }

        let (new_vertex_buffer, new_index_buffer) = if vertex_grew || index_grew {
            let instance = self.instance_ref()?;
            let device = self.device_ref()?;
            let new_vertex_buffer = if vertex_grew {
                Some(create_vertex_buffer(instance, device, vertices)?)
            } else {
                None
            };
            let new_index_buffer = if index_grew {
                match create_index_buffer(instance, device, indices) {
                    Ok(buffer) => Some(buffer),
                    Err(error) => {
                        if let Some(buffer) = new_vertex_buffer.as_ref() {
                            destroy_allocated_buffer(device, buffer);
                        }
                        return Err(error);
                    }
                }
            } else {
                None
            };
            if !vertex_grew {
                if let Err(error) = write_static_mesh_vertex_buffer(
                    device,
                    self.vertex_buffer_ref()?,
                    vertex_upload.start,
                    &vertices[vertex_upload.clone()],
                ) {
                    if let Some(buffer) = new_vertex_buffer.as_ref() {
                        destroy_allocated_buffer(device, buffer);
                    }
                    if let Some(buffer) = new_index_buffer.as_ref() {
                        destroy_allocated_buffer(device, buffer);
                    }
                    return Err(error);
                }
            }
            if !index_grew {
                if let Err(error) = write_static_mesh_index_buffer(
                    device,
                    self.index_buffer_ref()?,
                    index_upload.start,
                    &indices[index_upload.clone()],
                ) {
                    if let Some(buffer) = new_vertex_buffer.as_ref() {
                        destroy_allocated_buffer(device, buffer);
                    }
                    if let Some(buffer) = new_index_buffer.as_ref() {
                        destroy_allocated_buffer(device, buffer);
                    }
                    return Err(error);
                }
            }
            (new_vertex_buffer, new_index_buffer)
        } else {
            let device = self.device_ref()?;
            write_static_mesh_vertex_buffer(
                device,
                self.vertex_buffer_ref()?,
                vertex_upload.start,
                &vertices[vertex_upload.clone()],
            )?;
            write_static_mesh_index_buffer(
                device,
                self.index_buffer_ref()?,
                index_upload.start,
                &indices[index_upload.clone()],
            )?;
            (None, None)
        };

        if let Some(buffer) = new_vertex_buffer {
            let old = self.vertex_buffer.replace(buffer);
            if let Some(old) = old {
                destroy_allocated_buffer(self.device_ref()?, &old);
            }
            self.vertex_count = vertices.len();
        }
        if let Some(buffer) = new_index_buffer {
            let old = self.index_buffer.replace(buffer);
            if let Some(old) = old {
                destroy_allocated_buffer(self.device_ref()?, &old);
            }
            self.index_capacity = indices.len();
        }

        apply_geometry_range_updates(
            &mut self.draw_ranges,
            &mut self.draw_range_capacities,
            &self.draw_range_world_queue,
            geometry_ranges,
            &mut self.draw_order_dirty,
        );
        self.report.mesh_vertex_upload_bytes = self
            .report
            .mesh_vertex_upload_bytes
            .saturating_add((vertex_upload.len() as u64).saturating_mul(56));
        self.report.mesh_index_upload_bytes = self
            .report
            .mesh_index_upload_bytes
            .saturating_add((index_upload.len() as u64).saturating_mul(4));
        self.report.mesh_full_upload_bytes = self
            .report
            .mesh_full_upload_bytes
            .saturating_add((vertices.len() as u64).saturating_mul(56))
            .saturating_add((indices.len() as u64).saturating_mul(4));
        Ok(())
    }

    /// Replaces one material texture in place while retaining its descriptor
    /// set and sampler.  This is used by dynamic fixed-size atlases such as
    /// the native 256 by 256 projected-shadow texture.
    ///
    /// The updated image must have the same dimensions and generated/authored
    /// mip count as the texture allocated during renderer creation.  The
    /// renderer waits for submitted readers before the transfer, so callers may invoke
    /// this between frame updates without taking ownership of Vulkan handles.
    pub fn update_material_texture(
        &mut self,
        material_index: usize,
        texture_slot: usize,
        texture: &super::VulkanStaticTexture,
    ) -> Result<(), VulkanSmokeRendererError> {
        if texture_slot >= 4 {
            return Err(VulkanSmokeRendererError::InvalidStaticTexture {
                context: "dynamic material texture slot is out of bounds",
            });
        }
        let logical_texture_index = material_index
            .checked_mul(4)
            .and_then(|index| index.checked_add(texture_slot))
            .ok_or(VulkanSmokeRendererError::InvalidStaticTexture {
                context: "dynamic material texture index overflows address space",
            })?;
        if self.ngi_slot_overrides.contains_key(&logical_texture_index) {
            return Err(VulkanSmokeRendererError::InvalidStaticTexture {
                context: "material slot is bound to an Ngi32 texture",
            });
        }
        let texture_index = self
            .texture_slot_indices
            .get(logical_texture_index)
            .copied()
            .ok_or(VulkanSmokeRendererError::InvalidStaticTexture {
                context: "dynamic material texture index is out of bounds",
            })?;
        if self.textures.get(texture_index).is_none() {
            return Err(VulkanSmokeRendererError::InvalidStaticTexture {
                context: "dynamic material texture index is out of bounds",
            });
        }
        self.wait_for_submitted_frames()?;
        let shared_texture = self
            .texture_slot_indices
            .iter()
            .filter(|mapped_index| **mapped_index == texture_index)
            .count()
            > 1;
        if shared_texture {
            // One image can serve many logical slots. Detach the
            // requested slot before uploading so this public update method
            // keeps its one-material/one-slot semantics.
            let image = {
                let instance = self.instance_ref()?;
                let device = self.device_ref()?;
                create_static_texture_image(instance, device, self.command_pool, texture)?
            };
            let new_texture_index = self.textures.len();
            self.textures.push(image);
            self.texture_slot_indices[logical_texture_index] = new_texture_index;
            self.report.texture_detach_count = self.report.texture_detach_count.saturating_add(1);
            let device = self.device_ref()?;
            let resources = self.resources_ref()?;
            update_material_texture_descriptor(
                device,
                resources,
                material_index,
                texture_slot,
                &self.textures[new_texture_index],
            )
        } else {
            let instance = self.instance_ref()?;
            let device = self.device_ref()?;
            let image = self.textures.get(texture_index).ok_or(
                VulkanSmokeRendererError::InvalidStaticTexture {
                    context: "dynamic material texture index is out of bounds",
                },
            )?;
            update_static_texture_image(instance, device, self.command_pool, image, texture)
        }
    }

    /// Binds the Ngi32 texture object `texture` to slot `slot` of the scene
    /// material `material_index`: [`Self::bind_ngi_textures`] for one slot.
    ///
    /// # Errors
    ///
    /// The errors of [`Self::bind_ngi_textures`].
    pub fn bind_ngi_texture(
        &mut self,
        material_index: usize,
        slot: usize,
        texture: u32,
    ) -> Result<(), VulkanSmokeRendererError> {
        self.bind_ngi_textures(&[(material_index, slot, texture)])
    }

    /// Binds Ngi32 texture objects to slots of scene materials: each entry
    /// of `bindings` is (scene material, slot, texture object). The texels
    /// of a texture's surface chain (texture +0x34 and the levels attached
    /// below it, as the Dx7 model keeps them after 0xf9b0's Unlock) become
    /// a Vulkan image in the surface's pixel format, made once per surface,
    /// and the slot's descriptor samples it from now on, also after a
    /// descriptor rebuild. The image lives until the device goes. For a
    /// surface whose image exists only the levels' Unlock counts are
    /// compared; the texels are not read again. The descriptors of all
    /// entries are written after one wait for the submitted frames.
    ///
    /// # Errors
    ///
    /// Returns [`VulkanSmokeRendererError::InvalidStaticTexture`] when a
    /// `texture` is not an Ngi32 texture with a surface, a level is locked,
    /// or a slot is not a scene material slot, and the Vulkan errors of
    /// the image upload.
    pub fn bind_ngi_textures(
        &mut self,
        bindings: &[(usize, usize, u32)],
    ) -> Result<(), VulkanSmokeRendererError> {
        let invalid = |context| VulkanSmokeRendererError::InvalidStaticTexture { context };
        let locked = "a level of the bound Ngi32 texture is locked or not a texture surface";
        let mut writes = Vec::with_capacity(bindings.len());
        for &(material_index, slot, texture) in bindings {
            let ngi = self
                .ngi
                .as_ref()
                .ok_or(VulkanSmokeRendererError::InvariantViolation {
                    context: "Ngi32 renderer image",
                })?;
            if !ngi.heap.blocks.contains_key(&texture)
                || ngi.heap.word(texture, 0) != TEXTURE_VTABLE
            {
                return Err(invalid("the bound object is not an Ngi32 texture"));
            }
            let surface = ngi.heap.word(texture.wrapping_add(0x34), 0);
            if surface == 0 {
                return Err(invalid("the bound Ngi32 texture has no surface"));
            }
            if let Some(image) = self.ngi_images.get(&surface) {
                let mut unlocks = Vec::with_capacity(image.unlocks.len());
                let mut next = Some(surface);
                while let Some(level) = next {
                    let (_, attached, _, count) = self
                        .ngi_com
                        .dx7
                        .texture_level(level)
                        .ok_or(invalid(locked))?;
                    unlocks.push(count);
                    next = attached;
                }
                assert!(
                    image.unlocks == unlocks,
                    "the texels of surface {surface:#x} changed after its Vulkan image was \
                     made: re-upload after a new Lock is not modelled before S11"
                );
            } else {
                let mut levels = Vec::new();
                let mut unlocks = Vec::new();
                let mut next = Some(surface);
                while let Some(level) = next {
                    let (desc, attached, words, count) = self
                        .ngi_com
                        .dx7
                        .texture_level(level)
                        .ok_or(invalid(locked))?;
                    levels.push((desc, ngi_level_bytes(&desc, words)));
                    unlocks.push(count);
                    next = attached;
                }
                let (format, components) = ngi_vk_format(
                    levels[0].0[18..26]
                        .try_into()
                        .expect("DDPIXELFORMAT of 8 dwords"),
                );
                let sizes: Vec<(u32, u32, &[u8])> = levels
                    .iter()
                    .map(|(desc, bytes)| (desc[3], desc[2], bytes.as_slice()))
                    .collect();
                let image = create_ngi_texture_image(
                    self.instance_ref()?,
                    self.device_ref()?,
                    self.command_pool,
                    &sizes,
                    format,
                    components,
                )?;
                self.ngi_images.insert(surface, NgiImage { image, unlocks });
            }
            if slot >= 4 {
                return Err(invalid("Ngi32 texture slot is out of bounds"));
            }
            let logical = material_index
                .checked_mul(4)
                .and_then(|index| index.checked_add(slot))
                .filter(|&logical| logical < self.texture_slot_indices.len())
                .ok_or(invalid("Ngi32 texture material is not a scene material"))?;
            self.ngi_slot_overrides.insert(logical, surface);
            writes.push((material_index, slot, surface));
        }
        if self.swapchain_resources.is_some() && !writes.is_empty() {
            self.wait_for_submitted_frames()?;
            let device = self.device_ref()?;
            let resources = self.resources_ref()?;
            for (material_index, slot, surface) in writes {
                update_material_texture_descriptor(
                    device,
                    resources,
                    material_index,
                    slot,
                    &self.ngi_images[&surface].image,
                )?;
            }
        }
        Ok(())
    }

    /// The alpha the GPU samples from slot `slot` of scene material
    /// `material_index` when [`Self::bind_ngi_textures`] bound an Ngi32
    /// texture there: the surface handle (texture +0x34, one plane per
    /// surface) and the alpha of its top level, read from the same words of
    /// the Dx7 model the image was uploaded from. `None` when the slot has
    /// no Ngi32 texture.
    ///
    /// # Errors
    ///
    /// Returns [`VulkanSmokeRendererError::InvalidStaticTexture`] when the
    /// surface's top level is locked or not a texture surface.
    pub fn ngi_slot_alpha(
        &self,
        material_index: usize,
        slot: usize,
    ) -> Result<Option<NgiSlotAlpha>, VulkanSmokeRendererError> {
        let Some(&surface) = material_index
            .checked_mul(4)
            .and_then(|index| index.checked_add(slot))
            .filter(|_| slot < 4)
            .and_then(|logical| self.ngi_slot_overrides.get(&logical))
        else {
            return Ok(None);
        };
        let (desc, _, words, _) = self.ngi_com.dx7.texture_level(surface).ok_or(
            VulkanSmokeRendererError::InvalidStaticTexture {
                context: "a level of the bound Ngi32 texture is locked or not a texture surface",
            },
        )?;
        Ok(Some(NgiSlotAlpha {
            surface,
            plane: ngi_level_alpha(&desc, words),
        }))
    }

    /// The number of Vulkan images made for Ngi32 texture objects.
    #[must_use]
    pub fn ngi_image_count(&self) -> usize {
        self.ngi_images.len()
    }

    /// Changes one draw range's active index count while retaining its
    /// pipeline and material selector.  This lets a fixed-capacity weather
    /// allocation draw only the particles emitted in the current frame.
    pub fn set_draw_range_index_count(
        &mut self,
        range_index: usize,
        index_count: u32,
    ) -> Result<(), VulkanSmokeRendererError> {
        if index_count % 3 != 0 {
            return Err(VulkanSmokeRendererError::InvalidStaticMesh {
                context: "dynamic draw range index count is not a triangle count",
            });
        }
        let capacity = self.draw_range_capacities.get(range_index).copied().ok_or(
            VulkanSmokeRendererError::InvalidStaticMesh {
                context: "dynamic draw range index is out of bounds",
            },
        )?;
        if index_count > capacity {
            return Err(VulkanSmokeRendererError::InvalidStaticMesh {
                context: "dynamic draw range exceeds its index allocation",
            });
        }
        let range = self.draw_ranges.get_mut(range_index).ok_or(
            VulkanSmokeRendererError::InvalidStaticMesh {
                context: "dynamic draw range index is out of bounds",
            },
        )?;
        let world_queue = self
            .draw_range_world_queue
            .get(range_index)
            .copied()
            .ok_or(VulkanSmokeRendererError::InvalidStaticMesh {
                context: "dynamic draw range index is out of bounds",
            })?;
        mark_draw_order_dirty_on_activity_change(
            world_queue,
            range.index_count,
            index_count,
            &mut self.draw_order_dirty,
        );
        range.index_count = index_count;
        Ok(())
    }

    /// Overrides one draw's diffuse alpha without changing its shared material.
    pub fn set_draw_range_diffuse_alpha_override(
        &mut self,
        range_index: usize,
        diffuse_alpha: Option<f32>,
    ) -> Result<(), VulkanSmokeRendererError> {
        if diffuse_alpha.is_some_and(|alpha| !alpha.is_finite() || !(0.0..=1.0).contains(&alpha)) {
            return Err(VulkanSmokeRendererError::InvalidStaticMesh {
                context: "dynamic draw-range diffuse alpha must be finite and 0..1",
            });
        }
        let alpha_override = self
            .draw_range_diffuse_alpha_overrides
            .get_mut(range_index)
            .ok_or(VulkanSmokeRendererError::InvalidStaticMesh {
                context: "dynamic draw-range alpha index is out of bounds",
            })?;
        *alpha_override = diffuse_alpha;
        Ok(())
    }

    /// Sets the native per-range alpha reference in legacy 0..=255 units.
    ///
    /// Zero remains an explicit value; use the native-default constant when
    /// matching the renderer's initial state. The update is dynamic and does
    /// not recreate a graphics pipeline.
    pub fn set_draw_range_alpha_test_reference(
        &mut self,
        range_index: usize,
        alpha_test_reference: u8,
    ) -> Result<(), VulkanSmokeRendererError> {
        let range = self.draw_ranges.get_mut(range_index).ok_or(
            VulkanSmokeRendererError::InvalidStaticMesh {
                context: "dynamic draw range index is out of bounds",
            },
        )?;
        range.alpha_test_reference = alpha_test_reference;
        Ok(())
    }

    /// Applies the active MAT0 phase's blend and alpha-test category to one
    /// range while retaining its authored depth and cull state.
    pub fn set_draw_range_material_category(
        &mut self,
        range_index: usize,
        category: u8,
    ) -> Result<(), VulkanSmokeRendererError> {
        let base_state = *self
            .draw_range_base_pipeline_states
            .get(range_index)
            .ok_or(VulkanSmokeRendererError::InvalidStaticMesh {
                context: "dynamic draw range index is out of bounds",
            })?;
        let world_queue = self
            .draw_range_world_queue
            .get(range_index)
            .copied()
            .ok_or(VulkanSmokeRendererError::InvalidStaticMesh {
                context: "dynamic draw range index is out of bounds",
            })?;
        // Fixed sky, sprite, weather, and shadow ranges own explicit states.
        // MAT0 categories apply only after a range has entered the world queue.
        let (next_base, next_state) = world_material_pipeline_states(
            base_state,
            category,
            world_queue.map(|transparent| {
                near_world_transparency(
                    transparent,
                    self.cockpit_layers
                        .as_ref()
                        .and_then(|active| active.row(range_index)),
                )
            }),
        )
        .ok_or(VulkanSmokeRendererError::InvalidStaticMesh {
            context: "MAT0 pipeline category is outside the native 0..=4 table",
        })?;
        let range = self.draw_ranges.get_mut(range_index).ok_or(
            VulkanSmokeRendererError::InvalidStaticMesh {
                context: "dynamic draw range index is out of bounds",
            },
        )?;
        self.draw_range_base_pipeline_states[range_index] = next_base;
        range.pipeline_state = next_state;
        Ok(())
    }

    /// Registers the transformed sky background range (the shared gradient
    /// material is also used by the projected dome).
    pub fn set_sky_screen_range(
        &mut self,
        range: Option<usize>,
    ) -> Result<(), VulkanSmokeRendererError> {
        if range.is_some_and(|index| index >= self.draw_ranges.len()) {
            return Err(VulkanSmokeRendererError::InvalidStaticMesh {
                context: "sky screen range is out of bounds",
            });
        }
        self.sky_screen_range = range;
        Ok(())
    }

    /// Places screen, nebula, dome, disk, and cloud ranges between opaque and transparent
    /// world draws. The list is explicit so unrelated fixed passes keep their
    /// established order.
    pub fn set_world_transparent_background_ranges(
        &mut self,
        range_indices: &[usize],
    ) -> Result<(), VulkanSmokeRendererError> {
        let mut seen = vec![false; self.draw_ranges.len()];
        for &range_index in range_indices {
            let Some(slot) = seen.get_mut(range_index) else {
                return Err(VulkanSmokeRendererError::InvalidStaticMesh {
                    context: "world background range index is out of bounds",
                });
            };
            if *slot || self.draw_range_world_queue[range_index].is_some() {
                return Err(VulkanSmokeRendererError::InvalidStaticMesh {
                    context: "world background range is duplicated or already queued",
                });
            }
            *slot = true;
        }
        self.world_transparent_background_ranges = range_indices.to_vec();
        self.draw_order_dirty = true;
        Ok(())
    }

    /// Marks a draw range as belonging to the native transparent queue.
    ///
    /// The flag is deliberately independent of the blend category: native
    /// materials can blend while retaining depth writes, and some alpha
    /// materials are depth-tested opaque.  When enabled, a range that uses a
    /// depth attachment switches to depth-test/read-only.  The original depth
    /// state is retained so disabling the flag restores the caller's state.
    ///
    /// The transparent flag only participates in the world draw order. Without
    /// explicit backgrounds, opaque and transparent ranges replace the
    /// existing world slots. With explicit backgrounds, opaque ranges compact
    /// into those slots and the sorted transparent ranges are inserted after
    /// the last background; unrelated fixed ranges keep relative order but
    /// may shift slots.
    pub fn set_draw_range_transparency(
        &mut self,
        range_index: usize,
        transparent: bool,
    ) -> Result<(), VulkanSmokeRendererError> {
        if self
            .world_transparent_background_ranges
            .contains(&range_index)
        {
            return Err(VulkanSmokeRendererError::InvalidStaticMesh {
                context: "world background range cannot join the world queue",
            });
        }
        let base_state = *self
            .draw_range_base_pipeline_states
            .get(range_index)
            .ok_or(VulkanSmokeRendererError::InvalidStaticMesh {
                context: "dynamic draw range index is out of bounds",
            })?;
        let range = self.draw_ranges.get_mut(range_index).ok_or(
            VulkanSmokeRendererError::InvalidStaticMesh {
                context: "dynamic draw range index is out of bounds",
            },
        )?;
        let row = self
            .cockpit_layers
            .as_ref()
            .and_then(|active| active.row(range_index));
        let next_state =
            apply_world_transparency(base_state, near_world_transparency(transparent, row));
        range.pipeline_state = next_state;
        // Calling this setter opts the range into the world queue.  Fixed
        // screen/sky/weather ranges remain `None` because their pass order is
        // intentionally owned by the caller.
        set_and_mark_dirty_if_changed(
            &mut self.draw_range_world_queue[range_index],
            Some(transparent),
            &mut self.draw_order_dirty,
        );
        Ok(())
    }

    /// Supplies the world-space first indexed vertex and alpha to Terrain's packet queue.
    pub fn set_draw_range_sort_input(
        &mut self,
        range_index: usize,
        position: [u32; 3],
        alpha: u32,
    ) -> Result<(), VulkanSmokeRendererError> {
        let input = self.draw_range_sort_inputs.get_mut(range_index).ok_or(
            VulkanSmokeRendererError::InvalidStaticMesh {
                context: "dynamic draw range index is out of bounds",
            },
        )?;
        set_and_mark_dirty_if_changed(input, Some((position, alpha)), &mut self.draw_order_dirty);
        Ok(())
    }

    /// Supplies the prepared Control FX layer and vertex count for Terrain.dll RVA 0x1eb70.
    pub fn set_terrain_effect_range(
        &mut self,
        range_index: usize,
        layer: EffectLayer,
        vertices: u32,
    ) -> Result<(), VulkanSmokeRendererError> {
        if layer.table != 1 || !matches!(layer.row, 6 | 7) {
            return Err(VulkanSmokeRendererError::InvalidStaticMesh {
                context: "Terrain.dll RVA 0x1eb70: unexpected Control FX layer",
            });
        }
        let entry = self.terrain_effect_ranges.get_mut(range_index).ok_or(
            VulkanSmokeRendererError::InvalidStaticMesh {
                context: "Terrain.dll RVA 0x1eb70: effect range index is out of bounds",
            },
        )?;
        set_and_mark_dirty_if_changed(entry, Some((layer, vertices)), &mut self.draw_order_dirty);
        Ok(())
    }

    /// Returns the current stable range-handle order used by command
    /// recording.  Handles are indices into the original `draw_ranges` vector.
    #[must_use]
    pub fn draw_order(&self) -> &[usize] {
        &self.draw_order
    }

    /// Changes the diffuse and overlay alpha values carried by one material's
    /// push constants.  The descriptor images remain unchanged.
    pub fn set_material_alphas(
        &mut self,
        material_index: usize,
        diffuse_alpha: f32,
        overlay_alpha: f32,
    ) -> Result<(), VulkanSmokeRendererError> {
        if !diffuse_alpha.is_finite()
            || !overlay_alpha.is_finite()
            || !(0.0..=1.0).contains(&diffuse_alpha)
            || !(0.0..=1.0).contains(&overlay_alpha)
        {
            return Err(VulkanSmokeRendererError::InvalidStaticMesh {
                context: "dynamic material alpha must be finite and 0..1",
            });
        }
        let alphas = self.material_alphas.get_mut(material_index).ok_or(
            VulkanSmokeRendererError::InvalidStaticMesh {
                context: "dynamic material index is out of bounds",
            },
        )?;
        *alphas = [diffuse_alpha, overlay_alpha];
        Ok(())
    }

    /// Changes the base directional and additive lighting coefficients of one
    /// material while retaining its descriptor images and pipeline state.
    pub fn set_material_lighting(
        &mut self,
        material_index: usize,
        directional_rgb: [f32; 3],
        additive_rgb: [f32; 3],
    ) -> Result<(), VulkanSmokeRendererError> {
        self.set_material_lighting_with_overlay(
            material_index,
            directional_rgb,
            additive_rgb,
            None,
            None,
        )
    }

    /// Changes base and optional overlay directional/additive coefficients
    /// while retaining descriptor images and pipeline state.
    pub fn set_material_lighting_with_overlay(
        &mut self,
        material_index: usize,
        directional_rgb: [f32; 3],
        additive_rgb: [f32; 3],
        overlay_directional_rgb: Option<[f32; 3]>,
        overlay_additive_rgb: Option<[f32; 3]>,
    ) -> Result<(), VulkanSmokeRendererError> {
        if directional_rgb
            .into_iter()
            .chain(additive_rgb)
            .chain(overlay_directional_rgb.into_iter().flatten())
            .chain(overlay_additive_rgb.into_iter().flatten())
            .any(|value| !value.is_finite())
        {
            return Err(VulkanSmokeRendererError::InvalidStaticMesh {
                context: "dynamic material lighting must be finite",
            });
        }
        let lighting = self.material_lighting.get_mut(material_index).ok_or(
            VulkanSmokeRendererError::InvalidStaticMesh {
                context: "dynamic material index is out of bounds",
            },
        )?;
        lighting[0] = directional_rgb;
        lighting[1] = additive_rgb;
        lighting[2] = overlay_directional_rgb.unwrap_or([1.0; 3]);
        lighting[3] = overlay_additive_rgb.unwrap_or([0.0; 3]);
        Ok(())
    }

    /// Replaces the four Page transforms carried by one material's push
    /// constants.  The transform order is base, detail, overlay, and overlay
    /// detail, matching the material shader's texture bindings.
    ///
    /// The update is kept CPU-side and is consumed by the next recorded draw;
    /// no descriptor or image resource is recreated.  This is intentionally a
    /// complete replacement so an animated MAT0 phase cannot leave one stale
    /// Page rectangle behind when its texture set is unchanged.
    pub fn set_material_uv_transforms(
        &mut self,
        material_index: usize,
        uv_transforms: [[f32; 4]; 4],
    ) -> Result<(), VulkanSmokeRendererError> {
        if uv_transforms
            .into_iter()
            .flatten()
            .any(|value| !value.is_finite())
        {
            return Err(VulkanSmokeRendererError::InvalidStaticMesh {
                context: "dynamic material UV transform must be finite",
            });
        }
        let transforms = self.material_uv_transforms.get_mut(material_index).ok_or(
            VulkanSmokeRendererError::InvalidStaticMesh {
                context: "dynamic material index is out of bounds",
            },
        )?;
        *transforms = uv_transforms;
        Ok(())
    }

    /// Replaces the base and overlay specular records used by the vertex
    /// Gouraud lighting path.  RGB values remain normalized; powers retain
    /// the native MAT0 byte and are encoded as the fourth float in each GPU
    /// record.
    pub fn set_material_specular(
        &mut self,
        material_index: usize,
        specular_rgb: [f32; 3],
        power: u8,
        overlay_specular_rgb: Option<[f32; 3]>,
        overlay_power: Option<u8>,
    ) -> Result<(), VulkanSmokeRendererError> {
        if specular_rgb
            .into_iter()
            .chain(overlay_specular_rgb.into_iter().flatten())
            .any(|value| !value.is_finite())
        {
            return Err(VulkanSmokeRendererError::InvalidStaticMesh {
                context: "dynamic material specular RGB must be finite",
            });
        }
        let specular = self.material_specular.get_mut(material_index).ok_or(
            VulkanSmokeRendererError::InvalidStaticMesh {
                context: "dynamic material index is out of bounds",
            },
        )?;
        let overlay_rgb = overlay_specular_rgb.unwrap_or([0.0; 3]);
        let next = [
            [
                specular_rgb[0],
                specular_rgb[1],
                specular_rgb[2],
                f32::from(power),
            ],
            [
                overlay_rgb[0],
                overlay_rgb[1],
                overlay_rgb[2],
                f32::from(overlay_power.unwrap_or(0)),
            ],
        ];
        if *specular == next {
            return Ok(());
        }
        *specular = next;
        self.material_specular_dirty = true;
        Ok(())
    }

    /// Rebinds one draw range to a positional material slot without
    /// reallocating any vertex or descriptor resources.
    pub fn set_draw_range_material(
        &mut self,
        range_index: usize,
        material_index: usize,
    ) -> Result<(), VulkanSmokeRendererError> {
        let selector = *self.material_selectors.get(material_index).ok_or(
            VulkanSmokeRendererError::InvalidStaticMesh {
                context: "dynamic material index is out of bounds",
            },
        )?;
        let range = self.draw_ranges.get_mut(range_index).ok_or(
            VulkanSmokeRendererError::InvalidStaticMesh {
                context: "dynamic draw range index is out of bounds",
            },
        )?;
        range.material_index = selector;
        let texture_index = self.draw_texture_indices.get_mut(range_index).ok_or(
            VulkanSmokeRendererError::InvalidStaticMesh {
                context: "dynamic draw range index is out of bounds",
            },
        )?;
        *texture_index = material_index;
        Ok(())
    }

    /// Explicitly idles and tears down the renderer while the native window is still alive.
    ///
    /// # Errors
    ///
    /// Returns [`VulkanSmokeRendererError`] when the renderer cannot reach a
    /// stable idle point before teardown begins.
    pub fn shutdown(mut self) -> Result<VulkanSmokeShutdownReport, VulkanSmokeRendererError> {
        self.shutdown_inner()
    }

    /// Returns the latest submitted frame using the existing optional readback copy.
    ///
    /// This synchronizes the device before mapping the host-coherent buffer, so
    /// callers should use it only for bounded diagnostic captures.
    pub fn readback_last_submitted_frame(
        &self,
    ) -> Result<Option<VulkanReadbackArtifact>, VulkanSmokeRendererError> {
        let device = self.device_ref()?;
        // SAFETY: The renderer owns this device and all submitted work; idling
        // prevents the last readback transfer from racing the host buffer map.
        unsafe { device.device().device_wait_idle() }.map_err(|error| {
            VulkanSmokeRendererError::VulkanOperation {
                context: "vkDeviceWaitIdle(readback frame)",
                result: error,
            }
        })?;
        let Some(bytes) = self.completed_readback(device)? else {
            return Ok(None);
        };
        let back_buffer = self.back_buffer_ref()?;
        let (width, height) = back_buffer.extent();
        Ok(Some(VulkanReadbackArtifact {
            format: back_buffer.format,
            width,
            height,
            bytes,
        }))
    }

    /// Reports a new client extent: the primary surface is lost until the
    /// next Ngi32 frame method restores it, which recreates the swapchain at
    /// this extent. The back buffer keeps its size.
    pub fn request_resize(&mut self, extent: (u32, u32)) {
        self.pending_extent = Some(extent);
        self.ngi_com.lost = true;
    }

    /// The size of the Ngi32 back buffer (renderer +0x28/+0x2c).
    #[must_use]
    pub fn back_buffer_extent(&self) -> Option<(u32, u32)> {
        self.back_buffer
            .as_ref()
            .map(|back_buffer| back_buffer.extent())
    }

    /// The selected services.dll IDisplay mode, retained across window resizes.
    pub fn display_mode(&self) -> Result<&[u32; 6], String> {
        self.ngi
            .as_ref()
            .map(|ngi| &ngi.display_mode)
            .ok_or_else(|| "services.dll RVA 0x4270: missing live IDisplay".to_string())
    }

    /// Installs the game files that niOpenResFileEx 0x11a80 opens and
    /// _access 0x2a9be tests (CreateFileA, GetFileAttributesA).
    pub fn ngi_set_files(&mut self, files: std::sync::Arc<dyn super::NgiFiles>) {
        self.ngi_com.dx7.set_files(files);
    }

    /// Installs the clock of Ngi32's timeGetTime (IAT 0x31194).
    pub fn ngi_set_clock(&mut self, clock: super::NgiClock) {
        self.ngi_com.dx7.set_clock(clock);
    }

    /// iron3d.dll RVA 0x5cbb0 @0x5cbd7..0x5cc32, DEBUG_KEYS_ON.
    pub fn set_iron3d_debug_keys_ea(&mut self, debug: u8) -> Result<(), VulkanSmokeRendererError> {
        let ngi = self
            .ngi
            .as_mut()
            .ok_or(VulkanSmokeRendererError::InvariantViolation {
                context: "iron3d.dll RVA 0x5cc32: missing game camera state",
            })?;
        ngi.terrain_view.debug_keys_ea = debug;
        Ok(())
    }

    /// iron3d.dll RVA 0x5bbc0 @0x5bd27..0x5c056 and World3D.dll RVA 0x14a60 @0x14c1c.
    pub fn apply_sound_profile(
        &mut self,
        exists: impl FnMut(&str) -> bool,
        read: impl FnMut(&str) -> i32,
    ) -> Result<u32, VulkanSmokeRendererError> {
        let ngi = self
            .ngi
            .as_mut()
            .ok_or(VulkanSmokeRendererError::InvariantViolation {
                context: "iron3d.dll RVA 0x5bd27: missing Ngi32 state",
            })?;
        let dx7 = &mut self.ngi_com.dx7;
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            ngi.volume_5bd27(dx7, exists, read);
            ngi.sound_caps_c390(dx7)
        }))
        .map_err(|panic| VulkanSmokeRendererError::Ngi32Startup {
            reason: panic_reason(panic.as_ref()),
        })
    }

    /// Maps read-only memory of another module at `address` into the Ngi32
    /// address space, for the strings a caller passes by pointer.
    ///
    /// # Errors
    ///
    /// Returns [`VulkanSmokeRendererError::InvariantViolation`] after the
    /// Ngi32 renderer was shut down.
    pub fn ngi_map_module(
        &mut self,
        address: u32,
        bytes: std::sync::Arc<[u8]>,
    ) -> Result<(), VulkanSmokeRendererError> {
        let mut ngi = self.take_ngi()?;
        ngi.heap.map_module(address, bytes);
        self.ngi = Some(ngi);
        Ok(())
    }

    /// Removes the memory [`Self::ngi_map_module`] mapped at `address`: a
    /// caller's stack local that held a string for one call.
    ///
    /// # Errors
    ///
    /// Returns [`VulkanSmokeRendererError::InvariantViolation`] after the
    /// Ngi32 renderer was shut down.
    pub fn ngi_unmap_module(&mut self, address: u32) -> Result<(), VulkanSmokeRendererError> {
        let mut ngi = self.take_ngi()?;
        let removed = ngi.heap.modules.remove(&address);
        self.ngi = Some(ngi);
        assert!(removed.is_some(), "no module memory starts at {address:#x}");
        Ok(())
    }

    /// niGetResPath (Ngi32.dll RVA 0x11700): the resource path object, with
    /// one more reference.
    ///
    /// # Errors
    ///
    /// Returns [`VulkanSmokeRendererError::InvariantViolation`] after the
    /// Ngi32 renderer was shut down.
    pub fn ngi_get_res_path(&mut self) -> Result<u32, VulkanSmokeRendererError> {
        let mut ngi = self.take_ngi()?;
        let object = get_res_path_11700(&mut ngi.res_files, &mut ngi.heap, &mut self.ngi_com.dx7);
        self.ngi = Some(ngi);
        Ok(object)
    }

    /// Path vtable slot +0x0c, SetPaths (Ngi32.dll RVA 0x11800), on the path
    /// object `object`: `count` directory strings whose pointers are at
    /// `array`. The caller is iron3d 0x5f7e0, which reads the vtable at
    /// 0x5faf0.
    ///
    /// # Errors
    ///
    /// Returns [`VulkanSmokeRendererError::InvariantViolation`] after the
    /// Ngi32 renderer was shut down.
    pub fn ngi_set_paths(
        &mut self,
        object: u32,
        count: u32,
        array: u32,
    ) -> Result<(), VulkanSmokeRendererError> {
        let mut ngi = self.take_ngi()?;
        // iron3d 0x5faf0: MOV ECX,dword ptr [EAX]; 0x5faf3: CALL [ECX + 0xc]
        caller_vtable(&ngi, object, PATH_VTABLE, "iron3d.dll RVA 0x5faf0");
        set_paths_11800(&mut ngi.heap, &mut self.ngi_com.dx7, object, count, array);
        let roots = self.ngi_com.dx7.set_resource_roots(&ngi.heap, object);
        self.ngi = Some(ngi);
        roots.map_err(|context| VulkanSmokeRendererError::InvariantViolation { context })
    }

    /// niOpenResFile (Ngi32.dll RVA 0x11a70) of the NUL-terminated name at
    /// `name`: the library object, or 0.
    ///
    /// # Errors
    ///
    /// Returns [`VulkanSmokeRendererError::InvariantViolation`] after the
    /// Ngi32 renderer was shut down.
    pub fn ngi_open_res_file(&mut self, name: u32) -> Result<u32, VulkanSmokeRendererError> {
        let mut ngi = self.take_ngi()?;
        let library = open_res_file_11a70(
            &mut ngi.res_files,
            &mut ngi.heap,
            &mut self.ngi_com.dx7,
            name,
        );
        self.ngi = Some(ngi);
        Ok(library)
    }

    /// niOpenResFileEx (Ngi32.dll RVA 0x11a80), on the live resource state.
    pub fn ngi_open_res_file_ex_11a80(
        &mut self,
        name: u32,
        flags: u32,
    ) -> Result<u32, VulkanSmokeRendererError> {
        let mut ngi = self.take_ngi()?;
        let library = open_res_file_ex_11a80(
            &mut ngi.res_files,
            &mut ngi.heap,
            &mut self.ngi_com.dx7,
            name,
            flags,
        );
        self.ngi = Some(ngi);
        Ok(library)
    }

    /// services.dll 0x9926/0x9939: Get3DRender followed by Release.
    /// The weak pointer must match the renderer used by CreateTexture.
    pub fn ngi_services_renderer(&mut self) -> Result<u32, VulkanSmokeRendererError> {
        let mut ngi = self.take_ngi()?;
        let renderer = ngi.services_renderer(&mut self.ngi_com.dx7);
        let expected = ngi.world_renderer;
        self.ngi = Some(ngi);
        if renderer != 0 && renderer != expected {
            return Err(VulkanSmokeRendererError::InvariantViolation {
                context: "services.dll RVA 0x9939: renderer VA differs from world renderer",
            });
        }
        Ok(renderer)
    }

    /// Library vtable slot +0x0c, find by name (Ngi32.dll RVA 0x11e60), on
    /// the library `library`: the entry index, or -1. `site` names the
    /// caller's instruction that reads the vtable (World3D 0x134d0 reads it
    /// at 0x1357c for the palette).
    ///
    /// # Errors
    ///
    /// Returns [`VulkanSmokeRendererError::InvariantViolation`] after the
    /// Ngi32 renderer was shut down.
    pub fn ngi_library_find_0c(
        &mut self,
        library: u32,
        name: u32,
        site: &str,
    ) -> Result<u32, VulkanSmokeRendererError> {
        let mut ngi = self.take_ngi()?;
        caller_vtable(&ngi, library, LIBRARY_VTABLE, site);
        let index = find_11e60(&mut ngi.documents, &ngi.heap, library, name);
        self.ngi = Some(ngi);
        Ok(index)
    }

    /// Library vtable slot +0x18, the data pointer (Ngi32.dll RVA 0x11f80),
    /// on the library `library`: the entry's data in the library's view, or
    /// 0 for an index outside the directory. `site` names the caller's
    /// instruction that reads the vtable (World3D 0x134d0 reads it at
    /// 0x135b9 for the palette).
    ///
    /// # Errors
    ///
    /// Returns [`VulkanSmokeRendererError::InvariantViolation`] after the
    /// Ngi32 renderer was shut down.
    pub fn ngi_library_data_18(
        &mut self,
        library: u32,
        index: u32,
        touch: u32,
        site: &str,
    ) -> Result<u32, VulkanSmokeRendererError> {
        let mut ngi = self.take_ngi()?;
        caller_vtable(&ngi, library, LIBRARY_VTABLE, site);
        let data = data_11f80(&mut ngi.documents, &ngi.heap, library, index, touch);
        self.ngi = Some(ngi);
        Ok(data)
    }

    /// Library vtable slot +0x10, the entry size (Ngi32.dll RVA 0x11f50),
    /// on the library `library`: the size of entry `index`, or -1 for an
    /// index outside the directory. `site` names the caller's instruction
    /// that reads the vtable.
    ///
    /// # Errors
    ///
    /// Returns [`VulkanSmokeRendererError::InvariantViolation`] after the
    /// Ngi32 renderer was shut down.
    pub fn ngi_library_size_10(
        &mut self,
        library: u32,
        index: u32,
        site: &str,
    ) -> Result<u32, VulkanSmokeRendererError> {
        let mut ngi = self.take_ngi()?;
        caller_vtable(&ngi, library, LIBRARY_VTABLE, site);
        let size = entry_size_11f50(&mut ngi.documents, &ngi.heap, library, index);
        self.ngi = Some(ngi);
        Ok(size)
    }

    /// Library vtable slot +0x14, the directory (Ngi32.dll RVA 0xdf80), on
    /// the library `library`: the word at library + 0xc, the address of the
    /// 0x40-byte directory rows in the library's view. `site` names the
    /// caller's instruction that reads the vtable (World3D 0x4310 reads it
    /// at 0x43cf for a material's row).
    ///
    /// # Errors
    ///
    /// Returns [`VulkanSmokeRendererError::InvariantViolation`] after the
    /// Ngi32 renderer was shut down.
    pub fn ngi_library_directory_14(
        &mut self,
        library: u32,
        site: &str,
    ) -> Result<u32, VulkanSmokeRendererError> {
        let ngi = self.take_ngi()?;
        caller_vtable(&ngi, library, LIBRARY_VTABLE, site);
        let directory = fparkan_x87::ngi32::resfile::directory_df80(&ngi.heap, library);
        self.ngi = Some(ngi);
        Ok(directory)
    }

    /// Renderer vtable slot +0x7c (Ngi32.dll RVA 0x8940, ECX the renderer,
    /// EDX the technique) on the renderer World3D keeps (0x10795170):
    /// whether the draw technique `technique` is available (the renderer
    /// word +0x80 + technique * 4 is not 0), 1 or 0. World3D stdInitGame
    /// calls it @0x140a2 with EDX = 6, its vtable read @0x1409b.
    ///
    /// # Errors
    ///
    /// Returns [`VulkanSmokeRendererError::InvariantViolation`] after the
    /// Ngi32 renderer was shut down.
    pub fn ngi_technique_available_7c(
        &mut self,
        technique: u32,
    ) -> Result<u32, VulkanSmokeRendererError> {
        let ngi = self.take_ngi()?;
        caller_vtable(
            &ngi,
            ngi.world_renderer,
            RENDERER_VTABLE,
            "World3D.dll RVA 0x1409b",
        );
        let available =
            technique_available_8940(renderer_ref(&ngi.heap, ngi.world_renderer), technique);
        self.ngi = Some(ngi);
        Ok(available)
    }

    /// World3D.dll RVA 0x13e90, очередь @0x13ec8, звук @0x13f39 и компоненты @0x13f9c.
    pub fn ngi_world3d_load_components(
        &mut self,
        settings: [u32; 36],
        sound_options: [u32; 4],
        sound_mode: u32,
    ) -> Result<(), String> {
        let ngi = self
            .ngi
            .as_mut()
            .ok_or("World3D.dll RVA 0x13f9c: no Ngi32 state")?;
        ngi.window_795168 = self.ngi_com.dx7.window();
        ngi.init_world_queue_13ec8(&mut self.ngi_com.dx7)?;
        ngi.init_world_sound_13f39(&mut self.ngi_com.dx7, sound_options, sound_mode);
        ngi.load_components_13f9c(settings, |name| {
            self.ngi_com.dx7.files.source(0x147a4).read(name)
        })
    }

    /// World3D.dll RVA 0x14503. Освобождение компонентов в stdCloseGame.
    pub fn ngi_world3d_close_components(&mut self, material_refs: &mut u32) -> Result<u32, String> {
        let ngi = self
            .ngi
            .as_mut()
            .ok_or("World3D.dll RVA 0x14503: no Ngi32 state")?;
        ngi.close_terrain_world_144fa(&mut self.ngi_com.dx7);
        Ok(ngi.close_components_14503(material_refs))
    }

    /// World3D.dll RVA 0x14198, acquire the Terrain World reference.
    pub fn ngi_world3d_get_world_14198(&mut self) -> Result<(), String> {
        let ngi = self
            .ngi
            .as_mut()
            .ok_or("World3D.dll RVA 0x14198: no Ngi32 state")?;
        ngi.acquire_terrain_world_14198(&mut self.ngi_com.dx7);
        Ok(())
    }

    /// World3D stdInitGame, acquisition of the existing renderer and its technique 6.
    /// Returns the renderer out value and technique 6 separately.
    /// The renderer is written through stdInitGame's seventh argument at 0x14064/0x14093.
    pub fn ngi_world3d_init_technique(&mut self) -> Result<(u32, u32), String> {
        let ngi = self
            .ngi
            .as_mut()
            .ok_or("World3D.dll RVA 0x14059: no Ngi32 state")?;
        let technique = ngi.init_game_technique_13e90()?;
        Ok((ngi.world_renderer, technique))
    }

    /// World3D.dll RVA 0x1411c. Запрос интерфейса шейдера в stdInitGame.
    pub fn ngi_world3d_shader_1411c(&mut self) -> Result<(), String> {
        self.ngi
            .as_mut()
            .ok_or("World3D.dll RVA 0x1411c: no Ngi32 state")?
            .world_shader_1411c(&mut self.ngi_com.dx7)
    }

    /// Terrain.dll RVA 0x4edf0 and 0x4fb60, camera interfaces and notification.
    pub fn ngi_bind_camera_shade_4edf0(
        &mut self,
        index: usize,
        game_ms: u32,
    ) -> Result<(), String> {
        self.ngi
            .as_mut()
            .ok_or("Terrain.dll RVA 0x4edf0: no Ngi32 state")?
            .load_camera_7a50(&mut self.ngi_com.dx7, index, game_ms)
    }

    /// World3D.dll RVA 0x7a50, register the landscape, then deliver the
    /// Terrain notifications from the 0x8310 path @0x83e6 and @0x8580.
    pub fn ngi_register_landscape_7a50(
        &mut self,
        stem: &[u8],
        game_ms: u32,
        clock_ms: u64,
    ) -> Result<u32, String> {
        let ngi = self
            .ngi
            .as_mut()
            .ok_or("World3D.dll RVA 0x7a50: no Ngi32 state")?;
        ngi.register_and_notify_landscape(&mut self.ngi_com.dx7, stem, game_ms, clock_ms)
    }

    /// The clock sampled by a newly constructed queue and its Net mode.
    pub fn ngi_queue_initial_clock_5250(&self) -> Result<Option<(u32, u32)>, String> {
        let ngi = self
            .ngi
            .as_ref()
            .ok_or("World3D.dll RVA 0x5250: no Ngi32 state")?;
        Ok(ngi
            .queue_init_sample_526a
            .map(|sample| (sample, ngi.queue_player.mode_2a470)))
    }

    /// World3D.dll RVA 0x6c44, store the current game clock for the queue.
    pub fn ngi_queue_clock_6c44(&mut self, game_ms: u32) -> Result<(), String> {
        let ngi = self
            .ngi
            .as_mut()
            .ok_or("World3D.dll RVA 0x6c44: no Ngi32 state")?;
        ngi.game_ms_32a38 = game_ms;
        Ok(())
    }

    /// iron3d.dll RVA 0xa1d00 @0xa1e41, access to the landscape and shared x87 state.
    pub fn ngi_mission_landscape(&mut self) -> Result<(&Heap, &mut X87Stack), String> {
        let ngi = self
            .ngi
            .as_mut()
            .ok_or("iron3d.dll RVA 0xa1e41: no Ngi32 state")?;
        Ok((&ngi.heap, &mut ngi.terrain_view.stack))
    }

    /// Borrows the floating-point state used by Control.dll RVA 0x2800.
    pub fn ngi_effect_arithmetic(&mut self) -> Result<(&mut X87Stack, &mut u32, &mut u32), String> {
        let ngi = self
            .ngi
            .as_mut()
            .ok_or("Control.dll RVA 0x2800: no Ngi32 arithmetic state")?;
        Ok((
            &mut ngi.terrain_view.stack,
            &mut ngi.mxcsr,
            &mut ngi.length_3722c,
        ))
    }

    /// iron3d.dll RVA 0xa1920 @0xa193b..0xa1956, delete the available
    /// camera scenes and the landscape before closing the world.
    pub fn ngi_delete_mission_objects_a193b(&mut self, scene: &mut u32) -> Result<(), String> {
        let ngi = self
            .ngi
            .as_mut()
            .ok_or("iron3d.dll RVA 0xa193b: no Ngi32 state")?;
        let dx7 = &mut self.ngi_com.dx7;
        ngi.release_cameras_888e(dx7);
        let old = *scene;
        fparkan_x87::iron3d::release_landscape_a1956(scene, |_, scene, flag| {
            ngi.delete_landscape_87e0(dx7, scene, flag)
        });
        eprintln!("ngi32_coverage iron3d_mission_delete scene={old:08x} current={scene:08x}");
        Ok(())
    }

    /// World3D.dll RVA 0x13680 @0x136b1..0x136c0, close the world queue.
    pub fn ngi_close_queue_136b1(&mut self) -> Result<(), String> {
        let ngi = self
            .ngi
            .as_mut()
            .ok_or("World3D.dll RVA 0x136b1: no Ngi32 state")?;
        ngi.close_world_queue_136b1(&mut self.ngi_com.dx7);
        Ok(())
    }

    /// World3D.dll stdCloseGame @0x14497..0x144a5, before the mode reset.
    pub fn ngi_world3d_stop_net_144a5(&mut self) -> Result<(), String> {
        let ngi = self
            .ngi
            .as_mut()
            .ok_or("World3D.dll RVA 0x14497: no Ngi32 state")?;
        stop_world_net_144a5(ngi, &mut self.ngi_com.dx7)
    }

    /// World3D.dll stdCloseGame @0x144a8..0x144b6, before 0x13680.
    pub fn ngi_world3d_reset_mode_144b6(&mut self) -> Result<(), String> {
        let ngi = self
            .ngi
            .as_mut()
            .ok_or("World3D.dll RVA 0x144a8: no Ngi32 state")?;
        reset_world_mode_144b6(&mut ngi.queue_player.mode_2a470);
        Ok(())
    }

    /// World3D.dll RVA 0x14390, release the renderer through 0x13680
    /// @0x13722..0x1373b, then release the world sound @0x144c1..0x144d6.
    pub fn ngi_world3d_close_renderer(&mut self) -> Result<u32, String> {
        let ngi = self
            .ngi
            .as_mut()
            .ok_or("World3D.dll RVA 0x13722: no Ngi32 state")?;
        let result = ngi.close_game_renderer_13680(&mut self.ngi_com.dx7);
        ngi.close_world_sound_144c1(&mut self.ngi_com.dx7, result);
        Ok(result)
    }

    /// Library vtable slot +0x04, Release (Ngi32.dll RVA 0x12060), on the
    /// library `library`: the new count. `site` names the caller's
    /// instruction that reads the vtable (World3D 0x13680, stdCloseGame,
    /// reads it at 0x136d0 for sys.lib).
    ///
    /// # Errors
    ///
    /// Returns [`VulkanSmokeRendererError::InvariantViolation`] after the
    /// Ngi32 renderer was shut down.
    pub fn ngi_library_release_04(
        &mut self,
        library: u32,
        site: &str,
    ) -> Result<u32, VulkanSmokeRendererError> {
        let mut ngi = self.take_ngi()?;
        caller_vtable(&ngi, library, LIBRARY_VTABLE, site);
        let count = release_12060(
            &mut ngi.res_files,
            &mut ngi.heap,
            &mut self.ngi_com.dx7,
            library,
        );
        self.ngi = Some(ngi);
        Ok(count)
    }

    /// Path vtable slot +0x04, Release (Ngi32.dll RVA 0x11770), on the path
    /// object `object`: the new count. The caller is iron3d 0x5f510, which
    /// reads the vtable at 0x5f6cd.
    ///
    /// # Errors
    ///
    /// Returns [`VulkanSmokeRendererError::InvariantViolation`] after the
    /// Ngi32 renderer was shut down.
    pub fn ngi_path_release_04(&mut self, object: u32) -> Result<u32, VulkanSmokeRendererError> {
        let mut ngi = self.take_ngi()?;
        // iron3d 0x5f6cd: MOV EAX,dword ptr [ECX]; 0x5f6cf: CALL [EAX + 0x4]
        caller_vtable(&ngi, object, PATH_VTABLE, "iron3d.dll RVA 0x5f6cd");
        let count = release_path_11770(
            &mut ngi.res_files,
            &mut ngi.heap,
            &mut self.ngi_com.dx7,
            object,
        );
        if count == 0 {
            self.ngi_com.dx7.clear_resource_roots();
        }
        self.ngi = Some(ngi);
        Ok(count)
    }

    /// Palette vtable slot +0x04, Release (Ngi32.dll RVA 0x11430), on the
    /// palette `palette`: the new count. The caller is World3D 0x13680
    /// (stdCloseGame), which reads the vtable at 0x1369d.
    ///
    /// # Errors
    ///
    /// Returns [`VulkanSmokeRendererError::InvariantViolation`] after the
    /// Ngi32 renderer was shut down.
    pub fn ngi_palette_release_04(
        &mut self,
        palette: u32,
    ) -> Result<u32, VulkanSmokeRendererError> {
        let mut ngi = self.take_ngi()?;
        // World3D 0x1369d: MOV EDX,dword ptr [ECX]; 0x1369f: CALL [EDX + 0x4]
        caller_vtable(&ngi, palette, PALETTE_VTABLE, "World3D.dll RVA 0x1369d");
        let count = release_11430(
            &mut ngi.lists,
            &mut ngi.heap,
            &mut self.ngi_com.dx7,
            palette,
        );
        self.ngi = Some(ngi);
        Ok(count)
    }

    /// Renderer vtable slot +0x3c, CreatePalette (Ngi32.dll RVA 0x7f50), on
    /// the renderer World3D keeps (0x10795170): `src` is the VA of 256 BGRX
    /// dwords with flag 0x400000. Returns the palette object's VA (0 when
    /// operator new fails).
    ///
    /// # Errors
    ///
    /// Returns [`VulkanSmokeRendererError::InvariantViolation`] after the
    /// Ngi32 renderer was shut down.
    pub fn ngi_create_palette_3c(
        &mut self,
        renderer: u32,
        src: u32,
        flags: u32,
    ) -> Result<u32, VulkanSmokeRendererError> {
        let mut ngi = self.take_ngi()?;
        caller_vtable(&ngi, renderer, RENDERER_VTABLE, "World3D.dll RVA 0x135c2");
        let palette = ngi.create_palette_3c(&mut self.ngi_com.dx7, renderer, src, flags);
        self.ngi = Some(ngi);
        Ok(palette)
    }

    /// The head of the Ngi32 palette list, .data 0x3a490, or `None` after
    /// the Ngi32 renderer was shut down.
    #[must_use]
    pub fn ngi_palette_list(&self) -> Option<u32> {
        self.ngi.as_ref().map(|ngi| ngi.lists.palettes)
    }

    /// Renderer vtable slot +0x58, CreateFont (Ngi32.dll RVA 0x7dd0), on
    /// the renderer World3D keeps (0x10795170): `src` is the font data
    /// (flag 0x400000), `palette` the NGI palette object or 0. Returns the
    /// font object's VA (0 when operator new fails).
    ///
    /// # Errors
    ///
    /// Returns [`VulkanSmokeRendererError::InvariantViolation`] after the
    /// Ngi32 renderer was shut down.
    pub fn ngi_create_font_58(
        &mut self,
        renderer: u32,
        src: u32,
        flags: u32,
        palette: u32,
    ) -> Result<u32, VulkanSmokeRendererError> {
        let mut ngi = self.take_ngi()?;
        caller_vtable(&ngi, renderer, RENDERER_VTABLE, "World3D.dll RVA 0x13624");
        let font = ngi.create_font_58(&mut self.ngi_com.dx7, renderer, src, flags, palette);
        self.ngi = Some(ngi);
        Ok(font)
    }

    /// Renderer vtable slot +0x38, CreateTexture (Ngi32.dll RVA 0x7e10),
    /// on the renderer World3D keeps (0x10795170): `src` is the Texm data
    /// (flag 0x400000), `palette` the NGI palette object or 0. Returns the
    /// texture object's VA (0 when operator new fails).
    ///
    /// # Errors
    ///
    /// Returns [`VulkanSmokeRendererError::InvariantViolation`] after the
    /// Ngi32 renderer was shut down.
    pub fn ngi_create_texture_38(
        &mut self,
        src: u32,
        flags: u32,
        palette: u32,
    ) -> Result<u32, VulkanSmokeRendererError> {
        let mut ngi = self.take_ngi()?;
        let texture = ngi.create_texture_38(&mut self.ngi_com.dx7, src, flags, palette);
        self.ngi = Some(ngi);
        Ok(texture)
    }

    /// Texture vtable slot +0x04, Release (Ngi32.dll RVA 0x10120), on the
    /// texture `texture`: the new count. `site` names the caller's
    /// instruction that reads the vtable (World3D 0x2d10 reads it at
    /// 0x2e64 for a lightmap).
    ///
    /// # Errors
    ///
    /// Returns [`VulkanSmokeRendererError::InvariantViolation`] after the
    /// Ngi32 renderer was shut down.
    pub fn ngi_texture_release_04(
        &mut self,
        texture: u32,
        site: &str,
    ) -> Result<u32, VulkanSmokeRendererError> {
        let mut ngi = self.take_ngi()?;
        caller_vtable(&ngi, texture, TEXTURE_VTABLE, site);
        let refs = release_heap(
            &mut ngi.lists,
            &mut ngi.heap,
            &mut self.ngi_com.dx7,
            texture,
        );
        self.ngi = Some(ngi);
        Ok(refs)
    }

    /// Font vtable slot +0x08 (Ngi32.dll RVA 0x10cc0) as World3D 0x134d0
    /// calls it @0x1366e, with its vtable read @0x1366a: the six colours
    /// `first` and the six words `second`. Returns the font.
    ///
    /// # Errors
    ///
    /// Returns [`VulkanSmokeRendererError::InvariantViolation`] after the
    /// Ngi32 renderer was shut down.
    pub fn ngi_font_slot_08(
        &mut self,
        font: u32,
        first: &[u32; 6],
        second: &[u32; 6],
    ) -> Result<u32, VulkanSmokeRendererError> {
        let mut ngi = self.take_ngi()?;
        let result = ngi.font_slot_08(font, first, second);
        self.ngi = Some(ngi);
        Ok(result)
    }

    /// Font vtable slot +0x04, Release (Ngi32.dll RVA 0x10d80), on the font
    /// `font`: 0. The caller is World3D 0x13680 (stdCloseGame), which reads
    /// the vtable at 0x1368e.
    ///
    /// # Errors
    ///
    /// Returns [`VulkanSmokeRendererError::InvariantViolation`] after the
    /// Ngi32 renderer was shut down.
    pub fn ngi_font_release_04(&mut self, font: u32) -> Result<u32, VulkanSmokeRendererError> {
        let mut ngi = self.take_ngi()?;
        // World3D 0x1368e: MOV EAX,dword ptr [ECX]; 0x13690: CALL [EAX + 0x4]
        caller_vtable(&ngi, font, FONT_VTABLE, "World3D.dll RVA 0x1368e");
        let result = release_10d80(&mut ngi.lists, &mut ngi.heap, &mut self.ngi_com.dx7, font);
        self.ngi = Some(ngi);
        Ok(result)
    }

    /// The head of the Ngi32 texture list, .data 0x3a48c, or `None` after
    /// the Ngi32 renderer was shut down.
    #[must_use]
    pub fn ngi_texture_list(&self) -> Option<u32> {
        self.ngi.as_ref().map(|ngi| ngi.lists.textures)
    }

    fn terrain_shade_parts(&mut self) -> (&mut Ngi, &mut Dx7) {
        (
            self.ngi
                .as_deref_mut()
                .expect("Terrain.dll: missing renderer during CShade call"),
            &mut self.ngi_com.dx7,
        )
    }

    /// Terrain.dll GetShade 0x27720, with the material calls supplied by World3D.
    pub fn ngi_terrain_get_shade<M>(
        &mut self,
        materials: &mut M,
        srand: impl FnOnce(u32),
        load: impl FnOnce(&mut M, &mut Self, u32) -> Result<(), String>,
        release_material: impl FnOnce(&mut M, &mut Self) -> Result<(), String>,
    ) -> Result<u32, String> {
        let ngi = self
            .ngi
            .as_ref()
            .ok_or("Terrain.dll RVA 0x27720: no Ngi32 renderer")?;
        let cached = ngi.terrain_buffers.shade_flag_72048 != 0;
        fn parts<'a, M>(
            ctx: &'a mut (&mut VulkanSmokeRenderer, &mut M),
        ) -> (&'a mut Ngi, &'a mut Dx7) {
            ctx.0.terrain_shade_parts()
        }
        let mut ctx = (self, materials);
        let shade = get_shade_27720(&mut ctx, parts, |ctx, this, outer| {
            construct_shade_278e0(
                ctx,
                parts,
                this,
                outer,
                None,
                || {
                    let value = super::win32::get_tick_count();
                    srand(value);
                    eprintln!("ngi32_coverage terrain_srand seed={value:08x}");
                },
                |(renderer, materials), this| load(materials, renderer, this),
                |(renderer, materials)| release_material(materials, renderer),
            )
        })?;
        if !cached {
            let (ngi, _) = parts(&mut ctx);
            let renderer = if shade != 0 {
                ngi.heap.word(shade.wrapping_add(0xc9c), 0x27d95)
            } else {
                0
            };
            eprintln!("ngi32_coverage terrain_shade_new shade={shade:08x} flag={:08x} renderer={renderer:08x}", ngi.terrain_buffers.shade_flag_72048);
        }
        Ok(shade)
    }

    /// World3D.dll 0x136ac: CShade Release slot +4 (Terrain.dll 0x28860).
    pub fn ngi_terrain_close(
        &mut self,
        shade: u32,
        release_material: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<u32, String> {
        let ngi = self
            .ngi
            .as_ref()
            .ok_or("Terrain.dll RVA 0x28860: no Ngi32 renderer")?;
        if shade != 0 {
            caller_vtable(ngi, shade, 0x10065108, "World3D.dll RVA 0x136ac");
        }
        let eax = release_shade_28860(self, Self::terrain_shade_parts, shade, |ctx, this| {
            destroy_shade_28370(ctx, Self::terrain_shade_parts, this, release_material)
        })?;
        let (ngi, _) = self.terrain_shade_parts();
        eprintln!("ngi32_coverage terrain_shade_free shade={shade:08x} flag={:08x} cached={:08x} mapped={}", ngi.terrain_buffers.shade_flag_72048, ngi.terrain_buffers.shade_71f78, ngi.heap.mapped(shade));
        Ok(eax)
    }

    /// The dword at `address` in the Ngi32 address space (heap blocks,
    /// views, module memory), for the coverage lines; `None` when it is not
    /// mapped or the Ngi32 renderer was shut down.
    #[must_use]
    pub fn ngi_word(&self, address: u32) -> Option<u32> {
        let ngi = self.ngi.as_ref()?;
        if !ngi.heap.mapped(address) {
            return None;
        }
        let bytes = ngi.heap.bytes(address, 0);
        bytes.first_chunk::<4>().map(|b| u32::from_le_bytes(*b))
    }

    fn take_ngi(&mut self) -> Result<Box<Ngi>, VulkanSmokeRendererError> {
        self.ngi
            .take()
            .ok_or(VulkanSmokeRendererError::InvariantViolation {
                context: "Ngi32 renderer image",
            })
    }

    pub(super) fn device_ref(&self) -> Result<&VulkanLogicalDeviceProbe, VulkanSmokeRendererError> {
        self.device
            .as_ref()
            .ok_or(VulkanSmokeRendererError::InvariantViolation {
                context: "logical device",
            })
    }

    fn swapchain_ref(&self) -> Result<&VulkanSwapchainProbe, VulkanSmokeRendererError> {
        self.swapchain
            .as_ref()
            .ok_or(VulkanSmokeRendererError::InvariantViolation {
                context: "swapchain",
            })
    }

    fn instance_ref(&self) -> Result<&VulkanInstanceProbe, VulkanSmokeRendererError> {
        self.instance
            .as_ref()
            .ok_or(VulkanSmokeRendererError::InvariantViolation {
                context: "instance",
            })
    }

    fn surface_ref(&self) -> Result<&VulkanSurfaceProbe, VulkanSmokeRendererError> {
        self.surface
            .as_ref()
            .ok_or(VulkanSmokeRendererError::InvariantViolation { context: "surface" })
    }

    pub(super) fn back_buffer_ref(
        &self,
    ) -> Result<&super::swapchain_resources::VulkanBackBuffer, VulkanSmokeRendererError> {
        self.back_buffer
            .as_ref()
            .ok_or(VulkanSmokeRendererError::InvariantViolation {
                context: "back buffer",
            })
    }

    fn swapchain_images_ref(
        &self,
    ) -> Result<&super::swapchain_resources::VulkanSwapchainImages, VulkanSmokeRendererError> {
        self.swapchain_images
            .as_ref()
            .ok_or(VulkanSmokeRendererError::InvariantViolation {
                context: "swapchain images",
            })
    }

    fn resources_ref(&self) -> Result<&VulkanSwapchainResources, VulkanSmokeRendererError> {
        self.swapchain_resources
            .as_ref()
            .ok_or(VulkanSmokeRendererError::InvariantViolation {
                context: "swapchain resources",
            })
    }

    fn vertex_buffer_ref(&self) -> Result<&VulkanAllocatedBuffer, VulkanSmokeRendererError> {
        self.vertex_buffer
            .as_ref()
            .ok_or(VulkanSmokeRendererError::InvariantViolation {
                context: "vertex buffer",
            })
    }

    fn index_buffer_ref(&self) -> Result<&VulkanAllocatedBuffer, VulkanSmokeRendererError> {
        self.index_buffer
            .as_ref()
            .ok_or(VulkanSmokeRendererError::InvariantViolation {
                context: "index buffer",
            })
    }

    fn wait_for_submitted_frames(&self) -> Result<(), VulkanSmokeRendererError> {
        let fences: Vec<_> = self.frame_sync.iter().map(|sync| sync.fence).collect();
        if fences.is_empty() {
            return Ok(());
        }
        // SAFETY: Every graphics submission signals one of these owned fences.
        // Presentation does not read mesh buffers, textures or descriptor sets.
        unsafe {
            self.device_ref()?
                .device()
                .wait_for_fences(&fences, true, u64::MAX)
        }
        .map_err(|result| VulkanSmokeRendererError::VulkanOperation {
            context: "vkWaitForFences(shared resource update)",
            result,
        })
    }

    // Vulkan upload of the Du/Dv texture generated by Terrain.dll RVA 0x2bf50.
    fn sync_reflection_wave(&mut self) -> Result<(), VulkanSmokeRendererError> {
        let reflection = &self.resources_ref()?.reflection;
        if reflection.color.is_none() {
            return Ok(());
        }
        let ngi = self
            .ngi
            .as_ref()
            .ok_or(VulkanSmokeRendererError::InvariantViolation {
                context: "Ngi32 renderer image during wave upload",
            })?;
        let source = super::reflection::wave_source(ngi, &self.ngi_com.dx7)?;
        let signature = source
            .as_ref()
            .map(|(surface, unlocks, _, _)| (*surface, *unlocks));
        if reflection.bump_source == signature {
            return Ok(());
        }
        self.wait_for_submitted_frames()?;
        let instance =
            self.instance
                .as_ref()
                .ok_or(VulkanSmokeRendererError::InvariantViolation {
                    context: "Vulkan instance during wave upload",
                })?;
        let device = self
            .device
            .as_ref()
            .ok_or(VulkanSmokeRendererError::InvariantViolation {
                context: "logical device during wave upload",
            })?;
        let resources = self.swapchain_resources.as_mut().ok_or(
            VulkanSmokeRendererError::InvariantViolation {
                context: "swapchain resources during wave upload",
            },
        )?;
        resources
            .reflection
            .update_wave(instance, device, self.command_pool, source)
    }

    /// Draws and presents one indexed-triangle frame.
    ///
    /// # Errors
    ///
    /// Returns [`VulkanSmokeRendererError`] when synchronization, command recording,
    /// submission, or presentation fails.

    pub fn draw_frame(&mut self) -> Result<VulkanSmokeFrameOutcome, VulkanSmokeRendererError> {
        self.draw_frame_with_instruments(None)
    }

    /// Draws a frame with the cockpit's pending live instrument models.
    pub fn draw_frame_with_instruments(
        &mut self,
        instrument_frame: Option<&mut VulkanInstrumentFrame>,
    ) -> Result<VulkanSmokeFrameOutcome, VulkanSmokeRendererError> {
        self.draw_frame_with_scene(instrument_frame, |_, _, _, _, _, _, _, _| Ok(()))
    }

    /// Updates the scene after opening the camera, then draws and presents it.
    pub fn draw_frame_with_scene(
        &mut self,
        mut instrument_frame: Option<&mut VulkanInstrumentFrame>,
        update_scene: impl FnOnce(
            &mut Self,
            u32,
            u32,
            &mut Heap,
            &mut Globals,
            &mut X87Stack,
            &mut u32,
            Option<(
                &mut fparkan_x87::terrain::camera::Camera,
                &fparkan_x87::terrain::buffering_camera::BufferingCamera,
            )>,
        ) -> Result<(), String>,
    ) -> Result<VulkanSmokeFrameOutcome, VulkanSmokeRendererError> {
        // A minimised window has no surface to restore. iron3d 0x5eb70 calls
        // Sleep(100) instead of stdRenderGame while the application is
        // inactive; this is not Ngi32 behaviour.
        if self
            .pending_extent
            .is_some_and(|extent| extent.0 == 0 || extent.1 == 0)
        {
            if let Some(frame) = instrument_frame {
                frame.pending = None;
            }
            return Ok(VulkanSmokeFrameOutcome::ZeroExtent);
        }

        let in_flight_fence = self
            .frame_sync
            .get(self.current_frame)
            .ok_or(VulkanSmokeRendererError::InvariantViolation {
                context: "frame synchronization state",
            })?
            .fence;
        // SAFETY: The fence belongs to this live logical device and is waited from one thread.
        unsafe {
            self.device_ref()?
                .device()
                .wait_for_fences(&[in_flight_fence], true, 1_000_000_000)
        }
        .map_err(|error| VulkanSmokeRendererError::VulkanOperation {
            context: "vkWaitForFences",
            result: error,
        })?;
        self.sync_reflection_wave()?;
        let legacy_point_light = self.frame_uniforms.point_light;
        let point_light_count = if self.point_lights_explicit {
            self.point_lights.len()
        } else {
            usize::from(legacy_point_light.active)
        };
        let needs_point_light_growth =
            point_light_count > self.resources_ref()?.point_light_capacity;
        if needs_point_light_growth {
            // Updating every material's binding 6 and replacing the shared
            // SSBO requires all prior command buffers to finish.
            self.wait_for_submitted_frames()?;
            let instance =
                self.instance
                    .as_ref()
                    .ok_or(VulkanSmokeRendererError::InvariantViolation {
                        context: "Vulkan instance during point-light growth",
                    })?;
            let device =
                self.device
                    .as_ref()
                    .ok_or(VulkanSmokeRendererError::InvariantViolation {
                        context: "logical device during point-light growth",
                    })?;
            let resources = self.swapchain_resources.as_mut().ok_or(
                VulkanSmokeRendererError::InvariantViolation {
                    context: "swapchain resources during point-light growth",
                },
            )?;
            ensure_point_light_capacity(instance, device, resources, point_light_count)?;
        }
        if self.material_specular_dirty {
            // The storage buffer is shared by all in-flight frames.  Wait for
            // every prior use before replacing the records so a setter cannot
            // race a vertex shader from the previous frame.
            self.wait_for_submitted_frames()?;
            let resources = self.resources_ref()?;
            write_material_specular_buffer(
                self.device_ref()?,
                &resources.material_specular_buffer,
                resources.material_specular_stride,
                &self.material_specular,
            )?;
            self.material_specular_dirty = false;
        }
        // Partial caller stand-in for World3D.dll stdRenderGame (RVA 0x13bd0).
        // Calls the represented renderer and camera slots in original order,
        // including CShade's end-of-frame processing (Terrain 0x2a6b0).
        // Sound, sendEndOfRender and the globals 0x1079510c/0x10795188
        // remain to be ported.
        // The present at World3D 0x13c57 is dead in a normal run (0x1079510c
        // is 0 on entry). Delete this when World3D 0x13bd0 is ported.
        let mut ngi = self
            .ngi
            .take()
            .ok_or(VulkanSmokeRendererError::InvariantViolation {
                context: "Ngi32 renderer image",
            })?;
        self.ngi_com.fenced = false;
        let result =
            self.std_render_game_stand_in(&mut ngi, instrument_frame.as_deref_mut(), update_scene);
        self.ngi = Some(ngi);
        if let Some(frame) = instrument_frame {
            frame.pending = None;
        }
        if let Some(error) = self.ngi_com.com_error.take() {
            return Err(error);
        }
        let hr = match result {
            Ok(hr) => hr,
            Err(error) => {
                self.ngi_com.scene = None;
                self.ngi_com.pending_clears.clear();
                return Err(error);
            }
        };
        if !self.ngi_com.fenced {
            // No Blt or Flip carried the slot fence: an empty batch does, so it
            // covers the scene submission before the slot is reused.
            self.submit_empty_fenced()?;
        }
        self.current_frame = (self.current_frame + 1) % self.frame_sync.len().max(1);
        Ok(if hr == 0 {
            VulkanSmokeFrameOutcome::Presented
        } else {
            VulkanSmokeFrameOutcome::Recreated
        })
    }

    fn upload_frame_uniforms(
        &self,
        sky_clip: Option<[f32; 16]>,
        effect_clip: Option<[f32; 16]>,
        near_clip: Option<[f32; 16]>,
        instruments: &[InstrumentFrameView; super::MODEL_PREVIEWS_PER_FRAME],
    ) -> Result<(), VulkanSmokeRendererError> {
        let frame_bytes = self.frame_uniforms.to_ne_bytes();
        let reflection_bytes = self
            .active_reflection_plane()
            .map(|height| {
                let mut frame = self.frame_uniforms;
                frame.clip_from_world = fparkan_render::water::legacy_embm_reflection_clip(
                    frame.clip_from_world,
                    frame.camera_position,
                    height,
                    frame.embm_bounds,
                )
                .or_else(|| {
                    fparkan_render::reflect_clip_from_world_about_z(frame.clip_from_world, height)
                })
                .ok_or(VulkanSmokeRendererError::InvalidStaticCamera {
                    context: "non-finite reflected clip transform",
                })?;
                frame.camera_position[2] = 2.0 * height - frame.camera_position[2];
                if !frame.is_finite() {
                    return Err(VulkanSmokeRendererError::InvalidStaticCamera {
                        context: "non-finite reflected camera position",
                    });
                }
                let mut bytes = frame.to_ne_bytes();
                let offset = super::smoke_types::REFLECTION_CLIP_HEIGHT_OFFSET;
                bytes[offset..offset + 4].copy_from_slice(&height.to_ne_bytes());
                Ok(bytes)
            })
            .transpose()?;
        {
            let explicit_point_lights = self.point_lights_explicit;
            let legacy_point_light = self.frame_uniforms.point_light;
            let point_lights = if explicit_point_lights {
                self.point_lights.as_slice()
            } else if legacy_point_light.active {
                std::slice::from_ref(&legacy_point_light)
            } else {
                &[]
            };
            let device =
                self.device
                    .as_ref()
                    .ok_or(VulkanSmokeRendererError::InvariantViolation {
                        context: "logical device during frame upload",
                    })?;
            let resources = self.swapchain_resources.as_ref().ok_or(
                VulkanSmokeRendererError::InvariantViolation {
                    context: "swapchain resources during frame upload",
                },
            )?;
            let main_slot = self.current_frame * super::FRAME_VIEWS_PER_SLOT;
            write_frame_uniform(
                device,
                &resources.frame_uniform_buffer,
                resources.frame_uniform_stride,
                main_slot,
                &frame_bytes,
            )?;
            if let Some(bytes) = &reflection_bytes {
                write_frame_uniform(
                    device,
                    &resources.frame_uniform_buffer,
                    resources.frame_uniform_stride,
                    main_slot + 1,
                    bytes,
                )?;
            }
            if let Some(clip_from_world) = near_clip {
                let mut uniforms = self.frame_uniforms;
                uniforms.clip_from_world = clip_from_world;
                write_frame_uniform(
                    device,
                    &resources.frame_uniform_buffer,
                    resources.frame_uniform_stride,
                    main_slot + 2,
                    &uniforms.to_ne_bytes(),
                )?;
            }
            for (index, model) in self.model_previews.iter().enumerate() {
                let camera = match model.camera {
                    VulkanPreviewCamera::Static(camera) => camera,
                    VulkanPreviewCamera::Instrument { .. } => {
                        let Some(world) = &instruments[index].world else {
                            continue;
                        };
                        world.vulkan_camera()?
                    }
                };
                let uniforms = model.frame_uniforms(camera);
                if !uniforms.is_finite() {
                    return Err(VulkanSmokeRendererError::InvalidStaticCamera {
                        context: "non-finite model preview camera or lighting",
                    });
                }
                write_frame_uniform(
                    device,
                    &resources.frame_uniform_buffer,
                    resources.frame_uniform_stride,
                    main_slot + 3 + index,
                    &uniforms.to_ne_bytes(),
                )?;
            }
            if let Some(clip_from_world) = sky_clip {
                let mut uniforms = self.frame_uniforms;
                uniforms.clip_from_world = clip_from_world;
                write_frame_uniform(
                    device,
                    &resources.frame_uniform_buffer,
                    resources.frame_uniform_stride,
                    main_slot + super::SKY_VIEW_SLOT,
                    &uniforms.to_ne_bytes(),
                )?;
            }
            if let Some(clip_from_world) = effect_clip {
                let mut uniforms = self.frame_uniforms;
                uniforms.clip_from_world = clip_from_world;
                write_frame_uniform(
                    device,
                    &resources.frame_uniform_buffer,
                    resources.frame_uniform_stride,
                    main_slot + super::EFFECT_VIEW_SLOT,
                    &uniforms.to_ne_bytes(),
                )?;
            }
            write_point_light_buffer(
                device,
                &resources.point_light_buffer,
                resources.point_light_stride,
                self.current_frame,
                point_lights,
            )?;
        }
        Ok(())
    }

    // Ngi32.dll RVA 0x7ca0, keep the queued command at its draw boundary.
    fn capture_pending_clear(
        &mut self,
        ngi: &mut Ngi,
        rect: Option<[i32; 4]>,
    ) -> Option<PendingClear> {
        let before = self.ngi_com.pending_clears.len();
        clear_7ca0(
            renderer_ref(&ngi.heap, ngi.world_renderer),
            &mut ngi.globals,
            &ngi.heap,
            self,
            rect.as_ref(),
        );
        take_pending_clear(&mut self.ngi_com.pending_clears, before)
    }

    /// The represented calls of World3D.dll stdRenderGame (RVA 0x13bd0).
    /// Their return values are not read by the original.
    fn std_render_game_stand_in(
        &mut self,
        ngi: &mut Ngi,
        mut instrument_frame: Option<&mut VulkanInstrumentFrame>,
        update_scene: impl FnOnce(
            &mut Self,
            u32,
            u32,
            &mut Heap,
            &mut Globals,
            &mut X87Stack,
            &mut u32,
            Option<(
                &mut fparkan_x87::terrain::camera::Camera,
                &fparkan_x87::terrain::buffering_camera::BufferingCamera,
            )>,
        ) -> Result<(), String>,
    ) -> Result<u32, VulkanSmokeRendererError> {
        if self.terrain_camera.is_none()
            && (self
                .model_previews
                .iter()
                .any(|preview| matches!(preview.camera, VulkanPreviewCamera::Instrument { .. }))
                || instrument_frame
                    .as_ref()
                    .and_then(|frame| frame.pending.as_ref())
                    .is_some_and(|inputs| inputs.iter().any(Option::is_some)))
        {
            return Err(VulkanSmokeRendererError::InvariantViolation {
                context: "iron3d.dll RVA 0x42177: missing primary camera for instrument view",
            });
        }
        // World3D keeps the renderer niCreate3DRender returned, the object at
        // .data 0x3a460.
        let this = ngi.drivers.renderer;
        if let Some(camera) = self.terrain_camera {
            if ngi.terrain_buffers.shade_flag_72048 == 0 || ngi.terrain_buffers.shade_71f78 == 0 {
                return Err(VulkanSmokeRendererError::InvariantViolation {
                    context: "Terrain.dll RVA 0x4d4f5: CShade is not loaded",
                });
            }
            let (width, height) = self.back_buffer_ref()?.extent();
            ngi.update_cockpit_projection(camera.cockpit_projection)?;
            ngi.prepare_terrain_camera(
                Some(&camera.transform.words),
                camera.fov.to_bits(),
                [0, 0, width, height],
                None,
            );
            let _ = select_world_camera_13be5(ngi, &mut self.ngi_com.dx7);
        } else {
            ngi.update_cockpit_projection(None)?;
        }
        // World3D 0x13ca1: renderer +0x28 with EDX = 0. 0x7ca0 only reads the
        // object and the heap, so both are shared borrows of the heap.
        clear_7ca0(
            renderer_ref(&ngi.heap, this),
            &mut ngi.globals,
            &ngi.heap,
            self,
            None,
        );
        // World3D 0x13cac: renderer +0x30.
        begin_scene_6f70(renderer_mut(&mut ngi.heap, this), &mut ngi.globals, self);
        // World3D 0x13cb8: camera->vtbl+0x14 (Terrain 0x4f470) draws the scene.
        let mut camera_shader_frame = None;
        if self.ngi_com.scene.is_some() {
            let mut instruments: [InstrumentFrameView; super::MODEL_PREVIEWS_PER_FRAME] =
                Default::default();
            if self.terrain_camera.is_some() {
                let (desc, temp) = camera_shader_frame.insert(([0; 12], [0; 12]));
                // Terrain.dll 0x4f470, reflection gate through 0x4f06e.
                let mut stored = 0;
                let (_, reached) = ngi.reflection_gate_4eff0(&mut stored);
                if reached {
                    return Err(VulkanSmokeRendererError::InvariantViolation {
                        context: "Terrain.dll RVA 0x4f06e: active reflection pass",
                    });
                }
                // Terrain.dll 0x4f470 @0x4f494..0x4f4ab.
                let callback = ngi.terrain_view.main.owner[0x160 / 4];
                if callback != 0 {
                    if callback != 0x10060de0 {
                        return Err(VulkanSmokeRendererError::InvariantViolation {
                            context: "Terrain.dll RVA 0x4f4a7: unknown camera callback",
                        });
                    }
                    let renderer = ngi.terrain_view.main.owner[0x184 / 4];
                    ngi.camera_callback_60de0(
                        self,
                        renderer,
                        &mut temp[0],
                        |s, device, state, value| {
                            CtorCom::device_set_render_state(
                                &mut s.ngi_com.dx7,
                                device,
                                state,
                                value,
                            )
                        },
                        |s, r, addr, globals, stack| {
                            set_world_8090(r, addr, globals, s, stack, None);
                        },
                        |_, _| {
                            Err(VulkanSmokeRendererError::InvariantViolation {
                                context: "iron3d.dll RVA 0x60ebb: camera debug plate",
                            })
                        },
                        |_, _| {
                            Err(VulkanSmokeRendererError::InvariantViolation {
                                context: "iron3d.dll RVA 0x60f04: unexpected first callback body",
                            })
                        },
                    )?;
                }
                let mut main = ngi.terrain_view.main;
                assert_eq!(
                    main.owner[0x19c / 4],
                    main.component_address,
                    "Terrain.dll RVA 0x4f4ac: unknown camera component"
                );
                ngi.open_camera_4d4d0(&mut self.ngi_com.dx7, &mut main);
                ngi.trace_terrain_open(0x4f4b4, &main);
                ngi.terrain_view.main = main;
                // Terrain.dll 0x4e05a wrote the frustum word to the stack.
                let shade = ngi.terrain_view.main.owner[0x188 / 4];
                temp[2] = ngi.heap.word(shade.wrapping_add(0x568), 0x4e05a);
                ngi.camera_shader_4f4b7(desc, temp);
            }
            // Terrain.dll 0x4f470, scene objects and shadows after opening the camera.
            let camera = self.terrain_camera.is_some().then(|| {
                let main = &mut ngi.terrain_view.main;
                (&mut main.owner, &main.component)
            });
            update_scene(
                self,
                ngi.terrain_buffers.shade_71f78,
                ngi.drivers.renderer,
                &mut ngi.heap,
                &mut ngi.globals,
                &mut ngi.terrain_view.stack,
                &mut ngi.mxcsr,
                camera,
            )
            .map_err(|reason| VulkanSmokeRendererError::SceneUpdate { reason })?;
            if self.terrain_camera.is_some() || self.draw_order_dirty {
                self.rebuild_draw_order(ngi)?;
                self.draw_order_dirty = false;
            }
            // Terrain 0x1d000 and 0x1d110: the CreateVertexBuffer calls
            // observed in the scene, in their order.
            if ngi.terrain_buffers.has_owners() {
                ngi.get_pool_1cc40(&mut self.ngi_com.dx7);
                ngi.get_pool_1cb00(&mut self.ngi_com.dx7);
                ngi.get_pool_1cba0(&mut self.ngi_com.dx7);
            }
            if let Some(TerrainCameraSample {
                transform,
                fov,
                use_reflections,
                first_overlay,
                ..
            }) = self.terrain_camera
            {
                let sky_nonempty = self
                    .sky_screen_range
                    .is_some_and(|range| self.draw_ranges[range].index_count != 0);
                let nonempty = self
                    .cockpit_layers
                    .as_ref()
                    .map_or([false; 2], |active| active.nonempty_near(&self.draw_ranges));
                let mut pending = [0; 18];
                pending[0] = 1;
                pending[4] = u32::from(sky_nonempty);
                pending[9..12].copy_from_slice(&self.terrain_sorted_counts);
                pending[13..15].copy_from_slice(&nonempty.map(u32::from));
                let mut scene_clear = None;
                let owner = ngi.terrain_view.main.component[0x220 / 4];
                let mut views = ngi.terrain_layer_views(
                    self,
                    |s| &mut s.ngi_com.dx7,
                    |s, ngi, rect| {
                        scene_clear = s.capture_pending_clear(ngi, rect);
                    },
                    owner,
                    use_reflections,
                    &mut pending,
                );
                let (desc, temp) = camera_shader_frame
                    .as_mut()
                    .expect("Terrain.dll RVA 0x4f54d: missing camera frame");
                // Terrain.dll 0x4d570, subsequent stack writers after the two walks.
                let component = &ngi.terrain_view.main.component;
                if component[0x224 / 4] == 2 {
                    return Err(VulkanSmokeRendererError::InvariantViolation {
                        context: "Terrain.dll RVA 0x4d5dc: unsupported stack writer",
                    });
                }
                if component[0x228 / 4] & 1 != 0 {
                    return Err(VulkanSmokeRendererError::InvariantViolation {
                        context: "Terrain.dll RVA 0x4d621: unsupported stack writer",
                    });
                }
                if component[0x20 / 4] != 0 {
                    return Err(VulkanSmokeRendererError::InvariantViolation {
                        context: "Terrain.dll RVA 0x4d648: unsupported stack writer",
                    });
                }
                if ngi.heap.word(owner.wrapping_add(0x18), 0x1ea83) != 14 {
                    return Err(VulkanSmokeRendererError::InvariantViolation {
                        context: "Terrain.dll RVA 0x1ea83: unexpected scene layer count",
                    });
                }
                let layers = ngi.heap.word(owner.wrapping_add(0x1c), 0x1ea83);
                let last = ngi.heap.word(layers.wrapping_add(13 * 4), 0x1ea83);
                caller_vtable(ngi, last, 0x10064d64, "Terrain.dll RVA 0x1ea83");
                // PUSH ESI @0x255c3 of the last type-2 layer.
                temp[2] = owner;
                ngi.camera_shader_4f54d(desc, temp);
                let world =
                    views[0]
                        .take()
                        .ok_or(VulkanSmokeRendererError::InvariantViolation {
                            context: "Terrain.dll RVA 0x1ea40: missing primary world view",
                        })?;
                let sky = views[4].take();
                let sorted = [views[9].take(), views[10].take(), views[11].take()];
                let near = [views[13].take(), views[14].take()];
                if views[16].is_some() {
                    return Err(VulkanSmokeRendererError::InvariantViolation {
                        context: "Terrain.dll RVA 0x1e870: unexpected nonempty scene row 12 view",
                    });
                }
                self.camera = world.vulkan_camera()?;
                self.frame_uniforms.clip_from_world = self.camera.clip_from_world;
                if !self.terrain_view_logged {
                    eprintln!(
                        "ngi32_coverage terrain_camera renderer={:#010x} fov={:08x} raw={:08x?}",
                        ngi.world_renderer,
                        fov.to_bits(),
                        transform.words
                    );
                    eprintln!("ngi32_coverage terrain_view viewport={:08x?} view={:08x?} projection={:08x?} clip={:08x?}", world.viewport, world.view, world.projection, self.camera.clip_from_world.map(f32::to_bits));
                    self.terrain_view_logged = true;
                }
                let sky_clip = sky
                    .as_ref()
                    .map(|sky| sky.vulkan_camera().map(|camera| camera.clip_from_world))
                    .transpose()?;
                if let (Some(sky), Some(clip)) = (&sky, sky_clip) {
                    if !self.terrain_sky_logged {
                        eprintln!("ngi32_coverage terrain_sky viewport={:08x?} view={:08x?} projection={:08x?} clip={:08x?}", sky.viewport, sky.view, sky.projection, clip.map(f32::to_bits));
                        self.terrain_sky_logged = true;
                    }
                }
                if sorted[..2].iter().flatten().any(|view| view != &world) {
                    return Err(VulkanSmokeRendererError::InvariantViolation {
                        context: "Terrain.dll RVA 0x1ea40: sorted scene rows 5 and 6 differ from the world view",
                    });
                }
                let mut effect_clip = None;
                for (index, view) in sorted.iter().enumerate() {
                    if let Some(view) = view {
                        let clip = if index == 2 {
                            let clip = view.vulkan_camera()?.clip_from_world;
                            effect_clip = Some(clip);
                            clip
                        } else {
                            self.camera.clip_from_world
                        };
                        if !self.terrain_sorted_logged[index] {
                            eprintln!("ngi32_coverage terrain_sorted row={} count={} fov={:08x} raw={:08x?} viewport={:08x?} view={:08x?} projection={:08x?} clip={:08x?}", 5 + index, self.terrain_sorted_counts[index], fov.to_bits(), transform.words, view.viewport, view.view, view.projection, clip.map(f32::to_bits));
                            self.terrain_sorted_logged[index] = true;
                        }
                    }
                }
                if let [Some(first), Some(second)] = &near {
                    if first != second {
                        return Err(VulkanSmokeRendererError::InvariantViolation {
                            context: "Terrain.dll RVA 0x1ea40: near layer camera snapshots differ",
                        });
                    }
                }
                let mut near_clip = None;
                for (index, view) in near.iter().enumerate() {
                    if let Some(view) = view {
                        let clip = view.vulkan_camera()?.clip_from_world;
                        near_clip = Some(clip);
                        if !self.terrain_near_logged[index] {
                            eprintln!("ngi32_coverage terrain_near row={} fov={:08x} raw={:08x?} viewport={:08x?} view={:08x?} projection={:08x?} clip={:08x?}", 9 + index, fov.to_bits(), transform.words, view.viewport, view.view, view.projection, clip.map(f32::to_bits));
                            self.terrain_near_logged[index] = true;
                        }
                    }
                }
                // Terrain.dll 0x4f470 @0x4f56f..0x4f587.
                let callback = ngi.terrain_view.main.owner[0x160 / 4];
                if callback != 0 {
                    if callback != 0x10060de0 {
                        return Err(VulkanSmokeRendererError::InvariantViolation {
                            context: "Terrain.dll RVA 0x4f582: unknown camera callback",
                        });
                    }
                    let renderer = ngi.terrain_view.main.owner[0x184 / 4];
                    ngi.camera_callback_60de0(
                        self,
                        renderer,
                        &mut temp[0],
                        |s, device, state, value| {
                            CtorCom::device_set_render_state(&mut s.ngi_com.dx7, device, state, value)
                        },
                        |s, r, addr, globals, stack| {
                            set_world_8090(r, addr, globals, s, stack, None);
                        },
                        |_, _| Err(VulkanSmokeRendererError::InvariantViolation {
                            context: "iron3d.dll RVA 0x60ebb: camera debug plate",
                        }),
                        |s: &mut VulkanSmokeRenderer, ngi: &mut Ngi| -> Result<(), VulkanSmokeRendererError> {
                            let mut pending = instrument_frame
                                .as_mut()
                                .and_then(|frame| frame.pending.take());
                            let instrument_slots = pending.as_ref().map_or(s.model_previews.len(), |_| 2);
                            let mut accepted = 0;
                            for slot in 0..instrument_slots {
                                let index = if let Some(inputs) = &mut pending {
                                    let frame = instrument_frame
                                        .as_deref_mut()
                                        .expect("live instrument frame");
                                    let mode = &ngi.display_mode;
                                    let rect = instrument_rect_412a0(&mut frame.stack, mode, slot as u32);
                                    let side = instrument_side(slot);
                                    if !frame.rect_logged[slot] {
                                        eprintln!("ngi32_coverage instrument_rect side={side} mode={mode:08x?} rect={rect:08x?} status={:08x}", frame.stack.status);
                                        frame.rect_logged[slot] = true;
                                    }
                                    let Some(input) = inputs[slot].take() else {
                                        continue;
                                    };
                                    let pose = ngi
                                        .instrument_pose(
                                            &mut s.ngi_com.dx7,
                                            input.pose,
                                            &mut frame.stack,
                                            &mut frame.errno,
                                            side,
                                            input.kind,
                                            &mut frame.pose_logged[slot],
                                        )
                                        .map_err(|reason| VulkanSmokeRendererError::Instrument { reason })?;
                                    let preview = pose.and_then(|pose| {
                                        VulkanModelPreview::instrument(
                                            input.ranges.clone(),
                                            slot,
                                            rect,
                                            pose,
                                            input.orientation_radians,
                                        )
                                    });
                                    let Some(preview) = preview else {
                                        for range in input.ranges {
                                            s.set_draw_range_index_count(range, 0)?;
                                        }
                                        continue;
                                    };
                                    if accepted == 0 {
                                        s.set_model_preview(Some(preview))?;
                                    } else {
                                        let previous = std::mem::take(&mut s.model_previews);
                                        s.set_model_previews(previous.into_iter().chain(Some(preview)))?;
                                    }
                                    let index = accepted;
                                    accepted += 1;
                                    index
                                } else {
                                    slot
                                };
                                let model = &s.model_previews[index];
                                let VulkanPreviewCamera::Instrument {
                                    side,
                                    matrix,
                                    fov: instrument_fov,
                                } = model.camera
                                else {
                                    continue;
                                };
                                let VulkanPreviewViewport::Pixels(rect) = model.viewport else {
                                    unreachable!("instrument preview viewport was validated");
                                };
                                let nonempty = model
                                    .ranges
                                    .clone()
                                    .any(|range| s.draw_ranges[range].index_count != 0);
                                let before_state =
                                    (nonempty && !s.instrument_view_logged[side]).then(|| {
                                        let renderer = renderer_ref(&ngi.heap, ngi.world_renderer);
                                        <[u32; 17]>::try_from(&renderer[0x18 / 4..=0x58 / 4]).unwrap()
                                    });
                                let mut clears = [None; 2];
                                let mut next_clear = 0;
                                let instrument = ngi.instrument_view(
                                    s,
                                    |s| &mut s.ngi_com.dx7,
                                    |s, ngi, rect| {
                                        clears[next_clear] = s.capture_pending_clear(ngi, rect);
                                        next_clear += 1;
                                    },
                                    side,
                                    &matrix,
                                    instrument_fov,
                                    rect,
                                    nonempty,
                                    use_reflections,
                                );
                                if let (Some(view), Some(before_state)) = (&instrument, before_state) {
                                    let restored = WorldView::from_dx7(&s.ngi_com.dx7);
                                    let renderer = renderer_ref(&ngi.heap, ngi.world_renderer);
                                    let after_state = &renderer[0x18 / 4..=0x58 / 4];
                                    let basis_index = ((renderer[0x840 / 4] - ngi.world_renderer) / 4) as usize;
                                    let after_basis = &renderer[basis_index..basis_index + 16];
                                    let clip = view.vulkan_camera()?.clip_from_world.map(f32::to_bits);
                                    eprintln!("ngi32_coverage instrument_view side={} slot={} fov={instrument_fov:08x} raw={matrix:08x?} rect={rect:08x?} viewport={:08x?} view={:08x?} projection={:08x?} clip={clip:08x?} restored_viewport={:08x?} restored_view={:08x?} restored_projection={:08x?} main_raw={:08x?} main_fov={:08x} before_state={before_state:08x?} after_state={after_state:08x?} after_basis={after_basis:08x?}", instrument_side(side), 3 + index, view.viewport, view.view, view.projection, restored.viewport, restored.view, restored.projection, transform.words, fov.to_bits());
                                    s.instrument_view_logged[side] = true;
                                }
                                instruments[index] = InstrumentFrameView {
                                    world: instrument,
                                    clears,
                                };
                            }
                            Ok(())
                        },
                    )?;
                }
                self.upload_frame_uniforms(sky_clip, effect_clip, near_clip, &instruments)?;
                self.record_scene(
                    Some(world.viewport),
                    sky.as_ref(),
                    &sorted,
                    &near,
                    &instruments,
                    scene_clear.map(|clear| (clear, first_overlay)),
                )?;
            } else {
                if self.terrain_sorted_counts[1..]
                    .iter()
                    .any(|&count| count != 0)
                {
                    return Err(VulkanSmokeRendererError::InvariantViolation {
                        context:
                            "Terrain.dll RVA 0x1ea40: missing primary camera for Control FX layers",
                    });
                }
                if self.cockpit_layers.as_ref().is_some_and(|active| {
                    active
                        .nonempty_near(&self.draw_ranges)
                        .into_iter()
                        .any(|nonempty| nonempty)
                }) {
                    return Err(VulkanSmokeRendererError::InvariantViolation {
                        context: "Terrain.dll RVA 0x1ea40: missing primary camera for near layers",
                    });
                }
                self.upload_frame_uniforms(None, None, None, &instruments)?;
                self.record_scene(
                    None,
                    None,
                    &[None, None, None],
                    &[None, None],
                    &instruments,
                    None,
                )?;
            }
        }
        // World3D 0x13cd9..0x13ce4: CShade +0x7c (Terrain 0x2a6b0).
        // The internal viewer retains the page maintenance without a 0x4f470 frame.
        if ngi.terrain_buffers.shade_flag_72048 != 0
            && (camera_shader_frame.is_some() || self.terrain_camera.is_none())
        {
            let shade = ngi.terrain_buffers.shade_71f78;
            assert_ne!(shade, 0, "World3D.dll RVA 0x13ce1: null CShade");
            caller_vtable(ngi, shade, 0x10065108, "World3D.dll RVA 0x13ce1");
            if let Some((mut desc, mut temp)) = camera_shader_frame {
                ngi.finish_camera_frame_13ce1(shade, &mut desc, &mut temp);
            } else {
                finish_pages_2a6b0(&mut ngi.heap, shade, 0);
            }
            if std::env::var_os("FPARKAN_TRACE_TERRAIN_QUEUE").as_deref()
                == Some(std::ffi::OsStr::new("1"))
            {
                let word = |offset: u32| ngi.heap.word(shade.wrapping_add(offset), 0x31ea0);
                let pages: [u32; 84] = std::array::from_fn(|i| {
                    word(0xd3c + 0x4c * (i / 3) as u32 + [0, 4, 0x48][i % 3])
                });
                eprintln!(
                    "ngi32_coverage terrain_pages_end shade={shade:08x} tick={:08x} enabled={:08x} other={:08x} water={:08x} n={:08x} pages={pages:08x?}",
                    word(0xbd4), word(0x15f8), word(0x15fc), word(0x1670), word(0xd38)
                );
            }
        }
        // World3D 0x13cec: renderer +0x34.
        end_scene_6fc0(renderer_mut(&mut ngi.heap, this), &mut ngi.globals, self);
        // World3D 0x13d0a: renderer +0x2c, because [0x100234d8] = 1.
        Ok(present_6d00(
            renderer_mut(&mut ngi.heap, this),
            &mut ngi.globals,
            self,
            &mut ngi.control_word,
        ))
    }

    /// Submits an empty batch that signals the slot fence. A restore inside
    /// the frame replaces the fences, so the slot's current one is used.
    fn submit_empty_fenced(&self) -> Result<(), VulkanSmokeRendererError> {
        let device = self.device_ref()?;
        let fence = self
            .frame_sync
            .get(self.current_frame)
            .ok_or(VulkanSmokeRendererError::InvariantViolation {
                context: "frame synchronization state",
            })?
            .fence;
        // SAFETY: The fence belongs to this frame slot; it was waited at the
        // start of the frame or created signalled by a restore since.
        unsafe { device.device().reset_fences(&[fence]) }.map_err(|result| {
            VulkanSmokeRendererError::VulkanOperation {
                context: "vkResetFences(empty batch)",
                result,
            }
        })?;
        // SAFETY: An empty batch on the live graphics queue signals the owned fence.
        unsafe {
            device.device().queue_submit(
                device.graphics_queue(),
                &[vk::SubmitInfo::default()],
                fence,
            )
        }
        .map_err(|result| VulkanSmokeRendererError::VulkanOperation {
            context: "vkQueueSubmit(empty batch)",
            result,
        })
    }

    /// DirectDraw RestoreAllSurfaces: recreates the swapchain at the client
    /// extent and keeps the back buffer, its Z-buffer and the device objects.
    pub(super) fn restore_primary(&mut self) -> Result<(), VulkanSmokeRendererError> {
        let extent = self.pending_extent.unwrap_or(self.report.swapchain_extent);
        let frame = self.current_frame;
        self.recreate_swapchain(extent)?;
        // The frame slot whose uniforms are written stays the current one.
        self.current_frame = frame;
        self.ngi_com.lost = false;
        Ok(())
    }

    /// Copies `src` of the back buffer to `dst` of the next swapchain image
    /// and presents it: the DirectDraw Blt or Flip of the primary surface.
    pub(super) fn present_back_buffer(
        &mut self,
        src: [i32; 4],
        dst: [i32; 4],
    ) -> Result<BltResult, VulkanSmokeRendererError> {
        let sync = self.frame_sync.get(self.current_frame).ok_or(
            VulkanSmokeRendererError::InvariantViolation {
                context: "frame synchronization state",
            },
        )?;
        let image_available = sync.image_available;
        let in_flight_fence = sync.fence;
        // SAFETY: The swapchain, semaphore and fence inputs are live for the duration of the acquire call.
        let acquire = unsafe {
            self.swapchain_ref()?.loader().acquire_next_image(
                self.swapchain_ref()?.swapchain(),
                1_000_000_000,
                image_available,
                vk::Fence::null(),
            )
        };
        let (image_index, acquire_suboptimal) = match acquire {
            Ok(result) => result,
            // The semaphore is not signalled; the frame is not shown.
            Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => return Ok(BltResult::OutOfDate),
            Err(error) => {
                return Err(VulkanSmokeRendererError::VulkanOperation {
                    context: "vkAcquireNextImageKHR",
                    result: error,
                });
            }
        };
        let image_index_usize = usize::try_from(image_index).unwrap_or(0);
        let image_fence = self.images_in_flight[image_index_usize];
        if image_fence != vk::Fence::null() {
            // SAFETY: The fence belongs to this renderer and can be waited independently.
            unsafe {
                self.device_ref()?
                    .device()
                    .wait_for_fences(&[image_fence], true, 1_000_000_000)
            }
            .map_err(|error| VulkanSmokeRendererError::VulkanOperation {
                context: "vkWaitForFences(image)",
                result: error,
            })?;
        }
        self.images_in_flight[image_index_usize] = in_flight_fence;
        let swapchain_images = self.swapchain_images_ref()?;
        let render_finished = swapchain_images
            .render_finished
            .get(image_index_usize)
            .copied()
            .ok_or(VulkanSmokeRendererError::InvariantViolation {
                context: "render-finished semaphore for swapchain image",
            })?;
        let present_command_buffer = swapchain_images.command_buffers[image_index_usize];
        self.record_present(image_index_usize, src, dst)?;
        // Reset only after recording succeeds. A recording error leaves the
        // signaled fence available for the next recovery attempt.
        // SAFETY: The fence belongs to this frame context and is not in use after the wait above.
        unsafe { self.device_ref()?.device().reset_fences(&[in_flight_fence]) }.map_err(
            |error| VulkanSmokeRendererError::VulkanOperation {
                context: "vkResetFences",
                result: error,
            },
        )?;
        let wait_semaphores = [image_available];
        let wait_stages = [vk::PipelineStageFlags::TRANSFER];
        let command_buffers = [present_command_buffer];
        let signal_semaphores = [render_finished];
        let submit_info = [vk::SubmitInfo::default()
            .wait_semaphores(&wait_semaphores)
            .wait_dst_stage_mask(&wait_stages)
            .command_buffers(&command_buffers)
            .signal_semaphores(&signal_semaphores)];
        // SAFETY: Submission references live queue, sync objects and recorded command buffer.
        unsafe {
            self.device_ref()?.device().queue_submit(
                self.device_ref()?.graphics_queue(),
                &submit_info,
                in_flight_fence,
            )
        }
        .map_err(|error| VulkanSmokeRendererError::VulkanOperation {
            context: "vkQueueSubmit",
            result: error,
        })?;
        self.ngi_com.fenced = true;
        if self.readback_enabled {
            self.report.readback_copy_count = self.report.readback_copy_count.saturating_add(1);
            self.readback_ready = true;
        }

        let present_wait = [render_finished];
        let swapchains = [self.swapchain_ref()?.swapchain()];
        let image_indices = [image_index];
        let present_info = vk::PresentInfoKHR::default()
            .wait_semaphores(&present_wait)
            .swapchains(&swapchains)
            .image_indices(&image_indices);
        // SAFETY: Presentation uses the copied image index and a semaphore signaled by queue submission.
        let present_suboptimal = match unsafe {
            self.swapchain_ref()?
                .loader()
                .queue_present(self.device_ref()?.present_queue(), &present_info)
        } {
            Ok(suboptimal) => suboptimal,
            Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => return Ok(BltResult::OutOfDate),
            Err(error) => {
                return Err(VulkanSmokeRendererError::VulkanOperation {
                    context: "vkQueuePresentKHR",
                    result: error,
                });
            }
        };
        if let Some(initialized) = self
            .swapchain_images
            .as_mut()
            .and_then(|images| images.initialized.get_mut(image_index_usize))
        {
            *initialized = true;
        }
        Ok(BltResult::Shown {
            suboptimal: acquire_suboptimal || present_suboptimal,
        })
    }

    fn recreate_swapchain(&mut self, extent: (u32, u32)) -> Result<(), VulkanSmokeRendererError> {
        let device = self.device_ref()?;
        // SAFETY: The logical device remains live and idling at swapchain recreation boundaries.
        unsafe { device.device().device_wait_idle() }.map_err(|error| {
            VulkanSmokeRendererError::VulkanOperation {
                context: "vkDeviceWaitIdle",
                result: error,
            }
        })?;
        self.pending_extent = None;
        self.rebuild_swapchain(extent)?;
        self.swapchain_recreate_count = self.swapchain_recreate_count.saturating_add(1);
        Ok(())
    }

    fn rebuild_swapchain(&mut self, extent: (u32, u32)) -> Result<(), VulkanSmokeRendererError> {
        self.destroy_swapchain_images();
        let instance = self.instance_ref()?;
        let surface = self.surface_ref()?;
        let device = self.device_ref()?;
        let old_swapchain = self
            .swapchain
            .as_ref()
            .map_or(vk::SwapchainKHR::null(), VulkanSwapchainProbe::swapchain);
        let new_swapchain = create_vulkan_swapchain_probe_for_extent(
            instance,
            surface,
            device,
            extent,
            old_swapchain,
        )
        .map_err(VulkanSmokeRendererError::Swapchain)?;
        self.swapchain = Some(new_swapchain);
        // DDraw restores the primary surface and keeps the back buffer, its
        // Z-buffer and the device objects at their size (renderer +0x28/+0x2c).
        // The window is not resizable; if the client size still changes, the
        // Blt clips the back buffer to the new swapchain image.
        self.rebuild_swapchain_images()
    }

    /// Runs the original's startup up to World3D stdNewScreenSize, which
    /// creates the Ngi32 renderer through niCreate3DRender 0x5660, on the
    /// device profile with this machine's live Win32 answers and CPUID
    /// (caller stand-ins in [`ngi_startup`]), then opens the sound object
    /// on the same profile. A missing profile answer stops startup with
    /// its RVA.
    fn start_ngi32(
        &mut self,
        settings: &Ngi32DisplaySettings,
        terrain: Option<(
            fparkan_terrain::settings::Settings,
            fparkan_terrain::shade_config::ErrorCells,
        )>,
    ) -> Result<Ngi, VulkanSmokeRendererError> {
        let fail = |reason: String| VulkanSmokeRendererError::Ngi32Startup { reason };
        let dx7 = &mut self.ngi_com.dx7;
        let window = dx7.window();
        let started = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            ngi_startup::startup(dx7, &mut NativeProcessor, settings, window)
        }));
        let started = match started {
            Ok(Ok(started)) => started,
            Ok(Err(error)) => return Err(fail(error.to_string())),
            Err(panic) => return Err(fail(panic_reason(panic.as_ref()))),
        };
        // World3D 0x1434c keeps the result even when it is NULL, and the
        // original runs on without a renderer; this adapter has nothing to
        // draw through then.
        if started.world_renderer == 0 {
            return Err(fail(
                "World3D.dll RVA 0x14347: niCreate3DRender returned NULL".into(),
            ));
        }
        let x87 = started.x87;
        let mut ngi = Ngi::from(started);
        ngi.terrain_view.stack = x87;
        // iron3d.dll 0x5bbc0: services 0x11900 at 0x5bd25, after the
        // display call at 0x5bd18. The result is ignored.
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            ngi.open_sound_11900(dx7, window)
        }))
        .map_err(|panic| fail(panic_reason(panic.as_ref())))?;
        if let Some((settings, errors)) = terrain {
            ngi.terrain_buffers.settings_vtable_72c30 = settings.vtable;
            ngi.terrain_buffers.settings_72c34 = settings.values;
            ngi.terrain_buffers.settings_enabled_72cc0 = settings.enabled;
            ngi.terrain_buffers.errno_73b9c = errors.errno;
            ngi.terrain_buffers.doserrno_73ba0 = errors.doserrno;
            if std::env::var_os("FPARKAN_TRACE_TERRAIN_QUEUE").as_deref()
                == Some(std::ffi::OsStr::new("1"))
            {
                eprintln!(
                    "terrain_bootstrap attach vtable={:08x} values={:08x?} errno={} doserrno={}",
                    settings.vtable, settings.values, errors.errno, errors.doserrno
                );
            }
        }
        ngi.attach_terrain_e820(dx7);
        Ok(ngi)
    }

    /// Runs the original's sound and renderer release (caller stand-ins in
    /// [`ngi_startup::shutdown`]): services 0x11950 and 0x15a0, World3D stdNewScreenSize
    /// with argument 6 = 0 and its Release 0x7d80 (the destructor 0x6580 with
    /// 0x9160 and 0x2b50), World3D DllMain's ClipCursor(NULL), Ngi32 DllMain's
    /// detach (0xc1e0, 0x49d0). It runs on a normal shutdown, before any Vulkan
    /// teardown; an error drop goes straight to the teardown, as the original
    /// does not reach deleteSubsystems when it fails. A call the model does
    /// not answer stops the shutdown with its RVA.
    fn shut_down_ngi32(&mut self) -> Result<(), VulkanSmokeRendererError> {
        let Some(mut ngi) = self.ngi.take() else {
            return Ok(());
        };
        let dx7 = &mut self.ngi_com.dx7;
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            ngi.release_cameras_888e(dx7);
            if ngi.world_queue_79516c != 0 && ngi.classes_3a758[3001] != 0 {
                let scene = ngi.classes_3a758[3002];
                ngi.delete_landscape_87e0(dx7, scene, 1);
            }
            if ngi.terrain_buffers.shade_flag_72048 != 0 {
                let shade = ngi.terrain_buffers.shade_71f78;
                fn parts<'a>(ctx: &'a mut (&mut Ngi, &mut Dx7)) -> (&'a mut Ngi, &'a mut Dx7) {
                    (&mut *ctx.0, &mut *ctx.1)
                }
                release_shade_28860(&mut (&mut *ngi, &mut *dx7), parts, shade, |ctx, this| {
                    destroy_shade_28370(ctx, parts, this, |_| Ok(()))
                })
                .unwrap_or_else(|error| panic!("{error}"));
            }
            ngi.close_world_queue_136b1(dx7);
            ngi_startup::shutdown(&mut ngi, dx7);
        }))
        .map_err(|panic| VulkanSmokeRendererError::Ngi32Startup {
            reason: format!("at shutdown: {}", panic_reason(panic.as_ref())),
        })
    }

    /// Creates the Vulkan back buffer and Z-buffer of the surfaces the Ngi32
    /// constructor created on the device profile: the back buffer with the
    /// size and pixel format its GetSurfaceDesc gave Ngi32, the Z-buffer from
    /// the pixel format 0x9130 chose. The same depth request serves the
    /// reflection target and the preview passes.
    fn realize_ngi32_surfaces(&mut self) -> Result<(), VulkanSmokeRendererError> {
        let fail = |reason: String| VulkanSmokeRendererError::Ngi32Startup { reason };
        let dx7 = &mut self.ngi_com.dx7;
        let back = dx7
            .back_desc()
            .ok_or_else(|| fail("no 3D back buffer after niCreate3DRender".into()))?;
        let z = dx7
            .z_desc()
            .ok_or_else(|| fail("no Z-buffer after niCreate3DRender".into()))?;
        let display_mode = dx7.display_mode();
        let format = surface_format(&back).ok_or_else(|| {
            fail(format!(
                "the back buffer's DDPIXELFORMAT {:x?} has no Vulkan format",
                &back[18..26]
            ))
        })?;
        let swapchain = self.swapchain_ref()?;
        // Ngi32 0x6d00 copies the back buffer into the swapchain image bit
        // for bit.
        if swapchain.report.plan.format.format != format.as_raw() {
            return Err(fail(format!(
                "the swapchain surface format is {:?}, not the back buffer's {format:?}",
                vk::Format::from_raw(swapchain.report.plan.format.format)
            )));
        }
        if let Some([width, height, bpp]) = display_mode {
            if swapchain.report.plan.extent != (width, height) {
                return Err(fail(format!(
                    "the window's video mode is {:?}, not the SetDisplayMode {width}x{height}x{bpp} \
                     of Ngi32 0x6620",
                    swapchain.report.plan.extent
                )));
            }
        }
        self.depth_request = z_buffer_depth(&z);
        let back_buffer = create_back_buffer(
            self.instance_ref()?,
            self.device_ref()?,
            self.command_pool,
            format.as_raw(),
            (back[3], back[2]),
            self.depth_request,
        )?;
        self.back_buffer = Some(back_buffer);
        self.readback_ready = false;
        Ok(())
    }

    fn rebuild_swapchain_resources(&mut self) -> Result<(), VulkanSmokeRendererError> {
        let (mut views, mut slots) = self.material_image_views(self.preview_mesh.as_ref());
        self.apply_ngi_overrides(&mut views, &mut slots);
        let resources = create_swapchain_resources(
            self.instance_ref()?,
            self.device_ref()?,
            self.back_buffer_ref()?,
            self.command_pool,
            self.pipeline_cache,
            self.vertex_buffer_ref()?,
            self.index_buffer_ref()?,
            &views,
            &slots,
            &self.draw_range_base_pipeline_states,
            self.draw_ranges
                .iter()
                .any(|range| range.terrain_reflection),
            self.depth_request,
        )?;
        self.material_specular_dirty = true;
        self.report.pipeline_creation_count = self
            .report
            .pipeline_creation_count
            .saturating_add(resources.pipelines.len() as u64);
        self.swapchain_resources = Some(resources);
        Ok(())
    }

    /// Creates the per-image objects and frame synchronization of the
    /// current swapchain.
    fn rebuild_swapchain_images(&mut self) -> Result<(), VulkanSmokeRendererError> {
        let device = self.device_ref()?;
        let swapchain = self.swapchain_ref()?;
        if self.back_buffer_ref()?.format != swapchain.report.plan.format.format {
            // vkCmdCopyImage between size-compatible formats copies raw bits.
            return Err(VulkanSmokeRendererError::InvariantViolation {
                context: "Ngi32 RVA 0x6d00: swapchain format differs from the back buffer format",
            });
        }
        let images = create_swapchain_images(device, swapchain, self.command_pool)?;
        let frame_sync = match create_frame_sync(device) {
            Ok(frame_sync) => frame_sync,
            Err(error) => {
                destroy_swapchain_images(device, self.command_pool, images);
                return Err(error);
            }
        };
        let swapchain_extent = swapchain.report.plan.extent;
        let swapchain_image_count = swapchain.report.image_count;
        let swapchain_image_format = swapchain.report.plan.format.format;
        let swapchain_image_usage = swapchain.report.plan.image_usage;
        self.images_in_flight = vec![vk::Fence::null(); images.images.len()];
        self.frame_sync = frame_sync;
        self.swapchain_images = Some(images);
        self.report.swapchain_extent = swapchain_extent;
        self.report.swapchain_image_count = swapchain_image_count;
        self.report.swapchain_image_format = swapchain_image_format;
        self.report.swapchain_image_usage = swapchain_image_usage;
        Ok(())
    }

    /// Records the scene drawn between D3D BeginScene and EndScene into the
    /// open scene command buffer: the optional reflection pass, then the main
    /// pass on the back buffer.
    fn record_scene(
        &mut self,
        world_viewport: Option<[u32; 6]>,
        sky: Option<&WorldView>,
        sorted: &[Option<WorldView>; 3],
        near: &[Option<WorldView>; 2],
        instruments: &[InstrumentFrameView; super::MODEL_PREVIEWS_PER_FRAME],
        mut scene_clear: Option<(PendingClear, usize)>,
    ) -> Result<(), VulkanSmokeRendererError> {
        let mut logged_sky_draw = false;
        let mut logged_effect_draws = [false; 2];
        let mut logged_near_draws = [false; 2];
        let mut logged_scene_clear = false;
        let mut logged_instrument_draws = [false; 2];
        let mut logged_instrument_clears = [[false; 2]; 2];
        let pending_clears = std::mem::take(&mut self.ngi_com.pending_clears);
        let scene =
            self.ngi_com
                .scene
                .as_ref()
                .ok_or(VulkanSmokeRendererError::InvariantViolation {
                    context: "scene recording outside BeginScene",
                })?;
        let command_buffer = scene.command_buffer;
        let reflection_plane = self.active_reflection_plane();
        let shifted_reflection = reflection_plane.is_some_and(|height| {
            fparkan_render::water::legacy_embm_reflection_clip(
                self.frame_uniforms.clip_from_world,
                self.frame_uniforms.camera_position,
                height,
                self.frame_uniforms.embm_bounds,
            )
            .is_some()
        });
        let device = self.device_ref()?;
        let back_buffer = self.back_buffer_ref()?;
        let resources = self.resources_ref()?;
        // The reflection target is cleared when its pass begins. The main pass
        // loads the back buffer and its Z-buffer: colour is never cleared, and
        // Z only by the Ngi32 Clear. The depth value also clears the depth of
        // model previews.
        let clear_values = [
            vk::ClearValue {
                color: vk::ClearColorValue {
                    float32: [0.05, 0.08, 0.11, 1.0],
                },
            },
            vk::ClearValue {
                depth_stencil: vk::ClearDepthStencilValue {
                    depth: 1.0,
                    stencil: 0,
                },
            },
        ];
        let mut renderer = [0; 267];
        let mut textures = descriptor_textures(resources.descriptor_sets.len());
        let mut bound_frame_offset = None;
        let scene_end = self
            .preview_mesh
            .as_ref()
            .map_or(self.draw_ranges.len(), |preview| preview.range_start);
        let startup_end = self
            .scene_append_order
            .map_or(scene_end, |(start, _)| start);
        for reflected in [true, false] {
            if reflected && reflection_plane.is_none() {
                continue;
            }
            let extent = if reflected {
                let target = resources.reflection.color.as_ref().ok_or(
                    VulkanSmokeRendererError::InvariantViolation {
                        context: "active reflection without a color target",
                    },
                )?;
                (target.width, target.height)
            } else {
                back_buffer.extent()
            };
            let render_area = vk::Rect2D {
                offset: vk::Offset2D { x: 0, y: 0 },
                extent: vk::Extent2D {
                    width: extent.0,
                    height: extent.1,
                },
            };
            let framebuffer = if reflected {
                resources.reflection.framebuffer
            } else {
                back_buffer.framebuffer
            };
            let render_pass_info = vk::RenderPassBeginInfo::default()
                .render_pass(if reflected {
                    resources.reflection.render_pass
                } else {
                    back_buffer.render_pass
                })
                .framebuffer(framebuffer)
                .render_area(render_area)
                .clear_values(if reflected { &clear_values } else { &[] });
            // SAFETY: All commands target live frame resources owned by this renderer.
            unsafe {
                device.device().cmd_begin_render_pass(
                    command_buffer,
                    &render_pass_info,
                    vk::SubpassContents::INLINE,
                );
                if !reflected {
                    // The Clear at World3D 0x13ca1 precedes BeginScene. Nothing
                    // draws to the back buffer before this pass, so recording
                    // it here gives the same Z.
                    for clear in &pending_clears {
                        device.device().cmd_clear_attachments(
                            command_buffer,
                            &[clear.attachment],
                            &[clear.rect],
                        );
                    }
                    scene.in_main_pass.set(true);
                }
                let vertex_buffers = [self.vertex_buffer_ref()?.buffer];
                let offsets = [0_u64];
                device.device().cmd_bind_vertex_buffers(
                    command_buffer,
                    0,
                    &vertex_buffers,
                    &offsets,
                );
                device.device().cmd_bind_index_buffer(
                    command_buffer,
                    self.index_buffer_ref()?.buffer,
                    0,
                    vk::IndexType::UINT32,
                );
                device.device().cmd_bind_descriptor_sets(
                    command_buffer,
                    vk::PipelineBindPoint::GRAPHICS,
                    resources.pipeline_layout,
                    1,
                    &[resources.reflection.sets
                        [usize::from(!reflected && reflection_plane.is_some())]],
                    &[],
                );
                let mut viewport_state = None;
                let model_regions: [_; super::MODEL_PREVIEWS_PER_FRAME] =
                    std::array::from_fn(|index| {
                        self.model_previews
                            .get(index)
                            .map(|preview| preview_rect(extent, preview.viewport))
                    });
                let mut preview_depth_cleared = [false; super::MODEL_PREVIEWS_PER_FRAME];
                let mut bound_uploaded_mesh = false;
                let uploaded = self.preview_mesh.as_ref();
                let ordered = preview_draw_groups(
                    &self.draw_order,
                    &self.model_previews,
                    uploaded.map(|mesh| mesh.range_start),
                    reflected,
                );
                // Native reflection queues the translucent water after the reflected world.
                let draw_order = ordered
                    .clone()
                    .filter(|group| !reflected || !self.draw_ranges[group.start].terrain_reflection)
                    .chain(ordered.filter(|group| {
                        reflected && self.draw_ranges[group.start].terrain_reflection
                    }));
                let mut clear_scene = |before: Option<usize>, model: bool| {
                    let Some((clear, first_overlay)) =
                        take_scene_clear(&mut scene_clear, reflected, startup_end, before, model)
                    else {
                        return;
                    };
                    device.device().cmd_clear_attachments(
                        command_buffer,
                        &[clear.attachment],
                        &[clear.rect],
                    );
                    if !self.terrain_scene_clear_logged && !logged_scene_clear {
                        let use_reflections = self
                            .terrain_camera
                            .expect("Terrain.dll RVA 0x1e870: scene clear requires live camera")
                            .use_reflections;
                        let vk::Rect2D { offset, extent } = clear.rect.rect;
                        let rect = [
                            offset.x as u32,
                            offset.y as u32,
                            offset.x as u32 + extent.width,
                            offset.y as u32 + extent.height,
                        ];
                        let before =
                            before.map_or_else(|| "end".to_owned(), |index| index.to_string());
                        eprintln!("ngi32_coverage terrain_scene_clear row=12 use={use_reflections} first_overlay={first_overlay} startup_end={startup_end} before={before} rect={rect:08x?} aspect={:08x}", clear.attachment.aspect_mask.as_raw());
                        logged_scene_clear = true;
                    }
                };
                for mut group in draw_order {
                    let model = self
                        .model_previews
                        .iter()
                        .position(|preview| preview.ranges.contains(&group.start));
                    clear_scene(Some(group.start), model.is_some());
                    let instrument =
                        model.and_then(|index| match self.model_previews[index].camera {
                            VulkanPreviewCamera::Instrument { side, .. } => Some((index, side)),
                            VulkanPreviewCamera::Static(_) => None,
                        });
                    let mut clear_instrument = |stage: usize| {
                        if let Some((index, side)) = instrument {
                            if let Some(clear) = instruments[index].clears[stage] {
                                device.device().cmd_clear_attachments(
                                    command_buffer,
                                    &[clear.attachment],
                                    &[clear.rect],
                                );
                                if instruments[index].world.is_some()
                                    && !self.instrument_clears_logged[side][stage]
                                    && !logged_instrument_clears[side][stage]
                                {
                                    let vk::Rect2D { offset, extent } = clear.rect.rect;
                                    let rect = [
                                        offset.x as u32,
                                        offset.y as u32,
                                        offset.x as u32 + extent.width,
                                        offset.y as u32 + extent.height,
                                    ];
                                    eprintln!("ngi32_coverage instrument_clear side={} slot={} phase={} rect={rect:08x?} aspect={:08x}", instrument_side(side), 3 + index, ["before", "after"][stage], clear.attachment.aspect_mask.as_raw());
                                    logged_instrument_clears[side][stage] = true;
                                }
                            }
                        }
                    };
                    clear_instrument(0);
                    if instrument.is_some_and(|(index, _)| instruments[index].world.is_none()) {
                        group.end = group.start;
                    }
                    for range_index in group {
                        let cockpit_row = self
                            .cockpit_layers
                            .as_ref()
                            .and_then(|active| active.row(range_index));
                        let near_row = cockpit_row.filter(|&row| row != 0);
                        if reflected && (cockpit_row.is_some() || model.is_some()) {
                            continue;
                        }
                        let range = self.draw_ranges.get(range_index).ok_or(
                            VulkanSmokeRendererError::InvariantViolation {
                                context: "stable draw order range handle",
                            },
                        )?;
                        if range.index_count == 0 {
                            continue;
                        }
                        let texture_index = *self.draw_texture_indices.get(range_index).ok_or(
                            VulkanSmokeRendererError::InvariantViolation {
                                context: "stable draw texture range handle",
                            },
                        )?;
                        let screen = self.sky_screen_range == Some(range_index);
                        let mode = self.material_unlit[texture_index].round() as i32;
                        if reflected && mode & 8 != 0 && !screen {
                            continue;
                        }
                        let effect = if !reflected && model.is_none() && world_viewport.is_some() {
                            self.terrain_effect_ranges
                                .get(range_index)
                                .copied()
                                .flatten()
                                .map(|(layer, _)| layer)
                        } else {
                            None
                        };
                        let (mode, view_slot, mut viewport) = if let Some(layer) = effect {
                            let (slot, viewport) = terrain_effect_draw_view(
                                layer,
                                sorted
                                    .each_ref()
                                    .map(|view| view.as_ref().map(|view| view.viewport)),
                            )?;
                            (mode, slot, viewport)
                        } else {
                            terrain_draw_view(
                                mode,
                                screen,
                                reflected,
                                near_row,
                                model,
                                world_viewport,
                                sky.map(|sky| sky.viewport),
                                near.each_ref()
                                    .map(|view| view.as_ref().map(|view| view.viewport)),
                                extent,
                            )?
                        };
                        let use_uploaded =
                            uploaded.is_some_and(|mesh| range_index >= mesh.range_start);
                        if use_uploaded != bound_uploaded_mesh {
                            let (vertex, index) =
                                if let Some(mesh) = uploaded.filter(|_| use_uploaded) {
                                    (&mesh.vertex, &mesh.index)
                                } else {
                                    (self.vertex_buffer_ref()?, self.index_buffer_ref()?)
                                };
                            device.device().cmd_bind_vertex_buffers(
                                command_buffer,
                                0,
                                &[vertex.buffer],
                                &offsets,
                            );
                            device.device().cmd_bind_index_buffer(
                                command_buffer,
                                index.buffer,
                                0,
                                vk::IndexType::UINT32,
                            );
                            bound_uploaded_mesh = use_uploaded;
                        }
                        let state = if reflected {
                            super::reflection::reflected_draw_pipeline_state(
                                range,
                                shifted_reflection,
                            )
                        } else {
                            range.pipeline_state
                        };
                        let state = sky_screen_pipeline_state(
                            state,
                            screen,
                            sky.is_some() && !reflected && near_row.is_none() && model.is_none(),
                        );
                        let state = effect
                            .map_or(state, |layer| terrain_effect_pipeline_state(state, layer));
                        let pipeline = resources.pipelines.get(&(state.into(), reflected)).ok_or(
                            VulkanSmokeRendererError::InvariantViolation {
                                context: "static draw pipeline variant",
                            },
                        )?;
                        device.device().cmd_bind_pipeline(
                            command_buffer,
                            vk::PipelineBindPoint::GRAPHICS,
                            *pipeline,
                        );
                        let frame_offset = u32::try_from(
                            resources.frame_uniform_stride.saturating_mul(
                                u64::try_from(
                                    self.current_frame * super::FRAME_VIEWS_PER_SLOT + view_slot,
                                )
                                .unwrap_or(u64::MAX),
                            ),
                        )
                        .unwrap_or(u32::MAX);
                        let material_offset = u32::try_from(
                            resources
                                .material_specular_stride
                                .saturating_mul(u64::try_from(texture_index).unwrap_or(u64::MAX)),
                        )
                        .unwrap_or(u32::MAX);
                        let point_light_offset =
                            u32::try_from(resources.point_light_stride.saturating_mul(
                                u64::try_from(self.current_frame).unwrap_or(u64::MAX),
                            ))
                            .unwrap_or(u32::MAX);
                        if texture_index >= resources.descriptor_sets.len() {
                            return Err(VulkanSmokeRendererError::InvariantViolation {
                                context: "static material descriptor set",
                            });
                        }
                        if let Some(set) = material_descriptor_change(
                            &mut renderer,
                            &mut textures,
                            texture_index,
                            frame_offset,
                            &mut bound_frame_offset,
                        ) {
                            device.device().cmd_bind_descriptor_sets(
                                command_buffer,
                                vk::PipelineBindPoint::GRAPHICS,
                                resources.pipeline_layout,
                                0,
                                std::slice::from_ref(&resources.descriptor_sets[set]),
                                &[frame_offset, material_offset, point_light_offset],
                            );
                        }
                        let alpha_cutoff = if state.alpha_test {
                            f32::from(range.alpha_test_reference) / 255.0
                        } else {
                            0.0
                        }
                        .to_ne_bytes();
                        device.device().cmd_push_constants(
                            command_buffer,
                            resources.pipeline_layout,
                            vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
                            0,
                            &alpha_cutoff,
                        );
                        let material_alpha = self.material_alphas.get(texture_index).ok_or(
                            VulkanSmokeRendererError::InvariantViolation {
                                context: "static material alpha",
                            },
                        )?;
                        let diffuse_alpha_override = self
                            .draw_range_diffuse_alpha_overrides
                            .get(range_index)
                            .ok_or(VulkanSmokeRendererError::InvariantViolation {
                                context: "draw-range diffuse-alpha override",
                            })?;
                        let diffuse_alpha_override = if reflected && range.terrain_reflection {
                            Some(fparkan_render::water::REFLECTED_WATER_ALPHA)
                        } else {
                            *diffuse_alpha_override
                        };
                        let material_alphas =
                            draw_material_alphas(*material_alpha, diffuse_alpha_override)
                                .map(f32::to_ne_bytes)
                                .concat();
                        device.device().cmd_push_constants(
                            command_buffer,
                            resources.pipeline_layout,
                            vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
                            4,
                            &material_alphas,
                        );
                        let material_lighting = self.material_lighting.get(texture_index).ok_or(
                            VulkanSmokeRendererError::InvariantViolation {
                                context: "static material lighting",
                            },
                        )?;
                        let material_lighting = material_lighting
                            .iter()
                            .flatten()
                            .flat_map(|value| value.to_ne_bytes())
                            .collect::<Vec<_>>();
                        device.device().cmd_push_constants(
                            command_buffer,
                            resources.pipeline_layout,
                            vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
                            12,
                            &material_lighting,
                        );
                        let material_uv_transforms = self
                            .material_uv_transforms
                            .get(texture_index)
                            .ok_or(VulkanSmokeRendererError::InvariantViolation {
                                context: "static material UV transforms",
                            })?;
                        let material_uv_transforms = material_uv_transforms
                            .iter()
                            .flatten()
                            .flat_map(|value| value.to_ne_bytes())
                            .collect::<Vec<_>>();
                        device.device().cmd_push_constants(
                            command_buffer,
                            resources.pipeline_layout,
                            vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
                            60,
                            &material_uv_transforms,
                        );
                        let material_mode = (mode
                        | if range.terrain_base_only { 16 } else { 0 }
                        // Native world FX use the fog color appropriate to their blend.
                        | if mode & 15 == 1 {
                            match state.blend {
                                LegacyBlendMode::SourceAlpha => 512,
                                LegacyBlendMode::Additive => 2048,
                                _ => 0,
                            }
                        } else {
                            0
                        }
                        | if reflected { 32 } else { 0 }
                        | if reflected && range.terrain_reflection {
                            256
                        } else {
                            0
                        }
                        | if !reflected
                            && reflection_plane.is_some()
                            && self.reflection_planes[range_index] == reflection_plane
                        {
                            64 | if shifted_reflection { 128 } else { 0 }
                                | resources.reflection.copy_material_mode
                        } else {
                            0
                        }) as f32;
                        let scissor = if let Some(index) = model {
                            let rect =
                                model_regions[index].expect("active model preview has a viewport");
                            if instrument.is_some() {
                                let world = instruments[index]
                                    .world
                                    .as_ref()
                                    .expect("instrument groups without a view have no draws");
                                viewport = instrument_viewport(world.viewport, rect)?;
                            } else {
                                viewport.x = rect.offset.x as f32;
                                viewport.y = rect.offset.y as f32;
                                viewport.width = rect.extent.width as f32;
                                viewport.height = rect.extent.height as f32;
                                if !preview_depth_cleared[index] {
                                    let depth = vk::ClearAttachment::default()
                                        .aspect_mask(vk::ImageAspectFlags::DEPTH)
                                        .clear_value(clear_values[1]);
                                    let region = vk::ClearRect::default().rect(rect).layer_count(1);
                                    device.device().cmd_clear_attachments(
                                        command_buffer,
                                        &[depth],
                                        &[region],
                                    );
                                    preview_depth_cleared[index] = true;
                                }
                            }
                            rect
                        } else {
                            render_area
                        };
                        let next_viewport = (
                            model,
                            [
                                viewport.x,
                                viewport.y,
                                viewport.width,
                                viewport.height,
                                viewport.min_depth,
                                viewport.max_depth,
                            ],
                        );
                        if viewport_state != Some(next_viewport) {
                            device
                                .device()
                                .cmd_set_viewport(command_buffer, 0, &[viewport]);
                            device
                                .device()
                                .cmd_set_scissor(command_buffer, 0, &[scissor]);
                            viewport_state = Some(next_viewport);
                        }
                        if !self.terrain_sky_draws_logged
                            && !reflected
                            && sky.is_some()
                            && (screen || mode & 4096 != 0)
                        {
                            eprintln!("ngi32_coverage terrain_sky_draw range={range_index} mode={} slot={view_slot} depth_bits={:08x?} depth={:?} blend={:?} alpha_test={} alpha_ref={} index_count={}", material_mode as i32, [viewport.min_depth.to_bits(), viewport.max_depth.to_bits()], state.depth, state.blend, state.alpha_test, range.alpha_test_reference, range.index_count);
                            logged_sky_draw = true;
                        }
                        if let Some(row) = near_row {
                            let index = (row - 9) as usize;
                            if !self.terrain_near_draws_logged[index] {
                                eprintln!("ngi32_coverage terrain_near_draw row={row} range={range_index} slot={view_slot} depth_bits={:08x?} depth={:?} blend={:?} alpha_test={} index_count={}", [viewport.min_depth.to_bits(), viewport.max_depth.to_bits()], state.depth, state.blend, state.alpha_test, range.index_count);
                                logged_near_draws[index] = true;
                            }
                        }
                        let material_mode = [material_mode.to_ne_bytes()];
                        device.device().cmd_push_constants(
                            command_buffer,
                            resources.pipeline_layout,
                            vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
                            124,
                            &material_mode.concat(),
                        );
                        device.device().cmd_draw_indexed(
                            command_buffer,
                            range.index_count,
                            1,
                            range.first_index,
                            0,
                            range.owner_scope,
                        );
                        if let Some(layer) = effect {
                            let index = (layer.row - 6) as usize;
                            if !self.terrain_effect_draws_logged[index]
                                && !logged_effect_draws[index]
                            {
                                eprintln!("ngi32_coverage terrain_effect_draw row={} range={range_index} slot={view_slot} depth_bits={:08x?} depth={:?} blend={:?} index_count={}", layer.row, [viewport.min_depth.to_bits(), viewport.max_depth.to_bits()], state.depth, state.blend, range.index_count);
                                logged_effect_draws[index] = true;
                            }
                        }
                        if let Some((_, side)) = instrument {
                            if !self.instrument_draws_logged[side] && !logged_instrument_draws[side]
                            {
                                let viewport_bits = [
                                    viewport.x,
                                    viewport.y,
                                    viewport.width,
                                    viewport.height,
                                    viewport.min_depth,
                                    viewport.max_depth,
                                ]
                                .map(f32::to_bits);
                                eprintln!("ngi32_coverage instrument_draw side={} slot={view_slot} range={range_index} viewport={viewport_bits:08x?} depth={:?} index_count={}", instrument_side(side), state.depth, range.index_count);
                                logged_instrument_draws[side] = true;
                            }
                        }
                    }
                    clear_instrument(1);
                }
                clear_scene(None, false);
                device.device().cmd_end_render_pass(command_buffer);
                if !reflected {
                    scene.in_main_pass.set(false);
                }
                if reflected {
                    let image = resources.reflection.color.as_ref().ok_or(
                        VulkanSmokeRendererError::InvariantViolation {
                            context: "reflection target",
                        },
                    )?;
                    let barrier = vk::ImageMemoryBarrier::default()
                        .old_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
                        .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                        .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
                        .dst_access_mask(vk::AccessFlags::SHADER_READ)
                        .image(image.image)
                        .subresource_range(super::color_subresource_range(1));
                    device.device().cmd_pipeline_barrier(
                        command_buffer,
                        vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
                        vk::PipelineStageFlags::FRAGMENT_SHADER,
                        vk::DependencyFlags::empty(),
                        &[],
                        &[],
                        &[barrier],
                    );
                }
            }
        }
        self.terrain_sky_draws_logged |= logged_sky_draw;
        self.terrain_scene_clear_logged |= logged_scene_clear;
        for (logged, current) in self
            .terrain_effect_draws_logged
            .iter_mut()
            .zip(logged_effect_draws)
        {
            *logged |= current;
        }
        for (logged, current) in self
            .terrain_near_draws_logged
            .iter_mut()
            .zip(logged_near_draws)
        {
            *logged |= current;
        }
        for side in 0..2 {
            self.instrument_draws_logged[side] |= logged_instrument_draws[side];
            for stage in 0..2 {
                self.instrument_clears_logged[side][stage] |= logged_instrument_clears[side][stage];
            }
        }
        // End of this command buffer's stage references. Descriptor ownership
        // continues until the resources are retired after device completion.
        for &handle in &renderer[26..30] {
            if handle != 0 {
                release(&mut textures[handle as usize - 1], handle, |_, _| {
                    unreachable!("Ngi32.dll RVA 0x10120: descriptor still owns the texture")
                });
            }
        }
        Ok(())
    }

    /// Records the windowed present of Ngi32 RVA 0x6d00 into the image's
    /// present command buffer: the DDraw `Blt` of `src` in the back buffer to
    /// `dst` in the swapchain image, and the optional readback of the whole
    /// back buffer. Rectangles are DDraw `RECT`s (left, top, right, bottom).
    fn record_present(
        &self,
        image_index: usize,
        src: [i32; 4],
        dst: [i32; 4],
    ) -> Result<(), VulkanSmokeRendererError> {
        let device = self.device_ref()?;
        let back_buffer = self.back_buffer_ref()?;
        let swapchain_images = self.swapchain_images_ref()?;
        let image = swapchain_images.images[image_index];
        let command_buffer = swapchain_images.command_buffers[image_index];
        let back_extent = back_buffer.extent();
        let image_extent = self.swapchain_ref()?.report.plan.extent;
        let region = blt_copy_region(src, dst, back_extent, image_extent)?;
        // SAFETY: The image fence wait retired this command buffer's last submission.
        unsafe {
            device
                .device()
                .reset_command_buffer(command_buffer, vk::CommandBufferResetFlags::empty())
        }
        .map_err(|error| VulkanSmokeRendererError::VulkanOperation {
            context: "vkResetCommandBuffer(present)",
            result: error,
        })?;
        let begin_info = vk::CommandBufferBeginInfo::default();
        // SAFETY: The command buffer is in the initial state after reset and recorded on one thread.
        unsafe {
            device
                .device()
                .begin_command_buffer(command_buffer, &begin_info)
        }
        .map_err(|error| VulkanSmokeRendererError::VulkanOperation {
            context: "vkBeginCommandBuffer(present)",
            result: error,
        })?;
        let range = super::color_subresource_range(1);
        let back_to_transfer = vk::ImageMemoryBarrier::default()
            .old_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
            .new_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
            .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
            .dst_access_mask(vk::AccessFlags::TRANSFER_READ)
            .image(back_buffer.color.image)
            .subresource_range(range);
        let image_to_transfer = vk::ImageMemoryBarrier::default()
            .old_layout(if swapchain_images.initialized[image_index] {
                vk::ImageLayout::PRESENT_SRC_KHR
            } else {
                vk::ImageLayout::UNDEFINED
            })
            .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .src_access_mask(vk::AccessFlags::empty())
            .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE)
            .image(image)
            .subresource_range(range);
        // The previous frame's readback copy wrote the same buffer.
        let readback_to_transfer = vk::BufferMemoryBarrier::default()
            .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
            .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE)
            .buffer(back_buffer.readback.buffer)
            .offset(0)
            .size(vk::WHOLE_SIZE);
        let back_to_attachment = vk::ImageMemoryBarrier::default()
            .old_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
            .new_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
            .src_access_mask(vk::AccessFlags::empty())
            .dst_access_mask(
                vk::AccessFlags::COLOR_ATTACHMENT_READ | vk::AccessFlags::COLOR_ATTACHMENT_WRITE,
            )
            .image(back_buffer.color.image)
            .subresource_range(range);
        let image_to_present = vk::ImageMemoryBarrier::default()
            .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .new_layout(vk::ImageLayout::PRESENT_SRC_KHR)
            .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
            .dst_access_mask(vk::AccessFlags::empty())
            .image(image)
            .subresource_range(range);
        let color_layers = vk::ImageSubresourceLayers::default()
            .aspect_mask(vk::ImageAspectFlags::COLOR)
            .mip_level(0)
            .base_array_layer(0)
            .layer_count(1);
        let readback_region = vk::BufferImageCopy::default()
            .image_subresource(color_layers)
            .image_extent(vk::Extent3D {
                width: back_extent.0,
                height: back_extent.1,
                depth: 1,
            });
        // SAFETY: Both images and the readback buffer are live; the scene
        // submission precedes this one on the same queue, and the barriers
        // order the copies against it and against the next scene.
        unsafe {
            device.device().cmd_pipeline_barrier(
                command_buffer,
                vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT | vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::empty(),
                &[],
                if self.readback_enabled {
                    std::slice::from_ref(&readback_to_transfer)
                } else {
                    &[]
                },
                &[back_to_transfer, image_to_transfer],
            );
            if let Some(region) = region {
                device.device().cmd_copy_image(
                    command_buffer,
                    back_buffer.color.image,
                    vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                    image,
                    vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                    &[region],
                );
            }
            if self.readback_enabled {
                device.device().cmd_copy_image_to_buffer(
                    command_buffer,
                    back_buffer.color.image,
                    vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                    back_buffer.readback.buffer,
                    &[readback_region],
                );
            }
            device.device().cmd_pipeline_barrier(
                command_buffer,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &[back_to_attachment],
            );
            device.device().cmd_pipeline_barrier(
                command_buffer,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &[image_to_present],
            );
        }
        // SAFETY: Every copy and layout transition has been recorded in this buffer.
        unsafe { device.device().end_command_buffer(command_buffer) }.map_err(|error| {
            VulkanSmokeRendererError::VulkanOperation {
                context: "vkEndCommandBuffer(present)",
                result: error,
            }
        })?;
        Ok(())
    }

    fn destroy_swapchain_images(&mut self) {
        let Some(device) = self.device.as_ref() else {
            return;
        };
        for sync in self.frame_sync.drain(..) {
            // SAFETY: These sync objects belong to this device and are destroyed once.
            unsafe {
                device
                    .device()
                    .destroy_semaphore(sync.image_available, None);
                device.device().destroy_fence(sync.fence, None);
            }
        }
        if let Some(images) = self.swapchain_images.take() {
            destroy_swapchain_images(device, self.command_pool, images);
        }
        self.images_in_flight.clear();
        self.current_frame = 0;
    }

    fn destroy_swapchain_resources(&mut self) {
        let Some(device) = self.device.as_ref() else {
            return;
        };
        if let Some(resources) = self.swapchain_resources.take() {
            destroy_swapchain_resources(device, resources);
        }
    }

    fn destroy_back_buffer(&mut self) {
        let Some(device) = self.device.as_ref() else {
            return;
        };
        if let Some(back_buffer) = self.back_buffer.take() {
            destroy_back_buffer(device, self.command_pool, back_buffer);
        }
        self.readback_ready = false;
    }

    fn destroy_device_owned_resources(&mut self) {
        self.destroy_swapchain_images();
        self.destroy_swapchain_resources();
        self.destroy_back_buffer();
        if let Some(device) = self.device.as_ref() {
            if let Some(mesh) = self.preview_mesh.take() {
                mesh.destroy(device);
            }
            if self.pipeline_cache != vk::PipelineCache::null() {
                // SAFETY: All pipeline creation has finished on this device.
                unsafe {
                    device
                        .device()
                        .destroy_pipeline_cache(self.pipeline_cache, None)
                };
                self.pipeline_cache = vk::PipelineCache::null();
            }
            for texture in self.textures.drain(..) {
                destroy_allocated_image(device, &texture);
            }
            for (_, ngi_image) in std::mem::take(&mut self.ngi_images) {
                destroy_allocated_image(device, &ngi_image.image);
            }
            self.ngi_slot_overrides.clear();
            if let Some(buffer) = self.index_buffer.take() {
                // SAFETY: Buffer and memory belong to this device and are destroyed once after the device has been idled and frame work has been torn down.
                unsafe {
                    device.device().destroy_buffer(buffer.buffer, None);
                    device.device().free_memory(buffer.memory, None);
                }
            }
            if let Some(buffer) = self.vertex_buffer.take() {
                // SAFETY: Buffer and memory belong to this device and are destroyed once after the device has been idled and frame work has been torn down.
                unsafe {
                    device.device().destroy_buffer(buffer.buffer, None);
                    device.device().free_memory(buffer.memory, None);
                }
            }
            // SAFETY: The command pool belongs to this device and is destroyed once after the device is idle and all command buffers allocated from it were freed above.
            unsafe {
                device
                    .device()
                    .destroy_command_pool(self.command_pool, None);
            };
        }
        self.pending_extent = None;
    }

    fn shutdown_inner(&mut self) -> Result<VulkanSmokeShutdownReport, VulkanSmokeRendererError> {
        self.shut_down_ngi32()?;
        let completed_readback = if let Some(device) = self.device.as_ref() {
            // SAFETY: The logical device remains live until teardown finishes and idling prevents in-flight work from touching swapchain, buffers, sync objects or the command pool after destruction starts.
            unsafe { device.device().device_wait_idle() }.map_err(|error| {
                VulkanSmokeRendererError::VulkanOperation {
                    context: "vkDeviceWaitIdle",
                    result: error,
                }
            })?;
            self.completed_readback(device)?
        } else {
            None
        };
        let (format, (width, height)) = self
            .back_buffer
            .as_ref()
            .map_or((0, (0, 0)), |back_buffer| {
                (back_buffer.format, back_buffer.extent())
            });
        let readback_artifact = completed_readback.map(|bytes| {
            self.report.readback_byte_count = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
            self.report.readback_fnv1a64 = fnv1a64(&bytes);
            VulkanReadbackArtifact {
                format,
                width,
                height,
                bytes,
            }
        });
        self.destroy_device_owned_resources();
        let validation = take_runtime_children_with_validation_snapshot(
            &mut self.surface,
            &mut self.device,
            &mut self.swapchain,
            self.validation.as_ref(),
            VulkanValidationMessenger::report,
        )
        .unwrap_or_default();
        self.validation.take();
        self.instance.take();
        Ok(VulkanSmokeShutdownReport {
            renderer_report: self.report.clone(),
            readback_artifact,
            swapchain_recreate_count: self.swapchain_recreate_count,
            validation,
        })
    }

    fn completed_readback(
        &self,
        device: &VulkanLogicalDeviceProbe,
    ) -> Result<Option<Vec<u8>>, VulkanSmokeRendererError> {
        let Some(back_buffer) = self.back_buffer.as_ref() else {
            return Ok(None);
        };
        if !self.readback_enabled || !self.readback_ready {
            return Ok(None);
        }
        let (width, height) = back_buffer.extent();
        let byte_len = usize::try_from(width)
            .ok()
            .and_then(|width| {
                usize::try_from(height)
                    .ok()
                    .and_then(|height| width.checked_mul(height))
            })
            .and_then(|pixels| pixels.checked_mul(4))
            .ok_or(VulkanSmokeRendererError::InvalidStaticMesh {
                context: "completed readback byte length",
            })?;
        Ok(Some(readback_buffer_bytes(
            device,
            &back_buffer.readback,
            byte_len,
        )?))
    }

    fn teardown(&mut self) {
        if let Some(device) = self.device.as_ref() {
            // SAFETY: The logical device remains live until teardown finishes and idling prevents in-flight work from touching swapchain, buffers, sync objects or the command pool after destruction starts.
            let _ = unsafe { device.device().device_wait_idle() };
        }
        self.destroy_device_owned_resources();
        let _ = take_runtime_children_with_validation_snapshot(
            &mut self.surface,
            &mut self.device,
            &mut self.swapchain,
            self.validation.as_ref(),
            VulkanValidationMessenger::report,
        );
        self.validation.take();
        self.instance.take();
    }
}

/// Clips a DDraw `Blt` of `src` (back buffer) to `dst` (window) against both
/// surfaces, as the primary's clipper does. `None` means nothing is visible.
/// DDraw would stretch unequal sizes; Ngi32 RVA 0x6d00 never asks for that.
fn blt_copy_region(
    src: [i32; 4],
    dst: [i32; 4],
    src_extent: (u32, u32),
    dst_extent: (u32, u32),
) -> Result<Option<vk::ImageCopy>, VulkanSmokeRendererError> {
    let mut src_origin = [i64::from(src[0]), i64::from(src[1])];
    let mut dst_origin = [i64::from(dst[0]), i64::from(dst[1])];
    let mut size = [
        i64::from(src[2]) - i64::from(src[0]),
        i64::from(src[3]) - i64::from(src[1]),
    ];
    if [
        i64::from(dst[2]) - i64::from(dst[0]),
        i64::from(dst[3]) - i64::from(dst[1]),
    ] != size
    {
        return Err(VulkanSmokeRendererError::InvariantViolation {
            context: "Ngi32 RVA 0x6d00: stretching Blt is not implemented",
        });
    }
    let src_limit = [i64::from(src_extent.0), i64::from(src_extent.1)];
    let dst_limit = [i64::from(dst_extent.0), i64::from(dst_extent.1)];
    // DDraw clips only the destination; a source rect outside the source
    // surface fails with DDERR_INVALIDRECT, which no Ngi32 caller reaches.
    if src_origin[0] < 0
        || src_origin[1] < 0
        || src_origin[0] + size[0] > src_limit[0]
        || src_origin[1] + size[1] > src_limit[1]
    {
        return Err(VulkanSmokeRendererError::InvariantViolation {
            context: "Ngi32 RVA 0x6d00: Blt source rect outside the back buffer",
        });
    }
    for axis in 0..2 {
        let skip = (-src_origin[axis]).max(-dst_origin[axis]).max(0);
        src_origin[axis] += skip;
        dst_origin[axis] += skip;
        size[axis] = (size[axis] - skip)
            .min(src_limit[axis] - src_origin[axis])
            .min(dst_limit[axis] - dst_origin[axis]);
        if size[axis] <= 0 {
            return Ok(None);
        }
    }
    let layers = vk::ImageSubresourceLayers::default()
        .aspect_mask(vk::ImageAspectFlags::COLOR)
        .mip_level(0)
        .base_array_layer(0)
        .layer_count(1);
    // Every value lies in 0..=u32::MAX after clipping against u32 extents.
    let offset = |origin: [i64; 2]| vk::Offset3D {
        x: i32::try_from(origin[0]).unwrap_or(i32::MAX),
        y: i32::try_from(origin[1]).unwrap_or(i32::MAX),
        z: 0,
    };
    Ok(Some(
        vk::ImageCopy::default()
            .src_subresource(layers)
            .src_offset(offset(src_origin))
            .dst_subresource(layers)
            .dst_offset(offset(dst_origin))
            .extent(vk::Extent3D {
                width: u32::try_from(size[0]).unwrap_or(0),
                height: u32::try_from(size[1]).unwrap_or(0),
                depth: 1,
            }),
    ))
}

/// The message of a panic caught from the Ngi32 stand-ins and ported code.
fn panic_reason(panic: &(dyn std::any::Any + Send)) -> String {
    panic
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).to_owned()))
        .unwrap_or_else(|| "panic".into())
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

impl Drop for VulkanSmokeRenderer {
    fn drop(&mut self) {
        self.teardown();
    }
}

fn deduplicate_texture_sources<'a>(
    sources: &[&'a super::VulkanStaticTexture],
) -> (Vec<&'a super::VulkanStaticTexture>, Vec<usize>) {
    let mut indices = std::collections::HashMap::new();
    let mut unique = Vec::new();
    let mut slots = Vec::with_capacity(sources.len());
    for &source in sources {
        let index = *indices.entry(source).or_insert_with(|| {
            let index = unique.len();
            unique.push(source);
            index
        });
        slots.push(index);
    }
    (unique, slots)
}

fn geometry_upload_range(
    count: usize,
    unchanged: usize,
    capacity: usize,
) -> Result<std::ops::Range<usize>, VulkanSmokeRendererError> {
    if unchanged > count || unchanged > capacity {
        return Err(VulkanSmokeRendererError::InvalidStaticMesh {
            context: "unchanged mesh prefix exceeds uploaded or retained geometry",
        });
    }
    Ok(if count > capacity {
        0..count
    } else {
        unchanged..count
    })
}

fn validate_geometry_upload(
    vertices: &[super::VulkanStaticVertex],
    indices: &[u32],
    current_ranges: &[super::VulkanStaticDrawRange],
    geometry_ranges: &[super::VulkanDynamicDrawRange],
    retained_vertex_capacity: usize,
    retained_index_capacity: usize,
) -> Result<(), VulkanSmokeRendererError> {
    if vertices.is_empty() || indices.is_empty() {
        return Err(VulkanSmokeRendererError::InvalidStaticMesh {
            context: "dynamic mesh upload cannot have zero-sized geometry",
        });
    }
    if !indices.len().is_multiple_of(3) {
        return Err(VulkanSmokeRendererError::InvalidStaticMesh {
            context: "dynamic mesh index upload is not a triangle list",
        });
    }
    if vertices.iter().any(|vertex| {
        !vertex
            .position
            .iter()
            .chain(vertex.color.iter())
            .chain(vertex.normal.iter())
            .chain(vertex.uv.iter())
            .chain(vertex.detail_uv.iter())
            .chain(std::iter::once(&vertex.overlay_alpha))
            .all(|value| value.is_finite())
            || !(0.0..=1.0).contains(&vertex.overlay_alpha)
    }) {
        return Err(VulkanSmokeRendererError::InvalidStaticMesh {
            context: "dynamic mesh vertex attributes must be finite and overlay alpha must be 0..1",
        });
    }
    if indices.iter().any(|&index| {
        usize::try_from(index)
            .ok()
            .is_none_or(|index| index >= vertices.len())
    }) {
        return Err(VulkanSmokeRendererError::InvalidStaticMesh {
            context: "dynamic mesh index exceeds vertex count",
        });
    }
    if retained_vertex_capacity == 0 || retained_index_capacity == 0 {
        return Err(VulkanSmokeRendererError::InvariantViolation {
            context: "dynamic mesh retained allocation is empty",
        });
    }

    let mut next_ranges = current_ranges.to_vec();
    let mut changed = vec![false; current_ranges.len()];
    for geometry in geometry_ranges {
        if geometry.range_index >= current_ranges.len() {
            return Err(VulkanSmokeRendererError::InvalidStaticMesh {
                context: "dynamic mesh range index is out of bounds",
            });
        }
        if changed[geometry.range_index] {
            return Err(VulkanSmokeRendererError::InvalidStaticMesh {
                context: "dynamic mesh range is updated more than once",
            });
        }
        changed[geometry.range_index] = true;
        if geometry.first_index % 3 != 0 || geometry.index_count % 3 != 0 {
            return Err(VulkanSmokeRendererError::InvalidStaticMesh {
                context: "dynamic mesh range is not triangle aligned",
            });
        }
        let first = usize::try_from(geometry.first_index).map_err(|_| {
            VulkanSmokeRendererError::InvalidStaticMesh {
                context: "dynamic mesh range first index exceeds address space",
            }
        })?;
        let count = usize::try_from(geometry.index_count).map_err(|_| {
            VulkanSmokeRendererError::InvalidStaticMesh {
                context: "dynamic mesh range index count exceeds address space",
            }
        })?;
        let end = first
            .checked_add(count)
            .ok_or(VulkanSmokeRendererError::InvalidStaticMesh {
                context: "dynamic mesh range exceeds address space",
            })?;
        if end > indices.len() {
            return Err(VulkanSmokeRendererError::InvalidStaticMesh {
                context: "dynamic mesh range exceeds uploaded indices",
            });
        }
        next_ranges[geometry.range_index].first_index = geometry.first_index;
        next_ranges[geometry.range_index].index_count = geometry.index_count;
    }

    for range in next_ranges {
        if range.first_index % 3 != 0 || range.index_count % 3 != 0 {
            return Err(VulkanSmokeRendererError::InvalidStaticMesh {
                context: "retained dynamic mesh range is not triangle aligned",
            });
        }
        let first = usize::try_from(range.first_index).map_err(|_| {
            VulkanSmokeRendererError::InvalidStaticMesh {
                context: "retained dynamic mesh range first index exceeds address space",
            }
        })?;
        let count = usize::try_from(range.index_count).map_err(|_| {
            VulkanSmokeRendererError::InvalidStaticMesh {
                context: "retained dynamic mesh range index count exceeds address space",
            }
        })?;
        let end = first
            .checked_add(count)
            .ok_or(VulkanSmokeRendererError::InvalidStaticMesh {
                context: "retained dynamic mesh range exceeds address space",
            })?;
        if end > indices.len() {
            return Err(VulkanSmokeRendererError::InvalidStaticMesh {
                context: "retained dynamic mesh range exceeds uploaded indices",
            });
        }
    }
    Ok(())
}

fn apply_geometry_range_updates(
    ranges: &mut [super::VulkanStaticDrawRange],
    capacities: &mut [u32],
    world_queues: &[Option<bool>],
    geometry_ranges: &[super::VulkanDynamicDrawRange],
    draw_order_dirty: &mut bool,
) {
    for geometry in geometry_ranges {
        // `validate_geometry_upload` has already checked every handle. Keep
        // this helper infallible so state is changed only after the Vulkan
        // upload succeeds.
        let range = &mut ranges[geometry.range_index];
        mark_draw_order_dirty_on_activity_change(
            world_queues[geometry.range_index],
            range.index_count,
            geometry.index_count,
            draw_order_dirty,
        );
        range.first_index = geometry.first_index;
        range.index_count = geometry.index_count;
        // A moved segment no longer owns the old tail. Keeping the previous
        // range capacity would let a later count setter read indices from a
        // different segment. The shared GPU allocation itself remains
        // retained; this is the logical capacity of this range's segment.
        capacities[geometry.range_index] = geometry.index_count;
    }
}

// iron3d.dll RVA 0x412a0 submits the active instruments together, in panel
// order. Their handles can occur at different positions in the scene order.
fn preview_draw_groups<'a>(
    order: &'a [usize],
    previews: &'a [super::VulkanModelPreview],
    uploaded_start: Option<usize>,
    reflected: bool,
) -> impl Iterator<Item = Range<usize>> + Clone + 'a {
    let is_instrument = move |index| {
        previews.iter().any(|model| {
            matches!(model.camera, VulkanPreviewCamera::Instrument { .. })
                && model.ranges.contains(&index)
        })
    };
    let first_instrument = if !reflected
        && previews
            .iter()
            .any(|preview| matches!(preview.camera, VulkanPreviewCamera::Instrument { .. }))
    {
        order.iter().copied().find(|&index| is_instrument(index))
    } else {
        None
    };
    order
        .iter()
        .copied()
        .filter(move |&index| uploaded_start.is_none_or(|start| index < start))
        .flat_map(move |index| {
            previews
                .iter()
                .filter(move |preview| {
                    !reflected
                        && (preview.draw_before == Some(index)
                            || first_instrument == Some(index)
                                && matches!(preview.camera, VulkanPreviewCamera::Instrument { .. }))
                })
                .map(|preview| preview.ranges.clone())
                .chain((!is_instrument(index)).then_some(index..index + 1))
        })
}

fn take_pending_clear(pending: &mut Vec<PendingClear>, before: usize) -> Option<PendingClear> {
    match pending.len().checked_sub(before) {
        Some(0) => None,
        Some(1) => pending.pop(),
        _ => panic!("Ngi32.dll RVA 0x7ca0: unexpected Clear attachment count"),
    }
}

// Terrain.dll RVA 0x1e870: clear the completed camera's depth before the
// first interface/model group, or just before the main pass ends.
fn take_scene_clear(
    pending: &mut Option<(PendingClear, usize)>,
    reflected: bool,
    startup_end: usize,
    before: Option<usize>,
    model: bool,
) -> Option<(PendingClear, usize)> {
    if !reflected
        && pending.as_ref().is_some_and(|(_, first_overlay)| {
            model || before.is_none_or(|start| (*first_overlay..startup_end).contains(&start))
        })
    {
        pending.take()
    } else {
        None
    }
}

#[cfg(test)]
mod scene_clear_tests;

fn instrument_viewport(
    words: [u32; 6],
    rect: vk::Rect2D,
) -> Result<vk::Viewport, VulkanSmokeRendererError> {
    if words[..4]
        != [
            rect.offset.x as u32,
            rect.offset.y as u32,
            rect.extent.width,
            rect.extent.height,
        ]
    {
        return Err(VulkanSmokeRendererError::InvariantViolation {
            context: "iron3d.dll RVA 0x42117: instrument viewport differs from its RECT",
        });
    }
    let viewport = super::terrain_view::world_viewport(words);
    if !viewport.min_depth.is_finite() || !viewport.max_depth.is_finite() {
        return Err(VulkanSmokeRendererError::InvalidStaticCamera {
            context: "iron3d.dll RVA 0x42117: non-finite instrument viewport depth",
        });
    }
    Ok(viewport)
}

#[cfg(test)]
mod instrument_preview_tests {
    use super::*;
    use crate::VulkanModelPreview;

    fn preview(side: usize, ranges: Range<usize>) -> VulkanModelPreview {
        VulkanModelPreview {
            ranges,
            draw_before: None,
            viewport: VulkanPreviewViewport::Pixels(if side == 0 {
                [11, 394, 171, 554]
            } else {
                [629, 394, 789, 554]
            }),
            camera: VulkanPreviewCamera::Instrument {
                side,
                matrix: [
                    0, 0xbf7ff800, 0, 0, 0x3f800000, 0, 0x80000000, 0xc0800000, 0, 0, 0x3f7ff800,
                    0, 0, 0, 0, 0x3f800000,
                ],
                fov: 0x3fa78d36,
            },
            eye: [0.0, -4.0, 0.0],
            lights: Default::default(),
            lighting_floor: None,
        }
    }

    #[test]
    fn instrument_groups_keep_both_whole_windows_in_panel_order() {
        let previews = [preview(0, 8..11), preview(1, 2..5)];
        let order = [0, 2, 3, 4, 1, 5, 6, 7, 8, 9, 10, 11];
        let groups = preview_draw_groups(&order, &previews, None, false).collect::<Vec<_>>();
        assert_eq!(groups, [0..1, 8..11, 2..5, 1..2, 5..6, 6..7, 7..8, 11..12]);
        let counts = [0, 0, 0, 6, 0, 0, 0, 0, 0, 9, 0, 0];
        for (group, expected) in [(&groups[1], 9), (&groups[2], 3)] {
            assert_eq!(
                group
                    .clone()
                    .filter(|&range| counts[range] != 0)
                    .collect::<Vec<_>>(),
                [expected]
            );
            assert_eq!(counts[group.start], 0);
            assert_eq!(counts[group.end - 1], 0);
        }
        assert_eq!(
            preview_draw_groups(&order, &previews, None, true)
                .flatten()
                .collect::<Vec<_>>(),
            [0, 1, 5, 6, 7, 11],
        );
        let right = &previews[1..];
        let groups = preview_draw_groups(&order, right, None, false).collect::<Vec<_>>();
        assert_eq!(groups[1], 2..5);
        assert_eq!(groups.len(), order.len() - 2);
        assert!(matches!(
            right[0].camera,
            VulkanPreviewCamera::Instrument { side: 1, .. }
        ));
    }

    #[test]
    fn instrument_clears_are_captured_in_call_order_without_taking_initial_clear() {
        let depth_clear = |x| PendingClear {
            attachment: vk::ClearAttachment::default().aspect_mask(vk::ImageAspectFlags::DEPTH),
            rect: vk::ClearRect::default()
                .rect(vk::Rect2D {
                    offset: vk::Offset2D { x, y: 394 },
                    extent: vk::Extent2D {
                        width: 160,
                        height: 160,
                    },
                })
                .layer_count(1),
        };
        let mut pending = vec![depth_clear(0)];
        let mut instrument = InstrumentFrameView::default();
        let before = pending.len();
        pending.push(depth_clear(11));
        instrument.clears[0] = take_pending_clear(&mut pending, before);
        let before = pending.len();
        assert!(take_pending_clear(&mut pending, before).is_none());
        pending.push(depth_clear(629));
        instrument.clears[1] = take_pending_clear(&mut pending, before);
        assert_eq!(
            instrument
                .clears
                .map(|clear| clear.unwrap().rect.rect.offset.x),
            [11, 629]
        );
        assert!(instrument.world.is_none());
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].rect.rect.offset.x, 0);
    }

    #[test]
    fn instrument_viewport_uses_the_snapshot_and_checks_the_scissor() {
        for (side, x) in [(0, 11), (1, 629)] {
            let model = preview(side, 0..1);
            let rect = preview_rect((800, 600), model.viewport);
            let words = [x, 394, 160, 160, 0x3dcccccd, 0x3f7d70a4];
            let viewport = instrument_viewport(words, rect).unwrap();
            assert_eq!(
                [viewport.x, viewport.y, viewport.width, viewport.height],
                [x as f32 + 0.5, 394.5, 160.0, 160.0]
            );
            assert_eq!(
                [viewport.min_depth.to_bits(), viewport.max_depth.to_bits()],
                [0x3dcccccd, 0x3f7d70a4]
            );
            let mut mismatched = words;
            mismatched[0] += 1;
            assert!(instrument_viewport(mismatched, rect).is_err());
        }
    }
}

// Select the adapter's dynamic view and shader flags from the actual
// Terrain camera snapshots. World, reflection, cockpit, and previews retain
// their original slots. The transformed sky screen shares the dome material.
pub(super) fn terrain_draw_view(
    mode: i32,
    screen: bool,
    reflected: bool,
    near_row: Option<u8>,
    model: Option<usize>,
    world: Option<[u32; 6]>,
    sky: Option<[u32; 6]>,
    near: [Option<[u32; 6]>; 2],
    extent: (u32, u32),
) -> Result<(i32, usize, vk::Viewport), VulkanSmokeRendererError> {
    let mut mode = if screen { mode | 8 } else { mode };
    if let Some(row) = near_row {
        let words =
            near[(row - 9) as usize].ok_or(VulkanSmokeRendererError::InvariantViolation {
                context: "Terrain.dll RVA 0x1ea40: missing nonempty near layer snapshot",
            })?;
        return Ok((mode, 2, super::terrain_view::world_viewport(words)));
    }
    let primary = !reflected && model.is_none();
    let (slot, viewport) = if primary && world.is_some() && mode & 12 == 4 {
        let words = sky.ok_or(VulkanSmokeRendererError::InvariantViolation {
            context: "Terrain.dll RVA 0x48110: missing main sky view",
        })?;
        mode |= 4096;
        (
            super::SKY_VIEW_SLOT,
            super::terrain_view::world_viewport(words),
        )
    } else {
        let slot = if let Some(index) = model {
            3 + index
        } else {
            usize::from(reflected)
        };
        let viewport = if let Some(words) = world.filter(|_| primary && mode & 12 == 0) {
            super::terrain_view::world_viewport(words)
        } else {
            super::swapchain_resources::draw_viewport(extent, mode as f32)
        };
        (slot, viewport)
    };
    Ok((mode, slot, viewport))
}

fn sky_screen_pipeline_state(
    state: LegacyPipelineState,
    screen: bool,
    live_sky: bool,
) -> LegacyPipelineState {
    if screen && !live_sky {
        apply_world_transparency(state, true)
    } else {
        state
    }
}

// Terrain.dll RVA 0x1ea40, sorted Control FX camera snapshots for the primary pass.
fn terrain_effect_draw_view(
    layer: EffectLayer,
    sorted: [Option<[u32; 6]>; 3],
) -> Result<(usize, vk::Viewport), VulkanSmokeRendererError> {
    let (index, slot) = match layer.row {
        6 => (1, 0),
        7 => (2, super::EFFECT_VIEW_SLOT),
        _ => {
            return Err(VulkanSmokeRendererError::InvariantViolation {
                context: "Terrain.dll RVA 0x1ea40: unexpected sorted effect layer",
            })
        }
    };
    let words = sorted[index].ok_or(VulkanSmokeRendererError::InvariantViolation {
        context: "Terrain.dll RVA 0x1ea40: missing nonempty effect layer snapshot",
    })?;
    Ok((slot, super::terrain_view::world_viewport(words)))
}

// Terrain.dll RVA 0x18910, the low byte of CShade +0x172c disables the Z test.
fn terrain_effect_pipeline_state(
    state: LegacyPipelineState,
    layer: EffectLayer,
) -> LegacyPipelineState {
    if layer.test_off as u8 != 0 {
        LegacyPipelineState {
            depth: LegacyDepthMode::Disabled,
            ..state
        }
    } else {
        state
    }
}

fn near_world_transparency(transparent: bool, row: Option<u8>) -> bool {
    transparent && !row.is_some_and(|row| row != 0)
}

fn apply_world_transparency(
    base_state: LegacyPipelineState,
    transparent: bool,
) -> LegacyPipelineState {
    if transparent && base_state.depth != LegacyDepthMode::Disabled {
        LegacyPipelineState {
            depth: LegacyDepthMode::TestReadOnly,
            ..base_state
        }
    } else {
        base_state
    }
}

fn draw_material_alphas(
    material_alphas: [f32; 2],
    diffuse_alpha_override: Option<f32>,
) -> [f32; 2] {
    [
        diffuse_alpha_override.unwrap_or(material_alphas[0]),
        material_alphas[1],
    ]
}

pub(super) fn pipeline_variants(original: LegacyPipelineState) -> [LegacyPipelineState; 18] {
    std::array::from_fn(|index| match index {
        0 => original,
        1 => apply_world_transparency(original, true),
        2..=11 => {
            world_material_pipeline_states(original, ((index - 2) / 2) as u8, Some(index % 2 != 0))
                .expect("categories 0..=4 are valid")
                .1
        }
        12 => LegacyPipelineState {
            depth: LegacyDepthMode::Disabled,
            ..original
        },
        _ => LegacyPipelineState {
            depth: LegacyDepthMode::Disabled,
            ..original
                .with_material_category((index - 13) as u8)
                .expect("categories 0..=4 are valid")
        },
    })
}

fn world_material_pipeline_states(
    original: LegacyPipelineState,
    category: u8,
    world_queue: Option<bool>,
) -> Option<(LegacyPipelineState, LegacyPipelineState)> {
    let categorized = original.with_material_category(category)?;
    let Some(transparent) = world_queue else {
        return Some((original, original));
    };
    let base = categorized;
    Some((base, apply_world_transparency(base, transparent)))
}

/// Terrain.dll RVA 0x25b40 and 0x26d50. Replay from the stable range
/// order. Without explicit background ranges, world opaque ranges replace the
/// existing world slots and world transparent ranges follow in scene layer
/// order (5, 6, 7), each sorted by descending camera distance. With explicit backgrounds, opaque ranges are
/// compacted into world positions and sorted transparent ranges are inserted
/// after the last active background; fixed passes keep their relative order but
/// can shift slots. Zero-index-count ranges retain their inactive slots.
fn sorted_world_draw_order_with<K: Copy>(
    sorted: &mut [SortedPackets; 3],
    mut next: Vec<usize>,
    ranges: &[super::VulkanStaticDrawRange],
    world_queue: &[Option<bool>],
    sort_inputs: &[Option<(K, u32)>],
    effects: &[Option<(EffectLayer, u32)>],
    transparent_background_ranges: &[usize],
    stack: &mut X87Stack,
    mut distance: impl FnMut(&mut X87Stack, usize, K) -> (u32, [u32; 3]),
    position: Option<fn(K) -> [u32; 3]>,
) -> Result<(Vec<usize>, [u32; 3]), VulkanSmokeRendererError> {
    let mut world_opaque = Vec::new();
    let invalid = |context| VulkanSmokeRendererError::InvalidStaticMesh { context };
    let ordered_transparent = (|| {
        if sorted.iter().any(|queue| queue.count_1e470() != 0) {
            return Err(invalid("Terrain.dll RVA 0x1e470: queue is not empty"));
        }
        let trace_enabled = position.is_some()
            && std::env::var_os("FPARKAN_TRACE_TERRAIN_QUEUE").as_deref()
                == Some(std::ffi::OsStr::new("1"));
        let tracing = FIRST_TERRAIN_QUEUE
            .each_ref()
            .map(|once| trace_enabled && !once.is_completed());
        let mut submitted = [0; 3];
        let mut sources: [Vec<(u32, u32, [u32; 3])>; 3] = std::array::from_fn(|_| Vec::new());
        let mut keys: [Vec<(u32, u32, Real)>; 3] = std::array::from_fn(|_| Vec::new());
        let mut views = [None; 3];
        for &range_index in &next {
            let Some(range) = ranges
                .get(range_index)
                .filter(|range| range.index_count != 0)
            else {
                continue;
            };
            let world = world_queue.get(range_index).copied().flatten();
            let effect = effects.get(range_index).copied().flatten();
            if effect.is_some() && world != Some(true) {
                return Err(invalid(
                    "Terrain.dll RVA 0x1eb70: effect range conflicts with world queue",
                ));
            }
            match world {
                Some(false) => world_opaque.push(range_index),
                Some(true) => {
                    let mut submit = |queue: &mut SortedPackets, index: usize| {
                        let handle = u32::try_from(range_index)
                            .map_err(|_| "Terrain.dll RVA 0x25b40: range handle exceeds DWORD")?;
                        let (input, alpha) = sort_inputs
                            .get(range_index)
                            .copied()
                            .flatten()
                            .ok_or("Terrain.dll RVA 0x25b40: missing active packet key")?;
                        submitted[index] += 1;
                        if tracing[index] {
                            sources[index].push((handle, alpha, position.unwrap()(input)));
                        }
                        queue
                            .submit_25b40_stack(stack, handle, alpha, |stack| {
                                let view = distance(stack, index, input);
                                if tracing[index] {
                                    views[index] = Some(view);
                                    keys[index].push((handle, alpha, stack.st[0]));
                                }
                            })
                            .map(u32::from)
                    };
                    if let Some((layer, vertices)) = effect {
                        if layer.table != 1 {
                            return Err(invalid(
                                "Terrain.dll RVA 0x1eb70: unexpected Control FX table",
                            ));
                        }
                        // Terrain.dll RVA 0x1eb70, the small scene dispatch table.
                        let [_, fx6, fx7] = &mut *sorted;
                        let mut scene = [None, None, None, None, None, None, Some(fx6), Some(fx7)];
                        PacketCounts {
                            vertices,
                            indices: range.index_count,
                        }
                        .dispatch_1eb70(layer.table, layer.row, &mut [], &mut scene, |slot| {
                            let queue = slot
                                .as_deref_mut()
                                .ok_or("Terrain.dll RVA 0x1eb70: absent sorted scene layer")?;
                            submit(queue, (layer.row - 5) as usize)
                        })
                        .map_err(invalid)?;
                    } else {
                        submit(&mut sorted[0], 0).map_err(invalid)?;
                    }
                }
                None => {}
            }
        }
        let counts = sorted.each_ref().map(SortedPackets::count_1e470);
        let mut order = Vec::new();
        for (index, queue) in sorted.iter().enumerate() {
            let count = counts[index] as usize;
            if count > submitted[index] {
                return Err(invalid("Terrain.dll RVA 0x1e470: invalid queue count"));
            }
            if count != 0 {
                let entries = queue.entries();
                if tracing[index] {
                    let (layer, eye) = views[index]
                        .expect("Terrain.dll RVA 0x25b40: missing queue distance source");
                    trace_first_terrain_queue(
                        index + 5,
                        layer,
                        eye,
                        &sources[index],
                        &keys[index],
                        entries,
                    );
                }
                order.extend(entries.iter().map(|pair| pair[0] as usize));
            }
        }
        Ok((order, counts))
    })();
    for queue in sorted {
        queue.clear_1e4a0();
    }
    let (ordered_transparent, counts) = ordered_transparent?;

    if transparent_background_ranges.is_empty() {
        let mut world_order = world_opaque.into_iter().chain(ordered_transparent);
        next.retain_mut(|slot| {
            if world_queue.get(*slot).copied().flatten().is_some()
                && ranges
                    .get(*slot)
                    .is_some_and(|range| range.index_count != 0)
            {
                if let Some(replacement) = world_order.next() {
                    *slot = replacement;
                } else {
                    return false;
                }
            }
            true
        });
        return Ok((next, counts));
    }

    // Fixed sky backgrounds are not world-queue members. Remove the world
    // transparent slots, compact opaque ranges into the world slots, then
    // insert the sorted transparent queue after the explicit background group.
    let mut opaque_cursor = 0usize;
    let mut next_without_transparency = Vec::with_capacity(next.len());
    for slot in next {
        let active_world = ranges.get(slot).is_some_and(|range| range.index_count != 0);
        match world_queue.get(slot).copied().flatten() {
            Some(true) if active_world => {}
            Some(false) if active_world => {
                if let Some(&replacement) = world_opaque.get(opaque_cursor) {
                    next_without_transparency.push(replacement);
                    opaque_cursor += 1;
                } else {
                    next_without_transparency.push(slot);
                }
            }
            _ => next_without_transparency.push(slot),
        }
    }
    let insertion = transparent_background_ranges
        .iter()
        .filter_map(|background| {
            next_without_transparency
                .iter()
                .position(|range| range == background)
        })
        .max()
        .map(|index| index + 1);
    if let Some(insertion) = insertion {
        next_without_transparency.splice(insertion..insertion, ordered_transparent);
    } else if !ordered_transparent.is_empty() {
        return Err(invalid(
            "Terrain.dll RVA 0x1ea40: missing background anchor for sorted layers",
        ));
    }
    Ok((next_without_transparency, counts))
}

#[cfg(test)]
fn sorted_world_draw_order(
    sorted: &mut [SortedPackets; 3],
    next: Vec<usize>,
    ranges: &[super::VulkanStaticDrawRange],
    world_queue: &[Option<bool>],
    keys: &[Option<(Real, u32)>],
    effects: &[Option<(EffectLayer, u32)>],
    transparent_background_ranges: &[usize],
) -> Result<(Vec<usize>, [u32; 3]), VulkanSmokeRendererError> {
    let mut stack = X87Stack::EMPTY;
    sorted_world_draw_order_with(
        sorted,
        next,
        ranges,
        world_queue,
        keys,
        effects,
        transparent_background_ranges,
        &mut stack,
        |stack, _, key| {
            stack.fld_m80(key);
            (0, [0; 3])
        },
        None,
    )
}

static FIRST_TERRAIN_QUEUE: [std::sync::Once; 3] = [const { std::sync::Once::new() }; 3];

fn trace_first_terrain_queue(
    row: usize,
    layer: u32,
    eye: [u32; 3],
    sources: &[(u32, u32, [u32; 3])],
    keys: &[(u32, u32, Real)],
    entries: &[[u32; 2]],
) {
    FIRST_TERRAIN_QUEUE[row - 5].call_once(|| {
        use std::fmt::Write;
        let mut source = format!(
            "ngi32_coverage terrain_packet_source row={row} layer={layer:08x} eye={:08x},{:08x},{:08x} n={} in=[",
            eye[0], eye[1], eye[2], sources.len()
        );
        for (i, (handle, alpha, position)) in sources.iter().enumerate() {
            if i != 0 {
                source.push_str(", ");
            }
            write!(source, "({handle:08x}, {alpha:08x}, {position:08x?})").unwrap();
        }
        source.push(']');
        eprintln!("{source}");
        let mut line = if row == 5 {
            format!("ngi32_coverage terrain_queue n={} in=[", keys.len())
        } else {
            format!(
                "ngi32_coverage terrain_effect_queue row={row} n={} in=[",
                keys.len()
            )
        };
        for (i, (handle, alpha, real)) in keys.iter().enumerate() {
            if i != 0 {
                line.push_str(", ");
            }
            write!(line, "({handle:08x}, {alpha:08x}, ").unwrap();
            for byte in real {
                write!(line, "{byte:02x}").unwrap();
            }
            line.push(')');
        }
        line.push_str("] out=[");
        for (i, [handle, key]) in entries.iter().enumerate() {
            if i != 0 {
                line.push_str(", ");
            }
            write!(line, "({handle:08x}, {key:08x})").unwrap();
        }
        line.push(']');
        eprintln!("{line}");
    });
}

fn set_and_mark_dirty_if_changed<T: PartialEq>(
    current: &mut T,
    next: T,
    draw_order_dirty: &mut bool,
) {
    if *current == next {
        return;
    }
    *current = next;
    *draw_order_dirty = true;
}

fn mark_draw_order_dirty_on_activity_change(
    world_queue: Option<bool>,
    current_index_count: u32,
    next_index_count: u32,
    draw_order_dirty: &mut bool,
) {
    let active_changed = (current_index_count == 0) != (next_index_count == 0);
    if world_queue.is_some() && active_changed {
        *draw_order_dirty = true;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn world_close_start_matches_original_scan() {
        let (mut dx7, mut ngi) = crate::ffi::dx7_tests::started_textures();
        ngi.init_world_queue_13ec8(&mut dx7).unwrap();
        const STAMPS: usize = (0x158388 - 0x1554a8) / 4;
        for (count, slots, expected) in [
            (0, [0, 0, 0, 0], None),
            (u32::MAX, [0, 0, 0, 0], None),
            (4, [0, 0, 0, 0], None),
            (
                4,
                [0, 1, 0, 2],
                Some("stdCloseGame: Queue has not deleted objects (2)!"),
            ),
            (
                1,
                [1, 0, 0, 0],
                Some("stdCloseGame: Queue has not deleted objects (1)!"),
            ),
        ] {
            ngi.groups_1554a8[super::LIMIT_WORD] = count;
            ngi.groups_1554a8[..4].copy_from_slice(&slots);
            ngi.groups_1554a8[STAMPS..STAMPS + 4].copy_from_slice(&[0, 0x1234, 0, u32::MAX]);
            ngi.world_diagnostic_13d520.fill(0xa5);
            let mut diagnostic = [0xa5; 128];
            if let Some(text) = expected {
                // The summary overwrites the start of the last row's text.
                let last_row = if count == 4 {
                    "stdCloseGame: Queue has not deleted object (ffffffff)!\n"
                } else {
                    "stdCloseGame: Queue has not deleted object (0)!\n"
                };
                diagnostic[..last_row.len()].copy_from_slice(last_row.as_bytes());
                diagnostic[last_row.len()] = 0;
                diagnostic[..text.len()].copy_from_slice(text.as_bytes());
                diagnostic[text.len()] = 0;
            }
            let log = dx7.release_log.len();
            assert_eq!(super::close_world_start_14396(&mut ngi, &mut dx7), Ok(()));
            assert_eq!(dx7.release_log[log..], [[13, 0, 0, 0]]); // ClipCursor(NULL)
            assert_eq!(ngi.world_diagnostic_13d520, diagnostic, "count {count:#x}");
        }
        ngi.groups_1554a8[super::LIMIT_WORD] = 0;
        ngi.groups_1554a8[..4].fill(0);
        ngi.close_world_queue_136b1(&mut dx7);
        ngi.detach_net_4930(&mut dx7);
    }

    #[test]
    fn world_close_start_reports_missing_group_owner_after_cursor_release() {
        let (mut dx7, mut ngi) = crate::ffi::dx7_tests::started_textures();
        let log = dx7.release_log.len();
        assert_eq!(
            super::close_world_start_14396(&mut ngi, &mut dx7),
            Err("World3D.dll RVA 0x1439c: no world group table".into())
        );
        assert_eq!(dx7.release_log[log..], [[13, 0, 0, 0]]);
    }

    #[test]
    fn world_stop_dispatches_borrowed_owner_and_skips_null() {
        let (mut dx7, mut ngi) = crate::ffi::dx7_tests::started_textures();
        ngi.init_world_queue_13ec8(&mut dx7).unwrap();
        let queue = ngi.world_queue_79516c;
        let owner = ngi.heap.word(queue + 0xc, 0x14497);
        let owned = ngi.heap.byte(queue + 0x10, 0x14497);
        assert_ne!(owner, 0);
        assert_ne!(owned, 0);
        let mode = ngi.queue_player.mode_2a470;
        ngi.heap.set_word(owner + 0x3854, 0x1234, 0);

        // A null interface skips Stop even if the queue owns its interface.
        ngi.heap.set_word(queue + 0xc, 0, 0);
        assert_eq!(super::stop_world_net_144a5(&mut ngi, &mut dx7), Ok(()));
        assert_eq!(ngi.heap.word(owner + 0x3854, 0), 0x1234);

        // A borrowed interface is stopped, but remains registered and live.
        ngi.heap.set_word(queue + 0xc, owner, 0);
        ngi.heap.set_byte(queue + 0x10, 0, 0);
        assert_eq!(super::stop_world_net_144a5(&mut ngi, &mut dx7), Ok(()));
        assert_eq!(ngi.heap.word(owner + 0x3854, 0), 0);
        assert_eq!(ngi.heap.word(queue + 0xc, 0), owner);
        assert!(ngi.heap.mapped(owner));
        assert_eq!(ngi.heap.byte(queue + 0x10, 0), 0);
        assert_eq!(ngi.queue_player.mode_2a470, mode);

        ngi.heap.set_byte(queue + 0x10, owned, 0);
        ngi.close_world_queue_136b1(&mut dx7);
        ngi.detach_net_4930(&mut dx7);
    }

    #[test]
    fn world_stop_rejects_unknown_queue_and_net_slots() {
        let (mut dx7, mut ngi) = crate::ffi::dx7_tests::started_textures();
        ngi.init_world_queue_13ec8(&mut dx7).unwrap();
        let queue = ngi.world_queue_79516c;
        let table = ngi.heap.word(queue, 0);
        let owner = ngi.heap.word(queue + 0xc, 0);
        let net_table = ngi.heap.word(owner, 0);
        ngi.heap.set_word(queue, 0, 0);
        assert_eq!(
            super::stop_world_net_144a5(&mut ngi, &mut dx7),
            Err("World3D.dll RVA 0x14497: unknown queue interface".into())
        );
        ngi.heap.set_word(queue, table, 0);
        ngi.heap.set_word(owner, 0, 0);
        assert_eq!(
            super::stop_world_net_144a5(&mut ngi, &mut dx7),
            Err("World3D.dll RVA 0x144a5: unknown Net interface".into())
        );
        ngi.heap.set_word(owner, net_table, 0);
        ngi.close_world_queue_136b1(&mut dx7);
        ngi.detach_net_4930(&mut dx7);
    }

    #[test]
    fn world_stop_preserves_net_error_rvas() {
        let (mut dx7, mut ngi) = crate::ffi::dx7_tests::started_textures();
        ngi.init_world_queue_13ec8(&mut dx7).unwrap();
        let queue = ngi.world_queue_79516c;
        let owner = ngi.heap.word(queue + 0xc, 0);
        for (offset, value, expected) in [
            (0x39ec, 1, "World3D.dll RVA 0x144a5: Net.dll RVA 0x4ec7"),
            (0x3858, 0, "World3D.dll RVA 0x144a5: Net.dll RVA 0x6d58"),
        ] {
            let original = ngi.heap.word(owner + offset, 0);
            ngi.heap.set_word(owner + offset, value, 0);
            assert_eq!(
                super::stop_world_net_144a5(&mut ngi, &mut dx7),
                Err(expected.into())
            );
            ngi.heap.set_word(owner + offset, original, 0);
        }
        ngi.close_world_queue_136b1(&mut dx7);
        ngi.detach_net_4930(&mut dx7);
    }

    #[test]
    fn world_close_mode_matches_original_suffix() {
        // World3D.dll RVA 0x144a8, captured with the 0x13680 call interposed.
        for (input, after, at_close) in [
            (0xffff_ffff, 0xffff_ffff, 0xffff_ffff),
            (0, 0xffff_ffff, 0xffff_ffff),
            (1, 0xffff_ffff, 0xffff_ffff),
            (2, 2, 2),
            (3, 0xffff_ffff, 0xffff_ffff),
            (0x8000_0000, 0xffff_ffff, 0xffff_ffff),
            (0xffff_fffe, 0xffff_ffff, 0xffff_ffff),
        ] {
            let mut mode = input;
            super::reset_world_mode_144b6(&mut mode);
            assert_eq!(mode, after, "input {input:08x}");
            assert_eq!(mode, at_close, "input {input:08x}");
        }
    }

    #[test]
    fn material_binding_tracks_stage_references_and_view_changes() {
        let mut renderer = [0; 267];
        let mut textures = super::descriptor_textures(2);
        let mut offset = None;
        for (material, view, expected) in [
            (1, 0, Some(1)),
            (1, 0, None),
            (1, 256, Some(1)),
            (0, 256, Some(0)),
            (0, 256, None),
            (1, 0, Some(1)),
        ] {
            assert_eq!(
                super::material_descriptor_change(
                    &mut renderer,
                    &mut textures,
                    material,
                    view,
                    &mut offset
                ),
                expected
            );
            for (i, texture) in textures.iter().enumerate() {
                assert_eq!(texture[1], 1 + u32::from(i / 4 == material));
            }
        }
    }

    use super::super::{VulkanDynamicDrawRange, VulkanStaticDrawRange, VulkanStaticMesh};
    use super::{
        apply_geometry_range_updates, apply_world_transparency, blt_copy_region,
        deduplicate_texture_sources, draw_material_alphas, geometry_upload_range,
        mark_draw_order_dirty_on_activity_change, pipeline_variants, set_and_mark_dirty_if_changed,
        sorted_world_draw_order, take_runtime_children_with_validation_snapshot,
        take_runtime_owners_in_dependency_order, validate_geometry_upload,
        world_material_pipeline_states, Real, RollbackOnDrop, SortedPackets,
    };
    use fparkan_render::{
        LegacyBlendMode, LegacyCullMode, LegacyDepthBias, LegacyDepthMode, LegacyPipelineState,
    };
    use std::cell::RefCell;
    use std::rc::Rc;

    fn sort_key(distance: f32) -> Option<(Real, u32)> {
        Some((fparkan_x87::fld32(distance), 1.0f32.to_bits()))
    }

    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    enum TeardownStep {
        Snapshot,
        Instance,
        Validation,
        Surface,
        Device,
        Swapchain,
    }

    struct DropTracker {
        step: TeardownStep,
        log: Rc<RefCell<Vec<TeardownStep>>>,
    }

    impl Drop for DropTracker {
        fn drop(&mut self) {
            self.log.borrow_mut().push(self.step);
        }
    }

    fn tracker(step: TeardownStep, log: &Rc<RefCell<Vec<TeardownStep>>>) -> DropTracker {
        DropTracker {
            step,
            log: Rc::clone(log),
        }
    }

    fn record_teardown_steps(present_steps: &[TeardownStep]) -> Vec<TeardownStep> {
        let log = Rc::new(RefCell::new(Vec::new()));
        let mut instance = present_steps
            .contains(&TeardownStep::Instance)
            .then(|| tracker(TeardownStep::Instance, &log));
        let mut validation = present_steps
            .contains(&TeardownStep::Validation)
            .then(|| tracker(TeardownStep::Validation, &log));
        let mut surface = present_steps
            .contains(&TeardownStep::Surface)
            .then(|| tracker(TeardownStep::Surface, &log));
        let mut device = present_steps
            .contains(&TeardownStep::Device)
            .then(|| tracker(TeardownStep::Device, &log));
        let mut swapchain = present_steps
            .contains(&TeardownStep::Swapchain)
            .then(|| tracker(TeardownStep::Swapchain, &log));

        take_runtime_owners_in_dependency_order(
            &mut instance,
            &mut validation,
            &mut surface,
            &mut device,
            &mut swapchain,
        );
        Rc::into_inner(log)
            .expect("all drop trackers released")
            .into_inner()
    }

    #[test]
    fn runtime_owners_drop_in_explicit_dependency_order() {
        assert_eq!(
            record_teardown_steps(&[
                TeardownStep::Instance,
                TeardownStep::Validation,
                TeardownStep::Surface,
                TeardownStep::Device,
                TeardownStep::Swapchain,
            ]),
            vec![
                TeardownStep::Swapchain,
                TeardownStep::Device,
                TeardownStep::Surface,
                TeardownStep::Validation,
                TeardownStep::Instance,
            ]
        );
    }

    #[test]
    fn back_buffer_blt_copies_one_to_one_and_clips_to_both_surfaces() {
        let copy = |src, dst, src_extent, dst_extent| {
            blt_copy_region(src, dst, src_extent, dst_extent)
                .expect("equal-size Blt")
                .map(|region| {
                    (
                        [region.src_offset.x, region.src_offset.y],
                        [region.dst_offset.x, region.dst_offset.y],
                        [region.extent.width, region.extent.height],
                    )
                })
        };
        let full = [0, 0, 800, 600];
        assert_eq!(
            copy(full, full, (800, 600), (800, 600)),
            Some(([0, 0], [0, 0], [800, 600]))
        );
        assert_eq!(
            copy(full, full, (800, 600), (640, 480)),
            Some(([0, 0], [0, 0], [640, 480]))
        );
        assert_eq!(
            copy([0, 0, 100, 50], [-10, -20, 90, 30], (800, 600), (800, 600)),
            Some(([10, 20], [0, 0], [90, 30]))
        );
        assert_eq!(
            copy([0, 0, 100, 50], [800, 0, 900, 50], (800, 600), (800, 600)),
            None
        );
        assert!(blt_copy_region(full, [0, 0, 400, 300], (800, 600), (800, 600)).is_err());
        assert!(
            blt_copy_region([0, 0, 900, 600], [0, 0, 900, 600], (800, 600), (900, 600)).is_err()
        );
    }

    #[test]
    fn geometry_updates_preserve_other_range_runtime_state() {
        let base_state = LegacyPipelineState {
            blend: LegacyBlendMode::SourceAlpha,
            depth: LegacyDepthMode::TestReadOnly,
            ..LegacyPipelineState::default()
        };
        let mut ranges = vec![
            VulkanStaticDrawRange {
                owner_scope: 0,
                first_index: 0,
                index_count: 3,
                material_index: 7,
                lightmap_index: 4,
                batch_flags: 0x108,
                pipeline_state: base_state,
                terrain_surface: false,
                terrain_base_only: false,
                terrain_reflection: false,
                alpha_test_reference: 17,
            },
            VulkanStaticDrawRange {
                owner_scope: 0,
                first_index: 3,
                index_count: 3,
                material_index: 9,
                lightmap_index: u8::MAX,
                batch_flags: 0,
                pipeline_state: LegacyPipelineState::default(),
                terrain_surface: false,
                terrain_base_only: false,
                terrain_reflection: false,
                alpha_test_reference: 0,
            },
        ];
        let original = ranges[0];
        let mut capacities = vec![3, 3];
        let mut draw_order_dirty = false;
        apply_geometry_range_updates(
            &mut ranges,
            &mut capacities,
            &[None, None],
            &[VulkanDynamicDrawRange {
                range_index: 1,
                first_index: 3,
                index_count: 9,
            }],
            &mut draw_order_dirty,
        );
        assert_eq!(ranges[0], original);
        assert_eq!(capacities, vec![3, 9]);
        assert_eq!(ranges[1].first_index, 3);
        assert_eq!(ranges[1].index_count, 9);

        apply_geometry_range_updates(
            &mut ranges,
            &mut capacities,
            &[None, None],
            &[VulkanDynamicDrawRange {
                range_index: 1,
                first_index: 3,
                index_count: 3,
            }],
            &mut draw_order_dirty,
        );
        assert_eq!(ranges[0], original);
        assert_eq!(capacities, vec![3, 3]);
        assert_eq!(ranges[1].index_count, 3);
    }

    #[test]
    fn pipeline_variants_keep_authored_alpha_and_prepare_both_depth_policies() {
        let original = LegacyPipelineState {
            alpha_test: true,
            depth: LegacyDepthMode::TestWrite,
            cull: LegacyCullMode::FrontFace,
            depth_bias: LegacyDepthBias::ProjectedDecal,
            ..LegacyPipelineState::default()
        };
        let states = pipeline_variants(original);
        let keys: std::collections::BTreeSet<_> = states
            .iter()
            .map(|state| fparkan_render::PipelineKey::from(*state))
            .collect();
        assert_eq!(keys.len(), 18);
        assert_eq!(
            states[..12]
                .iter()
                .map(|state| fparkan_render::PipelineKey::from(*state))
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            12
        );
        assert_eq!(states[0], original);
        assert_eq!(states[1], apply_world_transparency(original, true));
        for state in states {
            assert_eq!(state.cull, original.cull);
            assert_eq!(state.depth_bias, original.depth_bias);
        }
        let disabled = pipeline_variants(LegacyPipelineState {
            depth: LegacyDepthMode::Disabled,
            ..original
        });
        assert!(disabled
            .iter()
            .all(|state| state.depth == LegacyDepthMode::Disabled));
    }

    #[test]
    fn texture_deduplication_compares_pixels_extents_and_authored_mips() {
        use super::super::{VulkanStaticTexture, VulkanStaticTextureMip};
        let base = VulkanStaticTexture {
            width: 2,
            height: 2,
            rgba8: vec![255; 16],
            mip_levels: Vec::new(),
        };
        let copy = base.clone();
        let authored = VulkanStaticTexture {
            mip_levels: vec![
                VulkanStaticTextureMip {
                    width: 2,
                    height: 2,
                    rgba8: base.rgba8.clone(),
                },
                VulkanStaticTextureMip {
                    width: 1,
                    height: 1,
                    rgba8: vec![255; 4],
                },
            ],
            ..base.clone()
        };
        let mut different_mip = authored.clone();
        different_mip.mip_levels[1].rgba8[0] = 0;
        let different_extent = VulkanStaticTexture {
            width: 1,
            height: 4,
            ..base.clone()
        };
        let sources = [
            &base,
            &copy,
            &authored,
            &different_mip,
            &different_extent,
            &copy,
        ];
        for source in sources {
            source.validate().expect("valid texture");
        }
        let (unique, slots) = deduplicate_texture_sources(&sources);
        assert_eq!(unique.len(), 4);
        assert_eq!(slots, [0, 0, 1, 2, 3, 0]);
    }

    #[test]
    fn geometry_upload_preserves_prefix_until_allocation_grows() {
        assert_eq!(geometry_upload_range(12, 8, 16), Ok(8..12));
        assert_eq!(geometry_upload_range(8, 8, 16), Ok(8..8));
        assert_eq!(geometry_upload_range(20, 8, 16), Ok(0..20));
        assert!(geometry_upload_range(8, 9, 16).is_err());
        assert!(geometry_upload_range(20, 17, 16).is_err());
    }

    #[test]
    fn geometry_update_can_disable_empty_shadow_range_without_zero_sized_upload() {
        let mesh = VulkanStaticMesh::smoke_triangle();
        let geometry = [VulkanDynamicDrawRange {
            range_index: 0,
            first_index: 3,
            index_count: 0,
        }];
        assert_eq!(
            validate_geometry_upload(
                &mesh.vertices,
                &mesh.indices,
                &mesh.draw_ranges,
                &geometry,
                3,
                3,
            ),
            Ok(())
        );
    }

    #[test]
    fn geometry_updates_dirty_world_order_on_activation_and_deactivation() {
        let mut ranges = [VulkanStaticDrawRange {
            owner_scope: 0,
            first_index: 0,
            index_count: 0,
            material_index: 0,
            lightmap_index: u8::MAX,
            batch_flags: 0,
            pipeline_state: LegacyPipelineState::default(),
            terrain_surface: false,
            terrain_base_only: false,
            terrain_reflection: false,
            alpha_test_reference: 0,
        }];
        let mut capacities = [6];
        let world_queues = [Some(true)];
        let mut draw_order_dirty = false;

        apply_geometry_range_updates(
            &mut ranges,
            &mut capacities,
            &world_queues,
            &[VulkanDynamicDrawRange {
                range_index: 0,
                first_index: 0,
                index_count: 3,
            }],
            &mut draw_order_dirty,
        );
        assert!(
            draw_order_dirty,
            "activating the queued range changes order"
        );

        draw_order_dirty = false;
        apply_geometry_range_updates(
            &mut ranges,
            &mut capacities,
            &world_queues,
            &[VulkanDynamicDrawRange {
                range_index: 0,
                first_index: 0,
                index_count: 6,
            }],
            &mut draw_order_dirty,
        );
        assert!(
            !draw_order_dirty,
            "changing an active count does not change order"
        );

        apply_geometry_range_updates(
            &mut ranges,
            &mut capacities,
            &world_queues,
            &[VulkanDynamicDrawRange {
                range_index: 0,
                first_index: 0,
                index_count: 0,
            }],
            &mut draw_order_dirty,
        );
        assert!(
            draw_order_dirty,
            "deactivating the queued range changes order"
        );
    }

    #[test]
    fn runtime_owners_drop_remaining_children_after_partial_init_failures() {
        let cases = [
            (vec![TeardownStep::Instance], vec![TeardownStep::Instance]),
            (
                vec![TeardownStep::Instance, TeardownStep::Validation],
                vec![TeardownStep::Validation, TeardownStep::Instance],
            ),
            (
                vec![
                    TeardownStep::Instance,
                    TeardownStep::Validation,
                    TeardownStep::Surface,
                ],
                vec![
                    TeardownStep::Surface,
                    TeardownStep::Validation,
                    TeardownStep::Instance,
                ],
            ),
            (
                vec![
                    TeardownStep::Instance,
                    TeardownStep::Validation,
                    TeardownStep::Surface,
                    TeardownStep::Device,
                ],
                vec![
                    TeardownStep::Device,
                    TeardownStep::Surface,
                    TeardownStep::Validation,
                    TeardownStep::Instance,
                ],
            ),
            (
                vec![
                    TeardownStep::Instance,
                    TeardownStep::Surface,
                    TeardownStep::Device,
                    TeardownStep::Swapchain,
                ],
                vec![
                    TeardownStep::Swapchain,
                    TeardownStep::Device,
                    TeardownStep::Surface,
                    TeardownStep::Instance,
                ],
            ),
        ];

        for (present_steps, expected) in cases {
            assert_eq!(record_teardown_steps(&present_steps), expected);
        }
    }

    #[test]
    fn final_validation_snapshot_is_captured_after_surface_device_swapchain_drop() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let mut instance = Some(tracker(TeardownStep::Instance, &log));
        let mut validation = Some(tracker(TeardownStep::Validation, &log));
        let mut surface = Some(tracker(TeardownStep::Surface, &log));
        let mut device = Some(tracker(TeardownStep::Device, &log));
        let mut swapchain = Some(tracker(TeardownStep::Swapchain, &log));

        let snapshot = take_runtime_children_with_validation_snapshot(
            &mut surface,
            &mut device,
            &mut swapchain,
            validation.as_ref(),
            |_| {
                log.borrow_mut().push(TeardownStep::Snapshot);
                TeardownStep::Validation
            },
        );
        validation.take();
        instance.take();

        assert_eq!(snapshot, Some(TeardownStep::Validation));
        assert_eq!(
            Rc::into_inner(log)
                .expect("all drop trackers released")
                .into_inner(),
            vec![
                TeardownStep::Swapchain,
                TeardownStep::Device,
                TeardownStep::Surface,
                TeardownStep::Snapshot,
                TeardownStep::Validation,
                TeardownStep::Instance,
            ]
        );
    }

    #[test]
    fn rollback_guard_runs_cleanup_when_later_step_fails() {
        let log = Rc::new(RefCell::new(Vec::new()));
        {
            let _guard = RollbackOnDrop::new(tracker(TeardownStep::Swapchain, &log), |tracker| {
                drop(tracker)
            });
        }

        assert_eq!(log.borrow().as_slice(), &[TeardownStep::Swapchain]);
    }

    #[test]
    fn rollback_guard_skips_cleanup_after_commit() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let tracker = RollbackOnDrop::new(tracker(TeardownStep::Swapchain, &log), |tracker| {
            drop(tracker)
        })
        .commit();
        assert!(log.borrow().is_empty());

        drop(tracker);

        assert_eq!(log.borrow().as_slice(), &[TeardownStep::Swapchain]);
    }

    #[test]
    fn native_transparent_order_is_descending_and_keeps_fixed_pass_slots() {
        let ranges = (0..5)
            .map(|_| super::super::VulkanStaticDrawRange {
                owner_scope: 0,
                first_index: 0,
                index_count: 3,
                material_index: 0,
                lightmap_index: u8::MAX,
                batch_flags: 0,
                pipeline_state: fparkan_render::LegacyPipelineState::default(),
                terrain_surface: false,
                terrain_base_only: false,
                terrain_reflection: false,
                alpha_test_reference: 0,
            })
            .collect::<Vec<_>>();
        let order = sorted_world_draw_order(
            &mut std::array::from_fn(|_| SortedPackets::new_1f8b0()),
            (0..5).collect(),
            &ranges,
            &[None, Some(true), None, Some(true), Some(false)],
            &[None, sort_key(2.0), None, sort_key(9.0), sort_key(-3.0)],
            &[],
            &[],
        )
        .unwrap()
        .0;
        assert_eq!(order, vec![0, 4, 2, 3, 1]);

        let order = sorted_world_draw_order(
            &mut std::array::from_fn(|_| SortedPackets::new_1f8b0()),
            (0..5).collect(),
            &ranges,
            &[Some(true), Some(false), None, None, None],
            &[sort_key(2.0), None, None, None, None],
            &[],
            &[2, 3],
        )
        .unwrap()
        .0;
        // Depth-writing world, sky, disk, transparent world, flare.
        assert_eq!(order, vec![1, 2, 3, 0, 4]);
    }

    #[test]
    fn inactive_world_range_is_not_reused_as_a_sort_slot() {
        let ranges = vec![
            super::super::VulkanStaticDrawRange {
                owner_scope: 0,
                first_index: 0,
                index_count: 3,
                material_index: 0,
                lightmap_index: u8::MAX,
                batch_flags: 0,
                pipeline_state: fparkan_render::LegacyPipelineState::default(),
                terrain_surface: false,
                terrain_base_only: false,
                terrain_reflection: false,
                alpha_test_reference: 0,
            },
            super::super::VulkanStaticDrawRange {
                owner_scope: 0,
                first_index: 3,
                index_count: 0,
                material_index: 0,
                lightmap_index: u8::MAX,
                batch_flags: 0,
                pipeline_state: fparkan_render::LegacyPipelineState::default(),
                terrain_surface: false,
                terrain_base_only: false,
                terrain_reflection: false,
                alpha_test_reference: 0,
            },
            super::super::VulkanStaticDrawRange {
                owner_scope: 0,
                first_index: 3,
                index_count: 3,
                material_index: 0,
                lightmap_index: u8::MAX,
                batch_flags: 0,
                pipeline_state: fparkan_render::LegacyPipelineState::default(),
                terrain_surface: false,
                terrain_base_only: false,
                terrain_reflection: false,
                alpha_test_reference: 0,
            },
        ];
        let order = sorted_world_draw_order(
            &mut std::array::from_fn(|_| SortedPackets::new_1f8b0()),
            (0..3).collect(),
            &ranges,
            &[None, Some(true), Some(true)],
            &[None, sort_key(100.0), sort_key(1.0)],
            &[],
            &[],
        )
        .unwrap()
        .0;
        assert_eq!(order, vec![0, 1, 2]);
    }

    #[test]
    fn native_equal_key_insertion_uses_inclusive_midpoint() {
        let ranges = (0..4)
            .map(|index| super::super::VulkanStaticDrawRange {
                owner_scope: 0,
                first_index: index * 3,
                index_count: 3,
                material_index: 0,
                lightmap_index: u8::MAX,
                batch_flags: 0,
                pipeline_state: fparkan_render::LegacyPipelineState::default(),
                terrain_surface: false,
                terrain_base_only: false,
                terrain_reflection: false,
                alpha_test_reference: 0,
            })
            .collect::<Vec<_>>();
        let order = sorted_world_draw_order(
            &mut std::array::from_fn(|_| SortedPackets::new_1f8b0()),
            (0..4).collect(),
            &ranges,
            &[Some(true); 4],
            &[sort_key(1.0); 4],
            &[],
            &[],
        )
        .unwrap()
        .0;
        assert_eq!(order, vec![2, 3, 1, 0]);
    }

    #[test]
    fn native_queue_preserves_midpoint_and_extended_key_order() {
        let ranges = vec![
            VulkanStaticDrawRange {
                owner_scope: 0,
                first_index: 0,
                index_count: 3,
                material_index: 0,
                lightmap_index: u8::MAX,
                batch_flags: 0,
                pipeline_state: LegacyPipelineState::default(),
                terrain_surface: false,
                terrain_base_only: false,
                terrain_reflection: false,
                alpha_test_reference: 0,
            };
            6
        ];
        let mut queue: [SortedPackets; 3] = std::array::from_fn(|_| SortedPackets::new_1f8b0());
        // s7j-queue.txt P65..70, packet IDs rebased from 65 to zero.
        let keys = [3.0, 3.0, 2.0, 2.0, 2.0, 3.0].map(sort_key);
        let order = sorted_world_draw_order(
            &mut queue,
            (0..6).collect(),
            &ranges,
            &[Some(true); 6],
            &keys,
            &[],
            &[],
        )
        .unwrap()
        .0;
        assert_eq!(order, [5, 1, 0, 4, 3, 2]);
        assert_eq!(queue.each_ref().map(SortedPackets::count_1e470), [0; 3]);

        // P47..48. Both stored keys round to 1.0, but the second is smaller in ST(0).
        let keys = [
            sort_key(1.0),
            Some((fparkan_x87::fld64(1.0 - 1e-9), 1.0f32.to_bits())),
        ];
        let order = sorted_world_draw_order(
            &mut queue,
            (0..2).collect(),
            &ranges[..2],
            &[Some(true); 2],
            &keys,
            &[],
            &[],
        )
        .unwrap()
        .0;
        assert_eq!(order, [0, 1]);
        assert_eq!(queue.each_ref().map(SortedPackets::count_1e470), [0; 3]);

        let order = sorted_world_draw_order(
            &mut queue,
            vec![3, 1, 2, 0],
            &ranges[..4],
            &[Some(true); 4],
            &[sort_key(1.0); 4],
            &[],
            &[],
        )
        .unwrap()
        .0;
        assert_eq!(order, [2, 0, 1, 3]);
        assert_eq!(queue.each_ref().map(SortedPackets::count_1e470), [0; 3]);
    }

    #[test]
    fn native_queue_rejects_alpha_without_reusing_slots_and_clears_on_error() {
        let mut ranges = vec![
            VulkanStaticDrawRange {
                owner_scope: 0,
                first_index: 0,
                index_count: 3,
                material_index: 0,
                lightmap_index: u8::MAX,
                batch_flags: 0,
                pipeline_state: LegacyPipelineState::default(),
                terrain_surface: false,
                terrain_base_only: false,
                terrain_reflection: false,
                alpha_test_reference: 0,
            };
            7
        ];
        ranges[6].index_count = 0;
        let mut sorted: [SortedPackets; 3] = std::array::from_fn(|_| SortedPackets::new_1f8b0());
        let queue = [
            None,
            Some(true),
            Some(false),
            None,
            Some(true),
            Some(true),
            Some(true),
        ];
        let mut keys = [
            None,
            Some((fparkan_x87::fld32(2.0), 0)),
            None,
            None,
            Some((fparkan_x87::fld32(8.0), 0x7fc00000)),
            sort_key(4.0),
            None,
        ];
        for (backgrounds, expected) in [
            ([].as_slice(), &[0, 2, 5, 3, 6][..]),
            (&[3][..], &[0, 2, 3, 5, 6][..]),
        ] {
            let order = sorted_world_draw_order(
                &mut sorted,
                (0..7).collect(),
                &ranges,
                &queue,
                &keys,
                &[],
                backgrounds,
            )
            .unwrap()
            .0;
            assert_eq!(order, expected);
            assert_eq!(sorted.each_ref().map(SortedPackets::count_1e470), [0; 3]);
            assert!(sorted.iter().all(|queue| queue.entries().is_empty()));
        }

        ranges[6].index_count = 3;
        let error = sorted_world_draw_order(
            &mut sorted,
            (0..7).collect(),
            &ranges,
            &queue,
            &keys,
            &[],
            &[],
        )
        .unwrap_err();
        assert!(matches!(
            error,
            super::super::VulkanSmokeRendererError::InvalidStaticMesh {
                context: "Terrain.dll RVA 0x25b40: missing active packet key"
            }
        ));
        assert_eq!(sorted.each_ref().map(SortedPackets::count_1e470), [0; 3]);
        assert!(sorted.iter().all(|queue| queue.entries().is_empty()));

        keys[1] = sort_key(2.0);
        keys[6] = sort_key(9.0);
        let order = sorted_world_draw_order(
            &mut sorted,
            (0..7).collect(),
            &ranges,
            &queue,
            &keys,
            &[],
            &[],
        )
        .unwrap()
        .0;
        assert_eq!(order, [0, 2, 6, 3, 5, 1]);
        assert_eq!(sorted.each_ref().map(SortedPackets::count_1e470), [0; 3]);
    }

    #[test]
    fn sorted_effect_layers_dispatch_and_clear_independently() {
        let mut ranges = vec![
            VulkanStaticDrawRange {
                owner_scope: 0,
                first_index: 0,
                index_count: 3,
                material_index: 0,
                lightmap_index: u8::MAX,
                batch_flags: 0,
                pipeline_state: LegacyPipelineState::default(),
                terrain_surface: false,
                terrain_base_only: false,
                terrain_reflection: false,
                alpha_test_reference: 0,
            };
            9
        ];
        let fx = |row, vertices| {
            Some((
                super::EffectLayer {
                    table: 1,
                    row,
                    test_off: 0,
                },
                vertices,
            ))
        };
        let mut queues = std::array::from_fn(|_| SortedPackets::new_1f8b0());
        let world = [
            Some(false),
            Some(true),
            Some(true),
            Some(true),
            Some(true),
            Some(true),
            Some(true),
            None,
            None,
        ];
        let original_keys = [
            None,
            sort_key(3.0),
            sort_key(10.0),
            sort_key(8.0),
            sort_key(7.0),
            sort_key(1.0),
            sort_key(2.0),
            None,
            None,
        ];
        let original_effects = [
            None,
            None,
            fx(6, 3),
            fx(7, 3),
            None,
            fx(6, 3),
            fx(7, 3),
            None,
            None,
        ];
        let clean = |queues: &[SortedPackets; 3]| {
            assert!(queues
                .iter()
                .all(|queue| queue.count_1e470() == 0 && queue.entries().is_empty()));
        };
        for (background, expected) in [
            ([7].as_slice(), &[0, 7, 4, 1, 2, 5, 3, 6, 8][..]),
            ([].as_slice(), &[0, 4, 1, 2, 5, 3, 6, 7, 8][..]),
        ] {
            let (order, counts) = sorted_world_draw_order(
                &mut queues,
                (0..9).collect(),
                &ranges,
                &world,
                &original_keys,
                &original_effects,
                background,
            )
            .unwrap();
            assert_eq!(order, expected);
            assert_eq!(counts, [2, 2, 2]);
            clean(&queues);
        }
        // Static/captured cameras keep the viewer's original single sorted queue.
        let (order, counts) = sorted_world_draw_order(
            &mut queues,
            (0..9).collect(),
            &ranges,
            &world,
            &original_keys,
            &[],
            &[7],
        )
        .unwrap();
        assert_eq!(order, [0, 7, 2, 3, 4, 1, 6, 5, 8]);
        assert_eq!(counts, [6, 0, 0]);
        clean(&queues);
        let (order, counts) = sorted_world_draw_order(
            &mut queues,
            (0..9).collect(),
            &ranges,
            &world,
            &original_keys,
            &original_effects,
            &[7],
        )
        .unwrap();
        assert_eq!(order, [0, 7, 4, 1, 2, 5, 3, 6, 8]);
        assert_eq!(counts, [2, 2, 2]);
        clean(&queues);
        let mut effects = original_effects;
        let mut keys = original_keys;
        effects[2] = fx(7, 3);
        keys[2] = sort_key(8.0);
        for _ in 0..2 {
            let (order, counts) = sorted_world_draw_order(
                &mut queues,
                vec![0, 6, 5, 4, 3, 2, 1, 7, 8],
                &ranges,
                &world,
                &keys,
                &effects,
                &[7],
            )
            .unwrap();
            assert_eq!(order, [0, 7, 4, 1, 5, 2, 3, 6, 8]);
            assert_eq!(counts, [2, 1, 3]);
            clean(&queues);
        }

        // No vertex means no distance callback or key lookup, even with indices.
        effects[5] = fx(6, 0);
        keys[5] = None;
        keys[2] = Some((fparkan_x87::fld32(8.0), 0));
        keys[6] = Some((fparkan_x87::fld32(2.0), 0x7fc00000));
        ranges[3].index_count = 0;
        let (order, counts) = sorted_world_draw_order(
            &mut queues,
            (0..9).collect(),
            &ranges,
            &world,
            &keys,
            &effects,
            &[],
        )
        .unwrap();
        assert_eq!(order, [0, 4, 1, 3, 7, 8]);
        assert_eq!(counts, [2, 0, 0]);
        clean(&queues);

        ranges[3].index_count = 3;
        let mut missing_key = original_keys;
        missing_key[6] = None;
        assert!(sorted_world_draw_order(
            &mut queues,
            (0..9).collect(),
            &ranges,
            &world,
            &missing_key,
            &original_effects,
            &[]
        )
        .is_err());
        clean(&queues);
        assert!(sorted_world_draw_order(
            &mut queues,
            (0..9).collect(),
            &ranges,
            &world,
            &original_keys,
            &original_effects,
            &[99]
        )
        .is_err());
        clean(&queues);
        let mut conflicting = original_effects;
        conflicting[0] = fx(6, 3);
        assert!(sorted_world_draw_order(
            &mut queues,
            (0..9).collect(),
            &ranges,
            &world,
            &original_keys,
            &conflicting,
            &[]
        )
        .is_err());
        clean(&queues);
        let (order, counts) = sorted_world_draw_order(
            &mut queues,
            (0..9).collect(),
            &ranges,
            &world,
            &original_keys,
            &original_effects,
            &[7],
        )
        .unwrap();
        assert_eq!(order, [0, 7, 4, 1, 2, 5, 3, 6, 8]);
        assert_eq!(counts, [2, 2, 2]);
        clean(&queues);
    }

    #[test]
    fn sorted_effect_layer_metadata_depth_and_view_slots() {
        let mut layer = super::EffectLayer {
            table: 1,
            row: 6,
            test_off: 0x100,
        };
        let initial = Some((layer, 3));
        let mut metadata = None;
        let mut dirty = false;
        set_and_mark_dirty_if_changed(&mut metadata, initial, &mut dirty);
        assert!(dirty);
        dirty = false;
        set_and_mark_dirty_if_changed(&mut metadata, initial, &mut dirty);
        assert!(!dirty);
        set_and_mark_dirty_if_changed(&mut metadata, Some((layer, 4)), &mut dirty);
        assert!(dirty);
        dirty = false;
        layer.select_28280(2);
        set_and_mark_dirty_if_changed(&mut metadata, Some((layer, 4)), &mut dirty);
        assert!(dirty);
        assert_eq!(layer.row, 7);
        assert_eq!(layer.test_off, 0x100);

        let words = [0, 0, 800, 600, 0x3dcccccd, 0x3f7d70a4];
        let sorted = [None, Some(words), Some(words)];
        let material = LegacyPipelineState {
            depth: LegacyDepthMode::TestReadOnly,
            blend: LegacyBlendMode::Additive,
            cull: LegacyCullMode::FrontFace,
            ..Default::default()
        };
        for (selector, row, slot, depth) in [
            (0, 6, 0, LegacyDepthMode::TestReadOnly),
            (1, 7, 6, LegacyDepthMode::Disabled),
            (2, 7, 6, LegacyDepthMode::TestReadOnly),
        ] {
            assert_eq!(layer.select_28280(selector), row);
            let (selected, viewport) = super::terrain_effect_draw_view(layer, sorted).unwrap();
            assert_eq!(selected, slot);
            assert_eq!(
                [viewport.x, viewport.y, viewport.width, viewport.height],
                [0.5, 0.5, 800.0, 600.0]
            );
            assert_eq!(
                [viewport.min_depth.to_bits(), viewport.max_depth.to_bits()],
                words[4..]
            );
            assert_eq!(
                super::terrain_effect_pipeline_state(material, layer),
                LegacyPipelineState { depth, ..material }
            );
            assert!(super::terrain_effect_draw_view(layer, [None; 3]).is_err());
        }
        layer.row = 6;
        layer.test_off = 1;
        assert_eq!(
            super::terrain_effect_pipeline_state(material, layer).depth,
            LegacyDepthMode::Disabled
        );
        let disabled = LegacyPipelineState {
            depth: LegacyDepthMode::Disabled,
            ..material
        };
        layer.test_off = 0;
        assert_eq!(
            super::terrain_effect_pipeline_state(disabled, layer),
            disabled
        );

        let stride = 256;
        assert_eq!(super::super::EFFECT_VIEW_SLOT, 6);
        assert_eq!(super::super::FRAME_VIEWS_PER_SLOT, 7);
        assert_eq!(super::super::VULKAN_FRAME_SLOT_COUNT, 2);
        for (frame, expected) in [(0, 1536), (1, 3328)] {
            let offset = stride
                * (frame * super::super::FRAME_VIEWS_PER_SLOT + super::super::EFFECT_VIEW_SLOT);
            assert_eq!(offset, expected);
            assert!(
                offset + stride
                    <= stride
                        * super::super::FRAME_VIEWS_PER_SLOT
                        * super::super::VULKAN_FRAME_SLOT_COUNT
            );
        }
    }

    #[test]
    fn unchanged_sort_keys_and_transparency_do_not_dirty_draw_order() {
        let mut sort_key = None;
        let mut draw_order_dirty = false;

        let initial_key = Some((fparkan_x87::fld32(3.0), 1.0f32.to_bits()));
        set_and_mark_dirty_if_changed(&mut sort_key, initial_key, &mut draw_order_dirty);
        assert_eq!(sort_key, initial_key);
        assert!(draw_order_dirty);

        draw_order_dirty = false;
        set_and_mark_dirty_if_changed(&mut sort_key, initial_key, &mut draw_order_dirty);
        assert_eq!(sort_key, initial_key);
        assert!(!draw_order_dirty);

        let next_key = Some((fparkan_x87::fld32(4.0), 1.0f32.to_bits()));
        set_and_mark_dirty_if_changed(&mut sort_key, next_key, &mut draw_order_dirty);
        assert_eq!(sort_key, next_key);
        assert!(draw_order_dirty);

        let positive = Some((fparkan_x87::fld32(0.0), 0));
        let negative_alpha = Some((fparkan_x87::fld32(0.0), 0x80000000));
        let negative_distance = Some((fparkan_x87::fld32(-0.0), 0x80000000));
        let nan = Some((fparkan_x87::fld32(f32::NAN), 0x80000000));
        for key in [positive, negative_alpha, negative_distance, nan] {
            draw_order_dirty = false;
            set_and_mark_dirty_if_changed(&mut sort_key, key, &mut draw_order_dirty);
            assert!(draw_order_dirty);
            draw_order_dirty = false;
            set_and_mark_dirty_if_changed(&mut sort_key, key, &mut draw_order_dirty);
            assert!(!draw_order_dirty);
        }

        let mut transparent = None;
        draw_order_dirty = false;
        set_and_mark_dirty_if_changed(&mut transparent, Some(true), &mut draw_order_dirty);
        assert_eq!(transparent, Some(true));
        assert!(draw_order_dirty);

        draw_order_dirty = false;
        set_and_mark_dirty_if_changed(&mut transparent, Some(true), &mut draw_order_dirty);
        assert_eq!(transparent, Some(true));
        assert!(!draw_order_dirty);

        set_and_mark_dirty_if_changed(&mut transparent, Some(false), &mut draw_order_dirty);
        assert_eq!(transparent, Some(false));
        assert!(draw_order_dirty);
    }

    #[test]
    fn world_draw_order_dirties_on_activation_and_deactivation() {
        let mut draw_order_dirty = false;

        mark_draw_order_dirty_on_activity_change(None, 0, 6, &mut draw_order_dirty);
        assert!(
            !draw_order_dirty,
            "fixed pass slots keep their original order"
        );

        mark_draw_order_dirty_on_activity_change(Some(true), 0, 6, &mut draw_order_dirty);
        assert!(
            draw_order_dirty,
            "activating a queued range changes its order"
        );

        draw_order_dirty = false;
        mark_draw_order_dirty_on_activity_change(Some(false), 6, 12, &mut draw_order_dirty);
        assert!(
            !draw_order_dirty,
            "changing an active count does not change order"
        );

        mark_draw_order_dirty_on_activity_change(Some(true), 6, 0, &mut draw_order_dirty);
        assert!(
            draw_order_dirty,
            "deactivating a queued range changes its order"
        );
    }

    #[test]
    fn near_transparency_preserves_packet_z_and_material_category() {
        for (row, depth) in [
            (Some(9), LegacyDepthMode::TestWrite),
            (Some(10), LegacyDepthMode::Disabled),
            (Some(0), LegacyDepthMode::TestReadOnly),
            (None, LegacyDepthMode::TestReadOnly),
        ] {
            let base = LegacyPipelineState {
                depth: if row == Some(10) {
                    LegacyDepthMode::Disabled
                } else {
                    LegacyDepthMode::TestWrite
                },
                ..LegacyPipelineState::default()
            };
            let transparent = super::near_world_transparency(true, row);
            assert_eq!(
                super::apply_world_transparency(base, transparent).depth,
                depth
            );
            for category in 0..=4 {
                let (_, state) =
                    super::world_material_pipeline_states(base, category, Some(transparent))
                        .unwrap();
                assert_eq!(state.depth, depth);
                assert!(super::pipeline_variants(base).contains(&state));
            }
        }
    }

    #[test]
    fn terrain_sky_draw_routes_and_fallback_depth() {
        let world = [0, 0, 800, 600, 0x3dcccccd, 0x3f7d70a4];
        let sky = [0, 0, 800, 600, 0x3f7fbe77, 0x3f800000];
        let extent = (800, 600);
        // World, transformed screen, nebula, dome, clouds, TL disk.
        for (mode, screen, expected_mode, expected_slot, expected_depth) in [
            (0, false, 0, 0, [0x3dcccccd, 0x3f7d70a4]),
            (5, true, 13, 0, [0, 0x3f800000]),
            (
                6,
                false,
                4102,
                super::super::SKY_VIEW_SLOT,
                [0x3f7fbe77, 0x3f800000],
            ),
            (
                5,
                false,
                4101,
                super::super::SKY_VIEW_SLOT,
                [0x3f7fbe77, 0x3f800000],
            ),
            (
                4,
                false,
                4100,
                super::super::SKY_VIEW_SLOT,
                [0x3f7fbe77, 0x3f800000],
            ),
            (9, false, 9, 0, [0, 0x3f800000]),
        ] {
            let (mode, slot, vp) = super::terrain_draw_view(
                mode,
                screen,
                false,
                None,
                None,
                Some(world),
                Some(sky),
                [None, None],
                extent,
            )
            .unwrap();
            assert_eq!((mode, slot), (expected_mode, expected_slot));
            assert_eq!([vp.x, vp.y, vp.width, vp.height], [0.5, 0.5, 800.0, 600.0]);
            assert_eq!(
                [vp.min_depth.to_bits(), vp.max_depth.to_bits()],
                expected_depth
            );
        }
        assert_eq!(
            super::super::SKY_VIEW_SLOT,
            3 + super::super::MODEL_PREVIEWS_PER_FRAME
        );
        assert_eq!(
            super::super::FRAME_VIEWS_PER_SLOT,
            super::super::EFFECT_VIEW_SLOT + 1
        );
        for (reflected, model, world, slot) in [
            (false, None, None, 0),
            (true, None, Some(world), 1),
            (false, Some(0), Some(world), 3),
            (false, Some(1), Some(world), 4),
        ] {
            for (mode, screen, expected_mode) in [(5, true, 13), (5, false, 5)] {
                let (mode, selected, viewport) = super::terrain_draw_view(
                    mode,
                    screen,
                    reflected,
                    None,
                    model,
                    world,
                    Some(sky),
                    [None, None],
                    extent,
                )
                .unwrap();
                assert_eq!((mode, selected), (expected_mode, slot));
                assert_eq!([viewport.min_depth, viewport.max_depth], [0.0, 1.0]);
            }
        }
        assert!(super::terrain_draw_view(
            5,
            false,
            false,
            None,
            None,
            Some(world),
            None,
            [None, None],
            extent
        )
        .is_err());
        let state = LegacyPipelineState {
            blend: LegacyBlendMode::SourceAlpha,
            depth: LegacyDepthMode::TestWrite,
            alpha_test: true,
            ..LegacyPipelineState::default()
        };
        assert_eq!(super::sky_screen_pipeline_state(state, true, true), state);
        let fallback = super::sky_screen_pipeline_state(state, true, false);
        assert_eq!(
            fallback,
            LegacyPipelineState {
                depth: LegacyDepthMode::TestReadOnly,
                ..state
            }
        );
        assert!(pipeline_variants(state).contains(&fallback));
        assert_eq!(super::sky_screen_pipeline_state(state, false, false), state);
    }

    #[test]
    fn mission_sky_order_after_shadows_before_transparent_world() {
        const WORLD: usize = 0;
        const TRANSPARENT: usize = 1;
        const SHADOW: usize = 2;
        const SCREEN: usize = 3;
        const NEBULA: usize = 4;
        const DOME: usize = 5;
        const DISK0: usize = 6;
        const DISK1: usize = 7;
        const CLOUDS: usize = 8;
        const FLARE: usize = 9;
        const WEATHER: usize = 10;
        let ranges: Vec<_> = (0..11)
            .map(|index| VulkanStaticDrawRange {
                owner_scope: 0,
                first_index: index * 3,
                index_count: 3,
                material_index: 0,
                lightmap_index: u8::MAX,
                batch_flags: 0,
                pipeline_state: LegacyPipelineState::default(),
                terrain_surface: false,
                terrain_base_only: false,
                terrain_reflection: false,
                alpha_test_reference: 0,
            })
            .collect();
        let mut queue = vec![None; ranges.len()];
        queue[WORLD] = Some(false);
        queue[TRANSPARENT] = Some(true);
        let mut keys = [None; 11];
        keys[TRANSPARENT] = sort_key(1.0);
        let result = sorted_world_draw_order(
            &mut std::array::from_fn(|_| SortedPackets::new_1f8b0()),
            (0..ranges.len()).collect(),
            &ranges,
            &queue,
            &keys,
            &[],
            &[SCREEN, NEBULA, DOME, DISK0, DISK1, CLOUDS],
        )
        .unwrap()
        .0;
        assert_eq!(
            result,
            vec![
                WORLD,
                SHADOW,
                SCREEN,
                NEBULA,
                DOME,
                DISK0,
                DISK1,
                CLOUDS,
                TRANSPARENT,
                FLARE,
                WEATHER
            ]
        );
    }

    #[test]
    fn tree_canopy_queue_follows_sky_and_precedes_foreground_effects() {
        const SCREEN_GRADIENT: usize = 0;
        const TERRAIN: usize = 1;
        const CANOPY_NEAR: usize = 2;
        const BUILDING: usize = 3;
        const CANOPY_FAR: usize = 4;
        const SHADOW: usize = 5;
        const NEBULA: usize = 6;
        const DOME: usize = 7;
        const CLOUDS: usize = 8;
        const SUN: usize = 9;
        const WEATHER: usize = 10;
        let ranges = (0..11)
            .map(|index| VulkanStaticDrawRange {
                owner_scope: 0,
                first_index: index * 3,
                index_count: 3,
                material_index: 0,
                lightmap_index: u8::MAX,
                batch_flags: 0,
                pipeline_state: LegacyPipelineState::default(),
                terrain_surface: false,
                terrain_base_only: false,
                terrain_reflection: false,
                alpha_test_reference: 0,
            })
            .collect::<Vec<_>>();
        let mut world_queue = vec![None; ranges.len()];
        world_queue[TERRAIN] = Some(false);
        world_queue[CANOPY_NEAR] = Some(true);
        world_queue[BUILDING] = Some(false);
        world_queue[CANOPY_FAR] = Some(true);
        let mut sort_keys = vec![None; ranges.len()];
        sort_keys[CANOPY_NEAR] = sort_key(2.0);
        sort_keys[CANOPY_FAR] = sort_key(9.0);
        let order = sorted_world_draw_order(
            &mut std::array::from_fn(|_| SortedPackets::new_1f8b0()),
            (0..ranges.len()).collect(),
            &ranges,
            &world_queue,
            &sort_keys,
            &[],
            &[NEBULA, DOME, CLOUDS],
        )
        .unwrap()
        .0;
        assert_eq!(
            order,
            vec![
                SCREEN_GRADIENT,
                TERRAIN,
                BUILDING,
                SHADOW,
                NEBULA,
                DOME,
                CLOUDS,
                CANOPY_FAR,
                CANOPY_NEAR,
                SUN,
                WEATHER,
            ]
        );
    }

    #[test]
    fn control_fx_queue_follows_opaque_and_sky_without_reactivating_empty_ranges() {
        const SCREEN_GRADIENT: usize = 0;
        const CONTROL_FX: usize = 1;
        const TERRAIN: usize = 2;
        const BUILDING: usize = 3;
        const SHADOW: usize = 4;
        const NEBULA: usize = 5;
        const DOME: usize = 6;
        const CLOUDS: usize = 7;
        const EMPTY_CONTROL_FX: usize = 8;
        const SUN: usize = 9;
        const WEATHER: usize = 10;
        let mut ranges = (0..11)
            .map(|index| VulkanStaticDrawRange {
                owner_scope: 0,
                first_index: index * 3,
                index_count: 3,
                material_index: 0,
                lightmap_index: u8::MAX,
                batch_flags: 0,
                pipeline_state: LegacyPipelineState::default(),
                terrain_surface: false,
                terrain_base_only: false,
                terrain_reflection: false,
                alpha_test_reference: 0,
            })
            .collect::<Vec<_>>();
        ranges[EMPTY_CONTROL_FX].index_count = 0;
        let mut world_queue = vec![None; ranges.len()];
        world_queue[TERRAIN] = Some(false);
        world_queue[BUILDING] = Some(false);
        world_queue[CONTROL_FX] = Some(true);
        world_queue[EMPTY_CONTROL_FX] = Some(true);
        let mut sort_keys = vec![None; ranges.len()];
        sort_keys[CONTROL_FX] = sort_key(20.0);
        sort_keys[EMPTY_CONTROL_FX] = sort_key(30.0);

        let order = sorted_world_draw_order(
            &mut std::array::from_fn(|_| SortedPackets::new_1f8b0()),
            (0..ranges.len()).collect(),
            &ranges,
            &world_queue,
            &sort_keys,
            &[],
            &[NEBULA, DOME, CLOUDS],
        )
        .unwrap()
        .0;
        assert_eq!(
            order,
            vec![
                SCREEN_GRADIENT,
                TERRAIN,
                BUILDING,
                SHADOW,
                NEBULA,
                DOME,
                CLOUDS,
                CONTROL_FX,
                EMPTY_CONTROL_FX,
                SUN,
                WEATHER,
            ]
        );
        assert_eq!(ranges[EMPTY_CONTROL_FX].index_count, 0);
    }

    #[test]
    fn appended_op9_quad_and_cap_need_transparency_before_activation() {
        let triangle = VulkanStaticMesh::smoke_triangle().draw_ranges[0];
        let previous_ranges = [triangle; 3];
        let previous_queue = [Some(false), Some(true), None];
        let previous_keys = [None, sort_key(5.0), None];
        let mut ranges = previous_ranges.to_vec();
        ranges.extend([
            VulkanStaticDrawRange {
                index_count: 6,
                ..triangle
            },
            triangle,
        ]);
        let mut world_queue = [Some(false), Some(true), None, None, None];
        let keys = [None, sort_key(5.0), None, sort_key(10.0), sort_key(20.0)];
        let original_effect = super::EffectLayer {
            table: 1,
            row: 6,
            test_off: 0x100,
        };
        let appended_effect = super::EffectLayer {
            row: 7,
            ..original_effect
        };
        let effects = [
            None,
            Some((original_effect, 3)),
            None,
            Some((appended_effect, 4)),
            Some((appended_effect, 3)),
        ];
        let run = |ranges: &[VulkanStaticDrawRange], queue: &[Option<bool>]| {
            sorted_world_draw_order(
                &mut std::array::from_fn(|_| SortedPackets::new_1f8b0()),
                vec![0, 1, 3, 4, 2],
                ranges,
                queue,
                &keys,
                &effects,
                &[],
            )
        };
        let error = run(&ranges, &world_queue).unwrap_err();
        assert!(error
            .to_string()
            .contains("Terrain.dll RVA 0x1eb70: effect range conflicts with world queue"));

        for index in 3..ranges.len() {
            world_queue[index] = Some(true);
            let (_, state) =
                world_material_pipeline_states(ranges[index].pipeline_state, 1, world_queue[index])
                    .unwrap();
            ranges[index].pipeline_state = state;
        }

        let (order, counts) = run(&ranges, &world_queue).unwrap();
        assert_eq!(counts, [0, 1, 2]);
        assert_eq!(order, [0, 1, 4, 3, 2]);
        assert_eq!(&world_queue[3..], &[Some(true); 2]);
        assert_eq!(&world_queue[..3], &previous_queue);
        assert_eq!(&ranges[..3], &previous_ranges);
        assert_eq!(&keys[..3], &previous_keys);
    }

    #[test]
    fn material_category_and_transparency_preserve_world_state_in_either_order() {
        let original = LegacyPipelineState {
            blend: LegacyBlendMode::Opaque,
            depth: LegacyDepthMode::TestWrite,
            cull: LegacyCullMode::FrontFace,
            alpha_test: false,
            depth_bias: LegacyDepthBias::ProjectedDecal,
        };
        let (base, category_first) =
            world_material_pipeline_states(original, 1, Some(true)).expect("category 1");
        let transparency_first = apply_world_transparency(original, true)
            .with_material_category(1)
            .expect("category 1 after transparency");
        assert_eq!(category_first, transparency_first);
        assert_eq!(base.blend, LegacyBlendMode::SourceAlpha);
        assert!(base.alpha_test);
        assert_eq!(base.depth, LegacyDepthMode::TestWrite);
        assert_eq!(base.cull, LegacyCullMode::FrontFace);
        assert_eq!(base.depth_bias, LegacyDepthBias::ProjectedDecal);
        assert_eq!(category_first.depth, LegacyDepthMode::TestReadOnly);
        assert_eq!(category_first.cull, LegacyCullMode::FrontFace);
        assert_eq!(category_first.depth_bias, LegacyDepthBias::ProjectedDecal);

        let fixed_state = LegacyPipelineState {
            blend: LegacyBlendMode::Additive,
            depth: LegacyDepthMode::Disabled,
            cull: LegacyCullMode::Disabled,
            alpha_test: false,
            depth_bias: LegacyDepthBias::Disabled,
        };
        assert_eq!(
            world_material_pipeline_states(fixed_state, 1, None),
            Some((fixed_state, fixed_state))
        );
        assert!(world_material_pipeline_states(original, 5, Some(false)).is_none());
        assert!(world_material_pipeline_states(fixed_state, 5, None).is_none());
    }

    #[test]
    fn draw_alpha_override_is_per_range_and_none_restores_material_alpha() {
        let shared_material = [0.25, 0.5];

        assert_eq!(draw_material_alphas(shared_material, Some(0.0)), [0.0, 0.5]);
        assert_eq!(draw_material_alphas(shared_material, None), shared_material);

        let updated_material = [0.75, 0.125];
        assert_eq!(
            draw_material_alphas(updated_material, None),
            updated_material
        );
        assert_eq!(
            draw_material_alphas(updated_material, Some(0.0)),
            [0.0, 0.125]
        );
    }
}

// The vtable read of a caller outside Ngi32.dll before its call through a
// slot: `site` names the reading instruction (the MOV of [object]), and the
// object must have the vtable `expected`. Where the original's read would
// fault (an unmapped object) or call another vtable, this panics with
// `site`.
fn caller_vtable(ngi: &Ngi, object: u32, expected: u32, site: &str) {
    let bytes = if ngi.heap.mapped(object) {
        ngi.heap.bytes(object, 0)
    } else {
        &[]
    };
    let Some(&[b0, b1, b2, b3]) = bytes.first_chunk::<4>() else {
        panic!("{site}: vtable read of the unmapped address {object:#x}");
    };
    let vtable = u32::from_le_bytes([b0, b1, b2, b3]);
    assert!(
        vtable == expected,
        "{site}: the call goes through vtable {vtable:#x} of {object:#x}, not {expected:#x}"
    );
}
