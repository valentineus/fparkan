#![allow(unsafe_code)]
//! The Vulkan images of Ngi32.dll texture objects: the texels a texture's
//! DirectDraw surface chain holds in the [`super::dx7::Dx7`] model (what
//! 0xf9b0 wrote between Lock and Unlock) become a sampled image in the
//! surface's own pixel format, so the shader samples the bits the original's
//! D3D device samples.

use ash::vk;
use fparkan_x87::ngi32::driver::SurfaceDesc;

use super::resources::{create_sampled_texture_image, VulkanAllocatedImage};
use super::{VulkanInstanceProbe, VulkanLogicalDeviceProbe, VulkanSmokeRendererError};

/// The DDPIXELFORMAT of the texture-format row 2 (565) of Ngi32's table
/// .data 0x34478: dwSize 0x20, DDPF_RGB, no FourCC, 16 bits, the R, G and B
/// masks, no alpha.
const PF_565: [u32; 8] = [0x20, 0x40, 0, 16, 0xf800, 0x7e0, 0x1f, 0];

/// The Vulkan image of one texture surface chain, keyed by the top level's
/// handle (texture +0x34).
pub(super) struct NgiImage {
    pub(super) image: VulkanAllocatedImage,
    /// The Unlock count of each level when the image was made.
    pub(super) unlocks: Vec<u32>,
}

/// The DDPIXELFORMAT of the texture-format row 4 (4444) of Ngi32's table
/// .data 0x34478: dwSize 0x20, DDPF_RGB | DDPF_ALPHAPIXELS, no FourCC, 16
/// bits, the R, G, B and alpha masks.
const PF_4444: [u32; 8] = [0x20, 0x41, 0, 16, 0xf00, 0xf0, 0xf, 0xf000];

/// The Vulkan format whose texels have the bits of a surface of the
/// DDPIXELFORMAT `pf`, and the component mapping of its image view.
///
/// 565 is `R5G6B5_UNORM_PACK16` with the identity mapping: bits 15..11
/// red, 10..5 green, 4..0 blue, as D3D's R5G6B5.
///
/// 4444 is `B4G4R4A4_UNORM_PACK16` with the mapping r = G, g = R, b = A,
/// a = B. D3D's A4R4G4B4 has alpha in bits 15..12, red in 11..8, green in
/// 7..4 and blue in 3..0; Vulkan's B4G4R4A4_PACK16 has B in 15..12, G in
/// 11..8, R in 7..4 and A in 3..0. So Vulkan's G holds D3D's red, R the
/// green, A the blue and B the alpha (texel 0xF123: A=F R=1 G=2 B=3 is
/// Vulkan B=F G=1 R=2 A=3). The mapping is per channel, so filtering is
/// unaffected. `B4G4R4A4_UNORM_PACK16` is in Vulkan 1.0's mandatory set
/// for sampled images with linear filtering; `A4R4G4B4_UNORM_PACK16`
/// (identity) needs Vulkan 1.3 or VK_EXT_4444_formats and is not used.
///
/// Every other format is an explicit error.
pub(super) fn ngi_vk_format(pf: &[u32; 8]) -> (vk::Format, vk::ComponentMapping) {
    if *pf == PF_565 {
        (
            vk::Format::R5G6B5_UNORM_PACK16,
            vk::ComponentMapping::default(),
        )
    } else if *pf == PF_4444 {
        (
            vk::Format::B4G4R4A4_UNORM_PACK16,
            vk::ComponentMapping {
                r: vk::ComponentSwizzle::G,
                g: vk::ComponentSwizzle::R,
                b: vk::ComponentSwizzle::A,
                a: vk::ComponentSwizzle::B,
            },
        )
    } else {
        panic!("Ngi32.dll RVA 0xfe93: texture format {pf:x?} has no Vulkan image")
    }
}

/// The texels of one level as tightly packed rows: the first
/// `pitch * height` bytes of the level's words in memory (little-endian)
/// order. The lPitch Lock gave (desc[4]) must be the width times the bytes
/// per texel: every captured Lock of a texture level has that pitch, and
/// the image upload takes the rows packed.
pub(super) fn ngi_level_bytes(desc: &SurfaceDesc, words: &[u32]) -> Vec<u8> {
    let (height, width, pitch, bits) = (desc[2], desc[3], desc[4], desc[21]);
    assert!(
        bits.is_multiple_of(8) && pitch == width * (bits / 8),
        "texture level of {width}x{height} at {bits} bits per texel: the pitch {pitch} is not \
         the packed row"
    );
    let bytes = pitch as usize * height as usize;
    assert!(
        words.len() * 4 >= bytes,
        "texture level of {width}x{height}: {} bytes of texels for {bytes}",
        words.len() * 4
    );
    words
        .iter()
        .flat_map(|word| word.to_le_bytes())
        .take(bytes)
        .collect()
}

