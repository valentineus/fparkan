#![allow(unsafe_code)]

use ash::vk;
use fparkan_platform::DepthStencilSupport;
use fparkan_render::{LegacyCullMode, LegacyDepthBias, LegacyPipelineState, PipelineKey};
use fparkan_x87::ngi32::driver::SurfaceDesc;
use std::collections::BTreeMap;

use super::{
    color_subresource_range, create_depth_attachment, create_material_specular_buffer,
    create_point_light_buffer, create_readback_buffer, destroy_allocated_buffer,
    destroy_allocated_image, destroy_depth_attachment, VulkanAllocatedBuffer, VulkanAllocatedImage,
    VulkanDepthAttachment, VulkanInstanceProbe, VulkanLogicalDeviceProbe, VulkanSmokeRendererError,
    VulkanSwapchainProbe, TRIANGLE_FRAGMENT_SHADER_WORDS, TRIANGLE_VERTEX_SHADER_WORDS,
    VULKAN_FRAME_SLOT_COUNT, VULKAN_FRAME_UNIFORM_BYTES, VULKAN_MATERIAL_SPECULAR_RECORD_BYTES,
};

/// The Vulkan format of a DirectDraw surface from the DDPIXELFORMAT of its
/// DDSURFACEDESC2 (dwords 18..26): only the X8R8G8B8 of the profile's back
/// buffers (DDPF_RGB, 32 bits, masks 0xff0000 / 0xff00 / 0xff, no alpha),
/// which is B8G8R8A8_UNORM in memory order.
pub(super) fn surface_format(desc: &SurfaceDesc) -> Option<vk::Format> {
    let x8r8g8b8 = [0x20, 0x40, 0, 32, 0x00ff_0000, 0x0000_ff00, 0x0000_00ff, 0];
    (desc[18..26] == x8r8g8b8).then_some(vk::Format::B8G8R8A8_UNORM)
}

/// The depth and stencil bits of a Z-buffer's DDPIXELFORMAT
/// (dwZBitMask, dwStencilBitMask at DDSURFACEDESC2 dwords 23, 24).
pub(super) fn z_buffer_depth(desc: &SurfaceDesc) -> DepthStencilSupport {
    DepthStencilSupport {
        depth_bits: desc[23].count_ones() as u8,
        stencil_bits: desc[24].count_ones() as u8,
    }
}

/// The Ngi32 back buffer: the offscreen DDraw surface that D3D renders into
/// (renderer +0x28/+0x2c) and that Ngi32 RVA 0x6d00 copies to the window.
///
/// It is not a swapchain image. Swapchain recreation keeps it, its Z-buffer,
/// the main render pass and the framebuffer, as DDraw keeps the back buffer
/// when the primary surface is restored.
pub(super) struct VulkanBackBuffer {
    pub(super) color: VulkanAllocatedImage,
    /// Raw `VkFormat`, equal to the swapchain format so the present copy is 1:1.
    pub(super) format: i32,
    /// The D3D Z-buffer attached to the back buffer.
    pub(super) depth: VulkanDepthAttachment,
    pub(super) render_pass: vk::RenderPass,
    pub(super) framebuffer: vk::Framebuffer,
    /// Host-visible copy of the whole back buffer, filled at the present copy.
    pub(super) readback: VulkanAllocatedBuffer,
    /// One scene command buffer per frame slot.
    pub(super) scene_command_buffers: Vec<vk::CommandBuffer>,
}

impl VulkanBackBuffer {
    pub(super) const fn extent(&self) -> (u32, u32) {
        (self.color.width, self.color.height)
    }
}

/// Per-image objects of one swapchain. Swapchain recreation replaces only these.
pub(super) struct VulkanSwapchainImages {
    pub(super) images: Vec<vk::Image>,
    /// A render-finished semaphore dedicated to each swapchain image.
    pub(super) render_finished: Vec<vk::Semaphore>,
    /// The present command buffer of each image: the back-buffer copy.
    pub(super) command_buffers: Vec<vk::CommandBuffer>,
    /// Whether an image has been presented since the swapchain was created;
    /// selects `UNDEFINED` or `PRESENT_SRC_KHR` as its old layout.
    pub(super) initialized: Vec<bool>,
}

pub(super) struct VulkanSwapchainResources {
    pub(super) reflection: super::reflection::ReflectionResources,
    pub(super) pipeline_layout: vk::PipelineLayout,
    pub(super) descriptor_set_layout: vk::DescriptorSetLayout,
    pub(super) descriptor_pool: vk::DescriptorPool,
    pub(super) descriptor_sets: Vec<vk::DescriptorSet>,
    pub(super) sampler: vk::Sampler,
    pub(super) frame_uniform_buffer: VulkanAllocatedBuffer,
    pub(super) frame_uniform_stride: u64,
    pub(super) material_specular_buffer: VulkanAllocatedBuffer,
    pub(super) material_specular_stride: u64,
    pub(super) point_light_buffer: VulkanAllocatedBuffer,
    pub(super) point_light_range: u64,
    pub(super) point_light_stride: u64,
    pub(super) point_light_capacity: usize,
    pub(super) max_point_light_count: usize,
    /// Live graphics pipelines indexed by canonical backend-neutral state.
    pub(super) pipelines: BTreeMap<(PipelineKey, bool), vk::Pipeline>,
}

pub(super) fn update_material_texture_descriptor(
    device: &VulkanLogicalDeviceProbe,
    resources: &VulkanSwapchainResources,
    material_index: usize,
    texture_slot: usize,
    texture: &VulkanAllocatedImage,
) -> Result<(), VulkanSmokeRendererError> {
    if texture_slot >= 4 {
        return Err(VulkanSmokeRendererError::InvalidStaticTexture {
            context: "dynamic material texture slot is out of bounds",
        });
    }
    let descriptor_set = resources
        .descriptor_sets
        .get(material_index)
        .copied()
        .ok_or(VulkanSmokeRendererError::InvalidStaticTexture {
            context: "dynamic material descriptor set is out of bounds",
        })?;
    let image_info = vk::DescriptorImageInfo::default()
        .sampler(resources.sampler)
        .image_view(texture.view)
        .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL);
    let write = vk::WriteDescriptorSet::default()
        .dst_set(descriptor_set)
        .dst_binding(u32::try_from(texture_slot).unwrap_or(u32::MAX))
        .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
        .image_info(std::slice::from_ref(&image_info));
    // SAFETY: the renderer idles the device before changing a descriptor that
    // may be referenced by an in-flight command buffer.
    unsafe { device.device().update_descriptor_sets(&[write], &[]) };
    Ok(())
}

/// Grows the dynamic light SSBO when the scene adds lights beyond its current
/// capacity. The caller must idle the device before updating these descriptors.
pub(super) fn ensure_point_light_capacity(
    instance: &VulkanInstanceProbe,
    device: &VulkanLogicalDeviceProbe,
    resources: &mut VulkanSwapchainResources,
    needed: usize,
) -> Result<(), VulkanSmokeRendererError> {
    if needed <= resources.point_light_capacity {
        return Ok(());
    }
    if needed > resources.max_point_light_count {
        return Err(VulkanSmokeRendererError::InvalidPointLights {
            context: "point-light count exceeds maxStorageBufferRange",
        });
    }
    let target = resources
        .point_light_capacity
        .saturating_mul(2)
        .max(1)
        .max(needed)
        .min(resources.max_point_light_count);
    let (new_buffer, new_range, new_stride, max_count) =
        create_point_light_buffer(instance, device, target)?;
    if max_count != resources.max_point_light_count {
        unsafe {
            device.device().destroy_buffer(new_buffer.buffer, None);
            device.device().free_memory(new_buffer.memory, None);
        }
        return Err(VulkanSmokeRendererError::InvariantViolation {
            context: "point-light capacity changed for the active device",
        });
    }
    let info = vk::DescriptorBufferInfo::default()
        .buffer(new_buffer.buffer)
        .offset(0)
        .range(new_range);
    let writes = resources
        .descriptor_sets
        .iter()
        .copied()
        .map(|descriptor_set| {
            vk::WriteDescriptorSet::default()
                .dst_set(descriptor_set)
                .dst_binding(6)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER_DYNAMIC)
                .buffer_info(std::slice::from_ref(&info))
        })
        .collect::<Vec<_>>();
    // SAFETY: The caller waited for device idle before replacing a descriptor
    // that submitted command buffers may reference.
    unsafe { device.device().update_descriptor_sets(&writes, &[]) };
    let old_buffer = std::mem::replace(&mut resources.point_light_buffer, new_buffer);
    resources.point_light_range = new_range;
    resources.point_light_stride = new_stride;
    resources.point_light_capacity = target;
    // SAFETY: All prior submissions have completed and descriptors now point
    // at the replacement allocation.
    unsafe {
        device.device().destroy_buffer(old_buffer.buffer, None);
        device.device().free_memory(old_buffer.memory, None);
    }
    Ok(())
}

