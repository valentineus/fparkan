use super::{
    solid_environment_texture, vulkan_texture_from_rgba_mips, world3d_system::EffectSlotBinding,
    PreparedEffectMaterial, VulkanStaticMaterial, VulkanStaticTexture,
};
use fparkan_assets::{load_effect_material_phase_records, load_effect_material_phases};
use fparkan_resource::CachedResourceRepository;
use fparkan_vfs::DirectoryVfs;
use std::{
    collections::{hash_map::Entry, HashMap},
    path::Path,
    sync::Arc,
};

/// Reuses archive reads and material selectors during a scene preparation pass.
pub(super) struct EffectMaterials {
    repository: CachedResourceRepository,
    materials: HashMap<String, PreparedEffectMaterial>,
    placeholder: Option<VulkanStaticTexture>,
    slots: Vec<EffectSlotBinding>,
}

impl EffectMaterials {
    pub(super) fn new(root: &Path) -> Self {
        Self {
            repository: CachedResourceRepository::new(Arc::new(DirectoryVfs::new(root))),
            materials: HashMap::new(),
            placeholder: Some(solid_environment_texture([255, 255, 255, 255])),
            slots: Vec::new(),
        }
    }

    pub(super) fn new_rgba(root: &Path) -> Self {
        Self {
            placeholder: None,
            ..Self::new(root)
        }
    }

    pub(super) fn take_slots(&mut self) -> Vec<EffectSlotBinding> {
        std::mem::take(&mut self.slots)
    }

    pub(super) fn prepare(
        &mut self,
        archive: &str,
        name: &str,
        materials: &mut Vec<VulkanStaticMaterial>,
    ) -> Result<&PreparedEffectMaterial, String> {
        let entry = match self.materials.entry(format!("{archive}/{name}")) {
            Entry::Occupied(entry) => return Ok(entry.into_mut()),
            Entry::Vacant(entry) => entry,
        };
        let key = entry.key();
        let (document, phases) = if let Some(placeholder) = self.placeholder.as_ref() {
            if !archive.eq_ignore_ascii_case("material.lib") {
                return Err(format!(
                    "Effect.dll RVA 0x6400: World3D reads Material.lib only, got {archive}"
                ));
            }
            let (document, phases) =
                load_effect_material_phase_records(&self.repository, archive, name)
                    .map_err(|error| format!("resolve FX MAT0 {key}: {error}"))?;
            (
                document,
                phases
                    .into_iter()
                    .map(|phase| (placeholder.clone(), phase))
                    .collect::<Vec<_>>(),
            )
        } else {
            let (document, phases) = load_effect_material_phases(&self.repository, archive, name)
                .map_err(|error| format!("resolve FX MAT0 {key}: {error}"))?;
            let phases = phases
                .into_iter()
                .map(|(mips, phase)| {
                    Ok((vulkan_texture_from_rgba_mips(mips, "FX material")?, phase))
                })
                .collect::<Result<Vec<_>, String>>()?;
            (document, phases)
        };
        let mut phase_material_indices = Vec::with_capacity(document.phases.len());
        let mut phase_uv_transforms = Vec::with_capacity(document.phases.len());
        let mut phase_native_flag_40 = Vec::with_capacity(document.phases.len());
        let mut phase_directional_rgb = Vec::with_capacity(document.phases.len());
        let mut phase_additive_rgb = Vec::with_capacity(document.phases.len());
        for (texture, phase) in phases {
            let index = materials.len();
            let material_index = u16::try_from(index).map_err(|_| {
                "FX effects exceed the available 16-bit material selector space".to_string()
            })?;
            materials.push(VulkanStaticMaterial {
                material_index,
                pipeline_category: phase.pipeline_category,
                texture,
                directional_rgb: phase.directional_rgb,
                additive_rgb: phase.additive_rgb,
                uv_transform: phase.page_uv_transform,
                detail_texture: Some(solid_environment_texture([128, 128, 128, 255])),
                overlay_texture: None,
                overlay_detail_texture: None,
                // FX descriptor opacity is carried by each frame's vertex alpha.
                // Keep MAT0 alpha at one so it does not multiply the opacity a
                // second time.
                diffuse_alpha: 1.0,
                overlay_diffuse_alpha: None,
                overlay_directional_rgb: None,
                overlay_additive_rgb: None,
                specular_rgb: phase.specular_rgb,
                specular_power: phase.power,
                overlay_specular_rgb: None,
                overlay_specular_power: None,
                detail_uv_transform: [0.0, 0.0, 1.0, 1.0],
                overlay_uv_transform: None,
                overlay_detail_uv_transform: None,
                unlit: true,
                sky_nebula_stars: false,
                lightmap_mode: false,
                sky_far_depth: false,
                screen_tl: false,
            });
            phase_material_indices.push(index);
            phase_uv_transforms.push(phase.page_uv_transform);
            phase_native_flag_40.push(phase.native_flag_40);
            phase_directional_rgb.push(phase.directional_rgb);
            phase_additive_rgb.push(phase.additive_rgb);
        }
        let prepared = PreparedEffectMaterial {
            initial_pipeline_category: materials[phase_material_indices[0]].pipeline_category,
            document,
            phase_material_indices,
            phase_uv_transforms,
            phase_native_flag_40,
            phase_directional_rgb,
            phase_additive_rgb,
        };
        if self.placeholder.is_some() {
            self.slots.push(EffectSlotBinding {
                name: name.as_bytes().to_vec(),
                document: prepared.document.clone(),
                phase_material_indices: prepared.phase_material_indices.clone(),
                phase_uv_transforms: prepared.phase_uv_transforms.clone(),
            });
        }
        Ok(entry.insert(prepared))
    }
}