/// The alpha of one Ngi32 texture level as the GPU samples it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NgiAlphaPlane {
    /// A 565 level: no alpha bits, every texel samples alpha 1.
    Opaque,
    /// A 4444 level: the alpha nibble (bits 15..12 of D3D's A4R4G4B4,
    /// 0..=15) of each texel, row-major, `width * height` entries.
    Nibbles {
        width: u32,
        height: u32,
        alpha: Vec<u8>,
    },
}

/// The alpha of the texels of one level (`desc` and the words the Dx7
/// model keeps for it): the bytes are the ones [`ngi_level_bytes`] gives
/// the image upload, so the plane holds the bits the shader samples. A
/// format other than 565 and 4444 panics as [`ngi_vk_format`] does.
pub(super) fn ngi_level_alpha(desc: &SurfaceDesc, words: &[u32]) -> NgiAlphaPlane {
    let pf: [u32; 8] = desc[18..26].try_into().expect("DDPIXELFORMAT of 8 dwords");
    if pf == PF_565 {
        NgiAlphaPlane::Opaque
    } else if pf == PF_4444 {
        let bytes = ngi_level_bytes(desc, words);
        let alpha = bytes.chunks_exact(2).map(|texel| texel[1] >> 4).collect();
        NgiAlphaPlane::Nibbles {
            width: desc[3],
            height: desc[2],
            alpha,
        }
    } else {
        panic!("Ngi32.dll RVA 0xfe93: texture format {pf:x?} has no Vulkan image")
    }
}

/// A sampled image of `format` from the texels of a surface chain, its
/// view with the component mapping `components`: `levels` are (width,
/// height, packed bytes) from the top level down, each level half the size
/// of the one above it (at least 1).
///
/// # Errors
///
/// Returns [`VulkanSmokeRendererError::InvalidStaticTexture`] when the
/// device cannot sample, filter or fill an optimal-tiling image of `format`
/// (mandatory for `R5G6B5_UNORM_PACK16` and `B4G4R4A4_UNORM_PACK16` in
/// Vulkan 1.1), and the Vulkan errors of the image creation and upload.
pub(super) fn create_ngi_texture_image(
    instance: &VulkanInstanceProbe,
    device: &VulkanLogicalDeviceProbe,
    command_pool: vk::CommandPool,
    levels: &[(u32, u32, &[u8])],
    format: vk::Format,
    components: vk::ComponentMapping,
) -> Result<VulkanAllocatedImage, VulkanSmokeRendererError> {
    let required = vk::FormatFeatureFlags::SAMPLED_IMAGE
        | vk::FormatFeatureFlags::SAMPLED_IMAGE_FILTER_LINEAR
        | vk::FormatFeatureFlags::TRANSFER_DST;
    // SAFETY: The physical device belongs to this live instance and the
    // query returns a value copy.
    let properties = unsafe {
        instance
            .instance
            .get_physical_device_format_properties(device.physical_device(), format)
    };
    if !properties.optimal_tiling_features.contains(required) {
        return Err(VulkanSmokeRendererError::InvalidStaticTexture {
            context: "the device cannot sample, filter or fill an optimal-tiling image of the \
                      Ngi32 texture format",
        });
    }
    let &(width, height, top) =
        levels
            .first()
            .ok_or(VulkanSmokeRendererError::InvalidStaticTexture {
                context: "an Ngi32 texture without levels",
            })?;
    let texels = u64::from(width) * u64::from(height);
    let texel_bytes = top.len() as u64 / texels.max(1);
    if texels == 0 || texel_bytes == 0 || texel_bytes * texels != top.len() as u64 {
        return Err(VulkanSmokeRendererError::InvalidStaticTexture {
            context: "the Ngi32 texture's top level is not whole texels",
        });
    }
    let mut bytes = Vec::new();
    for (i, &(w, h, level)) in levels.iter().enumerate() {
        let expected = ((width >> i).max(1), (height >> i).max(1));
        if (w, h) != expected || level.len() as u64 != u64::from(w) * u64::from(h) * texel_bytes {
            return Err(VulkanSmokeRendererError::InvalidStaticTexture {
                context: "an Ngi32 texture level is not half the size of the level above it",
            });
        }
        // Each level starts at a multiple of 4 bytes (vkCmdCopyBufferToImage
        // bufferOffset).
        bytes.resize(bytes.len().next_multiple_of(4), 0);
        bytes.extend_from_slice(level);
    }
    let mip_levels = u32::try_from(levels.len()).map_err(|_| {
        VulkanSmokeRendererError::InvalidStaticTexture {
            context: "an Ngi32 texture of too many levels",
        }
    })?;
    create_sampled_texture_image(
        instance,
        device,
        command_pool,
        &bytes,
        (width, height),
        mip_levels,
        format,
        texel_bytes,
        components,
    )
}

#[cfg(test)]
mod tests {
    use super::{ngi_level_alpha, ngi_level_bytes, ngi_vk_format, NgiAlphaPlane, PF_4444, PF_565};
    use ash::vk;
    use std::panic::{catch_unwind, AssertUnwindSafe};