struct PartialSwapchainResources {
    reflection: Option<super::reflection::ReflectionResources>,
    pipeline_layout: Option<vk::PipelineLayout>,
    descriptor_set_layout: Option<vk::DescriptorSetLayout>,
    descriptor_pool: Option<vk::DescriptorPool>,
    sampler: Option<vk::Sampler>,
    frame_uniform_buffer: Option<VulkanAllocatedBuffer>,
    frame_uniform_stride: u64,
    material_specular_buffer: Option<VulkanAllocatedBuffer>,
    material_specular_stride: u64,
    point_light_buffer: Option<VulkanAllocatedBuffer>,
    point_light_range: u64,
    point_light_stride: u64,
    point_light_capacity: usize,
    max_point_light_count: usize,
    pipelines: BTreeMap<(PipelineKey, bool), vk::Pipeline>,
}

pub(super) fn create_swapchain_resources(
    instance: &VulkanInstanceProbe,
    device: &VulkanLogicalDeviceProbe,
    back_buffer: &VulkanBackBuffer,
    command_pool: vk::CommandPool,
    pipeline_cache: vk::PipelineCache,
    vertex_buffer: &VulkanAllocatedBuffer,
    index_buffer: &VulkanAllocatedBuffer,
    textures: &[vk::ImageView],
    texture_slot_indices: &[usize],
    base_pipeline_states: &[LegacyPipelineState],
    reflection_enabled: bool,
    depth_request: DepthStencilSupport,
) -> Result<VulkanSwapchainResources, VulkanSmokeRendererError> {
    let mut partial = PartialSwapchainResources {
        reflection: None,
        pipeline_layout: None,
        descriptor_set_layout: None,
        descriptor_pool: None,
        sampler: None,
        frame_uniform_buffer: None,
        frame_uniform_stride: 0,
        material_specular_buffer: None,
        material_specular_stride: 0,
        point_light_buffer: None,
        point_light_range: 0,
        point_light_stride: 0,
        point_light_capacity: 0,
        max_point_light_count: 0,
        pipelines: BTreeMap::new(),
    };
    let (frame_uniform_buffer, frame_uniform_stride) =
        match super::create_frame_uniform_buffer(instance, device) {
            Ok(buffer) => buffer,
            Err(error) => {
                destroy_partial_swapchain_resources(device, partial);
                return Err(error);
            }
        };
    partial.frame_uniform_stride = frame_uniform_stride;
    partial.frame_uniform_buffer = Some(frame_uniform_buffer);
    partial.reflection = match super::reflection::ReflectionResources::new(
        instance,
        device,
        command_pool,
        reflection_enabled,
    ) {
        Ok(reflection) => Some(reflection),
        Err(error) => {
            destroy_partial_swapchain_resources(device, partial);
            return Err(error);
        }
    };
    if reflection_enabled {
        // The reflection target is sized from the back buffer, not the window.
        if let Err(error) = partial
            .reflection
            .as_mut()
            .expect("reflection descriptors exist")
            .create_target(instance, device, back_buffer.extent(), depth_request)
        {
            destroy_partial_swapchain_resources(device, partial);
            return Err(error);
        }
    }
    let material_count = texture_slot_indices.len() / 4;
    let (material_specular_buffer, material_specular_stride) =
        match create_material_specular_buffer(instance, device, material_count) {
            Ok(buffer) => buffer,
            Err(error) => {
                destroy_partial_swapchain_resources(device, partial);
                return Err(error);
            }
        };
    partial.material_specular_stride = material_specular_stride;
    partial.material_specular_buffer = Some(material_specular_buffer);
    let point_light_capacity = 1;
    let (point_light_buffer, point_light_range, point_light_stride, max_point_light_count) =
        match create_point_light_buffer(instance, device, point_light_capacity) {
            Ok(buffer) => buffer,
            Err(error) => {
                destroy_partial_swapchain_resources(device, partial);
                return Err(error);
            }
        };
    partial.point_light_range = point_light_range;
    partial.point_light_stride = point_light_stride;
    partial.point_light_capacity = point_light_capacity;
    partial.max_point_light_count = max_point_light_count;
    partial.point_light_buffer = Some(point_light_buffer);
    let (
        pipeline_layout,
        pipelines,
        descriptor_set_layout,
        descriptor_pool,
        descriptor_sets,
        sampler,
    ) = match create_swapchain_pipeline_bundle(
        device,
        pipeline_cache,
        back_buffer.render_pass,
        back_buffer.extent(),
        textures,
        texture_slot_indices,
        base_pipeline_states,
        partial
            .reflection
            .as_ref()
            .expect("reflection descriptors exist")
            .layout,
        reflection_enabled.then_some(
            partial
                .reflection
                .as_ref()
                .expect("reflection descriptors exist")
                .render_pass,
        ),
        partial
            .frame_uniform_buffer
            .as_ref()
            .expect("frame uniform buffer is present before descriptor creation"),
        partial
            .material_specular_buffer
            .as_ref()
            .expect("material specular buffer is present before descriptor creation"),
        partial
            .point_light_buffer
            .as_ref()
            .expect("point-light buffer is present before descriptor creation"),
        partial.point_light_range,
    ) {
        Ok(bundle) => bundle,
        Err(error) => {
            destroy_partial_swapchain_resources(device, partial);
            return Err(error);
        }
    };
    partial.pipeline_layout = Some(pipeline_layout);
    partial.descriptor_set_layout = Some(descriptor_set_layout);
    partial.descriptor_pool = Some(descriptor_pool);
    partial.sampler = Some(sampler);
    partial.pipelines = pipelines;
    let _ = (vertex_buffer, index_buffer);
    Ok(VulkanSwapchainResources {
        reflection: partial
            .reflection
            .take()
            .expect("reflection descriptors exist"),
        pipeline_layout: partial
            .pipeline_layout
            .expect("pipeline layout is present after successful swapchain setup"),
        descriptor_set_layout: partial
            .descriptor_set_layout
            .expect("descriptor set layout is present after successful swapchain setup"),
        descriptor_pool: partial
            .descriptor_pool
            .expect("descriptor pool is present after successful swapchain setup"),
        descriptor_sets,
        sampler: partial
            .sampler
            .expect("sampler is present after successful swapchain setup"),
        frame_uniform_buffer: partial
            .frame_uniform_buffer
            .expect("frame uniform buffer is present after successful swapchain setup"),
        frame_uniform_stride: partial.frame_uniform_stride,
        material_specular_buffer: partial
            .material_specular_buffer
            .expect("material specular buffer is present after successful swapchain setup"),
        material_specular_stride: partial.material_specular_stride,
        point_light_buffer: partial
            .point_light_buffer
            .expect("point-light buffer is present after successful swapchain setup"),
        point_light_range: partial.point_light_range,
        point_light_stride: partial.point_light_stride,
        point_light_capacity: partial.point_light_capacity,
        max_point_light_count: partial.max_point_light_count,
        pipelines: partial.pipelines,
    })
}

