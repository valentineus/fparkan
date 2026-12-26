//! Chassis behavior flags shared by autonomous and player control.
use crate::{Engine, EngineError, MissionObjectDraft};
use fparkan_assets::{decode_chassis_flags, ChassisFlags};
use fparkan_resource::{resource_name, CachedResourceRepository, ResourceRepository};
use std::collections::BTreeMap;

/// The TBL name passed to CreateManManager by the native owner.
pub(super) struct ManualProfileSource {
    table: Vec<u8>,
}

impl ManualProfileSource {
    pub(super) fn table_name(&self) -> &[u8] {
        if self.table.is_empty() {
            b"m1.tbl"
        } else {
            &self.table
        }
    }
}

/// AniMesh.dll RVA 0x33d1..0x3520. Class 3 supplies two empty names.
/// Class 4 passes the root registry pair at +0x180 and +0x1a0.
pub(super) fn manual_profile_source(
    resources: &CachedResourceRepository,
    draft: &MissionObjectDraft,
    class: Option<crate::MissionControlClassProjection>,
) -> Result<Option<ManualProfileSource>, EngineError> {
    use crate::MissionControlClassSource;
    let Some(class) = class else { return Ok(None) };
    let table = match (class.class_id, class.source) {
        (3, MissionControlClassSource::UnitDatHighBit { .. }) => Vec::new(),
        (4, MissionControlClassSource::RootPrototypeFourCc { source_type })
            if source_type == crate::CONTROL_CLASS_SOURCE_BTLU =>
        {
            let refs = root_references(resources, draft)
                .map_err(|message| EngineError::ManualProfileSource { message })?;
            let pair = refs
                .get(6)
                .ok_or_else(|| EngineError::ManualProfileSource {
                    message: "root registry has no seventh resource pair".into(),
                })?;
            let end = pair
                .resource_raw
                .iter()
                .position(|&byte| byte == 0)
                .ok_or_else(|| EngineError::ManualProfileSource {
                    message: "root TBL name has no terminator".into(),
                })?;
            pair.resource_raw[..end].to_vec()
        }
        _ => return Ok(None),
    };
    Ok(Some(ManualProfileSource { table }))
}

fn root_references(
    resources: &CachedResourceRepository,
    draft: &MissionObjectDraft,
) -> Result<Vec<fparkan_prototype::ObjectRefRecord>, String> {
    let root = draft
        .unit_components
        .first()
        .ok_or("missing root component")?;
    let archive =
        crate::bounded_ascii_c_string(&root.archive_raw).ok_or("invalid root archive name")?;
    let path =
        crate::normalize_engine_path("chassis archive", &archive).map_err(|e| e.to_string())?;
    let archive = resources.open_archive(&path).map_err(|e| e.to_string())?;
    let name =
        crate::bounded_ascii_c_string(&root.resource_raw).ok_or("invalid root entry name")?;
    let entry = resources
        .find(archive, &resource_name(name.as_bytes()))
        .map_err(|e| e.to_string())?
        .ok_or("missing root registry entry")?;
    let bytes = resources.read(entry).map_err(|e| e.to_string())?;
    fparkan_prototype::decode_registry_entry(bytes.as_slice()).map_err(|e| e.to_string())
}

pub(super) fn load_flags(
    resources: &CachedResourceRepository,
    drafts: &[MissionObjectDraft],
) -> BTreeMap<u32, ChassisFlags> {
    drafts
        .iter()
        .filter(|draft| {
            draft.unit_dat_header_flags.is_some_and(|class| {
                class & crate::autodemo::MOBILE_UNIT != 0
                    || class == crate::projectile::ANIMAL_UNIT_CLASS
            })
        })
        .filter_map(|draft| {
            draft
                .original_id
                .map(|id| (id.0, load_profile(resources, draft).unwrap_or_default()))
        })
        .collect()
}

pub(super) fn can_fly(
    resources: &CachedResourceRepository,
    draft: &MissionObjectDraft,
) -> Option<bool> {
    load_profile(resources, draft)?.can_fly
}

/// Returns whether a loaded draft has an explicit walking chassis profile.
pub fn loaded_walk_chassis(engine: &Engine, object_index: usize) -> bool {
    loaded_flags(engine, object_index).is_some_and(|flags| flags.walk_chassis == Some(true))
}

/// Returns whether a loaded draft has a tracked chassis profile.
pub fn loaded_tracked_chassis(engine: &Engine, object_index: usize) -> bool {
    const TRACKED_CHASSIS: u32 = 4;
    loaded_flags(engine, object_index)
        .is_some_and(|flags| flags.chassis_type == Some(TRACKED_CHASSIS))
}

fn loaded_flags(engine: &Engine, object_index: usize) -> Option<&ChassisFlags> {
    let mission = engine.loaded.as_ref()?;
    let id = mission.object_drafts.get(object_index)?.original_id?;
    mission.unit_chassis_flags.get(&id.0)
}

fn load_profile(
    resources: &CachedResourceRepository,
    draft: &MissionObjectDraft,
) -> Option<ChassisFlags> {
    let references = root_references(resources, draft).ok()?;
    // AniMesh supplies the sixth resource pair to CreateBehaviour.
    let profile = references.get(5)?;
    let archive = crate::bounded_ascii_c_string(&profile.archive_raw)?;
    let path = crate::normalize_engine_path("chassis profile archive", &archive).ok()?;
    let name = crate::bounded_ascii_c_string(&profile.resource_raw)?;
    let archive = resources.open_archive(&path).ok()?;
    let entry = resources
        .find(archive, &resource_name(name.as_bytes()))
        .ok()??;
    decode_chassis_flags(resources.read(entry).ok()?.as_slice()).ok()
}