    fn panic_text(run: impl FnOnce()) -> String {
        let payload = catch_unwind(AssertUnwindSafe(run)).expect_err("the call must panic");
        payload
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| {
                payload
                    .downcast_ref::<&str>()
                    .map(|text| (*text).to_string())
            })
            .unwrap_or_default()
    }

    #[test]
    fn pixel_formats_map_to_vulkan_formats() {
        let mapped = |pf: &[u32; 8]| {
            let (format, map) = ngi_vk_format(pf);
            (format, [map.r, map.g, map.b, map.a])
        };
        assert_eq!(
            mapped(&PF_565),
            (
                vk::Format::R5G6B5_UNORM_PACK16,
                [vk::ComponentSwizzle::IDENTITY; 4]
            )
        );
        // Row 4 (4444): D3D's A, R, G, B nibbles are Vulkan's B, G, R, A.
        assert_eq!(
            mapped(&PF_4444),
            (
                vk::Format::B4G4R4A4_UNORM_PACK16,
                [
                    vk::ComponentSwizzle::G,
                    vk::ComponentSwizzle::R,
                    vk::ComponentSwizzle::A,
                    vk::ComponentSwizzle::B,
                ]
            )
        );
        assert_eq!(PF_4444, [0x20, 0x41, 0, 16, 0xf00, 0xf0, 0xf, 0xf000]);
        // Row 6 (8888) is never chosen for a sourced texture.
        let text = panic_text(|| {
            let _ = ngi_vk_format(&[0x20, 0x41, 0, 32, 0x00ff_0000, 0xff00, 0xff, 0xff00_0000]);
        });
        assert!(
            text.starts_with("Ngi32.dll RVA 0xfe93: texture format")
                && text.contains("has no Vulkan image"),
            "{text}"
        );
    }

    fn level(width: u32, height: u32, pitch: u32) -> [u32; 31] {
        let mut desc = [0; 31];
        desc[0] = 0x7c;
        desc[2] = height;
        desc[3] = width;
        desc[4] = pitch;
        desc[18..26].copy_from_slice(&PF_565);
        desc
    }

    #[test]
    fn level_bytes_are_the_packed_rows_in_memory_order() {
        // 2x2 at 16 bits: two words, each two texels, low half first.
        assert_eq!(
            ngi_level_bytes(&level(2, 2, 4), &[0x2222_1111, 0x4444_3333]),
            [0x11, 0x11, 0x22, 0x22, 0x33, 0x33, 0x44, 0x44]
        );
        // 3x1: six bytes of the two words; the last word's high half is cut.
        assert_eq!(
            ngi_level_bytes(&level(3, 1, 6), &[0x2222_1111, 0x4444_3333]),
            [0x11, 0x11, 0x22, 0x22, 0x33, 0x33]
        );
        // A pitch that is not the packed row.
        let text = panic_text(|| {
            ngi_level_bytes(&level(2, 2, 8), &[0; 4]);
        });
        assert!(text.contains("the pitch 8 is not the packed row"), "{text}");
        // Fewer texels than the level.
        let text = panic_text(|| {
            ngi_level_bytes(&level(2, 2, 4), &[0]);
        });
        assert!(text.contains("4 bytes of texels for 8"), "{text}");
    }

    #[test]
    fn level_alpha_is_the_4444_alpha_nibble_or_opaque_565() {
        // 3x2 at 4444: texels 0xF123, 0x0ABC | 0x8000, 0x7FFF | 0x1000,
        // 0xE000, row-major in memory order (the low half of a word first).
        let mut desc = level(3, 2, 6);
        desc[18..26].copy_from_slice(&PF_4444);
        let words = [0x0abc_f123, 0x7fff_8000, 0xe000_1000];
        assert_eq!(
            ngi_level_alpha(&desc, &words),
            NgiAlphaPlane::Nibbles {
                width: 3,
                height: 2,
                alpha: vec![0xf, 0x0, 0x8, 0x7, 0x1, 0xe],
            }
        );
        // 565 has no alpha bits.
        assert_eq!(
            ngi_level_alpha(&level(2, 2, 4), &[0xffff_ffff; 2]),
            NgiAlphaPlane::Opaque
        );
        // The model's pitch is the packed row; another pitch panics as the
        // upload does.
        let mut wide = desc;
        wide[4] = 8;
        let text = panic_text(|| {
            ngi_level_alpha(&wide, &[0; 4]);
        });
        assert!(text.contains("the pitch 8 is not the packed row"), "{text}");
        // 8888 is not a sourced texture format.
        let mut other = level(1, 1, 4);
        other[18..26].copy_from_slice(&[0x20, 0x41, 0, 32, 0x00ff_0000, 0xff00, 0xff, 0xff00_0000]);
        let text = panic_text(|| {
            ngi_level_alpha(&other, &[0]);
        });
        assert!(text.contains("has no Vulkan image"), "{text}");
    }
}