fn create_swapchain_pipeline_bundle(
    device: &VulkanLogicalDeviceProbe,
    pipeline_cache: vk::PipelineCache,
    render_pass: vk::RenderPass,
    extent: (u32, u32),
    textures: &[vk::ImageView],
    texture_slot_indices: &[usize],
    base_pipeline_states: &[LegacyPipelineState],
    reflection_layout: vk::DescriptorSetLayout,
    reflection_render_pass: Option<vk::RenderPass>,
    frame_uniform_buffer: &VulkanAllocatedBuffer,
    material_specular_buffer: &VulkanAllocatedBuffer,
    point_light_buffer: &VulkanAllocatedBuffer,
    point_light_range: u64,
) -> Result<
    (
        vk::PipelineLayout,
        BTreeMap<(PipelineKey, bool), vk::Pipeline>,
        vk::DescriptorSetLayout,
        vk::DescriptorPool,
        Vec<vk::DescriptorSet>,
        vk::Sampler,
    ),
    VulkanSmokeRendererError,
> {
    let (descriptor_set_layout, descriptor_pool, descriptor_sets, sampler) =
        create_texture_descriptor_bundle(
            device,
            textures,
            texture_slot_indices,
            frame_uniform_buffer,
            material_specular_buffer,
            point_light_buffer,
            point_light_range,
        )?;
    let pipeline_layout = create_pipeline_layout(device, descriptor_set_layout, reflection_layout)
        .inspect_err(|_| {
            // SAFETY: The descriptor resources were created above and are rolled back on this device.
            unsafe {
                device.device().destroy_sampler(sampler, None);
                device
                    .device()
                    .destroy_descriptor_pool(descriptor_pool, None);
                device
                    .device()
                    .destroy_descriptor_set_layout(descriptor_set_layout, None);
            }
        })?;
    let pipelines = create_graphics_pipeline_cache(
        device,
        pipeline_cache,
        render_pass,
        pipeline_layout,
        extent,
        base_pipeline_states,
        reflection_render_pass,
    )
    .inspect_err(|_| {
        // SAFETY: These objects were created above on this live logical device and are destroyed on setup failure.
        unsafe {
            device
                .device()
                .destroy_pipeline_layout(pipeline_layout, None);
            device.device().destroy_sampler(sampler, None);
            device
                .device()
                .destroy_descriptor_pool(descriptor_pool, None);
            device
                .device()
                .destroy_descriptor_set_layout(descriptor_set_layout, None);
        }
    })?;
    Ok((
        pipeline_layout,
        pipelines,
        descriptor_set_layout,
        descriptor_pool,
        descriptor_sets,
        sampler,
    ))
}

/// Creates a colour + depth render pass.
///
/// `load == false` clears both attachments when the pass begins (the
/// reflection target and the one-time initialisation of the back buffer).
/// `load == true` keeps both: the back buffer and its Z-buffer persist between
/// frames as D3D surfaces do, and only an explicit Clear changes them.
/// Both variants store depth, so the one-time Z clear of a new back buffer
/// survives its clearing pass; no pass reads depth after it ends otherwise.
pub(super) fn create_render_pass(
    device: &VulkanLogicalDeviceProbe,
    format: i32,
    depth_format: vk::Format,
    load: bool,
) -> Result<vk::RenderPass, VulkanSmokeRendererError> {
    let (load_op, color_layout, depth_layout) = if load {
        (
            vk::AttachmentLoadOp::LOAD,
            vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
            vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
        )
    } else {
        (
            vk::AttachmentLoadOp::CLEAR,
            vk::ImageLayout::UNDEFINED,
            vk::ImageLayout::UNDEFINED,
        )
    };
    let color_attachment = vk::AttachmentDescription::default()
        .format(vk::Format::from_raw(format))
        .samples(vk::SampleCountFlags::TYPE_1)
        .load_op(load_op)
        .store_op(vk::AttachmentStoreOp::STORE)
        .initial_layout(color_layout)
        .final_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL);
    let color_attachment_ref = vk::AttachmentReference::default()
        .attachment(0)
        .layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL);
    let depth_attachment = vk::AttachmentDescription::default()
        .format(depth_format)
        .samples(vk::SampleCountFlags::TYPE_1)
        .load_op(load_op)
        .store_op(vk::AttachmentStoreOp::STORE)
        .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
        .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
        .initial_layout(depth_layout)
        .final_layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL);
    let depth_attachment_ref = vk::AttachmentReference::default()
        .attachment(1)
        .layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL);
    let color_attachments = [color_attachment_ref];
    let subpass = vk::SubpassDescription::default()
        .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
        .color_attachments(&color_attachments)
        .depth_stencil_attachment(&depth_attachment_ref);
    let dependency = vk::SubpassDependency::default()
        .src_subpass(vk::SUBPASS_EXTERNAL)
        .dst_subpass(0)
        .src_stage_mask(
            vk::PipelineStageFlags::FRAGMENT_SHADER
                | vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT
                | vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS
                | vk::PipelineStageFlags::LATE_FRAGMENT_TESTS,
        )
        .dst_stage_mask(
            vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT
                | vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS
                | vk::PipelineStageFlags::LATE_FRAGMENT_TESTS,
        )
        .src_access_mask(
            vk::AccessFlags::SHADER_READ
                | vk::AccessFlags::COLOR_ATTACHMENT_WRITE
                | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE,
        )
        // LOAD reads the previous frame's colour and depth.
        .dst_access_mask(
            vk::AccessFlags::COLOR_ATTACHMENT_READ
                | vk::AccessFlags::COLOR_ATTACHMENT_WRITE
                | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_READ
                | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE,
        );
    let attachments = [color_attachment, depth_attachment];
    let subpasses = [subpass];
    let dependencies = [dependency];
    let create_info = vk::RenderPassCreateInfo::default()
        .attachments(&attachments)
        .subpasses(&subpasses)
        .dependencies(&dependencies);
    // SAFETY: The render-pass create info only references stack-owned descriptors.
    unsafe { device.device().create_render_pass(&create_info, None) }.map_err(|error| {
        VulkanSmokeRendererError::VulkanOperation {
            context: "vkCreateRenderPass",
            result: error,
        }
    })
}

fn create_pipeline_layout(
    device: &VulkanLogicalDeviceProbe,
    descriptor_set_layout: vk::DescriptorSetLayout,
    reflection_layout: vk::DescriptorSetLayout,
) -> Result<vk::PipelineLayout, VulkanSmokeRendererError> {
    let set_layouts = [descriptor_set_layout, reflection_layout];
    // Material data occupies one 128-byte push-constant allocation shared by
    // both stages; the vertex stage also reads its specular pair from the
    // dynamic storage buffer at descriptor binding 5.  Camera data is supplied
    // by the dynamic frame UBO at descriptor binding 4.
    // Expose the complete block from offset zero so drivers validate the
    // fragment member's declared offset against the pipeline layout.
    let push_constant_ranges = [vk::PushConstantRange::default()
        .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT)
        .offset(0)
        .size(32 * u32::try_from(std::mem::size_of::<f32>()).unwrap_or(u32::MAX))];
    let create_info = vk::PipelineLayoutCreateInfo::default()
        .set_layouts(&set_layouts)
        .push_constant_ranges(&push_constant_ranges);
    // SAFETY: The descriptor-set layout belongs to this live logical device.
    unsafe { device.device().create_pipeline_layout(&create_info, None) }.map_err(|error| {
        VulkanSmokeRendererError::VulkanOperation {
            context: "vkCreatePipelineLayout",
            result: error,
        }
    })
}

fn create_texture_descriptor_bundle(
    device: &VulkanLogicalDeviceProbe,
    textures: &[vk::ImageView],
    texture_slot_indices: &[usize],
    frame_uniform_buffer: &VulkanAllocatedBuffer,
    material_specular_buffer: &VulkanAllocatedBuffer,
    point_light_buffer: &VulkanAllocatedBuffer,
    point_light_range: u64,
) -> Result<
    (
        vk::DescriptorSetLayout,
        vk::DescriptorPool,
        Vec<vk::DescriptorSet>,
        vk::Sampler,
    ),
    VulkanSmokeRendererError,
> {
    const TEXTURES_PER_MATERIAL: usize = 4;
    const FRAME_BINDING: u32 = 4;
    const MATERIAL_SPECULAR_BINDING: u32 = 5;
    const POINT_LIGHT_BINDING: u32 = 6;
    let mut bindings = (0..TEXTURES_PER_MATERIAL)
        .map(|binding| {
            vk::DescriptorSetLayoutBinding::default()
                .binding(u32::try_from(binding).unwrap_or(u32::MAX))
                .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT)
        })
        .collect::<Vec<_>>();
    bindings.push(
        vk::DescriptorSetLayoutBinding::default()
            .binding(FRAME_BINDING)
            .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER_DYNAMIC)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT),
    );
    bindings.push(
        vk::DescriptorSetLayoutBinding::default()
            .binding(MATERIAL_SPECULAR_BINDING)
            .descriptor_type(vk::DescriptorType::STORAGE_BUFFER_DYNAMIC)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::VERTEX),
    );
    bindings.push(
        vk::DescriptorSetLayoutBinding::default()
            .binding(POINT_LIGHT_BINDING)
            .descriptor_type(vk::DescriptorType::STORAGE_BUFFER_DYNAMIC)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::VERTEX),
    );
    let layout_info = vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings);
    // SAFETY: The layout description is stack-owned and references no external memory.
    let layout = unsafe {
        device
            .device()
            .create_descriptor_set_layout(&layout_info, None)
    }
    .map_err(|result| VulkanSmokeRendererError::VulkanOperation {
        context: "vkCreateDescriptorSetLayout",
        result,
    })?;
    let texture_count = u32::try_from(texture_slot_indices.len()).map_err(|_| {
        VulkanSmokeRendererError::InvariantViolation {
            context: "static material texture count exceeds Vulkan descriptor limit",
        }
    })?;
    if texture_count == 0
        || !texture_slot_indices
            .len()
            .is_multiple_of(TEXTURES_PER_MATERIAL)
        || texture_slot_indices
            .iter()
            .any(|texture_index| *texture_index >= textures.len())
    {
        // SAFETY: The layout was created above on this device and is rolled
        // back before reporting malformed material-slot input.
        unsafe { device.device().destroy_descriptor_set_layout(layout, None) };
        return Err(VulkanSmokeRendererError::InvariantViolation {
            context: "static material texture slots are invalid",
        });
    }
    let material_count = texture_count / u32::try_from(TEXTURES_PER_MATERIAL).unwrap_or(1);
    let pool_size = vk::DescriptorPoolSize::default()
        .ty(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
        .descriptor_count(texture_count);
    let frame_pool_size = vk::DescriptorPoolSize::default()
        .ty(vk::DescriptorType::UNIFORM_BUFFER_DYNAMIC)
        .descriptor_count(material_count);
    let storage_pool_size = vk::DescriptorPoolSize::default()
        .ty(vk::DescriptorType::STORAGE_BUFFER_DYNAMIC)
        .descriptor_count(material_count.checked_mul(2).ok_or_else(|| {
            // SAFETY: The layout was created above on this device and is
            // rolled back before reporting an impossible descriptor count.
            unsafe { device.device().destroy_descriptor_set_layout(layout, None) };
            VulkanSmokeRendererError::InvariantViolation {
                context: "dynamic storage descriptor count overflow",
            }
        })?);
    let pool_sizes = [pool_size, frame_pool_size, storage_pool_size];
    let pool_info = vk::DescriptorPoolCreateInfo::default()
        .pool_sizes(&pool_sizes)
        .max_sets(material_count);
    let pool =
        // SAFETY: The pool description is stack-owned and reserves exactly one descriptor.
        unsafe { device.device().create_descriptor_pool(&pool_info, None) }.map_err(|result| {
            // SAFETY: The layout was created above on this device and is rolled back once.
            unsafe { device.device().destroy_descriptor_set_layout(layout, None) };
            VulkanSmokeRendererError::VulkanOperation {
                context: "vkCreateDescriptorPool",
                result,
            }
        })?;
    let layouts = vec![layout; usize::try_from(material_count).unwrap_or(0)];
    let allocate_info = vk::DescriptorSetAllocateInfo::default()
        .descriptor_pool(pool)
        .set_layouts(&layouts);
    // SAFETY: The pool and layout are live on this logical device.
    let descriptor_sets = unsafe { device.device().allocate_descriptor_sets(&allocate_info) }
        .map_err(|result| {
            // SAFETY: Resources were created above on this device and are rolled back once.
            unsafe {
                device.device().destroy_descriptor_pool(pool, None);
                device.device().destroy_descriptor_set_layout(layout, None);
            };
            VulkanSmokeRendererError::VulkanOperation {
                context: "vkAllocateDescriptorSets",
                result,
            }
        })?;
    let sampler_info = vk::SamplerCreateInfo::default()
        .mag_filter(vk::Filter::LINEAR)
        .min_filter(vk::Filter::LINEAR)
        .mipmap_mode(vk::SamplerMipmapMode::LINEAR)
        .address_mode_u(vk::SamplerAddressMode::REPEAT)
        .address_mode_v(vk::SamplerAddressMode::REPEAT)
        .address_mode_w(vk::SamplerAddressMode::REPEAT)
        // The uploaded images carry a complete CPU-generated mip chain; the
        // sampler clamps to the largest legal level for each image.
        .max_lod(16.0);
    let sampler =
        // SAFETY: The sampler create info is stack-owned and has no unsupported optional features.
        unsafe { device.device().create_sampler(&sampler_info, None) }.map_err(|result| {
            // SAFETY: Resources were created above on this device and are rolled back once.
            unsafe {
                device.device().destroy_descriptor_pool(pool, None);
                device.device().destroy_descriptor_set_layout(layout, None);
            };
            VulkanSmokeRendererError::VulkanOperation {
                context: "vkCreateSampler",
                result,
            }
        })?;
    let image_infos = texture_slot_indices
        .iter()
        .map(|texture_index| {
            let texture = textures[*texture_index];
            vk::DescriptorImageInfo::default()
                .sampler(sampler)
                .image_view(texture)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
        })
        .collect::<Vec<_>>();
    let frame_info = vk::DescriptorBufferInfo::default()
        .buffer(frame_uniform_buffer.buffer)
        .offset(0)
        .range(VULKAN_FRAME_UNIFORM_BYTES as u64);
    let material_specular_info = vk::DescriptorBufferInfo::default()
        .buffer(material_specular_buffer.buffer)
        .offset(0)
        .range(VULKAN_MATERIAL_SPECULAR_RECORD_BYTES as u64);
    let point_light_info = vk::DescriptorBufferInfo::default()
        .buffer(point_light_buffer.buffer)
        .offset(0)
        .range(point_light_range);
    let mut writes = Vec::with_capacity(descriptor_sets.len() * (TEXTURES_PER_MATERIAL + 3));
    for (set_index, descriptor_set) in descriptor_sets.iter().copied().enumerate() {
        for binding in 0..TEXTURES_PER_MATERIAL {
            let image_info = &image_infos[set_index * TEXTURES_PER_MATERIAL + binding];
            writes.push(
                vk::WriteDescriptorSet::default()
                    .dst_set(descriptor_set)
                    .dst_binding(u32::try_from(binding).unwrap_or(u32::MAX))
                    .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                    .image_info(std::slice::from_ref(image_info)),
            );
        }
        writes.push(
            vk::WriteDescriptorSet::default()
                .dst_set(descriptor_set)
                .dst_binding(FRAME_BINDING)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER_DYNAMIC)
                .buffer_info(std::slice::from_ref(&frame_info)),
        );
        writes.push(
            vk::WriteDescriptorSet::default()
                .dst_set(descriptor_set)
                .dst_binding(MATERIAL_SPECULAR_BINDING)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER_DYNAMIC)
                .buffer_info(std::slice::from_ref(&material_specular_info)),
        );
        writes.push(
            vk::WriteDescriptorSet::default()
                .dst_set(descriptor_set)
                .dst_binding(POINT_LIGHT_BINDING)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER_DYNAMIC)
                .buffer_info(std::slice::from_ref(&point_light_info)),
        );
    }
    // SAFETY: Descriptor sets, sampler and image views are live; every texture upload completed its shader-read transition.
    unsafe { device.device().update_descriptor_sets(&writes, &[]) };
    Ok((layout, pool, descriptor_sets, sampler))
}

pub(super) fn draw_viewport(extent: (u32, u32), material_mode: f32) -> vk::Viewport {
    // TL and fallback sky use the full depth interval. Live Terrain views
    // supply their viewport directly from the device snapshot.
    let explicit_depth = material_mode.round() as u32 & 12 != 0;
    vk::Viewport {
        // D3D7 samples integer pixel centers; Vulkan samples at (x + 0.5, y + 0.5).
        x: 0.5,
        y: 0.5,
        width: extent.0 as f32,
        height: extent.1 as f32,
        min_depth: if explicit_depth { 0.0 } else { 0.1 },
        max_depth: if explicit_depth { 1.0 } else { 0.99 },
    }
}

fn depth_bias_parameters(depth_bias: LegacyDepthBias) -> (bool, f32, f32) {
    match depth_bias {
        LegacyDepthBias::Disabled => (false, 0.0, 0.0),
        // shortcut: Vulkan constantFactor=-1.0/slopeFactor=0.0 is empirical; verify native raster state before claiming parity.
        LegacyDepthBias::ProjectedDecal => (true, -1.0, 0.0),
    }
}

fn create_graphics_pipeline_cache(
    device: &VulkanLogicalDeviceProbe,
    pipeline_cache: vk::PipelineCache,
    render_pass: vk::RenderPass,
    pipeline_layout: vk::PipelineLayout,
    extent: (u32, u32),
    base_pipeline_states: &[LegacyPipelineState],
    reflection_render_pass: Option<vk::RenderPass>,
) -> Result<BTreeMap<(PipelineKey, bool), vk::Pipeline>, VulkanSmokeRendererError> {
    let mut pipelines = BTreeMap::new();
    for (state, reflected, target_render_pass) in base_pipeline_states
        .iter()
        .copied()
        .flat_map(super::smoke::pipeline_variants)
        .flat_map(|state| {
            std::iter::once((state, false, render_pass)).chain(
                reflection_render_pass.into_iter().flat_map(move |pass| {
                    [
                        (
                            super::reflection::reflected_pipeline_state(state),
                            true,
                            pass,
                        ),
                        (
                            super::reflection::reflected_terrain_pipeline_state(state),
                            true,
                            pass,
                        ),
                    ]
                }),
            )
        })
    {
        let key = (PipelineKey::from(state), reflected);
        if pipelines.contains_key(&key) {
            continue;
        }
        let pipeline = match create_graphics_pipeline(
            device,
            pipeline_cache,
            target_render_pass,
            pipeline_layout,
            extent,
            state,
        ) {
            Ok(pipeline) => pipeline,
            Err(error) => {
                // SAFETY: All previously created pipelines belong to this live device and are rolled back with their bundle.
                unsafe {
                    for pipeline in pipelines.into_values() {
                        device.device().destroy_pipeline(pipeline, None);
                    }
                }
                return Err(error);
            }
        };
        pipelines.insert(key, pipeline);
    }
    Ok(pipelines)
}

fn create_graphics_pipeline(
    device: &VulkanLogicalDeviceProbe,
    pipeline_cache: vk::PipelineCache,
    render_pass: vk::RenderPass,
    pipeline_layout: vk::PipelineLayout,
    extent: (u32, u32),
    state: LegacyPipelineState,
) -> Result<vk::Pipeline, VulkanSmokeRendererError> {
    let vertex_shader = create_shader_module(device, TRIANGLE_VERTEX_SHADER_WORDS, "vertex")?;
    let fragment_shader =
        match create_shader_module(device, TRIANGLE_FRAGMENT_SHADER_WORDS, "fragment") {
            Ok(module) => module,
            Err(error) => {
                // SAFETY: The shader module was created above on this live logical device and is destroyed on setup failure.
                unsafe { device.device().destroy_shader_module(vertex_shader, None) };
                return Err(error);
            }
        };
    let entry_point = c"main";
    let shader_stages = [
        vk::PipelineShaderStageCreateInfo::default()
            .module(vertex_shader)
            .name(entry_point)
            .stage(vk::ShaderStageFlags::VERTEX),
        vk::PipelineShaderStageCreateInfo::default()
            .module(fragment_shader)
            .name(entry_point)
            .stage(vk::ShaderStageFlags::FRAGMENT),
    ];
    let vertex_binding = vk::VertexInputBindingDescription::default()
        .binding(0)
        .stride(u32::try_from(14 * std::mem::size_of::<f32>()).unwrap_or(u32::MAX))
        .input_rate(vk::VertexInputRate::VERTEX);
    let vertex_attributes = [
        vk::VertexInputAttributeDescription::default()
            .binding(0)
            .location(0)
            .format(vk::Format::R32G32B32_SFLOAT)
            .offset(0),
        vk::VertexInputAttributeDescription::default()
            .binding(0)
            .location(1)
            .format(vk::Format::R32G32B32_SFLOAT)
            .offset(u32::try_from(3 * std::mem::size_of::<f32>()).unwrap_or(u32::MAX)),
        vk::VertexInputAttributeDescription::default()
            .binding(0)
            .location(2)
            .format(vk::Format::R32G32B32_SFLOAT)
            .offset(u32::try_from(6 * std::mem::size_of::<f32>()).unwrap_or(u32::MAX)),
        vk::VertexInputAttributeDescription::default()
            .binding(0)
            .location(3)
            .format(vk::Format::R32G32_SFLOAT)
            .offset(u32::try_from(9 * std::mem::size_of::<f32>()).unwrap_or(u32::MAX)),
        vk::VertexInputAttributeDescription::default()
            .binding(0)
            .location(4)
            .format(vk::Format::R32G32_SFLOAT)
            .offset(u32::try_from(11 * std::mem::size_of::<f32>()).unwrap_or(u32::MAX)),
        vk::VertexInputAttributeDescription::default()
            .binding(0)
            .location(5)
            .format(vk::Format::R32_SFLOAT)
            .offset(u32::try_from(13 * std::mem::size_of::<f32>()).unwrap_or(u32::MAX)),
    ];
    let vertex_bindings = [vertex_binding];
    let vertex_input_state = vk::PipelineVertexInputStateCreateInfo::default()
        .vertex_binding_descriptions(&vertex_bindings)
        .vertex_attribute_descriptions(&vertex_attributes);
    let input_assembly_state = vk::PipelineInputAssemblyStateCreateInfo::default()
        .topology(vk::PrimitiveTopology::TRIANGLE_LIST)
        .primitive_restart_enable(false);
    let viewports = [draw_viewport(extent, 0.0)];
    let scissors = [vk::Rect2D {
        offset: vk::Offset2D { x: 0, y: 0 },
        extent: vk::Extent2D {
            width: extent.0,
            height: extent.1,
        },
    }];
    let viewport_state = vk::PipelineViewportStateCreateInfo::default()
        .viewports(&viewports)
        .scissors(&scissors);
    let (depth_bias_enable, depth_bias_constant_factor, depth_bias_slope_factor) =
        depth_bias_parameters(state.depth_bias);
    let rasterization_state = vk::PipelineRasterizationStateCreateInfo::default()
        .depth_clamp_enable(false)
        .rasterizer_discard_enable(false)
        .polygon_mode(vk::PolygonMode::FILL)
        .line_width(1.0)
        .cull_mode(match state.cull {
            LegacyCullMode::Disabled => vk::CullModeFlags::NONE,
            LegacyCullMode::BackFace => vk::CullModeFlags::BACK,
            LegacyCullMode::FrontFace => vk::CullModeFlags::FRONT,
        })
        .front_face(vk::FrontFace::CLOCKWISE)
        .depth_bias_enable(depth_bias_enable)
        .depth_bias_constant_factor(depth_bias_constant_factor)
        .depth_bias_slope_factor(depth_bias_slope_factor)
        .depth_bias_clamp(0.0);
    let multisample_state = vk::PipelineMultisampleStateCreateInfo::default()
        .sample_shading_enable(false)
        .rasterization_samples(vk::SampleCountFlags::TYPE_1);
    let states = state.depth_and_blend_states();
    let depth_stencil_state = vk::PipelineDepthStencilStateCreateInfo::default()
        .depth_test_enable(states[7] != 0)
        .depth_write_enable(states[14] != 0)
        .depth_compare_op(vk::CompareOp::LESS_OR_EQUAL)
        .depth_bounds_test_enable(false)
        .stencil_test_enable(false);
    let blend_factor = |factor| match factor {
        1 => vk::BlendFactor::ZERO,
        2 => vk::BlendFactor::ONE,
        3 => vk::BlendFactor::SRC_COLOR,
        5 => vk::BlendFactor::SRC_ALPHA,
        6 => vk::BlendFactor::ONE_MINUS_SRC_ALPHA,
        9 => vk::BlendFactor::DST_COLOR,
        _ => panic!("Ngi32.dll RVA 0x8680: unsupported D3DBLEND {factor}"),
    };
    let src_color_blend_factor = blend_factor(states[19]);
    let dst_color_blend_factor = blend_factor(states[20]);
    let color_blend_attachment = vk::PipelineColorBlendAttachmentState::default()
        .color_write_mask(
            vk::ColorComponentFlags::R
                | vk::ColorComponentFlags::G
                | vk::ColorComponentFlags::B
                | vk::ColorComponentFlags::A,
        )
        .blend_enable(states[27] != 0)
        .src_color_blend_factor(src_color_blend_factor)
        .dst_color_blend_factor(dst_color_blend_factor)
        .color_blend_op(vk::BlendOp::ADD)
        .src_alpha_blend_factor(src_color_blend_factor)
        .dst_alpha_blend_factor(dst_color_blend_factor)
        .alpha_blend_op(vk::BlendOp::ADD);
    let color_blend_attachments = [color_blend_attachment];
    let color_blend_state = vk::PipelineColorBlendStateCreateInfo::default()
        .logic_op_enable(false)
        .attachments(&color_blend_attachments);
    let dynamic_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
    let dynamic_state =
        vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic_states);
    let create_info = vk::GraphicsPipelineCreateInfo::default()
        .stages(&shader_stages)
        .vertex_input_state(&vertex_input_state)
        .input_assembly_state(&input_assembly_state)
        .viewport_state(&viewport_state)
        .rasterization_state(&rasterization_state)
        .multisample_state(&multisample_state)
        .depth_stencil_state(&depth_stencil_state)
        .color_blend_state(&color_blend_state)
        .dynamic_state(&dynamic_state)
        .layout(pipeline_layout)
        .render_pass(render_pass)
        .subpass(0);
    let create_infos = [create_info];
    // SAFETY: Pipeline creation references only stack-owned descriptions and live render-pass/layout handles.
    let pipeline_result = unsafe {
        device
            .device()
            .create_graphics_pipelines(pipeline_cache, &create_infos, None)
    };
    // SAFETY: The shader modules were created above on this live logical device and are no longer needed after pipeline creation.
    unsafe {
        device.device().destroy_shader_module(vertex_shader, None);
        device.device().destroy_shader_module(fragment_shader, None);
    }
    let pipelines =
        pipeline_result.map_err(|(_, error)| VulkanSmokeRendererError::VulkanOperation {
            context: "vkCreateGraphicsPipelines",
            result: error,
        })?;
    Ok(pipelines[0])
}

fn create_shader_module(
    device: &VulkanLogicalDeviceProbe,
    words: &[u32],
    stage: &'static str,
) -> Result<vk::ShaderModule, VulkanSmokeRendererError> {
    let create_info = vk::ShaderModuleCreateInfo::default().code(words);
    // SAFETY: The SPIR-V slice points to static checked-in words and lives for the duration of the call.
    unsafe { device.device().create_shader_module(&create_info, None) }.map_err(|error| {
        VulkanSmokeRendererError::VulkanOperation {
            context: if stage == "vertex" {
                "vkCreateShaderModule(vertex)"
            } else {
                "vkCreateShaderModule(fragment)"
            },
            result: error,
        }
    })
}

fn create_framebuffer(
    device: &VulkanLogicalDeviceProbe,
    render_pass: vk::RenderPass,
    image_view: vk::ImageView,
    depth_view: vk::ImageView,
    extent: (u32, u32),
) -> Result<vk::Framebuffer, VulkanSmokeRendererError> {
    let attachments = [image_view, depth_view];
    let create_info = vk::FramebufferCreateInfo::default()
        .render_pass(render_pass)
        .attachments(&attachments)
        .width(extent.0)
        .height(extent.1)
        .layers(1);
    // SAFETY: The framebuffer references a live image view and render pass owned by this logical device.
    unsafe { device.device().create_framebuffer(&create_info, None) }.map_err(|error| {
        VulkanSmokeRendererError::VulkanOperation {
            context: "vkCreateFramebuffer",
            result: error,
        }
    })
}

fn allocate_command_buffers(
    device: &VulkanLogicalDeviceProbe,
    command_pool: vk::CommandPool,
    count: u32,
) -> Result<Vec<vk::CommandBuffer>, VulkanSmokeRendererError> {
    let allocate_info = vk::CommandBufferAllocateInfo::default()
        .command_pool(command_pool)
        .level(vk::CommandBufferLevel::PRIMARY)
        .command_buffer_count(count);
    // SAFETY: The command pool belongs to this live logical device and the allocation info is stack-owned.
    unsafe { device.device().allocate_command_buffers(&allocate_info) }.map_err(|error| {
        VulkanSmokeRendererError::VulkanOperation {
            context: "vkAllocateCommandBuffers",
            result: error,
        }
    })
}

pub(super) fn destroy_swapchain_resources(
    device: &VulkanLogicalDeviceProbe,
    resources: VulkanSwapchainResources,
) {
    drop(resources.reflection);
    // SAFETY: All handles belong to this live logical device and are destroyed during renderer teardown/recreation.
    unsafe {
        for pipeline in resources.pipelines.into_values() {
            device.device().destroy_pipeline(pipeline, None);
        }
        device
            .device()
            .destroy_pipeline_layout(resources.pipeline_layout, None);
        device.device().destroy_sampler(resources.sampler, None);
        device
            .device()
            .destroy_descriptor_pool(resources.descriptor_pool, None);
        device
            .device()
            .destroy_descriptor_set_layout(resources.descriptor_set_layout, None);
        device
            .device()
            .destroy_buffer(resources.frame_uniform_buffer.buffer, None);
        device
            .device()
            .free_memory(resources.frame_uniform_buffer.memory, None);
        device
            .device()
            .destroy_buffer(resources.material_specular_buffer.buffer, None);
        device
            .device()
            .free_memory(resources.material_specular_buffer.memory, None);
        device
            .device()
            .destroy_buffer(resources.point_light_buffer.buffer, None);
        device
            .device()
            .free_memory(resources.point_light_buffer.memory, None);
    }
}

fn destroy_partial_swapchain_resources(
    device: &VulkanLogicalDeviceProbe,
    partial: PartialSwapchainResources,
) {
    drop(partial.reflection);
    // SAFETY: All handles in the partial bundle belong to this live logical device and are destroyed on setup failure.
    unsafe {
        for pipeline in partial.pipelines.into_values() {
            device.device().destroy_pipeline(pipeline, None);
        }
        if let Some(pipeline_layout) = partial.pipeline_layout {
            device
                .device()
                .destroy_pipeline_layout(pipeline_layout, None);
        }
        if let Some(sampler) = partial.sampler {
            device.device().destroy_sampler(sampler, None);
        }
        if let Some(descriptor_pool) = partial.descriptor_pool {
            device
                .device()
                .destroy_descriptor_pool(descriptor_pool, None);
        }
        if let Some(descriptor_set_layout) = partial.descriptor_set_layout {
            device
                .device()
                .destroy_descriptor_set_layout(descriptor_set_layout, None);
        }
        if let Some(buffer) = partial.frame_uniform_buffer {
            device.device().destroy_buffer(buffer.buffer, None);
            device.device().free_memory(buffer.memory, None);
        }
        if let Some(buffer) = partial.material_specular_buffer {
            device.device().destroy_buffer(buffer.buffer, None);
            device.device().free_memory(buffer.memory, None);
        }
        if let Some(buffer) = partial.point_light_buffer {
            device.device().destroy_buffer(buffer.buffer, None);
            device.device().free_memory(buffer.memory, None);
        }
    }
}

#[derive(Default)]
struct PartialBackBuffer {
    color: Option<VulkanAllocatedImage>,
    depth: Option<VulkanDepthAttachment>,
    render_pass: Option<vk::RenderPass>,
    framebuffer: Option<vk::Framebuffer>,
    readback: Option<VulkanAllocatedBuffer>,
    scene_command_buffers: Vec<vk::CommandBuffer>,
}

fn destroy_partial_back_buffer(
    device: &VulkanLogicalDeviceProbe,
    command_pool: vk::CommandPool,
    partial: PartialBackBuffer,
) {
    // SAFETY: Every handle was created on this live device and no submitted
    // command buffer references it: the caller idles the device first.
    unsafe {
        if !partial.scene_command_buffers.is_empty() {
            device
                .device()
                .free_command_buffers(command_pool, &partial.scene_command_buffers);
        }
        if let Some(framebuffer) = partial.framebuffer {
            device.device().destroy_framebuffer(framebuffer, None);
        }
        if let Some(render_pass) = partial.render_pass {
            device.device().destroy_render_pass(render_pass, None);
        }
    }
    if let Some(readback) = partial.readback {
        destroy_allocated_buffer(device, &readback);
    }
    if let Some(depth) = partial.depth {
        destroy_depth_attachment(device, &depth);
    }
    if let Some(color) = partial.color {
        destroy_allocated_image(device, &color);
    }
}

/// Creates the Ngi32 back buffer (colour + Z-buffer), the main render pass and
/// framebuffer, the readback buffer and one scene command buffer per frame slot.
///
/// The back buffer has the swapchain format, so `vkCmdCopyImage` into the
/// swapchain image is a bit copy. It is cleared once here (colour 0, Z 1.0).
pub(super) fn create_back_buffer(
    instance: &VulkanInstanceProbe,
    device: &VulkanLogicalDeviceProbe,
    command_pool: vk::CommandPool,
    format: i32,
    extent: (u32, u32),
    depth_request: DepthStencilSupport,
) -> Result<VulkanBackBuffer, VulkanSmokeRendererError> {
    let mut partial = PartialBackBuffer::default();
    let result = (|| {
        partial.color = Some(create_back_buffer_image(instance, device, format, extent)?);
        partial.depth = Some(create_depth_attachment(
            instance,
            device,
            extent,
            depth_request,
        )?);
        let color_view = partial.color.as_ref().expect("back buffer exists").view;
        let depth = partial.depth.as_ref().expect("Z-buffer exists");
        let (depth_view, depth_format) = (depth.image.view, depth.format);
        // The main pass loads colour and Z: D3D surfaces keep their contents,
        // and only the Ngi32 Clear changes the Z-buffer.
        let render_pass = create_render_pass(device, format, depth_format, true)?;
        partial.render_pass = Some(render_pass);
        partial.framebuffer = Some(create_framebuffer(
            device,
            render_pass,
            color_view,
            depth_view,
            extent,
        )?);
        let byte_len = usize::try_from(extent.0)
            .ok()
            .and_then(|width| {
                usize::try_from(extent.1)
                    .ok()
                    .and_then(|height| width.checked_mul(height))
            })
            .and_then(|pixels| pixels.checked_mul(4))
            .ok_or(VulkanSmokeRendererError::InvalidStaticMesh {
                context: "back-buffer readback byte length",
            })?;
        partial.readback = Some(create_readback_buffer(instance, device, byte_len)?);
        partial.scene_command_buffers = allocate_command_buffers(
            device,
            command_pool,
            u32::try_from(VULKAN_FRAME_SLOT_COUNT).unwrap_or(u32::MAX),
        )?;
        initialize_back_buffer(
            device,
            command_pool,
            format,
            depth_format,
            partial.framebuffer.expect("framebuffer exists"),
            extent,
        )
    })();
    if let Err(error) = result {
        destroy_partial_back_buffer(device, command_pool, partial);
        return Err(error);
    }
    Ok(VulkanBackBuffer {
        color: partial.color.expect("back buffer exists"),
        format,
        depth: partial.depth.expect("Z-buffer exists"),
        render_pass: partial.render_pass.expect("render pass exists"),
        framebuffer: partial.framebuffer.expect("framebuffer exists"),
        readback: partial.readback.expect("readback buffer exists"),
        scene_command_buffers: partial.scene_command_buffers,
    })
}

pub(super) fn destroy_back_buffer(
    device: &VulkanLogicalDeviceProbe,
    command_pool: vk::CommandPool,
    back_buffer: VulkanBackBuffer,
) {
    destroy_partial_back_buffer(
        device,
        command_pool,
        PartialBackBuffer {
            color: Some(back_buffer.color),
            depth: Some(back_buffer.depth),
            render_pass: Some(back_buffer.render_pass),
            framebuffer: Some(back_buffer.framebuffer),
            readback: Some(back_buffer.readback),
            scene_command_buffers: back_buffer.scene_command_buffers,
        },
    );
}

fn create_back_buffer_image(
    instance: &VulkanInstanceProbe,
    device: &VulkanLogicalDeviceProbe,
    format: i32,
    extent: (u32, u32),
) -> Result<VulkanAllocatedImage, VulkanSmokeRendererError> {
    let format = vk::Format::from_raw(format);
    let image_info = vk::ImageCreateInfo::default()
        .image_type(vk::ImageType::TYPE_2D)
        .format(format)
        .extent(vk::Extent3D {
            width: extent.0,
            height: extent.1,
            depth: 1,
        })
        .mip_levels(1)
        .array_layers(1)
        .samples(vk::SampleCountFlags::TYPE_1)
        .tiling(vk::ImageTiling::OPTIMAL)
        .usage(
            vk::ImageUsageFlags::COLOR_ATTACHMENT
                | vk::ImageUsageFlags::TRANSFER_SRC
                | vk::ImageUsageFlags::TRANSFER_DST,
        )
        .sharing_mode(vk::SharingMode::EXCLUSIVE)
        .initial_layout(vk::ImageLayout::UNDEFINED);
    // SAFETY: The creation info is stack-owned and uses the live non-zero drawable extent.
    let image = unsafe { device.device().create_image(&image_info, None) }.map_err(|result| {
        VulkanSmokeRendererError::VulkanOperation {
            context: "vkCreateImage(back buffer)",
            result,
        }
    })?;
    // SAFETY: The newly created image belongs to this device.
    let requirements = unsafe { device.device().get_image_memory_requirements(image) };
    let Some(memory_type_index) = super::resources::find_memory_type(
        instance,
        device.physical_device(),
        requirements.memory_type_bits,
        vk::MemoryPropertyFlags::DEVICE_LOCAL,
    ) else {
        // SAFETY: The unbound image is rolled back on its owning device.
        unsafe { device.device().destroy_image(image, None) };
        return Err(VulkanSmokeRendererError::MissingMemoryType {
            context: "back buffer",
        });
    };
    let allocation = vk::MemoryAllocateInfo::default()
        .allocation_size(requirements.size)
        .memory_type_index(memory_type_index);
    // SAFETY: Allocation parameters are derived from this image's requirements.
    let memory = match unsafe { device.device().allocate_memory(&allocation, None) } {
        Ok(memory) => memory,
        Err(result) => {
            // SAFETY: The unbound image is rolled back on allocation failure.
            unsafe { device.device().destroy_image(image, None) };
            return Err(VulkanSmokeRendererError::VulkanOperation {
                context: "vkAllocateMemory(back buffer)",
                result,
            });
        }
    };
    let mut allocated = VulkanAllocatedImage {
        image,
        memory,
        view: vk::ImageView::null(),
        width: extent.0,
        height: extent.1,
        mip_levels: 1,
    };
    // SAFETY: The allocation satisfies this image's queried requirements.
    if let Err(result) = unsafe { device.device().bind_image_memory(image, memory, 0) } {
        destroy_allocated_image(device, &allocated);
        return Err(VulkanSmokeRendererError::VulkanOperation {
            context: "vkBindImageMemory(back buffer)",
            result,
        });
    }
    let view_info = vk::ImageViewCreateInfo::default()
        .image(image)
        .view_type(vk::ImageViewType::TYPE_2D)
        .format(format)
        .subresource_range(color_subresource_range(1));
    // SAFETY: The image is bound and the view covers its single colour subresource.
    match unsafe { device.device().create_image_view(&view_info, None) } {
        Ok(view) => allocated.view = view,
        Err(result) => {
            destroy_allocated_image(device, &allocated);
            return Err(VulkanSmokeRendererError::VulkanOperation {
                context: "vkCreateImageView(back buffer)",
                result,
            });
        }
    }
    Ok(allocated)
}

/// Gives a new back buffer defined contents: colour 0 and Z 1.0, and leaves
/// it in the attachment layouts that the main render pass expects.
fn initialize_back_buffer(
    device: &VulkanLogicalDeviceProbe,
    command_pool: vk::CommandPool,
    format: i32,
    depth_format: vk::Format,
    framebuffer: vk::Framebuffer,
    extent: (u32, u32),
) -> Result<(), VulkanSmokeRendererError> {
    // A clearing pass compatible with the main pass, used once. Its CLEAR
    // load ops need no transfer usage on the Z-buffer, and its final layouts
    // are the attachment layouts.
    let render_pass = create_render_pass(device, format, depth_format, false)?;
    let command_buffer = match allocate_command_buffers(device, command_pool, 1) {
        Ok(command_buffers) => command_buffers[0],
        Err(error) => {
            // SAFETY: The render pass was created above and is not referenced by any command.
            unsafe { device.device().destroy_render_pass(render_pass, None) };
            return Err(error);
        }
    };
    let clear_values = [
        vk::ClearValue {
            color: vk::ClearColorValue {
                float32: [0.0, 0.0, 0.0, 0.0],
            },
        },
        vk::ClearValue {
            depth_stencil: vk::ClearDepthStencilValue {
                depth: 1.0,
                stencil: 0,
            },
        },
    ];
    let render_pass_info = vk::RenderPassBeginInfo::default()
        .render_pass(render_pass)
        .framebuffer(framebuffer)
        .render_area(vk::Rect2D {
            offset: vk::Offset2D { x: 0, y: 0 },
            extent: vk::Extent2D {
                width: extent.0,
                height: extent.1,
            },
        })
        .clear_values(&clear_values);
    let begin =
        vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
    let command_buffers = [command_buffer];
    let submit = [vk::SubmitInfo::default().command_buffers(&command_buffers)];
    // SAFETY: The command buffer is freshly allocated from the live pool, the
    // framebuffer is compatible with the render pass, and the queue is idled
    // before the command buffer and render pass are released.
    let result = unsafe {
        device
            .device()
            .begin_command_buffer(command_buffer, &begin)
            .and_then(|()| {
                device.device().cmd_begin_render_pass(
                    command_buffer,
                    &render_pass_info,
                    vk::SubpassContents::INLINE,
                );
                device.device().cmd_end_render_pass(command_buffer);
                device.device().end_command_buffer(command_buffer)
            })
            .and_then(|()| {
                device
                    .device()
                    .queue_submit(device.graphics_queue(), &submit, vk::Fence::null())
            })
            .and_then(|()| device.device().queue_wait_idle(device.graphics_queue()))
    };
    // SAFETY: Submission completed or failed synchronously; neither object is in use.
    unsafe {
        device
            .device()
            .free_command_buffers(command_pool, &command_buffers);
        device.device().destroy_render_pass(render_pass, None);
    }
    result.map_err(|result| VulkanSmokeRendererError::VulkanOperation {
        context: "vkQueueSubmit/WaitIdle(back buffer clear)",
        result,
    })
}

/// Creates the per-image objects of a live swapchain: its images, one
/// render-finished semaphore and one present command buffer per image.
pub(super) fn create_swapchain_images(
    device: &VulkanLogicalDeviceProbe,
    swapchain: &VulkanSwapchainProbe,
    command_pool: vk::CommandPool,
) -> Result<VulkanSwapchainImages, VulkanSmokeRendererError> {
    // SAFETY: The swapchain is live and owned by this renderer for the duration of the query.
    let images = unsafe {
        swapchain
            .loader()
            .get_swapchain_images(swapchain.swapchain())
    }
    .map_err(|error| VulkanSmokeRendererError::VulkanOperation {
        context: "vkGetSwapchainImagesKHR",
        result: error,
    })?;
    let mut owned = VulkanSwapchainImages {
        initialized: vec![false; images.len()],
        images,
        render_finished: Vec::new(),
        command_buffers: Vec::new(),
    };
    let semaphore_info = vk::SemaphoreCreateInfo::default();
    for _ in 0..owned.images.len() {
        // SAFETY: The semaphore belongs to this live logical device and is
        // destroyed with the swapchain images.
        match unsafe { device.device().create_semaphore(&semaphore_info, None) } {
            Ok(semaphore) => owned.render_finished.push(semaphore),
            Err(result) => {
                destroy_swapchain_images(device, command_pool, owned);
                return Err(VulkanSmokeRendererError::VulkanOperation {
                    context: "vkCreateSemaphore(render_finished)",
                    result,
                });
            }
        }
    }
    match allocate_command_buffers(
        device,
        command_pool,
        u32::try_from(owned.images.len()).unwrap_or(u32::MAX),
    ) {
        Ok(command_buffers) => owned.command_buffers = command_buffers,
        Err(error) => {
            destroy_swapchain_images(device, command_pool, owned);
            return Err(error);
        }
    }
    Ok(owned)
}

pub(super) fn destroy_swapchain_images(
    device: &VulkanLogicalDeviceProbe,
    command_pool: vk::CommandPool,
    images: VulkanSwapchainImages,
) {
    // SAFETY: The caller idles the device before replacing the swapchain, so
    // no submitted command buffer or semaphore operation is pending.
    unsafe {
        if !images.command_buffers.is_empty() {
            device
                .device()
                .free_command_buffers(command_pool, &images.command_buffers);
        }
        for semaphore in images.render_finished {
            device.device().destroy_semaphore(semaphore, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{depth_bias_parameters, draw_viewport};
    use fparkan_render::LegacyDepthBias;

    #[test]
    fn projected_decal_bias_parameters_use_empirical_vulkan_factors() {
        assert_eq!(
            depth_bias_parameters(LegacyDepthBias::Disabled),
            (false, 0.0, 0.0)
        );
        assert_eq!(
            depth_bias_parameters(LegacyDepthBias::ProjectedDecal),
            (true, -1.0, 0.0)
        );
    }

    #[test]
    fn world_viewport_depth_keeps_distant_geometry_in_front_of_screen_sun() {
        let projection = fparkan_render::LegacyD3d7Projection {
            viewport: [0, 0, 1280, 1024],
            near_plane: 0.5,
            far_plane: 700.0,
            field_of_view_radians: 1.04,
        }
        .try_direct3d7_projection_row_major()
        .expect("native projection");
        for mode in [0.0, 1.0, 2.0, 3.0, 16.0, 17.0] {
            let viewport = draw_viewport((1280, 1024), mode);
            assert_eq!([viewport.x, viewport.y], [0.5, 0.5]);
            assert_eq!([viewport.width, viewport.height], [1280.0, 1024.0]);
            assert_eq!([viewport.min_depth, viewport.max_depth], [0.1, 0.99]);
            for distance in [0.5, 100.0, 350.0, 600.0, 700.0] {
                let clip_z = distance * projection[10] + projection[14];
                let clip_w = distance * projection[11];
                let depth = viewport.min_depth
                    + (viewport.max_depth - viewport.min_depth) * (clip_z / clip_w);
                assert!(
                    depth < 0.999,
                    "mode {mode}, distance {distance}, depth {depth}"
                );
            }
        }
        for mode in [4.0, 5.0, 6.0, 7.0, 9.0] {
            let viewport = draw_viewport((640, 480), mode);
            assert_eq!([viewport.x, viewport.y], [0.5, 0.5]);
            assert_eq!([viewport.min_depth, viewport.max_depth], [0.0, 1.0]);
        }
    }
}
