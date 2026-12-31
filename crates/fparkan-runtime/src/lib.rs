#![forbid(unsafe_code)]
//! Runtime orchestration for mission loading and world stepping.

use fparkan_assets::ClanBody;
use fparkan_assets::{
    decode_mission_land_path, decode_mission_payload, decode_nres_payload,
    derive_mission_land_paths, extend_graph_report_with_visual_dependencies,
    mission_script_bundle_bases, prepare_terrain_world, AssetError as AssetPreparationError,
    AssetId, AssetManager, BuildCategory, MissionAssetPlan, MissionDocument, MissionError,
    MissionTerrainPaths, NresError, PreparedComponentControl, PreparedControlEffectRow,
    PreparedControlEffectSection, PreparedControlNodeDataRow, PreparedControlNodeDataTable,
    PreparedControlResourcePair, PreparedControlTypedRecord, PreparedVisual, ResearchError,
    ResearchTrfDocument, TerrainFormatError, TerrainPreparationError, TerrainWorld, TmaProfile,
};
use fparkan_fx::{decode_fxid, FxOpcode, FXID_KIND};
use fparkan_msh::{node38_metadata, selected_slot, Group, Lod, NodeId};
use fparkan_path::{normalize_relative, NormalizedPath, PathError, PathPolicy};
use fparkan_prototype::{
    build_prototype_graph_report, resolve_prototype_all, unit_component_tree, PrototypeGraph,
    PrototypeGraphFailure, PrototypeGraphReport, PrototypeSource, UnitComponentRecord,
    UnitComponentTreeNode, PROTOTYPE_TYPE_EXTO, UNIT_DAT_BAS_PLACEMENT_FLAG,
};
use fparkan_resource::{
    resource_name, CachedResourceRepository, ResourceError, ResourceKey, ResourceRepository,
};
#[cfg(test)]
use fparkan_script::ScriptInitResolution;
use fparkan_script::{
    FormulaTable, Handler19InitInput, ScriptInitResolveError, ScriptInitWrite, ScriptInstruction,
    ScriptPackage, VarSet, VarSetDefault, VmHostCallbackCommand,
};
use fparkan_terrain::SurfaceQuery;
use fparkan_vfs::{Vfs, VfsError};
use fparkan_world::{
    construct_object, handle_by_original_id, new as new_world, register_object, set_transform,
    step, transform_state, InputSnapshot, ObjectDraft, ObjectHandle, OriginalObjectId,
    TransformState, World, WorldConfig, WorldSnapshot,
};
use std::collections::HashMap;
use std::num::NonZeroUsize;
use std::sync::Arc;

pub mod ai;
mod animal_migration;
mod attack_target;
mod autodemo;
#[cfg(test)]
mod autodemo_clock_schedules;
#[cfg(test)]
mod autodemo_trace;
mod behavior_clock;
mod behavior_profile;
use behavior_profile::prepare_behavior_profile_states;
mod basement_geometry;
mod boarding;
mod builder_supply;
mod building_door;
mod camouflage;
pub use basement_geometry::{
    mission_basement_footprint, mission_basement_footprints, place_constructed_basement,
    MissionBasementFootprint,
};
mod building_passage;
mod building_upgrade;
mod capture_barrier;
mod clan_ai_events;
mod clan_area_strength;
mod clan_build_limits;
mod clan_building_queries;
mod clan_capture_event;
mod clan_clock;
mod combat_report;
pub use combat_report::{CombatObject, CombatOccurrences, CombatReport};
pub mod control;
use control::camera::component_cockpit;
mod control_profile;
mod control_resources;
#[cfg(test)]
mod control_tests;
mod mobile_budget;
mod node_amount;
mod node_stage;
#[cfg(test)]
#[path = "../../../tools/oracle/compare.rs"]
mod oracle;
mod projectile_capacity;
#[cfg(test)]
#[path = "../../../tools/oracle/property.rs"]
mod property;
pub mod satellite_contacts;
mod scene_game;
#[cfg(test)]
mod settings_tests;
pub mod strategic_balance;
pub mod strategic_buildings;
pub mod strategic_map_readout;
pub mod strategic_orders;
pub mod strategic_roster;
pub mod strategic_toolbar;
pub mod strategic_view;
mod system_players;
mod system_rows;
pub mod warbot_stats;
pub use clan_clock::note_mission_pause_elapsed;
use control_profile::project_initial as project_control_owner_profile_fca0;
pub use control_profile::{ControlProfileReport, ControlProfileScalars};
pub use mobile_budget::MobileBudgetReport;
use node_amount::{
    apply_control_node_delta, distribute_control_node_amount, distribute_control_node_amount_inner,
};
use node_stage::{
    propagate_control_node_stage, propagate_control_node_stage_inner, update_control_node_stage,
};
mod clan_combat_groups;
mod clan_combat_strength;
mod clan_factory_schemes;
mod clan_minds;
mod clan_mining;
mod clan_problem_conditions;
mod clan_problem_priority;
mod clan_research;
mod clan_script_init;
mod clan_targeting;
mod construction;
mod construction_site;
mod debris_motion;
mod default_weapon_target;
pub use debris_motion::DebrisMotion;
mod destruction;
pub use destruction::self_destruct::{arm_warbot_self_destruct, warbot_self_destruct_armed};
pub use destruction::{
    collect_unit_destruction_effects, take_unit_destruction_effects,
    unit_destruction_effect_sources, DestroyedMesh, UnitDestructionEffect,
};
pub mod cockpit_altimeter;
pub mod cockpit_indicators;
pub mod cockpit_instruments;
pub mod cockpit_speedometer;
mod flight_altitude;
mod ground_support;
mod laboratory;
#[path = "terrain/landscape_event.rs"]
pub mod landscape_event;
use behavior_clock::next_crt_rand;
mod mesh_collision;
mod mining;
pub use laboratory::LaboratoryReport;
mod hero_look;
mod hero_walk;
mod main_teleport;
mod manual_chassis;
mod manual_flight;
mod mission_events;
#[cfg(test)]
mod mission_result_tests;
mod ore_transport;
mod patrol_points;
mod player_gait;
mod player_motion;
mod unit_speed;
pub use patrol_points::PatrolPointReport;
pub use unit_speed::{UnitSpeedKind, UnitSpeedReport};
mod aim_convergence;
mod behavior;
mod factory_release;
pub mod iron3d;
mod player_status;
mod player_weapon;
mod production;
mod projectile;
mod projectile_damage;
mod projectile_flight;
mod projectile_parts;
mod projectile_shield;
pub mod radar;
#[cfg(test)]
mod unit_cost_tests;
mod weapon_deployment;
mod weapon_resupply;
mod world3d;
pub use projectile_shield::{
    collect_shield_impacts, shield_effect_sources, take_shield_impacts, ShieldImpact,
};
mod designer_attachments;
mod designer_chassis;
mod repair_system;
mod repair_zone;
mod research;
mod resource_distribution;
mod robot_designer;
mod route_motion;
mod route_obstacles;
mod route_traffic;
mod saved_factory_projects;
use resource_distribution::advance_behavior_distributor_tick;
mod script_host;
mod script_patrol;
mod script_time;
mod tread_animation;
pub use tread_animation::TreadAnimation;
mod turret_aim;
pub use turret_aim::{
    apply_autonomous_turret_pose, autonomous_turret_aim, has_turret_aim, TurretAim,
};
mod unit_chassis;
pub use unit_chassis::{loaded_tracked_chassis, loaded_walk_chassis};
mod unit_combat;
mod unit_motion;
pub use unit_motion::{loaded_mission_unit_motion_report, UnitMotionReport, UnitMotionSample};
mod unit_patrol;
mod unit_size_class;
mod unit_spawn;
mod walk_animation;
pub use walk_animation::WalkAnimation;
mod weapon_pose;
mod wheel_animation;
pub mod wizard;
pub use weapon_pose::{initial_component_node_times, WeaponPoseReport};
pub use wheel_animation::WheelAnimation;

pub use aim_convergence::{projectile_sight_target, turret_sight_points};
pub use autodemo::{autodemo_camera, AutoDemoCamera, AutoDemoReinforcement, AutoDemoView};
pub use boarding::bunker as bunker_control;
pub use boarding::{
    board_friendly_warbot, can_control_warbot_remotely, control_warbot_remotely,
    cycle_warbot_control, disembark_warbot, enter_vehicle, player_vehicle,
    remote_automatic_weapons, remote_warbot_control, select_boarding_target, warbot_control_mode,
    RemoteWarbotControl, VehicleEntry,
};
pub use building_door::{has_proximity_doors, sample_capture_doors, sample_proximity_doors};
pub use camouflage::toggle_camouflage;
pub use capture_barrier::sample_capture_barrier;
pub use designer_attachments::{edit_factory_socket, factory_socket_choices};
pub use designer_chassis::{factory_chassis_choices, prepare_factory_chassis};
pub use fparkan_assets::MissionAssets;
pub use mesh_collision::{query_building_segment_world, BuildingMeshHit, BuildingMeshNode};
pub use mining::deploy_mine;
use mission_events::MissionEvents;
pub use mission_events::{
    capture_building, capture_building_with_notice, capture_neutral_building,
    capture_neutral_warbot, MissionEventStop, MissionEventTick, MissionNotice,
};
pub use player_gait::{player_walk_camera_lift, PlayerFootstep};
pub use player_motion::{
    plan_player_motion, plan_player_motion_with_collision, PlayerMotion, PlayerMotionStep,
};
pub use player_status::{is_player_clan, player_status, PlayerStatus};
pub use player_weapon::{
    prepared_warbot_weapons, starting_player_weapons, PlayerWeaponWarning, PlayerWeapons,
    WeaponIndicator, WeaponLamp,
};
pub use production::{
    cancel_clan_factory_order, clan_factory_schemes, factory_panel_plants, factory_panel_project,
    factory_part_variants, factory_project_components, factory_project_root,
    factory_project_schemes, factory_saved_schemes, factory_schemes, order_clan_factory_scheme,
    order_factory_design, order_factory_robot, order_factory_scheme,
    remember_strategic_factory_project, start_clan_factory_batch, FactoryPanelPlant,
    FactoryPanelProject,
};
pub use projectile::{
    apply_projectile_contact, apply_projectile_hit, apply_projectile_impact,
    load_player_projectile, projectile_terrain_hit, projectile_unit_hit, PlayerProjectile,
    ProjectileAssets, ProjectileContact, ProjectileImpact, ProjectileNode,
};
pub use projectile_flight::{ProjectileFlightHit, ProjectileFlightStep};
pub use projectile_parts::{depleted_chassis_nodes, depleted_warbot_nodes};
pub use repair_system::toggle_self_repair;
pub use research::{at_research_laboratory, order_lab_research};
pub use robot_designer::{
    check_factory_design, edit_factory_project, factory_design_bytes, factory_design_parts,
    load_gameplay_mission, load_gameplay_mission_with_build_parts,
    load_gameplay_mission_with_scene, restore_factory_design, FactoryPartChange,
};
pub use saved_factory_projects::{
    begin_saved_factory_project, inspect_saved_factory_project, is_saved_factory_project_name,
    prepare_saved_factory_preview, register_saved_factory_project, PreparedSavedFactoryProject,
    SavedFactoryProject,
};
pub use unit_combat::{
    autonomous_firing_effect_phases, AutoDemoCombatEvent, AutoDemoProjectileType,
    FiringEffectInstance,
};
pub use unit_spawn::SpawnedUnit;

const MISSION_DECODED_PAYLOAD_CACHE_ENTRIES: usize = 256;
const MAX_MISSION_AI_RECORD_SLOTS: usize = 1_000_000;
const FALLBACK_SCRIPT_VARSET_PATH: &str = "MISSIONS/SCRIPTS/varset.var";
const INITIAL_BEHAVIOR_RNG_STATE: u32 = 1;
const HERO_UNIT_CLASS: u32 = 0x0102_0000;
const UNIT_DAT_CONTROL_CLASS_HIGH_BIT: u32 = 0x8000_0000;
const CONTROL_CLASS_SOURCE_BTLU: u32 = u32::from_le_bytes(*b"BTLU");
const CONTROL_CLASS_SOURCE_BULL: u32 = u32::from_le_bytes(*b"BULL");
const CONTROL_CLASS_SOURCE_WPNS: u32 = u32::from_le_bytes(*b"WPNS");
const CONTROL_CLASS_SOURCE_STAT: u32 = u32::from_le_bytes(*b"STAT");
// Canonical Unit DAT LoadAgent reaches FAC0 before a scale setter; defaults are unit scale.
const CONTROL_LOAD_FAC0_SCALE_BITS: [u32; 3] = [0x3f80_0000; 3];

/// Injectable engine services used by composition roots.
#[derive(Clone, Default)]
pub struct EngineServices {
    /// Resource filesystem.
    pub vfs: Option<Arc<dyn Vfs>>,
}

impl EngineServices {
    /// Creates services with a VFS.
    #[must_use]
    pub fn new(vfs: Arc<dyn Vfs>) -> Self {
        Self { vfs: Some(vfs) }
    }
}

/// Native mission mode used by the recovered host callback.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MissionMode {
    /// Native application mode 1, used by the selected `missions/single.*` path.
    SingleMission,
    /// Native application mode 3, selected by the main-menu idle timer.
    AutoDemo,
}

/// Mission request.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MissionRequest {
    /// Mission key/path.
    pub key: String,
    /// Explicit host mode; this is not inferred from the mission path.
    pub mode: MissionMode,
}

/// Explicit inputs supplied by the startup caller to the full mission loader.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MissionStartupInput {
    /// Caller-supplied queue clock used for the initial Behavior deadline.
    pub queue_time_ms: u32,
    /// Whether this startup creates the per-clan research tables.
    pub research_creation_gate: bool,
}

const INITIAL_SCRIPT_HOST_STATUS: u32 = 5;

/// Ordered mission property preserved for later runtime stages.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MissionObjectProperty {
    /// Raw property value words.
    pub raw_value: [u32; 4],
    /// Raw property name bytes.
    pub name_raw: Vec<u8>,
}

/// Mission-derived object draft preserved for Stage 3 viewer/player work.
#[derive(Clone, Debug, PartialEq)]
pub struct MissionObjectDraft {
    /// Original mission object id.
    pub original_id: Option<OriginalObjectId>,
    /// Raw mission resource reference.
    pub resource_name_raw: Vec<u8>,
    /// Raw word immediately after the mission resource reference. The native
    /// runtime uses it as an AI-selection index.
    pub raw_after_resource: u32,
    /// Raw identity/clan word from the mission.
    pub identity_or_clan_raw: u32,
    /// Raw word after the mission object's instance name. Native BAS
    /// placement uses its zero/nonzero state only when the Unit DAT header
    /// gate is set.
    pub raw_after_name: u32,
    /// Second word of the root Unit DAT header, when it was decoded. A direct
    /// prototype root has no Unit DAT header.
    pub unit_dat_header_flags: Option<u32>,
    /// Raw position vector.
    pub position: [f32; 3],
    /// Raw orientation vector.
    pub orientation_raw: [f32; 3],
    /// Raw scale vector.
    pub scale: [f32; 3],
    /// Prepared visuals reachable from this mission object.
    pub visual_ids: Vec<AssetId<PreparedVisual>>,
    /// Ordered mission properties.
    pub properties: Vec<MissionObjectProperty>,
    /// Ordered raw Unit DAT components that selected this mission root.
    ///
    /// The records preserve source provenance for future controller loading;
    /// their fields intentionally have no inferred Control/physics semantics.
    pub unit_components: Vec<UnitComponentRecord>,
}

/// A mission object registered with one clan's native Behavior distributor.
#[derive(Clone, Debug, PartialEq)]
pub struct BehaviorRegisteredObject {
    /// Stable identity from the source TMA object order.
    pub original_id: OriginalObjectId,
    /// Corresponding live Rust world object.
    pub handle: ObjectHandle,
    /// Raw DWORD that selects the `GetSuperAI` table slot.
    pub selector: u32,
    /// Class word recovered from the root Unit DAT header.
    pub class_flags: u32,
    /// Native share field at record offset `+0x04`.
    pub share: f32,
    /// Raw DWORDs at offsets `+0x08..+0x18`: fixed-share flag, power demand,
    /// power allocation, ore demand, and ore allocation. A native Add zeros them.
    pub native_tail: [u32; 5],
}

/// Native `CurrentOre`/`MaximumOre` state for one full Unit DAT mission object.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BehaviorOreState {
    /// Stable identity from the source TMA object order.
    pub original_id: OriginalObjectId,
    /// Corresponding live Rust world object.
    pub handle: ObjectHandle,
    /// Class word recovered from the root Unit DAT header.
    pub class_flags: u32,
    /// Raw bits of the `CurrentOre` float property.
    pub current_ore_bits: u32,
    /// Raw bits of the read-only `MaximumOre` float property.
    pub maximum_ore_bits: u32,
}

/// Behavior profile values loaded for one full Unit DAT mission object.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BehaviorProfileState {
    /// Stable identity from the source TMA object order.
    pub original_id: OriginalObjectId,
    /// Corresponding live Rust world object.
    pub handle: ObjectHandle,
    /// Class word recovered from the root Unit DAT header.
    pub class_flags: u32,
    /// Profile selected by the native class mapper; unknown classes use defaults.
    pub profile_entry: Option<&'static str>,
    /// Raw bits of `Transfer_Ore_OffBoard` after applying the profile.
    pub transfer_ore_off_board_bits: u32,
    /// Raw bits of `Transfer_Power_Out` after applying the profile.
    pub transfer_power_out_bits: u32,
    /// Applied `Go_SpeedPercent`, or the native constructor default of one.
    pub go_speed_percent_bits: u32,
}

/// Origin of a Control descriptor retained in the effective table projection.
#[derive(Clone, Debug, PartialEq)]
pub struct ControlDeviceRecordProvenance {
    /// Unit DAT component index that supplied the descriptor.
    pub unit_component_index: usize,
    /// Zero-based record index in that component's CTLD typed-record list.
    pub typed_record_index: usize,
    /// CTLD resource that supplied the descriptor.
    pub source: ResourceKey,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
struct Factory2StringPair {
    archive: String,
    name: String,
}

impl Factory2StringPair {
    fn empty() -> Self {
        Self {
            archive: String::new(),
            name: String::new(),
        }
    }

    fn matches_ascii_case(&self, other: &Self) -> bool {
        self.archive.eq_ignore_ascii_case(&other.archive)
            && self.name.eq_ignore_ascii_case(&other.name)
    }

    fn cache_key(&self) -> Self {
        Self {
            archive: self.archive.to_ascii_lowercase(),
            name: self.name.to_ascii_lowercase(),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Factory2PairOutcome {
    Value {
        device174_bits: Option<u32>,
        weapon_profile_fc: u32,
        weapon_motion_94_98: [u32; 2],
    },
    NativeMiss,
    Unrepresentable,
}

impl Factory2PairOutcome {
    // Control.dll RVA 0x296f0. At +0x297af the device copies the original BULL
    // profile read via selector 0x11, distinct from the mutable owner copy.
    fn from_projectile(root: &PreparedComponentControl, device174_bits: Option<u32>) -> Self {
        Self::Value {
            device174_bits,
            weapon_profile_fc: root.native_profile_words[24],
            // The original BULL interface returns the profile pointer in the
            // first output word and leaves the second, initialized to zero,
            // untouched. +0x297b1 tests word 21 as an integer.
            weapon_motion_94_98: [
                root.native_profile_words[7],
                if root.native_profile_words[21] != 0 {
                    0x3f80_0000
                } else {
                    0
                },
            ],
        }
    }
}

fn resolve_factory2_pair_from_assets<R: ResourceRepository>(
    asset_manager: &AssetManager<R>,
    vfs: &dyn Vfs,
    pair: &Factory2StringPair,
) -> Result<Factory2PairOutcome, AssetPreparationError> {
    if !pair.archive.eq_ignore_ascii_case("objects.rlb")
        || pair.name.is_empty()
        || pair
            .name
            .bytes()
            .any(|byte| matches!(byte, b'/' | b'\\' | b'.'))
        || normalize_relative(pair.name.as_bytes(), PathPolicy::StrictLegacy).is_err()
    {
        return Ok(Factory2PairOutcome::Unrepresentable);
    }

    let root_name = resource_name(pair.name.as_bytes());
    let prototypes =
        resolve_prototype_all(asset_manager.repository(), vfs, &root_name).map_err(|source| {
            AssetPreparationError::InvalidPrototype(format!(
                "factory-2 pair {}:{}: {source}",
                pair.archive, pair.name
            ))
        })?;
    if prototypes.is_empty() {
        return Ok(Factory2PairOutcome::NativeMiss);
    }
    let [prototype] = prototypes.as_slice() else {
        return Ok(Factory2PairOutcome::Unrepresentable);
    };
    if prototype.source != PrototypeSource::ObjectsRegistry
        || prototype.source_type != Some(CONTROL_CLASS_SOURCE_BULL)
        || !matches!(
            prototype.geometry,
            fparkan_prototype::PrototypeGeometry::Mesh(_)
        )
    {
        return Ok(Factory2PairOutcome::Unrepresentable);
    }

    let assets = asset_manager.prepare_mission_assets(&[0..1], &prototypes)?;
    let Some(controls) = assets.object_component_controls.first() else {
        return Ok(Factory2PairOutcome::Unrepresentable);
    };
    let [Some(control)] = controls.as_slice() else {
        return Ok(Factory2PairOutcome::Unrepresentable);
    };
    if !control.timeline_rows.is_empty()
        || !control.typed_records.iter().all(|record| record.tag == 17)
        || !matches!(
            &control.effect_section,
            PreparedControlEffectSection::Absent | PreparedControlEffectSection::Parsed(_)
        )
    {
        return Ok(Factory2PairOutcome::Unrepresentable);
    }
    let Some(node_data) = control.node_data.as_ref() else {
        return Ok(Factory2PairOutcome::Unrepresentable);
    };
    let Some(opcodes) = asset_manager.initial_control_effect_opcodes(
        &control.source,
        control.model_node_count,
        0,
    )?
    else {
        return Ok(Factory2PairOutcome::Unrepresentable);
    };
    if !opcodes.iter().all(|opcode| matches!(opcode, 1 | 4 | 12)) {
        return Ok(Factory2PairOutcome::Unrepresentable);
    }
    if !factory2_selected_fx_resources_are_representable(asset_manager, control, &opcodes)? {
        return Ok(Factory2PairOutcome::Unrepresentable);
    }
    let device174_bits =
        projectile_capacity::projectile_capacity_bits(asset_manager.repository(), &node_data.rows)?;
    Ok(Factory2PairOutcome::from_projectile(
        control,
        device174_bits,
    ))
}

fn factory2_selected_fx_resources_are_representable<R: ResourceRepository>(
    asset_manager: &AssetManager<R>,
    control: &PreparedComponentControl,
    selected_opcodes: &[u32],
) -> Result<bool, AssetPreparationError> {
    let selected_opcode4_count = selected_opcodes
        .iter()
        .filter(|opcode| **opcode == 4)
        .count();
    let PreparedControlEffectSection::Parsed(rows) = &control.effect_section else {
        return Ok(selected_opcode4_count == 0);
    };
    let selected_rows = rows
        .iter()
        .filter(|row| row.opcode == 4 && Some(row.table_index) == control.initial_effect_group)
        .collect::<Vec<_>>();
    if selected_rows.len() != selected_opcode4_count {
        return Ok(false);
    }
    if selected_rows.is_empty() {
        return Ok(true);
    }
    let Some(points) = control.point_list.as_ref() else {
        return Ok(false);
    };

    for row in selected_rows {
        if !row.point_offsets.iter().all(|offset| {
            *offset != u32::MAX
                && usize::try_from(*offset).is_ok_and(|index| index < points.points.len())
        }) {
            return Ok(false);
        }
        let Some(key) = factory2_fx_resource_key(&row.resource) else {
            return Ok(false);
        };
        if !factory2_fx_resource_is_representable(asset_manager.repository(), &key, row)? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn factory2_fx_resource_key(resource: &PreparedControlResourcePair) -> Option<ResourceKey> {
    let archive = bounded_ascii_c_string(&resource.archive)?;
    let name = bounded_ascii_c_string(&resource.name)?;
    if archive.is_empty() || name.is_empty() {
        return None;
    }
    Some(ResourceKey {
        archive: normalize_relative(archive.as_bytes(), PathPolicy::StrictLegacy).ok()?,
        name: resource_name(name.as_bytes()),
        type_id: Some(FXID_KIND),
    })
}

fn factory2_fx_resource_is_representable<R: ResourceRepository>(
    repository: &R,
    key: &ResourceKey,
    row: &PreparedControlEffectRow,
) -> Result<bool, AssetPreparationError> {
    let context = format!(
        "factory-2 selected Control effect group {} row {} FX {}:{}",
        row.table_index,
        row.row_index,
        key.archive.as_str(),
        String::from_utf8_lossy(&key.name.0)
    );
    let archive = match repository.open_archive_unchanged(&key.archive) {
        Ok(archive) => archive,
        Err(ResourceError::MissingArchive { .. } | ResourceError::MissingEntry) => {
            return Ok(false);
        }
        Err(source) => {
            return Err(AssetPreparationError::Resource {
                context,
                source: Box::new(source),
            });
        }
    };
    let entry =
        repository
            .find(archive, &key.name)
            .map_err(|source| AssetPreparationError::Resource {
                context: context.clone(),
                source: Box::new(source),
            })?;
    let Some(entry) = entry else {
        return Ok(false);
    };
    let info = repository
        .entry_info(entry)
        .map_err(|source| AssetPreparationError::Resource {
            context: context.clone(),
            source: Box::new(source),
        })?;
    if info.key.type_id != Some(FXID_KIND) {
        return Ok(false);
    }
    let bytes = repository
        .read(entry)
        .map_err(|source| AssetPreparationError::Resource {
            context: context.clone(),
            source: Box::new(source),
        })?;
    let document = decode_fxid(Arc::from(bytes.into_owned())).map_err(|source| {
        AssetPreparationError::InvalidPrototype(format!("{context}: {source}"))
    })?;
    Ok(document.commands().iter().all(|command| {
        matches!(
            command.opcode,
            FxOpcode::Op2
                | FxOpcode::Op3
                | FxOpcode::Op4
                | FxOpcode::Op5
                | FxOpcode::Op7
                | FxOpcode::Op8
                | FxOpcode::Op9
        )
    }))
}

/// Mutable fields of the factory-2 weapon reader.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Factory2WeaponReadout {
    /// Signed low DWORD of the native 64-bit integer conversion at +0x124.
    pub rounds: i32,
    /// Accumulated map states at +0x12c, retained across INTO calls.
    pub row_states: Vec<u32>,
}

/// Common fields known for one row in a host object's Control device table.
///
/// The row index is its position in the containing `Vec`. The factory tag
/// remains fixed when INTO changes the current descriptor.
#[derive(Clone, Debug, PartialEq)]
pub struct EffectiveControlDevice {
    /// Factory tag of the original device instance; INTO does not replace it.
    pub factory_tag: u32,
    /// Native component ID that first appended this row.
    pub component_id: u32,
    /// Current common key field. INTO preserves the receiver's key.
    pub key: u32,
    /// Sixteen raw DWORD coefficients copied by the common setter.
    pub coefficient_bits: Option<[u32; 16]>,
    /// Multiplier bits when the factory default is confirmed.
    pub multiplier_bits: Option<u32>,
    /// Class-9-only scale used by its selector-0 getter.
    pub class9_selector0_scale_bits: Option<u32>,
    /// Factory-26 mutable resource-rate addition at native `+0xa4`.
    pub tag26_extra_rate_bits: Option<u32>,
    /// Factory-2 value read by selector 6 at native `+0x174`.
    pub device174_bits: Option<u32>,
    /// Factory-2/30 raw weapon profile word at native `+0xfc`.
    pub weapon_profile_fc: Option<u32>,
    /// Factory-2/30 raw speed and gravity factor at native +0x94 and +0x98.
    pub(crate) weapon_motion_94_98: Option<[u32; 2]>,
    /// Factory-2 or factory-30 charge at native +0x120.
    pub weapon_charge_bits: Option<u32>,
    /// Factory-2 ammunition and map state at +0x124 and +0x12c.
    pub factory2_weapon: Option<Factory2WeaponReadout>,
    /// Six class-9 budget values at native `+0x98..+0xac`.
    pub class9_values_bits: Option<[u32; 6]>,
    /// Six accumulated class-9 changes at native `+0xb0..+0xc4`.
    pub class9_deltas_bits: Option<[u32; 6]>,
    /// Current native word at `+0x50` when it is known.
    pub native_word_50_bits: Option<u32>,
    /// Physical device timing at +0x0c..+0x14 and ready byte at +0x2c.
    pub timeline_schedule: fparkan_x87::control::timeline::TimelineScheduleState,
    /// Device +0x1c. Descriptors append tracks even when replacing an INTO slot.
    pub timeline_tracks: Vec<fparkan_x87::control::timeline::TimelineTrack>,
    /// Original device +0x30, including the terminator. INTO skips this copy.
    pub record_text: Option<Box<[u8]>>,
    /// Mode transition state of this physical factory instance.
    pub device_mode_fields: Option<control::device_mode::DeviceModeFields>,
    /// Target pairs and bound children of the physical device, retained across INTO.
    pub target: Option<control::device_mode::target::TargetDeviceState>,
    /// The specialized effect attachment fields of a physical factory-9 device.
    pub(crate) class9_effect_attachment:
        Option<Box<control::pose_support::activation_devices::Tag9AttachmentState>>,
    /// Current native tag-15 byte at `+0x94`; constructors currently set zero.
    pub native_byte_94: Option<u8>,
    /// Current raw descriptor, including typed values and string bytes.
    pub descriptor: PreparedControlTypedRecord,
    /// Source location that created the original factory instance.
    pub factory_provenance: ControlDeviceRecordProvenance,
    /// Source location of the descriptor currently applied to the row.
    pub descriptor_provenance: ControlDeviceRecordProvenance,
}

impl EffectiveControlDevice {
    /// Project a nonnegative native ammunition count for gameplay consumers.
    pub fn weapon_rounds(&self) -> Option<u32> {
        u32::try_from(self.factory2_weapon.as_ref()?.rounds).ok()
    }

    /// Store a gameplay count when it fits the native signed DWORD.
    pub fn set_weapon_rounds(&mut self, rounds: u32) -> bool {
        let (Some(readout), Ok(rounds)) = (&mut self.factory2_weapon, i32::try_from(rounds)) else {
            return false;
        };
        readout.rounds = rounds;
        true
    }
}

/// Initial Control metadata projected from one node in AniMesh's global table.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MissionControlNodeInitialMeshState {
    /// Parent index in AniMesh's concatenated runtime-node table.
    pub parent_index: i32,
    /// Node38 header bits translated to the Control row's `+0x28` flags.
    pub flags: u32,
    /// Effective state count; an empty native state prefix is exposed as one.
    pub stage_count: u32,
}

/// Mutable projection of the provider row's matching AniMesh node fields.
pub use fparkan_msh::MeshNodeState as MissionControlNodeMeshState;

/// Source and current state of one loaded global Control node-data provider row.
///
/// The native table is indexed independently of MSH model nodes. Its rows are
/// appended in root/EXTO resource order and begin with a type-1 value of 1.0.
/// Mesh metadata uses the global row ordinal; `None` records that the matching
/// MSH projection was unavailable and does not affect provider queries.
#[derive(Clone, Debug, PartialEq)]
pub struct MissionControlNodeProviderRow {
    /// NDP resource that contributed the row.
    pub source: ResourceKey,
    /// Unit DAT component that contributed the row.
    pub unit_component_index: usize,
    /// Index in that component's original NDP table.
    pub source_row_index: usize,
    /// Original NDP descriptor fields and provenance for this provider row.
    pub source_row: PreparedControlNodeDataRow,
    /// Shared initial provider amount (`+0x08` and `+0x0c`) as raw bits.
    ///
    /// Control initializes both fields from the selector-3 result. On the
    /// confirmed UnitDAT load path, the two scale factors are 1.0, so this is
    /// the NDP row's `max_volume`; later mutations can change both fields.
    pub initial_amount_bits: u32,
    /// Initial native provider selector-1 value (`+0x14`) as raw bits.
    pub initial_type1_value_bits: u32,
    /// Current amount at native `+0x08`.
    pub current_amount_bits: u32,
    /// Accumulated distribution amount changes at native `+0x10`.
    pub current_accumulated_delta_bits: u32,
    /// Amount last processed by the stage updater, native `+0x0c`.
    pub processed_amount_bits: u32,
    /// Current normalized provider value at native `+0x14`.
    pub current_type1_value_bits: u32,
    /// Current native `+0x28` flags, when the initial mesh metadata is known.
    pub current_flags: Option<u32>,
    /// Native Control stage at `+0x18`; `stage_count` is the exhaustion sentinel.
    pub current_stage: u32,
    /// MSH state exposed at the same global ordinal, if the mesh projection exists.
    pub initial_mesh_state: Option<MissionControlNodeInitialMeshState>,
    /// Current model-node fields, when its global ordinal was resolved.
    pub mesh_state: Option<MissionControlNodeMeshState>,
    /// Visible stages whose LOD-0 mesh slot has a nonzero AniMesh selector 0x0f.
    pub armored_mesh_stages: Option<u8>,
}

/// Node-property publication applied to CPU model state after an amount change.
///
/// Records native selector `0x200`; stage and visibility updates are separate.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[must_use]
pub struct ControlNodeProviderPublication {
    /// Global provider/model-node ordinal.
    pub key: u32,
    /// Normalized provider value sent to the node callback.
    pub type1_value_bits: u32,
}

/// Allocation rule used by native Control provider amount distribution.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ControlNodeDistributionMode {
    /// Add by free capacity and withdraw in proportion to current row amounts.
    Proportional,
    /// Fill from the first row, or withdraw from the last row backwards.
    Sequential,
}

/// Availability of the global Control node-data provider projection.
#[derive(Clone, Debug, PartialEq)]
pub enum MissionControlNodeProviderTableStatus {
    /// Rows in native append order, without padding to the MSH node count.
    Available(Vec<MissionControlNodeProviderRow>),
    /// Provider lookup is not modeled for this object's available inputs.
    Unavailable(MissionControlNodeProviderTableUnavailableReason),
}

/// Why the global Control node-data provider could not be projected.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MissionControlNodeProviderTableUnavailableReason {
    /// A root or mounted EXTO Control resource has no resolved NDP sidecar.
    MissingNodeData {
        /// Unit DAT component needing the provider rows.
        unit_component_index: usize,
        /// Explicitly requested sidecar when the reference was known.
        source: Option<ResourceKey>,
    },
    /// A mounted EXTO needs a first NDP row for the native skip-first path.
    MissingExToRootRow { unit_component_index: usize },
    /// The Control component traversal itself was incomplete.
    DeviceTableUnavailable(MissionControlDeviceTableUnavailableReason),
}

/// Why a loaded Control resource query or write could not be represented.
#[derive(Debug, Eq, PartialEq)]
pub enum ControlResourceAccessError {
    /// The requested world object handle is invalid, stale, or deleted.
    World(fparkan_world::WorldError),
    /// No mission is currently loaded.
    MissionUnavailable,
    /// The live object is not part of the loaded mission projection.
    ObjectUnavailable { handle: ObjectHandle },
    /// The object's Control table could not be completely projected.
    TableUnavailable(MissionControlDeviceTableUnavailableReason),
    /// The requested resource selector is not implemented for this operation.
    UnsupportedSelector(u32),
    /// A selected row has a factory class whose getter has not been checked.
    UnsupportedFactoryTag { factory_tag: u32 },
    /// A device index does not exist in the object's native Control table.
    DeviceIndexOutOfRange {
        /// Requested global Control device index.
        device_index: usize,
        /// Projected device count.
        device_count: usize,
    },
    /// The node provider table could not be projected.
    NodeProviderTableUnavailable(MissionControlNodeProviderTableUnavailableReason),
    /// A device's native provider key exceeds the actual appended NDP rows.
    NodeProviderKeyOutOfRange {
        /// Current native device key, used directly as a provider row index.
        key: u32,
        /// Actual global provider row count.
        row_count: usize,
    },
    /// The current amount, maximum, or aggregate is outside the supported domain.
    InvalidNodeProviderAmount { key: u32 },
    /// Depleting a root or critical node needs the unimplemented object lifecycle.
    UnsupportedNodeLifecycle { key: u32 },
    /// A provider row references a parent outside the loaded table.
    NodeProviderParentOutOfRange {
        key: u32,
        parent_index: i32,
        row_count: usize,
    },
    /// The stage count or ratio is outside the confirmed stage domain.
    InvalidNodeStageState { key: u32 },
    /// A stage transition needs the unimplemented geometry/visibility update.
    UnsupportedNodeVisibility { key: u32 },
    /// A stage transition requests unimplemented FX and host notifications.
    UnsupportedNodeEffects { key: u32 },
    /// A native tag has an e00 callback that has not been implemented here.
    UnsupportedCurrentTag { tag: u32 },
    /// A selected row lacks a value needed by the native getter or setter.
    UnsupportedField {
        factory_tag: u32,
        field: &'static str,
    },
    /// A native float operand or intermediate is not finite.
    NonFiniteValue {
        factory_tag: u32,
        field: &'static str,
    },
    /// A native float operand is subnormal and is outside the checked domain.
    SubnormalValue {
        factory_tag: u32,
        field: &'static str,
    },
    /// A range probe places a nonzero arithmetic result outside normal f32 range.
    UnsupportedFloatRange {
        factory_tag: Option<u32>,
        field: &'static str,
    },
}

/// Why the base Control device table could not be projected for an object.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MissionControlDeviceTableUnavailableReason {
    /// The mission root has no decoded Unit DAT component tree.
    NoUnitDatTree,
    /// Unit DAT child counts do not form a valid preorder tree.
    InvalidUnitComponentTree,
    /// Prototype, visual, and component data are not aligned.
    ComponentAlignmentMismatch,
    /// No component explicitly references a Control resource.
    NoControlResource,
    /// An explicit Control resource could not be prepared.
    ControlResourceUnavailable { unit_component_index: usize },
    /// The root Control resource could not initialize its transition matrix.
    DriveWeightPreparation {
        unit_component_index: usize,
        rva: u32,
    },
    /// A Control resource belongs to a non-geometric prototype.
    NonGeometricControlResource { unit_component_index: usize },
    /// The parser stopped before the component's typed record list completed.
    IncompleteTypedRecordList {
        unit_component_index: usize,
        first_unparsed_record: usize,
    },
    /// An INTO descriptor has no first typed record for its one native override call.
    MissingOverrideRecord { unit_component_index: usize },
    /// Native wrapping produced a non-sentinel index outside the current table.
    OverrideIndexOutOfRange {
        unit_component_index: usize,
        target_index: u32,
    },
    /// The receiver's override behavior is not supported.
    UnsupportedOverrideReceiver { factory_tag: u32 },
    /// A factory-2 record could not allocate or project its native map state.
    WeaponRecordUnavailable {
        unit_component_index: usize,
        typed_record_index: usize,
    },
    /// The tag-9 setter could not read the name or reach its attached receiver.
    Tag9Attachment {
        unit_component_index: usize,
        typed_record_index: usize,
        rva: u32,
    },
    /// The EXTO key needs a global model-node mapping that is not available.
    UnsupportedExToNodeMapping { unit_component_index: usize },
    /// An unknown component kind prevents calculating EXTO global node offsets.
    UnknownComponentKindForExTo {
        unit_component_index: usize,
        source_type: Option<u32>,
    },
}

/// Availability of the confirmed common-field Control table projection.
#[derive(Clone, Debug, PartialEq)]
pub enum MissionControlDeviceTableStatus {
    /// Rows in native global-table order.
    Available(Vec<EffectiveControlDevice>),
    /// No complete table is exposed when required source state is unsupported.
    Unavailable(MissionControlDeviceTableUnavailableReason),
}

/// Control device table projection attached to one loaded mission object.
#[derive(Clone, Debug, PartialEq)]
pub struct MissionControlDeviceTableState {
    /// Stable identity from the source TMA object order.
    pub original_id: Option<OriginalObjectId>,
    /// Corresponding live Rust world object.
    pub handle: ObjectHandle,
    /// Complete base projection, or an explicit unsupported boundary.
    pub status: MissionControlDeviceTableStatus,
    /// Owner-wide CPT and CTL ordinals shared by the physical devices.
    pub timeline: control::timeline::OwnerTimeline,
    /// Native Control object class chosen by the full Unit DAT load route.
    pub native_control_class: Option<MissionControlClassProjection>,
    /// Raw CTLD profile retained by native component ID zero and its per-owner copy.
    pub owner_profile: Option<MissionControlOwnerProfile>,
    /// Native tag-27 coefficients. Ok(None) identifies a known null cache.
    pub projectile_resistance:
        Result<Option<[u32; 2]>, MissionControlOwnerProfileLoadProjectionUnavailableReason>,
    /// Global NDP provider rows used by indexed Control selectors.
    pub node_provider_status: MissionControlNodeProviderTableStatus,
    /// Native `+0x58c`: total provider capacity in the supported unit-scale domain.
    pub node_provider_maximum_amount_bits: Option<u32>,
    /// Native `+0x590` amount aggregate; absent if it cannot be represented.
    pub node_provider_amount_bits: Option<u32>,
    /// Native `+0x598`: amount changed since the last aggregate/contact update.
    pub node_provider_dirty: bool,
    /// Native `+0x550 == 0xfffe`: root or critical-node depletion has been marked.
    pub node_provider_depletion_marked: bool,
    /// Native `+0x618`: distribution returns without changing rows while set.
    pub node_provider_distribution_suspended: bool,
    /// Native `+0x5dc`, last output rate written by the Control budget pass.
    pub current_output_rate_5dc_bits: u32,
    /// Native `+0x5e0`, last output rate written by the Control budget pass.
    pub current_output_rate_5e0_bits: u32,
}

impl MissionControlDeviceTableState {
    /// Legacy projectile and rating readers use only an available coefficient pair.
    pub fn projectile_resistance_bits(&self) -> Option<[u32; 2]> {
        self.projectile_resistance.as_ref().ok().copied().flatten()
    }
}

/// One initial outer row prepared from the current Control descriptor table.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MissionBehaviorControlGroup {
    /// Table ordinal of the descriptor whose current tag starts this group.
    pub header_device_ordinal: usize,
    /// Table ordinals of current-tag-2 descriptors following this header.
    pub candidate_device_ordinals: Vec<usize>,
    /// Table ordinals of current-tag-30 descriptors following this header.
    pub tag30_device_ordinals: Vec<usize>,
}

/// Initial grouping of a prepared Control table, before live Behavior refreshes.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct MissionBehaviorControlGrouping {
    /// Groups in the order their current-tag-1 headers appeared.
    pub groups: Vec<MissionBehaviorControlGroup>,
    /// Current-tag-2 entries before the first header.
    pub ungrouped_candidate_device_ordinals: Vec<usize>,
}

/// Initial Behavior grouping projection for one full-load mission object.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MissionBehaviorControlGroupingState {
    /// Stable identity from the source TMA object order.
    pub original_id: Option<OriginalObjectId>,
    /// Corresponding live Rust world object.
    pub handle: ObjectHandle,
    /// Initial grouping, or the reason its prepared Control table is unavailable.
    pub grouping:
        Result<MissionBehaviorControlGrouping, MissionControlDeviceTableUnavailableReason>,
}

/// Provenance for the class passed to Control's constructor.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MissionControlClassSource {
    /// The Unit DAT class word's high bit selected the World -> Terrain route.
    UnitDatHighBit { header_flags: u32 },
    /// The root prototype NRes registry entry selected the direct AniMesh route.
    RootPrototypeFourCc { source_type: u32 },
}

/// Native Control object class selected during full Unit DAT loading.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MissionControlClassProjection {
    /// The class argument received by `Control.dll!LoadControlSystem`.
    pub class_id: u32,
    /// Source branch and raw value that selected the class.
    pub source: MissionControlClassSource,
}

/// CTLD owner profile selected by native component ID zero.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MissionControlOwnerProfile {
    /// CTLD resource that supplied the profile words.
    pub source: ResourceKey,
    /// Unit DAT component that supplied this CTLD resource.
    pub unit_component_index: usize,
    /// Native component ID used by Control's profile-selection condition.
    pub native_component_id: u32,
    /// Original profile words held by the Control resource cache.
    pub original_words: [u32; 27],
    /// Per-owner copy, mutated independently from `original_words`.
    pub current_words: [u32; 27],
    /// Mutable owner scalar and node-group means used by FCA0.
    pub scalars: ControlProfileScalars,
    /// Initial FAC0 projection, separate from base device-table availability.
    pub load_projection: Result<
        MissionControlOwnerProfileLoadProjection,
        MissionControlOwnerProfileLoadProjectionUnavailableReason,
    >,
    /// FCA0 status after FAC0, recorded separately from the FAC0 result.
    /// Native class 9 returns `Ok(())` without changing the prepared copy.
    pub fca0_projection: Result<(), MissionControlOwnerProfileFca0UnavailableReason>,
}

/// Initial Control FAC0 load-time values for one owner profile.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MissionControlOwnerProfileLoadProjection {
    /// Native owner aggregates at `+0x530`, `+0x534`, and `+0x538`, as raw bits.
    pub aggregate_530_bits: u32,
    pub aggregate_534_bits: u32,
    pub aggregate_538_bits: u32,
    /// Native provider-row `+0x20` values in provider-row order.
    ///
    /// When available, this length equals the loaded provider-row count.
    pub row_20_bits: Vec<u32>,
}

/// Why the initial Control FAC0 profile projection is unavailable.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MissionControlOwnerProfileLoadProjectionUnavailableReason {
    /// AniMesh could not provide a known mapping for the requested global node.
    UnknownModelMapping { global_node_ordinal: Option<u32> },
    /// FAC0 requires provider rows, but the NDP table could not be projected.
    ProviderTableUnavailable(MissionControlNodeProviderTableUnavailableReason),
    /// A source, intermediate, or resulting float is outside the checked domain.
    UnsupportedFloat { field: &'static str },
    /// A device's native provider key exceeds the loaded provider-row table.
    ProviderKeyOutOfRange { key: u32, row_count: usize },
    /// An INTO attempted to change a profile tag before the cache was created.
    MissingProfileCacheOnInto,
    /// The enclosing Control table could not be projected.
    DeviceTableUnavailable(MissionControlDeviceTableUnavailableReason),
}

/// Why the initial Control FCA0 profile projection is unavailable.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MissionControlOwnerProfileFca0UnavailableReason {
    /// Rust could not project the native Control class for this owner.
    MissingNativeControlClass,
    /// A non-class-9 FCA0 route requires a completed FAC0 result; class 9
    /// returns before this result is inspected.
    Fac0Unavailable(MissionControlOwnerProfileLoadProjectionUnavailableReason),
    /// The original current-tag E00 query failed with a typed reason.
    QueryUnavailable(Arc<ControlResourceAccessError>),
    /// An input or intermediate float is outside the supported domain.
    UnsupportedFloat { field: &'static str },
}

struct ControlDeviceProjection {
    devices: Vec<EffectiveControlDevice>,
    timeline: control::timeline::OwnerTimeline,
    owner_profile: Option<MissionControlOwnerProfile>,
    projectile_resistance:
        Result<Option<[u32; 2]>, MissionControlOwnerProfileLoadProjectionUnavailableReason>,
    node_provider_status: MissionControlNodeProviderTableStatus,
}

impl ControlDeviceProjection {
    fn projectile_resistance_bits(&self) -> Option<[u32; 2]> {
        self.projectile_resistance.as_ref().ok().copied().flatten()
    }

    fn into_table(
        self,
        original_id: Option<OriginalObjectId>,
        handle: ObjectHandle,
        native_control_class: Option<MissionControlClassProjection>,
    ) -> MissionControlDeviceTableState {
        let projection = self;
        MissionControlDeviceTableState {
            original_id,
            handle,
            status: MissionControlDeviceTableStatus::Available(projection.devices),
            timeline: projection.timeline,
            native_control_class,
            owner_profile: projection.owner_profile,
            projectile_resistance: projection.projectile_resistance,
            node_provider_maximum_amount_bits: initial_node_provider_maximum_amount(
                &projection.node_provider_status,
            ),
            node_provider_amount_bits: initial_node_provider_amount(
                &projection.node_provider_status,
            ),
            node_provider_dirty: true,
            node_provider_depletion_marked: false,
            node_provider_distribution_suspended: false,
            current_output_rate_5dc_bits: 0,
            current_output_rate_5e0_bits: 0,
            node_provider_status: projection.node_provider_status,
        }
    }
}

#[derive(Clone, Copy)]
struct PreparedBehaviorProfileState {
    original_id: OriginalObjectId,
    class_flags: u32,
    profile_entry: Option<&'static str>,
    transfer_ore_off_board_bits: u32,
    transfer_power_out_bits: u32,
    go_speed_percent_bits: u32,
}

/// Resource distributor state associated with one TMA clan's constructed AI.
#[derive(Clone, Debug, PartialEq)]
pub struct BehaviorDistributorState {
    /// TMA clan index; it is not an index into the filtered script bundle list.
    pub clan_index: usize,
    /// Whether a successfully loaded script package published this AI to
    /// `GetSuperAI` in the standard host path.
    pub super_ai_visible: bool,
    /// Objects admitted by the currently recovered standard-load registration path.
    pub registered_objects: Vec<BehaviorRegisteredObject>,
}

const LAST_SUPER_AI_TABLE_INDEX: u32 = 63;
const BEHAVIOR_REGISTRATION_KEY_FLAG: u32 = 0x8000_0000;
const PROTOTYPE_TYPE_INTO: u32 = u32::from_le_bytes(*b"INTO");

/// Native terrain adjustment selected for a mission object's BAS geometry.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BasementPlacementMode {
    /// Flatten the BAS inner boundary to mean outer terrain height and adjust
    /// the object root transform by the native placement delta.
    FlattenInnerAndAdjustRoot,
    /// Keep authored BAS inner heights and leave the object root transform as
    /// supplied by the mission.
    PreserveAuthoredInnerHeight,
}

impl MissionObjectDraft {
    /// Returns the BAS mode selected by the native Unit DAT gate and mission
    /// word, independent of resource path naming.
    #[must_use]
    pub fn basement_placement_mode(&self) -> Option<BasementPlacementMode> {
        let header_flags = self.unit_dat_header_flags?;
        if header_flags & UNIT_DAT_BAS_PLACEMENT_FLAG == 0 {
            return None;
        }
        Some(if self.raw_after_name == 0 {
            BasementPlacementMode::FlattenInnerAndAdjustRoot
        } else {
            BasementPlacementMode::PreserveAuthoredInnerHeight
        })
    }

    /// Returns this mission root's position after applying the native BAS
    /// transform adjustment once. Native code subtracts
    /// `authored_inner_z - mean_outer_z` from matrix element 11. Component
    /// local transforms should continue to be composed beneath this adjusted
    /// root position without applying the delta again.
    #[must_use]
    pub fn root_position_with_basement_delta(&self, placement_delta: f32) -> [f32; 3] {
        let mut position = self.position;
        if self.basement_placement_mode() == Some(BasementPlacementMode::FlattenInnerAndAdjustRoot)
        {
            position[2] -= placement_delta;
        }
        position
    }
}

/// A compiled script bundle selected by one mission clan.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MissionScriptBundle {
    /// TMA clan index selecting this bundle.
    pub clan_index: usize,
    /// Lossy display form of the raw bundle base path from the clan resource.
    pub base_path: String,
    /// Resolved compiled `.scr` path.
    pub script_path: String,
    /// Losslessly decoded compiled package; only the recovered first-`Init`
    /// subset is resolved and retained by runtime.
    pub package: ScriptPackage,
    /// Numeric declarations selected for this clan by the original `.var` fallback rule.
    pub varset: MissionScriptVarSet,
    /// Optional formula rows loaded from this bundle's sibling `.fml` file.
    pub formula_table: Option<FormulaTable>,
    /// Outcome of the restricted first-`Init` resolution for this bundle.
    pub init_execution: MissionScriptInitExecution,
    /// Instructions acknowledged with an explicit gameplay stub, in execution order.
    pub init_stubs: Vec<(usize, u8)>,
    /// Recovered per-AI Behavior scheduler and total state.
    /// Static previews leave this empty because they do not run script startup.
    pub behavior_warm_start: Option<BehaviorWarmStartState>,
    #[cfg(test)]
    trace_timer_rng: Option<[u32; 2]>,
}

/// Initial native record-slot words owned by one mission clan's AI instance.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MissionAiStartupState {
    /// TMA clan index that owns this AI instance.
    pub clan_index: usize,
    /// Sentinel words appended during AI startup, in native insertion order.
    pub record_slots: Vec<u32>,
}

/// One decoded research table associated with its TMA clan owner and source path.
#[derive(Debug)]
pub struct MissionResearchTrfTable {
    /// TMA clan index that owns this table.
    pub clan_index: usize,
    /// Resolved TMA second-resource path used to load this table.
    pub path: String,
    /// Independently decoded TRF document.
    pub document: ResearchTrfDocument,
}

/// Behavior distributor clock and totals tracked from warm start through resource ticks.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BehaviorWarmStartState {
    /// Native offset `+0x10`: startup queue time, later replaced by the last due tick time.
    pub first_time_ms: u32,
    /// Native offset `+0x14`: current deadline, rescheduled after each due tick.
    pub next_deadline_ms: u32,
    /// Native totals at offsets `+0x30..=+0x40`: zeroed at startup, then power
    /// available, ore available, ore in buffer, power usage, and ore usage.
    pub cleared_words: [u32; 5],
}

impl BehaviorWarmStartState {
    // Behavior.dll RVA 0x19e18..0x19e21 initializes the eight bytes at +0x14.
    const TIMER: behavior_clock::Timer = behavior_clock::Timer {
        deadline_ms: 0,
        base: 3,
        jitter: 1,
    };

    fn start(queue_time_ms: u32, rng_state: &mut u32) -> Self {
        let mut timer = Self::TIMER;
        timer.start(queue_time_ms, rng_state);
        Self {
            first_time_ms: queue_time_ms,
            next_deadline_ms: timer.deadline_ms,
            cleared_words: [0; 5],
        }
    }
}

fn behavior_elapsed_seconds(elapsed_ms: u32) -> f32 {
    // The exact integer product is rounded once to f32; scaling by 2^-33 is
    // exact and matches native FILD / FMUL / FSTP under the measured control word.
    ((u64::from(elapsed_ms) * 0x0083_126f) as f32) * f32::from_bits(0x2f00_0000)
}

// Behavior.dll RVA 0x1adb0 up to the distributor call at 0x1ae24.
fn schedule_behavior_distributor_tick(
    state: &mut BehaviorWarmStartState,
    queue_time_ms: u32,
    rng_state: &mut u32,
) -> Option<f32> {
    if state.first_time_ms == 0 {
        let initialized = BehaviorWarmStartState::start(queue_time_ms, rng_state);
        state.first_time_ms = initialized.first_time_ms;
        state.next_deadline_ms = initialized.next_deadline_ms;
        state.cleared_words = [0; 5];
        return None;
    }
    let mut timer = behavior_clock::Timer {
        deadline_ms: state.next_deadline_ms,
        ..BehaviorWarmStartState::TIMER
    };
    if !timer.due(queue_time_ms, rng_state) {
        return None;
    }
    state.next_deadline_ms = timer.deadline_ms;
    let elapsed_ms = queue_time_ms.wrapping_sub(state.first_time_ms);
    state.first_time_ms = queue_time_ms;
    Some(behavior_elapsed_seconds(elapsed_ms))
}

/// Numeric script declarations selected for one mission script bundle.
///
/// GOG `ai.dll` first tries `<bundle-base>.var`, then falls back to the shared
/// `MISSIONS/SCRIPTS/varset.var`. This stores the successfully selected source
/// and supplies typed targets for recovered `Handler(19)` and numeric formula
/// assignments in the first `Init` event.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MissionScriptVarSet {
    /// Resolved `.var` path selected by the original fallback order.
    pub path: String,
    /// Whether the shared `MISSIONS/SCRIPTS/varset.var` fallback was used.
    pub used_fallback: bool,
    /// Typed numeric declaration defaults in source order.
    pub declarations: VarSet,
}

/// One resolved subset of the first `Init` event for a mission clan.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MissionScriptInitState {
    /// TMA clan index that owns the `SuperAI` instance and varset.
    pub clan_index: usize,
    /// Zero-based first case-sensitive C-string `Init` event selected by native lookup.
    pub event_index: usize,
    /// Raw event word preserved from the compiled `Init` event.
    pub event_word: u32,
    /// Ordered numeric writes made by the supported `Init` instructions.
    pub writes: Vec<ScriptInitWrite>,
}

/// Execution status of the first event whose case-sensitive C-string name is `Init`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MissionScriptInitExecution {
    /// Native name lookup found no event named `Init` and made no handler call.
    Missing,
    /// The selected event completed within the currently recovered action subset.
    Executed {
        /// Zero-based event table index selected by native lookup.
        event_index: usize,
    },
    /// The clan stopped before the first
    /// instruction outside the recovered numeric `Init` subset.
    Unsupported {
        /// Zero-based event table index selected by native lookup.
        event_index: usize,
        /// Zero-based instruction index where restricted resolution stopped.
        instruction_index: usize,
        /// Typed selector, operand, or expression shape that is not modeled.
        error: ScriptInitResolveError,
    },
}

/// Per-clan mutable-value model of one instantiated mission varset.
///
/// Declarations remain shared source metadata; these values are the runtime
/// cells that later recovered handlers will read and write.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MissionScriptVarSetState {
    /// TMA clan index owning this instantiated varset.
    pub clan_index: usize,
    /// Values in the original varset declaration order.
    pub values: Vec<VarSetDefault>,
}

/// Rust-side outcome selected by the recovered `Iron3D` host callback.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum MissionScriptOutcome {
    /// No host callback outcome has been recorded; this does not mean that the
    /// native `IGame` has entered its running state.
    #[default]
    Active,
    /// Rust outcome corresponding to completion payload `1`.
    Completed,
    /// Rust outcome corresponding to failure payload `0`.
    Failed,
}

/// Result of applying one recovered script host callback command.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MissionScriptHostEffect {
    /// The input did not match a currently modeled command.
    Unhandled,
    /// The Rust outcome changed to completed.
    MissionCompleted,
    /// The Rust outcome changed to failed.
    MissionFailed,
    /// The native status guard rejected a repeated callback without changing state.
    NoChange,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct MissionLoadOptions {
    fail_after_registered_objects: Option<usize>,
    asset_scope: MissionAssetScope,
    allow_partial_init: bool,
    start_autodemo: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum InitPolicy {
    Strict,
    Preview,
    KeepPrefix,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct LoadedMissionScripts {
    bundles: Vec<MissionScriptBundle>,
    ai_startup_states: Vec<MissionAiStartupState>,
    init_states: Vec<MissionScriptInitState>,
    varset_states: Vec<MissionScriptVarSetState>,
}

/// Selects how much of the resolved mission asset graph to prepare.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum MissionAssetScope {
    /// Prepare every reachable asset; required by normal runtime loading.
    #[default]
    Full,
    /// Prepare only the first mission root for a static preview.
    FirstMeshPreview,
    /// Prepare a non-zero prefix of mission roots for a static preview.
    PreviewRoots(NonZeroUsize),
}

/// Loaded mission.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LoadedMission {
    /// Mission key.
    pub key: String,
    /// Decoded mission path count.
    pub path_count: usize,
    /// Decoded clan count.
    pub clan_count: usize,
    /// Decoded placed object count.
    pub object_count: usize,
    /// Decoded extra record count.
    pub extra_count: usize,
    /// `Land.msh` path.
    pub land_msh_path: String,
    /// `Land.map` path.
    pub land_map_path: String,
    /// Build category count.
    pub build_category_count: usize,
    /// Runtime navigation area count.
    pub areal_count: usize,
    /// Runtime surface triangle count.
    pub surface_count: usize,
    /// Registered world object count.
    pub registered_objects: usize,
    /// Mission resource roots that point to unit DAT files.
    pub graph_unit_reference_count: usize,
    /// Mission resource roots that point directly to prototype keys.
    pub graph_direct_reference_count: usize,
    /// Component records reached from unit DAT roots.
    pub graph_unit_component_count: usize,
    /// Mission prototype graph root count.
    pub graph_root_count: usize,
    /// Total materialized graph node count after visual dependency expansion.
    pub graph_node_count: usize,
    /// Total materialized graph edge count after visual dependency expansion.
    pub graph_edge_count: usize,
    /// Mission asset plan visual count after dependency preparation.
    pub asset_visual_count: usize,
    /// Expanded prototype requests resolved to effective prototypes.
    pub graph_resolved_count: usize,
    /// Reached mesh dependency count.
    pub graph_mesh_dependency_count: usize,
    /// Graph failure count.
    pub graph_failure_count: usize,
    /// WEAR requests derived from graph meshes.
    pub graph_wear_request_count: usize,
    /// WEAR entries decoded.
    pub graph_wear_resolved_count: usize,
    /// WEAR material slots requested.
    pub graph_material_slot_count: usize,
    /// MAT0 entries decoded.
    pub graph_material_resolved_count: usize,
    /// Texture requests derived from MAT0 phases.
    pub graph_texture_request_count: usize,
    /// Texm texture entries decoded.
    pub graph_texture_resolved_count: usize,
    /// Lightmap requests declared by WEAR tables.
    pub graph_lightmap_request_count: usize,
    /// Lightmap Texm entries decoded.
    pub graph_lightmap_resolved_count: usize,
    /// Mission asset plan mesh-backed count after dependency preparation.
    pub asset_model_count: usize,
    /// Mission asset plan material count after dependency preparation.
    pub asset_material_count: usize,
    /// Mission asset plan texture count after dependency preparation.
    pub asset_texture_count: usize,
    /// Mission asset plan lightmap count after dependency preparation.
    pub asset_lightmap_count: usize,
    /// Script bundles selected by mission clans.
    pub script_bundle_count: usize,
    /// Total named events in loaded script packages.
    pub script_event_count: usize,
    /// Numeric script defaults loaded through the original bundle/fallback rule.
    pub script_varset_declaration_count: usize,
    /// Writes resolved for the first mission-clan `Init` events.
    pub script_init_state_count: usize,
    /// Instantiated per-clan varsets whose Init writes have been applied.
    pub script_varset_state_count: usize,
}

/// Frame result.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FrameResult {
    /// Snapshot.
    pub snapshot: WorldSnapshot,
    /// Periodic script event attempted on this step, if due.
    pub mission_event: Option<MissionEventTick>,
    /// Notifications emitted by clan AI scripts on this step.
    pub clan_notices: Vec<MissionNotice>,
    /// Vertical aim of the controlled hero as an IEEE-754 radian value.
    pub player_pitch_bits: u32,
    /// View-only yaw and pitch relative to the sights, encoded as radians.
    pub player_view_offset_bits: [u32; 2],
    /// Footstep from the accepted player motion, if this tick reached a footfall.
    pub player_footstep: Option<PlayerFootstep>,
    /// Autonomous combat events during the step.
    pub autodemo_combat_events: Vec<AutoDemoCombatEvent>,
    /// Autonomous impact or flight operations that could not execute.
    pub autodemo_combat_unavailable: usize,
    /// Newly registered replacements and their prepared scene model.
    pub autodemo_reinforcements: Vec<AutoDemoReinforcement>,
    /// Failed replacement attempts.
    pub autodemo_reinforcement_unavailable: usize,
    /// Robot completed by a player factory order on this tick.
    pub produced_unit: Option<SpawnedUnit>,
    /// Buildings completed by scripted construction on this tick.
    pub constructed_buildings: Vec<SpawnedUnit>,
    /// Diagnostic for a production order whose unit could not be created.
    pub production_failure: Option<String>,
    /// Technology completed by a player laboratory order on this tick.
    pub researched_component: Option<String>,
}

/// Engine.
pub struct Engine {
    services: EngineServices,
    control_globals: control::globals::ControlGlobals,
    world: World,
    loaded: Option<LoadedMissionState>,
    // Constructed at windowed launch, moved to the loaded mission on success.
    pending_scene_game: Option<Box<scene_game::SceneGame>>,
    behavior_rng_state: u32,
    behavior_point_rng_state: u32,
    ai_rng_state: u32,
    autodemo_combat: Option<unit_combat::AutoDemoCombat>,
    autodemo_reinforcements: Option<autodemo::LiveReinforcements>,
    production: Option<production::Production>,
    destruction_effects: Option<Vec<UnitDestructionEffect>>,
    shield_impacts: Option<Vec<ShieldImpact>>,
}

struct LoadedMissionState {
    summary: LoadedMission,
    mission: MissionDocument,
    terrain: TerrainWorld,
    build_categories: Vec<BuildCategory>,
    prototype_graph: PrototypeGraph,
    prototype_report: PrototypeGraphReport,
    mission_assets: MissionAssets,
    asset_plan: MissionAssetPlan,
    object_drafts: Vec<MissionObjectDraft>,
    unit_chassis_flags: std::collections::BTreeMap<u32, fparkan_assets::ChassisFlags>,
    unit_serials: strategic_roster::UnitSerials,
    behavior_distributors: Vec<BehaviorDistributorState>,
    behavior_ore_states: Vec<BehaviorOreState>,
    behavior_profiles: Vec<BehaviorProfileState>,
    control_device_tables: Vec<MissionControlDeviceTableState>,
    // Pose storage outlives a scheduler transaction. A cloned device table
    // never duplicates matrices or redirects another generation's mesh.
    control_meshes: HashMap<ObjectHandle, control::timeline::owner_mesh::MeshLoad>,
    shield_spheres: Vec<Option<([f32; 3], f32)>>,
    behavior_control_groupings: Vec<MissionBehaviorControlGroupingState>,
    research_trf_tables: Vec<MissionResearchTrfTable>,
    free_research: research::FreeResearch,
    laboratories: laboratory::Laboratories,
    control_resources: control_resources::Resources,
    radar: radar::Radar,
    #[allow(dead_code, reason = "Retained for the future SuperAI receiver")]
    scene_game: Option<Box<scene_game::SceneGame>>,
    ai_startup_states: Vec<MissionAiStartupState>,
    script_bundles: Vec<MissionScriptBundle>,
    script_init_states: Vec<MissionScriptInitState>,
    script_varset_states: Vec<MissionScriptVarSetState>,
    mission_events: MissionEvents,
    capture_barrier: Option<capture_barrier::CaptureBarrier>,
    clan_ai_events: clan_ai_events::ClanAiEvents,
    mine_sites: Vec<mining::MineSite>,
    construction: construction::Construction,
    unit_patrol: Option<unit_patrol::UnitPatrol>,
    self_destructs: Vec<destruction::self_destruct::ArmedWarbot>,
    player_pitch_bits: u32,
    player_gait: player_gait::PlayerGait,
    cockpit_speed: f32,
    hero_walk_velocity: [f32; 2],
    hero_look: hero_look::HeroLook,
    boarding: Option<boarding::Boarding>,
    local_hero: Option<ObjectHandle>,
    script_host_mode: MissionMode,
    script_host_status: u32,
    script_outcome: MissionScriptOutcome,
}

/// Engine error.
#[derive(Debug)]
pub enum EngineError {
    /// Engine was created without a resource VFS.
    MissingVfs,
    /// World3D.dll RVA 0xb4d0 could not load a manual profile.
    ManualProfile {
        /// Profile name.
        path: String,
        /// Path, I/O, or parser diagnostic.
        message: String,
    },
    /// AniMesh.dll RVA 0x3470 could not resolve the manual profile pair.
    ManualProfileSource {
        /// Root registry diagnostic.
        message: String,
    },
    /// Invalid resource path.
    Path {
        /// Path role.
        role: &'static str,
        /// Raw value.
        value: String,
        /// Source error.
        source: PathError,
    },
    /// VFS error.
    Vfs {
        /// Resource path.
        path: String,
        /// Source error.
        source: VfsError,
    },
    /// Compiled script package could not be decoded.
    Script {
        /// Script path.
        path: String,
        /// Decode diagnostic.
        message: String,
    },
    /// Script defaults could not be decoded.
    VarSet {
        /// Script-default path.
        path: String,
        /// Parse diagnostic.
        message: String,
    },
    /// A recovered `Init` input or write target was not representable.
    ScriptInit {
        /// Owning TMA clan index.
        clan_index: usize,
        /// Proven-contract diagnostic.
        message: String,
    },
    /// A full mission load reached an unsupported instruction in its first Init event.
    ScriptInitUnsupported {
        /// Owning TMA clan index.
        clan_index: usize,
        /// Resolved `.scr` package path.
        path: String,
        /// Zero-based first exact Init event index.
        event_index: usize,
        /// Zero-based instruction index within that event.
        instruction_index: usize,
        /// Typed unsupported instruction shape.
        source: ScriptInitResolveError,
    },
    /// A recovered script handler could not resolve against runtime state.
    ScriptRuntime {
        /// Owning TMA clan index.
        clan_index: usize,
        /// Handler-specific diagnostic.
        message: String,
    },
    /// The mission exceeds the nine constructed System rows.
    MissionSystemRowsCapacity {
        /// Original number of source rows.
        count: usize,
    },
    /// A clan's initial AI record slots exceeded the Rust allocation budget or could not be reserved.
    MissionAiRecordSlots {
        /// Owning TMA clan index.
        clan_index: usize,
        /// Raw second-resource tag interpreted as unsigned bits.
        raw_count: u32,
        /// Slots already reserved for earlier clans in this mission.
        allocated_slots: usize,
        /// Budget or allocation diagnostic.
        message: String,
    },
    /// `NRes` decode error.
    Nres {
        /// Resource path.
        path: String,
        /// Source error.
        source: NresError,
    },
    /// A loaded clan's second TMA resource could not be decoded as a TRF table.
    ResearchTrf {
        /// Owning TMA clan index.
        clan_index: usize,
        /// Resolved resource path.
        path: String,
        /// TRF decode diagnostic.
        source: ResearchError,
    },
    /// A clan's research path is not representable by the supported ASCII path layer.
    ResearchTrfPath {
        /// Owning TMA clan index.
        clan_index: usize,
        /// Raw C-string bytes before path normalization.
        path: Vec<u8>,
    },
    /// Mission decode error.
    Mission {
        /// Resource path.
        path: String,
        /// Source error.
        source: MissionError,
    },
    /// Terrain disk format error.
    TerrainFormat {
        /// Resource path.
        path: String,
        /// Source error.
        source: TerrainFormatError,
    },
    /// Terrain runtime build error.
    Terrain(fparkan_assets::TerrainError),
    /// Prototype graph errors.
    PrototypeGraph {
        /// Root failures.
        failures: Vec<PrototypeGraphFailure>,
    },
    /// Asset preparation errors.
    AssetPreparation {
        /// Mission key.
        mission: String,
        /// Source error.
        source: AssetPreparationError,
    },
    /// A native Behavior profile could not be found or decoded.
    BehaviorProfile {
        /// Behavior profile archive path.
        path: String,
        /// Selected `.var` entry name.
        entry: String,
        /// Entry, field, or format diagnostic.
        message: String,
    },
    /// A Behavior resource tick could not resolve a required runtime value.
    BehaviorDistributorTick {
        /// TMA clan whose distributor could not complete its tick.
        clan_index: usize,
        /// Unsupported query, property, or arithmetic detail.
        message: String,
    },
    /// World error.
    World(fparkan_world::WorldError),
    /// Reference movement input or terrain query failed.
    Movement(String),
    /// Invalid or unavailable player construction order.
    Production(String),
    /// Staged mission world was torn down after a registration-phase failure.
    RegistrationTeardown {
        /// Registered objects before the forced failure.
        registered_objects: usize,
        /// Objects released by normal world shutdown.
        released_objects: usize,
        /// Managers were released after objects.
        managers_released: bool,
    },
}

/// Advances one object toward an explicit XY target and snaps it to terrain.
///
/// This is a deterministic reference controller, not recovered original AI.
///
/// # Errors
///
/// Returns an error when the input is invalid, the mission/object is absent,
/// the source transform is non-finite, or the requested point has no terrain
/// surface.
pub fn advance_reference_movement(
    engine: &mut Engine,
    original_id: OriginalObjectId,
    target_xy: [f32; 2],
    max_step: f32,
) -> Result<bool, EngineError> {
    if !target_xy
        .iter()
        .chain(std::iter::once(&max_step))
        .all(|v| v.is_finite())
        || max_step <= 0.0
    {
        return Err(EngineError::Movement(
            "target and max_step must be finite; max_step must be positive".to_string(),
        ));
    }
    let terrain = engine
        .loaded
        .as_ref()
        .ok_or_else(|| EngineError::Movement("mission terrain is unavailable".to_string()))?
        .terrain
        .clone();
    let handle = handle_by_original_id(&engine.world, original_id).ok_or_else(|| {
        EngineError::Movement(format!("original object {} is unavailable", original_id.0))
    })?;
    let mut transform = transform_state(&engine.world, handle)?;
    let position = transform.position.map(f32::from_bits);
    if !position.iter().all(|v| v.is_finite()) {
        return Err(EngineError::Movement(
            "object transform is non-finite".to_string(),
        ));
    }
    let dx = target_xy[0] - position[0];
    let dy = target_xy[1] - position[1];
    let distance = dx.hypot(dy);
    let reached = distance <= max_step;
    let ratio = if reached { 1.0 } else { max_step / distance };
    let x = position[0] + dx * ratio;
    let y = position[1] + dy * ratio;
    let z = terrain
        .height_at([x, y])
        .map_err(|err| EngineError::Movement(err.to_string()))?
        .ok_or_else(|| {
            EngineError::Movement("movement target lies outside terrain surface".to_string())
        })?;
    transform.position = [x.to_bits(), y.to_bits(), z.to_bits()];
    set_transform(&mut engine.world, handle, transform)?;
    Ok(reached)
}

impl From<fparkan_world::WorldError> for EngineError {
    fn from(value: fparkan_world::WorldError) -> Self {
        Self::World(value)
    }
}

impl std::fmt::Display for EngineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingVfs => write!(f, "mission loading requires a VFS service"),
            Self::ManualProfile { path, message } => {
                write!(f, "World3D.dll RVA 0xb4d0, {path}: {message}")
            }
            Self::ManualProfileSource { message } => {
                write!(f, "AniMesh.dll RVA 0x3470 manual profile: {message}")
            }
            Self::Path {
                role,
                value,
                source,
            } => {
                write!(f, "invalid {role} path '{value}': {source}")
            }
            Self::Vfs { path, source } => write!(f, "{path}: {source}"),
            Self::Script { path, message } => write!(f, "{path}: script decode failed: {message}"),
            Self::VarSet { path, message } => write!(f, "{path}: varset decode failed: {message}"),
            Self::ScriptInit {
                clan_index,
                message,
            } => write!(f, "clan {clan_index}: script Init failed: {message}"),
            Self::ScriptInitUnsupported {
                clan_index,
                path,
                event_index,
                instruction_index,
                source,
            } => write!(
                f,
                "{path}: clan {clan_index} Init event {event_index} instruction {instruction_index} is unsupported: {source}"
            ),
            Self::ScriptRuntime {
                clan_index,
                message,
            } => write!(f, "clan {clan_index}: script runtime failed: {message}"),
            Self::MissionSystemRowsCapacity { count } => write!(
                f,
                "iron3d.dll RVA 0xa11ab..0xa11e3: {count} source rows exceed the nine constructed System rows; behavior beyond this boundary is unverified"
            ),
            Self::MissionAiRecordSlots {
                clan_index,
                raw_count,
                allocated_slots,
                message,
            } => write!(
                f,
                "clan {clan_index} AI initial slots (unsigned raw count {raw_count}, after {allocated_slots} mission slots): {message}"
            ),
            Self::Nres { path, source } => write!(f, "{path}: {source}"),
            Self::ResearchTrf {
                clan_index,
                path,
                source,
            } => write!(f, "clan {clan_index} research TRF {path}: {source}"),
            Self::ResearchTrfPath { clan_index, path } => write!(
                f,
                "clan {clan_index} research TRF path contains non-ASCII bytes: {path:?}"
            ),
            Self::Mission { path, source } => write!(f, "{path}: {source}"),
            Self::TerrainFormat { path, source } => write!(f, "{path}: {source}"),
            Self::Terrain(source) => write!(f, "{source}"),
            Self::PrototypeGraph { failures } => {
                write!(f, "mission prototype graph has {} failures", failures.len())
            }
            Self::AssetPreparation { mission, source } => {
                write!(f, "{mission}: asset preparation failed: {source}")
            }
            Self::BehaviorProfile {
                path,
                entry,
                message,
            } => write!(f, "{path}:{entry}: Behavior profile failed: {message}"),
            Self::BehaviorDistributorTick {
                clan_index,
                message,
            } => write!(f, "Behavior resource tick for clan {clan_index}: {message}"),
            Self::World(source) => write!(f, "{source}"),
            Self::Movement(message) => write!(f, "reference movement: {message}"),
            Self::Production(message) => write!(f, "factory: {message}"),
            Self::RegistrationTeardown {
                registered_objects,
                released_objects,
                managers_released,
            } => write!(
                f,
                "mission registration failed after {registered_objects} objects; teardown released {released_objects}, managers_released={managers_released}"
            ),
        }
    }
}

impl std::error::Error for EngineError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Path { source, .. } => Some(source),
            Self::Vfs { source, .. } => Some(source),
            Self::Nres { source, .. } => Some(source),
            Self::ResearchTrf { source, .. } => Some(source),
            Self::Mission { source, .. } => Some(source),
            Self::TerrainFormat { source, .. } => Some(source),
            Self::ScriptInitUnsupported { source, .. } => Some(source),
            Self::Terrain(source) => Some(source),
            Self::World(source) => Some(source),
            Self::AssetPreparation { source, .. } => Some(source),
            Self::MissingVfs
            | Self::ManualProfile { .. }
            | Self::ManualProfileSource { .. }
            | Self::Script { .. }
            | Self::VarSet { .. }
            | Self::ScriptInit { .. }
            | Self::ScriptRuntime { .. }
            | Self::MissionSystemRowsCapacity { .. }
            | Self::MissionAiRecordSlots { .. }
            | Self::Movement(_)
            | Self::Production(_)
            | Self::ResearchTrfPath { .. }
            | Self::PrototypeGraph { .. }
            | Self::BehaviorProfile { .. }
            | Self::BehaviorDistributorTick { .. }
            | Self::RegistrationTeardown { .. } => None,
        }
    }
}

/// Creates an engine with the supplied services.
pub fn create(services: EngineServices) -> Result<Engine, EngineError> {
    Ok(Engine {
        services,
        control_globals: control::globals::ControlGlobals::new(),
        world: new_world(WorldConfig),
        loaded: None,
        pending_scene_game: None,
        behavior_rng_state: INITIAL_BEHAVIOR_RNG_STATE,
        behavior_point_rng_state: 1,
        ai_rng_state: 1,
        autodemo_combat: None,
        autodemo_reinforcements: None,
        production: None,
        destruction_effects: None,
        shield_impacts: None,
    })
}

/// Construct the nine System rows at windowed game launch, before mission loading.
///
/// # Errors
/// Returns an error if this engine already owns a mission or pending rows.
pub fn construct_mission_system_rows(engine: &mut Engine) -> Result<(), &'static str> {
    if engine.loaded.is_some() || engine.pending_scene_game.is_some() {
        return Err("mission System rows already have an owner");
    }
    engine.pending_scene_game = Some(Box::new(scene_game::SceneGame::new()));
    Ok(())
}

/// Loads a mission transactionally and runs the recovered initial script subset.
///
/// `startup_input.queue_time_ms` is the caller-supplied 32-bit queue-clock
/// sample used to initialize the first Behavior deadline for each script bundle.
/// `startup_input.research_creation_gate` explicitly controls whether full
/// startup loads per-clan research tables; it is not inferred from mission mode
/// or path. This runtime entry point does not acquire the native queue clock or
/// reproduce the full SuperAI host lifecycle.
///
/// # Errors
///
/// Returns [`EngineError`] if VFS services are missing, mission paths are
/// invalid, required files cannot be read, disk formats fail validation, terrain
/// runtime data cannot be built, prototype graph roots do not resolve, object
/// registration fails, or a full mission's first `Init` contains an unsupported
/// action form.
pub fn load_mission(
    engine: &mut Engine,
    request: MissionRequest,
    startup_input: MissionStartupInput,
) -> Result<LoadedMission, EngineError> {
    load_mission_with_options(
        engine,
        request,
        MissionLoadOptions::default(),
        Some(startup_input),
        None,
    )
}

/// Loads the mission world even when a clan reaches an unsupported `Init` instruction.
/// Keeps the supported prefix and records the stop in the clan's execution status.
/// Starts AutoDemo reinforcements in the gameplay loader.
///
/// # Errors
///
/// Malformed data and other mission load errors still abort loading.
pub fn load_mission_with_init_stubs(
    engine: &mut Engine,
    request: MissionRequest,
    startup_input: MissionStartupInput,
) -> Result<LoadedMission, EngineError> {
    load_gameplay_mission(engine, request, startup_input, None)
}

/// Loads a mission using the bounded static-preview asset scope.
///
/// This mode preserves map, TMA, graph, construction and registration work,
/// but visits only the first mission root. It is intended solely for the
/// opt-in static Vulkan preview and must not be used for normal gameplay,
/// where all reachable assets remain required.
///
/// # Errors
///
/// Returns [`EngineError`] under the same decoding, graph, terrain and world
/// conditions as [`load_mission`], plus asset errors for the roots examined by
/// the preview scope.
pub fn load_mission_static_preview(
    engine: &mut Engine,
    request: MissionRequest,
) -> Result<LoadedMission, EngineError> {
    load_mission_with_options(
        engine,
        request,
        MissionLoadOptions {
            asset_scope: MissionAssetScope::FirstMeshPreview,
            ..MissionLoadOptions::default()
        },
        None,
        None,
    )
}

/// Loads a static preview for the first requested non-zero count of mission roots.
///
/// Normal gameplay still uses [`load_mission`] and always resolves every root.
///
/// # Errors
///
/// Returns [`EngineError`] under the same conditions as
/// [`load_mission_static_preview`].
pub fn load_mission_static_preview_roots(
    engine: &mut Engine,
    request: MissionRequest,
    root_count: NonZeroUsize,
) -> Result<LoadedMission, EngineError> {
    load_mission_with_options(
        engine,
        request,
        MissionLoadOptions {
            asset_scope: MissionAssetScope::PreviewRoots(root_count),
            ..MissionLoadOptions::default()
        },
        None,
        None,
    )
}

fn load_mission_with_options(
    engine: &mut Engine,
    request: MissionRequest,
    options: MissionLoadOptions,
    startup_input: Option<MissionStartupInput>,
    build_scheme: Option<(&NormalizedPath, &[(String, String)])>,
) -> Result<LoadedMission, EngineError> {
    load_mission_scene(engine, request, options, startup_input, build_scheme, None)
}

fn load_mission_scene(
    engine: &mut Engine,
    request: MissionRequest,
    options: MissionLoadOptions,
    startup_input: Option<MissionStartupInput>,
    build_scheme: Option<(&NormalizedPath, &[(String, String)])>,
    assembly: Option<&mut dyn control::timeline::owner_mesh::startup::SceneAssembly>,
) -> Result<LoadedMission, EngineError> {
    // Preview never consumes the pending game. On failure return the same
    // allocation to its launch owner; the previously loaded mission is intact.
    let mut game = if options.asset_scope == MissionAssetScope::Full {
        engine.pending_scene_game.take()
    } else {
        None
    };
    let restore = game.is_some();
    let result = load_mission_scene_with_game(
        engine,
        request,
        options,
        startup_input,
        build_scheme,
        assembly,
        &mut game,
    );
    if restore && result.is_err() {
        if let Some(game) = game.as_deref_mut() {
            game.system_mut().players_mut().clear();
        }
        engine.pending_scene_game = game;
    }
    result
}

fn load_mission_scene_with_game(
    engine: &mut Engine,
    request: MissionRequest,
    options: MissionLoadOptions,
    startup_input: Option<MissionStartupInput>,
    build_scheme: Option<(&NormalizedPath, &[(String, String)])>,
    mut assembly: Option<&mut dyn control::timeline::owner_mesh::startup::SceneAssembly>,
    scene_game: &mut Option<Box<scene_game::SceneGame>>,
) -> Result<LoadedMission, EngineError> {
    let mut vfs = engine.services.vfs.clone().ok_or(EngineError::MissingVfs)?;
    let mission_path = normalize_engine_path("mission", &request.key)?;
    let mission_bytes = read_vfs(&vfs, &mission_path)?;
    let config: Arc<[u8]> = if options.asset_scope == MissionAssetScope::Full {
        let config_path = mission_path.as_str().rsplit_once('/').map_or_else(
            || "mission.cfg".to_owned(),
            |(directory, _)| format!("{directory}/mission.cfg"),
        );
        let config_path = normalize_engine_path("mission config", &config_path)?;
        match vfs.read(&config_path) {
            Ok(bytes) => bytes,
            Err(VfsError::NotFound(_)) => Arc::from(&[][..]),
            Err(source) => {
                return Err(EngineError::Vfs {
                    path: config_path.as_str().into(),
                    source,
                })
            }
        }
    } else {
        Arc::from(&[][..])
    };
    let customized = build_scheme.is_some_and(|(_, changes)| !changes.is_empty());
    let mut build_schemes = if let Some((scheme, changes)) = build_scheme.filter(|_| customized) {
        let (overlay, custom) = robot_designer::prepare(vfs, scheme, changes)?;
        vfs = overlay;
        vec![custom, scheme.clone()]
    } else if let Some((scheme, _)) = build_scheme {
        vec![scheme.clone()]
    } else if options.start_autodemo && request.mode == MissionMode::SingleMission {
        robot_designer::recent_mission_projects(&config)?
    } else {
        Vec::new()
    };

    let land_path =
        decode_mission_land_path(&mission_bytes, TmaProfile::Strict).map_err(|source| {
            EngineError::Mission {
                path: mission_path.as_str().to_string(),
                source,
            }
        })?;
    let MissionTerrainPaths {
        land_msh: land_msh_path,
        land_map: land_map_path,
    } = derive_mission_land_paths(&land_path).map_err(|source| EngineError::Path {
        role: "mission land",
        value: mission_path.as_str().to_string(),
        source,
    })?;
    let land_msh_nres = decode_nres_payload(read_vfs(&vfs, &land_msh_path)?).map_err(|source| {
        EngineError::Nres {
            path: land_msh_path.as_str().to_string(),
            source,
        }
    })?;
    let land_map_nres = decode_nres_payload(read_vfs(&vfs, &land_map_path)?).map_err(|source| {
        EngineError::Nres {
            path: land_map_path.as_str().to_string(),
            source,
        }
    })?;
    let build_dat_path = normalize_engine_path("BuildDat", "BuildDat.lst")?;
    let build_dat = read_vfs(&vfs, &build_dat_path)?;
    let (terrain, build_categories) =
        prepare_terrain_world(&land_msh_nres, &land_map_nres, &build_dat).map_err(|source| {
            match source {
                TerrainPreparationError::Decode(source) => EngineError::TerrainFormat {
                    path: build_dat_path.as_str().to_string(),
                    source,
                },
                TerrainPreparationError::Runtime(source) => EngineError::Terrain(source),
            }
        })?;
    let mission = decode_mission_payload(mission_bytes, TmaProfile::Strict).map_err(|source| {
        EngineError::Mission {
            path: mission_path.as_str().to_string(),
            source,
        }
    })?;
    if build_schemes.is_empty()
        && options.asset_scope == MissionAssetScope::Full
        && options.start_autodemo
        && request.mode == MissionMode::SingleMission
    {
        (vfs, build_schemes) = robot_designer::starting_designs(vfs, &mission);
    }
    let mut loaded_scripts = load_mission_scripts(&vfs, &mission, options.asset_scope, scene_game)?;
    let asset_manager = AssetManager::new(CachedResourceRepository::with_payload_cache_budget(
        vfs.clone(),
        MISSION_DECODED_PAYLOAD_CACHE_ENTRIES,
    ));
    let repository = asset_manager.repository();
    let player_scheme_count = build_schemes.len() - usize::from(customized);
    let ai_schemes = if options.start_autodemo && request.mode == MissionMode::SingleMission {
        clan_factory_schemes::available(
            &asset_manager,
            vfs.as_ref(),
            &mission,
            &loaded_scripts.bundles,
        )
    } else {
        Vec::new()
    };
    for design in &ai_schemes {
        if !build_schemes.contains(&design.path) {
            build_schemes.push(design.path.clone());
        }
    }
    let saved_start = build_schemes.len();
    if build_scheme.is_none()
        && options.asset_scope == MissionAssetScope::Full
        && options.start_autodemo
        && request.mode == MissionMode::SingleMission
    {
        let (source, projects) = saved_factory_projects::prepare(
            vfs,
            &asset_manager,
            &mission,
            &build_schemes[..player_scheme_count],
        );
        vfs = source;
        build_schemes.extend(projects);
    }
    let saved_schemes = saved_start..build_schemes.len();
    let research_trf_tables = if options.asset_scope == MissionAssetScope::Full
        && startup_input.is_some_and(|input| input.research_creation_gate)
    {
        load_mission_research_trf_tables(&vfs, &mission, &loaded_scripts.ai_startup_states)?
    } else {
        Vec::new()
    };
    let mut graph_roots: Vec<_> = mission
        .objects
        .iter()
        .map(|object| resource_name(&object.resource_name.raw))
        .collect();
    let reinforcements = if request.mode == MissionMode::AutoDemo && options.start_autodemo {
        autodemo::plan_reinforcements(&vfs, &mission, mission_path.as_str())?
    } else {
        None
    };
    let startup_reinforcements = reinforcements
        .as_ref()
        .map_or(&[][..], |plan| plan.initial.as_slice());
    graph_roots.extend(
        startup_reinforcements
            .iter()
            .map(|(resource, _)| resource_name(resource.as_bytes())),
    );
    let reserve_start = graph_roots.len();
    if let Some(plan) = &reinforcements {
        graph_roots.extend(plan.deck.iter().flat_map(|resource| {
            std::iter::repeat_with(|| resource_name(resource.as_bytes()))
                .take(plan.reserve_per_scheme)
        }));
    }
    for scheme in &build_schemes {
        graph_roots.extend(
            std::iter::repeat_with(|| resource_name(scheme.as_str().as_bytes()))
                .take(production::RESERVE_SLOTS),
        );
    }
    let construction_reserve_start = graph_roots.len();
    if options.start_autodemo && request.mode == MissionMode::SingleMission {
        graph_roots.extend(construction::reserve_schemes(
            &build_categories,
            &loaded_scripts.bundles,
        ));
    }
    let mine_reserve_start = graph_roots.len();
    let mine_scheme = (options.start_autodemo && request.mode == MissionMode::SingleMission)
        .then(|| {
            build_categories
                .iter()
                .find(|category| category.mask == mining::MINE_CLASS)
                .and_then(|category| category.unit_paths.first())
        })
        .flatten();
    let mut mine_sites = Vec::new();
    if let Some(scheme) = mine_scheme {
        for site in mission
            .extras
            .iter()
            .filter_map(mining::MineSite::from_extra)
        {
            graph_roots.push(resource_name(scheme.as_bytes()));
            mine_sites.push(site);
        }
    }
    let scoped_graph_roots = match options.asset_scope {
        MissionAssetScope::Full => graph_roots.as_slice(),
        MissionAssetScope::FirstMeshPreview => graph_roots.get(..1).unwrap_or_default(),
        MissionAssetScope::PreviewRoots(root_count) => graph_roots
            .get(..root_count.get().min(graph_roots.len()))
            .unwrap_or_default(),
    };
    let (mut prototype_graph, resolved_prototypes, mut prototype_report) =
        build_prototype_graph_report(repository, vfs.as_ref(), scoped_graph_roots);
    extend_graph_report_with_visual_dependencies(
        repository,
        &mut prototype_report,
        &mut prototype_graph,
        &resolved_prototypes,
    );
    if !prototype_report.is_success() {
        return Err(EngineError::PrototypeGraph {
            failures: prototype_report.failures.clone(),
        });
    }
    let mission_assets = match options.asset_scope {
        MissionAssetScope::Full => asset_manager.prepare_mission_assets(
            &prototype_graph.root_prototype_request_spans,
            &resolved_prototypes,
        ),
        MissionAssetScope::FirstMeshPreview => prepare_first_preview_assets(
            &asset_manager,
            &prototype_graph.root_prototype_request_spans,
            &resolved_prototypes,
        ),
        MissionAssetScope::PreviewRoots(root_count) => asset_manager.prepare_mission_assets(
            &prototype_graph.root_prototype_request_spans[..root_count
                .get()
                .min(prototype_graph.root_prototype_request_spans.len())],
            &resolved_prototypes,
        ),
    }
    .map_err(|source| EngineError::AssetPreparation {
        mission: request.key.clone(),
        source,
    })?;
    let mission_asset_plan = mission_assets.to_plan();
    let mut object_drafts: Vec<_> = mission
        .objects
        .iter()
        .enumerate()
        .map(|(index, object)| MissionObjectDraft {
            original_id: u32::try_from(index).ok().map(OriginalObjectId),
            resource_name_raw: object.resource_raw.clone(),
            raw_after_resource: object.raw_after_resource,
            identity_or_clan_raw: object.identity_or_clan_raw,
            raw_after_name: object.raw_after_name,
            unit_dat_header_flags: prototype_graph
                .root_unit_dat_header_flags
                .get(index)
                .copied()
                .flatten(),
            position: object.position,
            orientation_raw: object.orientation,
            scale: object.scale,
            visual_ids: mission_assets.visuals_for_object(index).to_vec(),
            properties: object
                .properties
                .iter()
                .map(|property| MissionObjectProperty {
                    raw_value: property.raw_value,
                    name_raw: property.name_raw.clone(),
                })
                .collect(),
            unit_components: prototype_graph
                .root_unit_components
                .get(index)
                .cloned()
                .unwrap_or_default(),
        })
        .collect();
    let mut spawn_rng = 1_u32;
    let reserve_roots = graph_roots[reserve_start..]
        .iter()
        .map(|resource| (resource.0.as_slice(), None));
    let spawned_roots = startup_reinforcements
        .iter()
        .map(|(resource, plant)| (resource.as_bytes(), Some(*plant)));
    for (offset, (resource, plant_index)) in spawned_roots.chain(reserve_roots).enumerate() {
        let index = mission.objects.len() + offset;
        let (position, clan) = if let Some(plant_index) = plant_index {
            let plant = &object_drafts[plant_index];
            (
                autodemo::reinforcement_position(
                    plant.position,
                    plant.orientation_raw,
                    plant.scale,
                    plant_index,
                    &mission_assets,
                    &terrain,
                    &mut spawn_rng,
                )?,
                plant.raw_after_resource,
            )
        } else if let Some(site) = index
            .checked_sub(mine_reserve_start)
            .and_then(|offset| mine_sites.get(offset))
        {
            (site.position, u32::MAX)
        } else {
            ([0.0; 3], u32::MAX)
        };
        object_drafts.push(MissionObjectDraft {
            original_id: Some(OriginalObjectId(index as u32)),
            resource_name_raw: resource.to_vec(),
            raw_after_resource: clan,
            identity_or_clan_raw: clan,
            raw_after_name: 0,
            unit_dat_header_flags: prototype_graph.root_unit_dat_header_flags[index],
            position,
            orientation_raw: [0.0; 3],
            scale: [1.0; 3],
            visual_ids: mission_assets.visuals_for_object(index).to_vec(),
            properties: Vec::new(),
            unit_components: prototype_graph.root_unit_components[index].clone(),
        });
    }
    let prepared_behavior_profiles = if options.asset_scope == MissionAssetScope::Full {
        prepare_behavior_profile_states(&vfs, &object_drafts)?
    } else {
        Vec::new()
    };
    let mut new_runtime_world = new_world(WorldConfig);
    let mut handles = Vec::with_capacity(object_drafts.len());
    for object in &object_drafts {
        let handle = construct_object(
            &mut new_runtime_world,
            ObjectDraft {
                original_id: object.original_id,
            },
        )?;
        set_transform(
            &mut new_runtime_world,
            handle,
            TransformState {
                position: object.position.map(f32::to_bits),
                orientation: object.orientation_raw.map(f32::to_bits),
                scale: object.scale.map(f32::to_bits),
            },
        )?;
        handles.push(handle);
    }
    let behavior_profiles = prepared_behavior_profiles
        .into_iter()
        .zip(&handles)
        .filter_map(|(profile, handle)| {
            profile.map(|profile| BehaviorProfileState {
                original_id: profile.original_id,
                handle: *handle,
                class_flags: profile.class_flags,
                profile_entry: profile.profile_entry,
                transfer_ore_off_board_bits: profile.transfer_ore_off_board_bits,
                transfer_power_out_bits: profile.transfer_power_out_bits,
                go_speed_percent_bits: profile.go_speed_percent_bits,
            })
        })
        .collect();
    let mut registered_objects = 0;
    for handle in &handles[..reserve_start] {
        if options.fail_after_registered_objects == Some(registered_objects) {
            let report = fparkan_world::shutdown(new_runtime_world);
            return Err(EngineError::RegistrationTeardown {
                registered_objects,
                released_objects: report.released_objects.len(),
                managers_released: report.managers_released,
            });
        }
        register_object(&mut new_runtime_world, *handle)?;
        registered_objects += 1;
    }

    let behavior_distributors = if options.asset_scope == MissionAssetScope::Full {
        let visible_clan_indices = loaded_scripts
            .bundles
            .iter()
            .map(|bundle| bundle.clan_index)
            .filter(|clan_index| {
                *clan_index < mission.clans.len()
                    && *clan_index <= LAST_SUPER_AI_TABLE_INDEX as usize
            })
            .collect::<Vec<_>>();
        let mut distributors = mission
            .clans
            .iter()
            .enumerate()
            .map(|(clan_index, _)| BehaviorDistributorState {
                clan_index,
                super_ai_visible: visible_clan_indices.contains(&clan_index),
                registered_objects: Vec::new(),
            })
            .collect::<Vec<_>>();

        for (draft, handle) in object_drafts.iter().zip(&handles) {
            let Some(class_flags) = draft.unit_dat_header_flags else {
                continue;
            };
            if !has_behavior_registration_key(class_flags) {
                continue;
            }
            let Some(clan_index) = behavior_clan_for_selector(
                draft.raw_after_resource,
                mission.clans.len(),
                &visible_clan_indices,
            ) else {
                continue;
            };
            let Some(original_id) = draft.original_id else {
                continue;
            };
            add_behavior_registered_object(
                &mut distributors[clan_index],
                BehaviorRegisteredObject {
                    original_id,
                    handle: *handle,
                    selector: draft.raw_after_resource,
                    class_flags,
                    share: 0.0,
                    native_tail: [0; 5],
                },
            );
        }
        distributors
    } else {
        Vec::new()
    };

    let behavior_ore_states = if options.asset_scope == MissionAssetScope::Full {
        // Property callbacks also run for Unit DAT objects that do not join a distributor.
        object_drafts
            .iter()
            .zip(&handles)
            .filter_map(|(draft, handle)| {
                Some(initialize_behavior_ore_state(
                    draft.original_id?,
                    *handle,
                    draft.unit_dat_header_flags?,
                    &draft.properties,
                ))
            })
            .collect()
    } else {
        Vec::new()
    };

    let mut first_factory2_asset_error = None;
    let mut control_meshes = HashMap::new();
    let mut control_device_tables = if options.asset_scope == MissionAssetScope::Full {
        let mut factory2_pair_cache = HashMap::new();
        object_drafts
            .iter()
            .zip(&handles)
            .enumerate()
            .map(|(object_index, (draft, handle))| {
                let prototype_span = prototype_graph
                    .root_prototype_request_spans
                    .get(object_index);
                let native_control_class = native_control_class_for_root(
                    draft.unit_dat_header_flags,
                    prototype_span,
                    &resolved_prototypes,
                );
                let mut resolve_factory2_pair = |pair: &Factory2StringPair| {
                    if first_factory2_asset_error.is_some() {
                        return Factory2PairOutcome::Unrepresentable;
                    }
                    let cache_key = pair.cache_key();
                    if let Some(outcome) = factory2_pair_cache.get(&cache_key) {
                        return *outcome;
                    }
                    match resolve_factory2_pair_from_assets(
                        &asset_manager,
                        vfs.as_ref(),
                        pair,
                    ) {
                        Ok(outcome) => {
                            factory2_pair_cache.insert(cache_key, outcome);
                            outcome
                        }
                        Err(error) => {
                            first_factory2_asset_error = Some(error);
                            Factory2PairOutcome::Unrepresentable
                        }
                    }
                };
                // Reserve handles are discarded after the asset projection.
                // Only live class-4 objects own a physical mesh.
                let mut mesh = native_control_class
                    .filter(|class| object_index < reserve_start && class.class_id == 4)
                    .map(|_| Ok(control::timeline::owner_mesh::PhysicalOwner::default()));
                let scene = assembly.as_deref_mut().filter(|_| mesh.is_some());
                let scene = scene.and_then(|host| {
                    host.begin_owner(object_index, *handle, draft, &terrain, &mission_assets)
                        .then_some(host)
                });
                let projection = build_control_component_chain(
                    object_index,
                    draft,
                    &mission_assets,
                    prototype_span,
                    &resolved_prototypes,
                    native_control_class,
                    &mut resolve_factory2_pair,
                    mesh.as_mut(),
                    scene,
                );
                if let (Ok(_), Some(mesh)) = (&projection, mesh) {
                    control_meshes.insert(*handle, mesh);
                }
                match projection {
                    Ok(projection) => projection.into_table(
                        draft.original_id,
                        *handle,
                        native_control_class,
                    ),
                    Err(reason) => MissionControlDeviceTableState {
                        original_id: draft.original_id,
                        handle: *handle,
                        status: MissionControlDeviceTableStatus::Unavailable(reason.clone()),
                        timeline: Default::default(),
                        native_control_class,
                        owner_profile: None,
                        projectile_resistance: Err(
                            MissionControlOwnerProfileLoadProjectionUnavailableReason::DeviceTableUnavailable(
                                reason.clone(),
                            ),
                        ),
                        node_provider_maximum_amount_bits: None,
                        node_provider_amount_bits: None,
                        node_provider_dirty: false,
                        node_provider_depletion_marked: false,
                        node_provider_distribution_suspended: false,
                        current_output_rate_5dc_bits: 0,
                        current_output_rate_5e0_bits: 0,
                        node_provider_status:
                            MissionControlNodeProviderTableStatus::Unavailable(
                                MissionControlNodeProviderTableUnavailableReason::DeviceTableUnavailable(
                                    reason,
                                ),
                            ),
                    },
                }
            })
            .collect()
    } else {
        Vec::new()
    };
    if let Some(source) = first_factory2_asset_error {
        let _ = fparkan_world::shutdown(new_runtime_world);
        return Err(EngineError::AssetPreparation {
            mission: request.key.clone(),
            source,
        });
    }
    let mut behavior_control_groupings = if options.asset_scope == MissionAssetScope::Full {
        control_device_tables
            .iter()
            .map(project_mission_behavior_control_grouping)
            .collect()
    } else {
        Vec::new()
    };

    let mut mission_events = if options.asset_scope == MissionAssetScope::Full {
        MissionEvents::with_placed_objects(
            &mut new_runtime_world,
            &object_drafts,
            &handles,
            mission.clans.len(),
            &config,
        )?
    } else {
        MissionEvents::default()
    };
    let mut next_behavior_rng_state = engine.behavior_rng_state;
    let mut init_orders = Vec::new();
    if options.asset_scope == MissionAssetScope::Full {
        let queue_time_ms = startup_input
            .expect("full mission loading requires startup inputs")
            .queue_time_ms;
        mission_events.start_ms = queue_time_ms;
        if let Err(error) = start_mission_scripts(
            scene_game
                .as_deref()
                .expect("full mission has populated System")
                .system()
                .players(),
            &mut loaded_scripts,
            queue_time_ms,
            &mut next_behavior_rng_state,
            if options.allow_partial_init {
                InitPolicy::KeepPrefix
            } else {
                InitPolicy::Strict
            },
            |clan, mask| {
                Some(mission_events.count_clan_mask(
                    &new_runtime_world,
                    &behavior_distributors,
                    clan,
                    mask,
                ))
            },
            &mut init_orders,
        ) {
            let _ = fparkan_world::shutdown(new_runtime_world);
            return Err(error);
        }
    }

    let summary = LoadedMission {
        key: request.key,
        path_count: mission.paths.len(),
        clan_count: mission.clans.len(),
        object_count: mission.objects.len(),
        extra_count: mission.extras.len(),
        land_msh_path: land_msh_path.as_str().to_string(),
        land_map_path: land_map_path.as_str().to_string(),
        build_category_count: build_categories.len(),
        areal_count: terrain.areal_count(),
        surface_count: terrain.surface_count(),
        registered_objects,
        graph_unit_reference_count: prototype_report.unit_reference_count,
        graph_direct_reference_count: prototype_report.direct_reference_count,
        graph_unit_component_count: prototype_report.unit_component_count,
        graph_root_count: prototype_report.root_count,
        graph_node_count: prototype_graph.nodes.len(),
        graph_edge_count: prototype_graph.edges.len(),
        asset_visual_count: mission_asset_plan.visual_count,
        graph_resolved_count: prototype_report.resolved_count,
        graph_mesh_dependency_count: prototype_report.mesh_dependency_count,
        graph_failure_count: prototype_report.failures.len(),
        graph_wear_request_count: prototype_report.wear_request_count,
        graph_wear_resolved_count: prototype_report.wear_resolved_count,
        graph_material_slot_count: prototype_report.material_slot_count,
        graph_material_resolved_count: prototype_report.material_resolved_count,
        graph_texture_request_count: prototype_report.texture_request_count,
        graph_texture_resolved_count: prototype_report.texture_resolved_count,
        graph_lightmap_request_count: prototype_report.lightmap_request_count,
        graph_lightmap_resolved_count: prototype_report.lightmap_resolved_count,
        asset_model_count: mission_asset_plan.model_count,
        asset_material_count: mission_asset_plan.material_count,
        asset_texture_count: mission_asset_plan.texture_count,
        asset_lightmap_count: mission_asset_plan.lightmap_count,
        script_bundle_count: loaded_scripts.bundles.len(),
        script_event_count: loaded_scripts
            .bundles
            .iter()
            .map(|bundle| bundle.package.events.len())
            .sum(),
        script_varset_declaration_count: loaded_scripts
            .bundles
            .first()
            .map_or(0, |bundle| bundle.varset.declarations.declarations.len()),
        script_init_state_count: loaded_scripts.init_states.len(),
        script_varset_state_count: loaded_scripts.varset_states.len(),
    };

    let mut unit_patrol = if options.start_autodemo {
        match request.mode {
            MissionMode::AutoDemo => unit_patrol::UnitPatrol::new(
                &mission,
                &object_drafts[..reserve_start],
                &handles[..reserve_start],
            ),
            MissionMode::SingleMission => (init_orders.iter().any(|order| {
                matches!(
                    order,
                    clan_script_init::InitOrder::Patrol(_) | clan_script_init::InitOrder::Unit(_)
                )
            }) || loaded_scripts
                .bundles
                .iter()
                .find(|bundle| bundle.clan_index == 0)
                .is_some_and(|bundle| {
                    bundle.package.events.iter().any(|event| {
                        event.name_raw.as_slice() == b"Mission\0"
                            && event.instructions.iter().any(|instruction| {
                                instruction.dispatch_selector()
                                    == fparkan_script::ScriptDispatchSelector::Handler(15)
                            })
                    })
                }))
            .then(unit_patrol::UnitPatrol::scripted),
        }
    } else {
        None
    };
    let guard_clans: Vec<_> =
        if options.start_autodemo && request.mode == MissionMode::SingleMission {
            mission
                .clans
                .iter()
                .enumerate()
                .map(|(index, clan)| {
                    clan.mode == 2
                        && loaded_scripts.bundles.iter().any(|bundle| {
                            bundle.clan_index == index
                                && matches!(
                                    bundle.init_execution,
                                    MissionScriptInitExecution::Unsupported { .. }
                                )
                        })
                })
                .collect()
        } else {
            Vec::new()
        };
    let standalone_mission = mission_path
        .as_str()
        .split('/')
        .nth(1)
        .is_some_and(|directory| {
            directory
                .get(..7)
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case("Single."))
        });
    if standalone_mission {
        let scripted_patrol = unit_patrol.is_some();
        let mut patrol = unit_patrol
            .take()
            .unwrap_or_else(unit_patrol::UnitPatrol::scripted);
        for bundle in &loaded_scripts.bundles {
            if guard_clans.get(bundle.clan_index) != Some(&true) {
                continue;
            }
            patrol.approximate_factory_raid(
                &new_runtime_world,
                &mission,
                &object_drafts[..reserve_start],
                &handles[..reserve_start],
                bundle,
                &bundle.varset.declarations,
            );
        }
        if patrol.factory_raid_clans != 0 || scripted_patrol {
            unit_patrol = Some(patrol);
        }
    }
    let mut clan_ai_events = clan_ai_events::ClanAiEvents::default();
    for order in init_orders {
        match order {
            clan_script_init::InitOrder::ResearchCatalog {
                clan,
                instruction_index,
            } => clan_research::initialize(
                vfs.as_ref(),
                repository,
                &mission,
                &mut clan_ai_events,
                &mut loaded_scripts.bundles,
                clan,
                instruction_index,
            ),
            clan_script_init::InitOrder::BaseRadius { clan, limit } => {
                clan_ai_events.set_base_radius(clan, limit);
            }
            clan_script_init::InitOrder::Patrol(order) => {
                let Some(patrol) = &mut unit_patrol else {
                    continue;
                };
                if let Some((handle, center)) =
                    order.apply(patrol, &mission, &object_drafts, &new_runtime_world)
                {
                    eprintln!(
                        "script_init_patrol unit={} id={} target={:?}",
                        handle.slot, order.actor_id, center
                    );
                }
            }
            clan_script_init::InitOrder::Reserve { clan, id, reserved } => {
                mission_events.set_reservation(&mission, &new_runtime_world, clan, id, reserved);
            }
            clan_script_init::InitOrder::Unit(order) => {
                let Some(patrol) = &mut unit_patrol else {
                    continue;
                };
                patrol.script_order(&new_runtime_world, &mission, &object_drafts, order);
            }
        }
    }
    let periodic_ai =
        options.start_autodemo
            && loaded_scripts.bundles.iter().any(|bundle| {
                mission.clans[bundle.clan_index].mode == 2
                    && bundle.package.events.iter().any(|event| {
                        event.name_raw == b"Problems0\0" && !event.instructions.is_empty()
                    })
            });
    let animals = options.start_autodemo
        && object_drafts[..reserve_start]
            .iter()
            .any(|draft| draft.unit_dat_header_flags == Some(projectile::ANIMAL_UNIT_CLASS));
    if animals {
        let migration = animal_migration::AnimalMigration::from_mission(
            &new_runtime_world,
            &mission,
            &object_drafts[..reserve_start],
            &handles[..reserve_start],
        );
        if !migration.is_empty() {
            unit_patrol
                .get_or_insert_with(unit_patrol::UnitPatrol::scripted)
                .set_animal_migration(migration);
        }
    }
    let autodemo_combat =
        (unit_patrol.is_some() || guard_clans.contains(&true) || periodic_ai || animals).then(
            || {
                unit_combat::AutoDemoCombat::new(
                    &vfs,
                    &mission,
                    &object_drafts,
                    &handles,
                    &mission_assets,
                    reserve_start,
                    guard_clans,
                )
            },
        );
    for &handle in &handles[reserve_start..] {
        fparkan_world::request_delete(&mut new_runtime_world, handle)?;
    }
    let mut reserve_controls = if graph_roots.len() > reserve_start {
        behavior_control_groupings.truncate(reserve_start);
        control_device_tables.split_off(reserve_start)
    } else {
        Vec::new()
    };
    let mine_controls = reserve_controls.split_off(mine_reserve_start - reserve_start);
    let construction_controls =
        reserve_controls.split_off(construction_reserve_start - reserve_start);
    let construction =
        construction::Construction::new(construction_reserve_start, construction_controls);
    for (site, control) in mine_sites.iter_mut().zip(mine_controls) {
        site.control = Some(control);
    }
    mining::MineSite::bind_placed_mines(&mut mine_sites, &object_drafts[..reserve_start]);
    let (autodemo_reinforcements, production) = if !build_schemes.is_empty() {
        (
            None,
            Some({
                let mut production = production::Production::new(
                    reserve_start,
                    build_schemes,
                    player_scheme_count,
                    customized,
                    ai_schemes,
                    reserve_controls,
                    &object_drafts[..construction_reserve_start],
                )?;
                production.scheme_vfs = Some(vfs.clone());
                production.saved_schemes = saved_schemes;
                production
            }),
        )
    } else {
        (
            reinforcements.map(|plan| {
                autodemo::LiveReinforcements::new(plan, reserve_start, spawn_rng, reserve_controls)
            }),
            None,
        )
    };
    let local_hero = (request.mode == MissionMode::SingleMission)
        .then(|| {
            mission_events.starting_hero(&new_runtime_world, fparkan_world::OwnerId(0), |handle| {
                control_device_tables.iter().any(|table| {
                    table.handle == handle
                        && table.native_control_class.is_some()
                        && !table.node_provider_depletion_marked
                })
            })
        })
        .flatten();
    let chassis_resources = CachedResourceRepository::new(vfs.clone());
    let unit_chassis_flags = unit_chassis::load_flags(&chassis_resources, &object_drafts);
    let manual_profile = if let Some((hero, index)) = local_hero.and_then(|hero| {
        handles
            .iter()
            .position(|&handle| handle == hero)
            .map(|index| (hero, index))
    }) {
        let class = control_device_tables
            .iter()
            .find(|table| table.handle == hero)
            .and_then(|table| table.native_control_class);
        if let Some(draft) = object_drafts.get(index) {
            unit_chassis::manual_profile_source(&chassis_resources, draft, class)?
        } else {
            None
        }
    } else {
        None
    };
    let hero_look = hero_look::HeroLook::load(
        vfs.as_ref(),
        manual_profile
            .as_ref()
            .map(unit_chassis::ManualProfileSource::table_name),
        true,
    )?
    .unwrap_or_else(hero_look::HeroLook::unbound);
    engine.world = new_runtime_world;
    engine.behavior_rng_state = next_behavior_rng_state;
    engine.autodemo_combat = autodemo_combat;
    engine.autodemo_reinforcements = autodemo_reinforcements;
    engine.production = production;
    if let Some(effects) = engine.destruction_effects.as_mut() {
        effects.clear();
    }
    if let Some(impacts) = engine.shield_impacts.as_mut() {
        impacts.clear();
    }
    let free_research = research::FreeResearch::new(&object_drafts[..reserve_start]);
    let unit_serials = strategic_roster::UnitSerials::placed(
        &engine.world,
        &object_drafts[..reserve_start],
        &handles,
    );
    engine.loaded = Some(LoadedMissionState {
        summary: summary.clone(),
        mission,
        terrain,
        build_categories,
        prototype_graph,
        prototype_report,
        shield_spheres: projectile_shield::prepare_shield_spheres(&mission_assets, &object_drafts),
        mission_assets,
        asset_plan: mission_asset_plan,
        object_drafts,
        unit_chassis_flags,
        unit_serials,
        behavior_distributors,
        behavior_ore_states,
        behavior_profiles,
        control_device_tables,
        control_meshes,
        behavior_control_groupings,
        research_trf_tables,
        free_research,
        laboratories: Default::default(),
        control_resources: Default::default(),
        radar: Default::default(),
        scene_game: scene_game.take(),
        ai_startup_states: loaded_scripts.ai_startup_states,
        script_bundles: loaded_scripts.bundles,
        script_init_states: loaded_scripts.init_states,
        script_varset_states: loaded_scripts.varset_states,
        mission_events,
        capture_barrier: None,
        clan_ai_events,
        mine_sites,
        construction,
        unit_patrol,
        self_destructs: Vec::new(),
        player_pitch_bits: 0,
        player_gait: Default::default(),
        cockpit_speed: 0.0,
        hero_walk_velocity: [0.0; 2],
        hero_look,
        boarding: None,
        local_hero,
        script_host_mode: request.mode,
        // Fresh IGame construction seeds this field with 5; this is not the
        // later status-4 transition performed after native game initialization.
        script_host_status: INITIAL_SCRIPT_HOST_STATUS,
        script_outcome: MissionScriptOutcome::Active,
    });
    Ok(summary)
}

fn prepare_first_preview_assets<R: ResourceRepository>(
    asset_manager: &AssetManager<R>,
    root_spans: &[std::ops::Range<usize>],
    prototypes: &[fparkan_prototype::EffectivePrototype],
) -> Result<MissionAssets, AssetPreparationError> {
    for span in root_spans {
        let assets =
            asset_manager.prepare_mission_assets(std::slice::from_ref(span), prototypes)?;
        if !assets.models.is_empty() {
            return Ok(assets);
        }
    }
    Ok(MissionAssets::default())
}

/// Steps the world and due Behavior resource distributors at an explicit queue clock.
///
/// Resource updates are prepared before queued world commands and deferred deletion,
/// and published only after the world step succeeds. The periodic script event
/// then updates the active clan's varset through its supported numeric prefix.
///
/// # Errors
///
/// Returns [`EngineError`] when the resource or world step fails; neither stage
/// publishes partial state on failure.
pub fn step_headless(
    engine: &mut Engine,
    input: InputSnapshot,
    queue_time_ms: u32,
) -> Result<FrameResult, EngineError> {
    let mut resources = prepare_loaded_mission_resources(engine, queue_time_ms)?;
    let mut crt = resources
        .as_ref()
        .map_or(engine.behavior_rng_state, |resources| resources.rng_state);
    let mut point_rng = engine.behavior_point_rng_state;
    let patrol = engine
        .loaded
        .as_ref()
        .and_then(|mission| {
            let patrol = mission.unit_patrol.as_ref()?;
            let targets = engine
                .autodemo_combat
                .as_ref()
                .map_or_else(Vec::new, |combat| {
                    combat.targets(
                        &engine.world,
                        &mission.mission_assets,
                        Some(patrol),
                        &mission.control_device_tables,
                    )
                });
            Some(patrol.prepare(
                &engine.world,
                mission,
                queue_time_ms,
                &targets,
                &mut crt,
                &mut point_rng,
            ))
        })
        .transpose()?;
    if let Some(patrol) = &patrol {
        patrol.apply_poses(&mut engine.world)?;
    }
    let mut snapshot = match step(&mut engine.world, &input) {
        Ok(snapshot) => snapshot,
        Err(error) => {
            if let Some(patrol) = patrol {
                patrol.restore_poses(&mut engine.world)?;
            }
            return Err(error.into());
        }
    };
    if let Some(mission) = &mut engine.loaded {
        cockpit_speedometer::record_route_speed(mission, patrol.as_ref());
        if let Some(patrol) = patrol {
            mission.unit_patrol = Some(patrol.state);
        }
    }
    if let Some(resources) = &mut resources {
        resources.rng_state = crt;
    }
    engine.behavior_point_rng_state = point_rng;
    if let Some(resources) = resources {
        resources.apply(engine);
    } else {
        engine.behavior_rng_state = crt;
    }
    if let Some(mission) = &mut engine.loaded {
        capture_barrier::advance(mission, &engine.world, queue_time_ms);
        player_gait::advance(mission, &engine.world, queue_time_ms);
    }
    let self_destructed = destruction::self_destruct::tick(engine, queue_time_ms);
    control_resources::tick(engine, queue_time_ms);
    let (autodemo_combat_events, autodemo_combat_unavailable) =
        if let Some(mut combat) = engine.autodemo_combat.take() {
            let result = combat.tick(engine, queue_time_ms);
            engine.autodemo_combat = Some(combat);
            result
        } else {
            (Vec::new(), 0)
        };
    let (autodemo_reinforcements, autodemo_reinforcement_unavailable) =
        if let (Some(reinforcements), Some(mission)) =
            (&mut engine.autodemo_reinforcements, &mut engine.loaded)
        {
            #[cfg(test)]
            {
                // update uses a private placement RNG. The Behavior stream
                // stays unchanged through every call to spawn in this batch.
                reinforcements.trace_calls.clear();
                reinforcements.trace_behavior_rng = engine.behavior_rng_state;
            }
            reinforcements.update(&mut engine.world, mission)
        } else {
            (Vec::new(), 0)
        };
    if let Some(combat) = &mut engine.autodemo_combat {
        for event in &autodemo_reinforcements {
            combat.activate(&engine.world, event.object_index, event.handle);
        }
    }
    let (produced_unit, production_failure) =
        match production::tick_production(engine, queue_time_ms) {
            Ok(unit) => (unit, None),
            Err(error) => (None, Some(error.to_string())),
        };
    if let (Some(combat), Some(unit)) = (&mut engine.autodemo_combat, produced_unit) {
        combat.activate(&engine.world, unit.object_index, unit.handle);
    }
    let building_captured = clan_ai_events::resolve_captures(engine, queue_time_ms)?;
    if self_destructed
        || building_captured
        || produced_unit.is_some()
        || !autodemo_reinforcements.is_empty()
        || autodemo_combat_events
            .iter()
            .any(|event| matches!(event, AutoDemoCombatEvent::Destroyed { .. }))
    {
        snapshot = fparkan_world::world_snapshot(&engine.world, snapshot.events);
    }
    let mission_event = engine
        .loaded
        .as_mut()
        .and_then(|state| state.tick_mission_event(&engine.world, queue_time_ms));
    let (clan_notices, constructed_buildings) = clan_ai_events::tick(engine, queue_time_ms);
    if !constructed_buildings.is_empty() {
        snapshot = fparkan_world::world_snapshot(&engine.world, snapshot.events);
    }
    let researched_component = engine
        .loaded
        .as_mut()
        .and_then(|mission| mission.free_research.tick(&engine.world, queue_time_ms));
    radar::tick(engine, queue_time_ms);
    Ok(FrameResult {
        snapshot,
        mission_event,
        clan_notices,
        autodemo_combat_events,
        autodemo_combat_unavailable,
        autodemo_reinforcements,
        autodemo_reinforcement_unavailable,
        produced_unit,
        constructed_buildings,
        production_failure,
        researched_component,
        player_footstep: None,
        player_pitch_bits: engine
            .loaded
            .as_ref()
            .map_or(0, |mission| mission.player_pitch_bits),
        player_view_offset_bits: engine.loaded.as_ref().map_or([0; 2], |mission| {
            mission.hero_look.camera_offset().map(f32::to_bits)
        }),
    })
}

/// Steps rendered mode with the same queue-clock semantics as [`step_headless`].
///
/// # Errors
///
/// Returns [`EngineError`] when the resource or world step fails.
pub fn frame(engine: &mut Engine, queue_time_ms: u32) -> Result<FrameResult, EngineError> {
    step_headless(engine, InputSnapshot::default(), queue_time_ms)
}

/// Applies a proposed hero step and publishes the resulting world snapshot.
/// A blocked sweep keeps the previous position and still applies the turn.
///
/// # Errors
///
/// Returns an error for a stale hero handle or a failed world step.
pub fn frame_with_player_motion(
    engine: &mut Engine,
    queue_time_ms: u32,
    cockpit: StartingCockpit,
    motion: PlayerMotionStep,
    blocked: bool,
) -> Result<FrameResult, EngineError> {
    let previous = transform_state(&engine.world, cockpit.handle)?;
    let mut pose = motion.pose;
    if blocked {
        pose.position = previous.position;
    }
    let drowned = !blocked && player_motion::drowns(engine, cockpit, motion);
    let landing = motion.sweep.and_then(|[_, body]| {
        (!blocked && !drowned)
            .then(|| main_teleport::landing_position(engine, cockpit, body))
            .flatten()
    });
    if let Some(position) = landing {
        pose.position = position;
    }
    set_transform(&mut engine.world, cockpit.handle, pose)?;
    if drowned {
        fparkan_world::request_delete(&mut engine.world, cockpit.handle)?;
    }
    let passenger = boarding::move_passenger(engine, cockpit, pose);
    match frame(engine, queue_time_ms) {
        Ok(mut frame) => {
            if let Some(mission) = &mut engine.loaded {
                mission.player_pitch_bits = motion.pitch_bits;
                frame.player_pitch_bits = motion.pitch_bits;
                player_motion::commit_motion_state(
                    mission,
                    cockpit,
                    motion,
                    blocked || drowned || landing.is_some(),
                );
                frame.player_view_offset_bits = mission.hero_look.camera_offset().map(f32::to_bits);
                if !blocked
                    && !drowned
                    && landing.is_none()
                    && mission.player_gait.footfall
                    && mission.local_hero == Some(cockpit.handle)
                {
                    frame.player_footstep = Some(PlayerFootstep {
                        position_bits: pose.position,
                        building_floor: motion.on_building_floor(),
                    });
                }
            }
            Ok(frame)
        }
        Err(error) => {
            if !drowned {
                set_transform(&mut engine.world, cockpit.handle, previous)?;
            }
            if let Some((handle, previous)) = passenger {
                set_transform(&mut engine.world, handle, previous)?;
            }
            Err(error)
        }
    }
}

/// Coverage entries for the subsystems still absent from the mission loop.
pub const SIMULATION_COVERAGE: &str =
    "sim_coverage research_startup_gate_stub=1 mission_handlers_stub=1 unit_behavior_stub=1 render_object_lifecycle_stub=1 render_winding_change_stub=1 control_damage_fx_activation_approx=1 mission_event_clock_approx=1 mission_tactical_ids_stub=1 mission_clan_roster_stub=1 mission_message_ui_stub=1 factory_orders_approx=1 mine_orders_approx=1 mission_patrol_approx=1 mission_hero_exit_approx=1 laboratory_research_approx=1 building_projectile_approx=1";

/// Totals from a headless mission coverage run.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SimulationReport {
    /// Number of completed steps.
    pub ticks: u64,
    /// Live objects after the last step.
    pub live_objects: usize,
    /// World events processed over the run.
    pub world_events: u64,
    /// Number of periodic event dispatches, including empty events.
    pub mission_events: u64,
    /// Distinct uncovered periodic event instructions.
    pub mission_event_stops: Vec<MissionEventStop>,
    /// Uncovered clan AI instructions and the number of invocations they stopped.
    pub clan_ai_event_stops: Vec<(MissionEventStop, u64)>,
    /// Clan index, executed AI cycles and new registrations; full RNG ordering remains approximate.
    pub clan_ai_clock_ticks: Vec<(usize, u64, u64)>,
    /// Calls to stubbed research policy or status, grouped by clan and handler.
    pub clan_research_status_stubs: Vec<(usize, u8, u64)>,
    /// Cached catalog scan queries, grouped by clan and normalized result.
    pub clan_research_scan_queries: Vec<(usize, u32, u64)>,
    pub clan_research_catalogs: Vec<(usize, usize, u32, u64)>,
    pub laboratory: LaboratoryReport,
    /// Counts of pending script problems by clan and problem kind.
    pub clan_problem_dispatch_stubs: std::collections::BTreeMap<(usize, u32), u64>,
    /// Starts under the approximate scheduler, grouped by clan and problem kind.
    pub clan_problem_starts: Vec<(usize, u32, u64)>,
    /// Rejected script construction orders grouped by clan and factory slot.
    pub script_factory_rejections: Vec<(u16, u32, u64)>,
    /// Accepted approximate script construction orders by clan and factory slot.
    pub script_factory_orders: Vec<(u16, u32, u64)>,
    /// Active factory task updates; idle owner phases and global RNG order remain approximate.
    pub factory_clock_ticks: Vec<(u16, u32, u64)>,
    pub control_resource_ticks: Vec<(u32, u64)>,
    pub control_resource_stops: Vec<(u32, u64, String)>,
    pub weapon_poses: WeaponPoseReport,
    pub patrol_points: PatrolPointReport,
    pub unit_speeds: UnitSpeedReport,
    pub control_profiles: ControlProfileReport,
    pub mobile_budget: MobileBudgetReport,
    pub combat: CombatReport,
    pub unit_motion: UnitMotionReport,
    /// Approximate clan strength queries, grouped by caller and target clan.
    pub script_strength_queries: Vec<(usize, u16, u64)>,
    pub script_capture_queries: Vec<(usize, u64)>,
    pub script_attack_queries: Vec<(usize, u64)>,
    pub script_factory_defence_queries: Vec<(usize, u32, u64)>,
    pub script_building_defence_queries: Vec<(usize, u32, u64)>,
    pub script_area_strength_queries: Vec<(usize, usize, usize, u64)>,
    pub script_base_threat_queries: Vec<(usize, u32, u64)>,
    pub script_group_orders: Vec<(usize, u32, u64)>,
    pub script_point_group_orders: Vec<(usize, u32, u32, u64)>,
    pub script_point_patrol_continues: Vec<(usize, u32, u32, u64)>,
    pub script_free_unit_queries: Vec<(usize, u32, u32, u64)>,
    /// Clan, capacity, latest free/reserved mind counts, and approximate query count.
    pub script_free_mind_queries: Vec<(usize, u32, u32, u32, u64)>,
    pub script_group_recruitments: Vec<(usize, u32, u64)>,
    pub script_unit_order_counts: Vec<(u32, u32, u64)>,
    pub script_class_target_queries: Vec<(usize, u32, u32, u64)>,
    pub script_size_class_queries: Vec<(usize, u32, u64)>,
    pub script_problem_waits: Vec<(usize, u32, u64)>,
    pub script_factory_patrol_continues: Vec<(usize, u32, u64)>,
    pub script_ore_transport_orders: Vec<(usize, u32, u64)>,
    pub script_building_site_queries: Vec<(usize, u32, u64)>,
    pub script_class_limit_queries: Vec<(usize, u32, bool, u64)>,
    pub script_mine_queries: Vec<(usize, u32, u32, u32, u64)>,
    pub script_construction_orders: Vec<(usize, u32, u32, u64, u64)>,
    pub script_builder_supplies: Vec<(u16, u32, u32, u64)>,
    pub script_capturer_queries: Vec<(usize, u64)>,
    pub script_capture_approaches: Vec<(u32, u32, u64)>,
    /// First factory completion by clan, in milliseconds.
    pub first_factory_completion_ms: std::collections::BTreeMap<u16, u32>,
    /// Total requests for mission information messages.
    pub mission_messages: u64,
    /// Clock of the first autonomous shot, in milliseconds.
    pub autodemo_first_shot_ms: Option<u32>,
    /// Clock of the first autonomous kill, in milliseconds.
    pub autodemo_first_destroyed_ms: Option<u32>,
    /// Count of autonomous combat operations that could not execute.
    pub autodemo_combat_unavailable: usize,
    /// Clock of the first replacement after initial load.
    pub autodemo_first_reinforcement_ms: Option<u32>,
    /// Number of replacements registered during the run.
    pub autodemo_reinforcement_count: usize,
    /// Failed replacement attempts.
    pub autodemo_reinforcement_unavailable: usize,
}

/// Steps a freshly loaded mission from queue time zero at 60 Hz for coverage.
///
/// The sampling rate makes reports reproducible. The window uses elapsed time.
///
/// # Errors
///
/// Returns the first world or resource update error encountered during the run.
pub fn simulate_mission_report(
    engine: &mut Engine,
    duration_ms: u32,
) -> Result<SimulationReport, EngineError> {
    let mut report = SimulationReport {
        ticks: 0,
        live_objects: loaded_mission(engine).map_or(0, |mission| mission.registered_objects),
        world_events: 0,
        mission_events: 0,
        mission_event_stops: Vec::new(),
        clan_ai_event_stops: Vec::new(),
        clan_ai_clock_ticks: Vec::new(),
        clan_research_status_stubs: Vec::new(),
        clan_research_scan_queries: Vec::new(),
        clan_research_catalogs: Vec::new(),
        laboratory: Default::default(),
        clan_problem_dispatch_stubs: Default::default(),
        clan_problem_starts: Vec::new(),
        script_factory_rejections: Vec::new(),
        script_factory_orders: Vec::new(),
        factory_clock_ticks: Vec::new(),
        control_resource_ticks: Vec::new(),
        control_resource_stops: Vec::new(),
        weapon_poses: WeaponPoseReport::default(),
        patrol_points: PatrolPointReport::default(),
        unit_speeds: UnitSpeedReport::default(),
        control_profiles: ControlProfileReport::default(),
        mobile_budget: MobileBudgetReport::default(),
        combat: CombatReport::default(),
        unit_motion: UnitMotionReport::default(),
        script_strength_queries: Vec::new(),
        script_capture_queries: Vec::new(),
        script_attack_queries: Vec::new(),
        script_factory_defence_queries: Vec::new(),
        script_building_defence_queries: Vec::new(),
        script_area_strength_queries: Vec::new(),
        script_base_threat_queries: Vec::new(),
        script_group_orders: Vec::new(),
        script_point_group_orders: Vec::new(),
        script_point_patrol_continues: Vec::new(),
        script_free_unit_queries: Vec::new(),
        script_free_mind_queries: Vec::new(),
        script_group_recruitments: Vec::new(),
        script_unit_order_counts: Vec::new(),
        script_class_target_queries: Vec::new(),
        script_size_class_queries: Vec::new(),
        script_problem_waits: Vec::new(),
        script_factory_patrol_continues: Vec::new(),
        script_ore_transport_orders: Vec::new(),
        script_building_site_queries: Vec::new(),
        script_class_limit_queries: Vec::new(),
        script_mine_queries: Vec::new(),
        script_construction_orders: Vec::new(),
        script_builder_supplies: Vec::new(),
        script_capturer_queries: Vec::new(),
        script_capture_approaches: Vec::new(),
        first_factory_completion_ms: Default::default(),
        mission_messages: 0,
        autodemo_first_shot_ms: None,
        autodemo_first_destroyed_ms: None,
        autodemo_combat_unavailable: 0,
        autodemo_first_reinforcement_ms: None,
        autodemo_reinforcement_count: 0,
        autodemo_reinforcement_unavailable: 0,
    };
    let steps = (u64::from(duration_ms) * 60).div_ceil(1000);
    for tick in 1..=steps {
        let clock_ms = (tick * 1000 / 60).min(u64::from(duration_ms)) as u32;
        let frame = frame(engine, clock_ms)?;
        report.ticks = tick;
        report.live_objects = frame.snapshot.objects.len();
        report.world_events += frame.snapshot.events.len() as u64;
        if let Some(unit) = frame.produced_unit {
            report
                .first_factory_completion_ms
                .entry(unit.clan)
                .or_insert(clock_ms);
        }
        report.autodemo_combat_unavailable += frame.autodemo_combat_unavailable;
        report.autodemo_reinforcement_unavailable += frame.autodemo_reinforcement_unavailable;
        if !frame.autodemo_reinforcements.is_empty() {
            report
                .autodemo_first_reinforcement_ms
                .get_or_insert(clock_ms);
            report.autodemo_reinforcement_count += frame.autodemo_reinforcements.len();
        }
        for event in frame.autodemo_combat_events {
            match event {
                AutoDemoCombatEvent::Shot { .. } => {
                    report.autodemo_first_shot_ms.get_or_insert(clock_ms)
                }
                AutoDemoCombatEvent::Destroyed { .. } => {
                    report.autodemo_first_destroyed_ms.get_or_insert(clock_ms)
                }
                AutoDemoCombatEvent::BuildingHit { .. } | AutoDemoCombatEvent::WindupSound(_) => {
                    continue
                }
            };
        }
        report.mission_messages += frame
            .clan_notices
            .iter()
            .filter(|notice| matches!(notice, MissionNotice::Information(_)))
            .count() as u64;
        if let Some(event) = frame.mission_event {
            report.mission_events += 1;
            report.mission_event_stops.extend(event.stop);
            report.mission_messages += event
                .notices
                .iter()
                .filter(|notice| matches!(notice, MissionNotice::Information(_)))
                .count() as u64;
        }
    }
    if let Some(loaded) = &engine.loaded {
        if let Some(patrol) = &loaded.unit_patrol {
            report
                .script_unit_order_counts
                .extend(patrol.script_order_counts());
        }
        report.clan_ai_event_stops.extend(
            loaded
                .clan_ai_events
                .stops()
                .map(|(stop, count)| (stop.clone(), count)),
        );
        report
            .clan_research_status_stubs
            .extend(loaded.clan_ai_events.research_status_stubs());
        report
            .clan_research_scan_queries
            .extend(loaded.clan_ai_events.research_scan_queries());
        report
            .clan_ai_clock_ticks
            .extend(loaded.clan_ai_events.clock_ticks());
        report
            .clan_research_catalogs
            .extend(loaded.clan_ai_events.research_catalogs());
        report.laboratory = loaded.laboratories.report();
        report.control_profiles = loaded.control_resources.profiles.clone();
        report.mobile_budget = loaded.control_resources.mobile.clone();
        if let Some(patrol) = &loaded.unit_patrol {
            report.patrol_points = patrol.point_report.clone();
            report.unit_speeds = patrol.speed_report.clone();
            report.unit_motion = patrol.motion_report.clone();
        }
        report
            .control_resource_ticks
            .extend(loaded.control_resources.ticks());
        report.control_resource_stops.extend(
            loaded
                .control_resources
                .stops()
                .map(|(unit, count, reason)| (unit, count, reason.to_owned())),
        );
        if let Some(production) = &engine.production {
            report.factory_clock_ticks.extend(production.clock_ticks());
        }
        if let Some(combat) = &engine.autodemo_combat {
            report.weapon_poses = combat.pose_report().clone();
            report.combat = combat.report.clone();
        }
        for problem in loaded.clan_ai_events.pending_problems() {
            *report
                .clan_problem_dispatch_stubs
                .entry(problem)
                .or_default() += 1;
        }
        report
            .clan_problem_starts
            .extend(loaded.clan_ai_events.started_problems());
        report
            .script_factory_rejections
            .extend(loaded.clan_ai_events.factory_rejections());
        report
            .script_factory_orders
            .extend(loaded.clan_ai_events.factory_orders());
        report
            .script_strength_queries
            .extend(loaded.clan_ai_events.strength_queries());
        report
            .script_capture_queries
            .extend(loaded.clan_ai_events.capture_queries());
        report
            .script_attack_queries
            .extend(loaded.clan_ai_events.attack_queries());
        report
            .script_factory_defence_queries
            .extend(loaded.clan_ai_events.factory_defence_queries());
        report
            .script_building_defence_queries
            .extend(loaded.clan_ai_events.building_defence_queries());
        report
            .script_area_strength_queries
            .extend(loaded.clan_ai_events.area_strength_queries());
        report
            .script_base_threat_queries
            .extend(loaded.clan_ai_events.base_threat_queries());
        report
            .script_group_orders
            .extend(loaded.clan_ai_events.group_orders());
        report
            .script_point_group_orders
            .extend(loaded.clan_ai_events.point_group_orders());
        report
            .script_point_patrol_continues
            .extend(loaded.clan_ai_events.point_patrol_continues());
        report
            .script_free_unit_queries
            .extend(loaded.clan_ai_events.free_unit_queries());
        report
            .script_free_mind_queries
            .extend(loaded.clan_ai_events.free_mind_queries());
        report
            .script_group_recruitments
            .extend(loaded.clan_ai_events.group_recruitments());
        report
            .script_class_target_queries
            .extend(loaded.clan_ai_events.class_target_queries());
        report
            .script_size_class_queries
            .extend(loaded.clan_ai_events.size_class_queries());
        report
            .script_problem_waits
            .extend(loaded.clan_ai_events.wait_starts());
        report
            .script_factory_patrol_continues
            .extend(loaded.clan_ai_events.patrol_continues());
        report
            .script_ore_transport_orders
            .extend(loaded.clan_ai_events.transport_orders());
        report
            .script_building_site_queries
            .extend(loaded.clan_ai_events.building_site_queries());
        report
            .script_class_limit_queries
            .extend(loaded.clan_ai_events.class_limit_queries());
        report
            .script_mine_queries
            .extend(loaded.clan_ai_events.mine_queries());
        report
            .script_construction_orders
            .extend(loaded.clan_ai_events.construction_orders());
        report.script_builder_supplies.extend(
            loaded
                .construction
                .supply_orders
                .iter()
                .map(|(&(clan, builder, source), &count)| (clan, builder, source, count)),
        );
        report
            .script_capturer_queries
            .extend(loaded.clan_ai_events.capturer_queries());
        report
            .script_capture_approaches
            .extend(loaded.clan_ai_events.capture_approaches());
    }
    Ok(report)
}

/// Prepared autonomous projectile types and their render-pool capacity.
#[must_use]
pub fn autodemo_projectile_types(engine: &Engine) -> &[AutoDemoProjectileType] {
    engine
        .autodemo_combat
        .as_ref()
        .map_or(&[], unit_combat::AutoDemoCombat::types)
}

/// Asset sources referenced by autonomous weapon firing events.
pub fn autonomous_weapon_effects(engine: &Engine) -> &[(String, String)] {
    engine
        .autodemo_combat
        .as_ref()
        .map_or(&[], unit_combat::AutoDemoCombat::weapon_effects)
}

/// Active autonomous flights in the current world.
pub fn autodemo_projectiles(
    engine: &Engine,
) -> impl Iterator<Item = (usize, PlayerProjectile)> + '_ {
    autonomous_projectile_flights(engine).map(|(_, projectile, pose)| (projectile, pose))
}

/// Active autonomous flights with IDs stable across combat steps and pool reuse.
pub fn autonomous_projectile_flights(
    engine: &Engine,
) -> impl Iterator<Item = (u64, usize, PlayerProjectile)> + '_ {
    engine
        .autodemo_combat
        .iter()
        .flat_map(unit_combat::AutoDemoCombat::flights)
}

/// Travel during the latest combat step, including segments ending on impact.
pub fn autonomous_projectile_segments(
    engine: &Engine,
) -> impl Iterator<Item = (usize, [[f32; 3]; 2])> + '_ {
    engine
        .autodemo_combat
        .iter()
        .flat_map(unit_combat::AutoDemoCombat::segments)
}

/// Active autonomous projectile effect samples after the latest combat step.
/// The stable flight ID distinguishes reuse of the projectile pool slot.
pub fn autonomous_projectile_effect_samples(
    engine: &Engine,
) -> impl Iterator<Item = (u64, usize, Option<PlayerProjectile>, Option<[[f32; 3]; 2]>)> + '_ {
    engine
        .autodemo_combat
        .iter()
        .flat_map(unit_combat::AutoDemoCombat::effect_samples)
}

/// Counts autonomous weapons or projectile profiles that could not be prepared.
#[must_use]
pub fn autodemo_combat_unavailable(engine: &Engine) -> usize {
    engine
        .autodemo_combat
        .as_ref()
        .map_or(0, |combat| combat.unavailable)
}

/// Counts AI clans using the defense fallback in this mission.
#[must_use]
pub fn mission_guard_fallback_count(engine: &Engine) -> usize {
    engine
        .autodemo_combat
        .as_ref()
        .map_or(0, unit_combat::AutoDemoCombat::guard_clan_count)
}

/// Counts AI clans approximating the scripted raid on a hostile factory.
#[must_use]
pub fn mission_factory_raid_count(engine: &Engine) -> usize {
    engine
        .loaded
        .as_ref()
        .and_then(|mission| mission.unit_patrol.as_ref())
        .map_or(0, |patrol| patrol.factory_raid_clans)
}

/// Returns the loaded mission summary.
#[must_use]
pub fn loaded_mission(engine: &Engine) -> Option<&LoadedMission> {
    engine.loaded.as_ref().map(|state| &state.summary)
}

/// Returns the decoded mission document for the loaded mission.
#[must_use]
pub fn loaded_mission_document(engine: &Engine) -> Option<&MissionDocument> {
    engine.loaded.as_ref().map(|state| &state.mission)
}

/// Returns compiled script bundles selected by TMA clan resources.
#[must_use]
pub fn loaded_mission_script_bundles(engine: &Engine) -> Option<&[MissionScriptBundle]> {
    engine
        .loaded
        .as_ref()
        .map(|state| state.script_bundles.as_slice())
}

/// Returns the per-clan AI record slots initialized during full mission startup.
#[must_use]
pub fn loaded_mission_ai_startup_states(engine: &Engine) -> Option<&[MissionAiStartupState]> {
    engine
        .loaded
        .as_ref()
        .map(|state| state.ai_startup_states.as_slice())
}

/// Returns the per-clan TRF tables loaded during full mission startup.
#[must_use]
pub fn loaded_mission_research_trf_tables(engine: &Engine) -> Option<&[MissionResearchTrfTable]> {
    engine
        .loaded
        .as_ref()
        .map(|state| state.research_trf_tables.as_slice())
}

/// Returns the first bundle's numeric defaults. Use
/// [`loaded_mission_clan_script_varset`] for a specific clan.
#[must_use]
pub fn loaded_mission_script_varset(engine: &Engine) -> Option<&MissionScriptVarSet> {
    engine
        .loaded
        .as_ref()
        .and_then(|state| state.script_bundles.first())
        .map(|bundle| &bundle.varset)
}

/// Returns the declarations selected for the specified clan.
#[must_use]
pub fn loaded_mission_clan_script_varset(
    engine: &Engine,
    clan_index: usize,
) -> Option<&MissionScriptVarSet> {
    engine
        .loaded
        .as_ref()?
        .script_bundles
        .iter()
        .find(|bundle| bundle.clan_index == clan_index)
        .map(|bundle| &bundle.varset)
}

/// Returns the recovered script `Init` writes resolved for the loaded mission.
///
/// The list has one entry for each clan whose first `Init` event contains a
/// supported `Handler(19)` instruction or numeric FML literal assignment. It
/// is not a general script event executor.
#[must_use]
pub fn loaded_mission_script_init_states(engine: &Engine) -> Option<&[MissionScriptInitState]> {
    engine
        .loaded
        .as_ref()
        .map(|state| state.script_init_states.as_slice())
}

/// Returns instantiated per-clan varsets after proven Init writes are applied.
#[must_use]
pub fn loaded_mission_script_varset_states(engine: &Engine) -> Option<&[MissionScriptVarSetState]> {
    engine
        .loaded
        .as_ref()
        .map(|state| state.script_varset_states.as_slice())
}

/// Resolves the proven opaque callback command for one `Handler(30)` record.
///
/// Unlike the loader-only resolver, operands are read from the selected
/// clan's instantiated varset cells. Dispatching the returned host callback
/// remains separate from this function. The runtime currently models the
/// callback's recovered mode and status guards, but not the full game startup
/// transition or frame/event execution that reaches it.
///
/// # Errors
///
/// Returns an explicit error when no mission, declaration table, or clan state
/// is available, or if the instruction violates the proven handler contract.
pub fn resolve_loaded_handler30(
    engine: &Engine,
    clan_index: usize,
    instruction: &ScriptInstruction,
) -> Result<VmHostCallbackCommand, EngineError> {
    let state = engine
        .loaded
        .as_ref()
        .ok_or_else(|| EngineError::ScriptRuntime {
            clan_index,
            message: "mission script state is unavailable".to_string(),
        })?;
    let declarations = state
        .script_bundles
        .iter()
        .find(|bundle| bundle.clan_index == clan_index)
        .map(|bundle| &bundle.varset)
        .ok_or_else(|| EngineError::ScriptRuntime {
            clan_index,
            message: "clan varset declarations are unavailable".to_string(),
        })?;
    let values = state
        .script_varset_states
        .iter()
        .find(|varset| varset.clan_index == clan_index)
        .ok_or_else(|| EngineError::ScriptRuntime {
            clan_index,
            message: "instantiated mission varset is unavailable".to_string(),
        })?;
    resolve_handler30_from_varset_state(declarations, values, instruction)
}

/// Returns the currently recovered mission outcome, if a mission is loaded.
#[must_use]
pub fn loaded_mission_script_outcome(engine: &Engine) -> Option<MissionScriptOutcome> {
    engine.loaded.as_ref().map(|state| state.script_outcome)
}

/// Applies the recovered `Iron3D` host-callback guards and records its outcome.
///
/// Native mission mode `3` closes the callback gate. Otherwise the callback
/// must have `(mode=0, command=0)` and payload `0` or `1`. Payload `0` writes
/// status `1` and records failure only when the current status is not `1`;
/// payload `1` writes status `0` and records completion only when the current
/// status is not `0`. A duplicate returns [`MissionScriptHostEffect::NoChange`]
/// without repairing any other state. Loaded mission state seeds the raw
/// status from the native constructor value `5`; it does not model the later
/// game-initialization transition to status `4`.
///
/// # Errors
///
/// Returns an error if no mission is loaded.
pub fn apply_loaded_script_host_callback(
    engine: &mut Engine,
    command: VmHostCallbackCommand,
) -> Result<MissionScriptHostEffect, EngineError> {
    let state = engine
        .loaded
        .as_mut()
        .ok_or_else(|| EngineError::ScriptRuntime {
            clan_index: 0,
            message: "mission script host state is unavailable".to_string(),
        })?;
    Ok(apply_recovered_script_host_callback(
        state.script_host_mode,
        &mut state.script_host_status,
        &mut state.script_outcome,
        command,
    ))
}

fn apply_recovered_script_host_callback(
    native_mode: MissionMode,
    status: &mut u32,
    outcome: &mut MissionScriptOutcome,
    command: VmHostCallbackCommand,
) -> MissionScriptHostEffect {
    if native_mode == MissionMode::AutoDemo || command.mode != 0 || command.first != 0 {
        return MissionScriptHostEffect::Unhandled;
    }
    match command.second {
        0 if *status != 1 => {
            *status = 1;
            *outcome = MissionScriptOutcome::Failed;
            MissionScriptHostEffect::MissionFailed
        }
        0 => MissionScriptHostEffect::NoChange,
        1 if *status != 0 => {
            *status = 0;
            *outcome = MissionScriptOutcome::Completed;
            MissionScriptHostEffect::MissionCompleted
        }
        1 => MissionScriptHostEffect::NoChange,
        _ => MissionScriptHostEffect::Unhandled,
    }
}

fn resolve_handler30_from_varset_state(
    declarations: &MissionScriptVarSet,
    values: &MissionScriptVarSetState,
    instruction: &ScriptInstruction,
) -> Result<VmHostCallbackCommand, EngineError> {
    declarations
        .declarations
        .resolve_handler30_with_values(instruction, &values.values)
        .map_err(|source| EngineError::ScriptRuntime {
            clan_index: values.clan_index,
            message: source.to_string(),
        })
}

/// Borrows the loaded System's landscape interface slot for the
/// World3D return and the matching mission teardown.
///
/// The adapter owns the interface and its backing heap. The System retains
/// only the interface value until the adapter releases the landscape.
pub fn mission_landscape_scene_mut(engine: &mut Engine) -> Option<&mut u32> {
    engine
        .loaded
        .as_mut()?
        .scene_game
        .as_deref_mut()
        .map(|game| game.system_mut().landscape_scene_mut())
}

/// Releases the scene while the startup renderer still owns its backing heap.
/// Invalidate the System slot before that renderer is dropped on a failed start.
pub fn release_failed_mission_landscape(
    engine: &mut Engine,
    release: impl FnOnce(&mut u32) -> Result<(), String>,
) -> Result<(), String> {
    match engine
        .loaded
        .as_mut()
        .and_then(|state| state.scene_game.as_deref_mut())
    {
        Some(game) => game.system_mut().release_failed_landscape(release),
        None => Ok(()),
    }
}

/// Destroys the owned System after the landscape has been released.
///
/// The loaded mission remains available to the shutdown report. The caller must
/// release the landscape while its renderer is still alive before this step.
///
/// # Errors
/// Returns an error without destroying either owner if a landscape is live.
pub fn destroy_mission_system(engine: &mut Engine) -> Result<(), String> {
    let loaded_game = engine
        .loaded
        .as_ref()
        .and_then(|state| state.scene_game.as_deref());
    if loaded_game
        .into_iter()
        .chain(engine.pending_scene_game.as_deref())
        .any(|game| !game.system().landscape_released())
    {
        return Err("iron3d.dll RVA 0x5f63f: System still owns a landscape".into());
    }
    if let Some(state) = engine.loaded.as_mut() {
        drop(state.scene_game.take());
    }
    drop(engine.pending_scene_game.take());
    Ok(())
}

/// Returns terrain runtime data for the loaded mission.
#[must_use]
pub fn loaded_terrain(engine: &Engine) -> Option<&TerrainWorld> {
    engine.loaded.as_ref().map(|state| &state.terrain)
}

/// Returns decoded build categories for the loaded game root.
#[must_use]
pub fn loaded_build_categories(engine: &Engine) -> Option<&[BuildCategory]> {
    engine
        .loaded
        .as_ref()
        .map(|state| state.build_categories.as_slice())
}

/// Returns the loaded prototype graph.
#[must_use]
pub fn loaded_prototype_graph(engine: &Engine) -> Option<&PrototypeGraph> {
    engine.loaded.as_ref().map(|state| &state.prototype_graph)
}

/// Returns the loaded prototype graph report.
#[must_use]
pub fn loaded_prototype_graph_report(engine: &Engine) -> Option<&PrototypeGraphReport> {
    engine.loaded.as_ref().map(|state| &state.prototype_report)
}

/// Returns the prepared mission asset plan for the loaded mission.
#[must_use]
pub fn loaded_mission_asset_plan(engine: &Engine) -> Option<&MissionAssetPlan> {
    engine.loaded.as_ref().map(|state| &state.asset_plan)
}

/// Returns prepared mission assets for the loaded mission.
#[must_use]
pub fn loaded_mission_assets(engine: &Engine) -> Option<&MissionAssets> {
    engine.loaded.as_ref().map(|state| &state.mission_assets)
}

/// Returns mission-derived object drafts preserved for later runtime stages.
#[must_use]
pub fn loaded_mission_object_drafts(engine: &Engine) -> Option<&[MissionObjectDraft]> {
    engine
        .loaded
        .as_ref()
        .map(|state| state.object_drafts.as_slice())
}

/// Finds the live handle of an object placed by the mission.
#[must_use]
pub fn mission_object_handle(engine: &Engine, id: OriginalObjectId) -> Option<ObjectHandle> {
    handle_by_original_id(&engine.world, id)
}

/// Camera point of the local player's starting hero.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StartingCockpit {
    /// Live world object whose transform drives the viewpoint.
    pub handle: ObjectHandle,
    /// Mission object index used to address its prepared components.
    pub object_index: usize,
    /// Component that supplies the camera point.
    pub component_index: usize,
    /// MSH node containing the camera point.
    pub node_index: usize,
    /// Camera origin in the node's local coordinates.
    pub node_point: [f32; 3],
}

/// Resolves the starting hero's camera through its live device table.
#[must_use]
pub fn starting_cockpit(engine: &Engine) -> Option<StartingCockpit> {
    let mission = engine.loaded.as_ref()?;
    let hero = mission.local_hero?;
    let id = fparkan_world::identity_metadata(&engine.world, hero)
        .ok()?
        .original_id?;
    if mission_object_handle(engine, id)? != hero {
        return None;
    }
    component_cockpit(mission, id.0 as usize, hero)
}

/// Resolves the camera point for a newly registered AutoDemo reinforcement.
#[must_use]
pub fn autodemo_reinforcement_cockpit(
    engine: &Engine,
    reinforcement: AutoDemoReinforcement,
) -> Option<StartingCockpit> {
    component_cockpit(
        engine.loaded.as_ref()?,
        reinforcement.object_index,
        reinforcement.handle,
    )
}

/// Returns the clan-indexed Behavior distributors and their registered objects.
#[must_use]
pub fn loaded_mission_behavior_distributors(
    engine: &Engine,
) -> Option<&[BehaviorDistributorState]> {
    engine
        .loaded
        .as_ref()
        .map(|state| state.behavior_distributors.as_slice())
}

/// Returns native ore properties attached to full Unit DAT mission objects.
#[must_use]
pub fn loaded_mission_behavior_ore_states(engine: &Engine) -> Option<&[BehaviorOreState]> {
    engine
        .loaded
        .as_ref()
        .map(|state| state.behavior_ore_states.as_slice())
}

/// Returns profile-derived Behavior rates attached to full Unit DAT objects.
#[must_use]
pub fn loaded_mission_behavior_profiles(engine: &Engine) -> Option<&[BehaviorProfileState]> {
    engine
        .loaded
        .as_ref()
        .map(|state| state.behavior_profiles.as_slice())
}

/// Returns the base Control device table projections for loaded mission objects.
#[must_use]
pub fn loaded_mission_control_device_tables(
    engine: &Engine,
) -> Option<&[MissionControlDeviceTableState]> {
    engine
        .loaded
        .as_ref()
        .map(|state| state.control_device_tables.as_slice())
}

/// Whether Control has switched this live object into its damage alarm.
#[must_use]
pub fn control_damage_alarm_active(engine: &Engine, handle: ObjectHandle) -> bool {
    transform_state(&engine.world, handle).is_ok()
        && engine
            .loaded
            .as_ref()
            .is_some_and(|mission| mission.control_resources.alarm_active(handle))
}

/// Returns the initial prepared Control grouping for full-load mission objects.
#[must_use]
pub fn loaded_mission_behavior_control_groupings(
    engine: &Engine,
) -> Option<&[MissionBehaviorControlGroupingState]> {
    engine
        .loaded
        .as_ref()
        .map(|state| state.behavior_control_groupings.as_slice())
}

fn project_mission_behavior_control_grouping(
    table: &MissionControlDeviceTableState,
) -> MissionBehaviorControlGroupingState {
    let grouping = match &table.status {
        MissionControlDeviceTableStatus::Available(devices) => {
            Ok(build_mission_behavior_control_grouping(devices))
        }
        MissionControlDeviceTableStatus::Unavailable(reason) => Err(reason.clone()),
    };
    MissionBehaviorControlGroupingState {
        original_id: table.original_id,
        handle: table.handle,
        grouping,
    }
}

fn build_mission_behavior_control_grouping(
    devices: &[EffectiveControlDevice],
) -> MissionBehaviorControlGrouping {
    let mut grouping = MissionBehaviorControlGrouping::default();
    for index in 0..control::device_count(devices) {
        let ordinal = index as usize;
        match control::device_tag(devices, index) {
            1 => {
                grouping.groups.push(MissionBehaviorControlGroup {
                    header_device_ordinal: ordinal,
                    candidate_device_ordinals: Vec::new(),
                    tag30_device_ordinals: Vec::new(),
                });
            }
            2 => match grouping.groups.last_mut() {
                Some(group) => group.candidate_device_ordinals.push(ordinal),
                None => grouping.ungrouped_candidate_device_ordinals.push(ordinal),
            },
            30 => {
                if let Some(group) = grouping.groups.last_mut() {
                    group.tag30_device_ordinals.push(ordinal);
                }
            }
            _ => {}
        }
    }
    grouping
}

/// Queries native Control global-table selector 1 (weighted ratio), 2 (sum), or 15.
/// `Ok(None)` preserves the original false/no-result behavior for an empty or
/// zero-denominator table or selector 15 without both cached factory rows. Other
/// unsupported native paths are reported as errors.
/// Inputs and intermediates must be finite and normal, or exact zero.
///
/// # Errors
/// Returns an error for an invalid object handle, unavailable mission/table,
/// unsupported selector or factory, missing state, or an unsupported float range.
pub fn query_loaded_mission_control_resource(
    engine: &Engine,
    handle: ObjectHandle,
    selector: u32,
) -> Result<Option<f32>, ControlResourceAccessError> {
    transform_state(&engine.world, handle).map_err(ControlResourceAccessError::World)?;
    let loaded = engine
        .loaded
        .as_ref()
        .ok_or(ControlResourceAccessError::MissionUnavailable)?;
    let table = loaded
        .control_device_tables
        .iter()
        .find(|table| table.handle == handle)
        .ok_or(ControlResourceAccessError::ObjectUnavailable { handle })?;
    query_control_device_table_resource(table, selector)
}

/// Queries one loaded Control device through its indexed selector interface.
///
/// Selector `0x400` returns the current type-1 value from the provider row
/// selected by the device key, including signed zero, regardless of current
/// descriptor or factory tag. Selector `0xe00` is modeled for current
/// descriptor tags 5 and 26 with factory tags 5 and 26. Both common factory
/// readers use the device key to read the current provider value and multiply
/// it by coefficient 0. Only current tag 26 also multiplies by `M`; current
/// tag 5 ignores `M` and descriptor word 8 for this selector. Explicit Control
/// update calls can change current provider or multiplier values; factory and laboratory
/// resource budgets also advance during mission steps. Selector `6` first checks the
/// current descriptor tag: a non-2 tag returns `Ok(None)`. For the represented
/// factory-2 layout it reads `+0x174`, subject to the normal-or-zero float
/// range checks; an unsupported field or layout returns a typed error. This is
/// a query of the loaded CPU projection, not an FX execution or game tick.
///
/// # Errors
/// Returns an error for an invalid handle, unavailable mission/table/provider,
/// an out-of-range device/provider key, an unsupported float range, or an
/// unsupported current/factory tag on selector `0xe00`, or an unsupported
/// selector-6 factory field/layout.
pub fn query_loaded_mission_control_device_selector(
    engine: &Engine,
    handle: ObjectHandle,
    device_index: usize,
    selector: u32,
) -> Result<Option<f32>, ControlResourceAccessError> {
    transform_state(&engine.world, handle).map_err(ControlResourceAccessError::World)?;
    let loaded = engine
        .loaded
        .as_ref()
        .ok_or(ControlResourceAccessError::MissionUnavailable)?;
    let table = loaded
        .control_device_tables
        .iter()
        .find(|table| table.handle == handle)
        .ok_or(ControlResourceAccessError::ObjectUnavailable { handle })?;
    query_control_device_table_selector(table, device_index, selector)
}

/// Sets a supported native Control device property.
///
/// Selector `0x500` writes the factory-26 resource-rate addition at `+0xa4`.
/// A current descriptor tag other than 26 follows the native no-result path
/// and returns `Ok(false)`; successful writes return `Ok(true)`.
///
/// # Errors
/// Returns an error for an invalid handle, unavailable mission/table, an
/// out-of-range device index, an unsupported selector/factory layout, or a
/// non-finite, subnormal, or out-of-range float.
pub fn set_loaded_mission_control_device_selector(
    engine: &mut Engine,
    handle: ObjectHandle,
    device_index: usize,
    selector: u32,
    value: f32,
) -> Result<bool, ControlResourceAccessError> {
    transform_state(&engine.world, handle).map_err(ControlResourceAccessError::World)?;
    let loaded = engine
        .loaded
        .as_mut()
        .ok_or(ControlResourceAccessError::MissionUnavailable)?;
    let table = loaded
        .control_device_tables
        .iter_mut()
        .find(|table| table.handle == handle)
        .ok_or(ControlResourceAccessError::ObjectUnavailable { handle })?;
    set_control_device_table_selector(table, device_index, selector, value)
}

/// Queries the recovered Behavior resource selectors `0x1002` and `0x1005`.
///
/// Selector `0x1005` returns the loaded profile's `Transfer_Power_Out` value.
/// Selector `0x1002` sums supported Control `0xe00` results in native table
/// order, rounding each addition to `f32`, then multiplies by the profile's
/// `Transfer_Ore_OffBoard` value. Unsupported table/query paths return an error.
/// Profile values come from full mission loading, while `0xe00` reads the
/// current CPU-projected provider and device state. Explicit Control updates
/// can therefore change `0x1002`; factory and laboratory Control resource budgets also run
/// during mission steps.
///
/// # Errors
/// Returns an error for an invalid handle, unavailable mission/profile/table,
/// unsupported selector or Control query path, or an unsupported float range.
pub fn query_loaded_mission_behavior_resource(
    engine: &Engine,
    handle: ObjectHandle,
    selector: u32,
) -> Result<f32, ControlResourceAccessError> {
    transform_state(&engine.world, handle).map_err(ControlResourceAccessError::World)?;
    let loaded = engine
        .loaded
        .as_ref()
        .ok_or(ControlResourceAccessError::MissionUnavailable)?;
    let profile = loaded
        .behavior_profiles
        .iter()
        .find(|profile| profile.handle == handle)
        .ok_or(ControlResourceAccessError::ObjectUnavailable { handle })?;
    match selector {
        0x1005 => checked_control_float(
            0,
            "Transfer_Power_Out",
            f32::from_bits(profile.transfer_power_out_bits),
        ),
        0x1002 => {
            let table = loaded
                .control_device_tables
                .iter()
                .find(|table| table.handle == handle)
                .ok_or(ControlResourceAccessError::ObjectUnavailable { handle })?;
            query_behavior_profile_ore_rate(table, profile.transfer_ore_off_board_bits)
        }
        _ => Err(ControlResourceAccessError::UnsupportedSelector(selector)),
    }
}

/// Runs due native Behavior resource-distributor ticks against the loaded mission.
///
/// `queue_time_ms` is an explicit sample from the original wrapping 32-bit
/// queue clock. The method updates the distributor schedule, its five totals,
/// per-object row values, CurrentOre, and supported Control selector-1 state
/// atomically. Preview missions and loaded missions without visible Behavior
/// bundles have no due distributors and return `Ok(0)`. Otherwise it returns
/// the number of distributors whose schedule was due; this includes a due
/// tick with zero elapsed time, which leaves resource rows unchanged.
///
/// # Errors
/// Returns an error when a live registered object reaches an unsupported
/// Behavior profile, Control query, or property state. On error, all
/// schedules, RNG state, totals, rows, ore values, and Control values remain
/// unchanged.
pub fn advance_loaded_mission_resources(
    engine: &mut Engine,
    queue_time_ms: u32,
) -> Result<usize, EngineError> {
    let Some(resources) = prepare_loaded_mission_resources(engine, queue_time_ms)? else {
        return Ok(0);
    };
    let scheduled_ticks = resources.scheduled_ticks;
    resources.apply(engine);
    Ok(scheduled_ticks)
}

struct PreparedMissionResources {
    distributors: Vec<BehaviorDistributorState>,
    ore_states: Vec<BehaviorOreState>,
    control_tables: Vec<MissionControlDeviceTableState>,
    warm_starts: Vec<Option<BehaviorWarmStartState>>,
    mine_remaining: Vec<f32>,
    rng_state: u32,
    scheduled_ticks: usize,
}

impl PreparedMissionResources {
    fn apply(self, engine: &mut Engine) {
        let loaded = engine
            .loaded
            .as_mut()
            .expect("prepared resources require a loaded mission");
        loaded.behavior_distributors = self.distributors;
        loaded.behavior_ore_states = self.ore_states;
        loaded.control_device_tables = self.control_tables;
        for (site, remaining) in loaded.mine_sites.iter_mut().zip(self.mine_remaining) {
            site.remaining = remaining;
        }
        for (bundle, warm_start) in loaded.script_bundles.iter_mut().zip(self.warm_starts) {
            bundle.behavior_warm_start = warm_start;
        }
        engine.behavior_rng_state = self.rng_state;
    }
}

fn prepare_loaded_mission_resources(
    engine: &Engine,
    queue_time_ms: u32,
) -> Result<Option<PreparedMissionResources>, EngineError> {
    let Some(loaded) = engine.loaded.as_ref() else {
        return Ok(None);
    };
    if loaded
        .behavior_distributors
        .iter()
        .filter(|distributor| distributor.super_ai_visible)
        .all(|distributor| {
            loaded
                .script_bundles
                .iter()
                .find(|bundle| bundle.clan_index == distributor.clan_index)
                .and_then(|bundle| bundle.behavior_warm_start)
                .is_some_and(|schedule| {
                    schedule.first_time_ms != 0
                        && schedule.next_deadline_ms != 0
                        && queue_time_ms <= schedule.next_deadline_ms
                })
        })
    {
        return Ok(None);
    }

    let mut distributors = loaded.behavior_distributors.clone();
    let mut ore_states = loaded.behavior_ore_states.clone();
    let mut control_tables = loaded.control_device_tables.clone();
    let mut mine_remaining = loaded
        .mine_sites
        .iter()
        .map(|site| site.remaining)
        .collect::<Vec<_>>();
    let mut warm_starts = loaded
        .script_bundles
        .iter()
        .map(|bundle| bundle.behavior_warm_start)
        .collect::<Vec<_>>();
    let profiles = &loaded.behavior_profiles;
    let world = &engine.world;
    let mut rng_state = engine.behavior_rng_state;
    let mut scheduled_ticks = 0;

    for distributor in distributors.iter_mut() {
        if !distributor.super_ai_visible {
            continue;
        }
        let bundle_index = loaded
            .script_bundles
            .iter()
            .position(|bundle| bundle.clan_index == distributor.clan_index)
            .ok_or_else(|| EngineError::BehaviorDistributorTick {
                clan_index: distributor.clan_index,
                message: "visible distributor has no matching script bundle".to_string(),
            })?;
        let Some(schedule) = warm_starts.get_mut(bundle_index).and_then(Option::as_mut) else {
            return Err(EngineError::BehaviorDistributorTick {
                clan_index: distributor.clan_index,
                message: "visible distributor has no warm-start schedule".to_string(),
            });
        };

        let delta_seconds =
            schedule_behavior_distributor_tick(schedule, queue_time_ms, &mut rng_state);
        let Some(delta_seconds) = delta_seconds else {
            continue;
        };
        scheduled_ticks += 1;
        if delta_seconds == 0.0 {
            continue;
        }

        mining::extract_for_clan(
            &loaded.mine_sites,
            &mut mine_remaining,
            world,
            distributor.clan_index,
            &mut ore_states,
            delta_seconds,
        )
        .map_err(|message| EngineError::BehaviorDistributorTick {
            clan_index: distributor.clan_index,
            message,
        })?;
        let totals = advance_behavior_distributor_tick(
            distributor,
            delta_seconds,
            world,
            &mut ore_states,
            profiles,
            &mut control_tables,
        )
        .map_err(|message| EngineError::BehaviorDistributorTick {
            clan_index: distributor.clan_index,
            message,
        })?;
        schedule.cleared_words = totals;
    }

    Ok(Some(PreparedMissionResources {
        distributors,
        ore_states,
        control_tables,
        warm_starts,
        mine_remaining,
        rng_state,
        scheduled_ticks,
    }))
}

/// Sets native Control global-table selector 1 on rows whose selector-0 value
/// is positive. Validation is completed before any row is changed.
///
/// # Errors
/// Returns an error for an invalid object handle, unavailable mission/table,
/// missing state, a non-finite or subnormal value, or an unsupported float range.
pub fn set_loaded_mission_control_multiplier(
    engine: &mut Engine,
    handle: ObjectHandle,
    value: f32,
) -> Result<(), ControlResourceAccessError> {
    transform_state(&engine.world, handle).map_err(ControlResourceAccessError::World)?;
    let loaded = engine
        .loaded
        .as_mut()
        .ok_or(ControlResourceAccessError::MissionUnavailable)?;
    let table = loaded
        .control_device_tables
        .iter_mut()
        .find(|table| table.handle == handle)
        .ok_or(ControlResourceAccessError::ObjectUnavailable { handle })?;
    set_control_device_table_multiplier(table, value)
}

/// Applies the confirmed non-animation-delta path of native Control `0x10f30`.
///
/// Updates amount, ratio, aggregate, exhaustion flag, dirty state, and the CPU
/// model node's selector-`0x200` value, returning the applied publication.
/// It does not run stage propagation,
/// visibility, or the separate Control clock; the processed amount stays unchanged.
/// The loaded Unit DAT path has unity maximum multipliers.
/// Static class-3 root/critical depletion also retains the native exhaustion marker.
///
/// # Errors
/// Rejects invalid handles, unavailable state, unsupported numeric ranges, or
/// depletion requiring the object's unimplemented lifecycle. No state is changed
/// on error. This updates CPU model state, not GPU uploads or window rendering.
pub fn apply_loaded_mission_control_node_delta(
    engine: &mut Engine,
    handle: ObjectHandle,
    key: u32,
    delta: f32,
) -> Result<Option<ControlNodeProviderPublication>, ControlResourceAccessError> {
    transform_state(&engine.world, handle).map_err(ControlResourceAccessError::World)?;
    let loaded = engine
        .loaded
        .as_mut()
        .ok_or(ControlResourceAccessError::MissionUnavailable)?;
    let table = loaded
        .control_device_tables
        .iter_mut()
        .find(|table| table.handle == handle)
        .ok_or(ControlResourceAccessError::ObjectUnavailable { handle })?;
    apply_control_node_delta(table, key, delta)
}

/// Distributes an amount change through one loaded Control object's provider rows.
///
/// This follows native `Control.dll+0x10ba0`: proportional mode distributes
/// additions by free capacity and withdrawals by current amount; sequential
/// mode fills in row order and withdraws in reverse order. `revive_exhausted`
/// opts into the native replenishment path. Each row also
/// accumulates its actual amount change at `+0x10`. The final native stage walk
/// is required and keeps `update_effects = true`; transitions needing effects or
/// host callbacks remain explicit errors.
///
/// # Errors
/// Rejects invalid handles, unavailable state, unsupported numeric ranges,
/// lifecycle changes, and stage/FX callbacks not yet modeled. All row amounts,
/// accumulators, aggregates, and stages remain unchanged on error. This changes
/// the CPU projection, not GPU uploads or the windowed game path.
pub fn distribute_loaded_mission_control_provider_amount(
    engine: &mut Engine,
    handle: ObjectHandle,
    delta: f32,
    mode: ControlNodeDistributionMode,
    revive_exhausted: bool,
) -> Result<(), ControlResourceAccessError> {
    transform_state(&engine.world, handle).map_err(ControlResourceAccessError::World)?;
    let loaded = engine
        .loaded
        .as_mut()
        .ok_or(ControlResourceAccessError::MissionUnavailable)?;
    let table = loaded
        .control_device_tables
        .iter_mut()
        .find(|table| table.handle == handle)
        .ok_or(ControlResourceAccessError::ObjectUnavailable { handle })?;
    distribute_control_node_amount(table, delta, mode, revive_exhausted)
}

/// Runs the supported loaded Control resource-budget pass (`Control.dll+0x2d340`).
///
/// The pass supports the original factory callbacks for tags 9, 15, 19, and 26,
/// plus the generic default callback pair. Current descriptor category tags are
/// supported for the native map prefix `0..=34`. This is an explicit CPU update;
/// factories and laboratories also run it on their resource clock. Rate outputs at `+0x5dc/+0x5e0` are
/// stored on the table after a successful pass.
///
/// # Errors
/// Rejects unavailable objects or tables, unknown current categories or
/// callbacks, and unsupported provider or floating-point state. The complete
/// table is updated only when every category and callback succeeds.
pub fn advance_loaded_mission_control_budget(
    engine: &mut Engine,
    handle: ObjectHandle,
    delta_time_seconds: f32,
) -> Result<(), ControlResourceAccessError> {
    transform_state(&engine.world, handle).map_err(ControlResourceAccessError::World)?;
    let loaded = engine
        .loaded
        .as_mut()
        .ok_or(ControlResourceAccessError::MissionUnavailable)?;
    let table = loaded
        .control_device_tables
        .iter_mut()
        .find(|table| table.handle == handle)
        .ok_or(ControlResourceAccessError::ObjectUnavailable { handle })?;
    control_resource_budget_pass(table, delta_time_seconds)
}

/// Applies the confirmed single-node stage path of native Control `0x11220`.
///
/// Copies parent ratio/stage when requested, updates the processed amount and
/// CPU visible stage, and returns whether the Control stage changed. It does not
/// traverse descendants (`0x11130`) or run the separate Control clock.
/// `update_effects` is the original native argument, not a compatibility fallback.
///
/// # Errors
/// Rejects unavailable state, invalid parent/count/ratio, and transitions needing
/// unsupported lifecycle, visibility, FX, or host callbacks. No partial state is
/// published on error. Depleted protected nodes retain the native early return.
pub fn update_loaded_mission_control_node_stage(
    engine: &mut Engine,
    handle: ObjectHandle,
    key: u32,
    update_effects: bool,
) -> Result<bool, ControlResourceAccessError> {
    transform_state(&engine.world, handle).map_err(ControlResourceAccessError::World)?;
    let loaded = engine
        .loaded
        .as_mut()
        .ok_or(ControlResourceAccessError::MissionUnavailable)?;
    let table = loaded
        .control_device_tables
        .iter_mut()
        .find(|table| table.handle == handle)
        .ok_or(ControlResourceAccessError::ObjectUnavailable { handle })?;
    update_control_node_stage(table, key, update_effects)
}

/// Updates one loaded Control node and then walks its provider descendants in
/// native depth-first order (`Control.dll+0x11130`).
///
/// Unlike [`update_loaded_mission_control_node_stage`], this also propagates
/// depletion and stage flags through descendants. The whole provider table is
/// committed only if every node can be updated; this CPU projection does not
/// run unsupported visibility, FX, or host callbacks.
pub fn propagate_loaded_mission_control_node_stage(
    engine: &mut Engine,
    handle: ObjectHandle,
    key: u32,
    update_effects: bool,
) -> Result<(), ControlResourceAccessError> {
    transform_state(&engine.world, handle).map_err(ControlResourceAccessError::World)?;
    let loaded = engine
        .loaded
        .as_mut()
        .ok_or(ControlResourceAccessError::MissionUnavailable)?;
    let table = loaded
        .control_device_tables
        .iter_mut()
        .find(|table| table.handle == handle)
        .ok_or(ControlResourceAccessError::ObjectUnavailable { handle })?;
    propagate_control_node_stage(table, key, update_effects)
}

fn initial_node_provider_amount(status: &MissionControlNodeProviderTableStatus) -> Option<u32> {
    let MissionControlNodeProviderTableStatus::Available(rows) = status else {
        return None;
    };
    rows.iter()
        .try_fold(0.0_f32, |total, row| {
            let amount = checked_control_float(
                0,
                "initial provider amount",
                f32::from_bits(row.current_amount_bits),
            )?;
            checked_control_sum(0, "initial provider aggregate", total, amount)
        })
        .ok()
        .map(f32::to_bits)
}

fn initial_node_provider_maximum_amount(
    status: &MissionControlNodeProviderTableStatus,
) -> Option<u32> {
    let MissionControlNodeProviderTableStatus::Available(rows) = status else {
        return None;
    };
    rows.iter()
        .try_fold(0.0_f32, |total, row| {
            let maximum =
                checked_control_float(0, "initial provider maximum", row.source_row.max_volume)?;
            checked_control_sum(0, "initial provider maximum aggregate", total, maximum)
        })
        .ok()
        .map(f32::to_bits)
}

fn control_node_provider_row(
    table: &MissionControlDeviceTableState,
    key: u32,
) -> Result<&MissionControlNodeProviderRow, ControlResourceAccessError> {
    control_node_provider_row_from_status(&table.node_provider_status, key)
}

fn control_node_provider_row_from_status(
    status: &MissionControlNodeProviderTableStatus,
    key: u32,
) -> Result<&MissionControlNodeProviderRow, ControlResourceAccessError> {
    let rows = match status {
        MissionControlNodeProviderTableStatus::Available(rows) => rows,
        MissionControlNodeProviderTableStatus::Unavailable(reason) => {
            return Err(ControlResourceAccessError::NodeProviderTableUnavailable(
                reason.clone(),
            ));
        }
    };
    let row_count = rows.len();
    usize::try_from(key)
        .ok()
        .and_then(|index| rows.get(index))
        .ok_or(ControlResourceAccessError::NodeProviderKeyOutOfRange { key, row_count })
}

fn control_resource_budget_pass(
    table: &mut MissionControlDeviceTableState,
    delta_time_seconds: f32,
) -> Result<(), ControlResourceAccessError> {
    control_resource_budget_pass_with_motion(table, delta_time_seconds, None)
}

fn control_resource_budget_pass_with_motion(
    table: &mut MissionControlDeviceTableState,
    delta_time_seconds: f32,
    motion: Option<mobile_budget::DriveMotion>,
) -> Result<(), ControlResourceAccessError> {
    let delta_time_seconds =
        checked_control_float(0, "Control resource interval", delta_time_seconds)?;
    let mut updated = table.clone();
    control_resource_budget_pass_inner(&mut updated, delta_time_seconds, motion)?;
    *table = updated;
    Ok(())
}

// Control.dll RVA 0x2d340. The Rust pass prevalidates device callbacks.
fn control_resource_budget_pass_inner(
    table: &mut MissionControlDeviceTableState,
    delta_time_seconds: f32,
    motion: Option<mobile_budget::DriveMotion>,
) -> Result<(), ControlResourceAccessError> {
    let device_count = match &table.status {
        MissionControlDeviceTableStatus::Available(devices) => devices.len(),
        MissionControlDeviceTableStatus::Unavailable(reason) => {
            return Err(ControlResourceAccessError::TableUnavailable(reason.clone()))
        }
    };

    // Category selection reads the current descriptor, while virtual callbacks
    // still belong to the original factory. Reject either unsupported side up
    // front so no unmodeled rate can affect another device's allocation.
    for index in 0..device_count {
        let device = control_budget_device(table, index)?;
        control_budget_category(table, index)?;
        if !matches!(device.factory_tag, 1 | 2 | 5 | 9 | 10 | 15 | 19 | 26 | 30)
            && !control_factory_uses_generic_budget_callbacks(device.factory_tag)
        {
            return Err(ControlResourceAccessError::UnsupportedFactoryTag {
                factory_tag: device.factory_tag,
            });
        }
    }

    let mut category_rates = [0.0_f32; 6];
    let mut positive_rate_sum = 0.0_f32;
    for index in 0..device_count {
        let device = control_budget_device(table, index)?;
        let (rate, positive) = match motion {
            Some(motion) if device.factory_tag == 5 => {
                motion.rate(table, device, delta_time_seconds)?
            }
            _ if matches!(device.factory_tag, 2 | 30) => {
                mobile_budget::weapon_rate(table, device, delta_time_seconds)?
            }
            _ => {
                let rate = control_device_resource_rate(table, device, delta_time_seconds)?;
                (rate, rate > 0.0)
            }
        };
        if positive {
            positive_rate_sum = checked_control_sum(
                device.factory_tag,
                "positive Control resource rate",
                positive_rate_sum,
                rate,
            )?;
        }
        let category = control_budget_category(table, index)?;
        category_rates[category] = checked_control_sum(
            device.factory_tag,
            "Control category rate",
            category_rates[category],
            rate,
        )?;
    }

    let mut budget = positive_rate_sum;
    for mask in [8, 1, 0x24, 0x10] {
        budget = control_budget_category_pass(
            table,
            &mut category_rates,
            mask,
            budget,
            delta_time_seconds,
        )?;
    }
    budget = checked_control_sum(
        0,
        "final Control category budget",
        budget,
        -positive_rate_sum,
    )?;
    let _remaining =
        control_budget_category_pass(table, &mut category_rates, 2, budget, delta_time_seconds)?;

    let inverse_interval = if delta_time_seconds > 0.0001 {
        checked_control_ratio("inverse Control resource interval", 1.0, delta_time_seconds)?
    } else {
        0.0
    };
    let first_output_sum = checked_control_sum(
        0,
        "Control output rate 5dc categories",
        category_rates[2],
        category_rates[5],
    )?;
    let first_output_sum = checked_control_sum(
        0,
        "Control output rate 5dc total",
        first_output_sum,
        category_rates[0],
    )?;
    let second_output_sum = checked_control_sum(
        0,
        "Control output rate 5e0 categories",
        category_rates[4],
        category_rates[3],
    )?;
    let second_output_sum = checked_control_sum(
        0,
        "Control output rate 5e0 total",
        second_output_sum,
        category_rates[0],
    )?;
    table.current_output_rate_5dc_bits = (-checked_control_product(
        0,
        "Control output rate 5dc",
        first_output_sum,
        inverse_interval,
    )?)
    .to_bits();
    table.current_output_rate_5e0_bits = (-checked_control_product(
        0,
        "Control output rate 5e0",
        second_output_sum,
        inverse_interval,
    )?)
    .to_bits();
    Ok(())
}

// The partial budget passes at 0x2d340 and 0x2dca0 model only six accumulators.
fn control_budget_category(
    table: &MissionControlDeviceTableState,
    index: usize,
) -> Result<usize, ControlResourceAccessError> {
    let devices = match &table.status {
        MissionControlDeviceTableStatus::Available(devices) => devices,
        MissionControlDeviceTableStatus::Unavailable(reason) => {
            return Err(ControlResourceAccessError::TableUnavailable(reason.clone()))
        }
    };
    control::device_category(devices, index as u32, control::category_word)
        .filter(|&category| category < 6)
        .map(|category| category as usize)
        .ok_or_else(|| ControlResourceAccessError::UnsupportedCurrentTag {
            tag: devices[index].descriptor.tag,
        })
}

fn control_budget_device(
    table: &MissionControlDeviceTableState,
    device_index: usize,
) -> Result<&EffectiveControlDevice, ControlResourceAccessError> {
    let devices = match &table.status {
        MissionControlDeviceTableStatus::Available(devices) => devices,
        MissionControlDeviceTableStatus::Unavailable(reason) => {
            return Err(ControlResourceAccessError::TableUnavailable(reason.clone()))
        }
    };
    devices
        .get(device_index)
        .ok_or(ControlResourceAccessError::DeviceIndexOutOfRange {
            device_index,
            device_count: devices.len(),
        })
}

fn control_device_provider_value(
    table: &MissionControlDeviceTableState,
    device: &EffectiveControlDevice,
) -> Result<f32, ControlResourceAccessError> {
    control_device_provider_value_from_status(&table.node_provider_status, device)
}

fn control_device_provider_value_from_status(
    status: &MissionControlNodeProviderTableStatus,
    device: &EffectiveControlDevice,
) -> Result<f32, ControlResourceAccessError> {
    let provider = control_node_provider_row_from_status(status, device.key)?;
    let mut source = node_stage::maximum::ProviderValue {
        row: provider,
        ordinal: device.key,
        multiplier: None,
        product: None,
    };
    let mut value = 0;
    let mut stack = fparkan_x87::X87Stack::EMPTY;
    fparkan_x87::control::node_value::node_value_dc40(
        &mut source,
        device.key,
        1,
        &mut value,
        &mut stack,
    )
    .map_err(|field| ControlResourceAccessError::UnsupportedField {
        factory_tag: device.factory_tag,
        field,
    })?;
    checked_control_float(
        device.factory_tag,
        "node provider value",
        f32::from_bits(value),
    )
}

fn control_device_budget_state(
    device: &EffectiveControlDevice,
) -> Result<u32, ControlResourceAccessError> {
    device
        .native_word_50_bits
        .ok_or(ControlResourceAccessError::UnsupportedField {
            factory_tag: device.factory_tag,
            field: "budget callback word +0x50",
        })
}

fn control_device_budget_provider_gate(
    table: &MissionControlDeviceTableState,
    device: &EffectiveControlDevice,
) -> Result<(u32, u16, u32), ControlResourceAccessError> {
    let row = control_node_provider_row(table, device.key)?;
    let value = row.current_type1_value_bits;
    // Control.dll RVA 0x21820. The projected provider always writes the word,
    // so the initial value of the stack slot is never observed here.
    let (blocked, sw) = fparkan_x87::control::resource_gate(device.key, 0, |_, _, out| {
        *out = value;
    });
    Ok((blocked, sw, value))
}

fn control_device_budget_active_provider_value(
    table: &MissionControlDeviceTableState,
    device: &EffectiveControlDevice,
) -> Result<Option<f32>, ControlResourceAccessError> {
    if control_device_budget_state(device)? == 0 {
        return Ok(None);
    }
    let (blocked, _, value) = control_device_budget_provider_gate(table, device)?;
    if blocked == 1 {
        return Ok(None);
    }
    Ok(Some(f32::from_bits(value)))
}

fn control_device_budget_coefficient(
    device: &EffectiveControlDevice,
    index: usize,
) -> Result<f32, ControlResourceAccessError> {
    let coefficients =
        device
            .coefficient_bits
            .ok_or(ControlResourceAccessError::UnsupportedField {
                factory_tag: device.factory_tag,
                field: "coefficient table",
            })?;
    let bits =
        coefficients
            .get(index)
            .copied()
            .ok_or(ControlResourceAccessError::UnsupportedField {
                factory_tag: device.factory_tag,
                field: "coefficient index",
            })?;
    control_device_float(device, Some(bits), "coefficient")
}

fn control_device_budget_descriptor_float(
    device: &EffectiveControlDevice,
    word_index: usize,
    field: &'static str,
) -> Result<f32, ControlResourceAccessError> {
    let bits = device
        .descriptor
        .fixed_words
        .get(word_index)
        .copied()
        .ok_or(ControlResourceAccessError::UnsupportedField {
            factory_tag: device.factory_tag,
            field,
        })?;
    checked_control_float(device.factory_tag, field, f32::from_bits(bits))
}

fn control_device_resource_availability(
    table: &MissionControlDeviceTableState,
    factory_tag: u32,
    revive_exhausted: bool,
) -> Result<f32, ControlResourceAccessError> {
    if revive_exhausted {
        let maximum = table.node_provider_maximum_amount_bits.ok_or(
            ControlResourceAccessError::UnsupportedField {
                factory_tag,
                field: "provider maximum aggregate",
            },
        )?;
        let amount = table.node_provider_amount_bits.ok_or(
            ControlResourceAccessError::UnsupportedField {
                factory_tag,
                field: "provider amount aggregate",
            },
        )?;
        return checked_control_sum(
            factory_tag,
            "revive provider availability",
            checked_control_float(
                factory_tag,
                "provider maximum aggregate",
                f32::from_bits(maximum),
            )?,
            -checked_control_float(
                factory_tag,
                "provider amount aggregate",
                f32::from_bits(amount),
            )?,
        );
    }

    let rows = match &table.node_provider_status {
        MissionControlNodeProviderTableStatus::Available(rows) => rows,
        MissionControlNodeProviderTableStatus::Unavailable(reason) => {
            return Err(ControlResourceAccessError::NodeProviderTableUnavailable(
                reason.clone(),
            ))
        }
    };
    let mut availability = 0.0_f32;
    for row in rows {
        let amount = checked_control_float(
            factory_tag,
            "provider amount for availability",
            f32::from_bits(row.current_amount_bits),
        )?;
        if amount > 0.0 {
            let maximum = checked_control_float(
                factory_tag,
                "provider maximum for availability",
                row.source_row.max_volume,
            )?;
            let free =
                checked_control_sum(factory_tag, "provider free availability", maximum, -amount)?;
            availability = checked_control_sum(
                factory_tag,
                "total provider availability",
                availability,
                free,
            )?;
        }
    }
    Ok(availability)
}

fn control_device_resource_rate(
    table: &MissionControlDeviceTableState,
    device: &EffectiveControlDevice,
    delta_time_seconds: f32,
) -> Result<f32, ControlResourceAccessError> {
    if matches!(device.factory_tag, 2 | 30) {
        return mobile_budget::weapon_rate(table, device, delta_time_seconds).map(|(rate, _)| rate);
    }
    let provider = control_device_budget_active_provider_value(table, device)?;
    if device.factory_tag == 26 || control_factory_uses_generic_budget_callbacks(device.factory_tag)
    {
        let state = device.native_word_50_bits.expect("validated budget state");
        let gate = || u32::from(provider.is_none());
        let descriptor = device.descriptor.fixed_words[8];
        let interval = delta_time_seconds.to_bits();
        let (rate, _) = if device.factory_tag == 26 {
            let Some(extra) = device.tag26_extra_rate_bits else {
                if provider.is_none() {
                    return Ok(0.0);
                }
                return Err(ControlResourceAccessError::UnsupportedField {
                    factory_tag: 26,
                    field: "tag-26 extra rate",
                });
            };
            fparkan_x87::control::tag26_rate(state, descriptor, extra, interval, gate)
        } else {
            fparkan_x87::control::default_rate(state, descriptor, interval, gate)
        };
        return Ok(fparkan_x87::fst32(rate));
    }
    let Some(provider_value) = provider else {
        return Ok(0.0);
    };
    let descriptor_rate =
        control_device_budget_descriptor_float(device, 8, "descriptor resource rate +0x20")?;

    match device.factory_tag {
        5 => Ok(mobile_budget::unmodeled_motion_rate()),
        10 => camouflage::resource_rate(device, delta_time_seconds, descriptor_rate),
        9 => {
            let coefficient_0 = control_device_budget_coefficient(device, 0)?;
            let coefficient_1 = control_device_budget_coefficient(device, 1)?;
            let coefficient_2 = control_device_budget_coefficient(device, 2)?;
            let class9_scale = control_device_float(
                device,
                device.class9_selector0_scale_bits,
                "class-9 selector-0 scale",
            )?;
            let capacity_scale = checked_control_product(
                device.factory_tag,
                "class-9 scaled capacity coefficient",
                coefficient_0,
                class9_scale,
            )?;
            let values =
                device
                    .class9_values_bits
                    .ok_or(ControlResourceAccessError::UnsupportedField {
                        factory_tag: device.factory_tag,
                        field: "class-9 six values +0x98",
                    })?;
            let mut value_sum = 0.0_f32;
            for bits in values {
                value_sum = checked_control_sum(
                    device.factory_tag,
                    "class-9 value sum",
                    value_sum,
                    checked_control_float(
                        device.factory_tag,
                        "class-9 value",
                        f32::from_bits(bits),
                    )?,
                )?;
            }
            let free_values = checked_control_sum(
                device.factory_tag,
                "class-9 free value capacity",
                6.0,
                -value_sum,
            )?;
            let capacity = checked_control_product(
                device.factory_tag,
                "class-9 available capacity",
                free_values,
                capacity_scale,
            )?;
            let query = checked_control_product(
                device.factory_tag,
                "class-9 provider coefficient",
                coefficient_1,
                provider_value,
            )?;
            let query_interval = checked_control_product(
                device.factory_tag,
                "class-9 provider rate times interval",
                query,
                delta_time_seconds,
            )?;
            let interval_rate = checked_control_product(
                device.factory_tag,
                "class-9 interval descriptor rate",
                delta_time_seconds,
                descriptor_rate,
            )?;
            let selected = if capacity < query_interval {
                capacity
            } else {
                query_interval
            };
            let coefficient_cost = checked_control_product(
                device.factory_tag,
                "class-9 coefficient cost",
                coefficient_2,
                selected,
            )?;
            checked_control_sum(
                device.factory_tag,
                "class-9 resource rate",
                -interval_rate,
                -coefficient_cost,
            )
        }
        19 => {
            let coefficient_0 = control_device_budget_coefficient(device, 0)?;
            let multiplier = control_device_float(device, device.multiplier_bits, "multiplier")?;
            let mut raw = checked_control_product(
                device.factory_tag,
                "generator descriptor rate times multiplier",
                descriptor_rate,
                multiplier,
            )?;
            raw = checked_control_product(
                device.factory_tag,
                "generator rate times provider value",
                raw,
                provider_value,
            )?;
            raw = checked_control_product(
                device.factory_tag,
                "generator rate times interval",
                raw,
                delta_time_seconds,
            )?;
            if coefficient_0 > 0.0 {
                let cap = checked_control_product(
                    device.factory_tag,
                    "generator coefficient times multiplier",
                    coefficient_0,
                    multiplier,
                )?;
                let cap = checked_control_product(
                    device.factory_tag,
                    "generator cap times provider value",
                    cap,
                    provider_value,
                )?;
                Ok(if raw < cap { raw } else { cap })
            } else {
                Ok(raw)
            }
        }
        15 => {
            let coefficient_0 = control_device_budget_coefficient(device, 0)?;
            let coefficient_1 = control_device_budget_coefficient(device, 1)?;
            let interval_rate = checked_control_product(
                device.factory_tag,
                "tag-15 interval times descriptor rate",
                delta_time_seconds,
                descriptor_rate,
            )?;
            let base = -interval_rate;
            let query = checked_control_product(
                device.factory_tag,
                "tag-15 provider coefficient",
                coefficient_0,
                provider_value,
            )?;
            let query_interval = checked_control_product(
                device.factory_tag,
                "tag-15 provider rate times interval",
                query,
                delta_time_seconds,
            )?;
            let revive_exhausted =
                device
                    .native_byte_94
                    .ok_or(ControlResourceAccessError::UnsupportedField {
                        factory_tag: device.factory_tag,
                        field: "tag-15 byte +0x94",
                    })?
                    != 0;
            let available =
                control_device_resource_availability(table, device.factory_tag, revive_exhausted)?;
            let selected = if available < query_interval {
                available
            } else {
                query_interval
            };
            let coefficient_cost = checked_control_product(
                device.factory_tag,
                "tag-15 coefficient cost",
                coefficient_1,
                selected,
            )?;
            checked_control_sum(
                device.factory_tag,
                "tag-15 resource rate",
                base,
                -coefficient_cost,
            )
        }
        factory_tag => Err(ControlResourceAccessError::UnsupportedFactoryTag { factory_tag }),
    }
}

// Control.dll RVA 0x2dca0. Checked arithmetic and a subset of update callbacks.
fn control_budget_category_pass(
    table: &mut MissionControlDeviceTableState,
    category_rates: &mut [f32; 6],
    category_mask: u32,
    budget: f32,
    delta_time_seconds: f32,
) -> Result<f32, ControlResourceAccessError> {
    const CATEGORY_MASKS: [u32; 6] = [1, 2, 4, 8, 16, 32];

    let mut demand = 0.0_f32;
    for (index, mask) in CATEGORY_MASKS.into_iter().enumerate() {
        if category_mask & mask != 0 {
            demand =
                checked_control_sum(0, "Control category demand", demand, -category_rates[index])?;
        }
    }
    if demand == 0.0 {
        return Ok(budget);
    }
    let requested_allocation =
        checked_control_ratio("Control category allocation", budget, demand)?;
    let allocation = if requested_allocation <= 1.0 {
        requested_allocation
    } else {
        1.0
    };
    let spent = checked_control_product(0, "Control category budget spent", allocation, demand)?;

    for (index, mask) in CATEGORY_MASKS.into_iter().enumerate() {
        if category_mask & mask != 0 {
            category_rates[index] = checked_control_product(
                0,
                "scaled Control category rate",
                allocation,
                category_rates[index],
            )?;
        }
    }

    let device_count = match &table.status {
        MissionControlDeviceTableStatus::Available(devices) => devices.len(),
        MissionControlDeviceTableStatus::Unavailable(reason) => {
            return Err(ControlResourceAccessError::TableUnavailable(reason.clone()))
        }
    };
    for index in 0..device_count {
        if category_mask & CATEGORY_MASKS[control_budget_category(table, index)?] != 0 {
            control_device_resource_update(table, index, delta_time_seconds, allocation)?;
        }
    }

    checked_control_sum(0, "remaining Control category budget", budget, -spent)
}

fn control_device_resource_update(
    table: &mut MissionControlDeviceTableState,
    device_index: usize,
    delta_time_seconds: f32,
    allocation: f32,
) -> Result<(), ControlResourceAccessError> {
    if matches!(
        control_budget_device(table, device_index)?.factory_tag,
        2 | 30
    ) {
        return mobile_budget::weapon_update(table, device_index, delta_time_seconds, allocation);
    }
    let device = control_budget_device(table, device_index)?;
    let provider = control_device_budget_active_provider_value(table, device)?;
    if device.factory_tag == 26 || control_factory_uses_generic_budget_callbacks(device.factory_tag)
    {
        let state = device.native_word_50_bits.expect("validated budget state");
        let MissionControlDeviceTableStatus::Available(devices) = &mut table.status else {
            unreachable!("checked table")
        };
        let device = &mut devices[device_index];
        let Some(multiplier) = device.multiplier_bits.as_mut() else {
            if provider.is_none() {
                return Ok(());
            }
            return Err(ControlResourceAccessError::UnsupportedField {
                factory_tag: device.factory_tag,
                field: "multiplier",
            });
        };
        fparkan_x87::control::update_multiplier(
            state,
            multiplier,
            delta_time_seconds.to_bits(),
            allocation.to_bits(),
            || u32::from(provider.is_none()),
        );
        return Ok(());
    }
    let Some(provider_value) = provider else {
        return Ok(());
    };
    match device.factory_tag {
        9 => {
            set_control_device_multiplier(table, device_index, allocation)?;
            let device = control_budget_device(table, device_index)?;
            let rate = control_device_resource_rate(table, device, delta_time_seconds)?;
            let allocated_rate = checked_control_product(
                device.factory_tag,
                "class-9 allocated rate",
                rate,
                allocation,
            )?;
            let interval_rate = checked_control_product(
                device.factory_tag,
                "class-9 interval descriptor rate",
                delta_time_seconds,
                control_device_budget_descriptor_float(
                    device,
                    8,
                    "descriptor resource rate +0x20",
                )?,
            )?;
            let remaining = checked_control_sum(
                device.factory_tag,
                "class-9 remaining adjustment",
                -allocated_rate,
                -interval_rate,
            )?;
            if remaining == 0.0 {
                return Ok(());
            }
            let coefficient_2 = control_device_budget_coefficient(device, 2)?;
            let raw_change = if coefficient_2 > 0.0 {
                checked_control_ratio("class-9 adjustment coefficient", remaining, coefficient_2)?
            } else {
                let coefficient_1 = control_device_budget_coefficient(device, 1)?;
                let query = checked_control_product(
                    device.factory_tag,
                    "class-9 provider coefficient",
                    coefficient_1,
                    provider_value,
                )?;
                let query_interval = checked_control_product(
                    device.factory_tag,
                    "class-9 provider rate times interval",
                    query,
                    delta_time_seconds,
                )?;
                if remaining > 0.0 {
                    query_interval
                } else {
                    -query_interval
                }
            };
            let class9_scale = control_device_float(
                device,
                device.class9_selector0_scale_bits,
                "class-9 selector-0 scale",
            )?;
            let coefficient_0 = control_device_budget_coefficient(device, 0)?;
            let capacity_scale = checked_control_product(
                device.factory_tag,
                "class-9 scaled capacity coefficient",
                coefficient_0,
                class9_scale,
            )?;
            if !table.node_provider_distribution_suspended && capacity_scale > 0.0 {
                let divisor = checked_control_product(
                    device.factory_tag,
                    "class-9 six-value scale",
                    capacity_scale,
                    6.0,
                )?;
                let change =
                    checked_control_ratio("class-9 value adjustment", raw_change, divisor)?;
                adjust_control_class9_values(table, device_index, change)?;
            }
        }
        19 => {
            let coefficient_0 = control_device_budget_coefficient(&device, 0)?;
            if coefficient_0 < 0.0 {
                return Ok(());
            }
            let multiplier = control_device_float(&device, device.multiplier_bits, "multiplier")?;
            let rate = control_device_resource_rate(table, &device, delta_time_seconds)?;
            let consumed = checked_control_product(
                device.factory_tag,
                "generator allocated rate",
                rate,
                allocation,
            )?;
            let divisor = checked_control_product(
                device.factory_tag,
                "generator reserve divisor",
                coefficient_0,
                provider_value,
            )?;
            let reserve_change =
                checked_control_ratio("generator reserve change", consumed, divisor)?;
            let new_multiplier = checked_control_sum(
                device.factory_tag,
                "generator multiplier after budget",
                multiplier,
                -reserve_change,
            )?;
            match &mut table.status {
                MissionControlDeviceTableStatus::Available(devices) => {
                    let Some(device) = devices.get_mut(device_index) else {
                        return Err(ControlResourceAccessError::DeviceIndexOutOfRange {
                            device_index,
                            device_count: devices.len(),
                        });
                    };
                    device.multiplier_bits = Some(new_multiplier.to_bits());
                }
                MissionControlDeviceTableStatus::Unavailable(reason) => {
                    return Err(ControlResourceAccessError::TableUnavailable(reason.clone()))
                }
            }
        }
        15 => {
            match &mut table.status {
                MissionControlDeviceTableStatus::Available(devices) => {
                    let Some(device) = devices.get_mut(device_index) else {
                        return Err(ControlResourceAccessError::DeviceIndexOutOfRange {
                            device_index,
                            device_count: devices.len(),
                        });
                    };
                    device.multiplier_bits = Some(allocation.to_bits());
                }
                MissionControlDeviceTableStatus::Unavailable(reason) => {
                    return Err(ControlResourceAccessError::TableUnavailable(reason.clone()))
                }
            };
            let device = control_budget_device(table, device_index)?;
            let coefficient_1 = control_device_budget_coefficient(&device, 1)?;
            let rate = control_device_resource_rate(table, &device, delta_time_seconds)?;
            let allocated_rate = checked_control_product(
                device.factory_tag,
                "tag-15 allocated rate",
                rate,
                allocation,
            )?;
            let interval_rate = checked_control_product(
                device.factory_tag,
                "tag-15 interval descriptor rate",
                delta_time_seconds,
                control_device_budget_descriptor_float(
                    &device,
                    8,
                    "descriptor resource rate +0x20",
                )?,
            )?;
            let remaining = checked_control_sum(
                device.factory_tag,
                "tag-15 remaining amount",
                -allocated_rate,
                -interval_rate,
            )?;
            if remaining < 0.0 {
                return Ok(());
            }
            let revive_exhausted =
                device
                    .native_byte_94
                    .ok_or(ControlResourceAccessError::UnsupportedField {
                        factory_tag: device.factory_tag,
                        field: "tag-15 byte +0x94",
                    })?
                    != 0;
            let delta = if coefficient_1 > 0.0 {
                checked_control_ratio("tag-15 provider amount change", remaining, coefficient_1)?
            } else {
                let available = control_device_resource_availability(
                    table,
                    device.factory_tag,
                    revive_exhausted,
                )?;
                let provider_value = control_device_provider_value(table, &device)?;
                let coefficient_0 = control_device_budget_coefficient(&device, 0)?;
                let query = checked_control_product(
                    device.factory_tag,
                    "tag-15 provider coefficient",
                    coefficient_0,
                    provider_value,
                )?;
                let query_interval = checked_control_product(
                    device.factory_tag,
                    "tag-15 provider rate times interval",
                    query,
                    delta_time_seconds,
                )?;
                if available < query_interval {
                    available
                } else {
                    query_interval
                }
            };
            if !table.node_provider_distribution_suspended && delta != 0.0 {
                distribute_control_node_amount_inner(
                    table,
                    delta,
                    ControlNodeDistributionMode::Sequential,
                    revive_exhausted,
                )?;
            }
        }
        10 => camouflage::update_resource(table, device_index, delta_time_seconds, allocation)?,
        5 => set_control_device_multiplier(table, device_index, allocation)?,
        factory_tag => {
            return Err(ControlResourceAccessError::UnsupportedFactoryTag { factory_tag })
        }
    }
    Ok(())
}

fn set_control_device_multiplier(
    table: &mut MissionControlDeviceTableState,
    device_index: usize,
    value: f32,
) -> Result<(), ControlResourceAccessError> {
    let device = control_budget_device(table, device_index)?;
    let factory_tag = device.factory_tag;
    let value = checked_control_float(factory_tag, "multiplier", value)?;
    match &mut table.status {
        MissionControlDeviceTableStatus::Available(devices) => {
            let Some(device) = devices.get_mut(device_index) else {
                return Err(ControlResourceAccessError::DeviceIndexOutOfRange {
                    device_index,
                    device_count: devices.len(),
                });
            };
            device.multiplier_bits = Some(value.to_bits());
        }
        MissionControlDeviceTableStatus::Unavailable(reason) => {
            return Err(ControlResourceAccessError::TableUnavailable(reason.clone()))
        }
    }
    Ok(())
}

fn adjust_control_class9_values(
    table: &mut MissionControlDeviceTableState,
    device_index: usize,
    change: f32,
) -> Result<(), ControlResourceAccessError> {
    const CLASS9_AVERAGE_FACTOR: f32 = f32::from_bits(0x3e2a_aaab);

    let device = control_budget_device(table, device_index)?;
    let values = device
        .class9_values_bits
        .ok_or(ControlResourceAccessError::UnsupportedField {
            factory_tag: device.factory_tag,
            field: "class-9 six values +0x98",
        })?;
    let deltas = device
        .class9_deltas_bits
        .ok_or(ControlResourceAccessError::UnsupportedField {
            factory_tag: device.factory_tag,
            field: "class-9 six deltas +0xb0",
        })?;
    let factory_tag = device.factory_tag;
    let mut sum = 0.0_f32;
    for bits in values {
        sum = checked_control_sum(
            factory_tag,
            "class-9 value sum",
            sum,
            checked_control_float(factory_tag, "class-9 value", f32::from_bits(bits))?,
        )?;
    }
    let average = checked_control_product(
        factory_tag,
        "class-9 value average",
        sum,
        CLASS9_AVERAGE_FACTOR,
    )?;
    let mut updated_values = values;
    let mut updated_deltas = deltas;
    if change > 0.0 && average != 1.0 {
        let remaining =
            checked_control_sum(factory_tag, "class-9 remaining average", 1.0, -average)?;
        let factor =
            checked_control_ratio("class-9 positive adjustment factor", change, remaining)?;
        let factor = if factor > 1.0 { 1.0 } else { factor };
        for index in 0..6 {
            let value =
                checked_control_float(factory_tag, "class-9 value", f32::from_bits(values[index]))?;
            let delta = checked_control_float(
                factory_tag,
                "class-9 accumulated delta",
                f32::from_bits(deltas[index]),
            )?;
            let room = checked_control_sum(factory_tag, "class-9 value room", 1.0, -value)?;
            let adjustment = checked_control_product(
                factory_tag,
                "class-9 positive value adjustment",
                room,
                factor,
            )?;
            updated_values[index] = checked_control_sum(
                factory_tag,
                "class-9 value after positive adjustment",
                value,
                adjustment,
            )?
            .to_bits();
            updated_deltas[index] = checked_control_sum(
                factory_tag,
                "class-9 delta after positive adjustment",
                delta,
                adjustment,
            )?
            .to_bits();
        }
    } else if change < 0.0 && average != 0.0 {
        let factor = checked_control_ratio("class-9 negative adjustment factor", -change, average)?;
        let factor = if factor > 1.0 { 1.0 } else { factor };
        for index in 0..6 {
            let value =
                checked_control_float(factory_tag, "class-9 value", f32::from_bits(values[index]))?;
            let delta = checked_control_float(
                factory_tag,
                "class-9 accumulated delta",
                f32::from_bits(deltas[index]),
            )?;
            let removed = checked_control_product(
                factory_tag,
                "class-9 negative value adjustment",
                factor,
                value,
            )?;
            updated_values[index] = checked_control_sum(
                factory_tag,
                "class-9 value after negative adjustment",
                value,
                -removed,
            )?
            .to_bits();
            updated_deltas[index] = checked_control_sum(
                factory_tag,
                "class-9 delta after negative adjustment",
                delta,
                -removed,
            )?
            .to_bits();
        }
    }

    match &mut table.status {
        MissionControlDeviceTableStatus::Available(devices) => {
            let Some(device) = devices.get_mut(device_index) else {
                return Err(ControlResourceAccessError::DeviceIndexOutOfRange {
                    device_index,
                    device_count: devices.len(),
                });
            };
            device.class9_values_bits = Some(updated_values);
            device.class9_deltas_bits = Some(updated_deltas);
        }
        MissionControlDeviceTableStatus::Unavailable(reason) => {
            return Err(ControlResourceAccessError::TableUnavailable(reason.clone()))
        }
    }
    Ok(())
}

fn query_control_device_table_resource(
    table: &MissionControlDeviceTableState,
    selector: u32,
) -> Result<Option<f32>, ControlResourceAccessError> {
    if !matches!(selector, 1 | 2 | 15) {
        return Err(ControlResourceAccessError::UnsupportedSelector(selector));
    }
    let entries = match &table.status {
        MissionControlDeviceTableStatus::Available(entries) => entries,
        MissionControlDeviceTableStatus::Unavailable(reason) => {
            return Err(ControlResourceAccessError::TableUnavailable(reason.clone()));
        }
    };

    if selector == 15 {
        let Some(class9) = entries.iter().rev().find(|entry| entry.factory_tag == 9) else {
            return Ok(None);
        };
        let Some(class21) = entries.iter().rev().find(|entry| entry.factory_tag == 21) else {
            return Ok(None);
        };

        let mut sum = control_device_budget_coefficient(class21, 5)?;
        for index in (0..5).rev() {
            sum = checked_control_sum(
                21,
                "sum",
                sum,
                control_device_budget_coefficient(class21, index)?,
            )?;
        }
        return checked_control_product(
            9,
            "selector-15 value",
            control_device_selector_zero(class9)?,
            sum,
        )
        .map(Some);
    }

    let mut numerator = 0.0_f32;
    let mut denominator = 0.0_f32;
    for entry in entries.iter().filter(|entry| entry.descriptor.tag == 19) {
        let base = control_device_selector_zero(entry)?;
        if base < 0.0 {
            return Ok(Some(if selector == 1 { 1.0 } else { base }));
        }
        if selector == 2 {
            denominator = checked_control_sum(entry.factory_tag, "sum", denominator, base)?;
        } else {
            let multiplier = control_device_float(entry, entry.multiplier_bits, "multiplier")?;
            let weighted = checked_control_product(
                entry.factory_tag,
                "weighted value",
                control_device_coefficient(entry)?,
                multiplier,
            )?;
            numerator = checked_control_sum(entry.factory_tag, "numerator", numerator, weighted)?;
            denominator = checked_control_sum(entry.factory_tag, "denominator", denominator, base)?;
        }
    }

    if selector == 2 {
        return Ok((denominator > 0.0).then_some(denominator));
    }
    if denominator <= 0.0 {
        return Ok(None);
    }
    checked_control_ratio("ratio", numerator, denominator).map(Some)
}

fn query_control_device_table_selector(
    table: &MissionControlDeviceTableState,
    device_index: usize,
    selector: u32,
) -> Result<Option<f32>, ControlResourceAccessError> {
    if !matches!(selector, 6 | 0x400 | 0xe00) {
        return Err(ControlResourceAccessError::UnsupportedSelector(selector));
    }
    let devices = match &table.status {
        MissionControlDeviceTableStatus::Available(devices) => devices,
        MissionControlDeviceTableStatus::Unavailable(reason) => {
            return Err(ControlResourceAccessError::TableUnavailable(reason.clone()));
        }
    };
    let device =
        devices
            .get(device_index)
            .ok_or(ControlResourceAccessError::DeviceIndexOutOfRange {
                device_index,
                device_count: devices.len(),
            })?;
    if selector == 0x400 {
        return control_device_provider_value_from_status(&table.node_provider_status, device)
            .map(Some);
    }
    if selector == 6 {
        if device.descriptor.tag != 2 {
            return Ok(None);
        }
        if device.factory_tag != 2 {
            return Err(ControlResourceAccessError::UnsupportedFactoryTag {
                factory_tag: device.factory_tag,
            });
        }
        return control_device_float(device, device.device174_bits, "+0x174").map(Some);
    }
    query_control_device_selector(device, &table.node_provider_status)
}

fn query_control_device_selector(
    device: &EffectiveControlDevice,
    provider_status: &MissionControlNodeProviderTableStatus,
) -> Result<Option<f32>, ControlResourceAccessError> {
    match device.descriptor.tag {
        5 | 26 => {}
        10 | 21 => {
            return Err(ControlResourceAccessError::UnsupportedCurrentTag {
                tag: device.descriptor.tag,
            });
        }
        _ => return Ok(None),
    }
    if !matches!(device.factory_tag, 5 | 26) {
        return Err(ControlResourceAccessError::UnsupportedFactoryTag {
            factory_tag: device.factory_tag,
        });
    }
    let provider = control_node_provider_row_from_status(provider_status, device.key)?;
    let coefficients =
        device
            .coefficient_bits
            .as_ref()
            .ok_or(ControlResourceAccessError::UnsupportedField {
                factory_tag: device.factory_tag,
                field: "coefficient",
            })?;
    let (selector, multiplier) = if device.descriptor.tag == 26 {
        let multiplier =
            device
                .multiplier_bits
                .ok_or(ControlResourceAccessError::UnsupportedField {
                    factory_tag: device.factory_tag,
                    field: "multiplier",
                })?;
        (0x300, multiplier)
    } else {
        (0x100, 0) // Bit 0x200 is clear, so +0x4c is not read.
    };
    let (value, _) = fparkan_x87::control::resource_value(
        device.key,
        selector,
        coefficients,
        multiplier,
        |_, _, out| *out = provider.current_type1_value_bits,
    );
    Ok(Some(fparkan_x87::fst32(value)))
}

fn set_control_device_table_selector(
    table: &mut MissionControlDeviceTableState,
    device_index: usize,
    selector: u32,
    value: f32,
) -> Result<bool, ControlResourceAccessError> {
    if selector != 0x500 {
        return Err(ControlResourceAccessError::UnsupportedSelector(selector));
    }
    let devices = match &table.status {
        MissionControlDeviceTableStatus::Available(devices) => devices,
        MissionControlDeviceTableStatus::Unavailable(reason) => {
            return Err(ControlResourceAccessError::TableUnavailable(reason.clone()))
        }
    };
    let device =
        devices
            .get(device_index)
            .ok_or(ControlResourceAccessError::DeviceIndexOutOfRange {
                device_index,
                device_count: devices.len(),
            })?;
    if device.descriptor.tag != 26 {
        return Ok(false);
    }
    if device.factory_tag != 26 {
        return Err(ControlResourceAccessError::UnsupportedFactoryTag {
            factory_tag: device.factory_tag,
        });
    }
    if device.tag26_extra_rate_bits.is_none() {
        return Err(ControlResourceAccessError::UnsupportedField {
            factory_tag: device.factory_tag,
            field: "tag-26 extra rate +0xa4",
        });
    }
    let value = checked_control_float(device.factory_tag, "tag-26 extra rate", value)?;
    let MissionControlDeviceTableStatus::Available(devices) = &mut table.status else {
        unreachable!("table status validated before mutation");
    };
    devices[device_index].tag26_extra_rate_bits = Some(value.to_bits());
    Ok(true)
}

fn query_behavior_profile_ore_rate(
    table: &MissionControlDeviceTableState,
    transfer_ore_off_board_bits: u32,
) -> Result<f32, ControlResourceAccessError> {
    let devices = match &table.status {
        MissionControlDeviceTableStatus::Available(devices) => devices,
        MissionControlDeviceTableStatus::Unavailable(reason) => {
            return Err(ControlResourceAccessError::TableUnavailable(reason.clone()));
        }
    };
    let mut total = 0.0_f32;
    for (device_index, device) in devices.iter().enumerate() {
        if device.descriptor.tag != 26 {
            continue;
        }
        if let Some(value) = query_control_device_table_selector(table, device_index, 0xe00)? {
            total = checked_control_sum(26, "Behavior resource sum", total, value)?;
        }
    }
    checked_control_product(
        26,
        "Transfer_Ore_OffBoard",
        total,
        checked_control_float(
            26,
            "Transfer_Ore_OffBoard",
            f32::from_bits(transfer_ore_off_board_bits),
        )?,
    )
}

#[derive(Clone, Copy, Default)]
struct BehaviorTickTotals {
    power_available: f32,
    ore_available: f32,
    power_weighted_demand: f32,
    power_demand: f32,
    ore_weighted_demand: f32,
    ore_demand: f32,
    ore_in_buffer: f32,
}

#[derive(Clone, Copy, Default)]
struct BehaviorAllocation {
    priority: f32,
    residual: f32,
    consumption: f32,
}

fn behavior_difference(lhs: f32, rhs: f32, field: &'static str) -> Result<f32, String> {
    let range_probe = f64::from(lhs) - f64::from(rhs);
    check_control_range_probe(None, field, range_probe).map_err(|error| format!("{error:?}"))?;
    checked_control_float(0, field, lhs - rhs).map_err(|error| format!("{error:?}"))
}

fn behavior_product(lhs: f32, rhs: f32, field: &'static str) -> Result<f32, String> {
    checked_control_product(0, field, lhs, rhs).map_err(|error| format!("{error:?}"))
}

fn behavior_allocation(
    available: f32,
    demand: f32,
    weighted_demand: f32,
) -> Result<BehaviorAllocation, String> {
    if available <= 0.0 || demand <= 0.0 {
        Ok(BehaviorAllocation::default())
    } else if available <= weighted_demand {
        Ok(BehaviorAllocation {
            priority: checked_control_ratio("priority allocation", available, weighted_demand)
                .map_err(|error| format!("{error:?}"))?,
            residual: 0.0,
            consumption: 1.0,
        })
    } else if available < demand {
        let residual_available =
            behavior_difference(available, weighted_demand, "residual available")?;
        let residual_demand = behavior_difference(demand, weighted_demand, "residual demand")?;
        Ok(BehaviorAllocation {
            priority: 1.0,
            residual: checked_control_ratio(
                "residual allocation",
                residual_available,
                residual_demand,
            )
            .map_err(|error| format!("{error:?}"))?,
            consumption: 1.0,
        })
    } else {
        Ok(BehaviorAllocation {
            priority: 1.0,
            residual: 1.0,
            consumption: checked_control_ratio("source consumption", demand, available)
                .map_err(|error| format!("{error:?}"))?,
        })
    }
}

fn behavior_add_total(total: &mut f32, value: f32, field: &'static str) -> Result<(), String> {
    *total = checked_control_sum(0, field, *total, value).map_err(|error| format!("{error:?}"))?;
    Ok(())
}

fn behavior_profile_for_handle<'a>(
    profiles: &'a [BehaviorProfileState],
    handle: ObjectHandle,
) -> Result<&'a BehaviorProfileState, String> {
    profiles
        .iter()
        .find(|profile| profile.handle == handle)
        .ok_or_else(|| format!("Behavior profile for object {handle:?} is unavailable"))
}

fn behavior_ore_index_for_handle(
    ore_states: &[BehaviorOreState],
    handle: ObjectHandle,
) -> Result<usize, String> {
    ore_states
        .iter()
        .position(|state| state.handle == handle)
        .ok_or_else(|| format!("CurrentOre property for object {handle:?} is unavailable"))
}

fn behavior_control_index_for_handle(
    control_tables: &[MissionControlDeviceTableState],
    handle: ObjectHandle,
) -> Result<usize, String> {
    let index = control_tables
        .iter()
        .position(|table| table.handle == handle)
        .ok_or_else(|| format!("Control interface for object {handle:?} is unavailable"))?;
    match &control_tables[index].status {
        MissionControlDeviceTableStatus::Available(_) => Ok(index),
        MissionControlDeviceTableStatus::Unavailable(reason) => Err(format!(
            "Control interface for object {handle:?} is unresolved: {reason:?}"
        )),
    }
}

fn behavior_checked_property(state: &BehaviorOreState, maximum: bool) -> Result<f32, String> {
    let (field, bits) = if maximum {
        ("MaximumOre", state.maximum_ore_bits)
    } else {
        ("CurrentOre", state.current_ore_bits)
    };
    checked_control_float(state.class_flags, field, f32::from_bits(bits))
        .map_err(|error| format!("{error:?}"))
}

fn behavior_tick_resource_rate(
    class_flags: u32,
    handle: ObjectHandle,
    selector: u32,
    profiles: &[BehaviorProfileState],
    control_tables: &[MissionControlDeviceTableState],
) -> Result<f32, String> {
    let profile = behavior_profile_for_handle(profiles, handle)?;
    match selector {
        0x1005 => checked_control_float(
            class_flags,
            "Transfer_Power_Out",
            f32::from_bits(profile.transfer_power_out_bits),
        )
        .map_err(|error| format!("{error:?}")),
        0x1002 => {
            let table_index = behavior_control_index_for_handle(control_tables, handle)?;
            query_behavior_profile_ore_rate(
                &control_tables[table_index],
                profile.transfer_ore_off_board_bits,
            )
            .map_err(|error| format!("{error:?}"))
        }
        _ => Err(format!(
            "unsupported Behavior resource selector {selector:#x}"
        )),
    }
}

fn behavior_query_control(
    control_tables: &[MissionControlDeviceTableState],
    handle: ObjectHandle,
    selector: u32,
) -> Result<f32, String> {
    let table_index = behavior_control_index_for_handle(control_tables, handle)?;
    query_control_device_table_resource(&control_tables[table_index], selector)
        .map(|value| value.unwrap_or(0.0))
        .map_err(|error| format!("{error:?}"))
}

fn set_control_device_table_multiplier(
    table: &mut MissionControlDeviceTableState,
    value: f32,
) -> Result<(), ControlResourceAccessError> {
    let entries = match &mut table.status {
        MissionControlDeviceTableStatus::Available(entries) => entries,
        MissionControlDeviceTableStatus::Unavailable(reason) => {
            return Err(ControlResourceAccessError::TableUnavailable(reason.clone()));
        }
    };

    let mut has_target = false;
    let mut target_factory_tag = 0;
    for entry in entries.iter() {
        if entry.descriptor.tag != 19 {
            continue;
        }
        let base = control_device_selector_zero(entry)?;
        if base > 0.0 {
            has_target = true;
            target_factory_tag = entry.factory_tag;
        }
    }
    if !has_target {
        return Ok(());
    }
    checked_control_float(target_factory_tag, "multiplier", value)?;
    for entry in entries
        .iter_mut()
        .filter(|entry| entry.descriptor.tag == 19)
    {
        if control_device_selector_zero(entry)? > 0.0 {
            entry.multiplier_bits = Some(value.to_bits());
        }
    }
    Ok(())
}

fn control_device_selector_zero(
    entry: &EffectiveControlDevice,
) -> Result<f32, ControlResourceAccessError> {
    let value = match entry.factory_tag {
        9 => {
            let coefficient = control_device_coefficient(entry)?;
            let scale = control_device_float(
                entry,
                entry.class9_selector0_scale_bits,
                "class-9 selector-0 scale",
            )?;
            checked_control_product(entry.factory_tag, "selector-0 value", coefficient, scale)?
        }
        15 | 19 | 25 => control_device_coefficient(entry)?,
        factory_tag => {
            return Err(ControlResourceAccessError::UnsupportedFactoryTag { factory_tag });
        }
    };
    checked_control_float(entry.factory_tag, "selector-0 value", value)
}

fn control_device_coefficient(
    entry: &EffectiveControlDevice,
) -> Result<f32, ControlResourceAccessError> {
    let words = entry
        .coefficient_bits
        .ok_or(ControlResourceAccessError::UnsupportedField {
            factory_tag: entry.factory_tag,
            field: "coefficient",
        })?;
    control_device_float(entry, Some(words[0]), "coefficient")
}

fn control_device_float(
    entry: &EffectiveControlDevice,
    bits: Option<u32>,
    field: &'static str,
) -> Result<f32, ControlResourceAccessError> {
    let bits = bits.ok_or(ControlResourceAccessError::UnsupportedField {
        factory_tag: entry.factory_tag,
        field,
    })?;
    checked_control_float(entry.factory_tag, field, f32::from_bits(bits))
}

fn checked_control_float(
    factory_tag: u32,
    field: &'static str,
    value: f32,
) -> Result<f32, ControlResourceAccessError> {
    if !value.is_finite() {
        return Err(ControlResourceAccessError::NonFiniteValue { factory_tag, field });
    }
    if value.is_subnormal() {
        return Err(ControlResourceAccessError::SubnormalValue { factory_tag, field });
    }
    Ok(value)
}

fn checked_control_product(
    factory_tag: u32,
    field: &'static str,
    lhs: f32,
    rhs: f32,
) -> Result<f32, ControlResourceAccessError> {
    let range_probe = f64::from(lhs) * f64::from(rhs);
    check_control_range_probe(Some(factory_tag), field, range_probe)?;
    checked_control_float(factory_tag, field, lhs * rhs)
}

fn checked_control_ratio(
    field: &'static str,
    numerator: f32,
    denominator: f32,
) -> Result<f32, ControlResourceAccessError> {
    let range_probe = f64::from(numerator) / f64::from(denominator);
    check_control_range_probe(None, field, range_probe)?;
    checked_control_float(0, field, numerator / denominator)
}

fn checked_control_sum(
    factory_tag: u32,
    field: &'static str,
    lhs: f32,
    rhs: f32,
) -> Result<f32, ControlResourceAccessError> {
    let range_probe = f64::from(lhs) + f64::from(rhs);
    check_control_range_probe(Some(factory_tag), field, range_probe)?;
    checked_control_float(factory_tag, field, lhs + rhs)
}

fn check_control_range_probe(
    factory_tag: Option<u32>,
    field: &'static str,
    range_probe: f64,
) -> Result<(), ControlResourceAccessError> {
    let absolute = range_probe.abs();
    let minimum_normal = f64::from(f32::MIN_POSITIVE);
    let maximum = f64::from(f32::MAX);
    if range_probe != 0.0 && (absolute < minimum_normal || absolute > maximum) {
        return Err(ControlResourceAccessError::UnsupportedFloatRange { factory_tag, field });
    }
    Ok(())
}

fn control_load_profile_float(
    value: f32,
    field: &'static str,
) -> Result<f32, MissionControlOwnerProfileLoadProjectionUnavailableReason> {
    checked_control_float(0, field, value).map_err(|_| {
        MissionControlOwnerProfileLoadProjectionUnavailableReason::UnsupportedFloat { field }
    })
}

fn control_load_profile_product(
    lhs: f32,
    rhs: f32,
    field: &'static str,
) -> Result<f32, MissionControlOwnerProfileLoadProjectionUnavailableReason> {
    let lhs = control_load_profile_float(lhs, field)?;
    let rhs = control_load_profile_float(rhs, field)?;
    checked_control_product(0, field, lhs, rhs).map_err(|_| {
        MissionControlOwnerProfileLoadProjectionUnavailableReason::UnsupportedFloat { field }
    })
}

fn control_load_profile_sum(
    lhs: f32,
    rhs: f32,
    field: &'static str,
) -> Result<f32, MissionControlOwnerProfileLoadProjectionUnavailableReason> {
    let lhs = control_load_profile_float(lhs, field)?;
    let rhs = control_load_profile_float(rhs, field)?;
    checked_control_sum(0, field, lhs, rhs).map_err(|_| {
        MissionControlOwnerProfileLoadProjectionUnavailableReason::UnsupportedFloat { field }
    })
}

fn project_control_load_profile(
    original_words: &[u32; 27],
    current_words: &mut [u32; 27],
    provider_rows: &[MissionControlNodeProviderRow],
    devices: &[EffectiveControlDevice],
    node_sources: Option<&[Option<fparkan_msh::node_property::NodePropertySource<'_>>]>,
    mesh_component_ids: &[u32],
    cache27_bits: Result<Option<u32>, MissionControlOwnerProfileLoadProjectionUnavailableReason>,
) -> Result<
    MissionControlOwnerProfileLoadProjection,
    MissionControlOwnerProfileLoadProjectionUnavailableReason,
> {
    use MissionControlOwnerProfileLoadProjectionUnavailableReason as Unavailable;

    let Some(node_sources) = node_sources else {
        return Err(Unavailable::UnknownModelMapping {
            global_node_ordinal: None,
        });
    };
    let cache27_bits = cache27_bits?;
    let first_component_zero = fparkan_msh::first_component_node_5780(mesh_component_ids, 0)
        .and_then(|ordinal| u32::try_from(ordinal).ok());
    let component_zero_count = u32::try_from(fparkan_msh::count_component_nodes_57c0(
        mesh_component_ids,
        0,
    ))
    .map_err(|_| Unavailable::UnknownModelMapping {
        global_node_ordinal: None,
    })?;
    let component_zero_end = first_component_zero
        .map(|first| {
            first
                .checked_add(component_zero_count)
                .ok_or(Unavailable::UnknownModelMapping {
                    global_node_ordinal: None,
                })
        })
        .transpose()?;

    let mut current_word26 =
        control_load_profile_float(f32::from_bits(original_words[26]), "profile word 26")?;
    let mut aggregate_530 = 0.0_f32;
    let mut aggregate_534 = 0.0_f32;
    let mut aggregate_538 = 0.0_f32;
    let mut row_20_bits = Vec::with_capacity(provider_rows.len());
    let mut stack = fparkan_x87::X87Stack::EMPTY;
    let mut scratch = fparkan_msh::node_property::NodePropertyScratch::default();

    for (row_index, row) in provider_rows.iter().enumerate() {
        let row_ordinal =
            u32::try_from(row_index).map_err(|_| Unavailable::UnknownModelMapping {
                global_node_ordinal: None,
            })?;
        let Some(slot) = node_sources.get(row_index).copied().flatten() else {
            return Err(Unavailable::UnknownModelMapping {
                global_node_ordinal: Some(row_ordinal),
            });
        };
        let selector10_bits = control_profile::node_geometry(slot, 0x10, &mut stack, &mut scratch)
            .ok_or(Unavailable::UnknownModelMapping {
                global_node_ordinal: Some(row_ordinal),
            })?;
        let selector10 =
            control_load_profile_float(f32::from_bits(selector10_bits), "selector 0x10")?;
        aggregate_534 = control_load_profile_sum(aggregate_534, selector10, "aggregate +0x534")?;
        let base_amount = control_load_profile_product(
            row.source_row.mobility_per_volume,
            selector10,
            "provider row +0x20 base",
        )?;
        let mut row_amount = base_amount;
        if first_component_zero.is_some_and(|first| {
            row_ordinal >= first && component_zero_end.is_some_and(|end| row_ordinal < end)
        }) {
            current_word26 = control_load_profile_sum(
                current_word26,
                base_amount,
                "profile word 26 base addition",
            )?;
        }

        let selector_f = control_load_profile_float(
            f32::from_bits(
                control_profile::node_geometry(slot, 0x0f, &mut stack, &mut scratch).ok_or(
                    Unavailable::UnknownModelMapping {
                        global_node_ordinal: Some(row_ordinal),
                    },
                )?,
            ),
            "selector 0xf",
        )?;
        aggregate_530 = control_load_profile_sum(aggregate_530, selector_f, "aggregate +0x530")?;
        if let Some(cache27_bits) = cache27_bits {
            let cache_contribution = control_load_profile_product(
                f32::from_bits(cache27_bits),
                selector_f,
                "profile cache contribution",
            )?;
            row_amount = control_load_profile_sum(
                row_amount,
                cache_contribution,
                "provider row +0x20 cache addition",
            )?;
        }
        aggregate_538 =
            control_load_profile_sum(aggregate_538, row_amount, "aggregate +0x538 provider rows")?;
        row_20_bits.push(row_amount.to_bits());
    }

    for device in devices.iter().rev() {
        let row_index = usize::try_from(device.key).ok();
        let Some(row_index) = row_index.filter(|index| *index < row_20_bits.len()) else {
            return Err(Unavailable::ProviderKeyOutOfRange {
                key: device.key,
                row_count: row_20_bits.len(),
            });
        };
        let contribution = control_load_profile_float(
            f32::from_bits(device.descriptor.fixed_words[7]),
            "device descriptor word 7",
        )?;
        let row_amount = control_load_profile_sum(
            f32::from_bits(row_20_bits[row_index]),
            contribution,
            "provider row +0x20 device contribution",
        )?;
        row_20_bits[row_index] = row_amount.to_bits();
        aggregate_538 = control_load_profile_sum(
            aggregate_538,
            contribution,
            "aggregate +0x538 device contributions",
        )?;
    }

    let final_word26 = control_load_profile_sum(
        current_word26,
        -aggregate_538,
        "profile word 26 final subtraction",
    )?;
    current_words[26] = if final_word26 >= 0.0 {
        final_word26.to_bits()
    } else {
        0.0_f32.to_bits()
    };
    Ok(MissionControlOwnerProfileLoadProjection {
        aggregate_530_bits: aggregate_530.to_bits(),
        aggregate_534_bits: aggregate_534.to_bits(),
        aggregate_538_bits: aggregate_538.to_bits(),
        row_20_bits,
    })
}

fn control_fca0_float(
    value: f32,
    field: &'static str,
) -> Result<f32, MissionControlOwnerProfileFca0UnavailableReason> {
    checked_control_float(0, field, value)
        .map_err(|_| MissionControlOwnerProfileFca0UnavailableReason::UnsupportedFloat { field })
}

fn control_fca0_product(
    lhs: f32,
    rhs: f32,
    field: &'static str,
) -> Result<f32, MissionControlOwnerProfileFca0UnavailableReason> {
    checked_control_product(0, field, lhs, rhs)
        .map_err(|_| MissionControlOwnerProfileFca0UnavailableReason::UnsupportedFloat { field })
}

fn control_fca0_sum(
    lhs: f32,
    rhs: f32,
    field: &'static str,
) -> Result<f32, MissionControlOwnerProfileFca0UnavailableReason> {
    checked_control_sum(0, field, lhs, rhs)
        .map_err(|_| MissionControlOwnerProfileFca0UnavailableReason::UnsupportedFloat { field })
}

fn control_fca0_ratio(
    numerator: f32,
    denominator: f32,
    field: &'static str,
) -> Result<f32, MissionControlOwnerProfileFca0UnavailableReason> {
    checked_control_ratio(field, numerator, denominator)
        .map_err(|_| MissionControlOwnerProfileFca0UnavailableReason::UnsupportedFloat { field })
}

fn control_fca0_clamp_to_profile_cap(
    value: f32,
    cap: f32,
    field: &'static str,
) -> Result<f32, MissionControlOwnerProfileFca0UnavailableReason> {
    let value = control_fca0_float(value, field)?;
    let cap = control_fca0_float(cap, field)?;
    let magnitude = if value < 0.0 { -value } else { value };
    Ok(if magnitude > cap {
        if value < 0.0 {
            -cap
        } else {
            cap
        }
    } else {
        value
    })
}

fn behavior_clan_for_selector(
    selector: u32,
    clan_count: usize,
    super_ai_clan_indices: &[usize],
) -> Option<usize> {
    if selector > LAST_SUPER_AI_TABLE_INDEX {
        return None;
    }
    let clan_index = usize::try_from(selector).ok()?;
    (clan_index < clan_count && super_ai_clan_indices.contains(&clan_index)).then_some(clan_index)
}

fn has_behavior_registration_key(class_flags: u32) -> bool {
    class_flags & BEHAVIOR_REGISTRATION_KEY_FLAG != 0
}

fn native_behavior_ore_defaults(class_flags: u32) -> (u32, u32) {
    match class_flags {
        0x8000_0004 => (0, 0x43fa_0000),
        0x8000_0008 => (0, 0x457a_0000),
        0x0100_2000 => (0, 0x44fa_0000),
        0x0100_4000 => (0x44fa_0000, 0x44fa_0000),
        _ => (0, 0),
    }
}

fn initialize_behavior_ore_state(
    original_id: OriginalObjectId,
    handle: ObjectHandle,
    class_flags: u32,
    properties: &[MissionObjectProperty],
) -> BehaviorOreState {
    let (mut current_ore_bits, maximum_ore_bits) = native_behavior_ore_defaults(class_flags);
    if let Some(property) = properties
        .iter()
        .find(|property| property.name_raw.as_slice() == b"CurrentOre")
    {
        current_ore_bits = property.raw_value[1];
    }
    BehaviorOreState {
        original_id,
        handle,
        class_flags,
        current_ore_bits,
        maximum_ore_bits,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ControlTableTarget {
    Append,
    Override(u32),
}

fn native_control_target_action(target: u32) -> ControlTableTarget {
    if target == u32::MAX {
        ControlTableTarget::Append
    } else {
        ControlTableTarget::Override(target)
    }
}

fn native_component_target_index(
    source_type: Option<u32>,
    devices: &[EffectiveControlDevice],
    parent_component_id: u32,
    raw_local_index: i32,
) -> u32 {
    if source_type == Some(PROTOTYPE_TYPE_EXTO) {
        // AniMesh writes EXTO's mount node to descriptor C4; C8 remains -1,
        // the Control append sentinel.
        u32::MAX
    } else {
        native_into_table_target_index(devices, parent_component_id, raw_local_index)
    }
}

fn native_component_mount_node(
    tree: &[UnitComponentTreeNode],
    component_ids: &[Option<u32>],
    first_global_nodes: &[Option<u32>],
    component_index: usize,
    raw_local_index: i32,
) -> Option<u32> {
    tree.get(component_index)
        .and_then(|node| node.parent_index)
        .and_then(|parent_index| {
            let parent_id = component_ids.get(parent_index).copied().flatten()?;
            let parent_first = first_global_nodes
                .get(parent_index)
                .copied()
                .flatten()
                .unwrap_or(u32::MAX);
            Some(
                parent_first
                    .wrapping_add(raw_local_index as u32)
                    .wrapping_sub(u32::from(parent_id != 0)),
            )
        })
}

fn native_into_table_target_index(
    devices: &[EffectiveControlDevice],
    parent_component_id: u32,
    raw_local_index: i32,
) -> u32 {
    let first_parent_device = devices
        .iter()
        .position(|device| device.component_id == parent_component_id)
        .and_then(|index| u32::try_from(index).ok())
        .unwrap_or(u32::MAX);
    first_parent_device.wrapping_add(raw_local_index as u32)
}

fn native_into_append_key(raw_key: u32) -> u32 {
    if raw_key == 0 {
        u32::MAX
    } else {
        raw_key
    }
}

fn native_ex_to_append_key(
    raw_key: u32,
    component_id: u32,
    mount_node: Option<u32>,
    first_global_node: Option<u32>,
) -> Option<u32> {
    if raw_key == 0 {
        return mount_node;
    }
    if component_id == 0 {
        return Some(raw_key);
    }
    let mount_node = mount_node?;
    if mount_node == u32::MAX {
        return Some(raw_key);
    }
    let first_global_node = first_global_node.unwrap_or(u32::MAX);
    Some(raw_key.wrapping_add(first_global_node).wrapping_sub(1))
}

/// AniMesh.dll RVA 0x2ff0, partial. The Unit DAT building path supplies
/// the host's type through slot +0x2c. The direct path reads the root FourCC.
fn native_control_class_for_root(
    unit_dat_header_flags: Option<u32>,
    prototype_span: Option<&std::ops::Range<usize>>,
    prototypes: &[fparkan_prototype::EffectivePrototype],
) -> Option<MissionControlClassProjection> {
    let header_flags = unit_dat_header_flags?;
    if header_flags & UNIT_DAT_CONTROL_CLASS_HIGH_BIT != 0 {
        return Some(MissionControlClassProjection {
            class_id: fparkan_terrain::building_kind(),
            source: MissionControlClassSource::UnitDatHighBit { header_flags },
        });
    }

    let span = prototype_span?;
    if span.start >= span.end {
        return None;
    }
    let source_type = prototypes.get(span.start)?.source_type?;
    let class_id = match source_type {
        CONTROL_CLASS_SOURCE_BTLU => 4,
        CONTROL_CLASS_SOURCE_BULL => 9,
        CONTROL_CLASS_SOURCE_WPNS => 2,
        CONTROL_CLASS_SOURCE_STAT => 10,
        _ => 0,
    };
    Some(MissionControlClassProjection {
        class_id,
        source: MissionControlClassSource::RootPrototypeFourCc { source_type },
    })
}

fn active_unit_component_order(
    records: &[UnitComponentRecord],
    tree: &[UnitComponentTreeNode],
) -> Vec<usize> {
    if records.is_empty() || tree.is_empty() {
        return Vec::new();
    }
    let mut order = vec![0];
    let mut pending = tree[0].children.iter().rev().copied().collect::<Vec<_>>();
    while let Some(node_index) = pending.pop() {
        let Some(node) = tree.get(node_index) else {
            continue;
        };
        let component_index = node.record_index;
        let Some(component) = records.get(component_index) else {
            continue;
        };
        if component.kind == 0 {
            // The native raw-kind guard returns before visiting this subtree.
            continue;
        }
        order.push(component_index);
        pending.extend(node.children.iter().rev().copied());
    }
    order
}

fn control_device_record_provenance(
    component_index: usize,
    record_index: usize,
    control: &PreparedComponentControl,
) -> ControlDeviceRecordProvenance {
    ControlDeviceRecordProvenance {
        unit_component_index: component_index,
        typed_record_index: record_index,
        source: control.source.clone(),
    }
}

// Control.dll RVA 0x2d4b0 and the key adjustment at 0x9064.
fn append_effective_control_device(
    devices: &mut Vec<EffectiveControlDevice>,
    component_id: u32,
    key: u32,
    component_index: usize,
    record_index: usize,
    control: &PreparedComponentControl,
    descriptor: &PreparedControlTypedRecord,
    reader: &mut control::timeline::RecordReader<
        '_,
        impl FnMut(&Factory2StringPair) -> Factory2PairOutcome,
    >,
) -> Result<usize, MissionControlDeviceTableUnavailableReason> {
    let provenance = control_device_record_provenance(component_index, record_index, control);
    let (multiplier_bits, native_word_50_bits) = native_control_factory_defaults(descriptor.tag);
    let native_byte_94 = native_control_factory_byte_94(descriptor.tag);
    let mut device = EffectiveControlDevice {
        factory_tag: descriptor.tag,
        component_id,
        key: 0,
        coefficient_bits: None,
        multiplier_bits,
        class9_selector0_scale_bits: (descriptor.tag == 9).then_some(0x3f80_0000),
        tag26_extra_rate_bits: (descriptor.tag == 26).then_some(0),
        device174_bits: (descriptor.tag == 2).then_some(0),
        weapon_profile_fc: matches!(descriptor.tag, 2 | 30).then_some(0),
        weapon_motion_94_98: matches!(descriptor.tag, 2 | 30).then_some([0; 2]),
        weapon_charge_bits: None,
        factory2_weapon: (descriptor.tag == 2).then(Factory2WeaponReadout::default),
        class9_values_bits: (descriptor.tag == 9).then_some([0x3f80_0000; 6]),
        class9_deltas_bits: (descriptor.tag == 9).then_some([0; 6]),
        native_word_50_bits,
        timeline_schedule: control::timeline::DEVICE_SCHEDULE_218B0,
        timeline_tracks: Vec::new(),
        record_text: None,
        device_mode_fields: control::device_mode::DeviceModeFields::for_factory(descriptor.tag),
        target: control::device_mode::target::TargetDeviceState::for_factory(descriptor.tag),
        class9_effect_attachment: (descriptor.tag == 9)
            .then(control::pose_support::activation_devices::new_tag9_attachment_25460),
        native_byte_94,
        descriptor: descriptor.clone(),
        factory_provenance: provenance.clone(),
        descriptor_provenance: provenance,
    };
    let next = reader.read_21d50(
        &mut device,
        descriptor,
        control::timeline::RecordTarget::New,
    )?;
    if device.factory_tag == 30 {
        device.weapon_charge_bits = Some(descriptor.fixed_words[12]);
    }
    read_factory2_weapon_record(
        &mut device,
        descriptor,
        component_index,
        record_index,
        reader.stack,
    )?;
    device.key = key;
    devices.push(device);
    Ok(next)
}

fn read_factory2_weapon_record(
    device: &mut EffectiveControlDevice,
    descriptor: &PreparedControlTypedRecord,
    component_index: usize,
    record_index: usize,
    stack: &mut fparkan_x87::X87Stack,
) -> Result<(), MissionControlDeviceTableUnavailableReason> {
    if device.factory_tag != 2 {
        return Ok(());
    }
    let unavailable = || MissionControlDeviceTableUnavailableReason::WeaponRecordUnavailable {
        unit_component_index: component_index,
        typed_record_index: record_index,
    };
    let readout = device.factory2_weapon.as_ref().ok_or_else(unavailable)?;
    let count = readout
        .row_states
        .len()
        .checked_add(descriptor.values.len())
        .ok_or_else(unavailable)?;
    control::weapon::finish_weapon_record_read(device, count, stack)
        .map(|_| ())
        .map_err(|_| unavailable())
}

fn bounded_ascii_c_string(raw: &[u8]) -> Option<String> {
    let end = raw.iter().position(|byte| *byte == 0)?;
    let bytes = &raw[..end];
    if !bytes.is_ascii() {
        return None;
    }
    std::str::from_utf8(bytes).ok().map(str::to_owned)
}

fn fixed_words_ascii_c_string(words: &[u32]) -> Option<String> {
    let bytes = words
        .iter()
        .flat_map(|word| word.to_le_bytes())
        .collect::<Vec<_>>();
    bounded_ascii_c_string(&bytes)
}

fn factory2_pair_from_record(
    descriptor: &PreparedControlTypedRecord,
) -> Option<Factory2StringPair> {
    Some(Factory2StringPair {
        archive: fixed_words_ascii_c_string(&descriptor.fixed_words[27..35])?,
        name: fixed_words_ascii_c_string(&descriptor.fixed_words[35..43])?,
    })
}

fn apply_factory2_pair_update(
    device: &mut EffectiveControlDevice,
    previous_pair: Option<Factory2StringPair>,
    descriptor: &PreparedControlTypedRecord,
    resolve_factory2_pair: &mut dyn FnMut(&Factory2StringPair) -> Factory2PairOutcome,
) {
    if !matches!(device.factory_tag, 2 | 30) {
        return;
    }
    let Some(pair) = factory2_pair_from_record(descriptor) else {
        device.weapon_profile_fc = None;
        device.weapon_motion_94_98 = None;
        if device.factory_tag == 2 {
            device.device174_bits = None;
            device.device_mode_fields = None;
        }
        return;
    };
    if previous_pair
        .as_ref()
        .is_some_and(|previous| previous.matches_ascii_case(&pair))
    {
        return;
    }
    if let (2, Some(control::device_mode::DeviceModeFields::Weapon(fields))) =
        (device.factory_tag, &mut device.device_mode_fields)
    {
        // Control.dll RVA 0x296f0 enters the new pair's initial phase.
        fields.activation_state = 2;
    }
    let outcome = if pair.archive.is_empty() || pair.name.is_empty() {
        Factory2PairOutcome::NativeMiss
    } else {
        resolve_factory2_pair(&pair)
    };
    match outcome {
        Factory2PairOutcome::Value {
            device174_bits,
            weapon_profile_fc,
            weapon_motion_94_98,
        } => {
            if device.factory_tag == 2 {
                device.device174_bits = device174_bits;
            }
            device.weapon_profile_fc = Some(weapon_profile_fc);
            device.weapon_motion_94_98 = Some(weapon_motion_94_98);
        }
        Factory2PairOutcome::NativeMiss => {}
        Factory2PairOutcome::Unrepresentable => {
            if device.factory_tag == 2 {
                device.device174_bits = None;
            }
            device.weapon_profile_fc = None;
            device.weapon_motion_94_98 = None;
        }
    }
    if let (2, Some(control::device_mode::DeviceModeFields::Weapon(fields))) =
        (device.factory_tag, &mut device.device_mode_fields)
    {
        // Control.dll RVA 0x29940 publishes that the pair changed after loading it.
        fields.flags |= 0x0040_0000;
    }
}

// Control.dll RVA 0x2d890. Dispatch on the existing physical device.
fn apply_effective_control_override(
    device: &mut EffectiveControlDevice,
    scene: Option<&mut dyn control::timeline::owner_mesh::startup::Tag9Receiver>,
    descriptor: &PreparedControlTypedRecord,
    component_index: usize,
    record_index: usize,
    control: &PreparedComponentControl,
    reader: &mut control::timeline::RecordReader<
        '_,
        impl FnMut(&Factory2StringPair) -> Factory2PairOutcome,
    >,
) -> Result<usize, MissionControlDeviceTableUnavailableReason> {
    device.descriptor_provenance =
        control_device_record_provenance(component_index, record_index, control);
    let next = reader.read_21d50(
        device,
        descriptor,
        control::timeline::RecordTarget::Override(scene),
    )?;
    if device.factory_tag == 30 {
        device.weapon_charge_bits = Some(descriptor.fixed_words[12]);
    }
    read_factory2_weapon_record(
        device,
        descriptor,
        component_index,
        record_index,
        reader.stack,
    )?;
    Ok(next)
}

fn control_factory_uses_generic_budget_callbacks(factory_tag: u32) -> bool {
    !matches!(factory_tag, 2 | 5 | 9 | 10 | 15 | 17 | 19 | 26 | 30)
}

fn control_factory_override_is_supported(factory_tag: u32) -> bool {
    !matches!(factory_tag, 1 | 17 | 30)
}

fn native_control_factory_defaults(factory_tag: u32) -> (Option<u32>, Option<u32>) {
    match factory_tag {
        1 | 4 => (Some(0x3f80_0000), Some(0x200)),
        3 | 5 | 8 | 21 | 25 | 26 => (Some(0x3f80_0000), Some(0x5)),
        10 => (Some(0x3f80_0000), Some(camouflage::OFF)),
        17 | 19 => (Some(0x3f80_0000), Some(0x20)),
        2 | 27 | 30 => (Some(0x3f80_0000), Some(0)),
        9 => (Some(0x3f80_0000), Some(0x20)),
        15 => (Some(0x3f80_0000), Some(0)),
        _ => (Some(0x3f80_0000), Some(0x5)),
    }
}

fn native_control_factory_byte_94(factory_tag: u32) -> Option<u8> {
    (factory_tag == 15).then_some(0)
}

type ControlProfileCache27 =
    Result<Option<[u32; 3]>, MissionControlOwnerProfileLoadProjectionUnavailableReason>;

fn projectile_resistance_from_cache27(
    cache: ControlProfileCache27,
) -> Result<Option<[u32; 2]>, MissionControlOwnerProfileLoadProjectionUnavailableReason> {
    cache.map(|cache| cache.map(|[_, linear, quadratic]| [linear, quadratic]))
}

fn initialize_control_profile_cache27(
    cache: &mut ControlProfileCache27,
    descriptor: &PreparedControlTypedRecord,
) {
    if descriptor.tag == 27 && cache.is_ok() {
        *cache = Ok(Some([11, 12, 13].map(|word| descriptor.fixed_words[word])));
    }
}

fn update_control_profile_cache27_on_into(
    cache: &mut ControlProfileCache27,
    descriptor: &PreparedControlTypedRecord,
) {
    if descriptor.tag != 27 {
        return;
    }
    match cache {
        Ok(Some(words)) => *words = [11, 12, 13].map(|word| descriptor.fixed_words[word]),
        Ok(None) => *cache = Err(
            MissionControlOwnerProfileLoadProjectionUnavailableReason::MissingProfileCacheOnInto,
        ),
        Err(_) => {}
    }
}

#[cfg(test)]
fn build_control_device_table(
    object_index: usize,
    draft: &MissionObjectDraft,
    assets: &MissionAssets,
    prototype_span: Option<&std::ops::Range<usize>>,
    prototypes: &[fparkan_prototype::EffectivePrototype],
) -> Result<Vec<EffectiveControlDevice>, MissionControlDeviceTableUnavailableReason> {
    build_control_device_projection(object_index, draft, assets, prototype_span, prototypes)
        .map(|projection| projection.devices)
}

#[cfg(test)]
fn build_control_device_projection(
    object_index: usize,
    draft: &MissionObjectDraft,
    assets: &MissionAssets,
    prototype_span: Option<&std::ops::Range<usize>>,
    prototypes: &[fparkan_prototype::EffectivePrototype],
) -> Result<ControlDeviceProjection, MissionControlDeviceTableUnavailableReason> {
    let native_class =
        native_control_class_for_root(draft.unit_dat_header_flags, prototype_span, prototypes);
    let mut resolve_factory2_pair = |_: &Factory2StringPair| Factory2PairOutcome::Unrepresentable;
    build_control_device_projection_with_class(
        object_index,
        draft,
        assets,
        prototype_span,
        prototypes,
        native_class,
        &mut resolve_factory2_pair,
    )
}

fn build_control_device_projection_with_class(
    object_index: usize,
    draft: &MissionObjectDraft,
    assets: &MissionAssets,
    prototype_span: Option<&std::ops::Range<usize>>,
    prototypes: &[fparkan_prototype::EffectivePrototype],
    native_control_class: Option<MissionControlClassProjection>,
    resolve_factory2_pair: &mut dyn FnMut(&Factory2StringPair) -> Factory2PairOutcome,
) -> Result<ControlDeviceProjection, MissionControlDeviceTableUnavailableReason> {
    build_control_component_chain(
        object_index,
        draft,
        assets,
        prototype_span,
        prototypes,
        native_control_class,
        resolve_factory2_pair,
        None,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
fn build_control_component_chain<'host>(
    object_index: usize,
    draft: &MissionObjectDraft,
    assets: &MissionAssets,
    prototype_span: Option<&std::ops::Range<usize>>,
    prototypes: &[fparkan_prototype::EffectivePrototype],
    native_control_class: Option<MissionControlClassProjection>,
    resolve_factory2_pair: &mut dyn FnMut(&Factory2StringPair) -> Factory2PairOutcome,
    mut loaded_mesh: Option<&mut control::timeline::owner_mesh::MeshLoad>,
    mut scene: Option<&mut (dyn control::timeline::owner_mesh::startup::SceneAssembly + 'host)>,
) -> Result<ControlDeviceProjection, MissionControlDeviceTableUnavailableReason> {
    use control::timeline::owner_mesh::{load_step, startup::ComponentPrefix, OwnerMeshError};
    use MissionControlDeviceTableUnavailableReason as Unavailable;

    draft
        .unit_dat_header_flags
        .ok_or(Unavailable::NoUnitDatTree)?;
    if draft.unit_components.is_empty() {
        return Err(Unavailable::InvalidUnitComponentTree);
    }
    let tree = match unit_component_tree(&draft.unit_components) {
        Ok(tree) if !tree.is_empty() => tree,
        _ => return Err(Unavailable::InvalidUnitComponentTree),
    };
    let span = prototype_span.ok_or(Unavailable::ComponentAlignmentMismatch)?;
    let component_controls = assets
        .object_component_controls
        .get(object_index)
        .ok_or(Unavailable::ComponentAlignmentMismatch)?;
    let object_visuals = assets
        .object_visuals
        .get(object_index)
        .ok_or(Unavailable::ComponentAlignmentMismatch)?;
    if span.start > span.end
        || span.end > prototypes.len()
        || span.end - span.start != draft.unit_components.len()
        || component_controls.len() != draft.unit_components.len()
        || object_visuals.len() != draft.unit_components.len()
    {
        return Err(Unavailable::ComponentAlignmentMismatch);
    }

    let prototype_for = |component_index: usize| {
        span.start
            .checked_add(component_index)
            .and_then(|index| prototypes.get(index))
    };
    let active_components = active_unit_component_order(&draft.unit_components, &tree);
    if active_components.first() != Some(&0) {
        return Err(Unavailable::InvalidUnitComponentTree);
    }

    let has_ex_to = active_components.iter().any(|component_index| {
        prototype_for(*component_index)
            .is_some_and(|prototype| prototype.source_type == Some(PROTOTYPE_TYPE_EXTO))
    });
    if has_ex_to {
        for component_index in active_components
            .iter()
            .copied()
            .filter(|index| *index != 0)
        {
            let prototype =
                prototype_for(component_index).ok_or(Unavailable::ComponentAlignmentMismatch)?;
            if prototype.source_type.is_none() {
                return Err(Unavailable::UnknownComponentKindForExTo {
                    unit_component_index: component_index,
                    source_type: None,
                });
            }
        }
    }

    let mut component_ids = vec![None; draft.unit_components.len()];
    component_ids[0] = Some(0_u32);
    let mut next_component_id = 1_u32;
    for component_index in active_components.iter().copied().skip(1) {
        component_ids[component_index] = Some(next_component_id);
        let next = next_component_id
            .checked_add(1)
            .ok_or(Unavailable::ComponentAlignmentMismatch)?;
        next_component_id = next;
    }

    let mut first_global_nodes = vec![None; draft.unit_components.len()];
    if has_ex_to {
        let root_prototype = prototype_for(0).ok_or(Unavailable::ComponentAlignmentMismatch)?;
        let root_is_mesh = matches!(
            root_prototype.geometry,
            fparkan_prototype::PrototypeGeometry::Mesh(_)
        );
        let root_node_count = object_visuals
            .first()
            .and_then(|visual_id| assets.visual_by_id(*visual_id))
            .map(|visual| visual.model_nodes)
            .ok_or(Unavailable::UnsupportedExToNodeMapping {
                unit_component_index: 0,
            })?;
        if !root_is_mesh || root_node_count == 0 {
            return Err(Unavailable::UnsupportedExToNodeMapping {
                unit_component_index: 0,
            });
        }
        let mut global_node_cursor = u32::try_from(root_node_count).map_err(|_| {
            Unavailable::UnsupportedExToNodeMapping {
                unit_component_index: 0,
            }
        })?;
        first_global_nodes[0] = Some(0_u32);
        for component_index in active_components.iter().copied().skip(1) {
            let prototype =
                prototype_for(component_index).ok_or(Unavailable::ComponentAlignmentMismatch)?;
            match prototype.source_type {
                Some(PROTOTYPE_TYPE_EXTO) => {
                    if !matches!(
                        prototype.geometry,
                        fparkan_prototype::PrototypeGeometry::Mesh(_)
                    ) {
                        return Err(Unavailable::UnsupportedExToNodeMapping {
                            unit_component_index: component_index,
                        });
                    }
                    let Some(node_count) = object_visuals
                        .get(component_index)
                        .and_then(|visual_id| assets.visual_by_id(*visual_id))
                        .map(|visual| visual.model_nodes)
                    else {
                        return Err(Unavailable::UnsupportedExToNodeMapping {
                            unit_component_index: component_index,
                        });
                    };
                    if node_count == 0 {
                        return Err(Unavailable::UnsupportedExToNodeMapping {
                            unit_component_index: component_index,
                        });
                    }
                    if node_count > 1 {
                        first_global_nodes[component_index] = Some(global_node_cursor);
                    }
                    let contribution = u32::try_from(node_count - 1).map_err(|_| {
                        Unavailable::UnsupportedExToNodeMapping {
                            unit_component_index: component_index,
                        }
                    })?;
                    let next_cursor =
                        global_node_cursor
                            .checked_add(contribution)
                            .ok_or_else(|| Unavailable::UnsupportedExToNodeMapping {
                                unit_component_index: component_index,
                            })?;
                    global_node_cursor = next_cursor;
                }
                Some(_) => {}
                None => {
                    return Err(Unavailable::UnknownComponentKindForExTo {
                        unit_component_index: component_index,
                        source_type: None,
                    });
                }
            }
        }
    }

    let mut global_mesh_states = Vec::new();
    let mut global_mesh_armor = Vec::new();
    let mut global_control_profile_sources = Vec::new();
    let mut global_mesh_component_ids = Vec::new();
    let mut root_control_profile_model_known = false;
    let mut global_node_cursor = 0_usize;
    let mut mesh_property_stack = fparkan_x87::X87Stack::EMPTY;
    let mut mesh_property_scratch = fparkan_msh::node_property::NodePropertyScratch::default();
    for component_index in active_components.iter().copied() {
        let prototype =
            prototype_for(component_index).ok_or(Unavailable::ComponentAlignmentMismatch)?;
        let is_root = component_index == 0;
        let is_ex_to = !is_root && prototype.source_type == Some(PROTOTYPE_TYPE_EXTO);
        if !is_root && !is_ex_to {
            continue;
        }

        let visual = object_visuals
            .get(component_index)
            .and_then(|visual_id| assets.visual_by_id(*visual_id));
        let node_count = visual.map_or(0, |visual| visual.model_nodes);
        let model = visual
            .and_then(|visual| visual.model_id)
            .and_then(|model_id| assets.model_by_id(model_id));
        if is_root {
            root_control_profile_model_known = model.is_some();
        }
        let parent_base = if is_ex_to {
            i32::try_from(global_node_cursor)
                .ok()
                .and_then(|count| count.checked_sub(1))
                .ok_or(Unavailable::UnsupportedExToNodeMapping {
                    unit_component_index: component_index,
                })?
        } else {
            0
        };
        let mount_node = if is_root {
            Some(0)
        } else {
            native_component_mount_node(
                &tree,
                &component_ids,
                &first_global_nodes,
                component_index,
                draft.unit_components[component_index].parent_or_link,
            )
        };
        let component_id =
            component_ids[component_index].ok_or(Unavailable::ComponentAlignmentMismatch)?;
        let first_source_node = usize::from(is_ex_to);
        for source_node_index in first_source_node..node_count {
            global_mesh_states.push(model.and_then(|model| {
                initial_control_mesh_state(
                    model,
                    source_node_index,
                    parent_base,
                    mount_node,
                    &mut mesh_property_stack,
                    &mut mesh_property_scratch,
                )
            }));
            global_mesh_armor.push(model.and_then(|model| {
                warbot_stats::armored_stages(model, source_node_index, draft.scale)
            }));
            global_control_profile_sources.push(model.and_then(|model| {
                control_profile::node_property_source(
                    &model.validated,
                    source_node_index,
                    0,
                    CONTROL_LOAD_FAC0_SCALE_BITS,
                )
            }));
            global_mesh_component_ids.push(component_id);
        }
        let contribution = node_count.saturating_sub(first_source_node);
        global_node_cursor = global_node_cursor
            .checked_add(contribution)
            .ok_or(Unavailable::ComponentAlignmentMismatch)?;
    }

    let mut devices = Vec::new();
    let mut timeline = control::timeline::OwnerTimeline::default();
    let mut device_read_stack = fparkan_x87::X87Stack::EMPTY;
    let mut record_reader = control::timeline::RecordReader {
        base: 0,
        stack: &mut device_read_stack,
        resolve_pair: resolve_factory2_pair,
    };
    let mut owner_profile = None;
    let mut profile_cache27_bits = Ok(None);
    let mut node_provider_status = MissionControlNodeProviderTableStatus::Available(Vec::new());
    let mut has_control_resource = false;
    for component_index in active_components {
        let prototype =
            prototype_for(component_index).ok_or(Unavailable::ComponentAlignmentMismatch)?;
        let component_id =
            component_ids[component_index].ok_or(Unavailable::ComponentAlignmentMismatch)?;
        let is_root = component_index == 0;
        let is_ex_to = prototype.source_type == Some(PROTOTYPE_TYPE_EXTO);
        let raw_local_index = draft.unit_components[component_index].parent_or_link;
        let mount_node = if is_ex_to {
            native_component_mount_node(
                &tree,
                &component_ids,
                &first_global_nodes,
                component_index,
                raw_local_index,
            )
        } else {
            None
        };
        if is_root || is_ex_to {
            load_step(loaded_mesh.as_deref_mut(), |owner| {
                let mesh = &mut owner.mesh;
                let visual = object_visuals
                    .get(component_index)
                    .and_then(|id| assets.visual_by_id(*id));
                mesh.append(assets, visual, component_id, mount_node)?;
                if !is_root {
                    if let Some(host) = scene.as_deref_mut() {
                        host.exto_added(mesh, assets, component_id, record_reader.stack)
                            .map_err(|source| OwnerMeshError::Assembly {
                                component: component_id,
                                source,
                            })?;
                    }
                }
                Ok(())
            });
        }
        if prototype.control_resource.is_none() {
            continue;
        }
        has_control_resource = true;
        if matches!(
            prototype.geometry,
            fparkan_prototype::PrototypeGeometry::NonGeometric
        ) {
            return Err(Unavailable::NonGeometricControlResource {
                unit_component_index: component_index,
            });
        }
        let control = component_controls[component_index].as_ref().ok_or(
            Unavailable::ControlResourceUnavailable {
                unit_component_index: component_index,
            },
        )?;
        if let PreparedControlEffectSection::Unsupported {
            typed_record_index: Some(first_unparsed_record),
            ..
        } = &control.effect_section
        {
            return Err(Unavailable::IncompleteTypedRecordList {
                unit_component_index: component_index,
                first_unparsed_record: *first_unparsed_record,
            });
        }

        if component_id == 0 {
            owner_profile = Some((
                control.source.clone(),
                component_index,
                component_id,
                control.native_profile_words,
            ));
        }
        let parent_component_id = tree
            .get(component_index)
            .and_then(|node| node.parent_index)
            .and_then(|parent_index| component_ids.get(parent_index).copied().flatten())
            .unwrap_or(u32::MAX);
        if is_root {
            append_control_node_provider_rows(
                &mut node_provider_status,
                component_index,
                prototype.node_data_resource.as_ref(),
                control.node_data.as_ref(),
                false,
            );
        } else if is_ex_to && mount_node.is_some_and(|node| node != u32::MAX) {
            append_control_node_provider_rows(
                &mut node_provider_status,
                component_index,
                prototype.node_data_resource.as_ref(),
                control.node_data.as_ref(),
                true,
            );
        }
        let first_global_node = first_global_nodes.get(component_index).copied().flatten();
        let first_new_device = devices.len();
        if component_id == 0 {
            timeline
                .prepare_drive_weights_8f57(&control.support, record_reader.stack)
                .map_err(|rva| Unavailable::DriveWeightPreparation {
                    unit_component_index: component_index,
                    rva,
                })?;
        }
        record_reader.base = timeline.append_component_8b10(
            component_index,
            component_id,
            if is_root {
                0
            } else {
                mount_node.unwrap_or(u32::MAX)
            },
            first_global_node,
            control,
        );
        if component_id != 0 {
            load_step(loaded_mesh.as_deref_mut(), |owner| {
                owner
                    .mesh
                    .bind(
                        component_id,
                        &mut timeline,
                        &mut devices,
                        component_controls,
                        record_reader.stack,
                    )
                    .map(|_| ())
            });
        }
        let native_target = if is_root {
            u32::MAX
        } else {
            native_component_target_index(
                prototype.source_type,
                &devices,
                parent_component_id,
                raw_local_index,
            )
        };
        match native_control_target_action(native_target) {
            ControlTableTarget::Append => {
                for (record_index, descriptor) in control.typed_records.iter().enumerate() {
                    let raw_key = descriptor.fixed_words[1];
                    let key = if is_root {
                        raw_key
                    } else if is_ex_to {
                        native_ex_to_append_key(
                            raw_key,
                            component_id,
                            mount_node,
                            first_global_node,
                        )
                        .ok_or(
                            Unavailable::UnsupportedExToNodeMapping {
                                unit_component_index: component_index,
                            },
                        )?
                    } else {
                        native_into_append_key(raw_key)
                    };
                    append_effective_control_device(
                        &mut devices,
                        component_id,
                        key,
                        component_index,
                        record_index,
                        control,
                        descriptor,
                        &mut record_reader,
                    )?;
                    initialize_control_profile_cache27(&mut profile_cache27_bits, descriptor);
                }
            }
            ControlTableTarget::Override(target_index) => {
                let descriptor =
                    control
                        .typed_records
                        .first()
                        .ok_or(Unavailable::MissingOverrideRecord {
                            unit_component_index: component_index,
                        })?;
                let target_index_usize = usize::try_from(target_index).map_err(|_| {
                    Unavailable::OverrideIndexOutOfRange {
                        unit_component_index: component_index,
                        target_index,
                    }
                })?;
                let device = devices.get_mut(target_index_usize).ok_or(
                    Unavailable::OverrideIndexOutOfRange {
                        unit_component_index: component_index,
                        target_index,
                    },
                )?;
                if !control_factory_override_is_supported(device.factory_tag) {
                    return Err(Unavailable::UnsupportedOverrideReceiver {
                        factory_tag: device.factory_tag,
                    });
                }
                apply_effective_control_override(
                    device,
                    scene.as_mut().map(|owner| {
                        &mut **owner
                            as &mut dyn control::timeline::owner_mesh::startup::Tag9Receiver
                    }),
                    descriptor,
                    component_index,
                    0,
                    control,
                    &mut record_reader,
                )?;
                update_control_profile_cache27_on_into(&mut profile_cache27_bits, descriptor);
            }
        }
        timeline.finish_component_8b10(
            record_reader.base,
            first_new_device,
            &mut devices,
            record_reader.stack,
        );
        if component_id == 0 {
            use control::timeline::owner_mesh::BodyProfileWords;
            load_step(loaded_mesh.as_deref_mut(), |owner| {
                owner.profile_binding.bind_143e0(
                    Some(BodyProfileWords::Original),
                    Some(BodyProfileWords::Current),
                );
                Ok(())
            });
        }
        if let Some(host) = scene.as_deref_mut() {
            load_step(loaded_mesh.as_deref_mut(), |owner| {
                host.devices_ready(
                    &mut owner.mesh,
                    component_id,
                    ComponentPrefix {
                        assets,
                        controls: component_controls,
                        timeline: &mut timeline,
                        devices: &mut devices,
                        providers: &mut node_provider_status,
                        stack: record_reader.stack,
                        body: &mut owner.body,
                    },
                )
                .map_err(|source| OwnerMeshError::Assembly {
                    component: component_id,
                    source,
                })
            });
        }
    }
    if !has_control_resource {
        return Err(Unavailable::NoControlResource);
    }
    if let MissionControlNodeProviderTableStatus::Available(rows) = &mut node_provider_status {
        attach_initial_mesh_states_by_global_ordinal(rows, &global_mesh_states);
        for (row, stages) in rows.iter_mut().zip(global_mesh_armor) {
            row.armored_mesh_stages = stages;
        }
    }
    let owner_profile = owner_profile.map(
        |(source, unit_component_index, native_component_id, original_words)| {
            let mut current_words = original_words;
            let load_projection = match &node_provider_status {
                MissionControlNodeProviderTableStatus::Available(rows) => {
                    project_control_load_profile(
                        &original_words,
                        &mut current_words,
                        rows,
                        &devices,
                        root_control_profile_model_known
                            .then_some(global_control_profile_sources.as_slice()),
                        &global_mesh_component_ids,
                        profile_cache27_bits.clone().map(|cache| cache.map(|words| words[0])),
                    )
                }
                MissionControlNodeProviderTableStatus::Unavailable(reason) => Err(
                    MissionControlOwnerProfileLoadProjectionUnavailableReason::ProviderTableUnavailable(
                        reason.clone(),
                    ),
                ),
            };
            let fca0_projection = match project_control_owner_profile_fca0(
                native_control_class,
                &original_words,
                &current_words,
                &load_projection,
                &devices,
                &node_provider_status,
            ) {
                Ok(projected_words) => {
                    current_words = projected_words;
                    Ok(())
                }
                Err(reason) => Err(reason),
            };
            MissionControlOwnerProfile {
                source,
                unit_component_index,
                native_component_id,
                original_words,
                current_words,
                scalars: ControlProfileScalars::default(),
                load_projection,
                fca0_projection,
            }
        },
    );
    Ok(ControlDeviceProjection {
        devices,
        timeline,
        owner_profile,
        projectile_resistance: projectile_resistance_from_cache27(profile_cache27_bits),
        node_provider_status,
    })
}

fn append_control_node_provider_rows(
    status: &mut MissionControlNodeProviderTableStatus,
    unit_component_index: usize,
    requested_source: Option<&ResourceKey>,
    node_data: Option<&PreparedControlNodeDataTable>,
    skip_first_row: bool,
) {
    let MissionControlNodeProviderTableStatus::Available(rows) = status else {
        return;
    };
    let Some(node_data) = node_data else {
        *status = MissionControlNodeProviderTableStatus::Unavailable(
            MissionControlNodeProviderTableUnavailableReason::MissingNodeData {
                unit_component_index,
                source: requested_source.cloned(),
            },
        );
        return;
    };
    if skip_first_row && node_data.rows.is_empty() {
        *status = MissionControlNodeProviderTableStatus::Unavailable(
            MissionControlNodeProviderTableUnavailableReason::MissingExToRootRow {
                unit_component_index,
            },
        );
        return;
    }
    let first_row = usize::from(skip_first_row);
    for (source_row_index, source_row) in node_data.rows.iter().enumerate().skip(first_row) {
        rows.push(MissionControlNodeProviderRow {
            source: node_data.source.clone(),
            unit_component_index,
            source_row_index,
            source_row: source_row.clone(),
            initial_amount_bits: source_row.max_volume.to_bits(),
            initial_type1_value_bits: 0x3f80_0000,
            current_amount_bits: source_row.max_volume.to_bits(),
            current_accumulated_delta_bits: 0,
            processed_amount_bits: source_row.max_volume.to_bits(),
            current_type1_value_bits: 0x3f80_0000,
            current_flags: None,
            current_stage: 0,
            initial_mesh_state: None,
            mesh_state: None,
            armored_mesh_stages: None,
        });
    }
}

fn control_flags_from_node38_header(header_flags: u16) -> u32 {
    let mut flags = 0;
    if header_flags & 0x0200 != 0 {
        flags |= 0x01;
    }
    if header_flags & 0x0100 != 0 {
        flags |= 0x02;
    }
    if header_flags & 0x0400 != 0 {
        flags |= 0x04;
    }
    if header_flags & 0x0001 != 0 && header_flags & 0x0080 == 0 {
        flags |= 0x08;
    }
    flags
}

fn native_mesh_parent_index(
    parent_or_link_raw: u16,
    parent_base: i32,
    mount_node: Option<u32>,
) -> Option<i32> {
    if parent_or_link_raw == 0 {
        i32::try_from(mount_node?).ok()
    } else {
        let relative_parent = if parent_or_link_raw == u16::MAX {
            -1
        } else {
            i32::from(parent_or_link_raw)
        };
        parent_base.checked_add(relative_parent)
    }
}

fn initial_control_mesh_state(
    model: &fparkan_assets::PreparedModel,
    source_node_index: usize,
    parent_base: i32,
    mount_node: Option<u32>,
    stack: &mut fparkan_x87::X87Stack,
    scratch: &mut fparkan_msh::node_property::NodePropertyScratch,
) -> Option<MissionControlNodeInitialMeshState> {
    let node_index = u32::try_from(source_node_index).ok()?;
    let node = node38_metadata(&model.validated, NodeId(node_index))?;
    let link = native_mesh_parent_index(node.parent_or_link_raw, parent_base, mount_node)?;
    let source = fparkan_msh::node_property::NodePropertySource {
        link_18: link as u32,
        ..control_profile::node_property_source(
            &model.validated,
            source_node_index,
            0,
            CONTROL_LOAD_FAC0_SCALE_BITS,
        )?
    };
    // Control.dll RVA 0xf940 reads each result before the next call rewrites it.
    let mut metadata = |selector| {
        control_profile::read_node_property(
            source,
            selector,
            fparkan_msh::node_property::NodePropertyAddress::Metadata,
            stack,
            scratch,
        )
    };
    let parent_index = metadata(0x0d)? as i32;
    let header_flags = metadata(0x0e)? as u16;
    let stage_prefix = (0..3_u8)
        .take_while(|state| {
            selected_slot(&model.validated, NodeId(node_index), Lod(*state), Group(0)).is_some()
        })
        .count();
    Some(MissionControlNodeInitialMeshState {
        parent_index,
        flags: control_flags_from_node38_header(header_flags),
        stage_count: u32::try_from(stage_prefix.max(1)).ok()?,
    })
}

fn attach_initial_mesh_states_by_global_ordinal(
    provider_rows: &mut [MissionControlNodeProviderRow],
    global_mesh_states: &[Option<MissionControlNodeInitialMeshState>],
) {
    for (ordinal, row) in provider_rows.iter_mut().enumerate() {
        row.initial_mesh_state = global_mesh_states.get(ordinal).copied().flatten();
        row.current_flags = row.initial_mesh_state.map(|state| state.flags);
        row.mesh_state = row.initial_mesh_state.map(|_| MissionControlNodeMeshState {
            type1_value_bits: row.initial_type1_value_bits,
            visible_stage: 0,
        });
    }
}

fn add_behavior_registered_object(
    distributor: &mut BehaviorDistributorState,
    mut object: BehaviorRegisteredObject,
) {
    let existing_index = distributor
        .registered_objects
        .iter()
        .position(|entry| entry.handle == object.handle);
    let count = distributor.registered_objects.len() + usize::from(existing_index.is_none());

    // Native Add/normalize ran with x87 control word 0x007f. Keep the list-order
    // arithmetic in f32 so each operation has the observed 24-bit precision.
    let share = 1.0_f32 / count as f32;
    let handle = object.handle;
    if let Some(index) = existing_index {
        distributor.registered_objects[index].share = share;
    } else {
        object.share = share;
        object.native_tail = [0; 5];
        distributor.registered_objects.push(object);
    }

    normalize_behavior_distributor(distributor, Some(handle));
}

fn normalize_behavior_distributor(
    distributor: &mut BehaviorDistributorState,
    fixed_handle: Option<ObjectHandle>,
) {
    let mut fixed_sum = 0.0_f32;
    let mut free_sum = 0.0_f32;
    let mut adjustable_count = 0_usize;

    for object in &distributor.registered_objects {
        if Some(object.handle) == fixed_handle || object.native_tail[0] != 0 {
            fixed_sum = fixed_sum + object.share;
        } else {
            free_sum = free_sum + object.share;
            adjustable_count += 1;
        }
    }

    if adjustable_count == 0 {
        return;
    }

    if free_sum <= 0.0 {
        let share = (1.0_f32 - fixed_sum) / adjustable_count as f32;
        for object in &mut distributor.registered_objects {
            if Some(object.handle) != fixed_handle && object.native_tail[0] == 0 {
                object.share = share;
            }
        }
    } else {
        let factor = (1.0_f32 - fixed_sum) / free_sum;
        for object in &mut distributor.registered_objects {
            if Some(object.handle) != fixed_handle && object.native_tail[0] == 0 {
                object.share = object.share * factor;
            }
        }
    }
}

fn normalize_engine_path(role: &'static str, value: &str) -> Result<NormalizedPath, EngineError> {
    normalize_relative(value.as_bytes(), PathPolicy::StrictLegacy).map_err(|source| {
        EngineError::Path {
            role,
            value: value.to_string(),
            source,
        }
    })
}

fn script_bundle_stem(base_path: &str) -> &str {
    let suffix_start = base_path.len().saturating_sub(4);
    if base_path
        .get(suffix_start..)
        .is_some_and(|suffix| suffix.eq_ignore_ascii_case(".scr"))
    {
        &base_path[..suffix_start]
    } else {
        base_path
    }
}

fn script_sibling_path(base_path: &str, extension: &str) -> String {
    format!("{}.{extension}", script_bundle_stem(base_path))
}

fn load_script_formula_table(
    vfs: &Arc<dyn Vfs>,
    base_path: &str,
) -> Result<Option<FormulaTable>, EngineError> {
    let path = normalize_engine_path("mission formula", &script_sibling_path(base_path, "fml"))?;
    match vfs.read(&path) {
        Ok(bytes) => Ok(Some(FormulaTable::parse(&bytes))),
        Err(VfsError::NotFound(_)) => Ok(None),
        Err(source) => Err(EngineError::Vfs {
            path: path.as_str().to_string(),
            source,
        }),
    }
}

fn load_mission_research_trf_tables(
    vfs: &Arc<dyn Vfs>,
    mission: &MissionDocument,
    ai_startup_states: &[MissionAiStartupState],
) -> Result<Vec<MissionResearchTrfTable>, EngineError> {
    let mut tables = Vec::with_capacity(ai_startup_states.len());
    for ai_state in ai_startup_states {
        let Some(clan) = mission.clans.get(ai_state.clan_index) else {
            return Err(EngineError::ScriptRuntime {
                clan_index: ai_state.clan_index,
                message: "AI startup state clan index is outside the decoded mission".to_string(),
            });
        };
        let second_resource = match &clan.body {
            ClanBody::Standard {
                second_resource, ..
            }
            | ClanBody::Spatial {
                second_resource, ..
            } => second_resource,
        };
        let raw_path = second_resource
            .path
            .raw
            .split(|byte| *byte == 0)
            .next()
            .unwrap_or_default();
        if raw_path.is_empty() {
            continue;
        }
        if !raw_path.is_ascii() {
            return Err(EngineError::ResearchTrfPath {
                clan_index: ai_state.clan_index,
                path: raw_path.to_vec(),
            });
        }
        let value = std::str::from_utf8(raw_path).expect("ASCII paths are valid UTF-8");
        let path = normalize_engine_path("mission research TRF", value)?;
        let bytes = read_vfs(vfs, &path)?;
        let document =
            ResearchTrfDocument::decode(bytes).map_err(|source| EngineError::ResearchTrf {
                clan_index: ai_state.clan_index,
                path: path.as_str().to_string(),
                source,
            })?;
        tables.push(MissionResearchTrfTable {
            clan_index: ai_state.clan_index,
            path: path.as_str().to_string(),
            document,
        });
    }
    Ok(tables)
}

fn load_mission_scripts(
    vfs: &Arc<dyn Vfs>,
    mission: &MissionDocument,
    asset_scope: MissionAssetScope,
    scene_game: &mut Option<Box<scene_game::SceneGame>>,
) -> Result<LoadedMissionScripts, EngineError> {
    let mut ai_startup_states = Vec::new();
    let active_rows = if asset_scope == MissionAssetScope::Full {
        let game = scene_game.get_or_insert_with(|| Box::new(scene_game::SceneGame::new()));
        game.system_mut()
            .players_mut()
            .populate(mission)
            .map_err(|error| EngineError::MissionSystemRowsCapacity { count: error.count })?;
        Some(game.system().players())
    } else {
        None
    };
    if let Some(system_rows) = active_rows {
        let mut allocated_slots = 0usize;
        for player in system_rows.rows() {
            let clan_index = player.clan_index;
            let raw_count = player.record_slot_count;
            let count =
                usize::try_from(raw_count).map_err(|_| EngineError::MissionAiRecordSlots {
                    clan_index,
                    raw_count,
                    allocated_slots,
                    message: "count does not fit this platform's address space".to_string(),
                })?;
            let requested_total = allocated_slots.checked_add(count);
            if requested_total.is_none_or(|total| total > MAX_MISSION_AI_RECORD_SLOTS) {
                return Err(EngineError::MissionAiRecordSlots {
                    clan_index,
                    raw_count,
                    allocated_slots,
                    message: format!(
                        "cumulative mission count exceeds the Rust allocation budget of {MAX_MISSION_AI_RECORD_SLOTS} u32 slots"
                    ),
                });
            }
            let mut record_slots = Vec::new();
            record_slots.try_reserve_exact(count).map_err(|source| {
                EngineError::MissionAiRecordSlots {
                    clan_index,
                    raw_count,
                    allocated_slots,
                    message: format!("could not reserve {count} u32 slots: {source}"),
                }
            })?;
            record_slots.resize(count, u32::MAX);
            allocated_slots = requested_total.expect("checked cumulative AI slot count");
            ai_startup_states.push(MissionAiStartupState {
                clan_index,
                record_slots,
            });
        }
    }
    // iron3d.dll +0x3931c passes System row +0x30 to the AI factory.
    // Full loading reads that owned C string; preview has no System rows.
    let script_bases = if let Some(system_rows) = active_rows {
        system_rows
            .rows()
            .iter()
            .filter(|player| !player.script_resource.is_empty())
            .map(|player| fparkan_assets::MissionScriptBundleBase {
                clan_index: player.clan_index,
                path_raw: player.script_resource.clone(),
            })
            .collect()
    } else {
        mission_script_bundle_bases(mission)
    };
    let mut bundles = Vec::with_capacity(script_bases.len());
    for script_base in script_bases {
        let base_path = String::from_utf8_lossy(&script_base.path_raw).into_owned();
        let script_path = if base_path.to_ascii_lowercase().ends_with(".scr") {
            base_path.clone()
        } else {
            format!("{base_path}.scr")
        };
        let normalized = normalize_engine_path("mission script", &script_path)?;
        let bytes = read_vfs(vfs, &normalized)?;
        let package = fparkan_script::decode(&bytes).map_err(|source| EngineError::Script {
            path: normalized.as_str().to_string(),
            message: source.to_string(),
        })?;
        // ai.dll RVA 0x1000 selects the varset for each script before its formulas.
        let varset = load_script_varset(vfs, &base_path)?;
        let formula_table = load_script_formula_table(vfs, &base_path)?;
        bundles.push(MissionScriptBundle {
            clan_index: script_base.clan_index,
            base_path,
            script_path: normalized.as_str().to_string(),
            package,
            varset,
            formula_table,
            init_execution: MissionScriptInitExecution::Missing,
            init_stubs: Vec::new(),
            behavior_warm_start: None,
            #[cfg(test)]
            trace_timer_rng: None,
        });
    }
    let (init_states, varset_states) = if asset_scope == MissionAssetScope::Full {
        (Vec::new(), Vec::new())
    } else {
        let init_states = resolve_init_states(
            &mission
                .clans
                .iter()
                .map(|clan| clan.anchor)
                .collect::<Vec<_>>(),
            &mut bundles,
            InitPolicy::Preview,
            |_, _| None,
            &mut Vec::new(),
        )?;
        let varset_states = materialize_script_varset_states(&bundles, &init_states)?;
        (init_states, varset_states)
    };
    Ok(LoadedMissionScripts {
        bundles,
        ai_startup_states,
        init_states,
        varset_states,
    })
}

fn start_mission_scripts(
    system_rows: &system_rows::SystemRows,
    scripts: &mut LoadedMissionScripts,
    queue_time_ms: u32,
    behavior_rng_state: &mut u32,
    init_policy: InitPolicy,
    clan_count: impl Fn(u32, u32) -> Option<u32>,
    init_orders: &mut Vec<clan_script_init::InitOrder>,
) -> Result<(), EngineError> {
    // The recovered slot refreshes one Behavior instance before dispatching
    // that same instance's Init event. The Rust loader waits until its new
    // world is registered before it starts this per-bundle sequence.
    // iron3d.dll +0x39301/+0x3932a reads System row +0x04/+0x08.
    let clan_anchors = system_rows
        .rows()
        .iter()
        .map(|player| player.anchor_bits.map(f32::from_bits))
        .collect::<Vec<_>>();
    let mut init_states = Vec::new();
    for bundle in &mut scripts.bundles {
        #[cfg(test)]
        let before = *behavior_rng_state;
        bundle.behavior_warm_start = Some(BehaviorWarmStartState::start(
            queue_time_ms,
            behavior_rng_state,
        ));
        #[cfg(test)]
        {
            bundle.trace_timer_rng = Some([before, *behavior_rng_state]);
        }

        init_states.extend(resolve_init_states(
            &clan_anchors,
            std::slice::from_mut(bundle),
            init_policy,
            &clan_count,
            init_orders,
        )?);
    }
    scripts.init_states = init_states;
    scripts.varset_states =
        materialize_script_varset_states(&scripts.bundles, &scripts.init_states)?;
    Ok(())
}

fn materialize_script_varset_states(
    bundles: &[MissionScriptBundle],
    init_states: &[MissionScriptInitState],
) -> Result<Vec<MissionScriptVarSetState>, EngineError> {
    bundles
        .iter()
        .map(|bundle| {
            let mut values: Vec<_> = bundle
                .varset
                .declarations
                .declarations
                .iter()
                .map(|declaration| declaration.default_value)
                .collect();
            for init in init_states
                .iter()
                .filter(|init| init.clan_index == bundle.clan_index)
            {
                for write in &init.writes {
                    let Some(value) = values.get_mut(write.index as usize) else {
                        return Err(EngineError::ScriptInit {
                            clan_index: bundle.clan_index,
                            message: format!(
                                "Init write index {} is outside the instantiated varset",
                                write.index
                            ),
                        });
                    };
                    *value = write.value;
                }
            }
            Ok(MissionScriptVarSetState {
                clan_index: bundle.clan_index,
                values,
            })
        })
        .collect()
}

fn resolve_init_states(
    clan_anchors: &[[f32; 2]],
    bundles: &mut [MissionScriptBundle],
    policy: InitPolicy,
    clan_count: impl Fn(u32, u32) -> Option<u32>,
    init_orders: &mut Vec<clan_script_init::InitOrder>,
) -> Result<Vec<MissionScriptInitState>, EngineError> {
    let mut states = Vec::new();
    for bundle in bundles {
        if !bundle
            .package
            .events
            .iter()
            .any(|event| event.name_raw.split(|byte| *byte == 0).next() == Some(&b"Init"[..]))
        {
            bundle.init_execution = MissionScriptInitExecution::Missing;
            continue;
        }
        let Some(anchor) = clan_anchors.get(bundle.clan_index) else {
            return Err(EngineError::ScriptInit {
                clan_index: bundle.clan_index,
                message: "script bundle clan index is outside the decoded mission".to_string(),
            });
        };
        let input = Handler19InitInput {
            first_x87_word: handler19_anchor_word(anchor[0], bundle.clan_index, "x")?,
            second_x87_word: handler19_anchor_word(anchor[1], bundle.clan_index, "y")?,
            third_word: u32::try_from(bundle.clan_index).map_err(|_| EngineError::ScriptInit {
                clan_index: bundle.clan_index,
                message: "clan index does not fit the recovered DWORD ClanID field".to_string(),
            })?,
        };
        let clan = bundle.clan_index;
        let varset = &bundle.varset;
        let prefix = varset
            .declarations
            .resolve_init_prefix_with_host(
                &bundle.package,
                input,
                bundle.formula_table.as_ref(),
                &clan_count,
                |index, instruction, values| {
                    if policy != InitPolicy::KeepPrefix {
                        return None;
                    }
                    if let Some(write) = script_time::deadline_write(instruction, values) {
                        return Some(Some(write));
                    }
                    if let Some(limit) = clan_script_init::base_radius(instruction, values) {
                        init_orders.push(clan_script_init::InitOrder::BaseRadius { clan, limit });
                        return Some(None);
                    }
                    if clan_script_init::research_catalog(instruction) {
                        init_orders.push(clan_script_init::InitOrder::ResearchCatalog {
                            clan,
                            instruction_index: index,
                        });
                        return Some(None);
                    }
                    if let Some(order) =
                        clan_script_init::unit_order(&varset.declarations, instruction, values)
                    {
                        init_orders.push(order);
                        return Some(None);
                    }
                    if let Some((id, reserved)) = clan_script_init::reservation(instruction, values)
                    {
                        init_orders.push(clan_script_init::InitOrder::Reserve {
                            clan,
                            id,
                            reserved,
                        });
                        return Some(None);
                    }
                    if let Some(handler) =
                        clan_script_init::stubbed_handler(instruction, values, &varset.declarations)
                    {
                        bundle.init_stubs.push((index, handler));
                        return Some(None);
                    }
                    None
                },
            )
            .map_err(|source| EngineError::ScriptInit {
                clan_index: bundle.clan_index,
                message: source.to_string(),
            })?;
        let Some(prefix) = prefix else {
            bundle.init_execution = MissionScriptInitExecution::Missing;
            continue;
        };
        let event_index = prefix.event_index;
        if let Some((instruction_index, error)) = prefix.stopped_at {
            if policy == InitPolicy::Strict {
                return Err(EngineError::ScriptInitUnsupported {
                    clan_index: bundle.clan_index,
                    path: bundle.script_path.clone(),
                    event_index,
                    instruction_index,
                    source: error,
                });
            }
            bundle.init_execution = MissionScriptInitExecution::Unsupported {
                event_index,
                instruction_index,
                error,
            };
            if policy == InitPolicy::Preview {
                continue;
            }
        } else {
            bundle.init_execution = MissionScriptInitExecution::Executed { event_index };
        }
        if !prefix.writes.is_empty() {
            states.push(MissionScriptInitState {
                clan_index: bundle.clan_index,
                event_index,
                event_word: prefix.event_word,
                writes: prefix.writes,
            });
        }
    }
    Ok(states)
}

fn handler19_anchor_word(
    value: f32,
    clan_index: usize,
    axis: &'static str,
) -> Result<u32, EngineError> {
    const SIGNED_QWORD_LIMIT: f32 = 9_223_372_036_854_775_808.0;

    let rounded = value.round_ties_even();
    if !value.is_finite() || rounded < -SIGNED_QWORD_LIMIT || rounded >= SIGNED_QWORD_LIMIT {
        return Err(EngineError::ScriptInit {
            clan_index,
            message: format!(
                "ClanBase{axis}={value:?} is outside the modeled x87 FISTP qword range"
            ),
        });
    }

    // Iron3D FISTP qword keeps its low DWORD; AI FUN_10005c70 then round-trips
    // that unsigned word through f32 before Handler(19)'s truncating __ftol.
    let creation_word = (rounded as i64) as u32;
    let ai_field = creation_word as f32;
    let handler_qword = ai_field.trunc() as i64;
    Ok(handler_qword as u32)
}

fn load_script_varset(
    vfs: &Arc<dyn Vfs>,
    base_path: &str,
) -> Result<MissionScriptVarSet, EngineError> {
    let primary_path = normalize_engine_path(
        "mission script varset",
        &script_sibling_path(base_path, "var"),
    )?;
    let (path, bytes, used_fallback) = match vfs.read(&primary_path) {
        Ok(bytes) => (primary_path, bytes, false),
        Err(VfsError::NotFound(_)) => {
            let fallback_path =
                normalize_engine_path("fallback script varset", FALLBACK_SCRIPT_VARSET_PATH)?;
            let bytes = read_vfs(vfs, &fallback_path)?;
            (fallback_path, bytes, true)
        }
        Err(source) => {
            return Err(EngineError::Vfs {
                path: primary_path.as_str().to_string(),
                source,
            });
        }
    };
    let declarations =
        fparkan_script::parse_varset(&bytes).map_err(|source| EngineError::VarSet {
            path: path.as_str().to_string(),
            message: source.to_string(),
        })?;
    Ok(MissionScriptVarSet {
        path: path.as_str().to_string(),
        used_fallback,
        declarations,
    })
}

fn read_vfs(vfs: &Arc<dyn Vfs>, path: &NormalizedPath) -> Result<Arc<[u8]>, EngineError> {
    vfs.read(path).map_err(|source| EngineError::Vfs {
        path: path.as_str().to_string(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use fparkan_assets::PreparedControlPointList;
    use fparkan_vfs::{DirectoryVfs, MemoryVfs, OverlayVfs, VfsEntry, VfsMetadata};
    use std::path::{Path, PathBuf};
    #[test]
    fn factory2_selector6_reads_fresh_constructor_zero() {
        let device = synthetic_effective_control_device(2, 2, 0, None, None);
        assert!(device.descriptor.fixed_words[27..43]
            .iter()
            .all(|word| *word == 0));
        let table =
            synthetic_control_device_table(MissionControlDeviceTableStatus::Available(vec![
                device,
            ]));

        assert_eq!(
            query_control_device_table_selector(&table, 0, 6),
            Ok(Some(0.0))
        );
    }

    #[test]
    fn factory2_selector6_returns_the_stored_float_word() {
        let mut device = synthetic_effective_control_device(2, 2, 0, None, None);
        device.device174_bits = Some(6.25_f32.to_bits());
        let table =
            synthetic_control_device_table(MissionControlDeviceTableStatus::Available(vec![
                device,
            ]));

        assert_eq!(
            query_control_device_table_selector(&table, 0, 6),
            Ok(Some(6.25))
        );
    }

    #[test]
    fn factory2_selector6_preserves_stored_negative_zero() {
        let mut device = synthetic_effective_control_device(2, 2, 0, None, None);
        device.device174_bits = Some((-0.0_f32).to_bits());
        let table =
            synthetic_control_device_table(MissionControlDeviceTableStatus::Available(vec![
                device,
            ]));

        assert_eq!(
            query_control_device_table_selector(&table, 0, 6)
                .expect("negative zero is a valid native float")
                .expect("tag 2 has a selector-6 value")
                .to_bits(),
            (-0.0_f32).to_bits()
        );
    }

    #[test]
    fn factory2_selector6_reports_missing_wrong_factory_nonfinite_and_subnormal_values() {
        let table_for = |device| {
            synthetic_control_device_table(MissionControlDeviceTableStatus::Available(vec![device]))
        };

        let mut missing = synthetic_effective_control_device(2, 2, 0, None, None);
        missing.device174_bits = None;
        assert_eq!(
            query_control_device_table_selector(&table_for(missing), 0, 6),
            Err(ControlResourceAccessError::UnsupportedField {
                factory_tag: 2,
                field: "+0x174",
            })
        );

        let mut wrong_factory = synthetic_effective_control_device(5, 2, 0, None, None);
        wrong_factory.device174_bits = Some(1.0_f32.to_bits());
        assert_eq!(
            query_control_device_table_selector(&table_for(wrong_factory), 0, 6),
            Err(ControlResourceAccessError::UnsupportedFactoryTag { factory_tag: 5 })
        );

        let mut nonfinite = synthetic_effective_control_device(2, 2, 0, None, None);
        nonfinite.device174_bits = Some(f32::INFINITY.to_bits());
        assert_eq!(
            query_control_device_table_selector(&table_for(nonfinite), 0, 6),
            Err(ControlResourceAccessError::NonFiniteValue {
                factory_tag: 2,
                field: "+0x174",
            })
        );

        let mut subnormal = synthetic_effective_control_device(2, 2, 0, None, None);
        subnormal.device174_bits = Some(1);
        assert_eq!(
            query_control_device_table_selector(&table_for(subnormal), 0, 6),
            Err(ControlResourceAccessError::SubnormalValue {
                factory_tag: 2,
                field: "+0x174",
            })
        );
    }

    #[test]
    fn factory2_selector6_returns_no_result_for_a_non_two_current_tag() {
        let mut device = synthetic_effective_control_device(5, 5, 0, None, None);
        device.device174_bits = None;
        let table =
            synthetic_control_device_table(MissionControlDeviceTableStatus::Available(vec![
                device,
            ]));

        assert_eq!(query_control_device_table_selector(&table, 0, 6), Ok(None));
    }

    #[test]
    fn factory2_pair_updates_keep_append_and_into_order_and_native_miss_bits() {
        let mut root_record = synthetic_control_record(2, 0, 0, None);
        set_factory2_pair(&mut root_record, b"objects.rlb", b"root");
        let mut same_record = synthetic_control_record(2, 0, 0, None);
        set_factory2_pair(&mut same_record, b"OBJECTS.RLB", b"ROOT");
        let mut changed_record = synthetic_control_record(2, 0, 0, None);
        set_factory2_pair(&mut changed_record, b"objects.rlb", b"second");
        let mut empty_record = synthetic_control_record(2, 0, 0, None);
        set_factory2_pair(&mut empty_record, b"objects.rlb", b"");
        let controls = [root_record, same_record, changed_record, empty_record]
            .into_iter()
            .enumerate()
            .map(|(index, record)| {
                Some(synthetic_component_control(
                    index,
                    vec![record],
                    PreparedControlEffectSection::Parsed(Vec::new()),
                ))
            })
            .collect();
        let (draft, assets, prototypes) = synthetic_control_fixture(
            &[
                None,
                Some(PROTOTYPE_TYPE_INTO),
                Some(PROTOTYPE_TYPE_INTO),
                Some(PROTOTYPE_TYPE_INTO),
            ],
            &[1, 1, 1, 1],
            &[3, 0, 0, 0],
            &[0, 0, 0, 0],
            &[1, 0, 0, 0],
            controls,
        );
        let mut resolved = Vec::new();
        let mut resolver = |pair: &Factory2StringPair| {
            resolved.push((pair.archive.clone(), pair.name.clone()));
            match pair.name.as_str() {
                "root" => Factory2PairOutcome::Value {
                    device174_bits: Some(6.25_f32.to_bits()),
                    weapon_profile_fc: 4,
                    weapon_motion_94_98: [0; 2],
                },
                "second" => Factory2PairOutcome::Value {
                    device174_bits: Some(9.5_f32.to_bits()),
                    weapon_profile_fc: 0x10,
                    weapon_motion_94_98: [0; 2],
                },
                _ => Factory2PairOutcome::Unrepresentable,
            }
        };

        let projection = build_control_device_projection_with_class(
            0,
            &draft,
            &assets,
            Some(&(0..prototypes.len())),
            &prototypes,
            None,
            &mut resolver,
        )
        .expect("factory-2 append plus three INTO updates");

        assert_eq!(
            resolved,
            [
                ("objects.rlb".to_string(), "root".to_string()),
                ("objects.rlb".to_string(), "second".to_string())
            ],
            "same pair skips recalculation and an empty name is a native miss"
        );
        assert_eq!(projection.devices.len(), 1);
        assert_eq!(projection.devices[0].factory_tag, 2);
        assert_eq!(
            projection.devices[0].device174_bits,
            Some(9.5_f32.to_bits())
        );
        assert_eq!(projection.devices[0].weapon_profile_fc, Some(0x10));
        assert_eq!(
            projection.devices[0]
                .descriptor_provenance
                .unit_component_index,
            3,
            "INTO retains the last raw descriptor even when selector state is preserved"
        );
    }

    #[test]
    fn factory2_pair_parser_validates_nul_and_ascii_before_it() {
        let mut record = synthetic_control_record(2, 0, 0, None);
        set_factory2_pair(&mut record, b"objects.rlb", b"name");
        assert_eq!(
            factory2_pair_from_record(&record).map(|pair| (pair.archive, pair.name)),
            Some(("objects.rlb".to_string(), "name".to_string()))
        );

        record.fixed_words[27..35].fill(u32::from_le_bytes(*b"ABCD"));
        assert!(factory2_pair_from_record(&record).is_none(), "missing NUL");

        record.fixed_words[27] = u32::from_le_bytes([0xff, 0, 0, 0]);
        assert!(
            factory2_pair_from_record(&record).is_none(),
            "non-ASCII byte"
        );

        record.fixed_words[27] = u32::from_le_bytes([b'a', 0, b'b', 0]);
        let first = factory2_pair_from_record(&record).expect("NUL ends the archive string");
        assert_eq!(first.archive, "a");
        let mut different_padding = record.clone();
        different_padding.fixed_words[27] = u32::from_le_bytes([b'A', 0, b'c', 0]);
        let second = factory2_pair_from_record(&different_padding)
            .expect("native C-string comparison ignores bytes after NUL");
        assert!(first.matches_ascii_case(&second));
    }

    #[test]
    fn factory2_unrepresentable_pair_clears_only_the_available_projection() {
        let mut device = synthetic_effective_control_device(2, 2, 0, None, None);
        device.device174_bits = Some(6.25_f32.to_bits());
        device.weapon_profile_fc = Some(0x1234_5678);
        let mut replacement = synthetic_control_record(2, 0, 0, None);
        set_factory2_pair(&mut device.descriptor, b"objects.rlb", b"known");
        set_factory2_pair(&mut replacement, b"objects.rlb", b"unknown");
        let previous_pair = factory2_pair_from_record(&device.descriptor);
        let mut resolver = |_: &Factory2StringPair| Factory2PairOutcome::Unrepresentable;
        apply_factory2_pair_update(&mut device, previous_pair, &replacement, &mut resolver);

        assert_eq!(device.device174_bits, None);
        assert_eq!(device.weapon_profile_fc, None);
        assert_eq!(
            control_device_float(&device, device.device174_bits, "+0x174"),
            Err(ControlResourceAccessError::UnsupportedField {
                factory_tag: 2,
                field: "+0x174",
            })
        );
    }

    #[test]
    fn weapon_profile_pair_misses_preserve_state_and_factory_30_keeps_its_own_fields() {
        for factory in [2, 30] {
            let mut device = synthetic_effective_control_device(factory, factory, 0, None, None);
            device.weapon_profile_fc = Some(4);
            device.device174_bits = Some(0x1234_5678);
            let initial_mode = device.device_mode_fields;
            let mut known = synthetic_control_record(factory, 0, 0, None);
            set_factory2_pair(&mut known, b"objects.rlb", b"known");
            for name in [b"KNOWN".as_slice(), b"", b"missing"] {
                let mut replacement = known.clone();
                set_factory2_pair(&mut replacement, b"OBJECTS.RLB", name);
                let mut calls = 0;
                let mut resolver = |_: &Factory2StringPair| {
                    calls += 1;
                    Factory2PairOutcome::NativeMiss
                };
                apply_factory2_pair_update(
                    &mut device,
                    factory2_pair_from_record(&known),
                    &replacement,
                    &mut resolver,
                );
                assert_eq!(calls, usize::from(name == b"missing"));
                assert_eq!(device.weapon_profile_fc, Some(4));
                assert_eq!(device.device174_bits, Some(0x1234_5678));
                if factory == 30 {
                    assert_eq!(device.device_mode_fields, initial_mode);
                }
            }

            let mut replacement = known.clone();
            set_factory2_pair(&mut replacement, b"objects.rlb", b"changed");
            let mut resolver = |_: &Factory2StringPair| Factory2PairOutcome::Value {
                device174_bits: None,
                weapon_profile_fc: 0x10,
                weapon_motion_94_98: [0; 2],
            };
            apply_factory2_pair_update(
                &mut device,
                factory2_pair_from_record(&known),
                &replacement,
                &mut resolver,
            );
            assert_eq!(device.weapon_profile_fc, Some(0x10));
            assert_eq!(
                device.device174_bits,
                if factory == 2 {
                    None
                } else {
                    Some(0x1234_5678)
                }
            );
            if factory == 30 {
                assert_eq!(device.device_mode_fields, initial_mode);
            }
        }
    }

    #[test]
    fn factory2_pair_cache_key_folds_ascii_case() {
        let upper = Factory2StringPair {
            archive: "OBJECTS.RLB".to_string(),
            name: "FOREIGN".to_string(),
        };
        let lower = Factory2StringPair {
            archive: "objects.rlb".to_string(),
            name: "foreign".to_string(),
        };

        assert_eq!(upper.cache_key(), lower.cache_key());
    }

    fn factory2_test_nres(entries: &[(&[u8], u32, u32, &[u8])]) -> Vec<u8> {
        let mut bytes = vec![0; 16];
        let mut offsets = Vec::with_capacity(entries.len());
        for (_, _, _, payload) in entries {
            offsets.push(u32::try_from(bytes.len()).expect("payload offset fits u32"));
            bytes.extend_from_slice(payload);
            bytes.resize(bytes.len() + (8 - bytes.len() % 8) % 8, 0);
        }
        let mut sorted_indices = (0..entries.len()).collect::<Vec<_>>();
        sorted_indices.sort_by(|left, right| entries[*left].0.cmp(entries[*right].0));
        let mut order = vec![0_u32; entries.len()];
        for (rank, index) in sorted_indices.into_iter().enumerate() {
            order[index] = u32::try_from(rank).expect("entry rank fits u32");
        }
        for (index, (name, type_id, attr3, payload)) in entries.iter().enumerate() {
            assert!(name.len() < 36, "NRes fixture name needs a bounded NUL");
            for word in [
                *type_id,
                0,
                0,
                u32::try_from(payload.len()).expect("payload length fits u32"),
                *attr3,
            ] {
                bytes.extend_from_slice(&word.to_le_bytes());
            }
            let mut name_raw = [0; 36];
            name_raw[..name.len()].copy_from_slice(name);
            bytes.extend_from_slice(&name_raw);
            bytes.extend_from_slice(&offsets[index].to_le_bytes());
            bytes.extend_from_slice(&order[index].to_le_bytes());
        }
        bytes[0..4].copy_from_slice(b"NRes");
        bytes[4..8].copy_from_slice(&0x100_u32.to_le_bytes());
        bytes[8..12].copy_from_slice(
            &u32::try_from(entries.len())
                .expect("entry count fits u32")
                .to_le_bytes(),
        );
        let total_size = u32::try_from(bytes.len()).expect("archive size fits u32");
        bytes[12..16].copy_from_slice(&total_size.to_le_bytes());
        bytes
    }

    fn factory2_test_object_refs(items: &[(&[u8], &[u8])]) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(items.len() * 64);
        for (archive, name) in items {
            assert!(archive.len() < 32 && name.len() < 32);
            let mut record = [0; 64];
            record[..archive.len()].copy_from_slice(archive);
            record[32..32 + name.len()].copy_from_slice(name);
            bytes.extend_from_slice(&record);
        }
        bytes
    }

    fn factory2_test_control_payload(
        pair: Option<(&[u8], &[u8])>,
        effect_opcode: Option<u32>,
    ) -> Vec<u8> {
        let mut payload = vec![0; 5 * 4 + 108];
        if let Some((archive, name)) = pair {
            payload[12..16].copy_from_slice(&1_u32.to_le_bytes());
            let record_start = payload.len();
            payload.resize(record_start + 0xb0 + 8, 0);
            payload[record_start..record_start + 4].copy_from_slice(&2_u32.to_le_bytes());
            let archive_start = record_start + 27 * 4;
            payload[archive_start..archive_start + archive.len()].copy_from_slice(archive);
            let name_start = record_start + 35 * 4;
            payload[name_start..name_start + name.len()].copy_from_slice(name);
        }
        if let Some(opcode) = effect_opcode {
            payload[16..20].copy_from_slice(&1_u32.to_le_bytes());
            let group_start = payload.len();
            payload.resize(group_start + 0x54 + 4 + 0x64, 0);
            payload[group_start + 0x54..group_start + 0x58].copy_from_slice(&1_u32.to_le_bytes());
            payload[group_start + 0x58 + 0x0c..group_start + 0x58 + 0x10]
                .copy_from_slice(&opcode.to_le_bytes());
        }
        payload
    }

    fn factory2_test_mesh_payload() -> Vec<u8> {
        let res2 = vec![0; 0x8c];
        factory2_test_nres(&[
            (b"Res1", 1, 38, &[]),
            (b"Res13", 13, 0, &[]),
            (b"Res2", 2, 0, &res2),
            (b"Res3", 3, 0, &[]),
            (b"Res6", 6, 0, &[]),
        ])
    }

    fn factory2_test_mat0() -> Vec<u8> {
        let mut bytes = vec![0; 4 + 34];
        bytes[0..2].copy_from_slice(&1_u16.to_le_bytes());
        bytes[22..27].copy_from_slice(b"TEX_A");
        bytes
    }

    fn factory2_test_texm() -> Vec<u8> {
        let mut bytes = Vec::new();
        for word in [0x6d78_6554_u32, 1, 1, 1, 0, 0, 0, 565] {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        bytes.extend_from_slice(&0xffff_u16.to_le_bytes());
        bytes
    }

    fn factory2_test_resolver_archives(
        foreign_control: &[u8],
        ndp_maxima: &[f32],
    ) -> Vec<(&'static str, Vec<u8>)> {
        let host_refs = factory2_test_object_refs(&[
            (b"static.rlb", b"model.msh"),
            (b"controls.rlb", b"host.ctl"),
        ]);
        let foreign_refs = factory2_test_object_refs(&[
            (b"static.rlb", b"model.msh"),
            (b"controls.rlb", b"foreign.ctl"),
            (b"providers.rlb", b"foreign.ndp"),
        ]);
        let objects = factory2_test_nres(&[
            (b"foreign", CONTROL_CLASS_SOURCE_BULL, 0, &foreign_refs),
            (b"host", CONTROL_CLASS_SOURCE_BULL, 0, &host_refs),
        ]);
        let mesh = factory2_test_mesh_payload();
        let static_archive = factory2_test_nres(&[
            (b"model.msh", 0, 0, &mesh),
            (b"model.wea", 0x5241_4557, 0, b"1\n0 MAT_A\n"),
        ]);
        let host_control = factory2_test_control_payload(Some((b"objects.rlb", b"foreign")), None);
        let control_archive = factory2_test_nres(&[
            (b"foreign.ctl", 0, 0, foreign_control),
            (b"host.ctl", 0, 0, &host_control),
        ]);
        let mut node_data = vec![0; 4 + ndp_maxima.len() * 76];
        node_data[..4].copy_from_slice(
            &u32::try_from(ndp_maxima.len())
                .expect("NDP count fits u32")
                .to_le_bytes(),
        );
        for (index, maximum) in ndp_maxima.iter().enumerate() {
            let start = 4 + index * 76;
            node_data[start + 4..start + 8].copy_from_slice(&maximum.to_bits().to_le_bytes());
        }
        let node_data_archive = factory2_test_nres(&[(b"foreign.ndp", 0, 0, &node_data)]);
        let mat0 = factory2_test_mat0();
        let material_archive = factory2_test_nres(&[(b"MAT_A", 0x3054_414D, 0, &mat0)]);
        let texm = factory2_test_texm();
        let texture_archive = factory2_test_nres(&[(b"TEX_A", 0, 0, &texm)]);
        vec![
            ("objects.rlb", objects),
            ("static.rlb", static_archive),
            ("controls.rlb", control_archive),
            ("providers.rlb", node_data_archive),
            ("material.lib", material_archive),
            ("textures.lib", texture_archive),
        ]
    }

    fn factory2_test_resolver_vfs(foreign_control: &[u8]) -> Arc<dyn Vfs> {
        factory2_test_resolver_vfs_with_maxima(foreign_control, &[])
    }

    fn factory2_test_resolver_vfs_with_maxima(
        foreign_control: &[u8],
        ndp_maxima: &[f32],
    ) -> Arc<dyn Vfs> {
        let mut files = MemoryVfs::default();
        for (path, bytes) in factory2_test_resolver_archives(foreign_control, ndp_maxima) {
            files.insert(
                normalize_engine_path("factory-2 resolver fixture", path).expect("archive path"),
                Arc::from(bytes.into_boxed_slice()),
            );
        }
        Arc::new(files)
    }

    fn factory2_test_fxid_payload(opcodes: &[u32]) -> Vec<u8> {
        let command_size = |opcode| match opcode {
            1 => 224,
            2 => 148,
            3 => 200,
            4 => 204,
            5 => 112,
            6 => 4,
            7 | 9 | 10 => 208,
            8 => 248,
            _ => panic!("fixture opcode {opcode} is not framed"),
        };
        let mut payload = vec![0; 60];
        payload[..4].copy_from_slice(
            &u32::try_from(opcodes.len())
                .expect("FX command count fits u32")
                .to_le_bytes(),
        );
        for opcode in opcodes {
            let start = payload.len();
            payload.resize(start + command_size(*opcode), 0);
            payload[start..start + 4].copy_from_slice(&opcode.to_le_bytes());
        }
        payload
    }

    fn factory2_test_fxid_manager(
        entries: &[(&[u8], u32, &[u8])],
    ) -> AssetManager<CachedResourceRepository> {
        let archive_entries = entries
            .iter()
            .map(|(name, type_id, payload)| (*name, *type_id, 0, *payload))
            .collect::<Vec<_>>();
        let archive = factory2_test_nres(&archive_entries);
        let mut files = MemoryVfs::default();
        files.insert(
            normalize_engine_path("factory-2 FX fixture", "effects.rlb").expect("FX archive path"),
            Arc::from(archive.into_boxed_slice()),
        );
        let vfs: Arc<dyn Vfs> = Arc::new(files);
        AssetManager::new(CachedResourceRepository::new(vfs))
    }

    fn factory2_test_effect_resource_pair(
        archive: &[u8],
        name: &[u8],
    ) -> PreparedControlResourcePair {
        fn fixed_string(raw: &[u8]) -> [u8; 32] {
            assert!(raw.len() <= 32);
            let mut bytes = [0; 32];
            bytes[..raw.len()].copy_from_slice(raw);
            bytes
        }

        PreparedControlResourcePair {
            archive: fixed_string(archive),
            name: fixed_string(name),
        }
    }

    fn factory2_test_effect_row(
        table_index: usize,
        row_index: usize,
        archive: &[u8],
        name: &[u8],
        point_offsets: [u32; 3],
    ) -> PreparedControlEffectRow {
        PreparedControlEffectRow {
            table_index,
            row_index,
            opcode: 4,
            raw_condition: [0; 3],
            point_offsets,
            selector: 0,
            resource: factory2_test_effect_resource_pair(archive, name),
        }
    }

    fn factory2_test_control_effects(
        rows: Vec<PreparedControlEffectRow>,
        initial_effect_group: Option<usize>,
        point_count: Option<usize>,
    ) -> PreparedComponentControl {
        PreparedComponentControl {
            source: synthetic_resource_key(940),
            native_profile_words: [0; 27],
            drive: Default::default(),
            support: Default::default(),
            model_node_count: 3,
            bindings: Vec::new(),
            timeline_rows: Vec::new(),
            typed_records: Vec::new(),
            node_data: None,
            effect_section: PreparedControlEffectSection::Parsed(rows),
            initial_effect_group,
            alarm_effect_rows: Vec::new(),
            node_effect_links: Vec::new(),
            effect_modes: Vec::new(),
            initial_fx_rows: Vec::new(),
            point_list: point_count.map(|count| PreparedControlPointList {
                source: synthetic_resource_key(941),
                points: (0..count)
                    .map(|_| fparkan_assets::PreparedControlPoint {
                        raw_flags: 0,
                        raw_signed_field_04: 0,
                        raw_signed_field_08: 0,
                        position: [0.0; 3],
                        direction: [0.0; 3],
                        name: [0; 32],
                    })
                    .collect(),
            }),
        }
    }

    fn factory2_test_full_load_vfs(foreign_control: &[u8]) -> Arc<dyn Vfs> {
        factory2_test_full_load_vfs_with_maxima(foreign_control, &[])
    }

    fn factory2_test_full_load_vfs_with_maxima(
        foreign_control: &[u8],
        ndp_maxima: &[f32],
    ) -> Arc<dyn Vfs> {
        fn push_u32(bytes: &mut Vec<u8>, value: u32) {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        fn push_lp(bytes: &mut Vec<u8>, value: &[u8]) {
            push_u32(bytes, u32::try_from(value.len()).expect("length fits u32"));
            bytes.extend_from_slice(value);
        }
        fn push_f32(bytes: &mut Vec<u8>, value: f32) {
            bytes.extend_from_slice(&value.to_le_bytes());
        }

        let mut mission = Vec::new();
        push_u32(&mut mission, 1);
        push_u32(&mut mission, 0);
        push_u32(&mut mission, 6);
        push_u32(&mut mission, 1);
        push_lp(&mut mission, b"Synthetic clan");
        push_u32(&mut mission, u32::MAX);
        push_f32(&mut mission, 0.0);
        push_f32(&mut mission, 0.0);
        push_u32(&mut mission, 1);
        push_lp(&mut mission, b"MISSIONS/SCRIPTS/shared");
        push_u32(&mut mission, 0);
        push_lp(&mut mission, b"");
        push_u32(&mut mission, 0);
        push_u32(&mut mission, 0);
        push_u32(&mut mission, 10);
        push_u32(&mut mission, 1);
        push_u32(&mut mission, 1);
        push_u32(&mut mission, 0x8000_0002);
        push_lp(&mut mission, b"UNITS/FACTORY2/host.dat");
        push_u32(&mut mission, 0);
        push_u32(&mut mission, 0);
        for value in [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0] {
            push_f32(&mut mission, value);
        }
        push_lp(&mut mission, b"host");
        push_u32(&mut mission, 0);
        push_u32(&mut mission, 0);
        push_u32(&mut mission, 0);
        push_u32(&mut mission, 1);
        push_u32(&mut mission, 0);
        push_lp(&mut mission, b"DATA\\MAPS\\SYNTHETIC\\land");
        push_u32(&mut mission, 0);
        push_lp(&mut mission, b"");
        push_u32(&mut mission, 1);
        push_u32(&mut mission, 0);

        let mut unit_dat = vec![0; 8 + 112];
        unit_dat[4..8].copy_from_slice(&0_u32.to_le_bytes());
        unit_dat[8..19].copy_from_slice(b"objects.rlb");
        unit_dat[40..44].copy_from_slice(b"host");
        unit_dat[76..80].copy_from_slice(&0_i32.to_le_bytes());

        let mut files = MemoryVfs::default();
        for (path, bytes) in [
            ("MISSIONS/TEST/data.tma", mission),
            ("UNITS/FACTORY2/host.dat", unit_dat),
            ("DATA/MAPS/SYNTHETIC/Land.msh", empty_land_mesh()),
            ("DATA/MAPS/SYNTHETIC/Land.map", minimal_land_map()),
            (
                "MISSIONS/SCRIPTS/shared.scr",
                encode_script_package(&ScriptPackage {
                    opcode_handler_count: 73,
                    events: Vec::new(),
                    trailing_bytes: Vec::new(),
                    raw: Arc::from(&b""[..]),
                }),
            ),
            (
                "MISSIONS/SCRIPTS/shared.var",
                b"VAR(DWORD, value, 0)\n".to_vec(),
            ),
        ] {
            files.insert(
                normalize_engine_path("factory-2 full-load fixture", path).expect("test path"),
                Arc::from(bytes.into_boxed_slice()),
            );
        }
        for (path, bytes) in factory2_test_resolver_archives(foreign_control, ndp_maxima) {
            files.insert(
                normalize_engine_path("factory-2 full-load archive", path).expect("archive path"),
                Arc::from(bytes.into_boxed_slice()),
            );
        }
        files.insert(
            normalize_engine_path("factory-2 full-load BuildDat", "BuildDat.lst")
                .expect("BuildDat path"),
            Arc::from(&b""[..]),
        );
        Arc::new(files)
    }

    #[test]
    fn factory2_resolver_accepts_empty_effects_bull_and_ordered_ndp_rows() {
        let control = factory2_test_control_payload(None, None);
        let vfs =
            factory2_test_resolver_vfs_with_maxima(&control, &[16_777_216.0, 1.0, -16_777_216.0]);
        let manager = AssetManager::new(CachedResourceRepository::new(vfs.clone()));
        let pair = Factory2StringPair {
            archive: "OBJECTS.RLB".to_string(),
            name: "FOREIGN".to_string(),
        };
        assert_eq!(
            resolve_factory2_pair_from_assets(&manager, vfs.as_ref(), &pair)
                .expect("valid foreign BULL projection"),
            Factory2PairOutcome::Value {
                device174_bits: Some(0.0_f32.to_bits()),
                weapon_profile_fc: 0,
                weapon_motion_94_98: [0; 2],
            }
        );
    }

    #[test]
    fn factory2_resolver_keeps_root_profile_independent_of_capacity() {
        let mut control = factory2_test_control_payload(None, None);
        // CTLD fixed owner profile starts after the five-DWORD header.
        control[20 + 24 * 4..20 + 25 * 4].copy_from_slice(&0x10_u32.to_le_bytes());
        let pair = Factory2StringPair {
            archive: "objects.rlb".to_string(),
            name: "foreign".to_string(),
        };
        for (maxima, capacity) in [
            (vec![6.25, 3.25], Some(9.5_f32.to_bits())),
            (vec![f32::from_bits(1)], None),
        ] {
            let vfs = factory2_test_resolver_vfs_with_maxima(&control, &maxima);
            let manager = AssetManager::new(CachedResourceRepository::new(vfs.clone()));
            assert_eq!(
                resolve_factory2_pair_from_assets(&manager, vfs.as_ref(), &pair).unwrap(),
                Factory2PairOutcome::Value {
                    device174_bits: capacity,
                    weapon_profile_fc: 0x10,
                    weapon_motion_94_98: [0; 2],
                }
            );
        }
    }

    #[test]
    fn factory2_fx_guard_accepts_supported_commands_only_from_selected_group() {
        let fxid = factory2_test_fxid_payload(&[2, 3, 4, 5, 7, 8, 9]);
        let manager = factory2_test_fxid_manager(&[(b"selected", FXID_KIND, &fxid)]);
        let mut selected = factory2_test_effect_row(0, 0, b"effects.rlb", b"selected", [0, 1, 2]);
        selected.resource.archive[12] = 0xff;
        selected.resource.name[9] = 0xfe;
        let unselected = factory2_test_effect_row(1, 0, b"missing.rlb", b"missing", [0, 1, 2]);
        let control = factory2_test_control_effects(vec![selected, unselected], Some(0), Some(3));

        assert!(
            factory2_selected_fx_resources_are_representable(&manager, &control, &[4])
                .expect("valid selected FX resource")
        );
    }

    #[test]
    fn factory2_fx_guard_rejects_unknown_types_missing_inputs_and_bad_points() {
        for opcode in [1, 6, 10] {
            let fxid = factory2_test_fxid_payload(&[opcode]);
            let manager = factory2_test_fxid_manager(&[(b"effect", FXID_KIND, &fxid)]);
            let row = factory2_test_effect_row(0, 0, b"effects.rlb", b"effect", [0, 0, 0]);
            let control = factory2_test_control_effects(vec![row], Some(0), Some(1));
            assert!(
                !factory2_selected_fx_resources_are_representable(&manager, &control, &[4])
                    .expect("framed unknown FX command remains unsupported")
            );
        }

        let fxid = factory2_test_fxid_payload(&[2]);
        let manager = factory2_test_fxid_manager(&[(b"effect", FXID_KIND, &fxid)]);
        for (point_offsets, point_count) in [
            ([0, 1, 0], Some(1)),
            ([0, u32::MAX, 0], Some(1)),
            ([0, 0, 0], None),
        ] {
            let row = factory2_test_effect_row(0, 0, b"effects.rlb", b"effect", point_offsets);
            let control = factory2_test_control_effects(vec![row], Some(0), point_count);
            assert!(
                !factory2_selected_fx_resources_are_representable(&manager, &control, &[4])
                    .expect("unsupported CPT selector remains unknown")
            );
        }

        let missing_entry = factory2_test_fxid_manager(&[]);
        let row = factory2_test_effect_row(0, 0, b"effects.rlb", b"absent", [0, 0, 0]);
        let control = factory2_test_control_effects(vec![row], Some(0), Some(1));
        assert!(
            !factory2_selected_fx_resources_are_representable(&missing_entry, &control, &[4])
                .expect("missing FX entry is not a decode error")
        );

        let row = factory2_test_effect_row(0, 0, b"absent.rlb", b"effect", [0, 0, 0]);
        let control = factory2_test_control_effects(vec![row], Some(0), Some(1));
        assert!(
            !factory2_selected_fx_resources_are_representable(&manager, &control, &[4])
                .expect("missing FX archive is unsupported input")
        );

        let wrong_type = factory2_test_fxid_manager(&[(b"effect", 0, &fxid)]);
        let row = factory2_test_effect_row(0, 0, b"effects.rlb", b"effect", [0, 0, 0]);
        let control = factory2_test_control_effects(vec![row], Some(0), Some(1));
        assert!(
            !factory2_selected_fx_resources_are_representable(&wrong_type, &control, &[4])
                .expect("wrong NRes type is unsupported, not malformed FXID")
        );

        for archive in [
            [b'x'; 32],
            {
                let mut raw = [0; 32];
                raw[0] = 0xff;
                raw[1] = 0;
                raw
            },
            factory2_test_effect_resource_pair(b"../effects.rlb", b"effect").archive,
        ] {
            let mut row = factory2_test_effect_row(0, 0, b"effects.rlb", b"effect", [0, 0, 0]);
            row.resource.archive = archive;
            let control = factory2_test_control_effects(vec![row], Some(0), Some(1));
            assert!(
                !factory2_selected_fx_resources_are_representable(&manager, &control, &[4])
                    .expect("invalid FX path or string remains unsupported")
            );
        }

        let mut row = factory2_test_effect_row(0, 0, b"effects.rlb", b"effect", [0, 0, 0]);
        row.resource.name = [b'x'; 32];
        let control = factory2_test_control_effects(vec![row], Some(0), Some(1));
        assert!(
            !factory2_selected_fx_resources_are_representable(&manager, &control, &[4])
                .expect("unterminated resource name is unsupported input")
        );
    }

    #[test]
    fn factory2_fx_guard_fails_on_malformed_recognized_fxid() {
        let mut malformed_fxid = vec![0; 64];
        malformed_fxid[..4].copy_from_slice(&1_u32.to_le_bytes());
        malformed_fxid[60..64].copy_from_slice(&2_u32.to_le_bytes());
        let manager = factory2_test_fxid_manager(&[(b"effect", FXID_KIND, &malformed_fxid)]);
        let row = factory2_test_effect_row(0, 0, b"effects.rlb", b"effect", [0, 0, 0]);
        let control = factory2_test_control_effects(vec![row], Some(0), Some(1));

        assert!(matches!(
            factory2_selected_fx_resources_are_representable(&manager, &control, &[4]),
            Err(AssetPreparationError::InvalidPrototype(_))
        ));
    }

    #[test]
    fn factory2_unsupported_ndp_numeric_projection_keeps_valid_mission_loaded() {
        let control = factory2_test_control_payload(None, None);
        let request = || MissionRequest {
            key: "MISSIONS/TEST/data.tma".to_string(),
            mode: MissionMode::SingleMission,
        };
        let unsupported_maxima = [
            ("subnormal", vec![f32::from_bits(1)]),
            ("nonfinite", vec![f32::NAN]),
            ("ordered sum overflow", vec![f32::MAX, f32::MAX]),
        ];

        for (case, maxima) in unsupported_maxima {
            let vfs = factory2_test_full_load_vfs_with_maxima(&control, &maxima);
            let mut engine = create(EngineServices::new(vfs)).expect("factory-2 test engine");
            load_mission(
                &mut engine,
                request(),
                MissionStartupInput {
                    queue_time_ms: 100_000,
                    research_creation_gate: false,
                },
            )
            .unwrap_or_else(|error| {
                panic!("{case} resolver input aborted a structurally valid load: {error:?}")
            });

            let table = loaded_mission_control_device_tables(&engine)
                .expect("loaded Control tables")
                .first()
                .expect("synthetic host Control table");
            let devices = match &table.status {
                MissionControlDeviceTableStatus::Available(devices) => devices,
                MissionControlDeviceTableStatus::Unavailable(reason) => {
                    panic!("synthetic Control table unavailable for {case}: {reason:?}");
                }
            };
            assert_eq!(devices.len(), 1, "{case}");
            assert_eq!(
                devices[0].device174_bits, None,
                "unsupported {case} must stay unknown rather than become zero or NativeMiss"
            );
            assert_eq!(
                query_loaded_mission_control_device_selector(&engine, table.handle, 0, 6),
                Err(ControlResourceAccessError::UnsupportedField {
                    factory_tag: 2,
                    field: "+0x174",
                }),
                "unsupported {case} remains visible as an unavailable native value"
            );
        }
    }

    #[test]
    fn factory2_resolver_accepts_only_known_initial_effect_opcodes() {
        for opcode in [1, 12] {
            let control = factory2_test_control_payload(None, Some(opcode));
            let vfs = factory2_test_resolver_vfs(&control);
            let manager = AssetManager::new(CachedResourceRepository::new(vfs.clone()));
            let pair = Factory2StringPair {
                archive: "objects.rlb".to_string(),
                name: "foreign".to_string(),
            };

            assert_eq!(
                resolve_factory2_pair_from_assets(&manager, vfs.as_ref(), &pair)
                    .expect("complete known opcode group"),
                Factory2PairOutcome::Value {
                    device174_bits: Some(0.0_f32.to_bits()),
                    weapon_profile_fc: 0,
                    weapon_motion_94_98: [0; 2],
                },
                "initial opcode {opcode} is covered"
            );
        }

        let control = factory2_test_control_payload(None, Some(4));
        let vfs = factory2_test_resolver_vfs(&control);
        let manager = AssetManager::new(CachedResourceRepository::new(vfs.clone()));
        let pair = Factory2StringPair {
            archive: "objects.rlb".to_string(),
            name: "foreign".to_string(),
        };
        assert_eq!(
            resolve_factory2_pair_from_assets(&manager, vfs.as_ref(), &pair)
                .expect("opcode 4 remains representable as an unknown shape"),
            Factory2PairOutcome::Unrepresentable
        );
    }

    #[test]
    fn factory2_resolver_keeps_unknown_and_nonbare_pairs_unrepresentable() {
        let vfs = factory2_test_resolver_vfs(&factory2_test_control_payload(None, None));
        let manager = AssetManager::new(CachedResourceRepository::new(vfs.clone()));
        for pair in [
            Factory2StringPair {
                archive: "static.rlb".to_string(),
                name: "foreign".to_string(),
            },
            Factory2StringPair {
                archive: "objects.rlb".to_string(),
                name: "foreign.msh".to_string(),
            },
            Factory2StringPair {
                archive: "objects.rlb".to_string(),
                name: "nested/foreign".to_string(),
            },
        ] {
            assert_eq!(
                resolve_factory2_pair_from_assets(&manager, vfs.as_ref(), &pair)
                    .expect("unknown mapping does not become a native miss"),
                Factory2PairOutcome::Unrepresentable
            );
        }
        let missing = Factory2StringPair {
            archive: "objects.rlb".to_string(),
            name: "missing".to_string(),
        };
        assert_eq!(
            resolve_factory2_pair_from_assets(&manager, vfs.as_ref(), &missing).unwrap(),
            Factory2PairOutcome::NativeMiss
        );
    }

    #[test]
    fn factory2_foreign_asset_error_keeps_loaded_world_and_rng() {
        let valid_vfs = factory2_test_full_load_vfs_with_maxima(
            &factory2_test_control_payload(None, None),
            &[6.25],
        );
        let mut engine = create(EngineServices::new(valid_vfs)).expect("factory-2 test engine");
        let request = || MissionRequest {
            key: "MISSIONS/TEST/data.tma".to_string(),
            mode: MissionMode::SingleMission,
        };
        load_mission(
            &mut engine,
            request(),
            MissionStartupInput {
                queue_time_ms: 100_000,
                research_creation_gate: false,
            },
        )
        .expect("initial valid full load");
        let previous_summary = loaded_mission(&engine).expect("loaded mission").clone();
        assert_ne!(engine.behavior_rng_state, INITIAL_BEHAVIOR_RNG_STATE);
        let control_table =
            &loaded_mission_control_device_tables(&engine).expect("Control table")[0];
        let MissionControlDeviceTableStatus::Available(devices) = &control_table.status else {
            panic!("synthetic host Control table should be available");
        };
        assert_eq!(devices.len(), 1);
        assert_eq!(
            devices[0].device174_bits,
            Some(6.25_f32.to_bits()),
            "full-load builder resolves the foreign pair lazily"
        );
        let handle = control_table.handle;
        let retained_transform = TransformState {
            position: [17.0_f32.to_bits(), 29.0_f32.to_bits(), 41.0_f32.to_bits()],
            orientation: [0x3f00_0000; 3],
            scale: [0x3f80_0000; 3],
        };
        set_transform(&mut engine.world, handle, retained_transform).expect("set sentinel pose");
        let previous_rng = engine.behavior_rng_state;
        engine.services.vfs = Some(factory2_test_full_load_vfs(&[0, 0, 0]));

        let error = load_mission(
            &mut engine,
            request(),
            MissionStartupInput {
                queue_time_ms: 100_200,
                research_creation_gate: false,
            },
        )
        .expect_err("malformed foreign CTLD aborts staged loading");

        assert!(matches!(
            error,
            EngineError::AssetPreparation {
                mission,
                source: AssetPreparationError::InvalidPrototype(_),
            } if mission == "MISSIONS/TEST/data.tma"
        ));
        assert_eq!(loaded_mission(&engine), Some(&previous_summary));
        assert_eq!(engine.behavior_rng_state, previous_rng);
        assert_eq!(
            transform_state(&engine.world, handle),
            Ok(retained_transform)
        );
    }

    fn basement_draft(header_flags: Option<u32>, raw_after_name: u32) -> MissionObjectDraft {
        MissionObjectDraft {
            original_id: Some(OriginalObjectId(7)),
            resource_name_raw: b"BUILDS/example.dat".to_vec(),
            raw_after_resource: 0,
            identity_or_clan_raw: 0,
            raw_after_name,
            unit_dat_header_flags: header_flags,
            position: [12.0, 34.0, 100.0],
            orientation_raw: [0.0; 3],
            scale: [1.0; 3],
            visual_ids: Vec::new(),
            properties: Vec::new(),
            unit_components: Vec::new(),
        }
    }

    pub(super) fn synthetic_resource_key(index: usize) -> ResourceKey {
        ResourceKey {
            archive: normalize_engine_path("test", &format!("synthetic/{index}.rlb"))
                .expect("synthetic archive path"),
            name: fparkan_path::ResourceName(format!("entry{index}").into_bytes()),
            type_id: None,
        }
    }

    pub(super) fn synthetic_control_record(
        tag: u32,
        key: u32,
        first_coefficient: u32,
        native_word_50: Option<u32>,
    ) -> PreparedControlTypedRecord {
        let mut fixed_words = [0; 44];
        fixed_words[1] = key;
        fixed_words[6] = native_word_50.unwrap_or(u32::MAX);
        fixed_words[11] = first_coefficient;
        PreparedControlTypedRecord {
            tag,
            fixed_words,
            values: Vec::new(),
            string_bytes: Vec::new(),
            gate_provider: fparkan_assets::PreparedControlGateProvider::NotApplicable,
        }
    }

    pub(super) fn set_factory2_pair(
        record: &mut PreparedControlTypedRecord,
        archive: &[u8],
        name: &[u8],
    ) {
        fn write_words(words: &mut [u32], value: &[u8]) {
            assert!(value.len() < words.len() * 4, "fixed name needs a NUL");
            assert!(value.is_ascii(), "synthetic pair must be ASCII");
            let mut bytes = [0; 32];
            bytes[..value.len()].copy_from_slice(value);
            for (word, bytes) in words.iter_mut().zip(bytes.chunks_exact(4)) {
                *word = u32::from_le_bytes(bytes.try_into().expect("four-byte word"));
            }
        }

        write_words(&mut record.fixed_words[27..35], archive);
        write_words(&mut record.fixed_words[35..43], name);
    }

    pub(super) fn synthetic_component_control(
        index: usize,
        typed_records: Vec<PreparedControlTypedRecord>,
        effect_section: PreparedControlEffectSection,
    ) -> PreparedComponentControl {
        PreparedComponentControl {
            source: synthetic_resource_key(100 + index),
            native_profile_words: [0; 27],
            drive: Default::default(),
            support: Default::default(),
            model_node_count: 0,
            bindings: Vec::new(),
            timeline_rows: Vec::new(),
            typed_records,
            node_data: None,
            effect_section,
            initial_effect_group: None,
            alarm_effect_rows: Vec::new(),
            node_effect_links: Vec::new(),
            effect_modes: Vec::new(),
            initial_fx_rows: Vec::new(),
            point_list: None,
        }
    }

    fn synthetic_control_node_data_table(
        index: usize,
        row_count: usize,
    ) -> PreparedControlNodeDataTable {
        PreparedControlNodeDataTable {
            source: synthetic_resource_key(300 + index),
            rows: (0..row_count)
                .map(|row_index| PreparedControlNodeDataRow {
                    raw_flags: u32::try_from(row_index).expect("row index fits u32"),
                    max_volume: (100 + row_index) as f32,
                    mobility_per_volume: (200 + row_index) as f32,
                    effect: PreparedControlResourcePair {
                        archive: [0; 32],
                        name: [0; 32],
                    },
                })
                .collect(),
        }
    }

    fn control_with_synthetic_node_data(
        index: usize,
        typed_records: Vec<PreparedControlTypedRecord>,
        row_count: usize,
    ) -> PreparedComponentControl {
        let mut control = synthetic_component_control(
            index,
            typed_records,
            PreparedControlEffectSection::Parsed(Vec::new()),
        );
        control.node_data = Some(synthetic_control_node_data_table(index, row_count));
        control
    }

    pub(super) fn synthetic_node_provider_row(
        component_index: usize,
        source_row_index: usize,
        initial_type1_value_bits: u32,
    ) -> MissionControlNodeProviderRow {
        MissionControlNodeProviderRow {
            source: synthetic_resource_key(300 + component_index),
            unit_component_index: component_index,
            source_row_index,
            source_row: PreparedControlNodeDataRow {
                raw_flags: u32::try_from(source_row_index).expect("row index fits u32"),
                max_volume: 100.0,
                mobility_per_volume: 200.0,
                effect: PreparedControlResourcePair {
                    archive: [0; 32],
                    name: [0; 32],
                },
            },
            initial_amount_bits: 100.0_f32.to_bits(),
            initial_type1_value_bits,
            current_amount_bits: 100.0_f32.to_bits(),
            current_accumulated_delta_bits: 0,
            processed_amount_bits: 100.0_f32.to_bits(),
            current_type1_value_bits: initial_type1_value_bits,
            current_flags: None,
            current_stage: 0,
            initial_mesh_state: None,
            mesh_state: None,
            armored_mesh_stages: None,
        }
    }

    pub(super) fn synthetic_node38(
        header_flags: u16,
        parent_or_link: u16,
        group0_states: [bool; 3],
    ) -> [u8; 38] {
        let mut node = [0xff; 38];
        node[0..2].copy_from_slice(&header_flags.to_le_bytes());
        node[2..4].copy_from_slice(&parent_or_link.to_le_bytes());
        node[4..6].copy_from_slice(&u16::MAX.to_le_bytes());
        node[6..8].copy_from_slice(&0_u16.to_le_bytes());
        for (state, present) in group0_states.into_iter().enumerate() {
            let slot = if present { 0_u16 } else { u16::MAX };
            let offset = 8 + state * 10;
            node[offset..offset + 2].copy_from_slice(&slot.to_le_bytes());
        }
        node
    }

    pub(super) fn synthetic_model_asset(nodes: &[[u8; 38]]) -> fparkan_msh::ModelAsset {
        let mut nodes_raw = Vec::with_capacity(nodes.len() * 38);
        for node in nodes {
            nodes_raw.extend_from_slice(node);
        }
        fparkan_msh::ModelAsset {
            node_stride: 38,
            node_count: nodes.len(),
            nodes_raw,
            res2_bounds: None,
            bounding_sphere_center: [0.0; 3],
            bounding_sphere_radius: 0.0,
            slots: vec![fparkan_msh::Slot {
                tri_start: 0,
                tri_count: 0,
                batch_start: 0,
                batch_count: 0,
                aabb_min: [0.0; 3],
                aabb_max: [0.0; 3],
                sphere_center: [0.0; 3],
                sphere_radius: 0.0,
                opaque: [0; 5],
            }],
            positions: Vec::new(),
            normals: None,
            uv0: None,
            uv1: None,
            type16_present: false,
            indices: Vec::new(),
            batches: Vec::new(),
            triangle_descriptors: None,
            node_names: None,
            hero_exit_points: Vec::new(),
            hallway: Default::default(),
            animation: None,
        }
    }

    fn synthetic_profile_model(words: [u32; 2]) -> fparkan_msh::ModelAsset {
        let mut model = synthetic_model_asset(&[synthetic_node38(0, 0xffff, [true; 3])]);
        model.slots[0].opaque[..2].copy_from_slice(&words);
        model
    }

    fn synthetic_profile_source(
        model: &fparkan_msh::ModelAsset,
    ) -> fparkan_msh::node_property::NodePropertySource<'_> {
        control_profile::node_property_source(model, 0, 0, CONTROL_LOAD_FAC0_SCALE_BITS)
            .expect("valid synthetic Node38")
    }

    fn attach_synthetic_model(
        assets: &mut MissionAssets,
        component_index: usize,
        nodes: &[[u8; 38]],
    ) {
        let model_id = AssetId::<fparkan_assets::PreparedModel>::new(100 + component_index as u64);
        assets.visuals[component_index].model_id = Some(model_id);
        assets.models.push(fparkan_assets::PreparedModel {
            id: model_id,
            source: synthetic_resource_key(500 + component_index),
            validated: synthetic_model_asset(nodes),
            mesh_dependencies: Vec::new(),
        });
    }

    fn synthetic_control_fixture(
        source_types: &[Option<u32>],
        kinds: &[u32],
        child_counts: &[u32],
        parent_or_links: &[i32],
        model_nodes: &[usize],
        controls: Vec<Option<PreparedComponentControl>>,
    ) -> (
        MissionObjectDraft,
        MissionAssets,
        Vec<fparkan_prototype::EffectivePrototype>,
    ) {
        let component_count = source_types.len();
        assert_eq!(kinds.len(), component_count);
        assert_eq!(child_counts.len(), component_count);
        assert_eq!(parent_or_links.len(), component_count);
        assert_eq!(model_nodes.len(), component_count);
        assert_eq!(controls.len(), component_count);

        let unit_components = (0..component_count)
            .map(|index| UnitComponentRecord {
                archive_raw: [0; 32],
                resource_raw: [0; 32],
                kind: kinds[index],
                parent_or_link: parent_or_links[index],
                description_raw: [0; 32],
                tail0: 0,
                immediate_child_count: child_counts[index],
            })
            .collect::<Vec<_>>();
        let mut assets = MissionAssets::default();
        let mut prototypes = Vec::with_capacity(component_count);
        let mut visuals = Vec::with_capacity(component_count);
        let mut visual_ids = Vec::with_capacity(component_count);
        for index in 0..component_count {
            let mesh = synthetic_resource_key(200 + index);
            let visual_id = AssetId::new(index as u64);
            visual_ids.push(visual_id);
            visuals.push(PreparedVisual {
                id: visual_id,
                mesh: Some(mesh.clone()),
                source_type: source_types[index],
                model_id: None,
                wear_id: None,
                model_nodes: model_nodes[index],
                model_slots: 0,
                model_batches: 0,
                material_count: 0,
                material_ids: Vec::new(),
                texture_ids: Vec::new(),
                texture_count: 0,
                lightmap_count: 0,
            });
            prototypes.push(fparkan_prototype::EffectivePrototype {
                key: fparkan_prototype::PrototypeKey(fparkan_path::ResourceName(
                    format!("prototype{index}").into_bytes(),
                )),
                geometry: fparkan_prototype::PrototypeGeometry::Mesh(mesh),
                source: fparkan_prototype::PrototypeSource::ObjectsRegistry,
                source_type: source_types[index],
                dependencies: Vec::new(),
                control_resource: controls[index]
                    .as_ref()
                    .map(|control| control.source.clone()),
                node_data_resource: controls[index]
                    .as_ref()
                    .and_then(|control| control.node_data.as_ref())
                    .map(|node_data| node_data.source.clone()),
                point_resource: None,
                bas_resource: None,
            });
        }
        assets.visuals = visuals;
        assets.object_visuals = vec![visual_ids.clone()];
        assets.object_component_controls = vec![controls];
        let draft = MissionObjectDraft {
            original_id: Some(OriginalObjectId(0)),
            resource_name_raw: b"TEST/ROOT.DAT".to_vec(),
            raw_after_resource: 0,
            identity_or_clan_raw: 0,
            raw_after_name: 0,
            unit_dat_header_flags: Some(0),
            position: [0.0; 3],
            orientation_raw: [0.0; 3],
            scale: [1.0; 3],
            visual_ids,
            properties: Vec::new(),
            unit_components,
        };
        (draft, assets, prototypes)
    }

    fn synthetic_control_class_fixture(
        source_types: &[Option<u32>],
    ) -> (
        MissionObjectDraft,
        Vec<fparkan_prototype::EffectivePrototype>,
    ) {
        let component_count = source_types.len();
        let mut child_counts = vec![0; component_count];
        if let Some(root_child_count) = child_counts.first_mut() {
            *root_child_count =
                u32::try_from(component_count.saturating_sub(1)).expect("child count fits u32");
        }
        let (draft, _, prototypes) = synthetic_control_fixture(
            source_types,
            &vec![1; component_count],
            &child_counts,
            &vec![0; component_count],
            &vec![1; component_count],
            vec![None; component_count],
        );
        (draft, prototypes)
    }

    fn synthetic_control_table(
        source_types: &[Option<u32>],
        kinds: &[u32],
        child_counts: &[u32],
        parent_or_links: &[i32],
        model_nodes: &[usize],
        controls: Vec<Option<PreparedComponentControl>>,
    ) -> MissionControlDeviceTableStatus {
        let (draft, assets, prototypes) = synthetic_control_fixture(
            source_types,
            kinds,
            child_counts,
            parent_or_links,
            model_nodes,
            controls,
        );
        build_control_device_table(
            0,
            &draft,
            &assets,
            Some(&(0..prototypes.len())),
            &prototypes,
        )
        .map_or_else(
            MissionControlDeviceTableStatus::Unavailable,
            MissionControlDeviceTableStatus::Available,
        )
    }

    fn synthetic_control_projection(
        source_types: &[Option<u32>],
        kinds: &[u32],
        child_counts: &[u32],
        parent_or_links: &[i32],
        model_nodes: &[usize],
        controls: Vec<Option<PreparedComponentControl>>,
    ) -> (
        MissionControlDeviceTableStatus,
        MissionControlNodeProviderTableStatus,
    ) {
        let (draft, assets, prototypes) = synthetic_control_fixture(
            source_types,
            kinds,
            child_counts,
            parent_or_links,
            model_nodes,
            controls,
        );
        let (status, node_provider_status) = match build_control_device_projection(
            0,
            &draft,
            &assets,
            Some(&(0..prototypes.len())),
            &prototypes,
        ) {
            Ok(projection) => (
                MissionControlDeviceTableStatus::Available(projection.devices),
                projection.node_provider_status,
            ),
            Err(reason) => (
                MissionControlDeviceTableStatus::Unavailable(reason.clone()),
                MissionControlNodeProviderTableStatus::Unavailable(
                    MissionControlNodeProviderTableUnavailableReason::DeviceTableUnavailable(
                        reason,
                    ),
                ),
            ),
        };
        (status, node_provider_status)
    }

    pub(super) fn synthetic_effective_control_device(
        factory_tag: u32,
        descriptor_tag: u32,
        coefficient_bits: u32,
        multiplier_bits: Option<u32>,
        class9_scale_bits: Option<u32>,
    ) -> EffectiveControlDevice {
        let descriptor = synthetic_control_record(descriptor_tag, 2, coefficient_bits, None);
        let control = synthetic_component_control(
            0,
            vec![descriptor.clone()],
            PreparedControlEffectSection::Parsed(Vec::new()),
        );
        let provenance = control_device_record_provenance(0, 0, &control);
        let mut coefficients = [0; 16];
        coefficients[0] = coefficient_bits;
        let (_, native_word_50_bits) = native_control_factory_defaults(factory_tag);
        EffectiveControlDevice {
            factory_tag,
            component_id: 3,
            key: 2,
            coefficient_bits: Some(coefficients),
            multiplier_bits,
            class9_selector0_scale_bits: class9_scale_bits,
            tag26_extra_rate_bits: (factory_tag == 26).then_some(0),
            device174_bits: (factory_tag == 2).then_some(0),
            weapon_profile_fc: matches!(factory_tag, 2 | 30).then_some(0),
            weapon_motion_94_98: matches!(factory_tag, 2 | 30).then_some([0; 2]),
            weapon_charge_bits: matches!(factory_tag, 2 | 30).then_some(coefficients[1]),
            factory2_weapon: (factory_tag == 2).then(|| Factory2WeaponReadout {
                rounds: -1,
                row_states: Vec::new(),
            }),
            class9_values_bits: (factory_tag == 9).then_some([0x3f80_0000; 6]),
            class9_deltas_bits: (factory_tag == 9).then_some([0; 6]),
            native_word_50_bits,
            timeline_schedule: control::timeline::DEVICE_SCHEDULE_218B0,
            timeline_tracks: Vec::new(),
            record_text: None,
            device_mode_fields: control::device_mode::DeviceModeFields::for_factory(factory_tag),
            target: control::device_mode::target::TargetDeviceState::for_factory(factory_tag),
            class9_effect_attachment: (factory_tag == 9)
                .then(control::pose_support::activation_devices::new_tag9_attachment_25460),
            native_byte_94: native_control_factory_byte_94(factory_tag),
            descriptor,
            factory_provenance: provenance.clone(),
            descriptor_provenance: provenance,
        }
    }

    fn synthetic_control_device_table(
        status: MissionControlDeviceTableStatus,
    ) -> MissionControlDeviceTableState {
        synthetic_control_device_table_with_providers(
            status,
            MissionControlNodeProviderTableStatus::Available(Vec::new()),
        )
    }

    pub(super) fn synthetic_control_device_table_with_providers(
        status: MissionControlDeviceTableStatus,
        node_provider_status: MissionControlNodeProviderTableStatus,
    ) -> MissionControlDeviceTableState {
        MissionControlDeviceTableState {
            original_id: Some(OriginalObjectId(7)),
            handle: ObjectHandle {
                generation: 5,
                slot: 7,
            },
            status,
            timeline: Default::default(),
            native_control_class: None,
            owner_profile: None,
            projectile_resistance: Ok(None),
            node_provider_maximum_amount_bits: initial_node_provider_maximum_amount(
                &node_provider_status,
            ),
            node_provider_amount_bits: initial_node_provider_amount(&node_provider_status),
            node_provider_dirty: false,
            node_provider_depletion_marked: false,
            node_provider_distribution_suspended: false,
            current_output_rate_5dc_bits: 0,
            current_output_rate_5e0_bits: 0,
            node_provider_status,
        }
    }

    #[test]
    fn behavior_control_grouping_uses_current_tags_and_table_ordinals() {
        let tags = [2, 30, 1, 30, 2, 99, 1, 2, 30, 2, 1];
        let devices = tags
            .into_iter()
            .enumerate()
            .map(|(ordinal, current_tag)| {
                let mut device = synthetic_effective_control_device(
                    5,
                    current_tag,
                    1.0_f32.to_bits(),
                    None,
                    None,
                );
                device.key = 100 + ordinal as u32;
                device.descriptor.fixed_words[1] = 200 + ordinal as u32;
                device
            })
            .collect();
        let table =
            synthetic_control_device_table(MissionControlDeviceTableStatus::Available(devices));
        let state = project_mission_behavior_control_grouping(&table);
        assert_eq!(state.original_id, Some(OriginalObjectId(7)));
        assert_eq!(
            state.handle,
            ObjectHandle {
                generation: 5,
                slot: 7
            }
        );
        assert_eq!(
            state.grouping,
            Ok(MissionBehaviorControlGrouping {
                ungrouped_candidate_device_ordinals: vec![0],
                groups: vec![
                    MissionBehaviorControlGroup {
                        header_device_ordinal: 2,
                        candidate_device_ordinals: vec![4],
                        tag30_device_ordinals: vec![3],
                    },
                    MissionBehaviorControlGroup {
                        header_device_ordinal: 6,
                        candidate_device_ordinals: vec![7, 9],
                        tag30_device_ordinals: vec![8],
                    },
                    MissionBehaviorControlGroup {
                        header_device_ordinal: 10,
                        candidate_device_ordinals: Vec::new(),
                        tag30_device_ordinals: Vec::new(),
                    },
                ],
            }),
            "group membership uses current descriptor tags and table ordinals, not factory tags or keys"
        );

        let empty =
            synthetic_control_device_table(MissionControlDeviceTableStatus::Available(Vec::new()));
        assert_eq!(
            project_mission_behavior_control_grouping(&empty).grouping,
            Ok(MissionBehaviorControlGrouping::default())
        );

        let headerless_devices = [2, 30, 2]
            .into_iter()
            .map(|current_tag| {
                synthetic_effective_control_device(5, current_tag, 1.0_f32.to_bits(), None, None)
            })
            .collect();
        let headerless = synthetic_control_device_table(
            MissionControlDeviceTableStatus::Available(headerless_devices),
        );
        assert_eq!(
            project_mission_behavior_control_grouping(&headerless).grouping,
            Ok(MissionBehaviorControlGrouping {
                groups: Vec::new(),
                ungrouped_candidate_device_ordinals: vec![0, 2],
            })
        );

        let reason = MissionControlDeviceTableUnavailableReason::NoControlResource;
        let unavailable = synthetic_control_device_table(
            MissionControlDeviceTableStatus::Unavailable(reason.clone()),
        );
        assert_eq!(
            project_mission_behavior_control_grouping(&unavailable).grouping,
            Err(reason)
        );
    }

    fn control_budget_test_table(generator_coefficient: f32) -> MissionControlDeviceTableState {
        let mut generator = synthetic_effective_control_device(
            19,
            19,
            generator_coefficient.to_bits(),
            Some(1.0_f32.to_bits()),
            None,
        );
        generator.key = 0;
        generator.coefficient_bits.as_mut().unwrap()[1] = 1.0_f32.to_bits();
        generator.descriptor.fixed_words[8] = 0.5_f32.to_bits();

        let mut consumer = synthetic_effective_control_device(
            15,
            15,
            1.0_f32.to_bits(),
            Some(1.0_f32.to_bits()),
            None,
        );
        consumer.key = 0;
        consumer.coefficient_bits.as_mut().unwrap()[1] = 1.0_f32.to_bits();
        consumer.native_word_50_bits = Some(1);

        let mut provider = synthetic_node_provider_row(0, 0, 0.4_f32.to_bits());
        provider.source_row.max_volume = 100.0;
        provider.initial_amount_bits = 40.0_f32.to_bits();
        provider.current_amount_bits = 40.0_f32.to_bits();
        provider.current_accumulated_delta_bits = 0.0_f32.to_bits();
        provider.processed_amount_bits = 40.0_f32.to_bits();
        provider.initial_type1_value_bits = 0.4_f32.to_bits();
        provider.current_type1_value_bits = 0.4_f32.to_bits();
        provider.current_flags = Some(0);
        provider.current_stage = 0;
        provider.initial_mesh_state = Some(MissionControlNodeInitialMeshState {
            parent_index: -1,
            flags: 0,
            stage_count: 1,
        });
        provider.mesh_state = Some(MissionControlNodeMeshState {
            type1_value_bits: 0.4_f32.to_bits(),
            visible_stage: 0,
        });

        synthetic_control_device_table_with_providers(
            MissionControlDeviceTableStatus::Available(vec![generator, consumer]),
            MissionControlNodeProviderTableStatus::Available(vec![provider]),
        )
    }

    #[test]
    fn control_budget_dispatch_writes_negative_zero_for_empty_tables() {
        for dt in [0.0, 0.5] {
            let mut table = synthetic_control_device_table(
                MissionControlDeviceTableStatus::Available(Vec::new()),
            );
            control_resource_budget_pass(&mut table, dt).expect("empty budget pass");
            assert_eq!(table.current_output_rate_5dc_bits, 0x8000_0000);
            assert_eq!(table.current_output_rate_5e0_bits, 0x8000_0000);
        }
    }

    #[test]
    fn control_budget_dispatch_matches_tag15_tag19_native_vectors() {
        for (generator_coefficient, amount_bits, ratio_bits, generator_multiplier, scale, rate) in [
            (
                1.0_f32,
                0x4220_6666,
                0x3ecd_4fdf,
                0x3f40_0000,
                0x3f00_0000,
                0x3e4c_cccd,
            ),
            (
                0.125_f32,
                0x4220_3333,
                0x3ecd_0e56,
                0,
                0x3e80_0000,
                0x3dcc_cccd,
            ),
        ] {
            let mut table = control_budget_test_table(generator_coefficient);
            control_resource_budget_pass(&mut table, 0.5).expect("supported tag-15/tag-19 pass");

            let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
                unreachable!();
            };
            assert_eq!(devices[0].multiplier_bits, Some(generator_multiplier));
            assert_eq!(devices[1].multiplier_bits, Some(scale));
            assert_eq!(table.current_output_rate_5dc_bits, rate);
            assert_eq!(table.current_output_rate_5e0_bits, rate);

            let MissionControlNodeProviderTableStatus::Available(rows) =
                &table.node_provider_status
            else {
                unreachable!();
            };
            assert_eq!(rows[0].current_amount_bits, amount_bits);
            assert_eq!(rows[0].processed_amount_bits, amount_bits);
            assert_eq!(rows[0].current_type1_value_bits, ratio_bits);
            assert_eq!(
                rows[0].current_accumulated_delta_bits,
                if amount_bits == 0x4220_6666 {
                    0x3dcc_cc00
                } else {
                    0x3d4c_cc00
                }
            );
            assert!(table.node_provider_dirty);
        }
    }

    #[test]
    fn control_budget_class9_device_matches_native_rate_and_update_vectors() {
        let mut device = synthetic_effective_control_device(
            9,
            9,
            0.75_f32.to_bits(),
            Some(0.25_f32.to_bits()),
            Some(1.25_f32.to_bits()),
        );
        device.key = 0;
        device.native_word_50_bits = Some(0x20);
        device.descriptor.fixed_words[8] = 0.2_f32.to_bits();
        let coefficients = device.coefficient_bits.as_mut().expect("coefficient table");
        coefficients[1] = 0.6_f32.to_bits();
        coefficients[2] = 2.0_f32.to_bits();
        device.class9_values_bits = Some([
            0.0_f32.to_bits(),
            0.25_f32.to_bits(),
            0.5_f32.to_bits(),
            0.75_f32.to_bits(),
            1.0_f32.to_bits(),
            0.9_f32.to_bits(),
        ]);
        device.class9_deltas_bits = Some([
            0.1_f32.to_bits(),
            (-0.2_f32).to_bits(),
            0.0_f32.to_bits(),
            0.3_f32.to_bits(),
            (-0.4_f32).to_bits(),
            0.5_f32.to_bits(),
        ]);
        let provider = synthetic_node_provider_row(0, 0, 0.4_f32.to_bits());
        let mut table = synthetic_control_device_table_with_providers(
            MissionControlDeviceTableStatus::Available(vec![device]),
            MissionControlNodeProviderTableStatus::Available(vec![provider]),
        );

        let rate = {
            let device = control_budget_device(&table, 0).expect("class-9 device");
            control_device_resource_rate(&table, device, 0.5).expect("class-9 rate")
        };
        assert_eq!(rate.to_bits(), 0xbeae_147b);
        control_device_resource_update(&mut table, 0, 0.5, 1.0).expect("class-9 update");

        let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
            unreachable!();
        };
        assert_eq!(devices[0].multiplier_bits, Some(0x3f80_0000));
        assert_eq!(
            devices[0].class9_values_bits,
            Some([
                0x3d49_a637,
                0x3e92_e795,
                0x3f06_4d32,
                0x3f43_2699,
                0x3f80_0000,
                0x3f67_a90a,
            ])
        );
        assert_eq!(
            devices[0].class9_deltas_bits,
            Some([
                0x3e18_cff4,
                0xbe26_fda3,
                0x3cc9_a637,
                0x3e9f_e6cc,
                0xbecc_cccd,
                0x3f01_42a4,
            ])
        );

        let mut decreasing = synthetic_effective_control_device(
            9,
            9,
            10.0_f32.to_bits(),
            Some(1.0_f32.to_bits()),
            Some(1.0_f32.to_bits()),
        );
        decreasing.key = 0;
        decreasing.native_word_50_bits = Some(0x20);
        decreasing.descriptor.fixed_words[8] = 0.2_f32.to_bits();
        let coefficients = decreasing
            .coefficient_bits
            .as_mut()
            .expect("coefficient table");
        coefficients[1] = 0.6_f32.to_bits();
        coefficients[2] = 2.0_f32.to_bits();
        decreasing.class9_values_bits = Some([0x3f80_0000; 6]);
        decreasing.class9_deltas_bits = Some([0; 6]);
        let provider = synthetic_node_provider_row(0, 0, 0.4_f32.to_bits());
        let mut table = synthetic_control_device_table_with_providers(
            MissionControlDeviceTableStatus::Available(vec![decreasing]),
            MissionControlNodeProviderTableStatus::Available(vec![provider]),
        );
        let rate = {
            let device = control_budget_device(&table, 0).expect("class-9 device");
            control_device_resource_rate(&table, device, 0.5).expect("class-9 rate")
        };
        assert_eq!(rate.to_bits(), 0xbdcc_cccd);
        control_device_resource_update(&mut table, 0, 0.5, 0.5).expect("class-9 negative update");
        let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
            unreachable!();
        };
        assert_eq!(devices[0].multiplier_bits, Some(0x3f00_0000));
        assert_eq!(devices[0].class9_values_bits, Some([0x3f7f_e4b1; 6]));
        assert_eq!(devices[0].class9_deltas_bits, Some([0xb9da_740e; 6]));
    }

    #[test]
    fn control_class9_adjustment_matches_native_stored_average_factor() {
        let mut device = synthetic_effective_control_device(
            9,
            9,
            1.0_f32.to_bits(),
            Some(1.0_f32.to_bits()),
            Some(1.0_f32.to_bits()),
        );
        device.class9_values_bits = Some([
            0,
            0x3f80_0000,
            0x3f80_0000,
            0x3f80_0000,
            0x3f80_0000,
            0x3f80_0000,
        ]);
        device.class9_deltas_bits = Some([0; 6]);
        let mut table =
            synthetic_control_device_table(MissionControlDeviceTableStatus::Available(vec![
                device,
            ]));

        adjust_control_class9_values(&mut table, 0, 0.1).expect("class-9 adjustment");

        let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
            unreachable!();
        };
        assert_eq!(
            devices[0].class9_values_bits,
            Some([
                0x3f19_999c,
                0x3f80_0000,
                0x3f80_0000,
                0x3f80_0000,
                0x3f80_0000,
                0x3f80_0000
            ])
        );
        assert_eq!(
            devices[0].class9_deltas_bits,
            Some([0x3f19_999c, 0, 0, 0, 0, 0])
        );
    }

    #[test]
    fn factory2_into_runs_weapon_reader_for_a_different_current_tag() {
        let mut device =
            synthetic_effective_control_device(2, 2, 4.0_f32.to_bits(), Some(0x3f40_0000), None);
        device.key = 0x1234;
        device.native_word_50_bits = Some(0x100);
        assert!(device.set_weapon_rounds(4));
        device.descriptor.values = vec![3, 8];
        let mut replacement = synthetic_control_record(19, 99, 0xcf00_0001, None);
        replacement.fixed_words[12] = 0x7f80_1234;
        let control = synthetic_component_control(
            1,
            vec![replacement.clone()],
            PreparedControlEffectSection::Parsed(Vec::new()),
        );

        let mut stack = fparkan_x87::X87Stack::EMPTY;
        apply_effective_control_override(
            &mut device,
            None,
            &replacement,
            1,
            0,
            &control,
            &mut control::timeline::isolated_reader(&mut stack),
        )
        .unwrap();

        assert_eq!(
            (device.weapon_rounds(), device.weapon_charge_bits),
            (Some(0x7fff_ff00), Some(0x7fc0_1234))
        );
        assert_eq!(device.factory_tag, 2);
        assert_eq!(device.descriptor.tag, 19);
        assert_eq!(device.key, 0x1234);
        assert_eq!(device.native_word_50_bits, Some(0x100));
        assert_eq!(device.multiplier_bits, Some(0x3f40_0000));
    }

    #[test]
    fn factory2_projection_accumulates_maps_and_reads_into_by_factory() {
        let mut origin = synthetic_control_record(2, 0, 50.0_f32.to_bits(), None);
        origin.fixed_words[12] = 1.0_f32.to_bits();
        origin.values = vec![3, 8];
        let mut into = synthetic_control_record(19, 99, 0xcf00_0001, None);
        into.fixed_words[12] = 0x7f80_1234;
        into.values = vec![4];
        let controls = [origin, into]
            .into_iter()
            .enumerate()
            .map(|(index, record)| {
                Some(synthetic_component_control(
                    index,
                    vec![record],
                    PreparedControlEffectSection::Parsed(Vec::new()),
                ))
            })
            .collect();
        let (draft, assets, prototypes) = synthetic_control_fixture(
            &[None, Some(PROTOTYPE_TYPE_INTO)],
            &[1, 1],
            &[1, 0],
            &[0, 0],
            &[1, 0],
            controls,
        );
        let projection = build_control_device_projection_with_class(
            0,
            &draft,
            &assets,
            Some(&(0..prototypes.len())),
            &prototypes,
            None,
            &mut |_| Factory2PairOutcome::Unrepresentable,
        )
        .unwrap();
        assert_eq!(projection.devices.len(), 1);
        let device = &projection.devices[0];
        assert_eq!(device.factory_tag, 2);
        assert_eq!(device.descriptor.tag, 19);
        assert_eq!(device.weapon_charge_bits, Some(0x7fc0_1234));
        assert_eq!(device.weapon_rounds(), Some(0x7fff_ff00));
        assert_eq!(device.factory2_weapon.as_ref().unwrap().row_states, [0; 3]);
    }

    #[test]
    fn factory2_round_projection_preserves_signed_raw_and_rejects_overflow() {
        let mut device = synthetic_effective_control_device(2, 2, 0, None, None);
        device.factory2_weapon.as_mut().unwrap().rounds = i32::MIN;
        assert_eq!(device.weapon_rounds(), None);
        assert!(!device.set_weapon_rounds(0x8000_0000));
        assert_eq!(device.factory2_weapon.as_ref().unwrap().rounds, i32::MIN);
        assert!(device.set_weapon_rounds(i32::MAX as u32));
        assert_eq!(device.weapon_rounds(), Some(i32::MAX as u32));
    }

    #[test]
    fn class9_into_preserves_runtime_values_and_deltas() {
        let mut device = synthetic_effective_control_device(
            9,
            9,
            1.0_f32.to_bits(),
            Some(1.0_f32.to_bits()),
            Some(1.0_f32.to_bits()),
        );
        let values = [
            0x3d49_a637,
            0x3e92_e795,
            0x3f06_4d32,
            0x3f43_2699,
            0x3f80_0000,
            0x3f67_a90a,
        ];
        let deltas = [
            0x3e18_cff4,
            0xbe26_fda3,
            0x3cc9_a637,
            0x3e9f_e6cc,
            0xbecc_cccd,
            0x3f01_42a4,
        ];
        device.class9_values_bits = Some(values);
        device.class9_deltas_bits = Some(deltas);
        let replacement = synthetic_control_record(19, 99, 0x30, None);
        let control = synthetic_component_control(
            1,
            vec![replacement.clone()],
            PreparedControlEffectSection::Parsed(Vec::new()),
        );

        let mut stack = fparkan_x87::X87Stack::EMPTY;
        apply_effective_control_override(
            &mut device,
            None,
            &replacement,
            1,
            0,
            &control,
            &mut control::timeline::isolated_reader(&mut stack),
        )
        .unwrap();

        assert_eq!(device.factory_tag, 9);
        assert_eq!(device.descriptor.tag, 19);
        assert_eq!(device.class9_values_bits, Some(values));
        assert_eq!(device.class9_deltas_bits, Some(deltas));
    }

    #[test]
    fn control_budget_dispatch_matches_non_degenerate_native_pair() {
        let mut table = control_budget_test_table(0.25);
        let MissionControlDeviceTableStatus::Available(devices) = &mut table.status else {
            unreachable!();
        };
        devices[0].descriptor.fixed_words[8] = 1.0_f32.to_bits();
        devices[1].descriptor.fixed_words[8] = 0.125_f32.to_bits();
        devices[1].coefficient_bits.as_mut().unwrap()[0] = 0.75_f32.to_bits();
        devices[1].coefficient_bits.as_mut().unwrap()[1] = 1.25_f32.to_bits();
        devices[1].multiplier_bits = Some(0.8_f32.to_bits());

        control_resource_budget_pass(&mut table, 0.375).expect("non-degenerate native vector");

        let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
            unreachable!();
        };
        assert_eq!(devices[0].multiplier_bits, Some(0));
        assert_eq!(devices[1].multiplier_bits, Some(0x3f08_8889));
        assert_eq!(table.current_output_rate_5dc_bits, 0x3e88_888a);
        assert_eq!(table.current_output_rate_5e0_bits, 0x3e88_888a);
        let MissionControlNodeProviderTableStatus::Available(rows) = &table.node_provider_status
        else {
            unreachable!();
        };
        assert_eq!(rows[0].current_amount_bits, 0x4220_2b85);
        assert_eq!(rows[0].processed_amount_bits, 0x4220_2b85);
        assert_eq!(rows[0].current_type1_value_bits, 0x3ecd_0481);
        assert_eq!(rows[0].current_accumulated_delta_bits, 0x3d2e_1400);
    }

    #[test]
    fn control_budget_generic_default_callbacks_match_native_rate_and_update() {
        for factory_tag in [1, 3, 4, 6, 8, 12, 13, 21, 25, 27, 34] {
            let mut device = synthetic_effective_control_device(
                factory_tag,
                factory_tag,
                1.0_f32.to_bits(),
                Some(1.0_f32.to_bits()),
                None,
            );
            device.key = 0;
            device.native_word_50_bits = Some(5);
            device.descriptor.fixed_words[8] = 0.2_f32.to_bits();
            let provider = synthetic_node_provider_row(0, 0, 0.4_f32.to_bits());
            let mut table = synthetic_control_device_table_with_providers(
                MissionControlDeviceTableStatus::Available(vec![device]),
                MissionControlNodeProviderTableStatus::Available(vec![provider]),
            );

            let rate = {
                let device = control_budget_device(&table, 0).expect("generic device");
                control_device_resource_rate(&table, device, 0.5).expect("generic base rate")
            };
            assert_eq!(
                rate.to_bits(),
                (-0.1_f32).to_bits(),
                "factory {factory_tag}"
            );
            control_device_resource_update(&mut table, 0, 0.5, 0.375).expect("generic base update");
            let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
                unreachable!();
            };
            assert_eq!(
                devices[0].multiplier_bits,
                Some(0.375_f32.to_bits()),
                "factory {factory_tag}"
            );
        }
    }

    #[test]
    fn control_budget_camouflage_matches_native_demand_and_shutdown_threshold() {
        let mut device = synthetic_effective_control_device(
            10,
            10,
            1.0_f32.to_bits(),
            Some(1.0_f32.to_bits()),
            None,
        );
        device.key = 0;
        device.native_word_50_bits = Some(0x1000);
        let provider = synthetic_node_provider_row(0, 0, 1.0_f32.to_bits());
        for (seconds, base, extra, allocation_bits, demand, expected_enabled) in [
            (1.0_f32, 3.0_f32, 9.0_f32, 0x3e80_0000, 0xc140_0000, true),
            (1.0, 3.0, 9.0, 0x3e7f_ffff, 0xc140_0000, false),
            (0.375491, 17.258, 19.81, 0x3e6f_e3b0, 0xc15e_b2fe, false),
        ] {
            device.coefficient_bits.as_mut().unwrap()[4] = extra.to_bits();
            device.descriptor.fixed_words[8] = base.to_bits();
            let mut table = synthetic_control_device_table_with_providers(
                MissionControlDeviceTableStatus::Available(vec![device.clone()]),
                MissionControlNodeProviderTableStatus::Available(vec![provider.clone()]),
            );
            let active = control_budget_device(&table, 0).unwrap();
            let rate = control_device_resource_rate(&table, active, seconds).unwrap();
            assert_eq!(rate.to_bits(), demand);
            control_device_resource_update(&mut table, 0, seconds, f32::from_bits(allocation_bits))
                .unwrap();
            let updated = control_budget_device(&table, 0).unwrap();
            assert_eq!(updated.multiplier_bits, Some(allocation_bits));
            assert_eq!(camouflage::is_enabled(updated), expected_enabled);
        }
    }

    #[test]
    fn control_budget_tag26_rate_matches_native_additive_cost() {
        let mut device = synthetic_effective_control_device(
            26,
            26,
            1.0_f32.to_bits(),
            Some(1.0_f32.to_bits()),
            None,
        );
        device.key = 0;
        device.descriptor.fixed_words[8] = 0.2_f32.to_bits();
        device.tag26_extra_rate_bits = Some(0.3_f32.to_bits());
        let provider = synthetic_node_provider_row(0, 0, 0.4_f32.to_bits());
        let table = synthetic_control_device_table_with_providers(
            MissionControlDeviceTableStatus::Available(vec![device.clone()]),
            MissionControlNodeProviderTableStatus::Available(vec![provider]),
        );

        assert_eq!(
            control_device_resource_rate(&table, &device, 0.5)
                .expect("tag-26 resource rate")
                .to_bits(),
            (-0.25_f32).to_bits()
        );
        assert_eq!(
            control_device_resource_rate(&table, &device, 0.7)
                .expect("tag-26 fadd-before-fmul vector")
                .to_bits(),
            0xbeb3_3333
        );
    }

    #[test]
    fn control_budget_tag26_factory_defaults_and_into_preserve_extra_rate() {
        let mut device = synthetic_effective_control_device(
            26,
            26,
            1.0_f32.to_bits(),
            Some(1.0_f32.to_bits()),
            None,
        );
        assert_eq!(device.tag26_extra_rate_bits, Some(0));
        device.tag26_extra_rate_bits = Some(0.3_f32.to_bits());
        device.multiplier_bits = Some(17.0_f32.to_bits());

        let mut replacement = synthetic_control_record(5, 99, 3.0_f32.to_bits(), None);
        replacement.fixed_words[8] = 13.0_f32.to_bits();
        let control = synthetic_component_control(
            1,
            vec![replacement.clone()],
            PreparedControlEffectSection::Parsed(Vec::new()),
        );
        let mut stack = fparkan_x87::X87Stack::EMPTY;
        apply_effective_control_override(
            &mut device,
            None,
            &replacement,
            1,
            0,
            &control,
            &mut control::timeline::isolated_reader(&mut stack),
        )
        .unwrap();

        assert_eq!(device.factory_tag, 26);
        assert_eq!(device.key, 2, "INTO preserves the original provider key");
        assert_eq!(device.descriptor.tag, 5);
        assert_eq!(device.coefficient_bits.unwrap()[0], 3.0_f32.to_bits());
        assert_eq!(device.multiplier_bits, Some(17.0_f32.to_bits()));
        assert_eq!(device.descriptor.fixed_words[8], 13.0_f32.to_bits());
        assert_eq!(device.tag26_extra_rate_bits, Some(0.3_f32.to_bits()));

        let table = synthetic_control_device_table_with_providers(
            MissionControlDeviceTableStatus::Available(vec![device]),
            MissionControlNodeProviderTableStatus::Available(vec![
                synthetic_node_provider_row(0, 0, 1.0_f32.to_bits()),
                synthetic_node_provider_row(0, 1, 2.0_f32.to_bits()),
                synthetic_node_provider_row(0, 2, 7.0_f32.to_bits()),
            ]),
        );
        assert_eq!(
            query_control_device_table_selector(&table, 0, 0xe00)
                .expect("factory-26/current-tag-5 E00 query")
                .map(f32::to_bits),
            Some(21.0_f32.to_bits()),
            "tag-5 E00 uses current coefficient and provider value, without multiplier M or descriptor word 8"
        );
    }

    #[test]
    fn control_budget_tag26_gate_returns_zero_before_provider_and_rate_reads() {
        let mut device = synthetic_effective_control_device(
            26,
            26,
            1.0_f32.to_bits(),
            Some(1.0_f32.to_bits()),
            None,
        );
        device.key = 9;
        device.tag26_extra_rate_bits = None;
        let mut table = synthetic_control_device_table_with_providers(
            MissionControlDeviceTableStatus::Available(vec![device.clone()]),
            MissionControlNodeProviderTableStatus::Available(Vec::new()),
        );

        device.native_word_50_bits = Some(0);
        assert_eq!(
            control_device_resource_rate(&table, &device, 0.5).expect("disabled tag-26 gate"),
            0.0
        );

        device.native_word_50_bits = Some(5);
        device.key = 0;
        let mut zero_provider = synthetic_node_provider_row(0, 0, 0.0_f32.to_bits());
        zero_provider.current_type1_value_bits = 0.0_f32.to_bits();
        table.node_provider_status =
            MissionControlNodeProviderTableStatus::Available(vec![zero_provider]);
        assert_eq!(
            control_device_resource_rate(&table, &device, 0.5).expect("zero provider tag-26 gate"),
            0.0
        );
    }

    #[test]
    fn control_resource_slots_preserve_extended_intermediates_and_unordered_gate() {
        let mut device = synthetic_effective_control_device(
            26,
            26,
            2.0_f32.to_bits(),
            Some(f32::MIN_POSITIVE.to_bits()),
            None,
        );
        device.key = 0;
        device.descriptor.fixed_words[8] = f32::MAX.to_bits();
        device.tag26_extra_rate_bits = Some(f32::MAX.to_bits());
        let mut table =
            synthetic_control_device_table_with_providers(
                MissionControlDeviceTableStatus::Available(vec![device.clone()]),
                MissionControlNodeProviderTableStatus::Available(vec![
                    synthetic_node_provider_row(0, 0, f32::MAX.to_bits()),
                ]),
            );
        // Control.dll RVA 0x21d00: FLD max, FMUL 2, FMUL 2^-126 before FSTP.
        let value = query_control_device_table_selector(&table, 0, 0xe00)
            .unwrap()
            .unwrap();
        assert_eq!(value.to_bits(), 0x40ff_ffff);
        // Control.dll RVA 0x2e540: FADD does not overflow before FMUL.
        let rate = control_device_resource_rate(&table, &device, 0.5).unwrap();
        assert_eq!(rate.to_bits(), 0xff7f_ffff);

        table.node_provider_status =
            MissionControlNodeProviderTableStatus::Available(vec![synthetic_node_provider_row(
                0,
                0,
                0x7fc1_2345,
            )]);
        assert_eq!(
            control_device_resource_rate(&table, &device, 0.5)
                .unwrap()
                .to_bits(),
            0
        );
        control_device_resource_update(&mut table, 0, 0.5, 0.75).unwrap();
        assert_eq!(
            control_budget_device(&table, 0).unwrap().multiplier_bits,
            device.multiplier_bits
        );
    }

    #[test]
    fn control_device_selector_500_sets_only_matching_factory26_extra_rate() {
        let device = synthetic_effective_control_device(
            26,
            26,
            1.0_f32.to_bits(),
            Some(1.0_f32.to_bits()),
            None,
        );
        let mut table =
            synthetic_control_device_table(MissionControlDeviceTableStatus::Available(vec![
                device,
            ]));
        assert_eq!(
            set_control_device_table_selector(&mut table, 0, 0x500, 0.25),
            Ok(true)
        );
        let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
            unreachable!();
        };
        assert_eq!(devices[0].tag26_extra_rate_bits, Some(0.25_f32.to_bits()));

        let mut other_current_tag =
            synthetic_control_device_table(MissionControlDeviceTableStatus::Available(vec![
                synthetic_effective_control_device(
                    26,
                    19,
                    1.0_f32.to_bits(),
                    Some(1.0_f32.to_bits()),
                    None,
                ),
            ]));
        assert_eq!(
            set_control_device_table_selector(&mut other_current_tag, 0, 0x500, 0.5),
            Ok(false)
        );
        let MissionControlDeviceTableStatus::Available(devices) = &other_current_tag.status else {
            unreachable!();
        };
        assert_eq!(devices[0].tag26_extra_rate_bits, Some(0));

        let mut wrong_factory =
            synthetic_control_device_table(MissionControlDeviceTableStatus::Available(vec![
                synthetic_effective_control_device(
                    9,
                    26,
                    1.0_f32.to_bits(),
                    Some(1.0_f32.to_bits()),
                    None,
                ),
            ]));
        let wrong_factory_before = wrong_factory.clone();
        assert_eq!(
            set_control_device_table_selector(&mut wrong_factory, 0, 0x500, 0.5),
            Err(ControlResourceAccessError::UnsupportedFactoryTag { factory_tag: 9 })
        );
        assert_eq!(wrong_factory, wrong_factory_before);

        let before_bad_index = table.clone();
        assert_eq!(
            set_control_device_table_selector(&mut table, 1, 0x500, 0.5),
            Err(ControlResourceAccessError::DeviceIndexOutOfRange {
                device_index: 1,
                device_count: 1,
            })
        );
        assert_eq!(table, before_bad_index);

        for (selector, value, expected) in [
            (
                0x501,
                0.5,
                ControlResourceAccessError::UnsupportedSelector(0x501),
            ),
            (
                0x500,
                f32::NAN,
                ControlResourceAccessError::NonFiniteValue {
                    factory_tag: 26,
                    field: "tag-26 extra rate",
                },
            ),
            (
                0x500,
                f32::from_bits(1),
                ControlResourceAccessError::SubnormalValue {
                    factory_tag: 26,
                    field: "tag-26 extra rate",
                },
            ),
        ] {
            let before = table.clone();
            assert_eq!(
                set_control_device_table_selector(&mut table, 0, selector, value),
                Err(expected)
            );
            assert_eq!(table, before);
        }
    }

    #[test]
    fn control_budget_tag26_update_uses_native_allocation_multiplier() {
        let mut device = synthetic_effective_control_device(
            26,
            26,
            1.0_f32.to_bits(),
            Some(1.0_f32.to_bits()),
            None,
        );
        device.key = 0;
        let provider = synthetic_node_provider_row(0, 0, 0.4_f32.to_bits());
        let mut table = synthetic_control_device_table_with_providers(
            MissionControlDeviceTableStatus::Available(vec![device]),
            MissionControlNodeProviderTableStatus::Available(vec![provider]),
        );

        control_device_resource_update(&mut table, 0, 0.5, 0.375)
            .expect("tag-26 allocation update");

        let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
            unreachable!();
        };
        assert_eq!(devices[0].multiplier_bits, Some(0x3ec0_0000));
    }

    #[test]
    fn control_budget_dispatch_matches_tag26_supply_and_demand() {
        let mut producer = synthetic_effective_control_device(
            19,
            19,
            1.0_f32.to_bits(),
            Some(1.0_f32.to_bits()),
            None,
        );
        producer.key = 0;
        producer.descriptor.fixed_words[8] = 0.625_f32.to_bits();

        let mut consumer = synthetic_effective_control_device(
            26,
            26,
            1.0_f32.to_bits(),
            Some(1.0_f32.to_bits()),
            None,
        );
        consumer.key = 0;
        consumer.descriptor.fixed_words[8] = 0.2_f32.to_bits();
        consumer.tag26_extra_rate_bits = Some(0.3_f32.to_bits());

        let provider = synthetic_node_provider_row(0, 0, 0.4_f32.to_bits());
        let mut table = synthetic_control_device_table_with_providers(
            MissionControlDeviceTableStatus::Available(vec![producer, consumer]),
            MissionControlNodeProviderTableStatus::Available(vec![provider]),
        );

        control_resource_budget_pass(&mut table, 0.5)
            .expect("tag-26 demand is covered by the tag-19 supply");

        let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
            unreachable!();
        };
        assert_eq!(devices[0].multiplier_bits, Some(0x3f30_0000));
        assert_eq!(devices[1].multiplier_bits, Some(0x3f00_0000));
        assert_eq!(table.current_output_rate_5dc_bits, 0x8000_0000);
        assert_eq!(table.current_output_rate_5e0_bits, 0x3e80_0000);
    }

    #[test]
    fn control_budget_current_tag_categories_match_native_prefix() {
        let categories = [
            0, 4, 4, 0, 2, 3, 0, 0, 2, 5, 5, 0, 0, 0, 1, 0, 3, 2, 0, 1, 3, 5, 4, 0, 4, 0, 3, 5, 0,
            0, 4, 0, 1, 2, 4,
        ];
        let devices = (0..=35)
            .map(|tag| synthetic_effective_control_device(9, tag, 0, None, None))
            .collect();
        let table =
            synthetic_control_device_table(MissionControlDeviceTableStatus::Available(devices));
        for (tag, category) in categories.into_iter().enumerate() {
            assert_eq!(
                control_budget_category(&table, tag),
                Ok(category),
                "current descriptor tag {tag}"
            );
        }
        assert_eq!(
            control_budget_category(&table, 35),
            Err(ControlResourceAccessError::UnsupportedCurrentTag { tag: 35 })
        );
    }

    #[test]
    fn control_budget_dispatch_keeps_callbacks_but_honors_owner_suspension() {
        let mut table = control_budget_test_table(1.0);
        table.node_provider_distribution_suspended = true;

        control_resource_budget_pass(&mut table, 0.5).expect("suspended provider distribution");

        let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
            unreachable!();
        };
        assert_eq!(devices[0].multiplier_bits, Some(0x3f40_0000));
        assert_eq!(devices[1].multiplier_bits, Some(0x3f00_0000));
        let MissionControlNodeProviderTableStatus::Available(rows) = &table.node_provider_status
        else {
            unreachable!();
        };
        assert_eq!(rows[0].current_amount_bits, 40.0_f32.to_bits());
        assert!(!table.node_provider_dirty);
    }

    #[test]
    fn control_budget_dispatch_skips_provider_lookup_for_disabled_device() {
        let mut device = synthetic_effective_control_device(
            15,
            15,
            1.0_f32.to_bits(),
            Some(1.0_f32.to_bits()),
            None,
        );
        device.native_word_50_bits = Some(0);
        device.key = u32::MAX;
        let mut table = synthetic_control_device_table_with_providers(
            MissionControlDeviceTableStatus::Available(vec![device]),
            MissionControlNodeProviderTableStatus::Unavailable(
                MissionControlNodeProviderTableUnavailableReason::MissingNodeData {
                    unit_component_index: 0,
                    source: None,
                },
            ),
        );

        control_resource_budget_pass(&mut table, 0.5)
            .expect("disabled callback returns before provider lookup");
        assert_eq!(table.current_output_rate_5dc_bits, 0x8000_0000);
        assert_eq!(table.current_output_rate_5e0_bits, 0x8000_0000);
    }

    #[test]
    fn control_budget_dispatch_rolls_back_unsupported_current_tag() {
        let mut table = control_budget_test_table(1.0);
        let unsupported = synthetic_effective_control_device(
            26,
            35,
            1.0_f32.to_bits(),
            Some(1.0_f32.to_bits()),
            None,
        );
        let MissionControlDeviceTableStatus::Available(devices) = &mut table.status else {
            unreachable!();
        };
        devices.push(unsupported);
        let before = table.clone();

        assert_eq!(
            control_resource_budget_pass(&mut table, 0.5),
            Err(ControlResourceAccessError::UnsupportedCurrentTag { tag: 35 })
        );
        assert_eq!(table, before);
    }

    #[test]
    fn control_budget_dispatch_rolls_back_late_generator_division_error() {
        let mut table = control_budget_test_table(0.0);
        let before = table.clone();

        assert!(matches!(
            control_resource_budget_pass(&mut table, 0.5),
            Err(ControlResourceAccessError::UnsupportedFloatRange {
                field: "generator reserve change",
                ..
            })
        ));
        assert_eq!(table, before);
    }

    #[test]
    fn control_budget_dispatch_keeps_negative_tag19_coefficient_supported() {
        let mut table = control_budget_test_table(-0.125);
        control_resource_budget_pass(&mut table, 0.5)
            .expect("native tag-19 update skips reserve consumption for negative coefficient");
        let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
            unreachable!();
        };
        assert_eq!(devices[0].multiplier_bits, Some(1.0_f32.to_bits()));
    }

    #[test]
    fn behavior_profile_selector_1002_sums_control_e00_rows_then_multiplies_profile_rate() {
        let table = synthetic_control_device_table_with_providers(
            MissionControlDeviceTableStatus::Available(vec![
                synthetic_effective_control_device(
                    26,
                    26,
                    3.0_f32.to_bits(),
                    Some(4.0_f32.to_bits()),
                    None,
                ),
                synthetic_effective_control_device(
                    5,
                    5,
                    100.0_f32.to_bits(),
                    Some(100.0_f32.to_bits()),
                    None,
                ),
                synthetic_effective_control_device(
                    10,
                    10,
                    100.0_f32.to_bits(),
                    Some(100.0_f32.to_bits()),
                    None,
                ),
                synthetic_effective_control_device(
                    21,
                    21,
                    100.0_f32.to_bits(),
                    Some(100.0_f32.to_bits()),
                    None,
                ),
                synthetic_effective_control_device(
                    26,
                    26,
                    2.0_f32.to_bits(),
                    Some(2.0_f32.to_bits()),
                    None,
                ),
            ]),
            MissionControlNodeProviderTableStatus::Available(
                (0..3)
                    .map(|index| synthetic_node_provider_row(0, index, 2.0_f32.to_bits()))
                    .collect(),
            ),
        );
        assert_eq!(
            query_behavior_profile_ore_rate(&table, 1.5_f32.to_bits())
                .expect("supported Behavior ore query")
                .to_bits(),
            48.0_f32.to_bits()
        );

        let mut factory_mismatch = table.clone();
        let MissionControlDeviceTableStatus::Available(devices) = &mut factory_mismatch.status
        else {
            unreachable!();
        };
        devices[0].factory_tag = 9;
        assert_eq!(
            query_behavior_profile_ore_rate(&factory_mismatch, 1.5_f32.to_bits()),
            Err(ControlResourceAccessError::UnsupportedFactoryTag { factory_tag: 9 })
        );

        let unavailable =
            synthetic_control_device_table(MissionControlDeviceTableStatus::Unavailable(
                MissionControlDeviceTableUnavailableReason::NoControlResource,
            ));
        assert_eq!(
            query_behavior_profile_ore_rate(&unavailable, 1.0_f32.to_bits()),
            Err(ControlResourceAccessError::TableUnavailable(
                MissionControlDeviceTableUnavailableReason::NoControlResource
            ))
        );
    }

    #[test]
    fn control_resource_queries_filter_current_tag_and_use_factory_getters() {
        let table =
            synthetic_control_device_table(MissionControlDeviceTableStatus::Available(vec![
                synthetic_effective_control_device(
                    9,
                    19,
                    2.0_f32.to_bits(),
                    Some(3.0_f32.to_bits()),
                    Some(0.5_f32.to_bits()),
                ),
                synthetic_effective_control_device(
                    19,
                    9,
                    100.0_f32.to_bits(),
                    Some(77.0_f32.to_bits()),
                    None,
                ),
                synthetic_effective_control_device(
                    15,
                    19,
                    4.0_f32.to_bits(),
                    Some(0.5_f32.to_bits()),
                    None,
                ),
                synthetic_effective_control_device(
                    19,
                    19,
                    1.0_f32.to_bits(),
                    Some(4.0_f32.to_bits()),
                    None,
                ),
            ]));

        assert_eq!(
            query_control_device_table_resource(&table, 1)
                .expect("selector 1")
                .map(f32::to_bits),
            Some(2.0_f32.to_bits())
        );
        assert_eq!(
            query_control_device_table_resource(&table, 2)
                .expect("selector 2")
                .map(f32::to_bits),
            Some(6.0_f32.to_bits())
        );
        assert_eq!(
            query_control_device_table_resource(&table, 3),
            Err(ControlResourceAccessError::UnsupportedSelector(3))
        );
    }

    #[test]
    fn control_resource_selector_15_uses_last_cached_factories_and_current_fields() {
        let mut first_class9 = synthetic_effective_control_device(
            9,
            19,
            90.0_f32.to_bits(),
            Some(f32::INFINITY.to_bits()),
            Some(9.0_f32.to_bits()),
        );
        let mut first_class21 = synthetic_effective_control_device(
            21,
            19,
            90.0_f32.to_bits(),
            Some(f32::INFINITY.to_bits()),
            None,
        );
        let mut class9 = synthetic_effective_control_device(
            9,
            5,
            99.0_f32.to_bits(),
            Some(f32::NAN.to_bits()),
            Some(99.0_f32.to_bits()),
        );
        let mut class21 = synthetic_effective_control_device(
            21,
            26,
            90.0_f32.to_bits(),
            Some(f32::INFINITY.to_bits()),
            None,
        );
        first_class9.native_word_50_bits = Some(0);
        first_class21.native_word_50_bits = Some(0);
        class9.native_word_50_bits = Some(0);
        class21.native_word_50_bits = Some(0);
        class9.key = u32::MAX;
        class21.key = u32::MAX;
        class9.coefficient_bits.as_mut().unwrap()[0] = 3.0_f32.to_bits();
        class9.class9_selector0_scale_bits = Some(4.0_f32.to_bits());
        class21.coefficient_bits.as_mut().unwrap()[..6].copy_from_slice(&[
            1.0_f32.to_bits(),
            2.0_f32.to_bits(),
            3.0_f32.to_bits(),
            4.0_f32.to_bits(),
            5.0_f32.to_bits(),
            6.0_f32.to_bits(),
        ]);

        let table = synthetic_control_device_table_with_providers(
            MissionControlDeviceTableStatus::Available(vec![
                first_class9,
                first_class21,
                class9,
                class21,
            ]),
            MissionControlNodeProviderTableStatus::Unavailable(
                MissionControlNodeProviderTableUnavailableReason::MissingNodeData {
                    unit_component_index: 0,
                    source: None,
                },
            ),
        );

        assert_eq!(
            query_control_device_table_resource(&table, 15)
                .expect("selector 15 uses current cached getter values")
                .map(f32::to_bits),
            Some(252.0_f32.to_bits())
        );
    }

    #[test]
    fn control_resource_selector_15_preserves_descending_binary32_accumulation() {
        let mut class9 = synthetic_effective_control_device(
            9,
            19,
            1.0_f32.to_bits(),
            None,
            Some(1.0_f32.to_bits()),
        );
        let mut class21 = synthetic_effective_control_device(21, 19, 0, None, None);
        class9.coefficient_bits.as_mut().unwrap()[0] = 1.0_f32.to_bits();
        class21.coefficient_bits.as_mut().unwrap()[..6].copy_from_slice(&[
            0.0_f32.to_bits(),
            0.0_f32.to_bits(),
            0.0_f32.to_bits(),
            (-16_777_216.0_f32).to_bits(),
            16_777_216.0_f32.to_bits(),
            1.0_f32.to_bits(),
        ]);
        let forward = class21.coefficient_bits.unwrap()[..6]
            .iter()
            .map(|bits| f32::from_bits(*bits))
            .fold(0.0_f32, |sum, value| sum + value);
        assert_eq!(forward.to_bits(), 1.0_f32.to_bits());

        let table =
            synthetic_control_device_table(MissionControlDeviceTableStatus::Available(vec![
                class9.clone(),
                class21.clone(),
            ]));
        assert_eq!(
            query_control_device_table_resource(&table, 15)
                .expect("descending native order")
                .map(f32::to_bits),
            Some(0.0_f32.to_bits())
        );

        class21.coefficient_bits.as_mut().unwrap()[..6].fill((-0.0_f32).to_bits());
        let negative_zero =
            synthetic_control_device_table(MissionControlDeviceTableStatus::Available(vec![
                class9, class21,
            ]));
        assert_eq!(
            query_control_device_table_resource(&negative_zero, 15)
                .expect("negative zero is retained")
                .map(f32::to_bits),
            Some((-0.0_f32).to_bits())
        );
    }

    #[test]
    fn control_resource_selector_15_returns_no_result_without_both_cached_factories() {
        let empty =
            synthetic_control_device_table(MissionControlDeviceTableStatus::Available(Vec::new()));
        assert_eq!(query_control_device_table_resource(&empty, 15), Ok(None));

        let class9_only =
            synthetic_control_device_table(MissionControlDeviceTableStatus::Available(vec![
                synthetic_effective_control_device(9, 35, 1, None, None),
            ]));
        assert_eq!(
            query_control_device_table_resource(&class9_only, 15),
            Ok(None)
        );

        let mut class21 = synthetic_effective_control_device(21, 35, 1, None, None);
        class21.coefficient_bits = None;
        let class21_only =
            synthetic_control_device_table(MissionControlDeviceTableStatus::Available(vec![
                class21,
            ]));
        assert_eq!(
            query_control_device_table_resource(&class21_only, 15),
            Ok(None)
        );
    }

    #[test]
    fn control_resource_selector_15_reports_missing_and_unsupported_inputs() {
        let mut class9 = synthetic_effective_control_device(
            9,
            19,
            1.0_f32.to_bits(),
            None,
            Some(1.0_f32.to_bits()),
        );
        let mut class21 = synthetic_effective_control_device(21, 19, 1.0_f32.to_bits(), None, None);
        class21.coefficient_bits = None;
        let missing_coefficients =
            synthetic_control_device_table(MissionControlDeviceTableStatus::Available(vec![
                class9.clone(),
                class21.clone(),
            ]));
        assert_eq!(
            query_control_device_table_resource(&missing_coefficients, 15),
            Err(ControlResourceAccessError::UnsupportedField {
                factory_tag: 21,
                field: "coefficient table",
            })
        );

        class21.coefficient_bits = Some([1.0_f32.to_bits(); 16]);
        class9.coefficient_bits = None;
        let missing_class9_coefficient =
            synthetic_control_device_table(MissionControlDeviceTableStatus::Available(vec![
                class9.clone(),
                class21.clone(),
            ]));
        assert_eq!(
            query_control_device_table_resource(&missing_class9_coefficient, 15),
            Err(ControlResourceAccessError::UnsupportedField {
                factory_tag: 9,
                field: "coefficient",
            })
        );

        class9.coefficient_bits = Some([1.0_f32.to_bits(); 16]);
        class9.class9_selector0_scale_bits = None;
        let missing_scale =
            synthetic_control_device_table(MissionControlDeviceTableStatus::Available(vec![
                class9.clone(),
                class21.clone(),
            ]));
        assert_eq!(
            query_control_device_table_resource(&missing_scale, 15),
            Err(ControlResourceAccessError::UnsupportedField {
                factory_tag: 9,
                field: "class-9 selector-0 scale",
            })
        );

        class9.class9_selector0_scale_bits = Some(1.0_f32.to_bits());
        class21.coefficient_bits.as_mut().unwrap()[5] = f32::INFINITY.to_bits();
        let nonfinite =
            synthetic_control_device_table(MissionControlDeviceTableStatus::Available(vec![
                class9.clone(),
                class21.clone(),
            ]));
        assert_eq!(
            query_control_device_table_resource(&nonfinite, 15),
            Err(ControlResourceAccessError::NonFiniteValue {
                factory_tag: 21,
                field: "coefficient",
            })
        );

        class21.coefficient_bits.as_mut().unwrap()[5] = 1;
        let subnormal =
            synthetic_control_device_table(MissionControlDeviceTableStatus::Available(vec![
                class9.clone(),
                class21.clone(),
            ]));
        assert_eq!(
            query_control_device_table_resource(&subnormal, 15),
            Err(ControlResourceAccessError::SubnormalValue {
                factory_tag: 21,
                field: "coefficient",
            })
        );

        class21.coefficient_bits.as_mut().unwrap()[5] = f32::MAX.to_bits();
        class21.coefficient_bits.as_mut().unwrap()[4] = f32::MAX.to_bits();
        let overflowing_sum =
            synthetic_control_device_table(MissionControlDeviceTableStatus::Available(vec![
                class9, class21,
            ]));
        assert_eq!(
            query_control_device_table_resource(&overflowing_sum, 15),
            Err(ControlResourceAccessError::UnsupportedFloatRange {
                factory_tag: Some(21),
                field: "sum",
            })
        );
    }

    #[test]
    fn control_resource_setter_updates_matching_rows_atomically_and_round_trips() {
        let mut table =
            synthetic_control_device_table(MissionControlDeviceTableStatus::Available(vec![
                synthetic_effective_control_device(
                    9,
                    19,
                    2.0_f32.to_bits(),
                    Some(3.0_f32.to_bits()),
                    Some(0.5_f32.to_bits()),
                ),
                synthetic_effective_control_device(
                    19,
                    9,
                    100.0_f32.to_bits(),
                    Some(77.0_f32.to_bits()),
                    None,
                ),
                synthetic_effective_control_device(
                    15,
                    19,
                    4.0_f32.to_bits(),
                    Some(0.5_f32.to_bits()),
                    None,
                ),
                synthetic_effective_control_device(
                    19,
                    19,
                    1.0_f32.to_bits(),
                    Some(4.0_f32.to_bits()),
                    None,
                ),
            ]));

        set_control_device_table_multiplier(&mut table, 7.5).expect("setter 1");
        let MissionControlDeviceTableStatus::Available(entries) = &table.status else {
            panic!("synthetic table is available");
        };
        assert_eq!(
            entries
                .iter()
                .map(|entry| entry.multiplier_bits)
                .collect::<Vec<_>>(),
            [
                Some(7.5_f32.to_bits()),
                Some(77.0_f32.to_bits()),
                Some(7.5_f32.to_bits()),
                Some(7.5_f32.to_bits())
            ]
        );
        assert_eq!(
            entries[0].class9_selector0_scale_bits,
            Some(0.5_f32.to_bits())
        );
        assert_eq!(
            query_control_device_table_resource(&table, 1)
                .expect("updated selector 1")
                .map(f32::to_bits),
            Some(8.75_f32.to_bits())
        );

        let mut unsupported =
            synthetic_control_device_table(MissionControlDeviceTableStatus::Available(vec![
                synthetic_effective_control_device(
                    19,
                    19,
                    2.0_f32.to_bits(),
                    Some(1.0_f32.to_bits()),
                    None,
                ),
                synthetic_effective_control_device(12, 19, 1.0_f32.to_bits(), None, None),
            ]));
        assert_eq!(
            set_control_device_table_multiplier(&mut unsupported, 2.0),
            Err(ControlResourceAccessError::UnsupportedFactoryTag { factory_tag: 12 })
        );
        let MissionControlDeviceTableStatus::Available(entries) = &unsupported.status else {
            panic!("synthetic table is available");
        };
        assert_eq!(entries[0].multiplier_bits, Some(1.0_f32.to_bits()));
    }

    #[test]
    fn control_resource_queries_preserve_native_no_result_and_negative_rules() {
        let empty =
            synthetic_control_device_table(MissionControlDeviceTableStatus::Available(Vec::new()));
        assert_eq!(query_control_device_table_resource(&empty, 1), Ok(None));
        assert_eq!(query_control_device_table_resource(&empty, 2), Ok(None));
        assert!(set_control_device_table_multiplier(&mut empty.clone(), f32::NAN).is_ok());

        let zero_denominator =
            synthetic_control_device_table(MissionControlDeviceTableStatus::Available(vec![
                synthetic_effective_control_device(
                    19,
                    19,
                    0.0_f32.to_bits(),
                    Some(2.0_f32.to_bits()),
                    None,
                ),
            ]));
        assert_eq!(
            query_control_device_table_resource(&zero_denominator, 1),
            Ok(None)
        );
        assert_eq!(
            query_control_device_table_resource(&zero_denominator, 2),
            Ok(None)
        );

        let nonmatching =
            synthetic_control_device_table(MissionControlDeviceTableStatus::Available(vec![
                synthetic_effective_control_device(
                    19,
                    9,
                    4.0_f32.to_bits(),
                    Some(2.0_f32.to_bits()),
                    None,
                ),
            ]));
        assert_eq!(
            query_control_device_table_resource(&nonmatching, 1),
            Ok(None)
        );

        let no_multiplier =
            synthetic_control_device_table(MissionControlDeviceTableStatus::Available(vec![
                synthetic_effective_control_device(19, 19, 2.0_f32.to_bits(), None, None),
            ]));
        assert_eq!(
            query_control_device_table_resource(&no_multiplier, 2)
                .expect("selector 2 does not read multiplier")
                .map(f32::to_bits),
            Some(2.0_f32.to_bits())
        );

        let negative =
            synthetic_control_device_table(MissionControlDeviceTableStatus::Available(vec![
                synthetic_effective_control_device(19, 19, (-1.0_f32).to_bits(), None, None),
            ]));
        assert_eq!(
            query_control_device_table_resource(&negative, 1)
                .expect("negative selector 1")
                .map(f32::to_bits),
            Some(1.0_f32.to_bits())
        );
        assert_eq!(
            query_control_device_table_resource(&negative, 2)
                .expect("negative selector 2")
                .map(f32::to_bits),
            Some((-1.0_f32).to_bits())
        );

        let rounded =
            synthetic_control_device_table(MissionControlDeviceTableStatus::Available(vec![
                synthetic_effective_control_device(
                    19,
                    19,
                    1.0_f32.to_bits(),
                    Some(16_777_216.0_f32.to_bits()),
                    None,
                ),
                synthetic_effective_control_device(
                    19,
                    19,
                    1.0_f32.to_bits(),
                    Some(1.0_f32.to_bits()),
                    None,
                ),
                synthetic_effective_control_device(
                    19,
                    19,
                    1.0_f32.to_bits(),
                    Some((-16_777_216.0_f32).to_bits()),
                    None,
                ),
            ]));
        assert_eq!(
            query_control_device_table_resource(&rounded, 1)
                .expect("rounded selector 1")
                .map(f32::to_bits),
            Some(0.0_f32.to_bits())
        );

        let mut replaceable =
            synthetic_control_device_table(MissionControlDeviceTableStatus::Available(vec![
                synthetic_effective_control_device(
                    19,
                    19,
                    1.0_f32.to_bits(),
                    Some(f32::INFINITY.to_bits()),
                    None,
                ),
            ]));
        set_control_device_table_multiplier(&mut replaceable, 2.0)
            .expect("setter does not read the old multiplier");
        let MissionControlDeviceTableStatus::Available(entries) = &replaceable.status else {
            panic!("synthetic table is available");
        };
        assert_eq!(entries[0].multiplier_bits, Some(2.0_f32.to_bits()));
    }

    #[test]
    fn control_resource_access_reports_unavailable_and_nonfinite_inputs() {
        let unavailable =
            synthetic_control_device_table(MissionControlDeviceTableStatus::Unavailable(
                MissionControlDeviceTableUnavailableReason::NoControlResource,
            ));
        assert_eq!(
            query_control_device_table_resource(&unavailable, 1),
            Err(ControlResourceAccessError::TableUnavailable(
                MissionControlDeviceTableUnavailableReason::NoControlResource
            ))
        );

        let nonfinite =
            synthetic_control_device_table(MissionControlDeviceTableStatus::Available(vec![
                synthetic_effective_control_device(
                    19,
                    19,
                    f32::INFINITY.to_bits(),
                    Some(1.0_f32.to_bits()),
                    None,
                ),
            ]));
        assert!(matches!(
            query_control_device_table_resource(&nonfinite, 1),
            Err(ControlResourceAccessError::NonFiniteValue {
                factory_tag: 19,
                field: "coefficient"
            })
        ));

        let subnormal =
            synthetic_control_device_table(MissionControlDeviceTableStatus::Available(vec![
                synthetic_effective_control_device(19, 19, 1, Some(1.0_f32.to_bits()), None),
            ]));
        assert!(matches!(
            query_control_device_table_resource(&subnormal, 2),
            Err(ControlResourceAccessError::SubnormalValue {
                factory_tag: 19,
                field: "coefficient"
            })
        ));

        let mut finite =
            synthetic_control_device_table(MissionControlDeviceTableStatus::Available(vec![
                synthetic_effective_control_device(
                    19,
                    19,
                    1.0_f32.to_bits(),
                    Some(1.0_f32.to_bits()),
                    None,
                ),
            ]));
        assert!(matches!(
            set_control_device_table_multiplier(&mut finite, f32::INFINITY),
            Err(ControlResourceAccessError::NonFiniteValue {
                factory_tag: 19,
                field: "multiplier"
            })
        ));

        let underflowing_product =
            synthetic_control_device_table(MissionControlDeviceTableStatus::Available(vec![
                synthetic_effective_control_device(
                    19,
                    19,
                    f32::MIN_POSITIVE.to_bits(),
                    Some(f32::MIN_POSITIVE.to_bits()),
                    None,
                ),
            ]));
        assert!(matches!(
            query_control_device_table_resource(&underflowing_product, 1),
            Err(ControlResourceAccessError::UnsupportedFloatRange {
                factory_tag: Some(19),
                field: "weighted value"
            })
        ));

        let underflowing_ratio =
            synthetic_control_device_table(MissionControlDeviceTableStatus::Available(vec![
                synthetic_effective_control_device(
                    19,
                    19,
                    f32::MIN_POSITIVE.to_bits(),
                    Some(1.0_f32.to_bits()),
                    None,
                ),
                synthetic_effective_control_device(
                    19,
                    19,
                    f32::MAX.to_bits(),
                    Some(0.0_f32.to_bits()),
                    None,
                ),
            ]));
        assert!(matches!(
            query_control_device_table_resource(&underflowing_ratio, 1),
            Err(ControlResourceAccessError::UnsupportedFloatRange {
                factory_tag: None,
                field: "ratio"
            })
        ));

        let overflowing_sum =
            synthetic_control_device_table(MissionControlDeviceTableStatus::Available(vec![
                synthetic_effective_control_device(19, 19, f32::MAX.to_bits(), None, None),
                synthetic_effective_control_device(19, 19, f32::MAX.to_bits(), None, None),
            ]));
        assert!(matches!(
            query_control_device_table_resource(&overflowing_sum, 2),
            Err(ControlResourceAccessError::UnsupportedFloatRange {
                factory_tag: Some(19),
                field: "sum"
            })
        ));
    }

    #[test]
    fn control_resource_api_checks_live_world_handle_before_loaded_state() {
        let mut engine = create(EngineServices::default()).expect("engine");
        let handle = construct_object(
            &mut engine.world,
            ObjectDraft {
                original_id: Some(OriginalObjectId(4)),
            },
        )
        .expect("live world object");
        assert_eq!(
            query_loaded_mission_control_resource(&engine, handle, 1),
            Err(ControlResourceAccessError::MissionUnavailable)
        );
        assert_eq!(
            query_loaded_mission_control_device_selector(&engine, handle, 0, 0xe00),
            Err(ControlResourceAccessError::MissionUnavailable)
        );
        assert_eq!(
            set_loaded_mission_control_device_selector(&mut engine, handle, 0, 0x500, 0.25),
            Err(ControlResourceAccessError::MissionUnavailable)
        );
        assert_eq!(
            query_loaded_mission_behavior_resource(&engine, handle, 0x1005),
            Err(ControlResourceAccessError::MissionUnavailable)
        );

        assert_eq!(
            apply_loaded_mission_control_node_delta(&mut engine, handle, 1, -1.0),
            Err(ControlResourceAccessError::MissionUnavailable)
        );
        assert_eq!(
            distribute_loaded_mission_control_provider_amount(
                &mut engine,
                handle,
                -1.0,
                ControlNodeDistributionMode::Proportional,
                false,
            ),
            Err(ControlResourceAccessError::MissionUnavailable)
        );
        assert_eq!(
            advance_loaded_mission_control_budget(&mut engine, handle, 0.5),
            Err(ControlResourceAccessError::MissionUnavailable)
        );

        assert_eq!(
            update_loaded_mission_control_node_stage(&mut engine, handle, 1, false),
            Err(ControlResourceAccessError::MissionUnavailable)
        );
        assert_eq!(
            propagate_loaded_mission_control_node_stage(&mut engine, handle, 1, false),
            Err(ControlResourceAccessError::MissionUnavailable)
        );

        let stale = ObjectHandle {
            generation: handle.generation.wrapping_add(1),
            slot: handle.slot,
        };
        let invalid = ObjectHandle {
            generation: 0,
            slot: u32::MAX,
        };
        assert_eq!(
            distribute_loaded_mission_control_provider_amount(
                &mut engine,
                invalid,
                -1.0,
                ControlNodeDistributionMode::Proportional,
                false,
            ),
            Err(ControlResourceAccessError::World(
                fparkan_world::WorldError::InvalidHandle
            ))
        );
        assert_eq!(
            advance_loaded_mission_control_budget(&mut engine, invalid, 0.5),
            Err(ControlResourceAccessError::World(
                fparkan_world::WorldError::InvalidHandle
            ))
        );
        assert_eq!(
            set_loaded_mission_control_device_selector(&mut engine, invalid, 0, 0x500, 0.25),
            Err(ControlResourceAccessError::World(
                fparkan_world::WorldError::InvalidHandle
            ))
        );
        assert_eq!(
            query_loaded_mission_control_resource(&engine, stale, 1),
            Err(ControlResourceAccessError::World(
                fparkan_world::WorldError::StaleHandle
            ))
        );
        assert_eq!(
            advance_loaded_mission_control_budget(&mut engine, stale, 0.5),
            Err(ControlResourceAccessError::World(
                fparkan_world::WorldError::StaleHandle
            ))
        );
        assert_eq!(
            query_loaded_mission_control_device_selector(&engine, stale, 0, 0xe00),
            Err(ControlResourceAccessError::World(
                fparkan_world::WorldError::StaleHandle
            ))
        );
        assert_eq!(
            set_loaded_mission_control_device_selector(&mut engine, stale, 0, 0x500, 0.25),
            Err(ControlResourceAccessError::World(
                fparkan_world::WorldError::StaleHandle
            ))
        );
        assert_eq!(
            query_loaded_mission_behavior_resource(&engine, stale, 0x1005),
            Err(ControlResourceAccessError::World(
                fparkan_world::WorldError::StaleHandle
            ))
        );
        assert_eq!(
            set_loaded_mission_control_multiplier(&mut engine, stale, 2.0),
            Err(ControlResourceAccessError::World(
                fparkan_world::WorldError::StaleHandle
            ))
        );

        assert_eq!(
            apply_loaded_mission_control_node_delta(&mut engine, stale, 1, -1.0),
            Err(ControlResourceAccessError::World(
                fparkan_world::WorldError::StaleHandle
            ))
        );
        assert_eq!(
            distribute_loaded_mission_control_provider_amount(
                &mut engine,
                stale,
                -1.0,
                ControlNodeDistributionMode::Proportional,
                false,
            ),
            Err(ControlResourceAccessError::World(
                fparkan_world::WorldError::StaleHandle
            ))
        );

        assert_eq!(
            update_loaded_mission_control_node_stage(&mut engine, stale, 1, false),
            Err(ControlResourceAccessError::World(
                fparkan_world::WorldError::StaleHandle
            ))
        );
        assert_eq!(
            propagate_loaded_mission_control_node_stage(&mut engine, stale, 1, false),
            Err(ControlResourceAccessError::World(
                fparkan_world::WorldError::StaleHandle
            ))
        );

        fparkan_world::request_delete(&mut engine.world, handle).expect("delete object");
        assert_eq!(
            update_loaded_mission_control_node_stage(&mut engine, handle, 1, false),
            Err(ControlResourceAccessError::World(
                fparkan_world::WorldError::StaleHandle
            ))
        );
        assert_eq!(
            propagate_loaded_mission_control_node_stage(&mut engine, handle, 1, false),
            Err(ControlResourceAccessError::World(
                fparkan_world::WorldError::StaleHandle
            ))
        );

        assert_eq!(
            apply_loaded_mission_control_node_delta(&mut engine, handle, 1, -1.0),
            Err(ControlResourceAccessError::World(
                fparkan_world::WorldError::StaleHandle
            ))
        );

        assert_eq!(
            query_loaded_mission_control_resource(&engine, handle, 1),
            Err(ControlResourceAccessError::World(
                fparkan_world::WorldError::StaleHandle
            ))
        );
        assert_eq!(
            advance_loaded_mission_control_budget(&mut engine, handle, 0.5),
            Err(ControlResourceAccessError::World(
                fparkan_world::WorldError::StaleHandle
            ))
        );
        assert_eq!(
            query_loaded_mission_control_device_selector(&engine, handle, 0, 0xe00),
            Err(ControlResourceAccessError::World(
                fparkan_world::WorldError::StaleHandle
            ))
        );
        assert_eq!(
            query_loaded_mission_behavior_resource(&engine, handle, 0x1005),
            Err(ControlResourceAccessError::World(
                fparkan_world::WorldError::StaleHandle
            ))
        );
    }

    #[test]
    fn control_node_delta_matches_native_publication_and_live_resource_queries() {
        let mut root = synthetic_node_provider_row(0, 0, 1.0_f32.to_bits());
        root.current_amount_bits = 0;
        let mut row = synthetic_node_provider_row(0, 1, 0.4_f32.to_bits());
        row.current_amount_bits = 40.0_f32.to_bits();
        row.processed_amount_bits = 40.0_f32.to_bits();
        row.current_flags = Some(0);
        row.mesh_state = Some(MissionControlNodeMeshState {
            type1_value_bits: 1.0_f32.to_bits(),
            visible_stage: 77,
        });
        let mut device = synthetic_effective_control_device(
            26,
            26,
            2.0_f32.to_bits(),
            Some(3.0_f32.to_bits()),
            None,
        );
        device.key = 1;
        let mut table = synthetic_control_device_table_with_providers(
            MissionControlDeviceTableStatus::Available(vec![device]),
            MissionControlNodeProviderTableStatus::Available(vec![root, row]),
        );
        assert_eq!(table.node_provider_amount_bits, Some(40.0_f32.to_bits()));
        for (delta, amount, ratio, exhausted) in [
            (20.0, 60.0_f32, 0.6_f32, false),
            (-10.0, 50.0, 0.5, false),
            (1000.0, 100.0, 1.0, false),
            (-200.0, 0.0, 0.0, true),
            (10.0, 10.0, 0.1, false),
        ] {
            let publication = apply_control_node_delta(&mut table, 1, delta)
                .unwrap()
                .unwrap();
            assert_eq!(publication.key, 1);
            assert_eq!(publication.type1_value_bits, ratio.to_bits());
            if amount == 100.0 {
                let before = table.clone();
                assert!(apply_control_node_delta(&mut table, 1, 1.0)
                    .unwrap()
                    .is_none());
                assert_eq!(table, before);
            }
            assert_eq!(table.node_provider_amount_bits, Some(amount.to_bits()));
            assert!(table.node_provider_dirty);
            let MissionControlNodeProviderTableStatus::Available(rows) =
                &table.node_provider_status
            else {
                panic!()
            };
            assert_eq!(rows[1].current_amount_bits, amount.to_bits());
            assert_eq!(rows[1].processed_amount_bits, 40.0_f32.to_bits());
            assert_eq!(
                rows[1].mesh_state,
                Some(MissionControlNodeMeshState {
                    type1_value_bits: ratio.to_bits(),
                    visible_stage: 77
                })
            );
            assert_eq!(rows[1].initial_amount_bits, 100.0_f32.to_bits());
            assert_eq!(rows[1].current_flags.unwrap() & 0x10 != 0, exhausted);
            let resource = (ratio * 2.0) * 3.0;
            assert_eq!(
                query_control_device_table_selector(&table, 0, 0xe00)
                    .unwrap()
                    .unwrap()
                    .to_bits(),
                resource.to_bits()
            );
            assert_eq!(
                query_behavior_profile_ore_rate(&table, 5.0_f32.to_bits())
                    .unwrap()
                    .to_bits(),
                (resource * 5.0).to_bits()
            );
        }
        let before = table.clone();
        for delta in [f32::NAN, f32::INFINITY, f32::MIN_POSITIVE / 2.0] {
            assert!(apply_control_node_delta(&mut table, 1, delta).is_err());
            assert_eq!(table, before);
        }
        assert!(matches!(
            apply_control_node_delta(&mut table, 2, 1.0),
            Err(ControlResourceAccessError::NodeProviderKeyOutOfRange {
                key: 2,
                row_count: 2
            })
        ));
        assert_eq!(table, before);
        let MissionControlNodeProviderTableStatus::Available(rows) =
            &mut table.node_provider_status
        else {
            panic!()
        };
        rows[1].current_flags = None;
        let before = table.clone();
        assert!(matches!(
            apply_control_node_delta(&mut table, 1, 1.0),
            Err(ControlResourceAccessError::UnsupportedField {
                field: "provider flags",
                ..
            })
        ));
        assert_eq!(table, before);
        let MissionControlNodeProviderTableStatus::Available(rows) =
            &mut table.node_provider_status
        else {
            panic!()
        };
        rows[1].current_flags = Some(1);
        let total = table.node_provider_amount_bits.take();
        let before = table.clone();
        assert!(matches!(
            apply_control_node_delta(&mut table, 1, 1.0),
            Err(ControlResourceAccessError::UnsupportedField {
                field: "provider aggregate",
                ..
            })
        ));
        assert_eq!(table, before);
        table.node_provider_amount_bits = total;
        let MissionControlNodeProviderTableStatus::Available(rows) =
            &mut table.node_provider_status
        else {
            panic!()
        };
        let mesh = rows[1].mesh_state.take();
        let before = table.clone();
        assert!(matches!(
            apply_control_node_delta(&mut table, 1, 1.0),
            Err(ControlResourceAccessError::UnsupportedField {
                field: "model node state",
                ..
            })
        ));
        assert_eq!(table, before);
        let MissionControlNodeProviderTableStatus::Available(rows) =
            &mut table.node_provider_status
        else {
            panic!()
        };
        rows[1].mesh_state = mesh;
        let before = table.clone();
        assert_eq!(
            apply_control_node_delta(&mut table, 1, -100.0),
            Err(ControlResourceAccessError::UnsupportedNodeLifecycle { key: 1 })
        );
        assert_eq!(table, before);
        assert!(apply_control_node_delta(&mut table, 1, 0.0)
            .unwrap()
            .is_none());
        assert_eq!(table, before);
        let total = table.node_provider_amount_bits;
        let MissionControlNodeProviderTableStatus::Available(rows) =
            &mut table.node_provider_status
        else {
            panic!()
        };
        rows[1].current_amount_bits = (-0.0_f32).to_bits();
        rows[1].current_type1_value_bits = 0.25_f32.to_bits();
        assert!(apply_control_node_delta(&mut table, 1, -1.0)
            .unwrap()
            .is_none());
        let MissionControlNodeProviderTableStatus::Available(rows) = &table.node_provider_status
        else {
            panic!()
        };
        assert_eq!(rows[1].current_amount_bits, 0);
        assert_eq!(rows[1].current_type1_value_bits, 0.25_f32.to_bits());
        assert_eq!(rows[1].current_flags, Some(1));
        assert_eq!(table.node_provider_amount_bits, total);
    }

    #[test]
    fn control_provider_distribution_matches_native_and_rolls_back_unsupported_updates() {
        let make_row = |index: usize, maximum: f32, amount: f32, flags: u32, parent: i32| {
            let ratio = amount / maximum;
            let mut row = synthetic_node_provider_row(0, index, ratio.to_bits());
            row.source_row.max_volume = maximum;
            row.initial_amount_bits = maximum.to_bits();
            row.current_amount_bits = amount.to_bits();
            row.processed_amount_bits = amount.to_bits();
            row.current_flags = Some(flags);
            row.initial_mesh_state = Some(MissionControlNodeInitialMeshState {
                parent_index: parent,
                flags,
                stage_count: 1,
            });
            row.mesh_state = Some(MissionControlNodeMeshState {
                type1_value_bits: ratio.to_bits(),
                visible_stage: 0,
            });
            row
        };

        let mut proportional = synthetic_control_device_table_with_providers(
            MissionControlDeviceTableStatus::Available(Vec::new()),
            MissionControlNodeProviderTableStatus::Available(vec![
                make_row(0, 30.0, 10.0, 0x02, -1),
                make_row(1, 60.0, 20.0, 0x02, -1),
                make_row(2, 50.0, 0.0, 0x02, -1),
            ]),
        );
        distribute_control_node_amount(
            &mut proportional,
            22.0,
            ControlNodeDistributionMode::Proportional,
            false,
        )
        .expect("native proportional distribution");
        let MissionControlNodeProviderTableStatus::Available(rows) =
            &proportional.node_provider_status
        else {
            panic!("provider rows should be available");
        };
        assert_eq!(
            rows.iter()
                .map(|row| f32::from_bits(row.current_amount_bits))
                .collect::<Vec<_>>(),
            [14.0, 28.0, 10.0]
        );
        assert_eq!(
            rows.iter()
                .map(|row| f32::from_bits(row.current_accumulated_delta_bits))
                .collect::<Vec<_>>(),
            [4.0, 8.0, 10.0]
        );
        assert_eq!(
            proportional.node_provider_amount_bits,
            Some(52.0_f32.to_bits())
        );

        let mut accumulated = synthetic_control_device_table_with_providers(
            MissionControlDeviceTableStatus::Available(Vec::new()),
            MissionControlNodeProviderTableStatus::Available(vec![make_row(
                0, 100.0, 40.0, 0x02, -1,
            )]),
        );
        let MissionControlNodeProviderTableStatus::Available(rows) =
            &mut accumulated.node_provider_status
        else {
            panic!("provider rows should be available");
        };
        rows[0].current_accumulated_delta_bits = 7.0_f32.to_bits();
        let _publication = apply_control_node_delta(&mut accumulated, 0, 10.0)
            .expect("single-node zero-flag update")
            .expect("amount changed");
        let MissionControlNodeProviderTableStatus::Available(rows) =
            &accumulated.node_provider_status
        else {
            panic!("provider rows should be available");
        };
        assert_eq!(rows[0].current_accumulated_delta_bits, 7.0_f32.to_bits());
        distribute_control_node_amount(
            &mut accumulated,
            10.0,
            ControlNodeDistributionMode::Proportional,
            false,
        )
        .expect("distribution adds to the existing accumulator");
        let MissionControlNodeProviderTableStatus::Available(rows) =
            &accumulated.node_provider_status
        else {
            panic!("provider rows should be available");
        };
        assert_eq!(rows[0].current_accumulated_delta_bits, 17.0_f32.to_bits());

        let mut sequential = synthetic_control_device_table_with_providers(
            MissionControlDeviceTableStatus::Available(Vec::new()),
            MissionControlNodeProviderTableStatus::Available(vec![
                make_row(0, 30.0, 10.0, 0x02, -1),
                make_row(1, 60.0, 20.0, 0x02, -1),
                make_row(2, 50.0, 30.0, 0x02, -1),
            ]),
        );
        distribute_control_node_amount(
            &mut sequential,
            -35.0,
            ControlNodeDistributionMode::Sequential,
            false,
        )
        .expect("native reverse sequential withdrawal");
        let MissionControlNodeProviderTableStatus::Available(rows) =
            &sequential.node_provider_status
        else {
            panic!("provider rows should be available");
        };
        assert_eq!(
            rows.iter()
                .map(|row| f32::from_bits(row.current_amount_bits))
                .collect::<Vec<_>>(),
            [10.0, 15.0, 0.0]
        );
        assert_eq!(
            rows.iter()
                .map(|row| f32::from_bits(row.current_accumulated_delta_bits))
                .collect::<Vec<_>>(),
            [0.0, -5.0, -30.0]
        );

        let mut rounded_capacity = synthetic_control_device_table_with_providers(
            MissionControlDeviceTableStatus::Available(Vec::new()),
            MissionControlNodeProviderTableStatus::Available(vec![
                make_row(0, 33_554_432.0, 16_777_216.0, 0x02, -1),
                make_row(1, 3.0, 2.0, 0x02, -1),
            ]),
        );
        distribute_control_node_amount(
            &mut rounded_capacity,
            33_554_432.0,
            ControlNodeDistributionMode::Sequential,
            false,
        )
        .expect("sequential mode carries the original request across rows");
        let MissionControlNodeProviderTableStatus::Available(rows) =
            &rounded_capacity.node_provider_status
        else {
            panic!("provider rows should be available");
        };
        assert_eq!(
            rows.iter()
                .map(|row| f32::from_bits(row.current_amount_bits))
                .collect::<Vec<_>>(),
            [33_554_432.0, 3.0]
        );
        assert_eq!(
            rows.iter()
                .map(|row| f32::from_bits(row.current_accumulated_delta_bits))
                .collect::<Vec<_>>(),
            [16_777_216.0, 1.0]
        );

        let mut rounded_aggregate = synthetic_control_device_table_with_providers(
            MissionControlDeviceTableStatus::Available(Vec::new()),
            MissionControlNodeProviderTableStatus::Available(vec![
                make_row(0, 33_554_432.0, 33_554_432.0, 0x02, -1),
                make_row(1, 3.0, 3.0, 0x02, -1),
            ]),
        );
        for _ in 0..3 {
            let _publication = apply_control_node_delta(&mut rounded_aggregate, 1, -1.0)
                .expect("direct amount update")
                .expect("row amount changed");
        }
        let _publication = apply_control_node_delta(&mut rounded_aggregate, 1, 3.0)
            .expect("direct refill")
            .expect("row amount changed");
        assert_eq!(
            rounded_aggregate.node_provider_maximum_amount_bits,
            Some(33_554_436.0_f32.to_bits())
        );
        assert_eq!(
            rounded_aggregate.node_provider_amount_bits,
            Some(33_554_440.0_f32.to_bits())
        );
        distribute_control_node_amount(
            &mut rounded_aggregate,
            1.0,
            ControlNodeDistributionMode::Proportional,
            true,
        )
        .expect("signed capacity after native aggregate rounding");
        let MissionControlNodeProviderTableStatus::Available(rows) =
            &rounded_aggregate.node_provider_status
        else {
            panic!("provider rows should be available");
        };
        assert_eq!(rows[0].current_amount_bits, 33_554_432.0_f32.to_bits());
        assert_eq!(rows[1].current_amount_bits, 3.0_f32.to_bits());
        assert_eq!(
            rounded_aggregate.node_provider_amount_bits,
            Some(33_554_440.0_f32.to_bits())
        );

        let mut rounding = synthetic_control_device_table_with_providers(
            MissionControlDeviceTableStatus::Available(Vec::new()),
            MissionControlNodeProviderTableStatus::Available(vec![
                make_row(0, 33_554_432.0, 16_777_216.0, 0x02, -1),
                make_row(1, 10.0, 2.0, 0x02, -1),
            ]),
        );
        distribute_control_node_amount(
            &mut rounding,
            -1.0,
            ControlNodeDistributionMode::Proportional,
            false,
        )
        .expect("native x87 cancellation rounding");
        let MissionControlNodeProviderTableStatus::Available(rows) = &rounding.node_provider_status
        else {
            panic!("provider rows should be available");
        };
        assert_eq!(rows[0].current_amount_bits, 16_777_214.0_f32.to_bits());
        assert_eq!(rows[0].current_accumulated_delta_bits, (-2.0_f32).to_bits());
        assert_eq!(rows[1].current_amount_bits, 0x3fff_fffe);
        assert_eq!(rows[1].current_accumulated_delta_bits, 0xb480_0000);
        assert_eq!(
            rounding.node_provider_amount_bits,
            Some(16_777_216.0_f32.to_bits())
        );

        let mut exhausted = synthetic_control_device_table_with_providers(
            MissionControlDeviceTableStatus::Available(Vec::new()),
            MissionControlNodeProviderTableStatus::Available(vec![
                make_row(0, 10.0, 9.0, 0x02, -1),
                make_row(1, 10.0, 0.0, 0x12, 0),
            ]),
        );
        let MissionControlNodeProviderTableStatus::Available(rows) =
            &mut exhausted.node_provider_status
        else {
            panic!("provider rows should be available");
        };
        rows[1].current_stage = 1;
        rows[1].mesh_state.as_mut().unwrap().visible_stage = 0;
        distribute_control_node_amount(
            &mut exhausted,
            10.0,
            ControlNodeDistributionMode::Sequential,
            false,
        )
        .expect("ordinary distribution skips an exhausted row");
        let before = exhausted.clone();
        assert_eq!(
            distribute_control_node_amount(
                &mut exhausted,
                10.0,
                ControlNodeDistributionMode::Sequential,
                true,
            ),
            Err(ControlResourceAccessError::UnsupportedNodeEffects { key: 1 })
        );
        assert_eq!(
            exhausted, before,
            "revival with an FX stage transition rolls back"
        );

        let mut lifecycle = synthetic_control_device_table_with_providers(
            MissionControlDeviceTableStatus::Available(Vec::new()),
            MissionControlNodeProviderTableStatus::Available(vec![
                make_row(0, 100.0, 20.0, 0x02, -1),
                make_row(1, 100.0, 40.0, 0x02, 0),
            ]),
        );
        let before = lifecycle.clone();
        assert_eq!(
            distribute_control_node_amount(
                &mut lifecycle,
                -80.0,
                ControlNodeDistributionMode::Sequential,
                false,
            ),
            Err(ControlResourceAccessError::UnsupportedNodeLifecycle { key: 0 })
        );
        assert_eq!(
            lifecycle, before,
            "root lifecycle failure rolls back earlier row updates"
        );

        for (accumulated_delta, overflow) in [(f32::NAN, false), (f32::MAX, true)] {
            let second_maximum = if overflow { f32::MAX } else { 100.0 };
            let second_amount = if overflow { 0.0 } else { 40.0 };
            let mut malformed = synthetic_control_device_table_with_providers(
                MissionControlDeviceTableStatus::Available(Vec::new()),
                MissionControlNodeProviderTableStatus::Available(vec![
                    make_row(0, 100.0, 20.0, 0x02, -1),
                    make_row(1, second_maximum, second_amount, 0x02, -1),
                ]),
            );
            let MissionControlNodeProviderTableStatus::Available(rows) =
                &mut malformed.node_provider_status
            else {
                panic!("provider rows should be available");
            };
            rows[1].current_accumulated_delta_bits = accumulated_delta.to_bits();
            let before = malformed.clone();
            let delta = if overflow { f32::MAX } else { 10.0 };
            let error = distribute_control_node_amount(
                &mut malformed,
                delta,
                ControlNodeDistributionMode::Proportional,
                false,
            )
            .expect_err("an invalid late-row accumulator must abort the transaction");
            if overflow {
                assert_eq!(
                    error,
                    ControlResourceAccessError::UnsupportedFloatRange {
                        factory_tag: Some(0),
                        field: "provider accumulated delta",
                    }
                );
            } else {
                assert_eq!(
                    error,
                    ControlResourceAccessError::NonFiniteValue {
                        factory_tag: 0,
                        field: "provider accumulated delta",
                    }
                );
            }
            assert_eq!(malformed, before);
        }

        let mut suspended = proportional.clone();
        suspended.node_provider_distribution_suspended = true;
        let before = suspended.clone();
        distribute_control_node_amount(
            &mut suspended,
            -1.0,
            ControlNodeDistributionMode::Proportional,
            false,
        )
        .expect("native distribution suspension is a no-op");
        assert_eq!(suspended, before);
    }

    #[test]
    fn control_node_stage_matches_native_inheritance_and_visible_sentinel() {
        let descriptors = [
            (-1, 0.25_f32, 4, 0x02),
            (0, 0.875, 5, 0x06),
            (0, 0.9, 2, 0x0a),
            (1, 0.1, 6, 0x0e),
            (-1, 0.1, 3, 0x02),
            (-1, 0.4, 3, 0x02),
            (-1, 0.5, 3, 0x02),
            (-1, 1.0, 3, 0x102),
            (-1, 0.0, 3, 0x02),
            (-1, 0.5, 2, 0x02),
            (-1, 0.75, 16_777_217, 0x02),
        ];
        let rows = descriptors
            .into_iter()
            .enumerate()
            .map(|(index, (parent_index, ratio, stage_count, flags))| {
                let mut row = synthetic_node_provider_row(0, index, ratio.to_bits());
                row.current_amount_bits = (index as f32 + 1.0).to_bits();
                row.processed_amount_bits = (90.0 + index as f32).to_bits();
                row.current_flags = Some(flags);
                row.current_stage = u32::from(index == 7);
                row.initial_mesh_state = Some(MissionControlNodeInitialMeshState {
                    parent_index,
                    flags,
                    stage_count,
                });
                row.mesh_state = Some(MissionControlNodeMeshState {
                    type1_value_bits: 0,
                    visible_stage: (-99_i32) as u32,
                });
                row
            })
            .collect();
        let mut table = synthetic_control_device_table_with_providers(
            MissionControlDeviceTableStatus::Available(Vec::new()),
            MissionControlNodeProviderTableStatus::Available(rows),
        );
        for key in [0_u32, 1, 2, 3, 4, 5, 6, 8, 9, 10] {
            assert!(update_control_node_stage(&mut table, key, false).unwrap());
        }
        let MissionControlNodeProviderTableStatus::Available(rows) = &table.node_provider_status
        else {
            panic!()
        };
        for (index, expected) in [3, 3, 2, 3, 2, 1, 1, 1, 3, 1, 4_194_304]
            .into_iter()
            .enumerate()
        {
            assert_eq!(rows[index].current_stage, expected);
            if index == 7 {
                continue;
            }
            assert_eq!(
                rows[index].processed_amount_bits,
                rows[index].current_amount_bits
            );
            assert_eq!(
                rows[index].mesh_state.unwrap().visible_stage,
                expected.min(descriptors[index].2 - 1)
            );
            assert_eq!(rows[index].mesh_state.unwrap().type1_value_bits, 0);
            assert_ne!(rows[index].current_flags.unwrap() & 0x200, 0);
        }
        assert_eq!(rows[1].current_type1_value_bits, 0.25_f32.to_bits());
        assert_eq!(rows[3].current_type1_value_bits, 0.25_f32.to_bits());
        let before = table.clone();
        assert_eq!(
            update_control_node_stage(&mut table, 7, false),
            Err(ControlResourceAccessError::UnsupportedNodeLifecycle { key: 7 })
        );
        assert_eq!(table, before);
        let MissionControlNodeProviderTableStatus::Available(rows) =
            &mut table.node_provider_status
        else {
            panic!()
        };
        rows[6].processed_amount_bits = 999.0_f32.to_bits();
        rows[6].mesh_state.as_mut().unwrap().visible_stage = 77;
        assert!(!update_control_node_stage(&mut table, 6, true).unwrap());
        let MissionControlNodeProviderTableStatus::Available(rows) = &table.node_provider_status
        else {
            panic!()
        };
        assert_eq!(rows[6].processed_amount_bits, rows[6].current_amount_bits);
        assert_eq!(rows[6].mesh_state.unwrap().visible_stage, 77);
        let MissionControlNodeProviderTableStatus::Available(rows) =
            &mut table.node_provider_status
        else {
            panic!()
        };
        rows[8].current_stage = 0;
        let before = table.clone();
        assert_eq!(
            update_control_node_stage(&mut table, 8, true),
            Err(ControlResourceAccessError::UnsupportedNodeEffects { key: 8 })
        );
        assert_eq!(table, before);
        let MissionControlNodeProviderTableStatus::Available(rows) =
            &mut table.node_provider_status
        else {
            panic!()
        };
        rows[8].current_flags = Some(0);
        let before = table.clone();
        assert_eq!(
            update_control_node_stage(&mut table, 8, false),
            Err(ControlResourceAccessError::UnsupportedNodeVisibility { key: 8 })
        );
        assert_eq!(table, before);
        let MissionControlNodeProviderTableStatus::Available(rows) =
            &mut table.node_provider_status
        else {
            panic!()
        };
        rows[1].initial_mesh_state.as_mut().unwrap().parent_index = -1;
        let before = table.clone();
        assert_eq!(
            update_control_node_stage(&mut table, 1, false),
            Err(ControlResourceAccessError::NodeProviderParentOutOfRange {
                key: 1,
                parent_index: -1,
                row_count: 11
            })
        );
        assert_eq!(table, before);
        let MissionControlNodeProviderTableStatus::Available(rows) =
            &mut table.node_provider_status
        else {
            panic!()
        };
        rows[1].initial_mesh_state.as_mut().unwrap().parent_index = 0;
        rows[1].current_stage = 0;
        rows[1].current_type1_value_bits = 0.875_f32.to_bits();
        rows[1].mesh_state = None;
        let before = table.clone();
        assert!(matches!(
            update_control_node_stage(&mut table, 1, false),
            Err(ControlResourceAccessError::UnsupportedField {
                field: "model node state",
                ..
            })
        ));
        assert_eq!(
            table, before,
            "failed inherited-stage update must not copy the parent ratio"
        );
        let MissionControlNodeProviderTableStatus::Available(rows) =
            &mut table.node_provider_status
        else {
            panic!()
        };
        rows[6].current_flags = Some(0x52);
        rows[6].initial_mesh_state = None;
        rows[6].processed_amount_bits = 999.0_f32.to_bits();
        let before = table.clone();
        assert!(!update_control_node_stage(&mut table, 6, false).unwrap());
        assert_eq!(
            table, before,
            "depleted protected node returns before reading metadata or processing amount"
        );
    }

    #[test]
    fn control_node_stage_descendants_follow_native_walk_and_rollback() {
        let make_rows = |parents: [i32; 5]| {
            parents
                .into_iter()
                .enumerate()
                .map(|(index, parent_index)| {
                    let flags = if index == 0 { 0xd2 } else { 2 };
                    let mut row = synthetic_node_provider_row(0, index, 1.0_f32.to_bits());
                    row.current_flags = Some(flags);
                    row.initial_mesh_state = Some(MissionControlNodeInitialMeshState {
                        parent_index,
                        flags,
                        stage_count: 2,
                    });
                    row.mesh_state = Some(MissionControlNodeMeshState {
                        type1_value_bits: 1.0_f32.to_bits(),
                        visible_stage: 0,
                    });
                    row
                })
                .collect::<Vec<_>>()
        };

        let mut rows = make_rows([-1, 0, 0, 1, 3]);
        rows[1].current_flags = Some(0x140);
        rows[1].initial_mesh_state.as_mut().unwrap().flags = 0x140;
        let mut table = synthetic_control_device_table_with_providers(
            MissionControlDeviceTableStatus::Available(Vec::new()),
            MissionControlNodeProviderTableStatus::Available(rows),
        );
        propagate_control_node_stage(&mut table, 0, false).unwrap();
        let MissionControlNodeProviderTableStatus::Available(rows) = &table.node_provider_status
        else {
            panic!()
        };
        assert_eq!(rows[0].current_flags, Some(0xd2));
        for index in [1, 3, 4, 2] {
            assert_eq!(rows[index].current_amount_bits, 0.0_f32.to_bits());
            assert_eq!(
                rows[index].current_flags,
                Some(if index == 1 { 0x150 } else { 0x92 })
            );
            assert_eq!(rows[index].processed_amount_bits, 100.0_f32.to_bits());
        }
        assert_eq!(table.node_provider_amount_bits, Some(100.0_f32.to_bits()));

        let mut rows = make_rows([-1, 0, 0, 1, 3]);
        rows[0].current_flags = Some(2);
        rows[0].current_type1_value_bits = 0.0_f32.to_bits();
        rows[1].current_flags = Some(0x82);
        rows[1].initial_mesh_state.as_mut().unwrap().flags = 0x82;
        let mut table = synthetic_control_device_table_with_providers(
            MissionControlDeviceTableStatus::Available(Vec::new()),
            MissionControlNodeProviderTableStatus::Available(rows),
        );
        propagate_control_node_stage(&mut table, 0, false).unwrap();
        let MissionControlNodeProviderTableStatus::Available(rows) = &table.node_provider_status
        else {
            panic!()
        };
        assert_eq!(rows[0].current_stage, 2);
        assert_eq!(rows[0].current_flags, Some(0x202));
        for index in [1, 3, 4, 2] {
            assert_eq!(rows[index].current_amount_bits, 0.0_f32.to_bits());
            assert_eq!(rows[index].current_stage, 2);
            assert_eq!(rows[index].current_flags, Some(0x312));
        }

        let mut rows = make_rows([-1, 0, 0, 1, 3]);
        rows[0].current_flags = Some(2);
        rows[0].current_stage = 1;
        rows[0].current_type1_value_bits = 0.5_f32.to_bits();
        rows[0].initial_mesh_state.as_mut().unwrap().stage_count = 2;
        rows[1].current_flags = Some(0x8a);
        rows[1].current_stage = 0;
        rows[1].current_type1_value_bits = 0.5_f32.to_bits();
        rows[1].initial_mesh_state.as_mut().unwrap().flags = 0x8a;
        rows[1].initial_mesh_state.as_mut().unwrap().stage_count = 2;
        rows[1].mesh_state.as_mut().unwrap().type1_value_bits = 0.5_f32.to_bits();
        let mut table = synthetic_control_device_table_with_providers(
            MissionControlDeviceTableStatus::Available(Vec::new()),
            MissionControlNodeProviderTableStatus::Available(rows),
        );
        let before = table.clone();
        assert_eq!(
            propagate_control_node_stage(&mut table, 0, true),
            Err(ControlResourceAccessError::UnsupportedNodeEffects { key: 1 })
        );
        assert_eq!(table, before);
        propagate_control_node_stage(&mut table, 0, false).unwrap();
        let MissionControlNodeProviderTableStatus::Available(rows) = &table.node_provider_status
        else {
            panic!()
        };
        assert_eq!(rows[1].current_flags, Some(0x20a));
        assert_eq!(rows[1].current_stage, 1);
        assert_eq!(rows[1].current_amount_bits, 100.0_f32.to_bits());
        let before = table.clone();
        assert_eq!(
            propagate_control_node_stage(&mut table, u32::MAX, false),
            Err(ControlResourceAccessError::NodeProviderKeyOutOfRange {
                key: u32::MAX,
                row_count: 5,
            })
        );
        assert_eq!(table, before);

        let mut rows = make_rows([-1, 0, 0, 1, 3]);
        rows[2].mesh_state = None;
        rows[4].current_flags = None;
        let mut table = synthetic_control_device_table_with_providers(
            MissionControlDeviceTableStatus::Available(Vec::new()),
            MissionControlNodeProviderTableStatus::Available(rows),
        );
        let before = table.clone();
        assert_eq!(
            propagate_control_node_stage(&mut table, 0, false),
            Err(ControlResourceAccessError::UnsupportedField {
                factory_tag: 0,
                field: "provider flags",
            })
        );
        assert_eq!(table, before);
    }

    #[test]
    fn common_factory_into_overrides_preserve_native_constructor_defaults() {
        const INTO: u32 = u32::from_le_bytes(*b"INTO");
        for (factory_tag, word_50) in [
            (2, 0),
            (3, 5),
            (4, 0x200),
            (5, 5),
            (6, 5),
            (8, 5),
            (9, 0x20),
            (10, 0x2000),
            (12, 5),
            (13, 5),
            (21, 5),
            (25, 5),
            (26, 5),
            (27, 0),
        ] {
            let mut root = synthetic_control_record(factory_tag, 2, 0x20, None);
            root.fixed_words[6] = u32::MAX;
            let mut replacement = synthetic_control_record(19, 99, 0x30, None);
            replacement.fixed_words[6] = u32::MAX;
            let status = synthetic_control_table(
                &[None, Some(INTO)],
                &[1, 1],
                &[1, 0],
                &[0, 0],
                &[1, 1],
                vec![
                    Some(synthetic_component_control(
                        0,
                        vec![root],
                        PreparedControlEffectSection::Parsed(Vec::new()),
                    )),
                    Some(synthetic_component_control(
                        1,
                        vec![replacement],
                        PreparedControlEffectSection::Parsed(Vec::new()),
                    )),
                ],
            );
            let MissionControlDeviceTableStatus::Available(devices) = status else {
                panic!("{status:?}")
            };
            assert_eq!(devices.len(), 1);
            let device = &devices[0];
            assert_eq!(
                (device.factory_tag, device.descriptor.tag, device.key),
                (factory_tag, 19, 2)
            );
            assert_eq!(device.multiplier_bits, Some(1.0_f32.to_bits()));
            assert_eq!(device.native_word_50_bits, Some(word_50));
            assert_eq!(device.coefficient_bits.unwrap()[0], 0x30);
            if factory_tag == 26 {
                assert_eq!(device.tag26_extra_rate_bits, Some(0));
            }
            if factory_tag == 9 {
                assert_eq!(device.class9_values_bits, Some([0x3f80_0000; 6]));
                assert_eq!(device.class9_deltas_bits, Some([0; 6]));
            }
        }
        for factory_tag in [1, 17, 30] {
            assert!(!control_factory_override_is_supported(factory_tag));
        }
    }

    #[test]
    fn control_factory_defaults_match_native_class_construction() {
        for (factory_tag, word_50) in [(9, 0x20), (12, 5), (13, 5), (25, 5), (34, 5)] {
            assert_eq!(
                native_control_factory_defaults(factory_tag),
                (Some(0x3f80_0000), Some(word_50))
            );
        }
        assert_eq!(
            native_control_factory_defaults(15),
            (Some(0x3f80_0000), Some(0))
        );
        assert_eq!(native_control_factory_byte_94(15), Some(0));
    }

    #[test]
    fn native_basement_mode_uses_unit_header_gate_not_builds_path() {
        assert_eq!(
            basement_draft(Some(UNIT_DAT_BAS_PLACEMENT_FLAG), 0).basement_placement_mode(),
            Some(BasementPlacementMode::FlattenInnerAndAdjustRoot)
        );
        assert_eq!(
            basement_draft(Some(UNIT_DAT_BAS_PLACEMENT_FLAG), 1).basement_placement_mode(),
            Some(BasementPlacementMode::PreserveAuthoredInnerHeight)
        );
        assert_eq!(basement_draft(Some(0), 0).basement_placement_mode(), None);
        assert_eq!(basement_draft(None, 1).basement_placement_mode(), None);
    }

    #[test]
    fn native_basement_delta_adjusts_only_flattened_root_once() {
        let flatten = basement_draft(Some(UNIT_DAT_BAS_PLACEMENT_FLAG), 0);
        let root = flatten.root_position_with_basement_delta(3.25);
        assert_eq!(root, [12.0, 34.0, 96.75]);
        // A component remains local to the root; it receives the root shift
        // through composition instead of applying the delta itself.
        let child_local_z = 8.0;
        assert_eq!(root[2] + child_local_z, 104.75);

        let preserve = basement_draft(Some(UNIT_DAT_BAS_PLACEMENT_FLAG), 0x40);
        assert_eq!(
            preserve.root_position_with_basement_delta(3.25),
            preserve.position
        );
        let no_gate = basement_draft(Some(0), 0);
        assert_eq!(
            no_gate.root_position_with_basement_delta(3.25),
            no_gate.position
        );
    }

    #[test]
    fn behavior_selector_requires_an_exact_visible_clan_slot() {
        let sparse_slots = [1, 63];
        assert_eq!(behavior_clan_for_selector(1, 64, &sparse_slots), Some(1));
        assert_eq!(behavior_clan_for_selector(63, 64, &[63]), Some(63));
        assert_eq!(behavior_clan_for_selector(0, 64, &[1, 63]), None);
        assert_eq!(behavior_clan_for_selector(64, 65, &[64]), None);
        assert_eq!(behavior_clan_for_selector(0xfffe, 65_535, &[0xfffe]), None);
        assert_eq!(behavior_clan_for_selector(63, 63, &[63]), None);
    }

    #[test]
    fn behavior_registration_uses_the_class_high_bit() {
        assert!(has_behavior_registration_key(0x8000_0010));
        assert!(has_behavior_registration_key(0x8000_0002));
        assert!(has_behavior_registration_key(0x8000_0123));
        assert!(!has_behavior_registration_key(0x0000_0123));
        assert!(!has_behavior_registration_key(0x7fff_ffff));
    }

    #[test]
    fn behavior_warm_start_uses_native_clock_and_shared_rng_vectors() {
        let mut rng_state = 1;
        let first = BehaviorWarmStartState::start(100_000, &mut rng_state);
        assert_eq!(first.first_time_ms, 100_000);
        assert_eq!(first.next_deadline_ms, 100_202);
        assert_eq!(first.cleared_words, [0; 5]);
        assert_eq!(rng_state, 0x0029_e2c0);

        let second = BehaviorWarmStartState::start(100_500, &mut rng_state);
        assert_eq!(second.first_time_ms, 100_500);
        assert_eq!(second.next_deadline_ms, 100_700);
        assert_eq!(second.cleared_words, [0; 5]);
        assert_eq!(rng_state, 0xc823_f683);

        let zero = BehaviorWarmStartState::start(0, &mut rng_state);
        assert_eq!(zero.first_time_ms, 0);
        assert_eq!(zero.next_deadline_ms, 239);
        assert_eq!(rng_state, 0x18be_873a);

        // A second fresh AI with a zero queue clock receives its own LCG draw.
        let second_zero_clock_start = BehaviorWarmStartState::start(0, &mut rng_state);
        assert_eq!(second_zero_clock_start.first_time_ms, 0);
        assert_eq!(second_zero_clock_start.next_deadline_ms, 225);
        assert_eq!(rng_state, 0xe784_7115);

        let wrapping = BehaviorWarmStartState::start(0xffff_ff80, &mut rng_state);
        assert_eq!(wrapping.next_deadline_ms, 120);
        assert_eq!(rng_state, 0xcae1_df84);
    }

    #[test]
    fn behavior_elapsed_seconds_preserve_native_qword_conversion_rounding() {
        let vectors = [
            (1, 0x3a83_126f),
            (1_001, 0x3f80_20c5),
            (16_777_217, 0x4683_1270),
            (16_777_219, 0x4683_1271),
            (u32::MAX, 0x4a83_126f),
            (u32::MAX - 1, 0x4a83_126f),
        ];
        for (elapsed_ms, expected_bits) in vectors {
            assert_eq!(
                behavior_elapsed_seconds(elapsed_ms).to_bits(),
                expected_bits,
                "elapsed={elapsed_ms}"
            );
        }
    }

    #[test]
    fn behavior_distributor_scheduler_requires_a_strictly_later_unsigned_time() {
        let original = BehaviorWarmStartState {
            first_time_ms: 100,
            next_deadline_ms: 200,
            cleared_words: [0x11; 5],
        };
        let mut state = original;
        let mut rng_state = 1;

        assert_eq!(
            schedule_behavior_distributor_tick(&mut state, 200, &mut rng_state),
            None
        );
        assert_eq!(state, original);
        assert_eq!(rng_state, 1);

        let elapsed = schedule_behavior_distributor_tick(&mut state, 201, &mut rng_state)
            .expect("deadline is passed");
        assert_eq!(elapsed.to_bits(), behavior_elapsed_seconds(101).to_bits());
        assert_eq!(state.first_time_ms, 201);
        assert_eq!(state.next_deadline_ms, 403);
        assert_eq!(state.cleared_words, [0x11; 5]);
        assert_eq!(rng_state, 0x0029_e2c0);
    }

    #[test]
    fn behavior_distributor_scheduler_wraps_elapsed_but_keeps_unsigned_deadline_order() {
        let mut state = BehaviorWarmStartState {
            first_time_ms: u32::MAX - 15,
            next_deadline_ms: 5,
            cleared_words: [0; 5],
        };
        let mut rng_state = 1;

        assert_eq!(
            schedule_behavior_distributor_tick(&mut state, 5, &mut rng_state),
            None
        );
        assert_eq!(state.next_deadline_ms, 5);
        let elapsed = schedule_behavior_distributor_tick(&mut state, 6, &mut rng_state)
            .expect("current time is unsigned-greater than deadline");
        assert_eq!(elapsed.to_bits(), behavior_elapsed_seconds(22).to_bits());
        assert_eq!(state.first_time_ms, 6);

        let before = state;
        assert_eq!(
            schedule_behavior_distributor_tick(&mut state, 1, &mut rng_state),
            None,
            "unsigned 1 is not strictly later than the current deadline"
        );
        assert_eq!(state, before);
    }

    #[test]
    fn mission_script_start_stops_before_warming_later_bundles() {
        fn push_u32(bytes: &mut Vec<u8>, value: u32) {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        fn push_lp(bytes: &mut Vec<u8>, value: &[u8]) {
            push_u32(bytes, u32::try_from(value.len()).expect("length fits u32"));
            bytes.extend_from_slice(value);
        }

        let mut tma = Vec::new();
        push_u32(&mut tma, 1); // TMA format version.
        push_u32(&mut tma, 0); // Paths.
        push_u32(&mut tma, 6); // Clan section version.
        push_u32(&mut tma, 2); // Two clans provide Handler(19) anchors.
        for (x, y) in [(500.0_f32, 752.0_f32), (728.0_f32, 449.0_f32)] {
            push_lp(&mut tma, b"");
            push_u32(&mut tma, u32::MAX); // Raw clan id -1.
            tma.extend_from_slice(&x.to_le_bytes());
            tma.extend_from_slice(&y.to_le_bytes());
            push_u32(&mut tma, 1); // Standard clan body.
            push_lp(&mut tma, b"");
            push_u32(&mut tma, 0);
            push_lp(&mut tma, b"");
            push_u32(&mut tma, 0);
            push_u32(&mut tma, 0); // Relations.
        }
        push_u32(&mut tma, 10); // Object section version.
        push_u32(&mut tma, 0); // Objects.
        push_lp(&mut tma, b""); // Landscape path.
        push_u32(&mut tma, 0); // Mission flag.
        push_lp(&mut tma, b""); // Description.
        push_u32(&mut tma, 1); // Extra section version.
        push_u32(&mut tma, 0); // Extras.
        let mission = decode_mission_payload(Arc::from(tma), TmaProfile::Strict)
            .expect("two-clan startup fixture");

        let varset = MissionScriptVarSet {
            path: FALLBACK_SCRIPT_VARSET_PATH.to_string(),
            used_fallback: true,
            declarations: fparkan_script::parse_varset(
                b"VAR( DWORD, ClanBaseX, 0)\nVAR( DWORD, ClanBaseY, 0)\nVAR( DWORD, ClanID, 0)\n",
            )
            .expect("varset"),
        };
        let bundle = |clan_index, selector, references: Vec<u32>| MissionScriptBundle {
            clan_index,
            base_path: "MISSIONS/SCRIPTS/default".to_string(),
            script_path: "MISSIONS/SCRIPTS/default.scr".to_string(),
            varset: varset.clone(),
            package: ScriptPackage {
                opcode_handler_count: 73,
                events: vec![fparkan_script::ScriptEvent {
                    name_len: 4,
                    name_raw: b"Init\0".to_vec(),
                    event_word: 0,
                    instructions: vec![ScriptInstruction {
                        header_words: [selector, u32::MAX, u32::MAX, 0, 0, 3, 0],
                        references,
                    }],
                }],
                trailing_bytes: Vec::new(),
                raw: Arc::from(&b""[..]),
            },
            formula_table: None,
            init_execution: MissionScriptInitExecution::Missing,
            init_stubs: Vec::new(),
            behavior_warm_start: None,
            #[cfg(test)]
            trace_timer_rng: None,
        };
        let mut scripts = LoadedMissionScripts {
            bundles: vec![bundle(0, 18, Vec::new()), bundle(1, 19, vec![0, 1, 2])],
            ai_startup_states: Vec::new(),
            ..LoadedMissionScripts::default()
        };
        let mut rng_state = INITIAL_BEHAVIOR_RNG_STATE;

        let mut system_rows = system_rows::SystemRows::new();
        system_rows.populate(&mission).expect("System rows");
        let error = start_mission_scripts(
            &system_rows,
            &mut scripts,
            100_000,
            &mut rng_state,
            InitPolicy::Strict,
            |_, _| None,
            &mut Vec::new(),
        )
        .expect_err("unsupported first Init stops startup before the second bundle");

        assert!(matches!(
            error,
            EngineError::ScriptInitUnsupported {
                source: ScriptInitResolveError::UnsupportedSelector {
                    found: fparkan_script::ScriptDispatchSelector::Handler(18),
                },
                ..
            }
        ));
        assert_eq!(
            scripts.bundles[0].behavior_warm_start,
            Some(BehaviorWarmStartState {
                first_time_ms: 100_000,
                next_deadline_ms: 100_202,
                cleared_words: [0; 5],
            })
        );
        assert!(scripts.bundles[1].behavior_warm_start.is_none());
        assert_eq!(rng_state, 0x0029_e2c0);
    }

    fn script_slots_test_mission(clans: &[(bool, bool, i32)]) -> MissionDocument {
        fn push_u32(bytes: &mut Vec<u8>, value: u32) {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        fn push_lp(bytes: &mut Vec<u8>, value: &[u8]) {
            push_u32(bytes, u32::try_from(value.len()).expect("length fits u32"));
            bytes.extend_from_slice(value);
        }

        let mut tma = Vec::new();
        push_u32(&mut tma, 1);
        push_u32(&mut tma, 0);
        push_u32(&mut tma, 6);
        push_u32(
            &mut tma,
            u32::try_from(clans.len()).expect("clan count fits u32"),
        );
        for (clan_index, (spatial, scripted, tag)) in clans.iter().enumerate() {
            push_lp(&mut tma, b"synthetic");
            push_u32(&mut tma, u32::MAX);
            tma.extend_from_slice(&(clan_index as f32).to_le_bytes());
            tma.extend_from_slice(&0.0_f32.to_le_bytes());
            let script_path: &[u8] = if *scripted {
                b"MISSIONS/SCRIPTS/shared"
            } else {
                b""
            };
            if *spatial {
                push_u32(&mut tma, 0);
                push_lp(&mut tma, script_path);
                push_u32(&mut tma, 0);
            } else {
                push_u32(&mut tma, 1);
                push_lp(&mut tma, script_path);
                push_u32(&mut tma, 0);
            }
            push_lp(&mut tma, b"unused.trf");
            push_u32(&mut tma, *tag as u32);
            push_u32(&mut tma, 0);
        }
        push_u32(&mut tma, 10);
        push_u32(&mut tma, 0);
        push_lp(&mut tma, b"");
        push_u32(&mut tma, 0);
        push_lp(&mut tma, b"");
        push_u32(&mut tma, 1);
        push_u32(&mut tma, 0);
        decode_mission_payload(Arc::from(tma), TmaProfile::Strict).expect("synthetic mission TMA")
    }

    fn script_slots_test_tags(mission: &MissionDocument) -> Vec<i32> {
        mission
            .clans
            .iter()
            .map(|clan| match &clan.body {
                ClanBody::Standard {
                    second_resource, ..
                }
                | ClanBody::Spatial {
                    second_resource, ..
                } => second_resource.tag,
            })
            .collect()
    }

    fn script_slots_test_vfs() -> Arc<dyn Vfs> {
        let package = encode_script_package(&ScriptPackage {
            opcode_handler_count: 73,
            events: Vec::new(),
            trailing_bytes: Vec::new(),
            raw: Arc::from(&b""[..]),
        });
        let mut files = MemoryVfs::default();
        files.insert(
            normalize_engine_path("script slots test", "MISSIONS/SCRIPTS/shared.scr")
                .expect("script path"),
            Arc::from(package.into_boxed_slice()),
        );
        files.insert(
            normalize_engine_path("script slots test", "MISSIONS/SCRIPTS/shared.var")
                .expect("varset path"),
            Arc::from(&b"VAR(DWORD, value, 0)\n"[..]),
        );
        Arc::new(files)
    }

    #[test]
    fn full_mission_system_rows_follow_loader_and_capacity_boundary() {
        let vfs = script_slots_test_vfs();
        for count in [0, 9] {
            let mission = script_slots_test_mission(&vec![(false, false, 0); count]);
            let mut system_rows = None;
            let scripts =
                load_mission_scripts(&vfs, &mission, MissionAssetScope::Full, &mut system_rows)
                    .expect("full load within System row capacity");
            let rows = system_rows
                .as_ref()
                .expect("full System")
                .system()
                .players()
                .rows();
            assert_eq!(rows.len(), count);
            assert_eq!(scripts.ai_startup_states.len(), count);
            for (index, (row, slots)) in rows.iter().zip(&scripts.ai_startup_states).enumerate() {
                assert_eq!((row.clan_index, row.record_slot_count), (index, 0));
                assert_eq!(slots.clan_index, index);
                assert!(slots.record_slots.is_empty());
            }
        }
        let mission = script_slots_test_mission(&[(false, false, 0); 10]);
        let error = load_mission_scripts(&vfs, &mission, MissionAssetScope::Full, &mut None)
            .expect_err("ten source rows exceed the constructed System array");
        assert!(matches!(
            error,
            EngineError::MissionSystemRowsCapacity { count: 10 }
        ));
        assert!(error.to_string().contains("0xa11ab..0xa11e3"));
        let mut system_rows = None;
        let preview = load_mission_scripts(
            &vfs,
            &mission,
            MissionAssetScope::FirstMeshPreview,
            &mut system_rows,
        )
        .expect("preview bypasses System row construction");
        assert!(system_rows.is_none());
        assert!(preview.ai_startup_states.is_empty());
    }

    #[test]
    fn full_mission_script_loading_uses_owned_system_c_strings() {
        let vfs = research_startup_test_vfs_with_raw_tag(
            &[
                Some(b"MISSIONS/SCRIPTS/shared\0ignored"),
                Some(b"\0ignored"),
                None,
                Some(b"MISSIONS/SCRIPTS/shared"),
            ],
            &[&b""[..]; 4],
            0,
            None,
        );
        let mut engine = create(EngineServices::new(vfs)).expect("engine");
        construct_mission_system_rows(&mut engine).expect("construct at launch");
        load_gameplay_mission(
            &mut engine,
            MissionRequest {
                key: "MISSIONS/TEST/data.tma".to_string(),
                mode: MissionMode::SingleMission,
            },
            MissionStartupInput {
                queue_time_ms: 100_000,
                research_creation_gate: false,
            },
            None,
        )
        .expect("full load uses the copied C strings");
        let state = engine.loaded.as_ref().expect("loaded mission");
        let rows = state
            .scene_game
            .as_ref()
            .expect("System")
            .system()
            .players()
            .rows();
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].script_resource, b"MISSIONS/SCRIPTS/shared");
        assert!(rows[1].script_resource.is_empty());
        assert!(rows[2].script_resource.is_empty());
        assert_eq!(
            state
                .script_bundles
                .iter()
                .map(|bundle| (bundle.clan_index, bundle.base_path.as_str()))
                .collect::<Vec<_>>(),
            [
                (0, "MISSIONS/SCRIPTS/shared"),
                (3, "MISSIONS/SCRIPTS/shared")
            ]
        );
    }

    #[test]
    fn mission_system_teardown_requires_released_landscape_and_keeps_report_state() {
        let vfs = research_startup_test_vfs_with_raw_tag(
            &[Some(b"MISSIONS/SCRIPTS/shared"), None],
            &[b"", b""],
            9,
            None,
        );
        let mut engine = create(EngineServices::new(vfs)).expect("engine");
        construct_mission_system_rows(&mut engine).expect("launch System");
        load_mission(
            &mut engine,
            MissionRequest {
                key: "MISSIONS/TEST/data.tma".to_string(),
                mode: MissionMode::SingleMission,
            },
            MissionStartupInput {
                queue_time_ms: 100_000,
                research_creation_gate: false,
            },
        )
        .expect("full mission");
        let system = engine
            .loaded
            .as_ref()
            .unwrap()
            .scene_game
            .as_deref()
            .unwrap()
            .system() as *const _;
        *mission_landscape_scene_mut(&mut engine).unwrap() = 0x1234;
        assert!(destroy_mission_system(&mut engine).is_err());
        assert_eq!(
            engine
                .loaded
                .as_ref()
                .unwrap()
                .scene_game
                .as_deref()
                .unwrap()
                .system() as *const _,
            system
        );
        let slot = mission_landscape_scene_mut(&mut engine).unwrap();
        assert_eq!(*slot, 0x1234);
        fparkan_x87::iron3d::release_landscape_a1956(slot, |_, address, flag| {
            assert_eq!((address, flag), (0x1234, 1));
            0
        });
        assert_eq!(mission_landscape_scene_mut(&mut engine).copied(), Some(0));
        destroy_mission_system(&mut engine).expect("System after F125 release");
        assert!(engine.loaded.as_ref().unwrap().scene_game.is_none());
        assert!(loaded_mission(&engine).is_some());
        let _report = loaded_mission_unit_motion_report(&engine);
        destroy_mission_system(&mut engine).expect("no double destruction");
    }

    #[test]
    fn pending_mission_system_is_destroyed_once_on_shutdown() {
        let mut engine = create(EngineServices::default()).expect("engine");
        construct_mission_system_rows(&mut engine).expect("launch System");
        destroy_mission_system(&mut engine).expect("destroy pending System");
        assert!(engine.pending_scene_game.is_none());
        destroy_mission_system(&mut engine).expect("no double destruction");
        construct_mission_system_rows(&mut engine).expect("new System");
    }

    #[test]
    fn full_mission_system_rows_transfer_to_engine_and_survive_failed_load() {
        let vfs = research_startup_test_vfs_with_raw_tag(
            &[Some(b"MISSIONS/SCRIPTS/shared"), None],
            &[b"", b""],
            9,
            None,
        );
        let mut engine = create(EngineServices::new(vfs)).expect("System rows test engine");
        let request = || MissionRequest {
            key: "MISSIONS/TEST/data.tma".to_string(),
            mode: MissionMode::SingleMission,
        };
        let startup = || MissionStartupInput {
            queue_time_ms: 100_000,
            research_creation_gate: false,
        };
        construct_mission_system_rows(&mut engine).expect("construct at launch");
        assert!(construct_mission_system_rows(&mut engine).is_err());
        let constructed = engine.pending_scene_game.as_deref().unwrap() as *const _;
        load_mission(&mut engine, request(), startup()).expect("full mission");
        assert!(engine.pending_scene_game.is_none());
        let state = engine.loaded.as_ref().expect("loaded mission state");
        assert_eq!(
            state.scene_game.as_deref().unwrap() as *const _,
            constructed
        );
        let rows = state
            .scene_game
            .as_ref()
            .expect("owned System")
            .system()
            .players()
            .rows();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].name, b"Synthetic clan");
        assert_eq!(rows[0].script_resource, b"MISSIONS/SCRIPTS/shared");
        assert!(rows[1].script_resource.is_empty());
        assert_ne!(
            rows[0].name.as_ptr(),
            state.mission.clans[0].name.raw.as_ptr()
        );
        for (row, slots) in rows.iter().zip(&state.ai_startup_states) {
            assert_eq!(row.clan_index, slots.clan_index);
            assert_eq!(row.record_slot_count, 9);
            assert_eq!(slots.record_slots.len(), 9);
        }
        let previous_name = rows[0].name.as_ptr();
        let scene_slot = mission_landscape_scene_mut(&mut engine).expect("loaded System slot");
        assert_eq!(*scene_slot, 0);
        *scene_slot = 0x1234;
        engine.services.vfs = Some(research_startup_test_vfs_with_raw_tag(
            &[None; 10],
            &[&b""[..]; 10],
            0,
            None,
        ));
        let error = load_mission(&mut engine, request(), startup())
            .expect_err("ten source rows exceed the constructed System array");
        assert!(matches!(
            error,
            EngineError::MissionSystemRowsCapacity { count: 10 }
        ));
        let state = engine
            .loaded
            .as_ref()
            .expect("previous mission remains loaded");
        assert_eq!(
            state.scene_game.as_ref().unwrap().system().players().rows()[0]
                .name
                .as_ptr(),
            previous_name
        );
        assert_eq!(
            mission_landscape_scene_mut(&mut engine).copied(),
            Some(0x1234)
        );
    }

    #[test]
    fn pending_system_rows_survive_failed_load_and_preview_script_scan() {
        let invalid = research_startup_test_vfs_with_raw_tag(&[None; 10], &[&b""[..]; 10], 0, None);
        let mut engine = create(EngineServices::new(invalid)).expect("engine");
        construct_mission_system_rows(&mut engine).expect("construct at launch");
        let constructed = engine.pending_scene_game.as_deref().unwrap() as *const _;
        let mission = script_slots_test_mission(&[(false, false, 0)]);
        let vfs = script_slots_test_vfs();
        load_mission_scripts(
            &vfs,
            &mission,
            MissionAssetScope::FirstMeshPreview,
            &mut engine.pending_scene_game,
        )
        .expect("preview script scan");
        assert_eq!(
            engine.pending_scene_game.as_deref().unwrap() as *const _,
            constructed
        );
        assert!(engine
            .pending_scene_game
            .as_ref()
            .unwrap()
            .system()
            .players()
            .rows()
            .is_empty());
        let request = || MissionRequest {
            key: "MISSIONS/TEST/data.tma".to_string(),
            mode: MissionMode::SingleMission,
        };
        let startup = || MissionStartupInput {
            queue_time_ms: 100_000,
            research_creation_gate: false,
        };
        assert!(matches!(
            load_mission(&mut engine, request(), startup()),
            Err(EngineError::MissionSystemRowsCapacity { count: 10 })
        ));
        assert!(engine.loaded.is_none());
        assert_eq!(
            engine.pending_scene_game.as_deref().unwrap() as *const _,
            constructed
        );
        assert!(engine
            .pending_scene_game
            .as_ref()
            .unwrap()
            .system()
            .players()
            .rows()
            .is_empty());
        engine.services.vfs = Some(research_startup_test_vfs_with_raw_tag(
            &[Some(b"MISSIONS/SCRIPTS/shared"), None],
            &[b"", b""],
            9,
            None,
        ));
        load_mission(&mut engine, request(), startup()).expect("retry full load");
        assert!(engine.pending_scene_game.is_none());
        assert_eq!(
            engine
                .loaded
                .as_ref()
                .unwrap()
                .scene_game
                .as_deref()
                .unwrap() as *const _,
            constructed,
        );
    }

    #[test]
    fn pending_system_rows_clear_after_script_failure_and_retry() {
        let valid = research_startup_test_vfs_with_raw_tag(
            &[Some(b"MISSIONS/SCRIPTS/shared"), None],
            &[b"", b""],
            9,
            None,
        );
        let break_script = |base: Arc<dyn Vfs>| -> Arc<dyn Vfs> {
            let mut broken_script = MemoryVfs::default();
            broken_script.insert(
                normalize_engine_path("broken test script", "MISSIONS/SCRIPTS/shared.scr").unwrap(),
                Arc::from(&b"bad!"[..]),
            );
            Arc::new(OverlayVfs::from_layers(vec![Arc::new(broken_script), base]))
        };
        let broken = break_script(valid.clone());

        let request = || MissionRequest {
            key: "MISSIONS/TEST/data.tma".to_string(),
            mode: MissionMode::SingleMission,
        };
        let startup = || MissionStartupInput {
            queue_time_ms: 100_000,
            research_creation_gate: false,
        };

        // The same input reaches the script decode after populating both rows.
        // This probe distinguishes a late failure from an early parse rejection.
        let path = normalize_engine_path("test mission", &request().key).unwrap();
        let mission =
            decode_mission_payload(read_vfs(&broken, &path).unwrap(), TmaProfile::Strict).unwrap();
        let mut probe_rows = None;
        assert!(matches!(
            load_mission_scripts(&broken, &mission, MissionAssetScope::Full, &mut probe_rows),
            Err(EngineError::Script { ref path, .. })
                if path.eq_ignore_ascii_case("MISSIONS/SCRIPTS/shared.scr")
        ));
        let populated = probe_rows.as_ref().unwrap().system().players().rows();
        assert_eq!(populated.len(), 2);
        assert_eq!(populated[0].name, b"Synthetic clan");
        assert_eq!(populated[0].script_resource, b"MISSIONS/SCRIPTS/shared");
        assert_eq!(populated[1].record_slot_count, 9);

        let mut engine = create(EngineServices::new(broken.clone())).expect("engine");
        construct_mission_system_rows(&mut engine).expect("construct at launch");
        let constructed = engine.pending_scene_game.as_deref().unwrap() as *const _;
        let system = engine.pending_scene_game.as_deref().unwrap().system() as *const _;

        assert!(matches!(
            load_mission(&mut engine, request(), startup()),
            Err(EngineError::Script { ref path, .. })
                if path.eq_ignore_ascii_case("MISSIONS/SCRIPTS/shared.scr")
        ));
        assert!(engine.loaded.is_none());
        let restored = engine
            .pending_scene_game
            .as_deref()
            .expect("restored System");
        assert_eq!(restored as *const _, constructed);
        assert_eq!(restored.system() as *const _, system);

        assert_eq!(restored.system().players(), &system_rows::SystemRows::new());

        engine.services.vfs = Some(valid.clone());
        load_mission(&mut engine, request(), startup()).expect("retry with valid script");
        assert!(engine.pending_scene_game.is_none());
        let loaded_rows = engine
            .loaded
            .as_ref()
            .unwrap()
            .scene_game
            .as_deref()
            .unwrap();
        assert_eq!(loaded_rows as *const _, constructed);
        assert_eq!(loaded_rows.system() as *const _, system);

        assert_eq!(loaded_rows.system().players().rows(), populated);
        let previous_rows = loaded_rows.system().players().clone();
        let previous_mission = loaded_mission(&engine).unwrap().clone();
        let previous_world = fparkan_world::canonical_state_hash(&engine.world);
        let previous_rng = engine.behavior_rng_state;
        let previous_bundles = loaded_mission_script_bundles(&engine).unwrap().to_vec();
        let previous_ai_slots = loaded_mission_ai_startup_states(&engine).unwrap().to_vec();

        // The second TMA differs from the loaded mission. Its rows and clock
        // must never replace the old mission when script decoding fails.
        let different = research_startup_test_vfs_with_raw_tag(
            &[Some(b"MISSIONS/SCRIPTS/shared"), None],
            &[b"", b""],
            13,
            None,
        );
        let broken_different = break_script(different);
        let different_mission = decode_mission_payload(
            read_vfs(&broken_different, &path).unwrap(),
            TmaProfile::Strict,
        )
        .unwrap();
        let mut different_rows = None;
        assert!(matches!(
            load_mission_scripts(
                &broken_different,
                &different_mission,
                MissionAssetScope::Full,
                &mut different_rows
            ),
            Err(EngineError::Script { ref path, .. })
                if path.eq_ignore_ascii_case("MISSIONS/SCRIPTS/shared.scr")
        ));
        let different_rows = different_rows.as_ref().unwrap().system().players().rows();
        assert_eq!(different_rows[0].record_slot_count, 13);
        assert_eq!(previous_rows.rows()[0].record_slot_count, 9);

        engine.services.vfs = Some(broken_different);
        assert!(matches!(
            load_mission(
                &mut engine,
                request(),
                MissionStartupInput {
                    queue_time_ms: 100_500,
                    research_creation_gate: false,
                },
            ),
            Err(EngineError::Script { ref path, .. })
                if path.eq_ignore_ascii_case("MISSIONS/SCRIPTS/shared.scr")
        ));
        assert!(engine.pending_scene_game.is_none());
        assert_eq!(loaded_mission(&engine), Some(&previous_mission));
        let retained = engine
            .loaded
            .as_ref()
            .unwrap()
            .scene_game
            .as_deref()
            .unwrap();
        assert_eq!(retained as *const _, constructed);
        assert_eq!(retained.system() as *const _, system);

        assert_eq!(retained.system().players(), &previous_rows);
        assert_eq!(
            loaded_mission_script_bundles(&engine),
            Some(previous_bundles.as_slice())
        );
        assert_eq!(
            loaded_mission_ai_startup_states(&engine),
            Some(previous_ai_slots.as_slice())
        );
        assert_eq!(
            fparkan_world::canonical_state_hash(&engine.world),
            previous_world
        );
        assert_eq!(engine.behavior_rng_state, previous_rng);

        engine.services.vfs = Some(valid);
        load_mission(&mut engine, request(), startup()).expect("retry after retained mission");
        assert!(engine.pending_scene_game.is_none());
        assert_eq!(
            engine
                .loaded
                .as_ref()
                .unwrap()
                .scene_game
                .as_deref()
                .unwrap()
                .system()
                .players()
                .rows(),
            previous_rows.rows()
        );
    }

    #[test]
    fn full_mission_script_loader_builds_independent_unsigned_ai_slots_per_clan() {
        let mission = script_slots_test_mission(&[
            (false, true, 2),
            (true, true, 3),
            (false, false, 4),
            (false, true, 0),
        ]);
        let raw_tags = script_slots_test_tags(&mission);
        let vfs = script_slots_test_vfs();

        let full = load_mission_scripts(&vfs, &mission, MissionAssetScope::Full, &mut None)
            .expect("Full script bundle load");
        assert_eq!(
            full.bundles
                .iter()
                .map(|bundle| bundle.clan_index)
                .collect::<Vec<_>>(),
            [0, 1, 3],
            "empty-script clans do not produce fake script bundles"
        );
        assert_eq!(
            full.ai_startup_states
                .iter()
                .map(|state| state.clan_index)
                .collect::<Vec<_>>(),
            [0, 1, 2, 3],
            "Full startup retains a state for every TMA clan"
        );
        assert_eq!(
            full.ai_startup_states
                .iter()
                .map(|state| state.record_slots.clone())
                .collect::<Vec<_>>(),
            [
                vec![u32::MAX; 2],
                vec![u32::MAX; 3],
                vec![u32::MAX; 4],
                Vec::new(),
            ]
        );
        assert_ne!(
            full.ai_startup_states[0].record_slots.as_ptr(),
            full.ai_startup_states[1].record_slots.as_ptr(),
            "each clan AI owns a separate vector"
        );
        assert_ne!(
            full.ai_startup_states[1].record_slots.as_ptr(),
            full.ai_startup_states[2].record_slots.as_ptr(),
            "empty-script AI also owns a separate vector"
        );
        assert!(full
            .bundles
            .iter()
            .all(|bundle| bundle.init_execution == MissionScriptInitExecution::Missing));

        let preview = load_mission_scripts(
            &vfs,
            &mission,
            MissionAssetScope::FirstMeshPreview,
            &mut None,
        )
        .expect("preview script bundle load");
        assert!(preview.ai_startup_states.is_empty());
        assert_eq!(
            preview
                .bundles
                .iter()
                .map(|bundle| bundle.clan_index)
                .collect::<Vec<_>>(),
            [0, 1, 3]
        );
        assert_eq!(
            script_slots_test_tags(&mission),
            raw_tags,
            "loading leaves the signed TMA tag bits unchanged"
        );
    }

    #[test]
    fn full_mission_script_loader_rejects_unsigned_and_cumulative_ai_slot_overflow() {
        let vfs = script_slots_test_vfs();

        let negative_tag = script_slots_test_mission(&[(false, false, -1)]);
        assert!(matches!(
            load_mission_scripts(&vfs, &negative_tag, MissionAssetScope::Full, &mut None),
            Err(EngineError::MissionAiRecordSlots {
                clan_index: 0,
                raw_count: u32::MAX,
                ..
            })
        ));

        let over_budget =
            script_slots_test_mission(&[(false, true, 600_000), (true, false, 400_001)]);
        assert!(matches!(
            load_mission_scripts(&vfs, &over_budget, MissionAssetScope::Full, &mut None),
            Err(EngineError::MissionAiRecordSlots {
                clan_index: 1,
                raw_count: 400_001,
                allocated_slots: 600_000,
                ..
            })
        ));
    }

    #[test]
    fn load_mission_requires_vfs_and_keeps_world_unchanged_on_error() {
        let mut engine = create(EngineServices::default()).expect("engine");
        let before = step_headless(&mut engine, InputSnapshot::default(), 0).expect("step");
        let err = load_mission(
            &mut engine,
            MissionRequest {
                key: "MISSIONS/Autodemo.00/data.tma".to_string(),
                mode: MissionMode::SingleMission,
            },
            MissionStartupInput {
                queue_time_ms: 0,
                research_creation_gate: false,
            },
        )
        .expect_err("missing VFS");
        assert!(matches!(err, EngineError::MissingVfs));
        let after = step_headless(&mut engine, InputSnapshot::default(), 0).expect("step");
        assert_eq!(before.snapshot.objects, after.snapshot.objects);
    }

    #[test]
    fn into_table_target_uses_native_wrapping_and_append_sentinel() {
        let no_parent_devices = [];
        let local_one = native_into_table_target_index(&no_parent_devices, 9, 1);
        assert_eq!(local_one, 0);
        assert_eq!(
            native_control_target_action(local_one),
            ControlTableTarget::Override(0)
        );

        let local_zero = native_into_table_target_index(&no_parent_devices, 9, 0);
        assert_eq!(local_zero, u32::MAX);
        assert_eq!(
            native_control_target_action(local_zero),
            ControlTableTarget::Append
        );
    }

    #[test]
    fn into_missing_parent_append_maps_only_zero_key_to_native_minus_one() {
        assert_eq!(native_into_append_key(0), u32::MAX);
        assert_eq!(native_into_append_key(0x1234), 0x1234);
    }

    #[test]
    fn native_control_class_highbit_selects_class_three_before_root_fourcc() {
        let btlu = u32::from_le_bytes(*b"BTLU");
        let unknown = u32::from_le_bytes(*b"ZZZZ");
        for root_source_type in [Some(btlu), Some(unknown), None] {
            let (mut draft, prototypes) =
                synthetic_control_class_fixture(&[root_source_type, Some(btlu)]);
            draft.unit_dat_header_flags = Some(0x8000_0004);
            let span = 0..prototypes.len();
            assert_eq!(
                native_control_class_for_root(
                    draft.unit_dat_header_flags,
                    Some(&span),
                    &prototypes
                ),
                Some(MissionControlClassProjection {
                    class_id: 3,
                    source: MissionControlClassSource::UnitDatHighBit {
                        header_flags: 0x8000_0004,
                    },
                }),
                "Unit DAT high-bit route overrides root source type {root_source_type:?}"
            );
        }
    }

    #[test]
    fn native_control_class_clear_route_uses_root_registry_fourcc() {
        let source_types = [
            u32::from_le_bytes(*b"BTLU"),
            u32::from_le_bytes(*b"BULL"),
            u32::from_le_bytes(*b"WPNS"),
            u32::from_le_bytes(*b"STAT"),
            u32::from_le_bytes(*b"ZZZZ"),
        ];
        let expected_classes = [4, 9, 2, 10, 0];
        let (draft, prototypes) = synthetic_control_class_fixture(&source_types.map(Some));

        for (index, (source_type, class_id)) in
            source_types.into_iter().zip(expected_classes).enumerate()
        {
            let span = index..index + 1;
            assert_eq!(
                native_control_class_for_root(
                    draft.unit_dat_header_flags,
                    Some(&span),
                    &prototypes
                ),
                Some(MissionControlClassProjection {
                    class_id,
                    source: MissionControlClassSource::RootPrototypeFourCc { source_type },
                }),
                "source type {source_type:08x} comes from the span's root entry"
            );
        }
    }

    #[test]
    fn native_control_class_requires_root_metadata_and_never_uses_child_fourcc() {
        let btlu = u32::from_le_bytes(*b"BTLU");
        let (mut draft, prototypes) = synthetic_control_class_fixture(&[None, Some(btlu)]);
        let span = 0..prototypes.len();

        assert_eq!(
            native_control_class_for_root(draft.unit_dat_header_flags, Some(&span), &prototypes),
            None,
            "a child entry cannot substitute for missing root registry metadata"
        );
        draft.unit_dat_header_flags = None;
        assert_eq!(
            native_control_class_for_root(draft.unit_dat_header_flags, Some(&span), &prototypes),
            None,
            "missing Unit DAT class word must remain explicit"
        );
    }

    #[test]
    fn exto_key_mapping_obeys_native_component_and_mount_sentinels() {
        assert_eq!(native_ex_to_append_key(2, 0, None, Some(20)), Some(2));
        assert_eq!(
            native_ex_to_append_key(2, 1, Some(u32::MAX), Some(20)),
            Some(2)
        );
        assert_eq!(
            native_ex_to_append_key(0, 1, Some(u32::MAX), None),
            Some(u32::MAX)
        );
        assert_eq!(native_ex_to_append_key(2, 1, Some(4), Some(10)), Some(11));
        assert_eq!(native_ex_to_append_key(2, 1, Some(4), None), Some(0));
        assert_eq!(native_ex_to_append_key(1, 5, Some(9), Some(22)), Some(22));
    }

    #[test]
    fn synthetic_ex_to_builder_appends_remapped_rows_and_skips_inactive_subtree() {
        let controls = vec![
            Some(synthetic_component_control(
                0,
                vec![synthetic_control_record(19, 7, 0x10, None)],
                PreparedControlEffectSection::Parsed(Vec::new()),
            )),
            Some(synthetic_component_control(
                1,
                vec![
                    synthetic_control_record(19, 0, 0x20, None),
                    synthetic_control_record(19, 2, 0x21, None),
                ],
                PreparedControlEffectSection::Parsed(Vec::new()),
            )),
            Some(synthetic_component_control(
                2,
                vec![
                    synthetic_control_record(19, 0, 0x30, None),
                    synthetic_control_record(19, 2, 0x31, None),
                ],
                PreparedControlEffectSection::Parsed(Vec::new()),
            )),
            Some(synthetic_component_control(
                3,
                vec![synthetic_control_record(19, 9, 0x40, None)],
                PreparedControlEffectSection::Parsed(Vec::new()),
            )),
            Some(synthetic_component_control(
                4,
                vec![synthetic_control_record(19, 10, 0x50, None)],
                PreparedControlEffectSection::Parsed(Vec::new()),
            )),
            Some(synthetic_component_control(
                5,
                vec![synthetic_control_record(19, 2, 0x60, None)],
                PreparedControlEffectSection::Parsed(Vec::new()),
            )),
        ];
        let status = synthetic_control_table(
            &[
                Some(PROTOTYPE_TYPE_EXTO),
                Some(PROTOTYPE_TYPE_EXTO),
                Some(PROTOTYPE_TYPE_EXTO),
                None,
                None,
                Some(PROTOTYPE_TYPE_EXTO),
            ],
            &[1, 1, 1, 0, 1, 1],
            &[3, 1, 0, 1, 0, 0],
            &[0, 3, 2, 0, 0, 4],
            &[5, 3, 2, 1, 1, 2],
            controls,
        );
        let MissionControlDeviceTableStatus::Available(entries) = status else {
            panic!("synthetic EXTO table should be available: {status:?}");
        };
        assert_eq!(entries.len(), 6);
        // Root EXTO keys remain raw. Child keys map to mount/global nodes.
        assert_eq!(
            entries.iter().map(|entry| entry.key).collect::<Vec<_>>(),
            [7, 3, 6, 6, 8, 9]
        );
        assert_eq!(
            entries
                .iter()
                .map(|entry| entry.component_id)
                .collect::<Vec<_>>(),
            [0, 1, 1, 2, 2, 3]
        );
        assert_eq!(
            entries
                .iter()
                .map(|entry| entry.descriptor_provenance.unit_component_index)
                .collect::<Vec<_>>(),
            [0, 1, 1, 2, 2, 5]
        );
        assert_ne!(
            entries[5].component_id as usize,
            entries[5].descriptor_provenance.unit_component_index
        );
    }

    #[test]
    fn control_projection_keeps_native_component_zero_profile_and_mutable_copy() {
        let root_profile = std::array::from_fn(|index| 0xA500_0000 | index as u32);
        let child_profile = [0xC11D_0000; 27];
        let mut root = synthetic_component_control(
            0,
            vec![synthetic_control_record(19, 7, 0x10, None)],
            PreparedControlEffectSection::Parsed(Vec::new()),
        );
        root.native_profile_words = root_profile;
        let mut child = synthetic_component_control(
            1,
            vec![synthetic_control_record(19, 7, 0x20, None)],
            PreparedControlEffectSection::Parsed(Vec::new()),
        );
        child.native_profile_words = child_profile;
        let root_source = root.source.clone();
        let (draft, assets, prototypes) = synthetic_control_fixture(
            &[None, Some(PROTOTYPE_TYPE_INTO)],
            &[1, 1],
            &[1, 0],
            &[0, 0],
            &[1, 1],
            vec![Some(root), Some(child)],
        );

        let mut projection = build_control_device_projection(
            0,
            &draft,
            &assets,
            Some(&(0..prototypes.len())),
            &prototypes,
        )
        .expect("root plus INTO projection");
        assert_eq!(projection.devices.len(), 1);
        assert_eq!(
            projection.devices[0]
                .descriptor_provenance
                .unit_component_index,
            1,
            "INTO with local index zero overrides the parent's first device"
        );

        let owner_profile = projection.owner_profile.as_mut().expect("root profile");
        assert_eq!(owner_profile.unit_component_index, 0);
        assert_eq!(owner_profile.native_component_id, 0);
        assert_eq!(owner_profile.source, root_source);
        assert_eq!(owner_profile.original_words, root_profile);
        assert_eq!(owner_profile.current_words, root_profile);
        assert!(matches!(
            owner_profile.load_projection.as_ref(),
            Err(
                MissionControlOwnerProfileLoadProjectionUnavailableReason::ProviderTableUnavailable(
                    _
                )
            )
        ));
        owner_profile.current_words[3] ^= 0xFFFF;
        assert_eq!(owner_profile.original_words, root_profile);
        assert_ne!(owner_profile.current_words, owner_profile.original_words);
    }

    #[test]
    fn full_control_projection_uses_constructor_scales_and_writes_derived_profile_copy() {
        let mut cache_record = synthetic_control_record(27, 0, 2.0_f32.to_bits(), None);
        cache_record.fixed_words[7] = 0.0_f32.to_bits();
        let mut device_record = synthetic_control_record(19, 0, 0, None);
        device_record.fixed_words[7] = 5.25_f32.to_bits();
        let mut root = control_with_synthetic_node_data(0, vec![cache_record, device_record], 1);
        root.native_profile_words[26] = 1000.0_f32.to_bits();
        root.node_data.as_mut().unwrap().rows[0].mobility_per_volume = 2.0;
        let (mut draft, mut assets, prototypes) =
            synthetic_control_fixture(&[None], &[1], &[0], &[0], &[1], vec![Some(root)]);
        draft.unit_dat_header_flags = Some(UNIT_DAT_CONTROL_CLASS_HIGH_BIT);
        attach_synthetic_model(&mut assets, 0, &[synthetic_node38(0, 0, [true; 3])]);
        assets.models[0].validated.slots[0].opaque =
            [7.0_f32.to_bits(), 11.0_f32.to_bits(), 0, 0, 0];
        draft.scale = [2.0, 3.0, 5.0];

        let projection = build_control_device_projection(
            0,
            &draft,
            &assets,
            Some(&(0..prototypes.len())),
            &prototypes,
        )
        .expect("complete synthetic owner profile");
        let profile = projection
            .owner_profile
            .expect("native component-zero profile");
        let load = profile.load_projection.expect("FAC0 load projection");
        assert_eq!(
            [
                load.aggregate_530_bits,
                load.aggregate_534_bits,
                load.aggregate_538_bits,
            ],
            [7.0_f32.to_bits(), 11.0_f32.to_bits(), 41.25_f32.to_bits()]
        );
        assert_eq!(load.row_20_bits, [41.25_f32.to_bits()]);
        assert_eq!(profile.original_words[26], 1000.0_f32.to_bits());
        assert_eq!(profile.current_words[26], 980.75_f32.to_bits());
        assert_eq!(profile.fca0_projection, Ok(()));
        assert_eq!(
            profile.current_words[..26],
            profile.original_words[..26],
            "FAC0 changes only word 26 in this tag-19-only fixture; FCA0 has no E00 contribution"
        );
    }

    #[test]
    fn full_control_fca0_late_float_failure_preserves_fac0_copy() {
        let native_class = MissionControlClassProjection {
            class_id: 3,
            source: MissionControlClassSource::UnitDatHighBit { header_flags: 0 },
        };

        for (failure, coefficient, profile_word2, expected_error) in [
            (
                // Control.dll 0x21d00 returns +infinity. The checked FCA0 caller
                // first rejects it at the FADD corresponding to 0xfcf8.
                "nonfinite E00 result during accumulation",
                f32::INFINITY,
                0.0,
                Err(
                    MissionControlOwnerProfileFca0UnavailableReason::UnsupportedFloat {
                        field: "FCA0 reverse E00 sum",
                    },
                ),
            ),
            (
                "overflow in final profile-word doubling",
                1.0,
                f32::MAX,
                Err(
                    MissionControlOwnerProfileFca0UnavailableReason::UnsupportedFloat {
                        field: "FCA0 doubled profile words",
                    },
                ),
            ),
        ] {
            let mut cache_record = synthetic_control_record(27, 0, 2.0_f32.to_bits(), None);
            cache_record.fixed_words[7] = 0.0_f32.to_bits();
            let mut device_record = synthetic_control_record(5, 0, coefficient.to_bits(), None);
            device_record.fixed_words[7] = 5.25_f32.to_bits();
            let mut root =
                control_with_synthetic_node_data(0, vec![cache_record, device_record], 1);
            root.native_profile_words[0] = 1.0_f32.to_bits();
            root.native_profile_words[2] = profile_word2.to_bits();
            root.native_profile_words[26] = 1000.0_f32.to_bits();
            root.node_data.as_mut().unwrap().rows[0].mobility_per_volume = 2.0;
            let (mut draft, mut assets, prototypes) =
                synthetic_control_fixture(&[None], &[1], &[0], &[0], &[1], vec![Some(root)]);
            attach_synthetic_model(&mut assets, 0, &[synthetic_node38(0, 0, [true; 3])]);
            assets.models[0].validated.slots[0].opaque =
                [7.0_f32.to_bits(), 11.0_f32.to_bits(), 0, 0, 0];
            draft.scale = [2.0, 3.0, 5.0];

            let mut resolve_factory2_pair =
                |_: &Factory2StringPair| Factory2PairOutcome::Unrepresentable;
            let projection = build_control_device_projection_with_class(
                0,
                &draft,
                &assets,
                Some(&(0..prototypes.len())),
                &prototypes,
                Some(native_class),
                &mut resolve_factory2_pair,
            )
            .expect("base device and FAC0 projections");
            let profile = projection
                .owner_profile
                .expect("native component-zero profile");
            assert!(profile.load_projection.is_ok());
            assert_eq!(profile.current_words[26], 980.75_f32.to_bits());
            assert_eq!(profile.fca0_projection, expected_error, "{failure}");
            assert_eq!(
                profile.current_words[..26],
                profile.original_words[..26],
                "{failure} must not publish any partial FCA0 words"
            );
        }
    }

    #[test]
    fn fca0_load_profile_matches_native_combined_vector() {
        let mut original_words = [0_u32; 27];
        original_words[0] = 1.25_f32.to_bits();
        original_words[1] = (-2.5_f32).to_bits();
        original_words[2] = 3.0_f32.to_bits();
        original_words[6] = 1.0_f32.to_bits();
        original_words[7] = (-2.0_f32).to_bits();
        original_words[8] = 10.0_f32.to_bits();
        original_words[9] = 2.0_f32.to_bits();
        original_words[10] = (-3.0_f32).to_bits();
        original_words[11] = 0.5_f32.to_bits();
        original_words[26] = 4.0_f32.to_bits();
        for index in [3, 4, 5].into_iter().chain(12..26) {
            original_words[index] = f32::NAN.to_bits();
        }
        let mut current_words = original_words;
        current_words[26] = 6.0_f32.to_bits();
        let fac0_projection = Ok(MissionControlOwnerProfileLoadProjection {
            aggregate_530_bits: 0,
            aggregate_534_bits: 0,
            aggregate_538_bits: 0,
            row_20_bits: vec![0; 3],
        });
        let mut device = synthetic_effective_control_device(
            5,
            5,
            2.0_f32.to_bits(),
            Some(17.0_f32.to_bits()),
            None,
        );
        device.key = 2;
        device.descriptor.fixed_words[8] = 7.0_f32.to_bits();
        let mut second_device = synthetic_effective_control_device(
            5,
            5,
            0.5_f32.to_bits(),
            Some(17.0_f32.to_bits()),
            None,
        );
        second_device.key = 0;
        second_device.descriptor.fixed_words[8] = 7.0_f32.to_bits();
        let devices = vec![device, second_device];
        let provider_status = MissionControlNodeProviderTableStatus::Available(vec![
            synthetic_node_provider_row(0, 0, (-1.5_f32).to_bits()),
            synthetic_node_provider_row(0, 1, 123.0_f32.to_bits()),
            synthetic_node_provider_row(0, 2, 3.0_f32.to_bits()),
        ]);
        let mut expected = current_words;
        expected[0] = 2.5_f32.to_bits();
        expected[1] = (-5.0_f32).to_bits();
        expected[2] = 6.0_f32.to_bits();
        expected[6] = 1.0_f32.to_bits();
        // The native signed-cap comparison turns this negative result into +2.
        expected[7] = 2.0_f32.to_bits();
        expected[8] = 10.0_f32.to_bits();
        expected[9] = 28.875_f32.to_bits();
        expected[10] = (-43.3125_f32).to_bits();
        expected[11] = 7.21875_f32.to_bits();
        for class_id in [0, 3, 4] {
            assert_eq!(
                project_control_owner_profile_fca0(
                    Some(MissionControlClassProjection {
                        class_id,
                        source: MissionControlClassSource::UnitDatHighBit { header_flags: 0 },
                    }),
                    &original_words,
                    &current_words,
                    &fac0_projection,
                    &devices,
                    &provider_status,
                ),
                Ok(expected),
                "native class {class_id} follows FCA0 unless it is class 9"
            );
        }
    }

    #[test]
    fn fca0_load_profile_uses_reverse_device_order_for_e00_sum() {
        let mut original_words = [0_u32; 27];
        original_words[6] = 2.0_f32.to_bits();
        original_words[26] = 1.0_f32.to_bits();
        let current_words = original_words;
        let fac0_projection = Ok(MissionControlOwnerProfileLoadProjection {
            aggregate_530_bits: 0,
            aggregate_534_bits: 0,
            aggregate_538_bits: 0,
            row_20_bits: vec![0; 3],
        });
        let mut first = synthetic_effective_control_device(
            5,
            5,
            1.0_f32.to_bits(),
            Some(1.0_f32.to_bits()),
            None,
        );
        first.key = 2;
        let mut second = first.clone();
        second.key = 0;
        let mut third = first.clone();
        third.key = 1;
        let devices = vec![first, second, third];
        let provider_status = MissionControlNodeProviderTableStatus::Available(vec![
            synthetic_node_provider_row(0, 0, 1.0_f32.to_bits()),
            synthetic_node_provider_row(0, 1, (-16_777_216.0_f32).to_bits()),
            synthetic_node_provider_row(0, 2, 16_777_216.0_f32.to_bits()),
        ]);
        let class = MissionControlClassProjection {
            class_id: 3,
            source: MissionControlClassSource::UnitDatHighBit { header_flags: 0 },
        };

        assert_eq!(
            project_control_owner_profile_fca0(
                Some(class),
                &original_words,
                &current_words,
                &fac0_projection,
                &devices,
                &provider_status,
            ),
            Ok(current_words),
            "reverse E00 order sums to one, so profile word 6 remains capped at two"
        );
    }

    #[test]
    fn fca0_class9_returns_before_profile_or_device_inputs() {
        let original_words = [f32::NAN.to_bits(); 27];
        let current_words = [0x7f80_0000; 27];
        let fac0_projection = Err(
            MissionControlOwnerProfileLoadProjectionUnavailableReason::UnknownModelMapping {
                global_node_ordinal: None,
            },
        );
        let provider_status = MissionControlNodeProviderTableStatus::Unavailable(
            MissionControlNodeProviderTableUnavailableReason::MissingNodeData {
                unit_component_index: 0,
                source: None,
            },
        );
        let class9 = MissionControlClassProjection {
            class_id: 9,
            source: MissionControlClassSource::RootPrototypeFourCc { source_type: 0 },
        };

        assert_eq!(
            project_control_owner_profile_fca0(
                Some(class9),
                &original_words,
                &current_words,
                &fac0_projection,
                &[],
                &provider_status,
            ),
            Ok(current_words)
        );
        assert_eq!(
            project_control_owner_profile_fca0(
                None,
                &original_words,
                &current_words,
                &fac0_projection,
                &[],
                &provider_status,
            ),
            Err(MissionControlOwnerProfileFca0UnavailableReason::MissingNativeControlClass)
        );
        assert_eq!(
            project_control_owner_profile_fca0(
                Some(MissionControlClassProjection {
                    class_id: 4,
                    source: class9.source,
                }),
                &original_words,
                &current_words,
                &fac0_projection,
                &[],
                &provider_status,
            ),
            Err(MissionControlOwnerProfileFca0UnavailableReason::Fac0Unavailable(
                MissionControlOwnerProfileLoadProjectionUnavailableReason::UnknownModelMapping {
                    global_node_ordinal: None,
                }
            ))
        );
    }

    #[test]
    fn full_control_profile_marks_unknown_root_model_for_empty_table() {
        let root = control_with_synthetic_node_data(0, Vec::new(), 0);
        let (draft, assets, prototypes) =
            synthetic_control_fixture(&[None], &[1], &[0], &[0], &[1], vec![Some(root)]);

        let projection = build_control_device_projection(
            0,
            &draft,
            &assets,
            Some(&(0..prototypes.len())),
            &prototypes,
        )
        .expect("empty Control table still has an owner profile");
        assert!(projection.devices.is_empty());
        assert!(matches!(
            &projection.node_provider_status,
            MissionControlNodeProviderTableStatus::Available(rows) if rows.is_empty()
        ));
        assert_eq!(
            projection
                .owner_profile
                .expect("root owner profile")
                .load_projection,
            Err(
                MissionControlOwnerProfileLoadProjectionUnavailableReason::UnknownModelMapping {
                    global_node_ordinal: None,
                }
            )
        );
    }

    #[test]
    fn control_projection_does_not_fall_back_to_child_profile_without_id_zero() {
        let mut child = synthetic_component_control(
            1,
            vec![synthetic_control_record(19, 7, 0x20, None)],
            PreparedControlEffectSection::Parsed(Vec::new()),
        );
        child.native_profile_words = [0xC11D_0000; 27];
        let (draft, assets, prototypes) = synthetic_control_fixture(
            &[None, Some(PROTOTYPE_TYPE_INTO)],
            &[1, 1],
            &[1, 0],
            &[0, 0],
            &[1, 1],
            vec![None, Some(child)],
        );

        let projection = build_control_device_projection(
            0,
            &draft,
            &assets,
            Some(&(0..prototypes.len())),
            &prototypes,
        )
        .expect("child-only Control projection");

        assert_eq!(projection.owner_profile, None);
    }

    #[test]
    fn control_profile_cache27_tracks_initial_records_and_into_order() {
        let build = |root_records: Vec<PreparedControlTypedRecord>,
                     into_record: Option<PreparedControlTypedRecord>| {
            let mut root = control_with_synthetic_node_data(0, root_records, 1);
            root.node_data.as_mut().expect("root NDP").rows[0].mobility_per_volume = 1.0;
            let (source_types, child_counts, parent_or_links, model_nodes, controls) =
                if let Some(into_record) = into_record {
                    (
                        vec![None, Some(PROTOTYPE_TYPE_INTO)],
                        vec![1, 0],
                        vec![0, 0],
                        vec![1, 0],
                        vec![
                            Some(root),
                            Some(synthetic_component_control(
                                1,
                                vec![into_record],
                                PreparedControlEffectSection::Parsed(Vec::new()),
                            )),
                        ],
                    )
                } else {
                    (vec![None], vec![0], vec![0], vec![1], vec![Some(root)])
                };
            let (draft, mut assets, prototypes) = synthetic_control_fixture(
                &source_types,
                &vec![1; source_types.len()],
                &child_counts,
                &parent_or_links,
                &model_nodes,
                controls,
            );
            attach_synthetic_model(&mut assets, 0, &[synthetic_node38(0, 0, [true; 3])]);
            assets.models[0].validated.slots[0].opaque =
                [2.0_f32.to_bits(), 3.0_f32.to_bits(), 0, 0, 0];
            build_control_device_projection(
                0,
                &draft,
                &assets,
                Some(&(0..prototypes.len())),
                &prototypes,
            )
            .expect("synthetic profile-cache projection")
            .owner_profile
            .expect("synthetic owner profile")
        };

        assert_eq!(
            build(
                vec![
                    synthetic_control_record(27, 0, 2.0_f32.to_bits(), None),
                    synthetic_control_record(27, 0, 5.0_f32.to_bits(), None),
                ],
                None,
            )
            .load_projection
            .expect("last initial tag-27 projection")
            .row_20_bits,
            [13.0_f32.to_bits()],
            "the last initial tag-27 constructor owns cache +0x0c"
        );
        assert_eq!(
            build(
                vec![synthetic_control_record(27, 0, 2.0_f32.to_bits(), None)],
                Some(synthetic_control_record(19, 0, 7.0_f32.to_bits(), None)),
            )
            .load_projection
            .expect("non-tag-27 INTO projection")
            .row_20_bits,
            [7.0_f32.to_bits()],
            "INTO with a different new tag keeps the previous tag-27 cache"
        );
        assert_eq!(
            build(
                vec![synthetic_control_record(27, 0, 2.0_f32.to_bits(), None)],
                Some(synthetic_control_record(27, 0, 7.0_f32.to_bits(), None)),
            )
            .load_projection
            .expect("tag-27 INTO projection")
            .row_20_bits,
            [17.0_f32.to_bits()],
            "INTO tag 27 updates an allocated cache"
        );
        assert_eq!(
            build(
                vec![synthetic_control_record(19, 0, 2.0_f32.to_bits(), None)],
                Some(synthetic_control_record(27, 0, 7.0_f32.to_bits(), None)),
            )
            .load_projection,
            Err(MissionControlOwnerProfileLoadProjectionUnavailableReason::MissingProfileCacheOnInto),
            "INTO tag 27 cannot create a missing cache"
        );
        assert_eq!(
            build(
                vec![synthetic_control_record(19, 0, 2.0_f32.to_bits(), None)],
                None,
            )
            .load_projection
            .expect("profile without tag 27 projection")
            .row_20_bits,
            [3.0_f32.to_bits()],
            "without tag 27 native FAC0 has no cache"
        );
    }

    #[test]
    fn control_profile_cache27_missing_into_remains_unavailable_after_later_append() {
        let mut cache = Ok(None);
        update_control_profile_cache27_on_into(
            &mut cache,
            &synthetic_control_record(27, 0, 3.0_f32.to_bits(), None),
        );
        initialize_control_profile_cache27(
            &mut cache,
            &synthetic_control_record(27, 0, 5.0_f32.to_bits(), None),
        );
        assert_eq!(
            cache,
            Err(MissionControlOwnerProfileLoadProjectionUnavailableReason::MissingProfileCacheOnInto)
        );
    }

    #[test]
    fn projectile_resistance_preserves_native_cache_states() {
        use MissionControlOwnerProfileLoadProjectionUnavailableReason as Reason;

        let mut cache = Ok(None);
        assert_eq!(projectile_resistance_from_cache27(cache.clone()), Ok(None));
        let mut tag = synthetic_control_record(27, 0, 0x4120_0000, None);
        tag.fixed_words[12] = 0x3f00_0000;
        tag.fixed_words[13] = 0x3e80_0000;
        initialize_control_profile_cache27(&mut cache, &tag);
        assert_eq!(
            projectile_resistance_from_cache27(cache.clone()),
            Ok(Some([0x3f00_0000, 0x3e80_0000]))
        );
        update_control_profile_cache27_on_into(
            &mut cache,
            &synthetic_control_record(19, 0, 0, None),
        );
        assert_eq!(
            projectile_resistance_from_cache27(cache.clone()),
            Ok(Some([0x3f00_0000, 0x3e80_0000]))
        );
        tag.fixed_words[12] = 0x4000_0000;
        tag.fixed_words[13] = 0x3d80_0000;
        update_control_profile_cache27_on_into(&mut cache, &tag);
        assert_eq!(
            projectile_resistance_from_cache27(cache),
            Ok(Some([0x4000_0000, 0x3d80_0000]))
        );

        let mut missing = Ok(None);
        update_control_profile_cache27_on_into(&mut missing, &tag);
        initialize_control_profile_cache27(&mut missing, &tag);
        assert_eq!(
            projectile_resistance_from_cache27(missing),
            Err(Reason::MissingProfileCacheOnInto)
        );

        let mut table =
            synthetic_control_device_table(MissionControlDeviceTableStatus::Available(Vec::new()));
        for (projection, legacy) in [
            (Ok(None), None),
            (Ok(Some([1, 2])), Some([1, 2])),
            (Err(Reason::MissingProfileCacheOnInto), None),
        ] {
            table.projectile_resistance = projection;
            assert_eq!(table.projectile_resistance_bits(), legacy);
        }
    }

    #[test]
    fn control_load_profile_projection_matches_native_fac0_vector() {
        let mut original_words = [0; 27];
        original_words[26] = 2000.0_f32.to_bits();
        let mut current_words = [0; 27];
        current_words[26] = (-999.0_f32).to_bits();
        let mut rows = vec![
            synthetic_node_provider_row(0, 0, 1.0_f32.to_bits()),
            synthetic_node_provider_row(0, 1, 1.0_f32.to_bits()),
        ];
        rows[0].source_row.mobility_per_volume = 2.0;
        rows[1].source_row.mobility_per_volume = 3.0;
        rows[0].current_amount_bits = 123.0_f32.to_bits();
        rows[1].current_amount_bits = 456.0_f32.to_bits();
        let mut key_one =
            synthetic_effective_control_device(19, 19, 99.0_f32.to_bits(), None, None);
        key_one.key = 1;
        key_one.descriptor.fixed_words[7] = 5.25_f32.to_bits();
        let mut key_zero =
            synthetic_effective_control_device(19, 19, 101.0_f32.to_bits(), None, None);
        key_zero.key = 0;
        key_zero.descriptor.fixed_words[7] = 0.5_f32.to_bits();
        let model = synthetic_profile_model([7.0_f32.to_bits(), 11.0_f32.to_bits()]);
        let slot = fparkan_msh::node_property::NodePropertySource {
            scale: [2.0_f32.to_bits(), 3.0_f32.to_bits(), 5.0_f32.to_bits()],
            ..synthetic_profile_source(&model)
        };

        let projection = project_control_load_profile(
            &original_words,
            &mut current_words,
            &rows,
            &[key_one, key_zero],
            Some(&[Some(slot); 2]),
            &[1, 0],
            Ok(Some(2.0_f32.to_bits())),
        )
        .expect("native FAC0 load vector");

        assert_eq!(projection.aggregate_530_bits, 84.0_f32.to_bits());
        assert_eq!(projection.aggregate_534_bits, 660.0_f32.to_bits());
        assert_eq!(projection.aggregate_538_bits, 1823.75_f32.to_bits());
        assert_eq!(
            projection.row_20_bits,
            [744.5_f32.to_bits(), 1079.25_f32.to_bits()]
        );
        assert_eq!(current_words[26], 1166.25_f32.to_bits());
        assert_eq!(original_words[26], 2000.0_f32.to_bits());
        assert_eq!(rows[0].current_amount_bits, 123.0_f32.to_bits());
        assert_eq!(rows[1].current_amount_bits, 456.0_f32.to_bits());
    }

    #[test]
    fn control_load_profile_projection_matches_native_cache_and_clamp_vectors() {
        let mut row = synthetic_node_provider_row(0, 0, 1.0_f32.to_bits());
        row.source_row.mobility_per_volume = 1.0;
        let rows = [row];
        let model = synthetic_profile_model([7.0_f32.to_bits(), 11.0_f32.to_bits()]);
        let slots = [Some(fparkan_msh::node_property::NodePropertySource {
            scale: [2.0_f32.to_bits(), 3.0_f32.to_bits(), 5.0_f32.to_bits()],
            ..synthetic_profile_source(&model)
        })];
        let component_ids = [0];
        for (cache, expected_row, expected_final) in [
            (Ok(None), 330.0_f32.to_bits(), 1000.0_f32.to_bits()),
            (
                Ok(Some(0.0_f32.to_bits())),
                330.0_f32.to_bits(),
                1000.0_f32.to_bits(),
            ),
            (
                Ok(Some(2.0_f32.to_bits())),
                414.0_f32.to_bits(),
                916.0_f32.to_bits(),
            ),
        ] {
            let mut original_words = [0; 27];
            original_words[26] = 1000.0_f32.to_bits();
            let mut current_words = original_words;
            let projection = project_control_load_profile(
                &original_words,
                &mut current_words,
                &rows,
                &[],
                Some(&slots),
                &component_ids,
                cache,
            )
            .expect("cache load vector");
            assert_eq!(projection.row_20_bits, [expected_row]);
            assert_eq!(projection.aggregate_530_bits, 42.0_f32.to_bits());
            assert_eq!(projection.aggregate_534_bits, 330.0_f32.to_bits());
            assert_eq!(projection.aggregate_538_bits, expected_row);
            assert_eq!(current_words[26], expected_final);
        }

        let original_words = [0; 27];
        let mut current_words = original_words;
        let projection = project_control_load_profile(
            &original_words,
            &mut current_words,
            &rows,
            &[],
            Some(&slots),
            &[1],
            Ok(None),
        )
        .expect("negative-clamp vector");
        assert_eq!(projection.aggregate_538_bits, 330.0_f32.to_bits());
        assert_eq!(current_words[26], 0.0_f32.to_bits());
    }

    #[test]
    fn control_load_profile_projection_preserves_signed_zero_and_reports_unknown_mapping() {
        let mut original_words = [0; 27];
        original_words[26] = 0x8000_0000;
        let mut current_words = original_words;
        let projection = project_control_load_profile(
            &original_words,
            &mut current_words,
            &[],
            &[],
            Some(&[]),
            &[],
            Ok(None),
        )
        .expect("known empty model without provider rows");
        assert_eq!(projection.aggregate_530_bits, 0.0_f32.to_bits());
        assert_eq!(projection.aggregate_534_bits, 0.0_f32.to_bits());
        assert_eq!(projection.aggregate_538_bits, 0.0_f32.to_bits());
        assert_eq!(current_words[26], 0x8000_0000);

        let mut original_words = [0; 27];
        original_words[26] = (-5.0_f32).to_bits();
        let mut current_words = [0; 27];
        current_words[26] = (-999.0_f32).to_bits();
        let model = synthetic_profile_model([0; 2]);
        let slot = synthetic_profile_source(&model);
        assert_eq!(
            project_control_load_profile(
                &original_words,
                &mut current_words,
                &[],
                &[],
                None,
                &[],
                Ok(None),
            ),
            Err(
                MissionControlOwnerProfileLoadProjectionUnavailableReason::UnknownModelMapping {
                    global_node_ordinal: None,
                }
            )
        );
        assert_eq!(current_words[26], (-999.0_f32).to_bits());

        let rows = [
            synthetic_node_provider_row(0, 0, 1.0_f32.to_bits()),
            synthetic_node_provider_row(0, 1, 1.0_f32.to_bits()),
        ];
        let mut original_words = [0; 27];
        original_words[26] = 100.0_f32.to_bits();
        let mut current_words = [0; 27];
        current_words[26] = (-999.0_f32).to_bits();
        assert_eq!(
            project_control_load_profile(
                &original_words,
                &mut current_words,
                &rows,
                &[],
                Some(&[Some(slot), None]),
                &[0, 0],
                Ok(None),
            ),
            Err(
                MissionControlOwnerProfileLoadProjectionUnavailableReason::UnknownModelMapping {
                    global_node_ordinal: Some(1),
                }
            )
        );
        assert_eq!(current_words[26], (-999.0_f32).to_bits());

        let negative_scales = [
            1.0_f32.to_bits(),
            (-1.0_f32).to_bits(),
            (-1.0_f32).to_bits(),
        ];
        let mut absent = synthetic_profile_model([0; 2]);
        absent.nodes_raw[8..10].copy_from_slice(&u16::MAX.to_le_bytes());
        let source = fparkan_msh::node_property::NodePropertySource {
            scale: negative_scales,
            ..synthetic_profile_source(&absent)
        };
        let mut stack = fparkan_x87::X87Stack::EMPTY;
        let mut scratch = fparkan_msh::node_property::NodePropertyScratch::default();
        for selector in [0x10, 0x0f] {
            assert_eq!(
                control_profile::node_geometry(source, selector, &mut stack, &mut scratch),
                Some(0.0_f32.to_bits())
            );
        }
    }

    #[test]
    fn control_load_profile_projection_preserves_native_order_and_rejects_unsupported_inputs() {
        let mut rows = (0..3)
            .map(|index| synthetic_node_provider_row(0, index, 1.0_f32.to_bits()))
            .collect::<Vec<_>>();
        for (row, mobility) in rows.iter_mut().zip([16_777_216.0_f32, 1.0, -16_777_216.0]) {
            row.source_row.mobility_per_volume = mobility;
        }
        let mut original_words = [0; 27];
        original_words[26] = 10.0_f32.to_bits();
        let mut current_words = original_words;
        let model = synthetic_profile_model([0, 1.0_f32.to_bits()]);
        let slot = synthetic_profile_source(&model);
        let projection = project_control_load_profile(
            &original_words,
            &mut current_words,
            &rows,
            &[],
            Some(&[Some(slot); 3]),
            &[1, 1, 1],
            Ok(None),
        )
        .expect("ordered rounding vector");
        assert_eq!(
            projection.row_20_bits,
            [
                16_777_216.0_f32.to_bits(),
                1.0_f32.to_bits(),
                (-16_777_216.0_f32).to_bits()
            ]
        );
        assert_eq!(projection.aggregate_534_bits, 3.0_f32.to_bits());
        assert_eq!(projection.aggregate_538_bits, 0.0_f32.to_bits());
        assert_eq!(current_words[26], 10.0_f32.to_bits());

        let one_row = [synthetic_node_provider_row(0, 0, 1.0_f32.to_bits())];
        let mut out_of_range = synthetic_effective_control_device(19, 19, 0, None, None);
        out_of_range.key = 1;
        let mut original_words = [0; 27];
        original_words[26] = 10.0_f32.to_bits();
        let mut current_words = original_words;
        assert_eq!(
            project_control_load_profile(
                &original_words,
                &mut current_words,
                &one_row,
                &[out_of_range],
                Some(&[Some(slot)]),
                &[1],
                Ok(None),
            ),
            Err(
                MissionControlOwnerProfileLoadProjectionUnavailableReason::ProviderKeyOutOfRange {
                    key: 1,
                    row_count: 1,
                }
            )
        );
        assert_eq!(current_words[26], 10.0_f32.to_bits());

        let mut unsupported_row = one_row;
        unsupported_row[0].source_row.mobility_per_volume = f32::INFINITY;
        assert_eq!(
            project_control_load_profile(
                &original_words,
                &mut current_words,
                &unsupported_row,
                &[],
                Some(&[Some(slot)]),
                &[1],
                Ok(None),
            ),
            Err(
                MissionControlOwnerProfileLoadProjectionUnavailableReason::UnsupportedFloat {
                    field: "provider row +0x20 base",
                }
            )
        );
        assert_eq!(current_words[26], 10.0_f32.to_bits());

        assert_eq!(
            project_control_load_profile(
                &original_words,
                &mut current_words,
                &[],
                &[],
                Some(&[]),
                &[],
                Err(MissionControlOwnerProfileLoadProjectionUnavailableReason::MissingProfileCacheOnInto),
            ),
            Err(MissionControlOwnerProfileLoadProjectionUnavailableReason::MissingProfileCacheOnInto)
        );
        assert_eq!(current_words[26], 10.0_f32.to_bits());
    }

    #[test]
    fn control_profile_node_geometry_uses_native_slot68_and_tracks_absence() {
        let mut model = synthetic_profile_model([7.0_f32.to_bits(), 11.0_f32.to_bits()]);
        let mut stack = fparkan_x87::X87Stack::EMPTY;
        let mut scratch = fparkan_msh::node_property::NodePropertyScratch::default();
        for (selector, expected) in [(0x10, 11.0_f32), (0x0f, 7.0)] {
            assert_eq!(
                control_profile::node_geometry(
                    synthetic_profile_source(&model),
                    selector,
                    &mut stack,
                    &mut scratch
                ),
                Some(expected.to_bits())
            );
        }
        model.nodes_raw[8..10].copy_from_slice(&1_u16.to_le_bytes());
        assert_eq!(
            control_profile::node_geometry(
                synthetic_profile_source(&model),
                0x10,
                &mut stack,
                &mut scratch
            ),
            None
        );
        model.nodes_raw[8..10].copy_from_slice(&u16::MAX.to_le_bytes());
        assert_eq!(
            control_profile::node_geometry(
                synthetic_profile_source(&model),
                0x10,
                &mut stack,
                &mut scratch
            ),
            Some(0)
        );
        assert!(
            control_profile::node_property_source(&model, 1, 0, CONTROL_LOAD_FAC0_SCALE_BITS)
                .is_none()
        );
        model.node_stride = 37;
        assert!(
            control_profile::node_property_source(&model, 0, 0, CONTROL_LOAD_FAC0_SCALE_BITS)
                .is_none()
        );
    }

    #[test]
    fn synthetic_node_provider_projection_keeps_native_rows_separate_from_mesh_keys() {
        let controls = vec![
            Some(control_with_synthetic_node_data(
                0,
                vec![synthetic_control_record(26, 1, 2.0_f32.to_bits(), None)],
                2,
            )),
            Some(control_with_synthetic_node_data(
                1,
                vec![synthetic_control_record(26, 0, 3.0_f32.to_bits(), None)],
                7,
            )),
            Some(control_with_synthetic_node_data(
                2,
                vec![synthetic_control_record(26, 5, 4.0_f32.to_bits(), None)],
                3,
            )),
            Some(control_with_synthetic_node_data(
                3,
                vec![synthetic_control_record(26, 0, 5.0_f32.to_bits(), None)],
                2,
            )),
            Some(control_with_synthetic_node_data(
                4,
                vec![synthetic_control_record(26, 0, 6.0_f32.to_bits(), None)],
                6,
            )),
            Some(control_with_synthetic_node_data(
                5,
                vec![synthetic_control_record(26, 1, 6.0_f32.to_bits(), None)],
                5,
            )),
            Some(control_with_synthetic_node_data(
                6,
                vec![synthetic_control_record(26, 1, 7.0_f32.to_bits(), None)],
                4,
            )),
        ];
        let (status, node_provider_status) = synthetic_control_projection(
            &[
                None,
                Some(PROTOTYPE_TYPE_INTO),
                Some(PROTOTYPE_TYPE_EXTO),
                Some(PROTOTYPE_TYPE_EXTO),
                Some(PROTOTYPE_TYPE_EXTO),
                None,
                None,
            ],
            &[1, 1, 1, 1, 1, 0, 1],
            &[4, 0, 1, 0, 0, 1, 0],
            &[0, -1, 2, 0, -1, 0, 0],
            &[1, 1, 4, 2, 1, 1, 1],
            controls,
        );
        let table = synthetic_control_device_table_with_providers(status, node_provider_status);
        let MissionControlNodeProviderTableStatus::Available(rows) = &table.node_provider_status
        else {
            panic!(
                "synthetic provider rows should be available: {:?}",
                table.node_provider_status
            );
        };

        // Root contributes all rows, INTO contributes none, and each mounted
        // EXTO skips its local row zero. The EXTO with C4=FFFFFFFF contributes
        // no provider rows. The kind-zero component and its child are absent
        // from the native active-component walk.
        assert_eq!(rows.len(), 5);
        assert_eq!(
            rows.iter()
                .map(|row| (row.unit_component_index, row.source_row_index))
                .collect::<Vec<_>>(),
            [(0, 0), (0, 1), (2, 1), (2, 2), (3, 1)]
        );
        assert!(rows
            .iter()
            .all(|row| row.initial_type1_value_bits == 1.0_f32.to_bits()));

        let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
            panic!("synthetic devices should be available: {:?}", table.status);
        };
        assert_eq!(
            devices.iter().map(|device| device.key).collect::<Vec<_>>(),
            [1, u32::MAX, 5, 0, u32::MAX]
        );
        assert_eq!(
            query_control_device_table_selector(&table, 0, 0xe00)
                .expect("root tag-26 selector")
                .map(f32::to_bits),
            Some(2.0_f32.to_bits())
        );
        // Device keys still use the confirmed MSH mapping. The provider list
        // is the real concatenated NDP row count, so no model-node padding or
        // second key remap hides an out-of-range key.
        assert_eq!(
            query_control_device_table_selector(&table, 2, 0xe00),
            Err(ControlResourceAccessError::NodeProviderKeyOutOfRange {
                key: 5,
                row_count: 5
            })
        );
        assert_eq!(
            query_control_device_table_selector(&table, 3, 0xe00),
            Ok(Some(5.0))
        );
        assert_eq!(
            query_control_device_table_selector(&table, 4, 0xe00),
            Err(ControlResourceAccessError::NodeProviderKeyOutOfRange {
                key: u32::MAX,
                row_count: 5
            })
        );
    }

    #[test]
    fn synthetic_node_provider_projection_joins_flat_mesh_metadata_by_global_ordinal() {
        let mut controls = vec![
            Some(control_with_synthetic_node_data(0, Vec::new(), 3)),
            Some(control_with_synthetic_node_data(1, Vec::new(), 3)),
        ];
        controls[0]
            .as_mut()
            .expect("root component control")
            .node_data
            .as_mut()
            .expect("root NDP")
            .rows[0]
            .max_volume = 0.0;
        let (draft, mut assets, prototypes) = synthetic_control_fixture(
            // Even if the root's registry prototype is typed EXTO, its model
            // contributes every source node; only mounted EXTO rows skip node 0.
            &[Some(PROTOTYPE_TYPE_EXTO), Some(PROTOTYPE_TYPE_EXTO)],
            &[1, 1],
            &[1, 0],
            &[0, 1],
            &[2, 3],
            controls,
        );
        attach_synthetic_model(
            &mut assets,
            0,
            &[
                synthetic_node38(0x0701, 0xffff, [true, true, false]),
                synthetic_node38(0x0081, 0, [false, true, true]),
            ],
        );
        attach_synthetic_model(
            &mut assets,
            1,
            &[
                synthetic_node38(0, 0xffff, [true, false, false]),
                synthetic_node38(0x0200, 0, [true, false, true]),
                synthetic_node38(0x0400, 0xffff, [true, true, true]),
            ],
        );

        let projection = build_control_device_projection(
            0,
            &draft,
            &assets,
            Some(&(0..prototypes.len())),
            &prototypes,
        )
        .expect("synthetic Control projection");
        let MissionControlNodeProviderTableStatus::Available(rows) =
            projection.node_provider_status
        else {
            panic!("synthetic provider rows should be available");
        };

        assert_eq!(rows.len(), 5);
        assert_eq!(
            rows.iter()
                .map(|row| (row.unit_component_index, row.source_row_index))
                .collect::<Vec<_>>(),
            [(0, 0), (0, 1), (0, 2), (1, 1), (1, 2)]
        );
        assert_eq!(
            rows.iter()
                .map(|row| row.initial_mesh_state)
                .collect::<Vec<_>>(),
            [
                Some(MissionControlNodeInitialMeshState {
                    parent_index: -1,
                    flags: 0x0f,
                    stage_count: 2,
                }),
                Some(MissionControlNodeInitialMeshState {
                    parent_index: 0,
                    flags: 0,
                    stage_count: 1,
                }),
                // This row is still from the root NDP. The native global
                // ordinal has moved on to the first non-root EXTO mesh node.
                Some(MissionControlNodeInitialMeshState {
                    parent_index: 1,
                    flags: 1,
                    stage_count: 1,
                }),
                Some(MissionControlNodeInitialMeshState {
                    parent_index: 0,
                    flags: 4,
                    stage_count: 3,
                }),
                None,
            ]
        );
        assert!(rows[..4].iter().all(|row| row.initial_mesh_state.is_some()));
        assert_eq!(
            rows.iter()
                .map(|row| row.initial_amount_bits)
                .collect::<Vec<_>>(),
            [
                0.0_f32.to_bits(),
                101.0_f32.to_bits(),
                102.0_f32.to_bits(),
                101.0_f32.to_bits(),
                102.0_f32.to_bits(),
            ]
        );
        assert_eq!(rows[0].initial_type1_value_bits, 1.0_f32.to_bits());
    }

    #[test]
    fn missing_initial_mesh_metadata_keeps_provider_query_available() {
        let mut device = synthetic_effective_control_device(
            26,
            26,
            2.0_f32.to_bits(),
            Some(3.0_f32.to_bits()),
            None,
        );
        device.key = 0;
        device.descriptor.fixed_words[1] = 0;
        let provider = synthetic_node_provider_row(0, 0, 2.0_f32.to_bits());
        assert_eq!(provider.initial_mesh_state, None);
        let table = synthetic_control_device_table_with_providers(
            MissionControlDeviceTableStatus::Available(vec![device]),
            MissionControlNodeProviderTableStatus::Available(vec![provider]),
        );

        assert_eq!(
            query_control_device_table_selector(&table, 0, 0xe00)
                .expect("NDP query remains independent of the MSH projection"),
            Some(12.0)
        );
    }

    #[test]
    fn factory5_e00_uses_provider_times_coefficient_only() {
        let mut device = synthetic_effective_control_device(
            5,
            5,
            3.0_f32.to_bits(),
            Some(17.0_f32.to_bits()),
            None,
        );
        device.descriptor.fixed_words[8] = 13.0_f32.to_bits();
        let table = synthetic_control_device_table_with_providers(
            MissionControlDeviceTableStatus::Available(vec![device]),
            MissionControlNodeProviderTableStatus::Available(vec![
                synthetic_node_provider_row(0, 0, 1.0_f32.to_bits()),
                synthetic_node_provider_row(0, 1, 2.0_f32.to_bits()),
                synthetic_node_provider_row(0, 2, 7.0_f32.to_bits()),
            ]),
        );

        assert_eq!(
            query_control_device_table_selector(&table, 0, 0xe00)
                .expect("factory-5 E00 query")
                .map(f32::to_bits),
            Some(21.0_f32.to_bits()),
            "E00 uses the provider row and coefficient, without the multiplier or descriptor word 8"
        );
    }

    #[test]
    fn e00_common_reader_covers_current_tags_and_both_factories() {
        let devices = [(5, 5), (5, 26), (26, 5), (26, 26)]
            .into_iter()
            .map(|(current_tag, factory_tag)| {
                let mut device = synthetic_effective_control_device(
                    factory_tag,
                    current_tag,
                    3.0_f32.to_bits(),
                    Some(17.0_f32.to_bits()),
                    None,
                );
                device.descriptor.fixed_words[8] = 13.0_f32.to_bits();
                device
            })
            .collect();
        let table = synthetic_control_device_table_with_providers(
            MissionControlDeviceTableStatus::Available(devices),
            MissionControlNodeProviderTableStatus::Available(vec![
                synthetic_node_provider_row(0, 0, 1.0_f32.to_bits()),
                synthetic_node_provider_row(0, 1, 2.0_f32.to_bits()),
                synthetic_node_provider_row(0, 2, 7.0_f32.to_bits()),
            ]),
        );

        for (device_index, (current_tag, factory_tag)) in
            [(5, 5), (5, 26), (26, 5), (26, 26)].into_iter().enumerate()
        {
            let expected = if current_tag == 5 { 21.0 } else { 357.0 };
            assert_eq!(
                query_control_device_table_selector(&table, device_index, 0xe00)
                    .expect("shared E00 factory getter"),
                Some(expected),
                "current tag {current_tag}, factory tag {factory_tag}"
            );
        }
    }

    #[test]
    fn native_mesh_metadata_maps_control_flags_and_parent_words() {
        assert_eq!(control_flags_from_node38_header(0x0701), 0x0f);
        assert_eq!(control_flags_from_node38_header(0x0781), 0x07);

        assert_eq!(native_mesh_parent_index(0xffff, 0, None), Some(-1));
        assert_eq!(native_mesh_parent_index(0, 0, Some(0)), Some(0));
        assert_eq!(native_mesh_parent_index(0xffff, 21, None), Some(20));
        assert_eq!(native_mesh_parent_index(1, 21, None), Some(22));
        assert_eq!(native_mesh_parent_index(0xfffe, 21, None), Some(65_555));
        assert_eq!(native_mesh_parent_index(0x8000, 21, None), Some(32_789));
        assert_eq!(native_mesh_parent_index(0, 21, Some(7)), Some(7));
        assert_eq!(native_mesh_parent_index(0, 21, None), None);
    }

    #[test]
    fn missing_node_provider_does_not_hide_aggregate_queries() {
        let controls = vec![Some(synthetic_component_control(
            0,
            vec![
                synthetic_control_record(26, 0, 2.0_f32.to_bits(), None),
                synthetic_control_record(19, 1, 4.0_f32.to_bits(), None),
            ],
            PreparedControlEffectSection::Parsed(Vec::new()),
        ))];
        let (status, node_provider_status) =
            synthetic_control_projection(&[None], &[1], &[0], &[0], &[1], controls);
        let table = synthetic_control_device_table_with_providers(status, node_provider_status);
        assert!(matches!(
            &table.node_provider_status,
            MissionControlNodeProviderTableStatus::Unavailable(
                MissionControlNodeProviderTableUnavailableReason::MissingNodeData {
                    unit_component_index: 0,
                    ..
                }
            )
        ));
        assert_eq!(
            query_control_device_table_resource(&table, 1)
                .expect("aggregate selector 1 remains available")
                .map(f32::to_bits),
            Some(1.0_f32.to_bits())
        );
        assert_eq!(
            query_control_device_table_resource(&table, 2)
                .expect("aggregate selector 2 remains available")
                .map(f32::to_bits),
            Some(4.0_f32.to_bits())
        );
        assert!(matches!(
            query_control_device_table_selector(&table, 0, 0xe00),
            Err(ControlResourceAccessError::NodeProviderTableUnavailable(_))
        ));
    }

    #[test]
    fn mounted_exto_requires_a_row_before_native_skip_first() {
        let controls = vec![
            Some(control_with_synthetic_node_data(
                0,
                vec![synthetic_control_record(26, 0, 1.0_f32.to_bits(), None)],
                0,
            )),
            Some(control_with_synthetic_node_data(1, Vec::new(), 0)),
        ];
        let (_, node_provider_status) = synthetic_control_projection(
            &[None, Some(PROTOTYPE_TYPE_EXTO)],
            &[1, 1],
            &[1, 0],
            &[0, 0],
            &[2, 2],
            controls,
        );
        assert_eq!(
            node_provider_status,
            MissionControlNodeProviderTableStatus::Unavailable(
                MissionControlNodeProviderTableUnavailableReason::MissingExToRootRow {
                    unit_component_index: 1,
                }
            )
        );

        // An empty root table is legal, and a mounted EXTO with exactly its
        // root row skips that row and contributes an empty range.
        let controls = vec![
            Some(control_with_synthetic_node_data(
                0,
                vec![synthetic_control_record(26, 0, 1.0_f32.to_bits(), None)],
                0,
            )),
            Some(control_with_synthetic_node_data(1, Vec::new(), 1)),
        ];
        let (_, node_provider_status) = synthetic_control_projection(
            &[None, Some(PROTOTYPE_TYPE_EXTO)],
            &[1, 1],
            &[1, 0],
            &[0, 0],
            &[2, 2],
            controls,
        );
        assert_eq!(
            node_provider_status,
            MissionControlNodeProviderTableStatus::Available(Vec::new())
        );
    }

    #[test]
    fn indexed_node_provider_query_handles_current_tags_and_factory_scope() {
        let available = MissionControlNodeProviderTableStatus::Available(vec![
            synthetic_node_provider_row(0, 0, 1.0_f32.to_bits()),
            synthetic_node_provider_row(0, 1, 1.0_f32.to_bits()),
            synthetic_node_provider_row(0, 2, 1.0_f32.to_bits()),
        ]);
        let table = synthetic_control_device_table_with_providers(
            MissionControlDeviceTableStatus::Available(vec![
                synthetic_effective_control_device(
                    26,
                    26,
                    2.0_f32.to_bits(),
                    Some(3.0_f32.to_bits()),
                    None,
                ),
                synthetic_effective_control_device(
                    26,
                    19,
                    4.0_f32.to_bits(),
                    Some(5.0_f32.to_bits()),
                    None,
                ),
                synthetic_effective_control_device(
                    26,
                    5,
                    1.0_f32.to_bits(),
                    Some(1.0_f32.to_bits()),
                    None,
                ),
                synthetic_effective_control_device(
                    9,
                    26,
                    1.0_f32.to_bits(),
                    Some(1.0_f32.to_bits()),
                    Some(0.5_f32.to_bits()),
                ),
            ]),
            available,
        );
        assert_eq!(
            query_control_device_table_selector(&table, 0, 0xe00)
                .expect("tag-26 query")
                .map(f32::to_bits),
            Some(6.0_f32.to_bits())
        );
        assert_eq!(
            query_control_device_table_selector(&table, 1, 0xe00),
            Ok(None)
        );
        for tag in [10, 21] {
            let mut unsupported = table.clone();
            let MissionControlDeviceTableStatus::Available(entries) = &mut unsupported.status
            else {
                unreachable!();
            };
            entries[1].descriptor.tag = tag;
            assert_eq!(
                query_control_device_table_selector(&unsupported, 1, 0xe00),
                Err(ControlResourceAccessError::UnsupportedCurrentTag { tag })
            );
        }
        let mut current_tag5_factory9 = table.clone();
        let MissionControlDeviceTableStatus::Available(entries) = &mut current_tag5_factory9.status
        else {
            unreachable!();
        };
        entries[3].descriptor.tag = 5;
        assert_eq!(
            query_control_device_table_selector(&current_tag5_factory9, 3, 0xe00),
            Err(ControlResourceAccessError::UnsupportedFactoryTag { factory_tag: 9 })
        );
        assert_eq!(
            query_control_device_table_selector(&table, 3, 0xe00),
            Err(ControlResourceAccessError::UnsupportedFactoryTag { factory_tag: 9 })
        );
        assert_eq!(
            query_control_device_table_selector(&table, 0, 1),
            Err(ControlResourceAccessError::UnsupportedSelector(1))
        );
        assert_eq!(
            query_control_device_table_selector(&table, 8, 0xe00),
            Err(ControlResourceAccessError::DeviceIndexOutOfRange {
                device_index: 8,
                device_count: 4
            })
        );
    }

    #[test]
    fn indexed_provider_value_query_400_reads_current_value_by_device_key() {
        let mut device = synthetic_effective_control_device(2, 99, 9.0_f32.to_bits(), None, None);
        device.key = 1;
        device.native_word_50_bits = Some(0);
        device.coefficient_bits = None;
        device.descriptor.fixed_words[8] = 13.0_f32.to_bits();
        let table = synthetic_control_device_table_with_providers(
            MissionControlDeviceTableStatus::Available(vec![device]),
            MissionControlNodeProviderTableStatus::Available(vec![
                synthetic_node_provider_row(0, 0, 0.125_f32.to_bits()),
                synthetic_node_provider_row(0, 1, 0.625_f32.to_bits()),
                synthetic_node_provider_row(0, 2, 0.875_f32.to_bits()),
            ]),
        );

        assert_eq!(
            query_control_device_table_selector(&table, 0, 0x400),
            Ok(Some(0.625_f32)),
            "selector 0x400 returns the current type-1 value at the device's provider key"
        );

        let mut negative_zero = table.clone();
        let MissionControlNodeProviderTableStatus::Available(rows) =
            &mut negative_zero.node_provider_status
        else {
            unreachable!();
        };
        rows[1].current_type1_value_bits = (-0.0_f32).to_bits();
        assert_eq!(
            query_control_device_table_selector(&negative_zero, 0, 0x400)
                .expect("negative-zero provider value")
                .map(f32::to_bits),
            Some((-0.0_f32).to_bits())
        );

        let reason = MissionControlNodeProviderTableUnavailableReason::MissingNodeData {
            unit_component_index: 0,
            source: None,
        };
        let unavailable = synthetic_control_device_table_with_providers(
            table.status.clone(),
            MissionControlNodeProviderTableStatus::Unavailable(reason.clone()),
        );
        assert_eq!(
            query_control_device_table_selector(&unavailable, 0, 0x400),
            Err(ControlResourceAccessError::NodeProviderTableUnavailable(
                reason
            ))
        );

        let mut out_of_range = table.clone();
        let MissionControlDeviceTableStatus::Available(devices) = &mut out_of_range.status else {
            unreachable!();
        };
        devices[0].key = 3;
        assert_eq!(
            query_control_device_table_selector(&out_of_range, 0, 0x400),
            Err(ControlResourceAccessError::NodeProviderKeyOutOfRange {
                key: 3,
                row_count: 3,
            })
        );
    }

    #[test]
    fn synthetic_into_builder_appends_all_rows_and_overrides_only_first_record() {
        let append = synthetic_control_table(
            &[None, Some(PROTOTYPE_TYPE_INTO)],
            &[1, 1],
            &[1, 0],
            &[0, 0],
            &[1, 0],
            vec![
                None,
                Some(synthetic_component_control(
                    1,
                    vec![
                        synthetic_control_record(19, 0, 0x10, None),
                        synthetic_control_record(19, 2, 0x20, None),
                    ],
                    PreparedControlEffectSection::Parsed(Vec::new()),
                )),
            ],
        );
        let MissionControlDeviceTableStatus::Available(appended) = append else {
            panic!("synthetic INTO sentinel should append: {append:?}");
        };
        assert_eq!(appended.len(), 2);
        assert_eq!(
            appended.iter().map(|entry| entry.key).collect::<Vec<_>>(),
            [u32::MAX, 2]
        );
        assert_eq!(
            appended
                .iter()
                .map(|entry| entry.descriptor_provenance.typed_record_index)
                .collect::<Vec<_>>(),
            [0, 1]
        );

        let override_table = synthetic_control_table(
            &[None, Some(PROTOTYPE_TYPE_INTO), Some(PROTOTYPE_TYPE_INTO)],
            &[1, 1, 1],
            &[2, 0, 0],
            &[0, 0, 1],
            &[1, 0, 0],
            vec![
                Some(synthetic_component_control(
                    0,
                    vec![
                        synthetic_control_record(19, 11, 0x10, None),
                        synthetic_control_record(19, 12, 0x20, None),
                    ],
                    PreparedControlEffectSection::Parsed(Vec::new()),
                )),
                Some(synthetic_component_control(
                    1,
                    vec![
                        synthetic_control_record(21, 99, 0xA1, Some(0x77)),
                        synthetic_control_record(25, 88, 0xA2, Some(0x88)),
                    ],
                    PreparedControlEffectSection::Parsed(Vec::new()),
                )),
                Some(synthetic_component_control(
                    2,
                    vec![synthetic_control_record(21, 77, 0xB1, None)],
                    PreparedControlEffectSection::Parsed(Vec::new()),
                )),
            ],
        );
        let MissionControlDeviceTableStatus::Available(overridden) = override_table else {
            panic!("synthetic INTO overrides should be available: {override_table:?}");
        };
        assert_eq!(overridden.len(), 2);
        assert_eq!(
            overridden
                .iter()
                .map(|entry| (entry.factory_tag, entry.key, entry.component_id))
                .collect::<Vec<_>>(),
            [(19, 11, 0), (19, 12, 0)]
        );
        assert_eq!(
            overridden
                .iter()
                .map(|entry| entry.coefficient_bits.map(|words| words[0]))
                .collect::<Vec<_>>(),
            [Some(0xA1), Some(0xB1)]
        );
        assert_eq!(
            overridden
                .iter()
                .map(|entry| entry.native_word_50_bits)
                .collect::<Vec<_>>(),
            [Some(0x77), Some(0x20)]
        );
        assert_eq!(
            overridden
                .iter()
                .map(|entry| entry.multiplier_bits)
                .collect::<Vec<_>>(),
            [Some(0x3F80_0000); 2]
        );
        assert_eq!(
            overridden
                .iter()
                .map(|entry| entry.descriptor_provenance.unit_component_index)
                .collect::<Vec<_>>(),
            [1, 2]
        );
        assert_eq!(
            overridden
                .iter()
                .map(|entry| entry.descriptor_provenance.typed_record_index)
                .collect::<Vec<_>>(),
            [0, 0]
        );
        assert_eq!(overridden[0].descriptor.tag, 21);

        let mut live_device = overridden[0].clone();
        live_device.multiplier_bits = Some(0x4020_0000); // Live native multiplier 2.5.
        let replacement = synthetic_control_record(25, 100, 0xC1, None);
        let replacement_control = synthetic_component_control(
            3,
            vec![replacement.clone()],
            PreparedControlEffectSection::Parsed(Vec::new()),
        );
        let mut stack = fparkan_x87::X87Stack::EMPTY;
        apply_effective_control_override(
            &mut live_device,
            None,
            &replacement,
            3,
            0,
            &replacement_control,
            &mut control::timeline::isolated_reader(&mut stack),
        )
        .unwrap();
        assert_eq!(live_device.factory_tag, 19);
        assert_eq!(live_device.key, 11);
        assert_eq!(live_device.component_id, 0);
        assert_eq!(live_device.multiplier_bits, Some(0x4020_0000));
        assert_eq!(
            live_device.coefficient_bits,
            Some([0xC1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])
        );
    }

    #[test]
    fn synthetic_incomplete_typed_list_does_not_expose_partial_table() {
        let status = synthetic_control_table(
            &[None],
            &[1],
            &[0],
            &[0],
            &[1],
            vec![Some(synthetic_component_control(
                0,
                vec![synthetic_control_record(19, 1, 0x10, None)],
                PreparedControlEffectSection::Unsupported {
                    typed_record_index: Some(1),
                    typed_record_tag: Some(0xDEAD),
                },
            ))],
        );
        assert_eq!(
            status,
            MissionControlDeviceTableStatus::Unavailable(
                MissionControlDeviceTableUnavailableReason::IncompleteTypedRecordList {
                    unit_component_index: 0,
                    first_unparsed_record: 1,
                }
            )
        );
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn full_load_builds_effective_control_device_table_for_mine_unit_dat() {
        fn push_u32(bytes: &mut Vec<u8>, value: u32) {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        fn push_lp(bytes: &mut Vec<u8>, value: &[u8]) {
            push_u32(bytes, u32::try_from(value.len()).expect("length fits u32"));
            bytes.extend_from_slice(value);
        }
        fn single_unit_tma(land_path: &[u8]) -> Vec<u8> {
            let mut bytes = Vec::new();
            push_u32(&mut bytes, 1); // TMA format version.
            push_u32(&mut bytes, 0); // Paths.
            push_u32(&mut bytes, 6); // Clan section version.
            push_u32(&mut bytes, 0); // Clans.
            push_u32(&mut bytes, 10); // Object section version.
            push_u32(&mut bytes, 1); // One Unit DAT object.
            push_u32(&mut bytes, 1); // Raw object kind.
            push_u32(&mut bytes, 0x8000_0002); // Strict object class/flags word.
            push_lp(&mut bytes, b"UNITS/BUILDS/MINE/min_l_n1.dat");
            push_u32(&mut bytes, 0); // Raw word after resource.
            push_u32(&mut bytes, 0); // Identity/clan.
            for value in [0.0_f32, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0] {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
            push_lp(&mut bytes, b"mine-control-table-test");
            push_u32(&mut bytes, 0); // Raw word after name.
            push_u32(&mut bytes, 0); // Link 0.
            push_u32(&mut bytes, 0); // Link 1.
            push_u32(&mut bytes, 1); // Property schema version.
            push_u32(&mut bytes, 0); // Properties.
            push_lp(&mut bytes, land_path);
            push_u32(&mut bytes, 0); // Mission flag.
            push_lp(&mut bytes, b""); // Description.
            push_u32(&mut bytes, 1); // Extra section version.
            push_u32(&mut bytes, 0); // Extras.
            bytes
        }

        let root = licensed_root("IS");
        let source_tma = std::fs::read(root.join("MISSIONS/Autodemo.00/data.tma"))
            .expect("licensed source mission");
        let land_path = decode_mission_land_path(&source_tma, TmaProfile::Strict)
            .expect("source mission land path")
            .raw;
        // The TMA keeps its strict marker; only the Unit DAT class header is
        // overridden in the in-memory VFS to exercise both native profiles.
        let load_full_fixture = |class_flags: u32| {
            let mut overlay = MemoryVfs::default();
            overlay.insert(
                normalize_engine_path("test mission", "MISSIONS/TEST/MINE/data.tma")
                    .expect("mission path"),
                Arc::from(single_unit_tma(&land_path)),
            );
            let mut unit_dat = std::fs::read(root.join("UNITS/BUILDS/MINE/min_l_n1.dat"))
                .expect("licensed Unit DAT");
            let original_class_flags =
                u32::from_le_bytes(unit_dat[4..8].try_into().expect("Unit DAT header word"));
            assert_eq!(original_class_flags, 0x8000_0004);
            if class_flags != original_class_flags {
                unit_dat[4..8].copy_from_slice(&class_flags.to_le_bytes());
            }
            overlay.insert(
                normalize_engine_path("test Unit DAT", "UNITS/BUILDS/MINE/min_l_n1.dat")
                    .expect("Unit DAT path"),
                Arc::from(unit_dat),
            );
            let vfs = Arc::new(OverlayVfs::from_layers(vec![
                Arc::new(overlay),
                Arc::new(DirectoryVfs::new(&root)),
            ]));
            let mut engine = create(EngineServices::new(vfs)).expect("engine");
            let loaded = load_mission(
                &mut engine,
                MissionRequest {
                    key: "MISSIONS/TEST/MINE/data.tma".to_string(),
                    mode: MissionMode::SingleMission,
                },
                MissionStartupInput {
                    queue_time_ms: 0,
                    research_creation_gate: false,
                },
            )
            .expect("full normal mission load");
            assert_eq!(loaded.object_count, 1);
            engine
        };
        let mut engine = load_full_fixture(0x8000_0002);
        let mut mine_engine = load_full_fixture(0x8000_0004);

        let mine_control_before = loaded_mission_control_device_tables(&mine_engine)
            .expect("licensed mine Control table")
            .to_vec();
        assert_eq!(
            mine_control_before[0].native_control_class,
            Some(MissionControlClassProjection {
                class_id: 3,
                source: MissionControlClassSource::UnitDatHighBit {
                    header_flags: 0x8000_0004,
                },
            })
        );
        let mine_prepared_controls = &mine_engine
            .loaded
            .as_ref()
            .expect("loaded licensed mine")
            .mission_assets
            .object_component_controls[0];
        let root_control = mine_prepared_controls[0]
            .as_ref()
            .expect("licensed root CTLD");
        let child_control = mine_prepared_controls[5]
            .as_ref()
            .expect("licensed EXTO CTLD");
        let owner_profile = mine_control_before[0]
            .owner_profile
            .as_ref()
            .expect("loaded root owner profile");
        let fca0_target_indices = [0, 1, 2, 6, 7, 8, 9, 10, 11];
        let fca0_target_words = fca0_target_indices.map(|index| owner_profile.current_words[index]);
        println!(
            "licensed mine FCA0: class={:?} projection={:?} indices={fca0_target_indices:?} targets={:08x?}",
            mine_control_before[0].native_control_class,
            owner_profile.fca0_projection,
            fca0_target_words,
        );
        assert_eq!(owner_profile.fca0_projection, Ok(()));
        assert_eq!(
            fca0_target_words,
            [0x4000_0000, 0x4000_0000, 0x4000_0000, 0, 0, 0, 0, 0, 0,]
        );
        assert_eq!(owner_profile.unit_component_index, 0);
        assert_eq!(owner_profile.native_component_id, 0);
        assert_eq!(owner_profile.source, root_control.source);
        assert_eq!(owner_profile.source.name.0.as_slice(), b"fr_l_mine.ctl");
        assert_eq!(
            owner_profile.original_words,
            root_control.native_profile_words
        );
        let mine_fac0 = owner_profile
            .load_projection
            .as_ref()
            .expect("licensed mine FAC0 projection");
        assert_eq!(
            [
                mine_fac0.aggregate_530_bits,
                mine_fac0.aggregate_534_bits,
                mine_fac0.aggregate_538_bits,
            ],
            [0x4708_33fc, 0x4897_e712, 0x4d94_52cb]
        );
        assert_eq!(
            mine_fac0.row_20_bits,
            [
                0x0000_0000,
                0x4c5b_f1ca,
                0x4d20_1bf8,
                0x4a1c_9e36,
                0x4b61_82dd,
                0x4bbc_015f,
                0x4a77_2242,
                0x4914_0fe7,
                0x4914_0fe7,
                0x0000_0000,
                0x4817_baa4,
                0x4a4e_9ec8,
                0x4ac1_1a66,
                0x4a2e_79a9,
                0x4b0d_6df0,
                0x48d9_d1f6,
                0x478d_7e31,
                0x4ac1_1c86,
                0x478f_dbf5,
                0x4817_b6da,
                0x4b0a_1f75,
                0x478f_dbf9,
                0x469f_85b4,
                0x46b5_5e97,
                0x46b5_5e94,
            ]
        );
        assert_eq!(mine_fac0.row_20_bits.len(), 25);
        assert_eq!(owner_profile.original_words[26], 0x7f7f_ffff);
        assert_eq!(owner_profile.current_words[26], 0x7f7f_ffff);
        for index in 0..26 {
            if !fca0_target_indices.contains(&index) {
                assert_eq!(
                    owner_profile.current_words[index], owner_profile.original_words[index],
                    "FCA0 leaves profile word {index} unchanged"
                );
            }
        }
        assert_ne!(
            root_control.native_profile_words, child_control.native_profile_words,
            "the licensed child CTLD has its own profile words"
        );
        let mine_control_handle = mine_control_before[0].handle;
        let MissionControlDeviceTableStatus::Available(mine_control_devices) =
            &mine_control_before[0].status
        else {
            panic!("licensed mine device table should be available");
        };
        assert_eq!(mine_control_devices.len(), 11);
        assert_eq!(
            mine_control_devices
                .iter()
                .map(|device| (device.factory_tag, device.descriptor.tag))
                .collect::<Vec<_>>(),
            [
                (19, 19),
                (19, 19),
                (9, 9),
                (15, 15),
                (12, 12),
                (12, 12),
                (13, 13),
                (13, 13),
                (26, 26),
                (25, 25),
                (21, 21),
            ]
        );
        assert_eq!(mine_control_devices[2].native_word_50_bits, Some(0x20));
        assert_eq!(
            mine_control_devices[2].class9_selector0_scale_bits,
            Some(0x3f80_0000)
        );
        assert_eq!(
            mine_control_devices[2].class9_values_bits,
            Some([0x3f80_0000; 6])
        );
        assert_eq!(mine_control_devices[2].class9_deltas_bits, Some([0; 6]));
        assert_eq!(mine_control_devices[8].tag26_extra_rate_bits, Some(0));
        assert_eq!(
            advance_loaded_mission_control_budget(&mut mine_engine, mine_control_handle, f32::NAN),
            Err(ControlResourceAccessError::NonFiniteValue {
                factory_tag: 0,
                field: "Control resource interval",
            })
        );
        assert_eq!(
            loaded_mission_control_device_tables(&mine_engine),
            Some(mine_control_before.as_slice())
        );
        advance_loaded_mission_control_budget(&mut mine_engine, mine_control_handle, 0.5)
            .expect("whole licensed mine table passes supported Control budget callbacks");
        let mine_control_after = loaded_mission_control_device_tables(&mine_engine)
            .expect("licensed mine Control table after budget pass");
        let mine_table_after = &mine_control_after[0];
        let MissionControlDeviceTableStatus::Available(mine_devices_after) =
            &mine_table_after.status
        else {
            panic!("licensed mine table became unavailable after budget pass");
        };
        let mine_multipliers = mine_devices_after
            .iter()
            .map(|device| device.multiplier_bits.map(|bits| format!("{bits:08x}")))
            .collect::<Vec<_>>();
        println!(
            "licensed mine full Control budget: devices={} outputs={:08x},{:08x} multipliers={mine_multipliers:?} tag26Extra={:?}",
            mine_devices_after.len(),
            mine_table_after.current_output_rate_5dc_bits,
            mine_table_after.current_output_rate_5e0_bits,
            mine_devices_after[8].tag26_extra_rate_bits,
        );
        assert_eq!(mine_devices_after.len(), 11);
        assert_eq!(mine_devices_after[8].tag26_extra_rate_bits, Some(0));
        assert_eq!(mine_table_after.current_output_rate_5dc_bits, 0x3c23_d70a);
        assert_eq!(mine_table_after.current_output_rate_5e0_bits, 0x3c23_d70a);
        assert_eq!(mine_devices_after[0].multiplier_bits, Some(0x3f7f_d70a));
        assert_eq!(mine_devices_after[1].multiplier_bits, Some(0x3f7f_d70a));
        assert_ne!(mine_control_after, mine_control_before.as_slice());

        let draft = &loaded_mission_object_drafts(&engine).expect("object drafts")[0];
        assert_eq!(draft.unit_components.len(), 6);
        assert_eq!(draft.unit_components[0].immediate_child_count, 5);
        let tables = loaded_mission_control_device_tables(&engine)
            .expect("Control tables")
            .to_vec();
        assert_eq!(tables.len(), 1);
        assert_eq!(tables[0].original_id, Some(OriginalObjectId(0)));
        assert!(tables[0].node_provider_dirty);
        let control_handle = tables[0].handle;
        let node_provider_count = match &tables[0].node_provider_status {
            MissionControlNodeProviderTableStatus::Available(rows) => rows.len(),
            MissionControlNodeProviderTableStatus::Unavailable(reason) => {
                panic!("licensed Control provider rows unavailable: {reason:?}")
            }
        };
        let before_invalid_node_key = loaded_mission_control_device_tables(&engine)
            .unwrap()
            .to_vec();
        assert_eq!(
            propagate_loaded_mission_control_node_stage(
                &mut engine,
                control_handle,
                u32::MAX,
                false,
            ),
            Err(ControlResourceAccessError::NodeProviderKeyOutOfRange {
                key: u32::MAX,
                row_count: node_provider_count,
            })
        );
        assert_eq!(
            loaded_mission_control_device_tables(&engine),
            Some(before_invalid_node_key.as_slice())
        );
        assert_eq!(
            query_loaded_mission_control_resource(&engine, control_handle, 1)
                .expect("licensed selector 1")
                .map(f32::to_bits),
            Some(1.0_f32.to_bits())
        );
        assert_eq!(
            query_loaded_mission_control_resource(&engine, control_handle, 2)
                .expect("licensed selector 2")
                .map(f32::to_bits),
            Some(16.0_f32.to_bits())
        );
        let MissionControlDeviceTableStatus::Available(entries) = &tables[0].status else {
            panic!(
                "licensed mine table should be available: {:?}",
                tables[0].status
            );
        };
        assert_eq!(entries.len(), 11);
        assert_eq!(
            entries
                .iter()
                .map(|entry| entry.factory_tag)
                .collect::<Vec<_>>(),
            [19, 19, 9, 15, 12, 12, 13, 13, 26, 25, 21]
        );
        assert_eq!(
            entries
                .iter()
                .map(|entry| entry.descriptor.tag)
                .collect::<Vec<_>>(),
            [19, 19, 9, 15, 12, 12, 13, 13, 26, 25, 21]
        );
        assert_eq!(
            entries.iter().map(|entry| entry.key).collect::<Vec<_>>(),
            [2, 2, 1, 1, 18, 21, 15, 16, 2, 1, 22]
        );
        assert_eq!(
            (
                entries[0].coefficient_bits.map(|words| words[0]),
                entries[1].coefficient_bits.map(|words| words[0])
            ),
            (Some(0x4100_0000), Some(0x4100_0000))
        );
        assert_eq!(
            (entries[0].multiplier_bits, entries[0].native_word_50_bits),
            (Some(0x3f80_0000), Some(0x20))
        );
        for index in [2, 3, 9] {
            assert_eq!(entries[index].multiplier_bits, Some(0x3f80_0000));
        }
        assert_eq!(entries[2].class9_selector0_scale_bits, Some(0x3f80_0000));
        assert_eq!(
            entries
                .iter()
                .map(|entry| entry.descriptor_provenance.unit_component_index)
                .collect::<Vec<_>>(),
            [1, 2, 3, 4, 0, 0, 0, 0, 0, 0, 5]
        );
        assert_eq!(entries[8].descriptor_provenance.typed_record_index, 8);
        assert_eq!(
            query_loaded_mission_control_device_selector(&engine, control_handle, 8, 0xe00)
                .expect("licensed tag-26 selector")
                .map(f32::to_bits),
            Some(1.0_f32.to_bits())
        );
        let profiles = loaded_mission_behavior_profiles(&engine).expect("Behavior profiles");
        assert_eq!(profiles.len(), 1);
        assert_eq!(profiles[0].original_id, OriginalObjectId(0));
        assert_eq!(profiles[0].handle, control_handle);
        assert_eq!(profiles[0].class_flags, 0x8000_0002);
        assert_eq!(profiles[0].profile_entry, Some("prof_generator.var"));
        assert_eq!(profiles[0].transfer_ore_off_board_bits, 0);
        assert_eq!(profiles[0].transfer_power_out_bits, 10.0_f32.to_bits());
        assert_eq!(
            query_loaded_mission_behavior_resource(&engine, control_handle, 0x1005)
                .expect("licensed profile power-out rate")
                .to_bits(),
            10.0_f32.to_bits()
        );
        assert_eq!(
            query_loaded_mission_behavior_resource(&engine, control_handle, 0x1002)
                .expect("licensed profile ore-off-board rate")
                .to_bits(),
            0.0_f32.to_bits()
        );
        let mine_profile =
            loaded_mission_behavior_profiles(&mine_engine).expect("mine Behavior profile")[0];
        assert_eq!(mine_profile.class_flags, 0x8000_0004);
        assert_eq!(mine_profile.profile_entry, Some("prof_mine.var"));
        assert_eq!(mine_profile.transfer_ore_off_board_bits, 1.0_f32.to_bits());
        assert_eq!(mine_profile.transfer_power_out_bits, 0.0_f32.to_bits());
        assert_eq!(
            query_loaded_mission_behavior_resource(&mine_engine, mine_profile.handle, 0x1002)
                .expect("mine profile ore resource query")
                .to_bits(),
            1.0_f32.to_bits()
        );
        let prepared_controls = &engine
            .loaded
            .as_ref()
            .expect("loaded mission state")
            .mission_assets
            .object_component_controls[0];
        let root_node_data = prepared_controls[0]
            .as_ref()
            .and_then(|control| control.node_data.as_ref())
            .expect("root NDP sidecar");
        let ext_node_data = prepared_controls[5]
            .as_ref()
            .and_then(|control| control.node_data.as_ref())
            .expect("EXTO NDP sidecar");
        let provider_rows = match &tables[0].node_provider_status {
            MissionControlNodeProviderTableStatus::Available(rows) => rows,
            MissionControlNodeProviderTableStatus::Unavailable(reason) => {
                panic!("licensed provider table should be available: {reason:?}");
            }
        };
        assert_eq!(root_node_data.rows.len(), 22);
        assert_eq!(ext_node_data.rows.len(), 4);
        assert_eq!(provider_rows.len(), 25);
        assert_eq!(provider_rows[0].initial_amount_bits, 1.0_f32.to_bits());
        assert_eq!(provider_rows[22].initial_amount_bits, 6000.0_f32.to_bits());
        assert_eq!(
            provider_rows[0].initial_amount_bits,
            provider_rows[0].source_row.max_volume.to_bits()
        );
        assert_eq!(
            provider_rows[22].initial_amount_bits,
            provider_rows[22].source_row.max_volume.to_bits()
        );
        let mission_assets = &engine
            .loaded
            .as_ref()
            .expect("loaded mission state")
            .mission_assets;
        let visual_root_node_count = mission_assets
            .visual_by_id(mission_assets.object_visuals[0][0])
            .expect("root visual")
            .model_nodes;
        assert_eq!(visual_root_node_count, 22);
        let assert_mesh_node =
            |component_index: usize,
             source_node_index: usize,
             expected_header: u16,
             expected_parent: u16,
             expected_slots: [u16; 15],
             expected_state: MissionControlNodeInitialMeshState| {
                let visual_id = mission_assets.object_visuals[0][component_index];
                let visual = mission_assets
                    .visual_by_id(visual_id)
                    .expect("component visual");
                let model = mission_assets
                    .model_by_id(visual.model_id.expect("component model"))
                    .expect("prepared model");
                let offset = source_node_index * model.validated.node_stride;
                let raw_flags = u16::from_le_bytes(
                    model.validated.nodes_raw[offset..offset + 2]
                        .try_into()
                        .expect("raw header flags"),
                );
                let raw_parent = u16::from_le_bytes(
                    model.validated.nodes_raw[offset + 2..offset + 4]
                        .try_into()
                        .expect("raw parent"),
                );
                let raw_slots = std::array::from_fn::<_, 15, _>(|slot| {
                    u16::from_le_bytes(
                        model.validated.nodes_raw[offset + 8 + slot * 2..offset + 10 + slot * 2]
                            .try_into()
                            .expect("raw slot word"),
                    )
                });
                let global_index = if component_index == 0 {
                    source_node_index
                } else {
                    visual_root_node_count + source_node_index - 1
                };
                assert_eq!(raw_flags, expected_header);
                assert_eq!(raw_parent, expected_parent);
                assert_eq!(raw_slots, expected_slots);
                assert_eq!(
                    provider_rows[global_index].initial_mesh_state,
                    Some(expected_state)
                );
            };
        assert_mesh_node(
            0,
            0,
            0x0000,
            0xffff,
            [0xffff; 15],
            MissionControlNodeInitialMeshState {
                parent_index: -1,
                flags: 0,
                stage_count: 1,
            },
        );
        assert_mesh_node(
            0,
            1,
            0x0110,
            0x0000,
            [
                0x000b, 0x0025, 0x0026, 0xffff, 0xffff, 0x0013, 0x0027, 0x0028, 0xffff, 0xffff,
                0xffff, 0xffff, 0xffff, 0xffff, 0xffff,
            ],
            MissionControlNodeInitialMeshState {
                parent_index: 0,
                flags: 2,
                stage_count: 2,
            },
        );
        assert_mesh_node(
            5,
            1,
            0x0000,
            0x0000,
            [
                0x0000, 0x0001, 0x0002, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff,
                0xffff, 0xffff, 0xffff, 0xffff, 0xffff,
            ],
            MissionControlNodeInitialMeshState {
                parent_index: 9,
                flags: 0,
                stage_count: 1,
            },
        );
        assert_mesh_node(
            5,
            2,
            0x0010,
            0x0001,
            [
                0x0004, 0x0007, 0x0008, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff,
                0xffff, 0xffff, 0xffff, 0xffff, 0xffff,
            ],
            MissionControlNodeInitialMeshState {
                parent_index: 22,
                flags: 0,
                stage_count: 1,
            },
        );
        let expected_provider_sources = (0..root_node_data.rows.len())
            .map(|row| (0, row))
            .chain((1..ext_node_data.rows.len()).map(|row| (5, row)))
            .collect::<Vec<_>>();
        assert_eq!(
            provider_rows
                .iter()
                .map(|row| (row.unit_component_index, row.source_row_index))
                .collect::<Vec<_>>(),
            expected_provider_sources
        );
        assert!(provider_rows
            .iter()
            .all(|row| row.initial_type1_value_bits == 1.0_f32.to_bits()));
        assert!(provider_rows
            .iter()
            .all(|row| row.initial_mesh_state.is_some()));
        assert_eq!(
            (
                entries[9].factory_tag,
                entries[9].component_id,
                entries[9].key
            ),
            (25, 0, 1)
        );
        assert_eq!(entries[9].descriptor.tag, 25);
        assert_eq!(
            (
                entries[10].factory_tag,
                entries[10].component_id,
                entries[10].key
            ),
            (21, 5, 22)
        );
        assert_eq!(entries[10].descriptor.tag, 21);
        set_loaded_mission_control_multiplier(&mut engine, control_handle, 2.5)
            .expect("licensed setter 1");
        assert_eq!(
            query_loaded_mission_control_resource(&engine, control_handle, 1)
                .expect("updated licensed selector 1")
                .map(f32::to_bits),
            Some(2.5_f32.to_bits())
        );
        let (key, initial, initial_amount) = {
            let mine_table = &loaded_mission_control_device_tables(&mine_engine).unwrap()[0];
            let MissionControlDeviceTableStatus::Available(mine_devices) = &mine_table.status
            else {
                panic!()
            };
            let key = mine_devices[8].key;
            let MissionControlNodeProviderTableStatus::Available(mine_rows) =
                &mine_table.node_provider_status
            else {
                panic!()
            };
            let initial = mine_rows[key as usize].initial_amount_bits;
            let initial_amount = f32::from_bits(initial);
            assert!(initial_amount > 0.0);
            let initial_processed = mine_rows[key as usize].processed_amount_bits;
            assert_eq!(mine_rows[key as usize].current_amount_bits, initial);
            assert_eq!(initial_processed, initial);
            (key, initial, initial_amount)
        };
        distribute_loaded_mission_control_provider_amount(
            &mut mine_engine,
            mine_profile.handle,
            -1.0,
            ControlNodeDistributionMode::Proportional,
            false,
        )
        .expect("licensed proportional provider withdrawal");
        let (distributed_amount, processed_before_direct_delta, accumulated_before_direct_delta) = {
            let MissionControlNodeProviderTableStatus::Available(mine_rows) =
                &loaded_mission_control_device_tables(&mine_engine).unwrap()[0]
                    .node_provider_status
            else {
                panic!()
            };
            let distributed_row = &mine_rows[key as usize];
            let distributed_amount = f32::from_bits(distributed_row.current_amount_bits);
            let distributed_change = distributed_amount - initial_amount;
            assert_ne!(distributed_row.current_amount_bits, initial);
            assert_ne!(
                distributed_row.current_accumulated_delta_bits,
                0.0_f32.to_bits()
            );
            assert_eq!(
                distributed_row.current_accumulated_delta_bits,
                distributed_change.to_bits()
            );
            assert_eq!(distributed_row.initial_amount_bits, initial);
            assert_eq!(
                distributed_row.processed_amount_bits,
                distributed_row.current_amount_bits
            );
            assert_eq!(
                query_loaded_mission_control_device_selector(
                    &mine_engine,
                    mine_profile.handle,
                    8,
                    0xe00
                )
                .unwrap()
                .unwrap()
                .to_bits(),
                distributed_row.current_type1_value_bits
            );
            assert_eq!(
                query_loaded_mission_behavior_resource(&mine_engine, mine_profile.handle, 0x1002)
                    .unwrap()
                    .to_bits(),
                distributed_row.current_type1_value_bits
            );
            (
                distributed_amount,
                distributed_row.processed_amount_bits,
                distributed_row.current_accumulated_delta_bits,
            )
        };
        let amount = distributed_amount;
        let publication = apply_loaded_mission_control_node_delta(
            &mut mine_engine,
            mine_profile.handle,
            key,
            initial_amount * 0.5 - amount,
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            publication,
            ControlNodeProviderPublication {
                key,
                type1_value_bits: 0.5_f32.to_bits()
            }
        );
        assert_eq!(
            query_loaded_mission_control_device_selector(
                &mine_engine,
                mine_profile.handle,
                8,
                0xe00
            )
            .unwrap()
            .unwrap()
            .to_bits(),
            0.5_f32.to_bits()
        );
        assert_eq!(
            query_loaded_mission_behavior_resource(&mine_engine, mine_profile.handle, 0x1002)
                .unwrap()
                .to_bits(),
            0.5_f32.to_bits()
        );
        step_headless(&mut mine_engine, InputSnapshot::default(), 1_000).unwrap();
        assert_eq!(
            query_loaded_mission_behavior_resource(&mine_engine, mine_profile.handle, 0x1002)
                .unwrap()
                .to_bits(),
            0.5_f32.to_bits()
        );
        let MissionControlNodeProviderTableStatus::Available(mine_rows) =
            &loaded_mission_control_device_tables(&mine_engine).unwrap()[0].node_provider_status
        else {
            panic!()
        };
        assert_eq!(mine_rows[key as usize].initial_amount_bits, initial);
        assert_eq!(
            mine_rows[key as usize].processed_amount_bits,
            processed_before_direct_delta
        );
        assert_eq!(
            mine_rows[key as usize].current_accumulated_delta_bits,
            accumulated_before_direct_delta
        );
        assert_eq!(
            mine_rows[key as usize].mesh_state,
            Some(MissionControlNodeMeshState {
                type1_value_bits: 0.5_f32.to_bits(),
                visible_stage: 0,
            })
        );
        let stage_key = 1;
        let stage_row = &mine_rows[stage_key as usize];
        assert_eq!(stage_row.initial_mesh_state.unwrap().stage_count, 2);
        assert_eq!(stage_row.current_flags, Some(2));
        let stage_initial = stage_row.initial_amount_bits;
        let stage_current = stage_row.current_amount_bits;
        let _publication = apply_loaded_mission_control_node_delta(
            &mut mine_engine,
            mine_profile.handle,
            stage_key,
            f32::from_bits(stage_initial) * 0.5 - f32::from_bits(stage_current),
        )
        .unwrap()
        .unwrap();
        propagate_loaded_mission_control_node_stage(
            &mut mine_engine,
            mine_profile.handle,
            stage_key,
            false,
        )
        .expect("licensed Control descendant stage propagation");
        let MissionControlNodeProviderTableStatus::Available(rows) =
            &loaded_mission_control_device_tables(&mine_engine).unwrap()[0].node_provider_status
        else {
            panic!()
        };
        assert_eq!(rows[stage_key as usize].current_stage, 1);
        assert_eq!(
            rows[stage_key as usize].mesh_state.unwrap().visible_stage,
            1
        );
        assert_eq!(
            rows[stage_key as usize]
                .mesh_state
                .unwrap()
                .type1_value_bits,
            0.5_f32.to_bits()
        );
        assert_eq!(
            rows[stage_key as usize].processed_amount_bits,
            rows[stage_key as usize].current_amount_bits
        );
        assert_eq!(rows[stage_key as usize].initial_amount_bits, stage_initial);
    }

    fn test_push_u32(bytes: &mut Vec<u8>, value: u32) {
        bytes.extend_from_slice(&value.to_le_bytes());
    }

    fn test_push_i32(bytes: &mut Vec<u8>, value: i32) {
        bytes.extend_from_slice(&value.to_le_bytes());
    }

    fn build_nres(entries: &[(u32, u32, u32, u32, Vec<u8>)]) -> Vec<u8> {
        let mut bytes = vec![0; 16];
        let mut offsets = Vec::with_capacity(entries.len());
        for (_, _, _, _, payload) in entries {
            offsets.push(u32::try_from(bytes.len()).expect("offset fits u32"));
            bytes.extend_from_slice(payload);
            let padding = (8 - bytes.len() % 8) % 8;
            bytes.resize(bytes.len() + padding, 0);
        }
        for (index, (type_id, attr1, attr2, attr3, payload)) in entries.iter().enumerate() {
            test_push_u32(&mut bytes, *type_id);
            test_push_u32(&mut bytes, *attr1);
            test_push_u32(&mut bytes, *attr2);
            test_push_u32(
                &mut bytes,
                u32::try_from(payload.len()).expect("payload fits u32"),
            );
            test_push_u32(&mut bytes, *attr3);
            let mut name = [0; 36];
            name[..4].copy_from_slice(b"Test");
            bytes.extend_from_slice(&name);
            test_push_u32(&mut bytes, offsets[index]);
            test_push_u32(&mut bytes, u32::try_from(index).expect("index fits u32"));
        }
        bytes[..4].copy_from_slice(b"NRes");
        bytes[4..8].copy_from_slice(&0x100_u32.to_le_bytes());
        let count = u32::try_from(entries.len()).expect("count fits u32");
        bytes[8..12].copy_from_slice(&count.to_le_bytes());
        let size = u32::try_from(bytes.len()).expect("size fits u32");
        bytes[12..16].copy_from_slice(&size.to_le_bytes());
        bytes
    }

    fn empty_land_mesh() -> Vec<u8> {
        build_nres(&[
            (1, 0, 0, 38, Vec::new()),
            (2, 0, 0, 0, vec![0; 0x8c]),
            (3, 0, 0, 12, Vec::new()),
            (4, 0, 0, 4, Vec::new()),
            (5, 0, 0, 4, Vec::new()),
            (18, 0, 0, 4, Vec::new()),
            (14, 0, 0, 4, Vec::new()),
            (11, 0, 0, 4, Vec::new()),
            (21, 0, 0, 28, Vec::new()),
        ])
    }

    fn minimal_land_map() -> Vec<u8> {
        let mut payload = Vec::new();
        for value in [0.0_f32, 0.0, 0.0, 0.0, 2.0, 0.0, 1.0, 0.0] {
            payload.extend_from_slice(&value.to_le_bytes());
        }
        for value in [0, 0, 7, 0, 2, 0] {
            test_push_u32(&mut payload, value);
        }
        for value in [0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0] {
            payload.extend_from_slice(&value.to_le_bytes());
        }
        for _ in 0..2 {
            test_push_i32(&mut payload, -1);
            test_push_i32(&mut payload, -1);
        }
        test_push_u32(&mut payload, 1);
        test_push_u32(&mut payload, 1);
        payload.extend_from_slice(&1_u16.to_le_bytes());
        payload.extend_from_slice(&0_u16.to_le_bytes());
        build_nres(&[(12, 1, 0, 0, payload)])
    }

    #[test]
    fn full_load_applies_a_synthetic_numeric_formula_in_init() {
        fn push_u32(bytes: &mut Vec<u8>, value: u32) {
            bytes.extend_from_slice(&value.to_le_bytes());
        }

        fn push_i32(bytes: &mut Vec<u8>, value: i32) {
            bytes.extend_from_slice(&value.to_le_bytes());
        }

        fn push_f32(bytes: &mut Vec<u8>, value: f32) {
            bytes.extend_from_slice(&value.to_le_bytes());
        }

        fn push_lp(bytes: &mut Vec<u8>, value: &[u8]) {
            push_u32(bytes, u32::try_from(value.len()).expect("length fits u32"));
            bytes.extend_from_slice(value);
        }

        fn synthetic_mission() -> Vec<u8> {
            let mut bytes = Vec::new();
            push_u32(&mut bytes, 1);
            push_u32(&mut bytes, 0);
            push_u32(&mut bytes, 6);
            push_u32(&mut bytes, 1);
            push_lp(&mut bytes, b"Synthetic");
            push_u32(&mut bytes, u32::MAX);
            push_f32(&mut bytes, 12.25);
            push_f32(&mut bytes, 34.75);
            push_u32(&mut bytes, 1);
            push_lp(&mut bytes, b"MISSIONS/SCRIPTS/formula");
            push_i32(&mut bytes, 0);
            push_lp(&mut bytes, b"");
            push_i32(&mut bytes, 0);
            push_u32(&mut bytes, 0);
            push_u32(&mut bytes, 10);
            push_u32(&mut bytes, 0);
            push_lp(&mut bytes, b"DATA\\MAPS\\SYNTHETIC\\land");
            push_u32(&mut bytes, 0);
            push_lp(&mut bytes, b"");
            push_u32(&mut bytes, 1);
            push_u32(&mut bytes, 0);
            bytes
        }

        let package = ScriptPackage {
            opcode_handler_count: 73,
            events: vec![fparkan_script::ScriptEvent {
                name_len: 4,
                name_raw: b"Init\0".to_vec(),
                event_word: 0,
                instructions: vec![
                    ScriptInstruction {
                        header_words: [19, u32::MAX, u32::MAX, u32::MAX, 6, 3, u32::MAX],
                        references: vec![0, 1, 2],
                    },
                    ScriptInstruction {
                        header_words: [u32::MAX, 3, u32::MAX, u32::MAX, 6, 0, 0],
                        references: Vec::new(),
                    },
                ],
            }],
            trailing_bytes: Vec::new(),
            raw: Arc::from(&b""[..]),
        };
        let mut files = MemoryVfs::default();
        for (path, bytes) in [
            (
                "MISSIONS/TEST/data.tma",
                Arc::<[u8]>::from(synthetic_mission().into_boxed_slice()),
            ),
            (
                "DATA/MAPS/SYNTHETIC/Land.msh",
                Arc::<[u8]>::from(empty_land_mesh().into_boxed_slice()),
            ),
            (
                "DATA/MAPS/SYNTHETIC/Land.map",
                Arc::<[u8]>::from(minimal_land_map().into_boxed_slice()),
            ),
            ("BuildDat.lst", Arc::from(&b""[..])),
            (
                "MISSIONS/SCRIPTS/formula.scr",
                Arc::<[u8]>::from(encode_script_package(&package).into_boxed_slice()),
            ),
            (
                "MISSIONS/SCRIPTS/formula.var",
                Arc::from(
                    &b"VAR(DWORD, ClanBaseX, 0)\nVAR(DWORD, ClanBaseY, 0)\nVAR(DWORD, ClanID, 99)\nVAR(float, target, 0.5)\n"[..],
                ),
            ),
            (
                "MISSIONS/SCRIPTS/formula.fml",
                Arc::from(
                    &b"// authored Init expression\n\nFUNCTION( , ClanID + 0.8,  )\nFUNCTION( later, target * 2, )\n"[..],
                ),
            ),
        ] {
            files.insert(
                normalize_engine_path("synthetic mission", path).expect("valid path"),
                bytes,
            );
        }
        let vfs: Arc<dyn Vfs> = Arc::new(files);
        let mut engine = create(EngineServices::new(vfs)).expect("engine");
        let loaded = load_mission(
            &mut engine,
            MissionRequest {
                key: "MISSIONS/TEST/data.tma".to_string(),
                mode: MissionMode::SingleMission,
            },
            MissionStartupInput {
                queue_time_ms: 0,
                research_creation_gate: false,
            },
        )
        .expect("full load applies the authored numeric literal");

        assert_eq!(loaded.script_bundle_count, 1);
        let states = loaded_mission_script_varset_states(&engine).expect("runtime varset");
        assert_eq!(
            states[0].values,
            [
                VarSetDefault::Dword(12),
                VarSetDefault::Dword(35),
                VarSetDefault::Dword(0),
                VarSetDefault::FloatBits(0x3f4c_cccd),
            ]
        );
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn licensed_fml_variable_rows_resolve_from_shared_varset_defaults() {
        fn formula_action(target: u32, row: u32) -> ScriptInstruction {
            ScriptInstruction {
                header_words: [u32::MAX, target, u32::MAX, u32::MAX, 6, 0, row],
                references: Vec::new(),
            }
        }

        fn init_event_index(package: &ScriptPackage) -> usize {
            package
                .events
                .iter()
                .position(|event| {
                    event.name_raw.split(|byte| *byte == 0).next() == Some(&b"Init"[..])
                })
                .expect("Init event")
        }

        fn row_is_assigned(instructions: &[ScriptInstruction], row: u32, target: u32) -> bool {
            instructions.iter().any(|instruction| {
                instruction.header_words[0] == u32::MAX
                    && instruction.header_words[1] == target
                    && instruction.header_words[2] == u32::MAX
                    && instruction.header_words[3] == u32::MAX
                    && instruction.header_words[6] == row
            })
        }

        let root = licensed_root("IS");
        let script_dir = root.join("MISSIONS/SCRIPTS");
        let declarations = fparkan_script::parse_varset(
            &std::fs::read(script_dir.join("varset.var")).expect("read shared varset"),
        )
        .expect("parse shared varset");
        let formulas3 = FormulaTable::parse(
            &std::fs::read(script_dir.join("c1m3e.fml")).expect("read c1m3e.fml"),
        );
        let package3 = fparkan_script::decode(
            &std::fs::read(script_dir.join("c1m3e.scr")).expect("read c1m3e.scr"),
        )
        .expect("decode c1m3e.scr");
        let init3_index = init_event_index(&package3);
        let init3_event_word = package3.events[init3_index].event_word;
        let init3 = &package3.events[init3_index].instructions;
        assert!(row_is_assigned(init3, 0, 40));
        assert!(row_is_assigned(init3, 1, 41));
        assert!(row_is_assigned(init3, 2, 164));
        assert!(!row_is_assigned(init3, 19, 158));
        assert!(!row_is_assigned(init3, 22, 174));
        assert!(row_is_assigned(
            &package3
                .events
                .iter()
                .find(|event| event.name_raw.split(|byte| *byte == 0).next()
                    == Some(&b"Fort_Captured"[..]))
                .expect("Fort_Captured event")
                .instructions,
            19,
            158,
        ));
        assert!(row_is_assigned(
            &package3
                .events
                .iter()
                .find(|event| event.name_raw.split(|byte| *byte == 0).next()
                    == Some(&b"PBM_BUILDING_PROTECT_Start"[..]))
                .expect("building-protection event")
                .instructions,
            22,
            174,
        ));
        assert_eq!(formulas3.rows[19].expression_raw, b" 0.8 + fT");
        assert_eq!(
            formulas3.rows[22].expression_raw,
            b" dBuildingProtectHits - dT2"
        );

        let f_temp = u32::try_from(
            declarations
                .declarations
                .iter()
                .position(|declaration| declaration.name == "fTemp")
                .expect("fTemp declaration"),
        )
        .expect("fTemp index fits u32");
        let d_temp3 = u32::try_from(
            declarations
                .declarations
                .iter()
                .position(|declaration| declaration.name == "dTemp3")
                .expect("dTemp3 declaration"),
        )
        .expect("dTemp3 index fits u32");
        assert_eq!((f_temp, d_temp3), (158, 174));

        let mut synthetic3 = package3.clone();
        synthetic3.events[init3_index].instructions =
            vec![formula_action(f_temp, 19), formula_action(d_temp3, 22)];
        assert_eq!(
            declarations.resolve_init(
                &synthetic3,
                Handler19InitInput {
                    first_x87_word: 0,
                    second_x87_word: 0,
                    third_word: 0,
                },
                Some(&formulas3),
            ),
            Ok(ScriptInitResolution::Executed {
                event_index: init3_index,
                event_word: init3_event_word,
                writes: vec![
                    ScriptInitWrite {
                        index: f_temp,
                        value: VarSetDefault::FloatBits(0.8_f32.to_bits()),
                    },
                    ScriptInitWrite {
                        index: d_temp3,
                        value: VarSetDefault::Dword(2_000_000),
                    },
                ],
            })
        );

        let formulas4 = FormulaTable::parse(
            &std::fs::read(script_dir.join("c1m4e.fml")).expect("read c1m4e.fml"),
        );
        let package4 = fparkan_script::decode(
            &std::fs::read(script_dir.join("c1m4e.scr")).expect("read c1m4e.scr"),
        )
        .expect("decode c1m4e.scr");
        let init4_index = init_event_index(&package4);
        let init4_event_word = package4.events[init4_index].event_word;
        let init4 = &package4.events[init4_index].instructions;
        assert!(!row_is_assigned(init4, 0, f_temp));
        assert!(row_is_assigned(
            &package4
                .events
                .iter()
                .find(|event| event.name_raw.split(|byte| *byte == 0).next()
                    == Some(&b"PBM_BUILDING_INF_CAPTURE_Start"[..]))
                .expect("building-infantry-capture event")
                .instructions,
            0,
            f_temp,
        ));
        assert_eq!(formulas4.rows[0].expression_raw, b" fTemp + 0.00001");
        let mut synthetic4 = package4.clone();
        synthetic4.events[init4_index].instructions =
            vec![formula_action(f_temp, 0), formula_action(f_temp, 0)];
        assert_eq!(
            declarations.resolve_init(
                &synthetic4,
                Handler19InitInput {
                    first_x87_word: 0,
                    second_x87_word: 0,
                    third_word: 0,
                },
                Some(&formulas4),
            ),
            Ok(ScriptInitResolution::Executed {
                event_index: init4_index,
                event_word: init4_event_word,
                writes: vec![
                    ScriptInitWrite {
                        index: f_temp,
                        value: VarSetDefault::FloatBits(0.00001_f32.to_bits()),
                    },
                    ScriptInitWrite {
                        index: f_temp,
                        value: VarSetDefault::FloatBits((0.00001_f32 + 0.00001_f32).to_bits()),
                    },
                ],
            })
        );
    }

    #[test]
    fn script_varset_prefers_bundle_adjacent_file_then_uses_shared_fallback() {
        let mut personal_files = MemoryVfs::default();
        personal_files.insert(
            normalize_engine_path("test", "MISSIONS/SCRIPTS/custom.var").expect("path"),
            Arc::from(&b"VAR( DWORD, personal, 7)\n"[..]),
        );
        personal_files.insert(
            normalize_engine_path("test", FALLBACK_SCRIPT_VARSET_PATH).expect("path"),
            Arc::from(&b"VAR( DWORD, fallback, 8)\n"[..]),
        );
        let personal_vfs: Arc<dyn Vfs> = Arc::new(personal_files);
        let personal =
            load_script_varset(&personal_vfs, "MISSIONS/SCRIPTS/custom").expect("personal varset");
        assert_eq!(personal.path, "MISSIONS/SCRIPTS/custom.var");
        assert!(!personal.used_fallback);
        assert_eq!(personal.declarations.declarations[0].name, "personal");

        let mut fallback_files = MemoryVfs::default();
        fallback_files.insert(
            normalize_engine_path("test", FALLBACK_SCRIPT_VARSET_PATH).expect("path"),
            Arc::from(&b"VAR( float, fallback, 0.5)\n"[..]),
        );
        let fallback_vfs: Arc<dyn Vfs> = Arc::new(fallback_files);
        let fallback =
            load_script_varset(&fallback_vfs, "MISSIONS/SCRIPTS/custom").expect("fallback varset");
        assert_eq!(fallback.path, FALLBACK_SCRIPT_VARSET_PATH);
        assert!(fallback.used_fallback);
        assert_eq!(fallback.declarations.declarations[0].name, "fallback");
    }

    #[test]
    fn mission_script_loading_selects_and_keeps_each_clans_varset() {
        let mut mission = script_slots_test_mission(&[(false, true, 0); 3]);
        for (clan, path) in mission.clans.iter_mut().zip([
            &b"MISSIONS/SCRIPTS/alpha.sCr"[..],
            &b"MISSIONS/SCRIPTS/beta"[..],
            &b"MISSIONS/SCRIPTS/gamma"[..],
        ]) {
            match &mut clan.body {
                ClanBody::Standard { first_resource, .. }
                | ClanBody::Spatial { first_resource, .. } => {
                    first_resource.raw = path.to_vec();
                }
            }
        }
        let package = ScriptPackage {
            opcode_handler_count: 73,
            events: vec![fparkan_script::ScriptEvent {
                name_len: 4,
                name_raw: b"Init\0".to_vec(),
                event_word: 0,
                instructions: vec![ScriptInstruction {
                    header_words: [u32::MAX, 2, u32::MAX, u32::MAX, 6, 0, 0],
                    references: Vec::new(),
                }],
            }],
            trailing_bytes: Vec::new(),
            raw: Arc::from(&b""[..]),
        };
        let encoded = encode_script_package(&package);
        let mut files = MemoryVfs::default();
        for stem in ["alpha", "beta", "gamma"] {
            files.insert(
                normalize_engine_path("test", &format!("MISSIONS/SCRIPTS/{stem}.scr")).unwrap(),
                Arc::from(encoded.clone().into_boxed_slice()),
            );
            files.insert(
                normalize_engine_path("test", &format!("MISSIONS/SCRIPTS/{stem}.fml")).unwrap(),
                Arc::from(&b"FUNCTION(add, source + 2.0, )\n"[..]),
            );
        }
        for (path, contents) in [
            ("MISSIONS/SCRIPTS/alpha.var", &b"VAR(DWORD, source, 10)\nVAR(DWORD, unused, 1)\nVAR(DWORD, out, 0)\n"[..]),
            (FALLBACK_SCRIPT_VARSET_PATH, &b"VAR(DWORD, source, 20)\nVAR(DWORD, unused, 2)\nVAR(DWORD, out, 0)\n"[..]),
            ("MISSIONS/SCRIPTS/gamma.var", &b"VAR(DWORD, unused, 3)\nVAR(DWORD, source, 30)\nVAR(DWORD, out, 0)\nVAR(float, extra, 0.5)\n"[..]),
        ] {
            files.insert(normalize_engine_path("test", path).unwrap(), Arc::from(contents));
        }
        let vfs: Arc<dyn Vfs> = Arc::new(files);
        let mut game = None;
        let mut scripts =
            load_mission_scripts(&vfs, &mission, MissionAssetScope::Full, &mut game).unwrap();
        assert!(scripts.varset_states.is_empty());
        assert!(scripts
            .bundles
            .iter()
            .all(|bundle| bundle.behavior_warm_start.is_none()));
        assert_eq!(
            scripts
                .bundles
                .iter()
                .map(|bundle| (bundle.varset.path.as_str(), bundle.varset.used_fallback))
                .collect::<Vec<_>>(),
            [
                ("MISSIONS/SCRIPTS/alpha.var", false),
                (FALLBACK_SCRIPT_VARSET_PATH, true),
                ("MISSIONS/SCRIPTS/gamma.var", false),
            ]
        );
        let rows = game.as_ref().unwrap().system().players();
        let mut rng = INITIAL_BEHAVIOR_RNG_STATE;
        start_mission_scripts(
            rows,
            &mut scripts,
            100_000,
            &mut rng,
            InitPolicy::Strict,
            |_, _| None,
            &mut Vec::new(),
        )
        .unwrap();
        assert_eq!(scripts.varset_states.len(), 3);
        assert_eq!(scripts.varset_states[0].values[2], VarSetDefault::Dword(12));
        assert_eq!(scripts.varset_states[1].values[2], VarSetDefault::Dword(22));
        assert_eq!(scripts.varset_states[2].values[2], VarSetDefault::Dword(32));
        assert_eq!(
            scripts.varset_states[2].values[3],
            VarSetDefault::FloatBits(0.5_f32.to_bits())
        );
        scripts.varset_states[0].values[0] = VarSetDefault::Dword(99);
        assert_eq!(scripts.varset_states[1].values[0], VarSetDefault::Dword(20));
        assert_eq!(scripts.varset_states[2].values[1], VarSetDefault::Dword(30));
    }

    #[test]
    fn clan_problems_frame_uses_its_own_indexed_live_varset() {
        let base = research_startup_test_vfs_with_raw_tag(
            &[
                Some(b"MISSIONS/SCRIPTS/shared"),
                Some(b"MISSIONS/SCRIPTS/other"),
            ],
            &[b"", b""],
            9,
            None,
        );
        let package = ScriptPackage {
            opcode_handler_count: 73,
            events: vec![
                fparkan_script::ScriptEvent {
                    name_len: 4,
                    name_raw: b"Init\0".to_vec(),
                    event_word: 0,
                    instructions: vec![ScriptInstruction {
                        header_words: [u32::MAX, 2, 42, 6, 6, 0, u32::MAX],
                        references: Vec::new(),
                    }],
                },
                fparkan_script::ScriptEvent {
                    name_len: 9,
                    name_raw: b"Problems0\0".to_vec(),
                    event_word: 0,
                    instructions: vec![ScriptInstruction {
                        header_words: [30, u32::MAX, u32::MAX, u32::MAX, 6, 2, u32::MAX],
                        references: vec![0, 2],
                    }],
                },
            ],
            trailing_bytes: Vec::new(),
            raw: Arc::from(&b""[..]),
        };
        let mut layer = MemoryVfs::default();
        for (path, bytes) in [
            ("MISSIONS/SCRIPTS/other.scr", encode_script_package(&package)),
            ("MISSIONS/SCRIPTS/shared.var", b"VAR(float, wrong, 0.5)\nVAR(DWORD, unused, 0)\nVAR(DWORD, wrong2, 9)\n".to_vec()),
            ("MISSIONS/SCRIPTS/other.var", b"VAR(DWORD, command, 1)\nSTRING(8, label, unused, unused)\nVAR(DWORD, message, 7)\n".to_vec()),
        ] {
            layer.insert(normalize_engine_path("test", path).unwrap(), Arc::from(bytes.into_boxed_slice()));
        }
        let vfs: Arc<dyn Vfs> = Arc::new(OverlayVfs::from_layers(vec![Arc::new(layer), base]));
        let mut engine = create(EngineServices::new(vfs)).unwrap();
        load_gameplay_mission(
            &mut engine,
            MissionRequest {
                key: "MISSIONS/TEST/data.tma".to_string(),
                mode: MissionMode::SingleMission,
            },
            MissionStartupInput {
                queue_time_ms: 100_000,
                research_creation_gate: false,
            },
            None,
        )
        .unwrap();
        let states = loaded_mission_script_varset_states(&engine).unwrap();
        assert_eq!(
            states[1].values,
            [
                VarSetDefault::Dword(1),
                VarSetDefault::UnsupportedString,
                VarSetDefault::Dword(42),
            ]
        );
        let bundles = loaded_mission_script_bundles(&engine).unwrap();
        let instruction = &bundles[1].package.events[1].instructions[0];
        assert_eq!(
            bundles[1]
                .varset
                .declarations
                .resolve_handler30(instruction)
                .unwrap()
                .second,
            7
        );
        assert!(bundles[0]
            .varset
            .declarations
            .resolve_handler30_with_values(instruction, &states[1].values)
            .is_err());
        let frame = step_headless(&mut engine, InputSnapshot::default(), 100_001).unwrap();
        assert_eq!(frame.clan_notices, [MissionNotice::Information(42)]);
    }

    #[test]
    fn malformed_personal_script_varset_does_not_silently_use_fallback() {
        let mut files = MemoryVfs::default();
        files.insert(
            normalize_engine_path("test", "MISSIONS/SCRIPTS/custom.var").expect("path"),
            Arc::from(&b"VAR( DWORD, broken, nope)\n"[..]),
        );
        files.insert(
            normalize_engine_path("test", FALLBACK_SCRIPT_VARSET_PATH).expect("path"),
            Arc::from(&b"VAR( DWORD, fallback, 8)\n"[..]),
        );
        let vfs: Arc<dyn Vfs> = Arc::new(files);
        assert!(matches!(
            load_script_varset(&vfs, "MISSIONS/SCRIPTS/custom"),
            Err(EngineError::VarSet { path, .. }) if path == "MISSIONS/SCRIPTS/custom.var"
        ));
    }

    #[test]
    fn script_formula_table_uses_an_optional_case_insensitive_scr_sibling() {
        let mut files = MemoryVfs::default();
        let vfs: Arc<dyn Vfs> = Arc::new(files.clone());
        assert!(matches!(
            load_script_formula_table(&vfs, "MISSIONS/SCRIPTS/custom.SCR"),
            Ok(None)
        ));

        files.insert(
            normalize_engine_path("test", "MISSIONS/SCRIPTS/custom.fml").expect("path"),
            Arc::from(&b"FUNCTION(value, 1.25, )\n"[..]),
        );
        let vfs: Arc<dyn Vfs> = Arc::new(files);
        let formulas = load_script_formula_table(&vfs, "MISSIONS/SCRIPTS/custom.SCR")
            .expect("load optional formula sibling")
            .expect("formula file exists");
        assert_eq!(formulas.rows.len(), 1);
        assert_eq!(formulas.evaluate_numeric_literal(0), Ok(1.25));
    }

    #[test]
    fn handler_nineteen_init_executes_from_clan_anchor_for_each_bundle() {
        let declarations = fparkan_script::parse_varset(
            b"VAR( DWORD, ClanBaseX, 950)\nVAR( DWORD, ClanBaseY, 1000)\nVAR( DWORD, ClanID, 0)\n",
        )
        .expect("varset");
        let varset = MissionScriptVarSet {
            path: FALLBACK_SCRIPT_VARSET_PATH.to_string(),
            used_fallback: true,
            declarations,
        };
        let bundles = [MissionScriptBundle {
            clan_index: 1,
            base_path: "MISSIONS/SCRIPTS/default".to_string(),
            script_path: "MISSIONS/SCRIPTS/default.scr".to_string(),
            varset: varset.clone(),
            package: ScriptPackage {
                opcode_handler_count: 73,
                events: vec![fparkan_script::ScriptEvent {
                    name_len: 4,
                    name_raw: b"Init\0".to_vec(),
                    event_word: 0x1234_5678,
                    instructions: vec![fparkan_script::ScriptInstruction {
                        header_words: [19, u32::MAX, u32::MAX, u32::MAX, 6, 3, u32::MAX],
                        references: vec![0, 1, 2],
                    }],
                }],
                trailing_bytes: Vec::new(),
                raw: Arc::from(&b""[..]),
            },
            formula_table: None,
            init_execution: MissionScriptInitExecution::Missing,
            init_stubs: Vec::new(),
            behavior_warm_start: None,
            #[cfg(test)]
            trace_timer_rng: None,
        }];

        let mut mission = script_slots_test_mission(&[(false, false, 0); 2]);
        mission.clans[1].anchor = [728.0, 449.0];
        let mut system_rows = system_rows::SystemRows::new();
        system_rows.populate(&mission).expect("System rows");
        // A later TMA change must not change the already-owned System anchor.
        mission.clans[1].anchor = [1.0, 2.0];
        assert_eq!(mission.clans[1].anchor, [1.0, 2.0]);

        let mut scripts = LoadedMissionScripts {
            bundles: bundles.into(),
            ..LoadedMissionScripts::default()
        };
        let mut rng = 1;
        start_mission_scripts(
            &system_rows,
            &mut scripts,
            100_000,
            &mut rng,
            InitPolicy::Strict,
            |_, _| None,
            &mut Vec::new(),
        )
        .expect("exact Init execution from System rows");
        let states = scripts.init_states;
        let bundles = scripts.bundles;
        assert_eq!(
            states,
            vec![MissionScriptInitState {
                clan_index: 1,
                event_index: 0,
                event_word: 0x1234_5678,
                writes: vec![
                    ScriptInitWrite {
                        index: 0,
                        value: VarSetDefault::Dword(728),
                    },
                    ScriptInitWrite {
                        index: 1,
                        value: VarSetDefault::Dword(449),
                    },
                    ScriptInitWrite {
                        index: 2,
                        value: VarSetDefault::Dword(1),
                    },
                ],
            }]
        );
        let runtime_varsets = materialize_script_varset_states(&bundles, &states)
            .expect("materialized per-clan varset");
        assert_eq!(
            runtime_varsets,
            vec![MissionScriptVarSetState {
                clan_index: 1,
                values: vec![
                    VarSetDefault::Dword(728),
                    VarSetDefault::Dword(449),
                    VarSetDefault::Dword(1),
                ],
            }]
        );
        let callback = resolve_handler30_from_varset_state(
            &varset,
            &runtime_varsets[0],
            &ScriptInstruction {
                header_words: [30, 0, 0, 0, 0, 2, 0],
                references: vec![0, 2],
            },
        )
        .expect("runtime Handler(30) callback");
        assert_eq!(
            callback,
            VmHostCallbackCommand {
                mode: 0,
                first: 728,
                second: 1,
            }
        );
    }

    #[test]
    fn handler_nineteen_preview_keeps_unsupported_package_without_partial_writes() {
        let formula_table =
            FormulaTable::parse(b"FUNCTION(add, x + 2, )\nFUNCTION(unsupported, x / 2, )\n");
        let varset = MissionScriptVarSet {
            path: FALLBACK_SCRIPT_VARSET_PATH.to_string(),
            used_fallback: true,
            declarations: fparkan_script::parse_varset(
                b"VAR( DWORD, x, 950)\nVAR( DWORD, y, 1000)\nVAR( DWORD, id, 0)\n",
            )
            .expect("varset"),
        };
        let package = ScriptPackage {
            opcode_handler_count: 73,
            events: vec![fparkan_script::ScriptEvent {
                name_len: 4,
                name_raw: b"Init\0".to_vec(),
                event_word: 0x1234,
                instructions: vec![
                    fparkan_script::ScriptInstruction {
                        header_words: [19, u32::MAX, u32::MAX, u32::MAX, 6, 3, u32::MAX],
                        references: vec![0, 1, 2],
                    },
                    fparkan_script::ScriptInstruction {
                        header_words: [u32::MAX, 0, u32::MAX, u32::MAX, 6, 0, 0],
                        references: Vec::new(),
                    },
                    fparkan_script::ScriptInstruction {
                        header_words: [u32::MAX, 0, u32::MAX, u32::MAX, 6, 0, 1],
                        references: Vec::new(),
                    },
                ],
            }],
            trailing_bytes: Vec::new(),
            raw: Arc::from(&b""[..]),
        };
        let bundle = || MissionScriptBundle {
            clan_index: 0,
            base_path: "MISSIONS/SCRIPTS/default".to_string(),
            script_path: "MISSIONS/SCRIPTS/default.scr".to_string(),
            varset: varset.clone(),
            package: package.clone(),
            formula_table: Some(formula_table.clone()),
            init_execution: MissionScriptInitExecution::Missing,
            init_stubs: Vec::new(),
            behavior_warm_start: None,
            #[cfg(test)]
            trace_timer_rng: None,
        };
        let anchors = [[500.0, 752.0]];
        let mut preview_bundles = vec![bundle()];
        let preview_states = resolve_init_states(
            &anchors,
            &mut preview_bundles,
            InitPolicy::Preview,
            |_, _| None,
            &mut Vec::new(),
        )
        .expect("static preview retains unsupported script");
        assert!(preview_states.is_empty(), "no partial writes are retained");
        assert_eq!(
            preview_bundles[0].init_execution,
            MissionScriptInitExecution::Unsupported {
                event_index: 0,
                instruction_index: 2,
                error: ScriptInitResolveError::UnsupportedFormulaExpression {
                    index: 1,
                    expression: b" x / 2".to_vec(),
                },
            }
        );
        assert_eq!(
            materialize_script_varset_states(&preview_bundles, &preview_states)
                .expect("preview keeps default varset values"),
            vec![MissionScriptVarSetState {
                clan_index: 0,
                values: vec![
                    VarSetDefault::Dword(950),
                    VarSetDefault::Dword(1000),
                    VarSetDefault::Dword(0),
                ],
            }]
        );
        assert_eq!(preview_bundles[0].package, package);

        let mut partial_bundles = vec![
            bundle(),
            MissionScriptBundle {
                clan_index: 1,
                ..bundle()
            },
        ];
        partial_bundles[0].package.events[0].instructions.insert(
            1,
            fparkan_script::ScriptInstruction {
                header_words: [43, u32::MAX, u32::MAX, u32::MAX, 6, 0, u32::MAX],
                references: Vec::new(),
            },
        );
        partial_bundles[0].package.events[0]
            .instructions
            .push(fparkan_script::ScriptInstruction {
                header_words: [u32::MAX, 0, 99, 6, 6, 0, u32::MAX],
                references: Vec::new(),
            });
        partial_bundles[1].package.events[0]
            .instructions
            .truncate(1);
        let partial_states = resolve_init_states(
            &[anchors[0], [10.0, 20.0]],
            &mut partial_bundles,
            InitPolicy::KeepPrefix,
            |_, _| None,
            &mut Vec::new(),
        )
        .expect("partial Init keeps the prefix and continues with the next clan");
        assert!(partial_bundles[0].init_stubs.is_empty());
        assert!(matches!(
            partial_bundles[0].init_execution,
            MissionScriptInitExecution::Unsupported {
                instruction_index: 3,
                ..
            }
        ));
        assert_eq!(
            partial_bundles[1].init_execution,
            MissionScriptInitExecution::Executed { event_index: 0 }
        );
        let cells = materialize_script_varset_states(&partial_bundles, &partial_states).unwrap();
        assert_eq!(
            cells[0].values,
            [
                VarSetDefault::Dword(502),
                VarSetDefault::Dword(752),
                VarSetDefault::Dword(0)
            ]
        );
        assert_eq!(
            cells[1].values,
            [
                VarSetDefault::Dword(10),
                VarSetDefault::Dword(20),
                VarSetDefault::Dword(1)
            ]
        );

        let mut full_bundles = vec![bundle()];
        assert!(matches!(
            resolve_init_states(
                &anchors,
                &mut full_bundles,
                InitPolicy::Strict,
            |_, _| None,
            &mut Vec::new(),
            ),
            Err(EngineError::ScriptInitUnsupported {
                clan_index: 0,
                event_index: 0,
                instruction_index: 2,
                source: ScriptInitResolveError::UnsupportedFormulaExpression {
                    index: 1,
                    expression,
                },
                ..
            }) if expression == b" x / 2"
        ));

        let mut malformed_package = package.clone();
        malformed_package.events[0].instructions[0]
            .references
            .clear();
        let mut malformed_bundle = vec![MissionScriptBundle {
            package: malformed_package,
            ..bundle()
        }];
        assert!(matches!(
            resolve_init_states(
                &anchors,
                &mut malformed_bundle,
                InitPolicy::Preview,
            |_, _| None,
            &mut Vec::new(),
            ),
            Err(EngineError::ScriptInit { message, .. })
                if message.contains("Handler(19) is missing reference 0")
        ));
    }

    #[test]
    fn handler_nineteen_init_matches_original_x87_rounding_and_dword_path() {
        for (value, expected) in [
            (500.2857, 500),
            (751.8217, 752),
            (500.5, 500),
            (501.5, 502),
            (-0.5, 0),
            (-0.4, 0),
            (-0.6, 0),
            (10_000.4, 10_000),
            (10_000.5, 10_000),
            (10_000.6, 10_001),
            (10_001.0, 10_001),
            (4_294_967_296.0, 0),
            (u32::MAX as f32, 0),
            (4_294_967_808.0, 512),
        ] {
            assert_eq!(
                handler19_anchor_word(value, 0, "x").expect("supported anchor"),
                expected,
                "anchor {value:?}"
            );
        }
        assert_eq!(u32::MAX as f32, 4_294_967_296.0);
    }

    #[test]
    fn handler_nineteen_init_rejects_unmodeled_x87_qword_conversions() {
        let qword_limit = 9_223_372_036_854_775_808.0_f32;
        assert_eq!(
            handler19_anchor_word(-qword_limit, 0, "x").expect("valid signed qword minimum"),
            0,
            "the signed qword minimum is representable before low-DWORD conversion"
        );
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, qword_limit] {
            let error =
                handler19_anchor_word(value, 0, "x").expect_err("unmodeled FISTP qword input");
            assert!(matches!(
                error,
                EngineError::ScriptInit { clan_index: 0, message }
                    if message.contains("outside the modeled x87 FISTP qword range")
            ));
        }
    }

    #[test]
    fn handler_thirty_host_callback_obeys_native_mode_and_status_guards() {
        fn command(second: u32) -> VmHostCallbackCommand {
            VmHostCallbackCommand {
                mode: 0,
                first: 0,
                second,
            }
        }

        let mut status = 5;
        let mut outcome = MissionScriptOutcome::Active;
        assert_eq!(
            apply_recovered_script_host_callback(
                MissionMode::SingleMission,
                &mut status,
                &mut outcome,
                command(0),
            ),
            MissionScriptHostEffect::MissionFailed
        );
        assert_eq!((status, outcome), (1, MissionScriptOutcome::Failed));
        outcome = MissionScriptOutcome::Completed;
        assert_eq!(
            apply_recovered_script_host_callback(
                MissionMode::SingleMission,
                &mut status,
                &mut outcome,
                command(0),
            ),
            MissionScriptHostEffect::NoChange
        );
        assert_eq!((status, outcome), (1, MissionScriptOutcome::Completed));
        outcome = MissionScriptOutcome::Failed;

        assert_eq!(
            apply_recovered_script_host_callback(
                MissionMode::SingleMission,
                &mut status,
                &mut outcome,
                command(1),
            ),
            MissionScriptHostEffect::MissionCompleted
        );
        assert_eq!((status, outcome), (0, MissionScriptOutcome::Completed));
        assert_eq!(
            apply_recovered_script_host_callback(
                MissionMode::SingleMission,
                &mut status,
                &mut outcome,
                command(1),
            ),
            MissionScriptHostEffect::NoChange
        );
        assert_eq!((status, outcome), (0, MissionScriptOutcome::Completed));

        assert_eq!(
            apply_recovered_script_host_callback(
                MissionMode::SingleMission,
                &mut status,
                &mut outcome,
                command(0),
            ),
            MissionScriptHostEffect::MissionFailed
        );
        assert_eq!((status, outcome), (1, MissionScriptOutcome::Failed));

        status = 4;
        outcome = MissionScriptOutcome::Active;
        assert_eq!(
            apply_recovered_script_host_callback(
                MissionMode::SingleMission,
                &mut status,
                &mut outcome,
                command(1),
            ),
            MissionScriptHostEffect::MissionCompleted
        );
        assert_eq!((status, outcome), (0, MissionScriptOutcome::Completed));

        status = 5;
        outcome = MissionScriptOutcome::Active;
        assert_eq!(
            apply_recovered_script_host_callback(
                MissionMode::AutoDemo,
                &mut status,
                &mut outcome,
                command(0),
            ),
            MissionScriptHostEffect::Unhandled
        );
        assert_eq!((status, outcome), (5, MissionScriptOutcome::Active));

        for command in [
            VmHostCallbackCommand {
                mode: 1,
                first: 0,
                second: 0,
            },
            VmHostCallbackCommand {
                mode: 0,
                first: 3,
                second: 0,
            },
            VmHostCallbackCommand {
                mode: 0,
                first: 0,
                second: 42,
            },
        ] {
            assert_eq!(
                apply_recovered_script_host_callback(
                    MissionMode::SingleMission,
                    &mut status,
                    &mut outcome,
                    command,
                ),
                MissionScriptHostEffect::Unhandled
            );
            assert_eq!((status, outcome), (5, MissionScriptOutcome::Active));
        }
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn licensed_autodemo_load_resolves_native_handler19_init_for_both_clans() {
        let root = licensed_root("IS");
        let vfs: Arc<dyn Vfs> = Arc::new(DirectoryVfs::new(root));
        let mut engine = create(EngineServices::new(vfs)).expect("engine");
        let loaded = load_mission(
            &mut engine,
            MissionRequest {
                key: "MISSIONS/Autodemo.00/data.tma".to_string(),
                mode: MissionMode::AutoDemo,
            },
            MissionStartupInput {
                queue_time_ms: 100_000,
                research_creation_gate: false,
            },
        )
        .expect("load licensed AutoDemo");

        let mission = loaded_mission_document(&engine).expect("mission document");
        let drafts = loaded_mission_object_drafts(&engine).expect("object drafts");
        assert_eq!(drafts.len(), mission.objects.len());
        assert!(mission
            .objects
            .iter()
            .any(|object| object.raw_after_resource != object.identity_or_clan_raw));
        for (object, draft) in mission.objects.iter().zip(drafts) {
            assert_eq!(draft.raw_after_resource, object.raw_after_resource);
            assert_eq!(draft.identity_or_clan_raw, object.identity_or_clan_raw);
        }

        let distributors =
            loaded_mission_behavior_distributors(&engine).expect("Behavior distributors");
        assert_eq!(
            distributors
                .iter()
                .map(|distributor| (distributor.clan_index, distributor.super_ai_visible))
                .collect::<Vec<_>>(),
            vec![(0, true), (1, true)]
        );
        let ore_states = loaded_mission_behavior_ore_states(&engine).expect("Behavior ore state");
        let unit_dat_drafts = drafts
            .iter()
            .filter(|draft| draft.unit_dat_header_flags.is_some())
            .collect::<Vec<_>>();
        assert_eq!(ore_states.len(), unit_dat_drafts.len());
        assert_eq!(ore_states.len(), 8);
        for state in ore_states {
            let draft = unit_dat_drafts
                .iter()
                .find(|draft| draft.original_id == Some(state.original_id))
                .expect("ore state has a Unit DAT source");
            assert_eq!(
                state.handle,
                handle_by_original_id(&engine.world, state.original_id).unwrap()
            );
            assert_eq!(state.class_flags, draft.unit_dat_header_flags.unwrap());
            assert_eq!(state.current_ore_bits, 0);
            assert_eq!(state.maximum_ore_bits, 0);
        }
        let registered = distributors
            .iter()
            .flat_map(|distributor| {
                distributor
                    .registered_objects
                    .iter()
                    .map(move |object| (distributor.clan_index, object))
            })
            .collect::<Vec<_>>();
        assert_eq!(
            registered
                .iter()
                .map(|(clan_index, object)| {
                    let draft = drafts
                        .iter()
                        .find(|draft| draft.original_id == Some(object.original_id))
                        .expect("registered object draft");
                    (
                        *clan_index,
                        object.original_id,
                        draft.resource_name_raw.as_slice(),
                        object.selector,
                        object.class_flags,
                        object.share.to_bits(),
                        object.native_tail,
                    )
                })
                .collect::<Vec<_>>(),
            vec![
                (
                    0,
                    OriginalObjectId(4),
                    &b"UNITS\\BUILDS\\PLANT\\wor_l_n1.dat"[..],
                    0,
                    0x8000_0010,
                    0x3f00_0000,
                    [0; 5],
                ),
                (
                    0,
                    OriginalObjectId(6),
                    &b"UNITS\\BUILDS\\GENER\\gener01.dat"[..],
                    0,
                    0x8000_0002,
                    0x3f00_0000,
                    [0; 5],
                ),
                (
                    1,
                    OriginalObjectId(5),
                    &b"UNITS\\BUILDS\\PLANT\\wor_l_n1.dat"[..],
                    1,
                    0x8000_0010,
                    0x3f00_0000,
                    [0; 5],
                ),
                (
                    1,
                    OriginalObjectId(7),
                    &b"UNITS\\BUILDS\\GENER\\gener01.dat"[..],
                    1,
                    0x8000_0002,
                    0x3f00_0000,
                    [0; 5],
                ),
            ]
        );
        assert_eq!(registered.len(), 4);
        assert!(ore_states.iter().any(|state| {
            state.class_flags == 0x0100_8000
                && !distributors.iter().any(|distributor| {
                    distributor
                        .registered_objects
                        .iter()
                        .any(|object| object.handle == state.handle)
                })
        }));
        for (_, object) in registered {
            assert_eq!(
                handle_by_original_id(&engine.world, object.original_id),
                Some(object.handle)
            );
        }

        assert_eq!(
            mission
                .clans
                .iter()
                .map(|clan| clan.anchor)
                .collect::<Vec<_>>(),
            vec![[500.2857, 751.8217], [728.0, 449.0]]
        );
        assert_eq!(loaded.script_bundle_count, 2);
        assert_eq!(loaded.script_init_state_count, 2);
        assert_eq!(loaded.script_varset_state_count, 2);
        let script_bundles = loaded_mission_script_bundles(&engine).expect("script bundles");
        assert_eq!(script_bundles.len(), 2);
        assert!(script_bundles.iter().all(|bundle| bundle.init_execution
            == MissionScriptInitExecution::Executed { event_index: 0 }));
        for bundle in script_bundles {
            let init = bundle
                .package
                .events
                .iter()
                .find(|event| event.name_raw.split(|byte| *byte == 0).next() == Some(&b"Init"[..]))
                .expect("first Init event");
            let instruction = init.instructions.first().expect("Handler(19) action");
            assert_eq!(
                instruction.header_words,
                [19, u32::MAX, u32::MAX, u32::MAX, 6, 3, u32::MAX]
            );
            assert_eq!(instruction.references.as_slice(), &[224, 225, 226]);
        }
        assert_eq!(engine.behavior_rng_state, 0xc823_f683);
        assert_eq!(
            loaded_mission_script_bundles(&engine)
                .expect("warmed script bundles")
                .iter()
                .map(|bundle| bundle
                    .behavior_warm_start
                    .expect("full startup warms the AI"))
                .map(|warm_start| warm_start.next_deadline_ms)
                .collect::<Vec<_>>(),
            vec![100_202, 100_200]
        );

        let varsets = loaded_mission_script_varset_states(&engine).expect("per-clan varsets");
        let clan_zero = varsets
            .iter()
            .find(|state| state.clan_index == 0)
            .expect("first clan varset");
        let clan_one = varsets
            .iter()
            .find(|state| state.clan_index == 1)
            .expect("second clan varset");
        assert_eq!(
            &clan_zero.values[224..227],
            &[
                VarSetDefault::Dword(500),
                VarSetDefault::Dword(752),
                VarSetDefault::Dword(0),
            ]
        );
        assert_eq!(
            &clan_one.values[224..227],
            &[
                VarSetDefault::Dword(728),
                VarSetDefault::Dword(449),
                VarSetDefault::Dword(1),
            ]
        );
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn autodemo_registers_reinforcements_and_moves_six_patrolling_robots() {
        let vfs = Arc::new(DirectoryVfs::new(licensed_root("IS")));
        let mut engine = create(EngineServices::new(vfs)).unwrap();
        let loaded = load_mission_with_init_stubs(
            &mut engine,
            MissionRequest {
                key: "MISSIONS/Autodemo.00/data.tma".into(),
                mode: MissionMode::AutoDemo,
            },
            MissionStartupInput {
                queue_time_ms: 0,
                research_creation_gate: false,
            },
        )
        .unwrap();
        assert_eq!(loaded.object_count, 8);
        assert_eq!(loaded.registered_objects, 10);
        let roots = loaded_mission_object_drafts(&engine).unwrap();
        let extras = &roots[loaded.object_count..loaded.registered_objects];
        let mut newcomers = Vec::new();
        for (clan, (root, resource)) in extras
            .iter()
            .zip(["t_b_wlk1.dat", "w_b_fly1.dat"])
            .enumerate()
        {
            assert_eq!(root.raw_after_resource, clan as u32);
            assert!(root.resource_name_raw.ends_with(resource.as_bytes()));
            assert!(!root.visual_ids.is_empty());
            let handle = mission_object_handle(&engine, root.original_id.unwrap()).unwrap();
            newcomers.push((handle, root.position.map(f32::to_bits)));
        }
        assert_eq!(extras.len(), 2);
        let start = frame(&mut engine, 0).unwrap().snapshot;
        assert_eq!(start.objects.len(), 10);
        for (handle, position) in newcomers {
            assert!(start
                .transforms
                .iter()
                .any(|(h, pose)| *h == handle && pose.position == position));
        }
        for tick in 1..=300 {
            frame(&mut engine, tick * 1000 / 60).unwrap();
        }
        let later = frame(&mut engine, 5_000).unwrap().snapshot;
        assert_eq!(later.objects.len(), 10);
        let moved: Vec<_> = start
            .transforms
            .iter()
            .filter_map(|(handle, before)| {
                let after = later.transforms.iter().find(|(h, _)| h == handle)?.1;
                let [x0, y0, _] = before.position.map(f32::from_bits);
                let [x1, y1, _] = after.position.map(f32::from_bits);
                let distance = (x1 - x0).hypot(y1 - y0);
                (distance > 0.0).then_some(distance)
            })
            .collect();
        assert_eq!(moved.len(), 6, "all six starting robots should patrol");
        assert!(
            moved
                .iter()
                .all(|distance| (10.0..=45.01).contains(distance)),
            "{moved:?}"
        );
        let mut first_shot = None;
        let mut first_destroyed = None;
        let mut replacements = Vec::new();
        for tick in 301..=3_600 {
            let now = tick * 1_000 / 60;
            let result = frame(&mut engine, now).unwrap();
            assert_eq!(result.snapshot.objects.len(), 10);
            assert_eq!(result.autodemo_reinforcement_unavailable, 0);
            for event in result.autodemo_combat_events {
                match event {
                    AutoDemoCombatEvent::Shot {
                        shooter,
                        target,
                        projectile,
                        ..
                    } => {
                        assert_ne!(shooter, target);
                        assert!(projectile < autodemo_projectile_types(&engine).len());
                        first_shot.get_or_insert(now);
                    }
                    AutoDemoCombatEvent::Destroyed { target, .. } => {
                        assert!(!result.snapshot.objects.contains(&target));
                        assert!(!result
                            .snapshot
                            .transforms
                            .iter()
                            .any(|(handle, _)| *handle == target));
                        first_destroyed.get_or_insert(now);
                    }
                    AutoDemoCombatEvent::BuildingHit { .. }
                    | AutoDemoCombatEvent::WindupSound(_) => {}
                }
            }
            for replacement in result.autodemo_reinforcements {
                assert!(result.snapshot.objects.contains(&replacement.handle));
                assert_eq!(
                    fparkan_world::identity_metadata(&engine.world, replacement.handle)
                        .unwrap()
                        .owner_id,
                    Some(fparkan_world::OwnerId(replacement.clan))
                );
                assert!(loaded_mission_control_device_tables(&engine)
                    .unwrap()
                    .iter()
                    .any(|table| table.handle == replacement.handle));
                replacements.push(replacement);
            }
        }
        let first_shot = first_shot.expect("AutoDemo units should fire");
        let first_destroyed = first_destroyed.expect("Autonomous projectiles should remove a unit");
        assert!(first_shot < first_destroyed);
        assert!(replacements.len() >= 2);
        let first = replacements[0];
        assert!(
            loaded_mission_object_drafts(&engine).unwrap()[first.object_index]
                .resource_name_raw
                .ends_with(b"w_b_trk1.dat")
        );
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn full_load_builds_control_tables_for_autodemo_robots_and_buildings() {
        let mut engine = create(EngineServices::new(Arc::new(DirectoryVfs::new(
            licensed_root("IS"),
        ))))
        .unwrap();
        load_mission(
            &mut engine,
            MissionRequest {
                key: "MISSIONS/Autodemo.00/data.tma".into(),
                mode: MissionMode::AutoDemo,
            },
            MissionStartupInput {
                queue_time_ms: 100_000,
                research_creation_gate: false,
            },
        )
        .unwrap();
        let tables = loaded_mission_control_device_tables(&engine).unwrap();
        let expected_counts = [14, 12, 15, 13, 12, 12, 11, 11];
        assert_eq!(tables.len(), expected_counts.len());
        for (table, expected_count) in tables.iter().zip(expected_counts) {
            let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
                panic!("object {:?}: {:?}", table.original_id, table.status);
            };
            assert_eq!(
                devices.len(),
                expected_count,
                "object {:?}",
                table.original_id
            );
        }
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn full_load_builds_initial_behavior_control_groupings_for_autodemo() {
        let mut engine = create(EngineServices::new(Arc::new(DirectoryVfs::new(
            licensed_root("IS"),
        ))))
        .expect("engine");
        load_mission(
            &mut engine,
            MissionRequest {
                key: "MISSIONS/Autodemo.00/data.tma".into(),
                mode: MissionMode::AutoDemo,
            },
            MissionStartupInput {
                queue_time_ms: 100_000,
                research_creation_gate: false,
            },
        )
        .expect("load licensed AutoDemo with explicit startup inputs");

        let groupings =
            loaded_mission_behavior_control_groupings(&engine).expect("initial Behavior groupings");
        let group = |header_device_ordinal, candidate_device_ordinals: &[usize]| {
            MissionBehaviorControlGroup {
                header_device_ordinal,
                candidate_device_ordinals: candidate_device_ordinals.to_vec(),
                tag30_device_ordinals: Vec::new(),
            }
        };
        let expected = [
            (0, vec![group(6, &[10, 11, 12, 13])]),
            (1, vec![group(6, &[10, 11])]),
            (2, vec![group(8, &[12, 13, 14])]),
            (3, vec![group(6, &[10, 11, 12])]),
            (4, Vec::new()),
            (5, Vec::new()),
            (6, Vec::new()),
            (7, Vec::new()),
        ];
        assert_eq!(groupings.len(), expected.len());
        for (original_id, expected_groups) in expected {
            let state = groupings
                .iter()
                .find(|state| state.original_id == Some(OriginalObjectId(original_id)))
                .expect("grouping for AutoDemo Control object");
            assert_eq!(
                state.grouping,
                Ok(MissionBehaviorControlGrouping {
                    groups: expected_groups,
                    ungrouped_candidate_device_ordinals: Vec::new(),
                }),
                "original object {original_id}"
            );
        }
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn full_load_queries_control_selector_15_against_frozen_native_inputs() {
        let mut engine = create(EngineServices::new(Arc::new(DirectoryVfs::new(
            licensed_root("IS"),
        ))))
        .expect("engine");
        load_mission(
            &mut engine,
            MissionRequest {
                key: "MISSIONS/Autodemo.00/data.tma".into(),
                mode: MissionMode::AutoDemo,
            },
            MissionStartupInput {
                queue_time_ms: 100_000,
                research_creation_gate: false,
            },
        )
        .expect("load licensed AutoDemo with explicit startup inputs");

        let tables = loaded_mission_control_device_tables(&engine).expect("Control tables");
        let expected = [
            (0, Some(0x4657_2800)),
            (1, Some(0x4636_d000)),
            (2, Some(0x467b_4001)),
            (3, Some(0x468c_a000)),
            (4, Some(0x46ec_4001)),
            (5, Some(0x46ec_4001)),
            (6, None),
            (7, None),
        ];
        assert_eq!(tables.len(), expected.len());
        for (original_id, expected_bits) in expected {
            let table = tables
                .iter()
                .find(|table| table.original_id == Some(OriginalObjectId(original_id)))
                .expect("AutoDemo Control table for original object");
            let actual = query_loaded_mission_control_resource(&engine, table.handle, 15)
                .expect("selector 15 query")
                .map(f32::to_bits);
            assert_eq!(actual, expected_bits, "original object {original_id}");
        }
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn full_load_queries_indexed_control_selector_400_for_all_autodemo_devices() {
        let mut engine = create(EngineServices::new(Arc::new(DirectoryVfs::new(
            licensed_root("IS"),
        ))))
        .expect("engine");
        load_mission(
            &mut engine,
            MissionRequest {
                key: "MISSIONS/Autodemo.00/data.tma".into(),
                mode: MissionMode::AutoDemo,
            },
            MissionStartupInput {
                queue_time_ms: 100_000,
                research_creation_gate: false,
            },
        )
        .expect("load licensed AutoDemo with explicit startup inputs");

        let tables = loaded_mission_control_device_tables(&engine).expect("Control tables");
        let expected: [(u32, usize, &[u32]); 8] = [
            (0, 33, &[0, 0, 0, 0, 0, 0, 16, 19, 16, 18, 27, 30, 31, 32]),
            (1, 23, &[0, 0, 0, 0, 0, 0, 10, 13, 10, 11, 19, 22]),
            (2, 26, &[0, 0, 0, 0, 0, 0, 0, 0, 8, 9, 8, 10, 19, 22, 25]),
            (3, 29, &[0, 0, 0, 0, 0, 0, 16, 21, 16, 20, 26, 27, 28]),
            (4, 32, &[5, 5, 1, 23, 3, 22, 7, 19, 16, 23, 5, 29]),
            (5, 32, &[5, 5, 1, 23, 3, 22, 7, 19, 16, 23, 5, 29]),
            (6, 22, &[17, 19, 19, 15, 13, 14, 10, 11, 4, 5, 7]),
            (7, 22, &[17, 19, 19, 15, 13, 14, 10, 11, 4, 5, 7]),
        ];
        assert_eq!(tables.len(), expected.len());

        let mut queried_devices = 0;
        for (original_id, expected_provider_rows, expected_keys) in expected {
            let table = tables
                .iter()
                .find(|table| table.original_id == Some(OriginalObjectId(original_id)))
                .expect("AutoDemo Control table for original object");
            let devices = match &table.status {
                MissionControlDeviceTableStatus::Available(devices) => devices,
                MissionControlDeviceTableStatus::Unavailable(reason) => {
                    panic!("Control table for object {original_id} is unavailable: {reason:?}");
                }
            };
            let provider_rows = match &table.node_provider_status {
                MissionControlNodeProviderTableStatus::Available(rows) => rows,
                MissionControlNodeProviderTableStatus::Unavailable(reason) => {
                    panic!("provider rows for object {original_id} are unavailable: {reason:?}");
                }
            };
            assert_eq!(
                devices.len(),
                expected_keys.len(),
                "device count for {original_id}"
            );
            assert_eq!(
                provider_rows.len(),
                expected_provider_rows,
                "provider row count for {original_id}"
            );

            for (device_index, expected_key) in expected_keys.iter().copied().enumerate() {
                let device = &devices[device_index];
                assert_eq!(
                    device.key, expected_key,
                    "provider key for object {original_id}, device {device_index}"
                );
                assert!(
                    (expected_key as usize) < provider_rows.len(),
                    "provider key for object {original_id}, device {device_index}"
                );
                let actual = query_loaded_mission_control_device_selector(
                    &engine,
                    table.handle,
                    device_index,
                    0x400,
                )
                .expect("selector 0x400 query");
                assert_eq!(
                    actual.map(f32::to_bits),
                    Some(0x3f80_0000),
                    "current provider value for object {original_id}, device {device_index}, key {expected_key}"
                );
                queried_devices += 1;
            }
        }
        assert_eq!(queried_devices, 100);
    }

    #[test]
    #[ignore = "requires licensed AutoDemo corpus"]
    fn licensed_autodemo_queries_selector_6_for_all_effective_factory2_pairs() {
        let mut engine = create(EngineServices::new(Arc::new(DirectoryVfs::new(
            licensed_root("IS"),
        ))))
        .expect("engine");
        load_mission(
            &mut engine,
            MissionRequest {
                key: "MISSIONS/Autodemo.00/data.tma".into(),
                mode: MissionMode::AutoDemo,
            },
            MissionStartupInput {
                queue_time_ms: 100_000,
                research_creation_gate: false,
            },
        )
        .unwrap_or_else(|error| {
            panic!("full AutoDemo load failed before selector-6 queries: {error:?}")
        });

        let expected_vectors = [
            ("bb_m_01", 0x43fa_0000),
            ("bm_m_01", 0x444a_8000),
            ("bl_l_01", 0x436b_0000),
            ("br_b_01", 0x44ed_8000),
            ("bf_b_01", 0x4445_8000),
            ("bl_m_01", 0x443b_8000),
            ("bm_l_01", 0x43aa_0000),
        ];
        let tables = loaded_mission_control_device_tables(&engine).expect("Control tables");
        let mut observed = Vec::new();
        for table in tables {
            let devices = match &table.status {
                MissionControlDeviceTableStatus::Available(devices) => devices,
                MissionControlDeviceTableStatus::Unavailable(reason) => {
                    panic!(
                        "Control table for object {:?} is unavailable before selector-6 census: {reason:?}",
                        table.original_id
                    );
                }
            };
            for (device_index, device) in devices.iter().enumerate() {
                if device.descriptor.tag != 2 || device.factory_tag != 2 {
                    continue;
                }
                let pair = factory2_pair_from_record(&device.descriptor);
                let result = query_loaded_mission_control_device_selector(
                    &engine,
                    table.handle,
                    device_index,
                    6,
                );
                observed.push((table.original_id, device_index, pair, result));
            }
        }

        let mut observed_pairs = Vec::new();
        let mut mismatches = Vec::new();
        for (original_id, device_index, pair, result) in &observed {
            let pair_label = pair
                .as_ref()
                .map(|pair| format!("{}:{}", pair.archive, pair.name))
                .unwrap_or_else(|| "<unparsed>".to_string());
            match result {
                Ok(Some(value)) => println!(
                    "selector6 object={original_id:?} device={device_index} pair={pair_label} result=Some({:08x})",
                    value.to_bits()
                ),
                Ok(None) => println!(
                    "selector6 object={original_id:?} device={device_index} pair={pair_label} result=None"
                ),
                Err(error) => println!(
                    "selector6 object={original_id:?} device={device_index} pair={pair_label} error={error:?}"
                ),
            }

            let Some(pair) = pair else {
                mismatches.push(format!(
                    "object {original_id:?} device {device_index}: malformed factory-2 pair"
                ));
                continue;
            };
            if !pair.archive.eq_ignore_ascii_case("objects.rlb") {
                mismatches.push(format!(
                    "object {original_id:?} device {device_index}: unexpected archive {}",
                    pair.archive
                ));
                continue;
            }
            let name = pair.name.to_ascii_lowercase();
            if !observed_pairs.contains(&name) {
                observed_pairs.push(name.clone());
            }
            let expected = expected_vectors
                .iter()
                .find(|(expected_name, _)| name.as_str() == *expected_name)
                .map(|(_, bits)| *bits);
            match (result, expected) {
                (Ok(Some(value)), Some(expected_bits)) if value.to_bits() == expected_bits => {}
                (Ok(Some(value)), Some(expected_bits)) => mismatches.push(format!(
                    "object {original_id:?} device {device_index} pair {name}: expected {expected_bits:08x}, got {:08x}",
                    value.to_bits()
                )),
                (Ok(None), Some(_)) => mismatches.push(format!(
                    "object {original_id:?} device {device_index} pair {name}: native selector returned None"
                )),
                (Err(error), Some(_)) => mismatches.push(format!(
                    "object {original_id:?} device {device_index} pair {name}: {error:?}"
                )),
                (_, None) => mismatches.push(format!(
                    "object {original_id:?} device {device_index}: pair {name} is not in the frozen native vectors"
                )),
            }
        }

        observed_pairs.sort();
        let mut expected_pairs = expected_vectors
            .iter()
            .map(|(name, _)| (*name).to_string())
            .collect::<Vec<_>>();
        expected_pairs.sort();
        println!(
            "selector6 census: effective_devices={}, distinct_pairs={}, pairs={observed_pairs:?}",
            observed.len(),
            observed_pairs.len()
        );
        assert_eq!(
            observed_pairs, expected_pairs,
            "actual effective AutoDemo factory-2 pair census differs from the frozen vector set"
        );
        assert!(
            mismatches.is_empty(),
            "selector-6 mismatches: {mismatches:#?}"
        );
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn headless_step_runs_resource_schedule_and_rolls_back_both_error_paths() {
        let mut engine = create(EngineServices::new(Arc::new(DirectoryVfs::new(
            licensed_root("IS"),
        ))))
        .expect("engine");
        load_mission(
            &mut engine,
            MissionRequest {
                key: "MISSIONS/Autodemo.00/data.tma".into(),
                mode: MissionMode::AutoDemo,
            },
            MissionStartupInput {
                queue_time_ms: 100_000,
                research_creation_gate: false,
            },
        )
        .expect("licensed mission");
        let schedules = |engine: &Engine| {
            loaded_mission_script_bundles(engine)
                .unwrap()
                .iter()
                .map(|bundle| bundle.behavior_warm_start)
                .collect::<Vec<_>>()
        };
        let initial = schedules(&engine);
        frame(&mut engine, 100_200).expect("deadline equality");
        assert_eq!(schedules(&engine), initial);
        let result =
            step_headless(&mut engine, InputSnapshot::default(), 100_201).expect("due clan 1");
        assert_eq!(result.snapshot.tick.0, 2);
        let after = schedules(&engine);
        assert_eq!(after[0], initial[0]);
        let updated = after[1].expect("clan 1 schedule");
        assert_eq!(updated.first_time_ms, 100_201);
        assert!(f32::from_bits(updated.cleared_words[0]) > 0.0);

        let resources = |engine: &Engine| {
            let state = engine.loaded.as_ref().unwrap();
            (
                state.behavior_distributors.clone(),
                state.behavior_ore_states.clone(),
                state.control_device_tables.clone(),
                schedules(engine),
                engine.behavior_rng_state,
            )
        };
        let saved_controls = engine
            .loaded
            .as_ref()
            .unwrap()
            .control_device_tables
            .clone();
        let plant = engine
            .loaded
            .as_ref()
            .unwrap()
            .behavior_distributors
            .iter()
            .find(|distributor| distributor.clan_index == 1)
            .unwrap()
            .registered_objects
            .iter()
            .find(|object| object.class_flags == 0x8000_0010)
            .unwrap()
            .handle;
        engine
            .loaded
            .as_mut()
            .unwrap()
            .control_device_tables
            .retain(|table| table.handle != plant);
        let before = resources(&engine);
        let world_before = fparkan_world::canonical_state_hash(&engine.world);
        assert!(matches!(
            step_headless(&mut engine, InputSnapshot::default(), 100_500),
            Err(EngineError::BehaviorDistributorTick { clan_index: 1, .. })
        ));
        assert_eq!(resources(&engine), before);
        assert_eq!(
            fparkan_world::canonical_state_hash(&engine.world),
            world_before
        );

        engine.loaded.as_mut().unwrap().control_device_tables = saved_controls;
        let stale = construct_object(&mut engine.world, ObjectDraft { original_id: None }).unwrap();
        register_object(&mut engine.world, stale).unwrap();
        fparkan_world::enqueue(
            &mut engine.world,
            fparkan_world::WorldCommand {
                sequence: 0,
                target: Some(stale),
            },
        )
        .unwrap();
        fparkan_world::request_delete(&mut engine.world, stale).unwrap();
        let before = resources(&engine);
        let world_before = fparkan_world::canonical_state_hash(&engine.world);
        assert!(matches!(
            step_headless(&mut engine, InputSnapshot::default(), 100_500),
            Err(EngineError::World(_))
        ));
        assert_eq!(
            resources(&engine),
            before,
            "a failed world step must not publish staged resource ticks"
        );
        assert_eq!(
            fparkan_world::canonical_state_hash(&engine.world),
            world_before
        );
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn licensed_autodemo_resource_ticks_use_queue_time_and_real_generator_profile() {
        let root = licensed_root("IS");
        let vfs: Arc<dyn Vfs> = Arc::new(DirectoryVfs::new(root));
        let mut engine = create(EngineServices::new(vfs)).expect("engine");
        load_mission(
            &mut engine,
            MissionRequest {
                key: "MISSIONS/Autodemo.00/data.tma".to_string(),
                mode: MissionMode::AutoDemo,
            },
            MissionStartupInput {
                queue_time_ms: 100_000,
                research_creation_gate: false,
            },
        )
        .expect("load licensed AutoDemo");

        let deadlines = loaded_mission_script_bundles(&engine)
            .expect("script bundles")
            .iter()
            .map(|bundle| {
                (
                    bundle.clan_index,
                    bundle
                        .behavior_warm_start
                        .expect("full load warm-start")
                        .next_deadline_ms,
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(deadlines, [(0, 100_202), (1, 100_200)]);
        assert_eq!(
            advance_loaded_mission_resources(&mut engine, 100_000)
                .expect("no due resource tick at warm start"),
            0
        );
        assert_eq!(
            advance_loaded_mission_resources(&mut engine, 100_200)
                .expect("strict deadline equality is not due"),
            0
        );

        assert_eq!(
            advance_loaded_mission_resources(&mut engine, 100_201).expect("clan 1 resource tick"),
            1
        );
        let first_totals = loaded_mission_script_bundles(&engine)
            .expect("bundles after first tick")
            .iter()
            .find(|bundle| bundle.clan_index == 1)
            .and_then(|bundle| bundle.behavior_warm_start)
            .expect("clan 1 scheduler")
            .cleared_words;
        assert!(
            f32::from_bits(first_totals[0]) > 0.0,
            "clan 1's real prof_generator.var contributes power"
        );
        assert_eq!(
            advance_loaded_mission_resources(&mut engine, 100_202)
                .expect("clan 0 deadline equality is not due"),
            0
        );

        assert_eq!(
            advance_loaded_mission_resources(&mut engine, 100_203).expect("clan 0 resource tick"),
            1
        );
        let second_totals = loaded_mission_script_bundles(&engine)
            .expect("bundles after second tick")
            .iter()
            .find(|bundle| bundle.clan_index == 0)
            .and_then(|bundle| bundle.behavior_warm_start)
            .expect("clan 0 scheduler")
            .cleared_words;
        assert!(
            f32::from_bits(second_totals[0]) > 0.0,
            "clan 0's real prof_generator.var contributes power"
        );

        let first_tick_time = 100_500;
        let deadlines = loaded_mission_script_bundles(&engine)
            .expect("bundles after one tick per clan")
            .iter()
            .map(|bundle| {
                bundle
                    .behavior_warm_start
                    .expect("full load warm-start")
                    .next_deadline_ms
            })
            .collect::<Vec<_>>();
        assert!(deadlines.iter().all(|deadline| *deadline < first_tick_time));
        assert_eq!(
            advance_loaded_mission_resources(&mut engine, first_tick_time)
                .expect("second resource tick for each clan"),
            2
        );
        let totals_at_100500 = loaded_mission_script_bundles(&engine)
            .expect("bundles at 100500")
            .iter()
            .map(|bundle| {
                (
                    bundle.clan_index,
                    bundle.behavior_warm_start.expect("full load warm-start"),
                )
            })
            .collect::<Vec<_>>();
        for (clan, warm_start) in &totals_at_100500 {
            assert_eq!(warm_start.first_time_ms, first_tick_time);
            let elapsed = if *clan == 0 { 297 } else { 299 };
            assert_eq!(
                warm_start.cleared_words[0],
                (behavior_elapsed_seconds(elapsed) * 10.0).to_bits(),
                "clan {clan} recomputes power availability from the elapsed interval"
            );
        }

        assert_eq!(
            advance_loaded_mission_resources(&mut engine, 101_000)
                .expect("third resource tick for each clan"),
            2
        );
        let totals_at_101000 = loaded_mission_script_bundles(&engine)
            .expect("bundles at 101000")
            .iter()
            .map(|bundle| {
                (
                    bundle.clan_index,
                    bundle.behavior_warm_start.expect("full load warm-start"),
                )
            })
            .collect::<Vec<_>>();
        for (clan, warm_start) in &totals_at_101000 {
            assert_eq!(warm_start.first_time_ms, 101_000);
            assert_eq!(
                warm_start.cleared_words[0],
                5.0_f32.to_bits(),
                "clan {clan} replaces totals with the latest interval"
            );
            let previous = totals_at_100500
                .iter()
                .find(|(previous_clan, _)| previous_clan == clan)
                .expect("same clan totals at previous tick")
                .1;
            assert_ne!(warm_start.cleared_words[0], previous.cleared_words[0]);
        }

        assert!(loaded_mission_behavior_profiles(&engine)
            .expect("loaded profiles")
            .iter()
            .filter(|profile| profile.class_flags == 0x8000_0002)
            .all(|profile| profile.transfer_power_out_bits == 10.0_f32.to_bits()));

        for clan in [0, 1] {
            let distributor = loaded_mission_behavior_distributors(&engine)
                .expect("loaded distributors")
                .iter()
                .find(|distributor| distributor.clan_index == clan)
                .expect("loaded clan distributor");
            assert_eq!(distributor.registered_objects.len(), 2);
            let generator = loaded_mission_behavior_distributors(&engine)
                .expect("loaded distributors")
                .iter()
                .find(|distributor| distributor.clan_index == clan)
                .and_then(|distributor| {
                    distributor
                        .registered_objects
                        .iter()
                        .find(|object| object.class_flags == 0x8000_0002)
                })
                .expect("licensed AutoDemo generator row");
            let profile = loaded_mission_behavior_profiles(&engine)
                .expect("loaded Behavior profiles")
                .iter()
                .find(|profile| profile.handle == generator.handle)
                .expect("generator profile");
            let totals = totals_at_101000
                .iter()
                .find(|(candidate, _)| *candidate == clan)
                .expect("generator clan totals")
                .1
                .cleared_words;
            println!(
                "licensed AutoDemo Behavior tick: clan={clan} ObjectId={} profile={} Transfer_Power_Out={} PowerAvailable={} at queue times 100201/100203,100500,101000; registered rows={}",
                generator.original_id.0,
                profile.profile_entry.as_deref().unwrap_or("<defaults>"),
                f32::from_bits(profile.transfer_power_out_bits),
                f32::from_bits(totals[0]),
                distributor.registered_objects.len(),
            );
        }

        let second_plant = {
            let loaded = engine.loaded.as_mut().expect("loaded mission state");
            let second = loaded
                .behavior_distributors
                .iter()
                .find(|distributor| distributor.clan_index == 1)
                .expect("clan 1 distributor");
            let plant = second
                .registered_objects
                .iter()
                .find(|object| object.class_flags == 0x8000_0010)
                .expect("clan 1 plant")
                .clone();
            loaded
                .control_device_tables
                .retain(|table| table.handle != plant.handle);
            plant
        };
        assert_eq!(second_plant.class_flags, 0x8000_0010);
        let before_distributors = loaded_mission_behavior_distributors(&engine)
            .expect("rollback distributor snapshot")
            .to_vec();
        let before_ore_states = loaded_mission_behavior_ore_states(&engine)
            .expect("rollback ore snapshot")
            .to_vec();
        let before_controls = loaded_mission_control_device_tables(&engine)
            .expect("rollback Control snapshot")
            .to_vec();
        let before_warm_starts = loaded_mission_script_bundles(&engine)
            .expect("rollback bundles")
            .iter()
            .map(|bundle| bundle.behavior_warm_start)
            .collect::<Vec<_>>();
        let before_rng = engine.behavior_rng_state;
        let error = advance_loaded_mission_resources(&mut engine, 102_000)
            .expect_err("missing clan 1 plant Control table fails after clan 0 stages a tick");
        assert!(matches!(
            error,
            EngineError::BehaviorDistributorTick { clan_index: 1, .. }
        ));
        assert_eq!(
            loaded_mission_behavior_distributors(&engine),
            Some(before_distributors.as_slice())
        );
        assert_eq!(
            loaded_mission_behavior_ore_states(&engine),
            Some(before_ore_states.as_slice())
        );
        assert_eq!(
            loaded_mission_control_device_tables(&engine),
            Some(before_controls.as_slice())
        );
        assert_eq!(
            loaded_mission_script_bundles(&engine)
                .expect("bundles after failed transaction")
                .iter()
                .map(|bundle| bundle.behavior_warm_start)
                .collect::<Vec<_>>(),
            before_warm_starts
        );
        assert_eq!(engine.behavior_rng_state, before_rng);
    }

    fn behavior_test_object(
        slot: u32,
        share: f32,
        native_tail: [u32; 5],
    ) -> BehaviorRegisteredObject {
        BehaviorRegisteredObject {
            original_id: OriginalObjectId(slot),
            handle: ObjectHandle {
                generation: 0,
                slot,
            },
            selector: 0,
            class_flags: 0,
            share,
            native_tail,
        }
    }

    #[test]
    fn behavior_ore_initialization_uses_first_exact_current_value_and_read_only_maximum() {
        let handle = ObjectHandle {
            generation: 7,
            slot: 19,
        };
        let state = initialize_behavior_ore_state(
            OriginalObjectId(19),
            handle,
            0x0100_2000,
            &[
                MissionObjectProperty {
                    name_raw: b"currentore".to_vec(),
                    raw_value: [0x1111_1111, 0xdead_beef, 0, 0],
                },
                MissionObjectProperty {
                    name_raw: b"CurrentOre".to_vec(),
                    raw_value: [0x3f80_0000, 0x7fc1_2345, 0, 0],
                },
                MissionObjectProperty {
                    name_raw: b"CurrentOre".to_vec(),
                    raw_value: [0, 0x4400_0000, 0, 0],
                },
                MissionObjectProperty {
                    name_raw: b"MaximumOre".to_vec(),
                    raw_value: [0, 0x4123_4567, 0, 0],
                },
            ],
        );

        assert_eq!(state.original_id, OriginalObjectId(19));
        assert_eq!(state.handle, handle);
        assert_eq!(state.class_flags, 0x0100_2000);
        assert_eq!(state.current_ore_bits, 0x7fc1_2345);
        assert_eq!(state.maximum_ore_bits, 0x44fa_0000);
    }

    #[test]
    fn behavior_ore_defaults_follow_native_class_dispatch() {
        assert_eq!(native_behavior_ore_defaults(0x8000_0004), (0, 0x43fa_0000));
        assert_eq!(native_behavior_ore_defaults(0x8000_0008), (0, 0x457a_0000));
        assert_eq!(native_behavior_ore_defaults(0x0100_2000), (0, 0x44fa_0000));
        assert_eq!(
            native_behavior_ore_defaults(0x0100_4000),
            (0x44fa_0000, 0x44fa_0000)
        );
        assert_eq!(native_behavior_ore_defaults(0x0100_8000), (0, 0));
    }

    #[test]
    fn behavior_distributor_add_uses_handle_and_preserves_duplicate_tail() {
        let mut distributor = BehaviorDistributorState {
            clan_index: 0,
            super_ai_visible: true,
            registered_objects: Vec::new(),
        };

        add_behavior_registered_object(&mut distributor, behavior_test_object(4, 0.0, [0; 5]));
        add_behavior_registered_object(&mut distributor, behavior_test_object(6, 0.0, [0; 5]));
        assert_eq!(
            distributor
                .registered_objects
                .iter()
                .map(|object| object.share.to_bits())
                .collect::<Vec<_>>(),
            vec![0x3f00_0000, 0x3f00_0000]
        );

        distributor.registered_objects[0].share = 0.2;
        distributor.registered_objects[0].native_tail = [0xa1, 0xa2, 0xa3, 0xa4, 0xa5];
        add_behavior_registered_object(&mut distributor, behavior_test_object(4, 0.0, [0; 5]));
        assert_eq!(
            distributor.registered_objects[0].share.to_bits(),
            0x3f00_0000
        );
        assert_eq!(
            distributor.registered_objects[0].native_tail,
            [0xa1, 0xa2, 0xa3, 0xa4, 0xa5]
        );

        add_behavior_registered_object(&mut distributor, behavior_test_object(8, 0.0, [0; 5]));
        assert_eq!(
            distributor
                .registered_objects
                .iter()
                .map(|object| object.share.to_bits())
                .collect::<Vec<_>>(),
            vec![0x3f00_0000, 0x3e2a_aaa8, 0x3eaa_aaab]
        );
        assert_eq!(
            distributor
                .registered_objects
                .iter()
                .map(|object| object.native_tail)
                .collect::<Vec<_>>(),
            vec![[0xa1, 0xa2, 0xa3, 0xa4, 0xa5], [0; 5], [0; 5]]
        );
    }

    #[test]
    fn behavior_profile_mapper_matches_native_classes_and_unknowns_keep_constructor_defaults() {
        let mapped = [
            (0x8000_0004, "prof_mine.var"),
            (0x8000_0008, "prof_storage.var"),
            (0x8000_0002, "prof_generator.var"),
            (0x8000_0010, "prof_plant.var"),
            (0x8000_0040, "prof_angar.var"),
            (0x8000_0200, "prof_mtp.var"),
            (0x8000_0400, "prof_institute.var"),
            (0x8001_0000, "prof_bunker.var"),
            (0x8002_0000, "prof_bunker.var"),
            (0x8004_0000, "prof_bunker.var"),
            (0x8010_0000, "prof_tower.var"),
            (0x8020_0000, "prof_tower.var"),
            (0x0100_2000, "prof_trn.var"),
            (0x0100_4000, "prof_bld.var"),
            (0x0100_8000, "prof_war.var"),
            (0x0101_0000, "prof_hq.var"),
            (0x0102_0000, "prof_hero.var"),
            (0x2000_0000, "prof_animal.var"),
        ];
        for (class_flags, entry) in mapped {
            assert_eq!(
                behavior_profile::behavior_profile_entry_for_class(class_flags),
                Some(entry)
            );
        }
        assert_eq!(
            behavior_profile::behavior_profile_entry_for_class(0xdead_beef),
            None
        );

        let vfs: Arc<dyn Vfs> = Arc::new(MemoryVfs::default());
        let drafts = [basement_draft(Some(0xdead_beef), 0)];
        let states = prepare_behavior_profile_states(&vfs, &drafts)
            .expect("unknown profile class preserves native constructor defaults");
        assert_eq!(states.len(), 1);
        assert_eq!(
            states[0].map(|state| (
                state.profile_entry,
                state.transfer_ore_off_board_bits,
                state.transfer_power_out_bits,
            )),
            Some((None, 0x40a0_0000, 0x42c8_0000))
        );
    }

    #[test]
    fn behavior_distributor_normalize_matches_native_24_bit_vectors() {
        let mut pinned = BehaviorDistributorState {
            clan_index: 0,
            super_ai_visible: true,
            registered_objects: vec![
                behavior_test_object(0x11, 0.2, [0; 5]),
                behavior_test_object(0x22, 0.3, [1, 0x11, 0x22, 0x33, 0x44]),
                behavior_test_object(0x33, 0.3, [0; 5]),
            ],
        };
        normalize_behavior_distributor(
            &mut pinned,
            Some(ObjectHandle {
                generation: 0,
                slot: 0x11,
            }),
        );
        assert_eq!(
            pinned
                .registered_objects
                .iter()
                .map(|object| object.share.to_bits())
                .collect::<Vec<_>>(),
            vec![0x3e4c_cccd, 0x3e99_999a, 0x3f00_0000]
        );

        let mut zero_sum = BehaviorDistributorState {
            clan_index: 0,
            super_ai_visible: true,
            registered_objects: vec![
                behavior_test_object(0x41, 0.25, [0; 5]),
                behavior_test_object(0x42, 0.0, [0; 5]),
                behavior_test_object(0x43, 0.0, [0; 5]),
            ],
        };
        normalize_behavior_distributor(
            &mut zero_sum,
            Some(ObjectHandle {
                generation: 0,
                slot: 0x41,
            }),
        );
        assert_eq!(
            zero_sum
                .registered_objects
                .iter()
                .map(|object| object.share.to_bits())
                .collect::<Vec<_>>(),
            vec![0x3e80_0000, 0x3ec0_0000, 0x3ec0_0000]
        );

        let mut near_rounding = BehaviorDistributorState {
            clan_index: 0,
            super_ai_visible: true,
            registered_objects: vec![
                behavior_test_object(0x51, 0.5, [0; 5]),
                behavior_test_object(0x52, 1.0, [0; 5]),
                behavior_test_object(0x53, f32::from_bits(0x3380_0000), [0; 5]),
            ],
        };
        normalize_behavior_distributor(
            &mut near_rounding,
            Some(ObjectHandle {
                generation: 0,
                slot: 0x51,
            }),
        );
        assert_eq!(
            near_rounding
                .registered_objects
                .iter()
                .map(|object| object.share.to_bits())
                .collect::<Vec<_>>(),
            vec![0x3f00_0000, 0x3f00_0000, 0x3300_0000]
        );
    }

    #[test]
    fn behavior_allocation_matches_shortage_middle_surplus_and_equality_branches() {
        let shortage = behavior_allocation(1.0, 6.0, 3.0).expect("shortage allocation");
        assert_eq!(shortage.priority.to_bits(), 0x3eaa_aaab);
        assert_eq!(shortage.residual.to_bits(), 0);
        assert_eq!(shortage.consumption.to_bits(), 1.0_f32.to_bits());

        let middle = behavior_allocation(0.25, 0.375, 0.1875).expect("middle allocation");
        assert_eq!(middle.priority.to_bits(), 1.0_f32.to_bits());
        assert_eq!(middle.residual.to_bits(), 0x3eaa_aaab);
        assert_eq!(middle.consumption.to_bits(), 1.0_f32.to_bits());

        let surplus = behavior_allocation(2.0, 0.375, 0.1875).expect("surplus allocation");
        assert_eq!(surplus.priority.to_bits(), 1.0_f32.to_bits());
        assert_eq!(surplus.residual.to_bits(), 1.0_f32.to_bits());
        assert_eq!(surplus.consumption.to_bits(), 0x3e40_0000);

        let exact = behavior_allocation(0.375, 0.375, 0.1875).expect("exact allocation");
        assert_eq!(exact.priority.to_bits(), 1.0_f32.to_bits());
        assert_eq!(exact.residual.to_bits(), 1.0_f32.to_bits());
        assert_eq!(exact.consumption.to_bits(), 1.0_f32.to_bits());
    }

    pub(super) fn behavior_tick_test_object(
        world: &mut World,
        original_id: u32,
        class_flags: u32,
        share: f32,
    ) -> BehaviorRegisteredObject {
        let original_id = OriginalObjectId(original_id);
        let handle = construct_object(
            world,
            ObjectDraft {
                original_id: Some(original_id),
            },
        )
        .expect("construct Behavior tick object");
        register_object(world, handle).expect("register Behavior tick object");
        BehaviorRegisteredObject {
            original_id,
            handle,
            selector: 0,
            class_flags,
            share,
            native_tail: [0; 5],
        }
    }

    pub(super) fn behavior_tick_test_control_table(
        original_id: u32,
        handle: ObjectHandle,
    ) -> MissionControlDeviceTableState {
        let device = synthetic_effective_control_device(
            19,
            19,
            0.75_f32.to_bits(),
            Some(0.5_f32.to_bits()),
            None,
        );
        MissionControlDeviceTableState {
            original_id: Some(OriginalObjectId(original_id)),
            handle,
            status: MissionControlDeviceTableStatus::Available(vec![device]),
            timeline: Default::default(),
            native_control_class: None,
            owner_profile: None,
            projectile_resistance: Ok(None),
            node_provider_status: MissionControlNodeProviderTableStatus::Available(Vec::new()),
            node_provider_maximum_amount_bits: Some(0),
            node_provider_amount_bits: Some(0),
            node_provider_dirty: false,
            node_provider_depletion_marked: false,
            node_provider_distribution_suspended: false,
            current_output_rate_5dc_bits: 0,
            current_output_rate_5e0_bits: 0,
        }
    }

    #[test]
    fn behavior_power_source_also_contributes_ore_demand() {
        let mut world = new_world(WorldConfig);
        let producer = behavior_tick_test_object(&mut world, 1, 0x8000_0002, 0.5);
        let recipient = behavior_tick_test_object(&mut world, 2, 0x8000_0001, 0.5);
        let mut distributor = BehaviorDistributorState {
            clan_index: 0,
            super_ai_visible: true,
            registered_objects: vec![producer.clone(), recipient.clone()],
        };
        let mut ore_states = [producer.clone(), recipient.clone()]
            .into_iter()
            .map(|object| BehaviorOreState {
                original_id: object.original_id,
                handle: object.handle,
                class_flags: object.class_flags,
                current_ore_bits: 1.0_f32.to_bits(),
                maximum_ore_bits: 10.0_f32.to_bits(),
            })
            .collect::<Vec<_>>();
        let profiles = [BehaviorProfileState {
            original_id: OriginalObjectId(1),
            handle: producer.handle,
            class_flags: producer.class_flags,
            profile_entry: None,
            transfer_ore_off_board_bits: 0x40a0_0000,
            transfer_power_out_bits: 4.0_f32.to_bits(),
            go_speed_percent_bits: 1.0_f32.to_bits(),
        }];
        let mut control_tables = vec![
            behavior_tick_test_control_table(1, producer.handle),
            behavior_tick_test_control_table(2, recipient.handle),
        ];

        let totals = advance_behavior_distributor_tick(
            &mut distributor,
            1.0,
            &world,
            &mut ore_states,
            &profiles,
            &mut control_tables,
        )
        .expect("tick supported power source and generic receiver");

        assert_eq!(
            totals[4],
            18.0_f32.to_bits(),
            "both native classes compute the non-source ore demand"
        );
    }

    #[test]
    fn behavior_ore_source_also_contributes_power_demand() {
        let mut world = new_world(WorldConfig);
        let producer = behavior_tick_test_object(&mut world, 3, 0x8000_0004, 1.0);
        let mut distributor = BehaviorDistributorState {
            clan_index: 0,
            super_ai_visible: true,
            registered_objects: vec![producer.clone()],
        };
        let mut ore_states = [producer.clone()]
            .into_iter()
            .map(|object| BehaviorOreState {
                original_id: object.original_id,
                handle: object.handle,
                class_flags: object.class_flags,
                current_ore_bits: 0.25_f32.to_bits(),
                maximum_ore_bits: 10.0_f32.to_bits(),
            })
            .collect::<Vec<_>>();
        let profiles = [BehaviorProfileState {
            original_id: OriginalObjectId(3),
            handle: producer.handle,
            class_flags: producer.class_flags,
            profile_entry: None,
            transfer_ore_off_board_bits: 4.0_f32.to_bits(),
            transfer_power_out_bits: 0.0_f32.to_bits(),
            go_speed_percent_bits: 1.0_f32.to_bits(),
        }];
        let mut ore_device = synthetic_effective_control_device(
            26,
            26,
            1.0_f32.to_bits(),
            Some(1.0_f32.to_bits()),
            None,
        );
        ore_device.key = 0;
        let producer_table = MissionControlDeviceTableState {
            original_id: Some(OriginalObjectId(3)),
            handle: producer.handle,
            timeline: Default::default(),
            status: MissionControlDeviceTableStatus::Available(vec![
                synthetic_effective_control_device(
                    19,
                    19,
                    0.75_f32.to_bits(),
                    Some(0.5_f32.to_bits()),
                    None,
                ),
                ore_device,
            ]),
            native_control_class: None,
            owner_profile: None,
            projectile_resistance: Ok(None),
            node_provider_status: MissionControlNodeProviderTableStatus::Available(vec![
                synthetic_node_provider_row(0, 0, 1.0_f32.to_bits()),
            ]),
            node_provider_maximum_amount_bits: Some(100.0_f32.to_bits()),
            node_provider_amount_bits: Some(100.0_f32.to_bits()),
            node_provider_dirty: false,
            node_provider_depletion_marked: false,
            node_provider_distribution_suspended: false,
            current_output_rate_5dc_bits: 0,
            current_output_rate_5e0_bits: 0,
        };
        let mut control_tables = vec![producer_table];

        let totals = advance_behavior_distributor_tick(
            &mut distributor,
            1.0,
            &world,
            &mut ore_states,
            &profiles,
            &mut control_tables,
        )
        .expect("tick supported ore source");

        assert_eq!(
            totals[3],
            0.375_f32.to_bits(),
            "ore producers still query generic Control power demand"
        );
    }

    #[test]
    fn behavior_first_pass_clamps_tiny_deficits_and_overfull_stores() {
        for (original_id, current, maximum, clamps) in [
            (4, 0.995_f32, 1.0_f32, true),
            (5, 1.25, 1.0, true),
            (6, 0.0, f32::from_bits(0x3c23_d70a), false),
        ] {
            let mut world = new_world(WorldConfig);
            let object = behavior_tick_test_object(&mut world, original_id, 0x8000_0001, 0.5);
            let mut distributor = BehaviorDistributorState {
                clan_index: 0,
                super_ai_visible: true,
                registered_objects: vec![object.clone()],
            };
            let mut ore_states = [BehaviorOreState {
                original_id: object.original_id,
                handle: object.handle,
                class_flags: object.class_flags,
                current_ore_bits: current.to_bits(),
                maximum_ore_bits: maximum.to_bits(),
            }];
            let mut control_tables = [MissionControlDeviceTableState {
                original_id: Some(object.original_id),
                handle: object.handle,
                timeline: Default::default(),
                status: MissionControlDeviceTableStatus::Available(Vec::new()),
                native_control_class: None,
                owner_profile: None,
                projectile_resistance: Ok(None),
                node_provider_status: MissionControlNodeProviderTableStatus::Available(Vec::new()),
                node_provider_maximum_amount_bits: Some(0),
                node_provider_amount_bits: Some(0),
                node_provider_dirty: false,
                node_provider_depletion_marked: false,
                node_provider_distribution_suspended: false,
                current_output_rate_5dc_bits: 0,
                current_output_rate_5e0_bits: 0,
            }];

            advance_behavior_distributor_tick(
                &mut distributor,
                1.0,
                &world,
                &mut ore_states,
                &[],
                &mut control_tables,
            )
            .expect("native low-deficit clamp path");

            let expected = if clamps { maximum } else { current };
            assert_eq!(ore_states[0].current_ore_bits, expected.to_bits());
        }
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn licensed_player_walk_and_blocked_turn_update_the_world_snapshot() {
        let vfs = Arc::new(DirectoryVfs::new(licensed_root("IS")));
        let mut engine = create(EngineServices::new(vfs)).unwrap();
        load_mission_with_init_stubs(
            &mut engine,
            MissionRequest {
                key: "MISSIONS/CAMPAIGN/CAMPAIGN.00/Mission.01/data.tma".into(),
                mode: MissionMode::SingleMission,
            },
            MissionStartupInput {
                queue_time_ms: 0,
                research_creation_gate: false,
            },
        )
        .unwrap();
        let cockpit = starting_cockpit(&engine).unwrap();
        let original = transform_state(&engine.world, cockpit.handle).unwrap();
        let input = PlayerMotion {
            movement: [0.0, 1.0],
            climb: 0.0,
            mouse_x: 100.0,
            mouse_y: -500.0,
            delta_seconds: 0.1,
            ..Default::default()
        };
        let proposed = plan_player_motion(&engine, cockpit, input)
            .unwrap()
            .unwrap();
        assert!(proposed.sweep.is_some());
        let blocked = frame_with_player_motion(&mut engine, 100, cockpit, proposed, true).unwrap();
        let pose = |frame: &FrameResult| {
            frame
                .snapshot
                .transforms
                .iter()
                .find(|(handle, _)| *handle == cockpit.handle)
                .unwrap()
                .1
        };
        let turned = pose(&blocked);
        assert_eq!(turned.position, original.position);
        assert_ne!(turned.orientation[2], original.orientation[2]);
        assert_eq!(turned.orientation[..2], original.orientation[..2]);
        let pitch = f32::from_bits(blocked.player_pitch_bits);
        assert!((pitch.abs().to_degrees() - 27.5).abs() < 1e-4);
        let movement = PlayerMotion {
            mouse_x: 0.0,
            mouse_y: 0.0,
            ..input
        };
        assert!(matches!(
            plan_player_motion(
                &engine,
                cockpit,
                PlayerMotion {
                    delta_seconds: f32::MAX,
                    ..movement
                }
            ),
            Err(EngineError::Movement(_))
        ));
        let proposed = plan_player_motion(&engine, cockpit, movement)
            .unwrap()
            .unwrap();
        let walked =
            pose(&frame_with_player_motion(&mut engine, 200, cockpit, proposed, false).unwrap());
        let [x0, y0, z0] = original.position.map(f32::from_bits);
        let [x1, y1, z1] = walked.position.map(f32::from_bits);
        let profile = &loaded_mission_control_device_tables(&engine)
            .unwrap()
            .iter()
            .find(|table| table.handle == cockpit.handle)
            .unwrap()
            .owner_profile
            .as_ref()
            .unwrap()
            .current_words;
        let runtime_speed = f32::from_bits(profile[7]);
        let acceleration = f32::from_bits(profile[1]);
        assert!((runtime_speed - 14.0).abs() < 0.01);
        let coast_distance = 0.5 * runtime_speed * runtime_speed / acceleration;
        assert!(((x1 - x0).hypot(y1 - y0) - (runtime_speed * 0.1 - coast_distance)).abs() < 1e-4);
        let ground = |xy| {
            loaded_terrain(&engine)
                .unwrap()
                .height_at(xy)
                .unwrap()
                .unwrap()
        };
        assert!(((z1 - ground([x1, y1])) - (z0 - ground([x0, y0]))).abs() < 1e-5);
        let slow_frame = plan_player_motion(
            &engine,
            cockpit,
            PlayerMotion {
                delta_seconds: 0.2,
                ..movement
            },
        )
        .unwrap()
        .unwrap();
        let [x2, y2, _] =
            pose(&frame_with_player_motion(&mut engine, 400, cockpit, slow_frame, false).unwrap())
                .position
                .map(f32::from_bits);
        assert!(((x2 - x1).hypot(y2 - y1) - runtime_speed * 0.2).abs() < 1e-4);
        set_transform(&mut engine.world, cockpit.handle, walked).unwrap();
        let mut split = walked;
        for clock_ms in [500, 600] {
            let proposed = plan_player_motion(&engine, cockpit, movement)
                .unwrap()
                .unwrap();
            split = pose(
                &frame_with_player_motion(&mut engine, clock_ms, cockpit, proposed, false).unwrap(),
            );
        }
        let [split_x, split_y, _] = split.position.map(f32::from_bits);
        assert!((split_x - x2).hypot(split_y - y2) < 1e-4);
        let release = PlayerMotion {
            delta_seconds: 0.2,
            ..PlayerMotion::default()
        };
        let release_step = plan_player_motion(&engine, cockpit, release)
            .unwrap()
            .unwrap();
        let idle =
            frame_with_player_motion(&mut engine, 800, cockpit, release_step, false).unwrap();
        assert_eq!(idle.player_pitch_bits, blocked.player_pitch_bits);
        let [x3, y3, _] = pose(&idle).position.map(f32::from_bits);
        assert!(((x3 - split_x).hypot(y3 - split_y) - coast_distance).abs() < 1e-4);
        assert!(plan_player_motion(&engine, cockpit, release)
            .unwrap()
            .is_none());
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn licensed_field_camp_script_counts_player_mines() {
        let vfs: Arc<dyn Vfs> = Arc::new(DirectoryVfs::new(licensed_root("IS")));
        let mut engine = create(EngineServices::new(vfs)).unwrap();
        load_mission_with_init_stubs(
            &mut engine,
            MissionRequest {
                key: "MISSIONS/CAMPAIGN/CAMPAIGN.00/Mission.03/data.tma".into(),
                mode: MissionMode::SingleMission,
            },
            MissionStartupInput {
                queue_time_ms: 0,
                research_creation_gate: false,
            },
        )
        .unwrap();
        let mission = engine.loaded.as_ref().unwrap();
        let player_bundle = mission
            .script_bundles
            .iter()
            .find(|bundle| bundle.clan_index == 0)
            .unwrap();
        assert!(matches!(
            player_bundle.init_execution,
            MissionScriptInitExecution::Executed { .. }
        ));
        let player_clan = mission
            .script_varset_states
            .iter()
            .find(|clan| clan.clan_index == 0)
            .unwrap();
        let declarations = &player_bundle.varset.declarations.declarations;
        let cell = |name: &str| {
            let index = declarations
                .iter()
                .position(|declaration| declaration.name == name)
                .unwrap();
            player_clan.values[index]
        };
        let initial_count = mission
            .object_drafts
            .iter()
            .filter(|draft| {
                draft.raw_after_resource == 0
                    && draft
                        .unit_dat_header_flags
                        .is_some_and(|class| class & 0x0100_0000 != 0)
            })
            .count() as u32;
        assert_eq!(cell("df5"), VarSetDefault::Dword(initial_count + 4));
        assert_eq!(cell("df6"), VarSetDefault::Dword(initial_count + 1));
        let before = frame(&mut engine, 1).unwrap().mission_event.unwrap();
        assert!(
            before
                .stop
                .as_ref()
                .is_none_or(|stop| stop.instruction_index > 91),
            "{:?}",
            before.stop
        );
        assert!(!before
            .notices
            .iter()
            .any(|notice| matches!(notice, MissionNotice::ObjectiveComplete(2 | 3))));
        let cockpit = starting_cockpit(&engine).unwrap();
        let generator = loaded_mission_object_drafts(&engine)
            .unwrap()
            .iter()
            .find(|draft| draft.unit_dat_header_flags == Some(0x8000_0002))
            .unwrap();
        let id = generator.original_id.unwrap();
        let handle = mission_object_handle(&engine, id).unwrap();
        let mut hero = transform_state(&engine.world, cockpit.handle).unwrap();
        let start = hero;
        for z in [96.0_f32, 75.0] {
            hero.position = [659.4, 1050.6, z].map(f32::to_bits);
            set_transform(&mut engine.world, cockpit.handle, hero).unwrap();
            assert_eq!(
                capture_neutral_building(&mut engine, cockpit).unwrap(),
                None
            );
        }
        hero.position = [659.4_f32, 1050.6, 80.04].map(f32::to_bits);
        set_transform(&mut engine.world, cockpit.handle, hero).unwrap();
        assert_eq!(
            capture_neutral_building(&mut engine, cockpit).unwrap(),
            Some(id)
        );
        assert!(loaded_mission_behavior_distributors(&engine).unwrap()[0]
            .registered_objects
            .iter()
            .any(|entry| entry.handle == handle));
        set_transform(&mut engine.world, cockpit.handle, start).unwrap();
        assert!(deploy_mine(&mut engine, cockpit).is_err());
        let position = engine.loaded.as_ref().unwrap().mine_sites[0].position;
        hero.position = [position[0], position[1] - 40.0, position[2]].map(f32::to_bits);
        set_transform(&mut engine.world, cockpit.handle, hero).unwrap();
        let mine = deploy_mine(&mut engine, cockpit).unwrap();
        assert!(deploy_mine(&mut engine, cockpit).is_err());
        assert_eq!(
            fparkan_world::identity_metadata(&engine.world, mine.handle)
                .unwrap()
                .owner_id,
            Some(fparkan_world::OwnerId(0))
        );
        let after = frame(&mut engine, 2001).unwrap().mission_event.unwrap();
        assert!(after.stop.is_none(), "{:?}", after.stop);
        assert!(
            after.notices.contains(&MissionNotice::ObjectiveComplete(0)),
            "{after:?}"
        );
        let power = loaded_mission_script_bundles(&engine)
            .unwrap()
            .iter()
            .find(|bundle| bundle.clan_index == 0)
            .unwrap()
            .behavior_warm_start
            .unwrap()
            .cleared_words[0];
        assert!(f32::from_bits(power) > 0.0);
        assert!(
            after.notices.contains(&MissionNotice::ObjectiveComplete(2)),
            "{after:?}"
        );
        let ores = &engine.loaded.as_ref().unwrap().behavior_ore_states;
        let ore = &ores[behavior_ore_index_for_handle(ores, mine.handle).unwrap()];
        assert!(f32::from_bits(ore.current_ore_bits) > 0.0);
        assert!(!after.notices.contains(&MissionNotice::ObjectiveComplete(3)));
        for built in 1..=4 {
            let robot =
                construct_object(&mut engine.world, ObjectDraft { original_id: None }).unwrap();
            fparkan_world::set_owner(&mut engine.world, robot, Some(fparkan_world::OwnerId(0)))
                .unwrap();
            register_object(&mut engine.world, robot).unwrap();
            engine
                .loaded
                .as_mut()
                .unwrap()
                .mission_events
                .register_unit(&engine.world, robot, boarding::WARBOT_CLASS);
            let tick = frame(&mut engine, 2001 + 2000 * built)
                .unwrap()
                .mission_event
                .unwrap();
            assert_eq!(
                tick.notices.contains(&MissionNotice::ObjectiveComplete(3)),
                built == 4,
                "{tick:?}"
            );
        }
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn licensed_two_fortresses_transfers_the_enemy_factory_at_its_communicator() {
        use fparkan_world::{identity_metadata, OwnerId};
        let vfs: Arc<dyn Vfs> = Arc::new(DirectoryVfs::new(licensed_root("IS")));
        let mut engine = create(EngineServices::new(vfs)).unwrap();
        load_gameplay_mission(
            &mut engine,
            MissionRequest {
                key: "MISSIONS/Single.01/data.tma".into(),
                mode: MissionMode::SingleMission,
            },
            MissionStartupInput {
                queue_time_ms: 0,
                research_creation_gate: false,
            },
            None,
        )
        .unwrap();
        let hero = starting_cockpit(&engine).unwrap();
        let factory_id = OriginalObjectId(9);
        let factory = mission_object_handle(&engine, factory_id).unwrap();
        assert_eq!(
            identity_metadata(&engine.world, factory).unwrap().owner_id,
            Some(OwnerId(1))
        );
        assert_eq!(capture_building(&mut engine, hero).unwrap(), None);
        let mut pose = transform_state(&engine.world, hero.handle).unwrap();
        pose.position = [1871.4402_f32, 2020.2354, 56.974].map(f32::to_bits);
        set_transform(&mut engine.world, hero.handle, pose).unwrap();
        assert_eq!(capture_neutral_building(&mut engine, hero).unwrap(), None);
        let count = |engine: &Engine| {
            let mission = engine.loaded.as_ref().unwrap();
            mission.mission_events.count_clan_mask(
                &engine.world,
                &mission.behavior_distributors,
                1,
                0x8000_0000,
            )
        };
        let initial_count = count(&engine);
        assert_eq!(
            capture_building_with_notice(&mut engine, hero).unwrap(),
            Some((
                factory_id,
                MissionNotice::BuildingCaptured { neutral: false }
            ))
        );
        assert_eq!(
            identity_metadata(&engine.world, factory).unwrap().owner_id,
            Some(OwnerId(0))
        );
        assert_eq!(count(&engine), initial_count - 1);
        assert_eq!(capture_building(&mut engine, hero).unwrap(), None);
        let choices = factory_schemes(&engine, hero).unwrap();
        assert_eq!(
            choices,
            [
                (0, "UNITS/UNITS/PREBLD/scr_pre1.dat"),
                (1, "UNITS/UNITS/PREBLD/scr_pre2.dat"),
            ],
        );
        let duration = order_factory_scheme(&mut engine, hero, 1, 10).unwrap();
        let produced = frame(&mut engine, 10 + duration)
            .unwrap()
            .produced_unit
            .unwrap();
        let draft = &loaded_mission_object_drafts(&engine).unwrap()[produced.object_index];
        assert!(draft.resource_name_raw.ends_with(b"scr_pre2.dat"));
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn licensed_two_fortresses_orders_remotely_from_the_starting_bunker() {
        let vfs: Arc<dyn Vfs> = Arc::new(DirectoryVfs::new(licensed_root("IS")));
        let mut engine = create(EngineServices::new(vfs)).unwrap();
        load_gameplay_mission(
            &mut engine,
            MissionRequest {
                key: "MISSIONS/Single.01/data.tma".into(),
                mode: MissionMode::SingleMission,
            },
            MissionStartupInput {
                queue_time_ms: 0,
                research_creation_gate: false,
            },
            None,
        )
        .unwrap();
        let hero = starting_cockpit(&engine).unwrap();
        let start = transform_state(&engine.world, hero.handle).unwrap();
        let own = mission_object_handle(&engine, OriginalObjectId(5)).unwrap();
        let enemy = mission_object_handle(&engine, OriginalObjectId(9)).unwrap();
        assert!(factory_schemes(&engine, hero).is_err());
        let choices = clan_factory_schemes(&engine, hero).unwrap();
        assert_eq!(choices.len(), 2);
        assert!(choices.iter().all(|(factory, _, _)| *factory == own));
        assert!(order_clan_factory_scheme(&mut engine, hero, enemy, 0, 1).is_err());
        let duration = order_clan_factory_scheme(&mut engine, hero, own, 1, 1).unwrap();
        let result = frame(&mut engine, duration + 1)
            .unwrap()
            .produced_unit
            .unwrap();
        assert_eq!(result.clan, 0);
        let draft = &loaded_mission_object_drafts(&engine).unwrap()[result.object_index];
        assert!(draft.resource_name_raw.ends_with(b"scr_pre2.dat"));
        assert_eq!(transform_state(&engine.world, hero.handle).unwrap(), start);
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn licensed_teleport_checks_free_capturer_and_counts_captured_mobile_hq() {
        let vfs: Arc<dyn Vfs> = Arc::new(DirectoryVfs::new(licensed_root("IS")));
        let mut engine = create(EngineServices::new(vfs)).unwrap();
        load_gameplay_mission(
            &mut engine,
            MissionRequest {
                key: "MISSIONS/CAMPAIGN/CAMPAIGN.00/Mission.04/data.tma".into(),
                mode: MissionMode::SingleMission,
            },
            MissionStartupInput {
                queue_time_ms: 0,
                research_creation_gate: false,
            },
            None,
        )
        .unwrap();
        let first = frame(&mut engine, 1).unwrap().mission_event.unwrap();
        assert!(first.stop.is_none(), "{first:?}");
        let script = loaded_mission_script_varset(&engine).unwrap();
        let cell = |name| {
            script
                .declarations
                .declarations
                .iter()
                .position(|entry| entry.name == name)
                .unwrap()
        };
        let temp = cell("dTemp");
        let live = &loaded_mission_script_varset_states(&engine).unwrap()[0].values;
        assert_eq!(live[temp], fparkan_script::VarSetDefault::Dword(3));
        let cockpit = starting_cockpit(&engine).unwrap();
        assert_eq!(capture_neutral_warbot(&mut engine, cockpit).unwrap(), None);
        let hq = mission_object_handle(&engine, OriginalObjectId(0)).unwrap();
        let mut pose = transform_state(&engine.world, cockpit.handle).unwrap();
        pose.position = transform_state(&engine.world, hq).unwrap().position;
        set_transform(&mut engine.world, cockpit.handle, pose).unwrap();
        let entry = enter_vehicle(&mut engine, cockpit, None).unwrap();
        assert_eq!(entry.captured, Some(OriginalObjectId(0)));
        assert_eq!(entry.cockpit, None);
        assert_eq!(entry.capture_notice(), Some(MissionNotice::VehicleCaptured));
        assert_eq!(
            mission_object_handle(&engine, OriginalObjectId(0)),
            Some(hq)
        );
        let after = frame(&mut engine, 2_001).unwrap().mission_event.unwrap();
        assert!(after.stop.is_none(), "{after:?}");
        assert!(
            after.notices.contains(&MissionNotice::ObjectiveComplete(0)),
            "{after:?}"
        );
        for (time, slot, objective, plate) in [
            (4_001, 4, 1, [750.0_f32, 950.7, 40.11]),
            (6_001, 5, 2, [950.7, 869.4, 63.98]),
            (8_001, 3, 4, [1179.28, 1242.12, 101.60]),
        ] {
            if slot == 3 {
                pose.position = [plate[0], plate[1], 110.28].map(f32::to_bits);
                set_transform(&mut engine.world, cockpit.handle, pose).unwrap();
                assert_eq!(
                    capture_neutral_building(&mut engine, cockpit).unwrap(),
                    None
                );
            }
            pose.position = plate.map(f32::to_bits);
            set_transform(&mut engine.world, cockpit.handle, pose).unwrap();
            assert_eq!(
                capture_neutral_building(&mut engine, cockpit).unwrap(),
                Some(OriginalObjectId(slot)),
            );
            let event = frame(&mut engine, time).unwrap().mission_event.unwrap();
            assert!(event.stop.is_none(), "{event:?}");
            assert!(
                event
                    .notices
                    .contains(&MissionNotice::ObjectiveComplete(objective)),
                "{event:?}"
            );
        }
        let active = Some(MissionScriptOutcome::Active);
        assert_eq!(loaded_mission_script_outcome(&engine), active);
        pose.position = [1175.335_f32, 1242.098, 112.0].map(f32::to_bits);
        set_transform(&mut engine.world, cockpit.handle, pose).unwrap();
        assert!(frame(&mut engine, 8_002).unwrap().mission_event.is_none());
        assert_eq!(loaded_mission_script_outcome(&engine), active);
        // Walking toward the portal on the stock lower tunnel's floor.
        pose.position = [1173.7439_f32, 1243.9574, 74.78949].map(f32::to_bits);
        set_transform(&mut engine.world, cockpit.handle, pose).unwrap();
        let event = frame(&mut engine, 8_003).unwrap().mission_event.unwrap();
        assert!(event.stop.is_none(), "{event:?}");
        assert_eq!(event.notices, [MissionNotice::Completed]);
        assert_eq!(
            loaded_mission_script_outcome(&engine),
            Some(MissionScriptOutcome::Completed)
        );
        assert!(frame(&mut engine, 8_004).unwrap().mission_event.is_none());
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn licensed_constructor_captures_factory_and_hangar_at_communicators() {
        use fparkan_world::{identity_metadata, OwnerId};

        let vfs: Arc<dyn Vfs> = Arc::new(DirectoryVfs::new(licensed_root("IS")));
        let mut engine = create(EngineServices::new(vfs)).unwrap();
        load_gameplay_mission(
            &mut engine,
            MissionRequest {
                key: "MISSIONS/CAMPAIGN/CAMPAIGN.00/Mission.02/data.tma".into(),
                mode: MissionMode::SingleMission,
            },
            MissionStartupInput {
                queue_time_ms: 0,
                research_creation_gate: false,
            },
            Some("UNITS/UNITS/PREBLD/tut2_f1.dat"),
        )
        .unwrap();
        let initial = frame(&mut engine, 1).unwrap().mission_event.unwrap();
        assert!(initial.stop.is_none(), "{:?}", initial.stop);
        assert!(!initial
            .notices
            .iter()
            .any(|notice| matches!(notice, MissionNotice::ObjectiveComplete(0 | 2))));
        let cockpit = starting_cockpit(&engine).unwrap();
        let prepared = prepared_warbot_weapons(&engine).collect::<Vec<_>>();
        assert!(order_factory_robot(&mut engine, cockpit, 1).is_err());
        assert_eq!(
            capture_neutral_building(&mut engine, cockpit).unwrap(),
            None
        );
        let mut player_pose = transform_state(&engine.world, cockpit.handle).unwrap();
        for (time, logic_id, objective_index, plate) in [
            (2001, 0x8000_0001, 0, [391.3_f32, 740.1, 140.74]),
            (4001, 0x8000_0003, 2, [1268.1, 790.6, 153.55]),
        ] {
            let slot = engine
                .loaded
                .as_ref()
                .unwrap()
                .mission
                .objects
                .iter()
                .position(|object| object.identity_or_clan_raw == logic_id)
                .unwrap();
            let handle = mission_object_handle(&engine, OriginalObjectId(slot as u32)).unwrap();
            assert_eq!(
                identity_metadata(&engine.world, handle).unwrap().owner_id,
                Some(OwnerId(2))
            );
            for z in [plate[2] + 5.0, plate[2] - 6.0] {
                player_pose.position = [plate[0], plate[1], z].map(f32::to_bits);
                set_transform(&mut engine.world, cockpit.handle, player_pose).unwrap();
                assert_eq!(
                    capture_neutral_building(&mut engine, cockpit).unwrap(),
                    None
                );
            }
            player_pose.position = plate.map(f32::to_bits);
            set_transform(&mut engine.world, cockpit.handle, player_pose).unwrap();
            assert_eq!(
                capture_neutral_building(&mut engine, cockpit).unwrap(),
                Some(OriginalObjectId(slot as u32))
            );
            assert_eq!(
                capture_neutral_building(&mut engine, cockpit).unwrap(),
                None
            );
            assert_eq!(
                identity_metadata(&engine.world, handle).unwrap().owner_id,
                Some(OwnerId(0))
            );
            let distributors = loaded_mission_behavior_distributors(&engine).unwrap();
            assert_eq!(
                distributors[0]
                    .registered_objects
                    .iter()
                    .filter(|row| row.handle == handle)
                    .count(),
                1
            );
            assert!(distributors[2]
                .registered_objects
                .iter()
                .all(|row| row.handle != handle));
            let event = frame(&mut engine, time).unwrap().mission_event.unwrap();
            assert!(event.stop.is_none(), "{:?}", event.stop);
            assert!(
                event
                    .notices
                    .contains(&MissionNotice::ObjectiveComplete(objective_index)),
                "{:?}",
                event.notices
            );
        }
        assert_eq!(
            loaded_mission_script_outcome(&engine),
            Some(MissionScriptOutcome::Active)
        );
        player_pose.position = [391.3_f32, 740.1, 140.74].map(f32::to_bits);
        set_transform(&mut engine.world, cockpit.handle, player_pose).unwrap();
        assert_eq!(
            order_factory_robot(&mut engine, cockpit, 4001).unwrap(),
            60_000
        );
        assert!(order_factory_robot(&mut engine, cockpit, 4002).is_err());
        let early = frame(&mut engine, 64_000).unwrap();
        assert!(early.produced_unit.is_none());
        let wait_for_release = |engine: &mut Engine, now: &mut u32| {
            let deadline = *now + 20_000;
            while *now < deadline {
                *now += 17;
                let result = frame(engine, *now).unwrap();
                if result.produced_unit.is_some() {
                    return result;
                }
            }
            panic!("factory did not release its order by {deadline} ms");
        };
        let mut now = 64_000;
        let complete = wait_for_release(&mut engine, &mut now);
        let robot = complete.produced_unit.expect("finished robot");
        assert!(complete.snapshot.objects.contains(&robot.handle));
        assert_eq!(
            identity_metadata(&engine.world, robot.handle)
                .unwrap()
                .owner_id,
            Some(OwnerId(0))
        );
        now += 2_000;
        let next = frame(&mut engine, now).unwrap();
        assert!(next.produced_unit.is_none());
        let event = next.mission_event.unwrap();
        assert!(event.stop.is_none(), "{:?}", event.stop);
        assert!(event.notices.contains(&MissionNotice::ObjectiveComplete(1)));
        assert_eq!(
            loaded_mission_script_outcome(&engine),
            Some(MissionScriptOutcome::Completed)
        );
        let factory = mission_object_handle(&engine, OriginalObjectId(0)).unwrap();
        let departure_deadline = now + 20_000;
        while engine
            .loaded
            .as_ref()
            .and_then(|mission| mission.unit_patrol.as_ref())
            .is_some_and(|patrol| patrol.has_factory_departure(factory))
        {
            assert!(now < departure_deadline, "robot did not leave the factory");
            now += 17;
            frame(&mut engine, now).unwrap();
        }
        assert_eq!(
            board_friendly_warbot(&mut engine, Some(robot.handle)).unwrap(),
            None
        );
        let robot_pose = transform_state(&engine.world, robot.handle).unwrap();
        player_pose.position = robot_pose.position;
        set_transform(&mut engine.world, cockpit.handle, player_pose).unwrap();
        let vehicle = board_friendly_warbot(&mut engine, Some(robot.handle))
            .unwrap()
            .expect("vehicle cockpit");
        assert_eq!(vehicle.handle, robot.handle);
        let (_, mut weapons) = prepared
            .into_iter()
            .find(|(index, _)| *index == vehicle.object_index)
            .expect("prepared weapons for built warbot");
        assert_eq!(weapons.weapons().len(), 2);
        weapons.select(2);
        assert_eq!(weapons.fire(true, 66_001).count(), 0);
        let shots = weapons
            .fire(true, 67_001)
            .map(|(slot, weapon, _)| {
                load_player_projectile(&engine, &weapon.projectile_archive, &weapon.projectile)
                    .unwrap();
                (slot, weapon.projectile.clone())
            })
            .collect::<Vec<_>>();
        assert_eq!(shots, [(1, "bf_b_01".into())]);
        assert_eq!(
            board_friendly_warbot(&mut engine, Some(robot.handle)).unwrap(),
            None
        );
        let motion = plan_player_motion(
            &engine,
            vehicle,
            PlayerMotion {
                movement: [0.0, 1.0],
                delta_seconds: 0.1,
                ..PlayerMotion::default()
            },
        )
        .unwrap()
        .unwrap();
        now += 100;
        frame_with_player_motion(&mut engine, now, vehicle, motion, false).unwrap();
        let driven = transform_state(&engine.world, vehicle.handle).unwrap();
        assert_ne!(driven.position, robot_pose.position);
        assert_eq!(
            transform_state(&engine.world, cockpit.handle)
                .unwrap()
                .position,
            driven.position
        );
        assert_eq!(disembark_warbot(&mut engine).unwrap(), Some(cockpit));
        assert_eq!(player_vehicle(&engine), None);
        assert_ne!(
            transform_state(&engine.world, cockpit.handle)
                .unwrap()
                .position,
            driven.position
        );
        player_pose.position = [391.3_f32, 740.1, 140.74].map(f32::to_bits);
        set_transform(&mut engine.world, cockpit.handle, player_pose).unwrap();
        let mut live = vec![robot];
        for _ in 1..production::RESERVE_SLOTS {
            let duration = order_factory_robot(&mut engine, cockpit, now).unwrap();
            now += duration - 1;
            frame(&mut engine, now).unwrap();
            let result = wait_for_release(&mut engine, &mut now);
            let new = result.produced_unit.expect("another finished robot");
            assert!(live.iter().all(|unit| unit.object_index != new.object_index
                && result.snapshot.objects.contains(&unit.handle)));
            live.push(new);
        }
        assert!(order_factory_robot(&mut engine, cockpit, now).is_err());
        fparkan_world::request_delete(&mut engine.world, robot.handle).unwrap();
        let duration = order_factory_robot(&mut engine, cockpit, now).unwrap();
        now += duration - 1;
        frame(&mut engine, now).unwrap();
        let replaced = wait_for_release(&mut engine, &mut now);
        let replacement = replaced.produced_unit.expect("reused slot");
        assert_eq!(replacement.object_index, robot.object_index);
        assert_ne!(replacement.handle, robot.handle);
        assert!(live[1..]
            .iter()
            .all(|unit| replaced.snapshot.objects.contains(&unit.handle)));
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn licensed_firing_range_reports_target_loss_and_completes_all_objectives() {
        let vfs: Arc<dyn Vfs> = Arc::new(DirectoryVfs::new(licensed_root("IS")));
        let mut engine = create(EngineServices::new(vfs)).unwrap();
        load_mission_with_init_stubs(
            &mut engine,
            MissionRequest {
                key: "MISSIONS/CAMPAIGN/CAMPAIGN.00/Mission.01/data.tma".into(),
                mode: MissionMode::SingleMission,
            },
            MissionStartupInput {
                queue_time_ms: 0,
                research_creation_gate: false,
            },
        )
        .unwrap();
        let cockpit = starting_cockpit(&engine).unwrap();
        let weapons = starting_player_weapons(&engine, cockpit);
        let projectiles = weapons
            .weapons()
            .iter()
            .map(|weapon| weapon.projectile.as_str())
            .collect::<Vec<_>>();
        assert_eq!(projectiles, ["bb_h_01", "bp_h_01", "bl_h_01", "bm_h_01"]);
        assert_eq!(
            weapons
                .weapons()
                .iter()
                .map(player_weapon::PlayerWeapon::rounds_remaining)
                .collect::<Vec<_>>(),
            [Some(500), Some(150), None, Some(4)]
        );
        let mut missile_points = Vec::new();
        for (slot, first_shots) in [
            [136, 408, 680, 952],
            [255, 1020, 1785, 2550],
            [136, 595, 1054, 1513],
            [510, 2465, 4420, 6375],
        ]
        .into_iter()
        .enumerate()
        {
            let mut weapons = starting_player_weapons(&engine, cockpit);
            weapons.select(slot + 1);
            // Measure the firing cycle after the selected weapon has moved into position.
            assert!(weapons.fire(false, 0).next().is_none());
            let ready_ms = 1_000;
            assert!(weapons.fire(false, ready_ms).next().is_none());
            let mut shots = Vec::new();
            for ms in (0..=9000).step_by(17) {
                for (fired_slot, _, muzzle) in weapons.fire(true, ready_ms + ms) {
                    assert_eq!(fired_slot, slot);
                    shots.push(ms);
                    if slot == 3 {
                        missile_points.push(muzzle.position);
                    }
                }
            }
            assert_eq!(&shots[..4], &first_shots, "slot {slot}");
            if slot == 3 {
                assert_eq!(shots, first_shots);
                assert_eq!(weapons.weapons()[slot].rounds_remaining(), Some(0));
            }
        }
        assert_ne!(missile_points[0], missile_points[1]);
        assert_eq!(missile_points[0], missile_points[2]);
        assert_eq!(missile_points[1], missile_points[3]);
        for (weapon, (speed, lifetime_ms)) in weapons.weapons().iter().zip([
            (350.0, 1000),
            (150.0, 5000),
            (10000.0, 3000),
            (70.0, 5000),
        ]) {
            let projectile =
                load_player_projectile(&engine, &weapon.projectile_archive, &weapon.projectile)
                    .unwrap();
            assert_eq!(
                (projectile.speed, projectile.lifetime_ms),
                (speed, lifetime_ms)
            );
            assert!(projectile.assets.visuals_for_object(0).len() == 1);
        }
        let effects = weapons
            .weapons()
            .iter()
            .map(|weapon| weapon.effect.as_ref().map(|(_, name)| name.as_str()))
            .collect::<Vec<_>>();
        assert_eq!(
            effects,
            [
                Some("hero_cannon"),
                Some("hero_prifle"),
                Some("hero_redlaser"),
                None
            ]
        );
        let laser = load_player_projectile(
            &engine,
            &weapons.weapons()[2].projectile_archive,
            &weapons.weapons()[2].projectile,
        )
        .unwrap();
        let damage = laser.volume.unwrap();
        assert_eq!(damage, 249.0);
        let first = frame(&mut engine, 5).unwrap().mission_event.unwrap();
        assert_eq!(
            first.notices,
            [
                MissionNotice::Information(11),
                MissionNotice::Information(14)
            ]
        );
        assert!(first.stop.is_none());
        assert!(frame(&mut engine, 2_004).unwrap().mission_event.is_none());
        let first_target = mission_object_handle(&engine, OriginalObjectId(1)).unwrap();
        let target = &engine.loaded.as_ref().unwrap().object_drafts[1];
        let [x, y, z] = target.position;
        let segment = [[x - 10.0, y, z], [x + 10.0, y, z]];
        assert_eq!(
            projectile_unit_hit(&engine, cockpit.handle, segment)
                .unwrap()
                .handle,
            first_target,
        );
        assert_eq!(
            apply_projectile_hit(&mut engine, first_target, damage).unwrap(),
            Some((251.0, false)),
        );
        assert_eq!(
            apply_projectile_hit(&mut engine, first_target, damage).unwrap(),
            Some((2.0, false)),
        );
        assert_eq!(
            apply_projectile_hit(&mut engine, first_target, damage).unwrap(),
            Some((0.0, true)),
        );
        assert!(projectile_unit_hit(&engine, cockpit.handle, segment).is_none());
        let next = frame(&mut engine, 2_005).unwrap().mission_event.unwrap();
        assert!(next.stop.is_none());
        assert_eq!(next.notices, [MissionNotice::Information(17)]);
        let later = frame(&mut engine, 4_005).unwrap().mission_event.unwrap();
        assert!(later.notices.is_empty());
        assert_eq!(
            loaded_mission_script_outcome(&engine),
            Some(MissionScriptOutcome::Active)
        );

        assert_eq!(capture_neutral_warbot(&mut engine, cockpit).unwrap(), None);
        for (time, clan, expected) in [
            (
                6_005,
                1,
                vec![
                    MissionNotice::ObjectiveComplete(0),
                    MissionNotice::Information(12),
                ],
            ),
            (
                8_005,
                3,
                vec![
                    MissionNotice::ObjectiveComplete(1),
                    MissionNotice::Information(13),
                    MissionNotice::Information(19),
                ],
            ),
            (
                10_005,
                2,
                vec![
                    MissionNotice::ObjectiveComplete(2),
                    MissionNotice::Completed,
                ],
            ),
        ] {
            if clan == 3 {
                let mut pose = transform_state(&engine.world, cockpit.handle).unwrap();
                for id in [OriginalObjectId(11), OriginalObjectId(28)] {
                    let handle = mission_object_handle(&engine, id).unwrap();
                    pose.position = transform_state(&engine.world, handle).unwrap().position;
                    set_transform(&mut engine.world, cockpit.handle, pose).unwrap();
                    assert_eq!(
                        capture_neutral_warbot(&mut engine, cockpit).unwrap(),
                        Some(id)
                    );
                    assert_eq!(capture_neutral_warbot(&mut engine, cockpit).unwrap(), None);
                    assert_eq!(mission_object_handle(&engine, id), Some(handle));
                }
            } else {
                let handles = engine
                    .loaded
                    .as_ref()
                    .unwrap()
                    .object_drafts
                    .iter()
                    .filter(|draft| {
                        draft.raw_after_resource == clan
                            && draft
                                .unit_dat_header_flags
                                .is_some_and(|class| class & 0x0100_0000 != 0)
                    })
                    .filter_map(|draft| {
                        Some((
                            mission_object_handle(&engine, draft.original_id?)?,
                            draft.position,
                        ))
                    })
                    .collect::<Vec<_>>();
                assert!(!handles.is_empty());
                for (handle, [x, y, z]) in handles {
                    let segment = [[x - 10.0, y, z], [x + 10.0, y, z]];
                    for _ in 0..6 {
                        let contact =
                            projectile_unit_hit(&engine, cockpit.handle, segment).unwrap();
                        assert_eq!(contact.handle, handle);
                        let (_, removed) =
                            apply_projectile_hit(&mut engine, contact.handle, damage)
                                .unwrap()
                                .unwrap();
                        if removed {
                            break;
                        }
                    }
                    assert!(transform_state(&engine.world, handle).is_err());
                }
            }
            let tick = frame(&mut engine, time).unwrap().mission_event.unwrap();
            assert!(tick.stop.is_none(), "{:?}", tick.stop);
            assert_eq!(tick.notices, expected);
        }
        assert_eq!(
            loaded_mission_script_outcome(&engine),
            Some(MissionScriptOutcome::Completed)
        );
        assert!(frame(&mut engine, 12_005)
            .unwrap()
            .mission_event
            .unwrap()
            .notices
            .is_empty());
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn licensed_campaign_full_load_applies_literals_then_single_handler43_rolls_back() {
        let root = licensed_root("IS");
        let vfs: Arc<dyn Vfs> = Arc::new(DirectoryVfs::new(root));
        let mut engine = create(EngineServices::new(vfs.clone())).expect("engine");
        let campaign_request = || MissionRequest {
            key: "MISSIONS/CAMPAIGN/CAMPAIGN.00/Mission.01/data.tma".to_string(),
            mode: MissionMode::SingleMission,
        };
        let loaded = load_mission_static_preview_roots(
            &mut engine,
            campaign_request(),
            NonZeroUsize::new(1).expect("non-zero root count"),
        )
        .expect("load licensed campaign preview");

        let bundles = loaded_mission_script_bundles(&engine).expect("script bundles");
        assert!(loaded_mission_behavior_distributors(&engine)
            .expect("preview Behavior distributors")
            .is_empty());
        assert!(loaded_mission_behavior_ore_states(&engine)
            .expect("preview Behavior ore state")
            .is_empty());
        assert!(loaded_mission_behavior_profiles(&engine)
            .expect("preview Behavior profiles")
            .is_empty());
        assert!(bundles
            .iter()
            .all(|bundle| bundle.behavior_warm_start.is_none()));
        assert_eq!(engine.behavior_rng_state, INITIAL_BEHAVIOR_RNG_STATE);
        let bundle = bundles
            .iter()
            .find(|bundle| bundle.clan_index == 0)
            .expect("first campaign script bundle");
        assert_eq!(
            bundle.base_path.replace('\\', "/"),
            "MISSIONS/SCRIPTS/tut1_pl2"
        );
        assert_eq!(bundle.formula_table.as_ref().unwrap().rows.len(), 26);
        assert_eq!(
            bundle
                .formula_table
                .as_ref()
                .unwrap()
                .evaluate_numeric_literal(0),
            Ok(0.0)
        );
        assert_eq!(
            bundle.init_execution,
            MissionScriptInitExecution::Executed { event_index: 0 }
        );
        let states = loaded_mission_script_init_states(&engine).expect("Init writes");
        let init = states
            .iter()
            .find(|state| state.clan_index == 0)
            .expect("first clan Init writes");
        assert_eq!(
            init.writes
                .iter()
                .map(|write| write.index)
                .collect::<Vec<_>>(),
            [224, 225, 226, 188, 189, 190, 191]
        );
        assert!(init.writes[3..]
            .iter()
            .all(|write| write.value == VarSetDefault::Dword(0)));
        let varset = loaded_mission_script_varset_states(&engine)
            .expect("per-clan varsets")
            .iter()
            .find(|state| state.clan_index == 0)
            .expect("first clan varset");
        assert_eq!(
            &varset.values[188..192],
            &[
                VarSetDefault::Dword(0),
                VarSetDefault::Dword(0),
                VarSetDefault::Dword(0),
                VarSetDefault::Dword(0),
            ]
        );
        assert_eq!(
            &varset.values[224..227],
            &[
                VarSetDefault::Dword(549),
                VarSetDefault::Dword(630),
                VarSetDefault::Dword(0),
            ]
        );
        assert!(loaded.script_bundle_count >= 1);

        let full = load_mission(
            &mut engine,
            campaign_request(),
            MissionStartupInput {
                queue_time_ms: 100_000,
                research_creation_gate: false,
            },
        )
        .expect("full load licensed campaign mission");
        assert_eq!(full.script_bundle_count, 4);
        assert_eq!(full.script_init_state_count, 4);
        assert_eq!(full.script_varset_state_count, 4);
        let full_bundles = loaded_mission_script_bundles(&engine).expect("full script bundles");
        assert_eq!(full_bundles.len(), 4);
        assert!(full_bundles.iter().all(|bundle| matches!(
            &bundle.init_execution,
            MissionScriptInitExecution::Executed { event_index: 0 }
        )));
        assert!(full_bundles
            .iter()
            .all(|bundle| bundle.behavior_warm_start.is_some()));
        let full_states = loaded_mission_script_init_states(&engine).expect("full Init writes");
        let first_full_init = full_states
            .iter()
            .find(|state| state.clan_index == 0)
            .expect("campaign clan 0 Init");
        assert_eq!(
            first_full_init
                .writes
                .iter()
                .map(|write| write.index)
                .collect::<Vec<_>>(),
            [224, 225, 226, 188, 189, 190, 191]
        );
        assert!(first_full_init.writes[3..]
            .iter()
            .all(|write| write.value == VarSetDefault::Dword(0)));
        let before = step_headless(&mut engine, InputSnapshot::default(), 0)
            .expect("step loaded campaign")
            .snapshot
            .objects;
        // The preceding step can write live script cells. Snapshot the state
        // immediately before the failing load, which is the rollback boundary.
        let campaign_summary = loaded_mission(&engine).expect("full campaign").clone();
        let campaign_bundles = loaded_mission_script_bundles(&engine)
            .expect("full script bundles")
            .to_vec();
        let campaign_init_states = loaded_mission_script_init_states(&engine)
            .expect("full Init writes")
            .to_vec();
        let campaign_varsets = loaded_mission_script_varset_states(&engine)
            .expect("full per-clan varsets")
            .to_vec();
        let campaign_rng = engine.behavior_rng_state;

        let single_error = load_mission(
            &mut engine,
            MissionRequest {
                key: "MISSIONS/Single.01/data.tma".to_string(),
                mode: MissionMode::SingleMission,
            },
            MissionStartupInput {
                queue_time_ms: 100_500,
                research_creation_gate: false,
            },
        )
        .expect_err("Single.01 reaches the later Handler(43) boundary");
        assert!(matches!(
            single_error,
            EngineError::ScriptInitUnsupported {
                clan_index: 1,
                path,
                event_index: 0,
                instruction_index: 10,
                source: ScriptInitResolveError::UnsupportedSelector {
                    found: fparkan_script::ScriptDispatchSelector::Handler(43),
                },
            } if path.ends_with("scream.scr")
        ));
        assert_eq!(loaded_mission(&engine), Some(&campaign_summary));
        assert_eq!(
            loaded_mission_script_bundles(&engine),
            Some(campaign_bundles.as_slice())
        );
        assert_eq!(
            loaded_mission_script_init_states(&engine),
            Some(campaign_init_states.as_slice())
        );
        assert_eq!(
            loaded_mission_script_varset_states(&engine),
            Some(campaign_varsets.as_slice())
        );
        assert_eq!(engine.behavior_rng_state, campaign_rng);
        let after = step_headless(&mut engine, InputSnapshot::default(), 0)
            .expect("step retained campaign")
            .snapshot
            .objects;
        assert_eq!(before, after);
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn licensed_single_script_bundle_load_initializes_ai_slots_before_later_init_work() {
        let root = licensed_root("IS");
        let vfs: Arc<dyn Vfs> = Arc::new(DirectoryVfs::new(root));
        let path = normalize_engine_path("mission", "MISSIONS/Single.01/data.tma")
            .expect("Single.01 path");
        let mission = decode_mission_payload(
            read_vfs(&vfs, &path).expect("Single.01 TMA"),
            TmaProfile::Strict,
        )
        .expect("decode Single.01 TMA");
        assert_eq!(script_slots_test_tags(&mission), [9, 9]);

        let full = load_mission_scripts(&vfs, &mission, MissionAssetScope::Full, &mut None)
            .expect("Full script bundle load");
        assert_eq!(
            full.ai_startup_states
                .iter()
                .map(|state| state.record_slots.len())
                .collect::<Vec<_>>(),
            [9, 9]
        );
        assert_eq!(
            full.ai_startup_states
                .iter()
                .map(|state| state.clan_index)
                .collect::<Vec<_>>(),
            [0, 1]
        );
        assert!(full
            .ai_startup_states
            .iter()
            .all(|state| { state.record_slots == [u32::MAX; 9] }));
        assert!(full
            .bundles
            .iter()
            .all(|bundle| bundle.init_execution == MissionScriptInitExecution::Missing));

        let preview = load_mission_scripts(
            &vfs,
            &mission,
            MissionAssetScope::FirstMeshPreview,
            &mut None,
        )
        .expect("preview script bundle load");
        assert!(preview.ai_startup_states.is_empty());
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn licensed_single_preview_loads_each_formula_table_and_stops_at_handler43() {
        let root = licensed_root("IS");
        let vfs: Arc<dyn Vfs> = Arc::new(DirectoryVfs::new(root));
        let mut engine = create(EngineServices::new(vfs)).expect("engine");
        load_mission_static_preview_roots(
            &mut engine,
            MissionRequest {
                key: "MISSIONS/Single.01/data.tma".to_string(),
                mode: MissionMode::SingleMission,
            },
            NonZeroUsize::new(1).expect("non-zero root count"),
        )
        .expect("load licensed Single.01 preview");

        assert!(loaded_mission_behavior_control_groupings(&engine)
            .expect("preview grouping projection")
            .is_empty());

        let bundles = loaded_mission_script_bundles(&engine).expect("script bundles");
        assert_eq!(bundles.len(), 2);
        let first = bundles
            .iter()
            .find(|bundle| bundle.clan_index == 0)
            .expect("scr_pl_1 bundle");
        assert_eq!(
            first.base_path.replace('\\', "/"),
            "MISSIONS/SCRIPTS/scr_pl_1"
        );
        assert_eq!(first.formula_table.as_ref().unwrap().rows.len(), 5);
        assert_eq!(
            first.init_execution,
            MissionScriptInitExecution::Executed { event_index: 0 }
        );
        let second = bundles
            .iter()
            .find(|bundle| bundle.clan_index == 1)
            .expect("scream bundle");
        assert_eq!(
            second.base_path.replace('\\', "/"),
            "MISSIONS/SCRIPTS/scream"
        );
        let formulas = second.formula_table.as_ref().expect("scream FML");
        assert_eq!(formulas.rows.len(), 149);
        for (index, expected_bits) in [
            0x3ecc_cccd,
            0x3f4c_cccd,
            0x3f00_0000,
            0x3f80_0000,
            0x4120_0000,
            0x3e4c_cccd,
            0x42c8_0000,
            0x43c8_0000,
            0x4000_0000,
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(
                formulas
                    .evaluate_numeric_literal(index as u32)
                    .expect("referenced native literal")
                    .to_bits(),
                expected_bits
            );
        }
        assert_eq!(
            second.init_execution,
            MissionScriptInitExecution::Unsupported {
                event_index: 0,
                instruction_index: 10,
                error: ScriptInitResolveError::UnsupportedSelector {
                    found: fparkan_script::ScriptDispatchSelector::Handler(43),
                },
            }
        );

        let states = loaded_mission_script_init_states(&engine).expect("preview Init writes");
        assert!(states.iter().any(|state| state.clan_index == 0));
        assert!(states.iter().all(|state| state.clan_index != 1));
        let first_varset = loaded_mission_script_varset_states(&engine)
            .expect("per-clan varsets")
            .iter()
            .find(|state| state.clan_index == 0)
            .expect("scr_pl_1 varset");
        assert_eq!(
            &first_varset.values[186..188],
            &[VarSetDefault::Dword(0), VarSetDefault::Dword(0)]
        );
        let declarations = loaded_mission_script_varset(&engine)
            .expect("shared script varset")
            .declarations
            .declarations
            .iter()
            .map(|declaration| declaration.default_value)
            .collect::<Vec<_>>();
        let second_varset = loaded_mission_script_varset_states(&engine)
            .expect("per-clan varsets")
            .iter()
            .find(|state| state.clan_index == 1)
            .expect("scream varset");
        assert_eq!(second_varset.values, declarations);
        assert!(bundles
            .iter()
            .all(|bundle| bundle.behavior_warm_start.is_none()));
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn malformed_known_behavior_profile_keeps_previous_mission_and_world() {
        let root = licensed_root("IS");
        let mut overlay = MemoryVfs::default();
        overlay.insert(
            normalize_engine_path("broken Behavior archive", "behpsp.res")
                .expect("profile archive path"),
            Arc::from(&b"bad!"[..]),
        );
        let vfs: Arc<dyn Vfs> = Arc::new(OverlayVfs::from_layers(vec![
            Arc::new(overlay),
            Arc::new(DirectoryVfs::new(&root)),
        ]));
        let mut engine = create(EngineServices::new(vfs)).expect("engine");
        let request = || MissionRequest {
            key: "MISSIONS/Autodemo.00/data.tma".to_string(),
            mode: MissionMode::SingleMission,
        };
        load_mission_static_preview_roots(
            &mut engine,
            request(),
            NonZeroUsize::new(1).expect("one root"),
        )
        .expect("static preview does not require Behavior profile parsing");
        let previous_mission = loaded_mission(&engine).expect("loaded preview").clone();
        let before = step_headless(&mut engine, InputSnapshot::default(), 0)
            .expect("step preview world")
            .snapshot
            .objects;

        let error = load_mission(
            &mut engine,
            request(),
            MissionStartupInput {
                queue_time_ms: 0,
                research_creation_gate: false,
            },
        )
        .expect_err("malformed profile archive prevents full mission load");
        assert!(matches!(
            error,
            EngineError::Nres { ref path, .. } if path == "behpsp.res"
        ));
        assert_eq!(loaded_mission(&engine), Some(&previous_mission));
        let after = step_headless(&mut engine, InputSnapshot::default(), 0)
            .expect("step retained preview world")
            .snapshot
            .objects;
        assert_eq!(before, after);
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn loaded_host_callback_uses_requested_mode_and_constructor_status() {
        let root = licensed_root("IS");
        let vfs: Arc<dyn Vfs> = Arc::new(DirectoryVfs::new(root));
        let key = "MISSIONS/Autodemo.00/data.tma".to_string();
        let mut engine = create(EngineServices::new(vfs)).expect("engine");

        load_mission_static_preview_roots(
            &mut engine,
            MissionRequest {
                key: key.clone(),
                mode: MissionMode::SingleMission,
            },
            NonZeroUsize::new(1).expect("non-zero root count"),
        )
        .expect("load single-mission preview");
        let state = engine.loaded.as_mut().expect("loaded state");
        assert_eq!(state.script_host_status, INITIAL_SCRIPT_HOST_STATUS);
        assert_eq!(state.script_outcome, MissionScriptOutcome::Active);
        assert_eq!(
            apply_loaded_script_host_callback(
                &mut engine,
                VmHostCallbackCommand {
                    mode: 0,
                    first: 0,
                    second: 0,
                },
            )
            .expect("apply failure callback"),
            MissionScriptHostEffect::MissionFailed
        );
        assert_eq!(engine.loaded.as_ref().unwrap().script_host_status, 1);
        assert_eq!(
            loaded_mission_script_outcome(&engine),
            Some(MissionScriptOutcome::Failed)
        );

        engine.loaded.as_mut().unwrap().script_outcome = MissionScriptOutcome::Completed;
        assert_eq!(
            apply_loaded_script_host_callback(
                &mut engine,
                VmHostCallbackCommand {
                    mode: 0,
                    first: 0,
                    second: 0,
                },
            )
            .expect("apply repeated failure callback"),
            MissionScriptHostEffect::NoChange
        );
        assert_eq!(engine.loaded.as_ref().unwrap().script_host_status, 1);
        assert_eq!(
            loaded_mission_script_outcome(&engine),
            Some(MissionScriptOutcome::Completed)
        );

        load_mission_static_preview_roots(
            &mut engine,
            MissionRequest {
                key,
                mode: MissionMode::AutoDemo,
            },
            NonZeroUsize::new(1).expect("non-zero root count"),
        )
        .expect("reload AutoDemo preview");
        assert_eq!(engine.loaded.as_ref().unwrap().script_host_status, 5);
        assert_eq!(
            apply_loaded_script_host_callback(
                &mut engine,
                VmHostCallbackCommand {
                    mode: 0,
                    first: 0,
                    second: 1,
                },
            )
            .expect("apply AutoDemo callback"),
            MissionScriptHostEffect::Unhandled
        );
        assert_eq!(engine.loaded.as_ref().unwrap().script_host_status, 5);
        assert_eq!(
            loaded_mission_script_outcome(&engine),
            Some(MissionScriptOutcome::Active)
        );
    }

    #[test]
    fn reference_movement_rejects_non_finite_or_non_positive_input() {
        let mut engine = create(EngineServices::default()).expect("engine");

        let err =
            advance_reference_movement(&mut engine, OriginalObjectId(0), [f32::NAN, 0.0], 1.0)
                .expect_err("non-finite target must fail");
        assert_eq!(
            err.to_string(),
            "reference movement: target and max_step must be finite; max_step must be positive"
        );

        assert!(matches!(
            advance_reference_movement(&mut engine, OriginalObjectId(0), [0.0, 0.0], 0.0),
            Err(EngineError::Movement(_))
        ));
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn reference_movement_snaps_a_live_mission_object_to_terrain() {
        let root = licensed_root("IS");
        let vfs: Arc<dyn Vfs> = Arc::new(DirectoryVfs::new(&root));
        let mut engine = create(EngineServices::new(vfs)).expect("engine");
        load_mission(
            &mut engine,
            MissionRequest {
                key: "MISSIONS/Autodemo.00/data.tma".to_string(),
                mode: MissionMode::SingleMission,
            },
            MissionStartupInput {
                queue_time_ms: 0,
                research_creation_gate: false,
            },
        )
        .expect("load mission");

        let (original_id, start_xy, target_xy, expected_xy, expected_height) = {
            let loaded = engine.loaded.as_ref().expect("loaded mission");
            loaded
                .object_drafts
                .iter()
                .find_map(|draft| {
                    let original_id = draft.original_id?;
                    let start_xy = [draft.position[0], draft.position[1]];
                    [[1.0, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0]]
                        .into_iter()
                        .find_map(|offset| {
                            let target_xy = [start_xy[0] + offset[0], start_xy[1] + offset[1]];
                            let expected_xy =
                                [start_xy[0] + offset[0] * 0.5, start_xy[1] + offset[1] * 0.5];
                            let height = loaded.terrain.height_at(expected_xy).ok()??;
                            loaded
                                .terrain
                                .height_at(target_xy)
                                .ok()??
                                .is_finite()
                                .then_some((original_id, start_xy, target_xy, expected_xy, height))
                        })
                })
                .expect("mission object with a movable terrain-neighbour target")
        };

        assert!(
            !advance_reference_movement(&mut engine, original_id, target_xy, 0.5)
                .expect("bounded reference movement")
        );
        let handle = handle_by_original_id(&engine.world, original_id).expect("world object");
        let transform = transform_state(&engine.world, handle).expect("world transform");
        assert_eq!(
            transform.position,
            [
                expected_xy[0].to_bits(),
                expected_xy[1].to_bits(),
                expected_height.to_bits()
            ]
        );
        assert_ne!(start_xy, expected_xy);
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn missing_map_and_missing_reachable_resource_fail_before_registration() {
        let root = licensed_root("IS");
        for (denied, mission) in [
            (
                DenyRule::Suffix("Land.map"),
                MissionRequest {
                    key: "MISSIONS/Autodemo.00/data.tma".to_string(),
                    mode: MissionMode::SingleMission,
                },
            ),
            (
                DenyRule::Suffix("objects.rlb"),
                MissionRequest {
                    key: "MISSIONS/CAMPAIGN/CAMPAIGN.00/Mission.01/data.tma".to_string(),
                    mode: MissionMode::SingleMission,
                },
            ),
        ] {
            let vfs: Arc<dyn Vfs> = Arc::new(DenyVfs {
                inner: DirectoryVfs::new(&root),
                denied,
            });
            let mut engine = create(EngineServices::new(vfs)).expect("engine");
            let before = step_headless(&mut engine, InputSnapshot::default(), 0).expect("before");
            let err = load_mission(
                &mut engine,
                mission,
                MissionStartupInput {
                    queue_time_ms: 0,
                    research_creation_gate: false,
                },
            )
            .expect_err("load error");
            match denied {
                DenyRule::Suffix("Land.map") => assert!(matches!(err, EngineError::Vfs { .. })),
                DenyRule::Suffix("objects.rlb") => {
                    assert!(matches!(err, EngineError::PrototypeGraph { .. }))
                }
                DenyRule::Suffix(unexpected) => panic!("unexpected deny rule {unexpected}"),
            }
            assert!(loaded_mission(&engine).is_none());
            let after = step_headless(&mut engine, InputSnapshot::default(), 0).expect("after");
            assert_eq!(before.snapshot.objects, after.snapshot.objects);
        }
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn registration_phase_failure_uses_normal_teardown_and_keeps_engine_world() {
        let root = licensed_root("IS");
        let vfs: Arc<dyn Vfs> = Arc::new(DirectoryVfs::new(root));
        let mut engine = create(EngineServices::new(vfs)).expect("engine");
        let before = step_headless(&mut engine, InputSnapshot::default(), 0).expect("before");

        let err = load_mission_with_options(
            &mut engine,
            MissionRequest {
                key: "MISSIONS/CAMPAIGN/CAMPAIGN.00/Mission.01/data.tma".to_string(),
                mode: MissionMode::SingleMission,
            },
            MissionLoadOptions {
                fail_after_registered_objects: Some(1),
                ..MissionLoadOptions::default()
            },
            Some(MissionStartupInput {
                queue_time_ms: 0,
                research_creation_gate: false,
            }),
            None,
        )
        .expect_err("forced registration failure");

        assert!(matches!(
            err,
            EngineError::RegistrationTeardown {
                registered_objects: 1,
                released_objects: 1,
                managers_released: true,
            }
        ));
        assert!(loaded_mission(&engine).is_none());
        let after = step_headless(&mut engine, InputSnapshot::default(), 0).expect("after");
        assert_eq!(before.snapshot.objects, after.snapshot.objects);
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn full_startup_init_failure_keeps_the_previous_world_and_rng() {
        let root = licensed_root("IS");
        let original_script = std::fs::read(root.join("MISSIONS/SCRIPTS/default.scr"))
            .expect("read licensed default.scr");
        let mut package = fparkan_script::decode(&original_script).expect("decode default.scr");
        let init_index = package
            .events
            .iter()
            .position(|event| event.name_raw.split(|byte| *byte == 0).next() == Some(&b"Init"[..]))
            .expect("Init event");
        let init = &mut package.events[init_index];
        let handler = init
            .instructions
            .first()
            .expect("original Handler(19) instruction");
        assert_eq!(handler.header_words[0], 19);
        assert_eq!(handler.references.as_slice(), &[224, 225, 226]);
        let original_instruction_count = init.instructions.len();
        init.instructions.push(ScriptInstruction {
            header_words: [u32::MAX, 164, u32::MAX, u32::MAX, 6, 0, 0],
            references: Vec::new(),
        });
        init.instructions.push(ScriptInstruction {
            header_words: [u32::MAX, 158, u32::MAX, u32::MAX, 6, 0, 1],
            references: Vec::new(),
        });
        let replacement_script = Arc::<[u8]>::from(encode_script_package(&package));
        let replacement_formula = Arc::<[u8]>::from(
            &b"FUNCTION(add, ClanBaseX + 0.8, )\nFUNCTION(unsupported, fT * 2, )\n"[..],
        );

        let vfs = Arc::new(SwappingScriptVfs {
            inner: DirectoryVfs::new(&root),
            replacement_script,
            replacement_formula,
            enabled: std::sync::atomic::AtomicBool::new(false),
        });
        let services_vfs: Arc<dyn Vfs> = vfs.clone();
        let mut engine = create(EngineServices::new(services_vfs)).expect("engine");
        let mission = || MissionRequest {
            key: "MISSIONS/Autodemo.00/data.tma".to_string(),
            mode: MissionMode::AutoDemo,
        };
        load_mission(
            &mut engine,
            mission(),
            MissionStartupInput {
                queue_time_ms: 100_000,
                research_creation_gate: false,
            },
        )
        .expect("initial full startup");

        let previous_loaded = loaded_mission(&engine).expect("previous mission").clone();
        let previous_bundles = loaded_mission_script_bundles(&engine)
            .expect("previous bundles")
            .to_vec();
        let previous_distributors = loaded_mission_behavior_distributors(&engine)
            .expect("previous Behavior distributors")
            .to_vec();
        let previous_rng = engine.behavior_rng_state;
        let before = step_headless(&mut engine, InputSnapshot::default(), 0)
            .expect("step previous world")
            .snapshot
            .objects;

        vfs.enabled.store(true, std::sync::atomic::Ordering::SeqCst);
        let error = load_mission(
            &mut engine,
            mission(),
            MissionStartupInput {
                queue_time_ms: 100_500,
                research_creation_gate: false,
            },
        )
        .expect_err("unsupported Init must fail after new-world registration");
        assert!(matches!(
            error,
            EngineError::ScriptInitUnsupported {
                instruction_index,
                source: ScriptInitResolveError::UnsupportedFormulaExpression {
                    index: 1,
                    expression,
                },
                ..
            } if instruction_index == original_instruction_count + 1 && expression == b" fT * 2"
        ));
        assert_eq!(loaded_mission(&engine), Some(&previous_loaded));
        assert_eq!(
            loaded_mission_script_bundles(&engine),
            Some(previous_bundles.as_slice())
        );
        assert_eq!(
            loaded_mission_behavior_distributors(&engine),
            Some(previous_distributors.as_slice())
        );
        assert_eq!(engine.behavior_rng_state, previous_rng);
        let after = step_headless(&mut engine, InputSnapshot::default(), 0)
            .expect("step retained world")
            .snapshot
            .objects;
        assert_eq!(before, after);
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn selected_is_and_is2_missions_execute_10000_deterministic_ticks() {
        for case in [
            HeadlessCase {
                root: "IS",
                mission: "MISSIONS/CAMPAIGN/CAMPAIGN.00/Mission.01/data.tma",
                object_count: 33,
                expected_hash: [
                    0xc7, 0xb0, 0x6e, 0x0a, 0x31, 0x1f, 0x5d, 0x8c, 0xde, 0x64, 0xa5, 0x33, 0x1f,
                    0x2c, 0xd0, 0x2c, 0x21, 0x44, 0x2f, 0x34, 0x5d, 0x16, 0xe8, 0x94, 0xaf, 0xa2,
                    0x2b, 0xa9, 0xd4, 0x24, 0xd2, 0xf9,
                ],
            },
            HeadlessCase {
                root: "IS2",
                mission: "MISSIONS/Campaign/CAMPAIGN.00/Mission.02/data.tma",
                object_count: 10,
                expected_hash: [
                    0x3c, 0xe5, 0xa6, 0x39, 0x47, 0x86, 0x76, 0xe1, 0xb2, 0x1a, 0x8e, 0x96, 0x3d,
                    0x60, 0x6e, 0xc6, 0x8c, 0xe2, 0x28, 0x4f, 0x57, 0xd9, 0xe1, 0xe4, 0xb5, 0x95,
                    0xdf, 0x88, 0xd3, 0x2f, 0x4a, 0x4d,
                ],
            },
        ] {
            let first = run_headless_case(case);
            let second = run_headless_case(case);
            assert_eq!(first, second);
            assert_eq!(first.tick.0, 10_000);
            assert_eq!(first.objects.len(), case.object_count);
            assert_eq!(first.hash.0, case.expected_hash);
        }
    }

    #[test]
    #[ignore = "requires local testdata corpus"]
    fn selected_is_and_is2_missions_preserve_runtime_object_drafts() {
        for case in [
            ("IS", "MISSIONS/Autodemo.00/data.tma"),
            ("IS2", "MISSIONS/Autodemo.00/data.tma"),
        ] {
            let root = local_testdata_root(case.0);
            let vfs: Arc<dyn Vfs> = Arc::new(DirectoryVfs::new(root));
            let mut engine = create(EngineServices::new(vfs)).expect("engine");
            let loaded = load_mission(
                &mut engine,
                MissionRequest {
                    key: case.1.to_string(),
                    mode: MissionMode::SingleMission,
                },
                MissionStartupInput {
                    queue_time_ms: 0,
                    research_creation_gate: false,
                },
            )
            .expect("load mission");
            let drafts = loaded_mission_object_drafts(&engine).expect("object drafts");
            let assets = loaded_mission_assets(&engine).expect("mission assets");
            let graph = loaded_prototype_graph(&engine).expect("prototype graph");

            assert_eq!(drafts.len(), loaded.object_count);
            assert!(drafts.iter().any(|draft| !draft.visual_ids.is_empty()));
            for (index, draft) in drafts.iter().enumerate() {
                assert_eq!(
                    draft.original_id,
                    u32::try_from(index).ok().map(OriginalObjectId)
                );
                assert_eq!(draft.visual_ids, assets.visuals_for_object(index));
                assert_eq!(draft.unit_components, graph.root_unit_components[index]);
                assert!(draft.position.iter().all(|component| component.is_finite()));
                assert!(draft
                    .orientation_raw
                    .iter()
                    .all(|component| component.is_finite()));
                assert!(draft.scale.iter().all(|component| component.is_finite()));
            }
        }
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn licensed_corpus_part1_loads_all_mission_foundations() {
        let part1 = load_all(&licensed_root("IS"));
        assert_eq!(part1.missions, 29);
        assert_eq!(part1.paths, 34);
        assert_eq!(part1.clans, 101);
        assert_eq!(part1.objects, 864);
        assert_eq!(part1.extras, 28);
        assert_eq!(part1.unit_references, 463);
        assert_eq!(part1.direct_references, 401);
        assert_eq!(part1.unit_components, 4_300);
        assert_eq!(part1.prototype_requests, 4_701);
        assert_eq!(part1.material_slots, 36_954);
        assert_eq!(part1.texture_requests, 48_806);
        assert_eq!(part1.lightmap_requests, 139);
        assert_eq!(part1.graph_failures, 0);
        assert_eq!(part1.wear_requests, part1.prototype_requests);
        assert_eq!(part1.wear_requests, part1.wear_resolved);
        assert_eq!(part1.material_slots, part1.material_resolved);
        assert_eq!(part1.texture_requests, part1.texture_resolved);
        assert_eq!(part1.lightmap_requests, part1.lightmap_resolved);
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn licensed_corpus_part2_loads_all_mission_foundations() {
        let part2 = load_all(&licensed_root("IS2"));
        assert_eq!(part2.missions, 31);
        assert_eq!(part2.paths, 61);
        assert_eq!(part2.clans, 91);
        assert_eq!(part2.objects, 885);
        assert_eq!(part2.extras, 41);
        assert_eq!(part2.unit_references, 561);
        assert_eq!(part2.direct_references, 324);
        assert_eq!(part2.unit_components, 5_521);
        assert_eq!(part2.prototype_requests, 5_845);
        assert_eq!(part2.material_slots, 50_888);
        assert_eq!(part2.texture_requests, 68_603);
        assert_eq!(part2.lightmap_requests, 214);
        assert_eq!(part2.graph_failures, 0);
        assert_eq!(part2.wear_requests, part2.prototype_requests);
        assert_eq!(part2.wear_requests, part2.wear_resolved);
        assert_eq!(part2.material_slots, part2.material_resolved);
        assert_eq!(part2.texture_requests, part2.texture_resolved);
        assert_eq!(part2.lightmap_requests, part2.lightmap_resolved);
    }

    #[derive(Default)]
    struct LoadTotals {
        missions: usize,
        paths: usize,
        clans: usize,
        objects: usize,
        extras: usize,
        unit_references: usize,
        direct_references: usize,
        unit_components: usize,
        prototype_requests: usize,
        wear_requests: usize,
        wear_resolved: usize,
        material_slots: usize,
        material_resolved: usize,
        texture_requests: usize,
        texture_resolved: usize,
        lightmap_requests: usize,
        lightmap_resolved: usize,
        graph_failures: usize,
    }

    #[derive(Clone, Copy)]
    struct HeadlessCase {
        root: &'static str,
        mission: &'static str,
        object_count: usize,
        expected_hash: [u8; 32],
    }

    fn run_headless_case(case: HeadlessCase) -> WorldSnapshot {
        let root = licensed_root(case.root);
        let vfs: Arc<dyn Vfs> = Arc::new(DirectoryVfs::new(root));
        let mut engine = create(EngineServices::new(vfs)).expect("engine");
        let loaded = load_mission(
            &mut engine,
            MissionRequest {
                key: case.mission.to_string(),
                mode: MissionMode::SingleMission,
            },
            MissionStartupInput {
                queue_time_ms: 0,
                research_creation_gate: false,
            },
        )
        .expect("load selected mission");
        assert_eq!(loaded.object_count, case.object_count);

        let mut snapshot = None;
        for _ in 0..10_000 {
            snapshot = Some(
                step_headless(&mut engine, InputSnapshot::default(), 0)
                    .expect("selected mission deterministic tick")
                    .snapshot,
            );
        }
        snapshot.expect("at least one tick")
    }

    fn load_all(root: &Path) -> LoadTotals {
        assert!(root.is_dir(), "missing licensed corpus {}", root.display());
        let mut missions = mission_paths(root);
        missions.sort();
        let vfs: Arc<dyn Vfs> = Arc::new(DirectoryVfs::new(root));
        let mut totals = LoadTotals::default();
        for mission in missions {
            let mut engine = create(EngineServices::new(vfs.clone())).expect("engine");
            let loaded = load_mission(
                &mut engine,
                MissionRequest {
                    key: mission,
                    mode: MissionMode::SingleMission,
                },
                MissionStartupInput {
                    queue_time_ms: 0,
                    research_creation_gate: false,
                },
            )
            .expect("load mission foundation");
            assert_eq!(loaded.object_count, loaded.registered_objects);
            assert_eq!(loaded.object_count, loaded.graph_root_count);
            assert_eq!(
                loaded.graph_direct_reference_count + loaded.graph_unit_component_count,
                loaded.graph_resolved_count
            );
            assert_eq!(loaded.graph_failure_count, 0);
            assert_eq!(
                loaded.graph_wear_request_count,
                loaded.graph_wear_resolved_count
            );
            assert_eq!(
                loaded.graph_material_slot_count,
                loaded.graph_material_resolved_count
            );
            assert_eq!(
                loaded.graph_texture_request_count,
                loaded.graph_texture_resolved_count
            );
            assert_eq!(
                loaded.graph_lightmap_request_count,
                loaded.graph_lightmap_resolved_count
            );
            assert_eq!(loaded.build_category_count, 12);
            assert!(loaded.areal_count > 0);
            assert!(loaded.surface_count > 0);
            totals.missions += 1;
            totals.paths += loaded.path_count;
            totals.clans += loaded.clan_count;
            totals.objects += loaded.object_count;
            totals.extras += loaded.extra_count;
            totals.unit_references += loaded.graph_unit_reference_count;
            totals.direct_references += loaded.graph_direct_reference_count;
            totals.unit_components += loaded.graph_unit_component_count;
            totals.prototype_requests += loaded.graph_resolved_count;
            totals.wear_requests += loaded.graph_wear_request_count;
            totals.wear_resolved += loaded.graph_wear_resolved_count;
            totals.material_slots += loaded.graph_material_slot_count;
            totals.material_resolved += loaded.graph_material_resolved_count;
            totals.texture_requests += loaded.graph_texture_request_count;
            totals.texture_resolved += loaded.graph_texture_resolved_count;
            totals.lightmap_requests += loaded.graph_lightmap_request_count;
            totals.lightmap_resolved += loaded.graph_lightmap_resolved_count;
            totals.graph_failures += loaded.graph_failure_count;
        }
        totals
    }

    fn mission_paths(root: &Path) -> Vec<String> {
        let mut out = Vec::new();
        collect_missions(root, root, &mut out);
        out
    }

    fn collect_missions(root: &Path, dir: &Path, out: &mut Vec<String>) {
        let mut children: Vec<PathBuf> = std::fs::read_dir(dir)
            .expect("read dir")
            .map(|entry| entry.expect("entry").path())
            .collect();
        children.sort();
        for child in children {
            if child.is_dir() {
                collect_missions(root, &child, out);
            } else if child
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.eq_ignore_ascii_case("data.tma"))
            {
                let rel = child.strip_prefix(root).expect("relative");
                let rel = rel.to_str().expect("utf8 path").replace('\\', "/");
                out.push(rel);
            }
        }
    }

    fn licensed_root(name: &str) -> PathBuf {
        let variable = match name {
            "IS" => "FPARKAN_CORPUS_PART1_ROOT",
            "IS2" => "FPARKAN_CORPUS_PART2_ROOT",
            _ => panic!("unknown licensed corpus part: {name}"),
        };
        let root = std::env::var_os(variable)
            .map(PathBuf::from)
            .unwrap_or_else(|| panic!("{variable} is required for licensed corpus tests"));
        assert!(
            root.is_dir(),
            "licensed corpus root is missing: {}",
            root.display()
        );
        root
    }

    fn local_testdata_root(name: &str) -> PathBuf {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../testdata")
            .join(name);
        assert!(
            root.is_dir(),
            "local testdata root is missing: {}",
            root.display()
        );
        root
    }

    fn encode_script_package(package: &ScriptPackage) -> Vec<u8> {
        fn push_u32(bytes: &mut Vec<u8>, value: u32) {
            bytes.extend_from_slice(&value.to_le_bytes());
        }

        let mut bytes = Vec::new();
        push_u32(&mut bytes, package.opcode_handler_count);
        push_u32(
            &mut bytes,
            u32::try_from(package.events.len()).expect("event count fits u32"),
        );
        for event in &package.events {
            push_u32(&mut bytes, event.name_len);
            bytes.extend_from_slice(&event.name_raw);
            push_u32(&mut bytes, event.event_word);
            push_u32(
                &mut bytes,
                u32::try_from(event.instructions.len()).expect("instruction count fits u32"),
            );
            for instruction in &event.instructions {
                for word in &instruction.header_words[..6] {
                    push_u32(&mut bytes, *word);
                }
                for reference in &instruction.references {
                    push_u32(&mut bytes, *reference);
                }
                push_u32(&mut bytes, instruction.header_words[6]);
            }
        }
        bytes.extend_from_slice(&package.trailing_bytes);
        bytes
    }

    fn research_test_trf() -> Vec<u8> {
        let mut row = [0_u32; 10];
        row[0] = 0x1122_3344;
        row[1] = 0x5566_7788;
        row[8] = 0x09ff_0000;
        let mut row_bytes = Vec::with_capacity(40);
        for word in row {
            row_bytes.extend_from_slice(&word.to_le_bytes());
        }
        let mut alias = Vec::new();
        alias.extend_from_slice(&0_u16.to_le_bytes());
        alias.extend_from_slice(&0_u16.to_le_bytes());
        let zero_group = 0_u32.to_le_bytes().to_vec();
        build_nres(&[
            (u32::from_le_bytes(*b"TRF0"), 1, 3, 0, row_bytes),
            (u32::from_le_bytes(*b"TRF1"), 1, 0, 0, vec![0x5a]),
            (u32::from_le_bytes(*b"TRF2"), 1, 0, 0, zero_group.clone()),
            (u32::from_le_bytes(*b"TRF4"), 1, 0, 0, zero_group),
            (u32::from_le_bytes(*b"TRF6"), 0, 0, 0, b"test\0".to_vec()),
            (u32::from_le_bytes(*b"TRF7"), 0, 0, 0, Vec::new()),
            (u32::from_le_bytes(*b"TRF8"), 0, 0, 0, Vec::new()),
            (u32::from_le_bytes(*b"TRF9"), 0, 0, 0, Vec::new()),
            (u32::from_le_bytes(*b"TRFA"), 0, 0, 0, Vec::new()),
            (u32::from_le_bytes(*b"TRFB"), 1, 0, 0, alias),
        ])
    }

    fn research_startup_test_vfs(
        script_bases: &[Option<&[u8]>],
        research_paths: &[&[u8]],
        trf: Option<&[u8]>,
    ) -> Arc<dyn Vfs> {
        research_startup_test_vfs_with_raw_tag(script_bases, research_paths, 9, trf)
    }

    fn research_startup_test_vfs_with_raw_tag(
        script_bases: &[Option<&[u8]>],
        research_paths: &[&[u8]],
        raw_tag: i32,
        trf: Option<&[u8]>,
    ) -> Arc<dyn Vfs> {
        fn push_u32(bytes: &mut Vec<u8>, value: u32) {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        fn push_lp(bytes: &mut Vec<u8>, value: &[u8]) {
            push_u32(
                bytes,
                u32::try_from(value.len()).expect("string length fits u32"),
            );
            bytes.extend_from_slice(value);
        }
        assert_eq!(script_bases.len(), research_paths.len());
        let mut mission = Vec::new();
        push_u32(&mut mission, 1);
        push_u32(&mut mission, 0);
        push_u32(&mut mission, 6);
        push_u32(&mut mission, script_bases.len() as u32);
        for (index, (script_base, research_path)) in
            script_bases.iter().zip(research_paths).enumerate()
        {
            push_lp(&mut mission, b"Synthetic clan");
            push_u32(&mut mission, u32::MAX);
            mission.extend_from_slice(&(index as f32).to_le_bytes());
            mission.extend_from_slice(&0.0_f32.to_le_bytes());
            push_u32(&mut mission, 1);
            push_lp(&mut mission, script_base.unwrap_or_default());
            push_u32(&mut mission, 0);
            push_lp(&mut mission, research_path);
            push_u32(&mut mission, raw_tag as u32);
            push_u32(&mut mission, 0);
        }
        push_u32(&mut mission, 10);
        push_u32(&mut mission, 0);
        push_lp(&mut mission, b"DATA\\MAPS\\SYNTHETIC\\land");
        push_u32(&mut mission, 0);
        push_lp(&mut mission, b"");
        push_u32(&mut mission, 1);
        push_u32(&mut mission, 0);

        let land_mesh = empty_land_mesh();
        let land_map = minimal_land_map();

        let script_package = encode_script_package(&ScriptPackage {
            opcode_handler_count: 73,
            events: Vec::new(),
            trailing_bytes: Vec::new(),
            raw: Arc::from(&b""[..]),
        });
        let mut files = MemoryVfs::default();
        for (path, bytes) in [
            ("MISSIONS/TEST/data.tma", mission),
            ("DATA/MAPS/SYNTHETIC/Land.msh", land_mesh),
            ("DATA/MAPS/SYNTHETIC/Land.map", land_map),
        ] {
            files.insert(
                normalize_engine_path("research startup test", path).expect("test path"),
                Arc::from(bytes.into_boxed_slice()),
            );
        }
        files.insert(
            normalize_engine_path("test BuildDat", "BuildDat.lst").expect("BuildDat path"),
            Arc::from(&b""[..]),
        );
        if script_bases.iter().any(Option::is_some) {
            files.insert(
                normalize_engine_path("test script", "MISSIONS/SCRIPTS/shared.scr")
                    .expect("script path"),
                Arc::from(script_package.into_boxed_slice()),
            );
            files.insert(
                normalize_engine_path("test varset", "MISSIONS/SCRIPTS/shared.var")
                    .expect("varset path"),
                Arc::from(&b"VAR(DWORD, value, 0)\n"[..]),
            );
        }
        if let Some(trf) = trf {
            files.insert(
                normalize_engine_path("test TRF", "DATA/Research/shared.trf").expect("TRF path"),
                Arc::from(trf),
            );
        }
        Arc::new(files)
    }

    #[test]
    fn ai_record_slot_budget_error_keeps_loaded_mission_clock_and_rng() {
        let valid_vfs = research_startup_test_vfs_with_raw_tag(
            &[Some(b"MISSIONS/SCRIPTS/shared"), None],
            &[b"", b""],
            9,
            None,
        );
        let mut engine = create(EngineServices::new(valid_vfs)).expect("startup test engine");
        let request = || MissionRequest {
            key: "MISSIONS/TEST/data.tma".to_string(),
            mode: MissionMode::SingleMission,
        };
        load_mission(
            &mut engine,
            request(),
            MissionStartupInput {
                queue_time_ms: 100_000,
                research_creation_gate: false,
            },
        )
        .expect("initial valid full load");
        let previous_mission = loaded_mission(&engine).expect("loaded mission").clone();
        let previous_bundles = loaded_mission_script_bundles(&engine)
            .expect("loaded script bundles")
            .to_vec();
        let previous_ai_startup_states = loaded_mission_ai_startup_states(&engine)
            .expect("loaded AI startup states")
            .to_vec();
        assert_eq!(previous_ai_startup_states.len(), 2);
        assert_eq!(
            previous_ai_startup_states
                .iter()
                .map(|state| state.clan_index)
                .collect::<Vec<_>>(),
            [0, 1]
        );
        assert!(previous_ai_startup_states
            .iter()
            .all(|state| state.record_slots == [u32::MAX; 9]));
        assert_eq!(previous_bundles.len(), 1);
        assert_eq!(previous_bundles[0].clan_index, 0);
        assert_eq!(
            previous_bundles[0].behavior_warm_start,
            Some(BehaviorWarmStartState {
                first_time_ms: 100_000,
                next_deadline_ms: 100_202,
                cleared_words: [0; 5],
            })
        );
        let previous_rng = engine.behavior_rng_state;
        assert_ne!(previous_rng, INITIAL_BEHAVIOR_RNG_STATE);
        let previous_world = fparkan_world::canonical_state_hash(&engine.world);

        engine.services.vfs = Some(research_startup_test_vfs_with_raw_tag(
            &[None, None],
            &[b"", b""],
            -1,
            None,
        ));
        let error = load_mission(
            &mut engine,
            request(),
            MissionStartupInput {
                queue_time_ms: 100_500,
                research_creation_gate: false,
            },
        )
        .expect_err("negative raw tag is unsigned u32::MAX and exceeds the budget");

        assert!(matches!(
            error,
            EngineError::MissionAiRecordSlots {
                clan_index: 0,
                raw_count: u32::MAX,
                ..
            }
        ));
        assert_eq!(loaded_mission(&engine), Some(&previous_mission));
        assert_eq!(
            loaded_mission_script_bundles(&engine),
            Some(previous_bundles.as_slice())
        );
        assert_eq!(
            loaded_mission_ai_startup_states(&engine),
            Some(previous_ai_startup_states.as_slice())
        );
        assert_eq!(engine.behavior_rng_state, previous_rng);
        assert_eq!(
            fparkan_world::canonical_state_hash(&engine.world),
            previous_world
        );
    }

    #[test]
    fn gameplay_research_reads_the_owned_system_resource() {
        let vfs = research_startup_test_vfs_with_raw_tag(
            &[Some(b"MISSIONS/SCRIPTS/shared"), None],
            &[b"DATA/Research/shared.trf\0ignored.trf", b""],
            2,
            Some(&research_test_trf()),
        );
        let mut engine = create(EngineServices::new(vfs)).expect("engine");
        construct_mission_system_rows(&mut engine).expect("construct at launch");
        load_gameplay_mission(
            &mut engine,
            MissionRequest {
                key: "MISSIONS/TEST/data.tma".to_string(),
                mode: MissionMode::SingleMission,
            },
            MissionStartupInput {
                queue_time_ms: 0,
                research_creation_gate: false,
            },
            None,
        )
        .expect("full gameplay load");
        let mission = engine.loaded.as_mut().expect("loaded mission");
        assert!(mission.research_trf_tables.is_empty());
        assert_eq!(
            mission
                .scene_game
                .as_ref()
                .unwrap()
                .system()
                .players()
                .rows()[0]
                .research_resource,
            b"DATA/Research/shared.trf"
        );
        let second_resource = match &mut mission.mission.clans[0].body {
            ClanBody::Standard {
                second_resource, ..
            }
            | ClanBody::Spatial {
                second_resource, ..
            } => second_resource,
        };
        second_resource.path.raw = b"DATA/Research/missing.trf".to_vec();
        let flag = production::with_clan_research(
            &engine.services.vfs,
            mission,
            fparkan_world::OwnerId(0),
            |table| Ok(table.flag_byte(0)),
        )
        .expect("gameplay fallback uses the owned System path");
        assert_eq!(flag, Some(0x5a));
    }

    #[test]
    fn full_load_keeps_independent_trf_tables_for_each_ai_state_clan() {
        let vfs = research_startup_test_vfs(
            &[Some(b"MISSIONS/SCRIPTS/shared"), None],
            &[
                b"DATA/Research/shared.trf\0ignored.trf",
                b"DATA/Research/shared.trf",
            ],
            Some(&research_test_trf()),
        );
        let mut engine = create(EngineServices::new(vfs)).expect("research startup test engine");

        load_mission(
            &mut engine,
            MissionRequest {
                key: "MISSIONS/TEST/data.tma".to_string(),
                mode: MissionMode::AutoDemo,
            },
            MissionStartupInput {
                queue_time_ms: 0,
                research_creation_gate: true,
            },
        )
        .expect("full load with explicit research gate");

        let tables = loaded_mission_research_trf_tables(&engine).expect("TRF tables");
        assert_eq!(tables.len(), 2, "each AI state owner gets a table");
        let bundles = loaded_mission_script_bundles(&engine).expect("script bundles");
        assert_eq!(bundles.len(), 1, "only the scripted clan has a bundle");
        assert_eq!(bundles[0].clan_index, 0);
        let ai_states = loaded_mission_ai_startup_states(&engine).expect("AI states");
        assert_eq!(
            ai_states
                .iter()
                .map(|state| state.clan_index)
                .collect::<Vec<_>>(),
            [0, 1]
        );
        assert!(ai_states
            .iter()
            .all(|state| state.record_slots == [u32::MAX; 9]));
        assert_eq!(tables[0].clan_index, 0);
        assert_eq!(tables[0].path, "DATA/Research/shared.trf");
        assert_eq!(tables[1].clan_index, 1);
        assert_eq!(tables[1].path, "DATA/Research/shared.trf");
        assert_eq!(
            tables[0].document.row_words(0),
            tables[1].document.row_words(0)
        );
        assert_eq!(tables[0].document.flag_byte(0), Some(0x5a));
        assert_ne!(
            tables[0].document.row_words(0).unwrap().as_ptr(),
            tables[1].document.row_words(0).unwrap().as_ptr(),
            "each clan owns an independently decoded row buffer"
        );
    }

    #[test]
    fn full_load_skips_research_trf_when_gate_or_c_string_is_missing() {
        for (script_bases, research_paths, gate, mode) in [
            (
                vec![Some(&b"MISSIONS/SCRIPTS/shared"[..])],
                vec![&b"DATA/Research/missing.trf"[..]],
                false,
                MissionMode::AutoDemo,
            ),
            (
                vec![Some(&b"MISSIONS/SCRIPTS/shared"[..])],
                vec![&b""[..]],
                true,
                MissionMode::SingleMission,
            ),
            (
                vec![Some(&b"MISSIONS/SCRIPTS/shared"[..])],
                vec![&b"\0ignored.trf"[..]],
                true,
                MissionMode::SingleMission,
            ),
        ] {
            let vfs = research_startup_test_vfs(&script_bases, &research_paths, None);
            let mut engine =
                create(EngineServices::new(vfs)).expect("research startup test engine");
            load_mission(
                &mut engine,
                MissionRequest {
                    key: "MISSIONS/TEST/data.tma".to_string(),
                    mode,
                },
                MissionStartupInput {
                    queue_time_ms: 0,
                    research_creation_gate: gate,
                },
            )
            .expect("skipped TRF input must not be read");
            assert!(loaded_mission_research_trf_tables(&engine)
                .expect("TRF state")
                .is_empty());
        }
    }

    #[test]
    fn static_preview_skips_research_trf_reads() {
        let vfs = research_startup_test_vfs(
            &[Some(b"MISSIONS/SCRIPTS/shared")],
            &[b"DATA/Research/missing.trf"],
            None,
        );
        let mut engine = create(EngineServices::new(vfs)).expect("research startup test engine");

        load_mission_static_preview(
            &mut engine,
            MissionRequest {
                key: "MISSIONS/TEST/data.tma".to_string(),
                mode: MissionMode::SingleMission,
            },
        )
        .expect("preview must not read research TRF paths");

        assert!(loaded_mission_research_trf_tables(&engine)
            .expect("TRF state")
            .is_empty());
        assert!(loaded_mission_ai_startup_states(&engine)
            .expect("AI state")
            .is_empty());
    }

    #[test]
    fn no_script_ai_research_trf_read_and_decode_errors_keep_loaded_world_and_rng() {
        let initial_vfs = research_startup_test_vfs(
            &[Some(b"MISSIONS/SCRIPTS/shared"), None],
            &[b"", b"DATA/Research/shared.trf"],
            Some(&research_test_trf()),
        );
        let mut engine = create(EngineServices::new(initial_vfs)).expect("research startup engine");
        let request = || MissionRequest {
            key: "MISSIONS/TEST/data.tma".to_string(),
            mode: MissionMode::SingleMission,
        };
        load_mission(
            &mut engine,
            request(),
            MissionStartupInput {
                queue_time_ms: 100_000,
                research_creation_gate: true,
            },
        )
        .expect("initial valid TRF table load");
        let previous_summary = loaded_mission(&engine).expect("loaded mission").clone();
        let previous_table =
            &loaded_mission_research_trf_tables(&engine).expect("initial TRF table")[0];
        let previous_owner = previous_table.clan_index;
        let previous_path = previous_table.path.clone();
        let previous_row = *previous_table.document.row_words(0).expect("initial row");
        let previous_row_ptr = previous_table.document.row_words(0).unwrap().as_ptr();
        let before = step_headless(&mut engine, InputSnapshot::default(), 100_000)
            .expect("step initial mission")
            .snapshot
            .objects;
        let previous_rng = engine.behavior_rng_state;

        for trf in [None, Some(&b"malformed"[..])] {
            let vfs = research_startup_test_vfs(
                &[Some(b"MISSIONS/SCRIPTS/shared"), None],
                &[b"", b"DATA/Research/shared.trf"],
                trf,
            );
            engine.services.vfs = Some(vfs);

            let error = load_mission(
                &mut engine,
                request(),
                MissionStartupInput {
                    queue_time_ms: 100_100,
                    research_creation_gate: true,
                },
            )
            .expect_err("gate true must report a missing or malformed TRF");
            assert_eq!(loaded_mission(&engine), Some(&previous_summary));
            assert_eq!(engine.behavior_rng_state, previous_rng);
            let retained_tables =
                loaded_mission_research_trf_tables(&engine).expect("retained TRF tables");
            assert_eq!(retained_tables.len(), 1);
            assert_eq!(retained_tables[0].clan_index, previous_owner);
            assert_eq!(retained_tables[0].path, previous_path);
            assert_eq!(
                retained_tables[0].document.row_words(0),
                Some(&previous_row)
            );
            assert_eq!(
                retained_tables[0].document.row_words(0).unwrap().as_ptr(),
                previous_row_ptr
            );
            let after = step_headless(&mut engine, InputSnapshot::default(), 100_000)
                .expect("step retained mission")
                .snapshot
                .objects;
            assert_eq!(before, after);
            match (trf, error) {
                (None, EngineError::Vfs { path, .. }) => {
                    assert_eq!(path, "DATA/Research/shared.trf");
                }
                (
                    Some(_),
                    EngineError::ResearchTrf {
                        clan_index, path, ..
                    },
                ) => {
                    assert_eq!(clan_index, 1);
                    assert_eq!(path, "DATA/Research/shared.trf");
                }
                (_, error) => panic!("unexpected TRF failure: {error:?}"),
            }
        }
    }

    #[test]
    fn research_trf_c_string_paths_reject_non_ascii_bytes() {
        let vfs = research_startup_test_vfs(
            &[Some(b"MISSIONS/SCRIPTS/shared"), None],
            &[b"", b"DATA/Research/\xe9.trf"],
            None,
        );
        let mut engine = create(EngineServices::new(vfs)).expect("research startup test engine");
        let error = load_mission(
            &mut engine,
            MissionRequest {
                key: "MISSIONS/TEST/data.tma".to_string(),
                mode: MissionMode::SingleMission,
            },
            MissionStartupInput {
                queue_time_ms: 0,
                research_creation_gate: true,
            },
        )
        .expect_err("non-ASCII TRF path must fail explicitly");
        assert!(matches!(
            error,
            EngineError::ResearchTrfPath { clan_index: 1, path }
                if path == b"DATA/Research/\xe9.trf"
        ));
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn licensed_campaign_full_load_creates_trf_tables_for_ai_clan_owners() {
        let root = licensed_root("IS");
        let vfs: Arc<dyn Vfs> = Arc::new(DirectoryVfs::new(root));
        let mut engine = create(EngineServices::new(vfs)).expect("engine");
        load_mission(
            &mut engine,
            MissionRequest {
                key: "MISSIONS/CAMPAIGN/CAMPAIGN.00/Mission.01/data.tma".to_string(),
                mode: MissionMode::SingleMission,
            },
            MissionStartupInput {
                queue_time_ms: 100_000,
                research_creation_gate: true,
            },
        )
        .expect("full campaign load with explicit research gate");

        let tables = loaded_mission_research_trf_tables(&engine).expect("TRF tables");
        assert_eq!(
            tables
                .iter()
                .map(|table| (table.clan_index, table.path.as_str()))
                .collect::<Vec<_>>(),
            [
                (0, "MISSIONS/SCRIPTS/data.trf"),
                (1, "MISSIONS/SCRIPTS/data.trf"),
                (2, "MISSIONS/SCRIPTS/data.trf"),
            ]
        );
        assert!(tables.iter().all(|table| table.document.row_count() > 0));
        assert_eq!(
            tables[0].document.row_words(0),
            tables[1].document.row_words(0)
        );
        assert_eq!(
            tables[0].document.row_words(0),
            tables[2].document.row_words(0)
        );
        assert_ne!(
            tables[0].document.row_words(0).unwrap().as_ptr(),
            tables[1].document.row_words(0).unwrap().as_ptr()
        );
        assert_ne!(
            tables[1].document.row_words(0).unwrap().as_ptr(),
            tables[2].document.row_words(0).unwrap().as_ptr()
        );
    }

    #[derive(Clone, Copy)]
    enum DenyRule {
        Suffix(&'static str),
    }

    struct DenyVfs {
        inner: DirectoryVfs,
        denied: DenyRule,
    }

    struct SwappingScriptVfs {
        inner: DirectoryVfs,
        replacement_script: Arc<[u8]>,
        replacement_formula: Arc<[u8]>,
        enabled: std::sync::atomic::AtomicBool,
    }

    impl SwappingScriptVfs {
        fn replacement(&self, path: &NormalizedPath) -> Option<&Arc<[u8]>> {
            if !self.enabled.load(std::sync::atomic::Ordering::SeqCst) {
                return None;
            }
            if path
                .as_str()
                .eq_ignore_ascii_case("MISSIONS/SCRIPTS/default.scr")
            {
                Some(&self.replacement_script)
            } else if path
                .as_str()
                .eq_ignore_ascii_case("MISSIONS/SCRIPTS/default.fml")
            {
                Some(&self.replacement_formula)
            } else {
                None
            }
        }
    }

    impl Vfs for SwappingScriptVfs {
        fn metadata(&self, path: &NormalizedPath) -> Result<VfsMetadata, VfsError> {
            if let Some(replacement) = self.replacement(path) {
                return Ok(VfsMetadata {
                    len: replacement.len() as u64,
                    fingerprint: [0x18; 32],
                });
            }
            self.inner.metadata(path)
        }

        fn read(&self, path: &NormalizedPath) -> Result<Arc<[u8]>, VfsError> {
            if let Some(replacement) = self.replacement(path) {
                return Ok(replacement.clone());
            }
            self.inner.read(path)
        }

        fn list(&self, prefix: &NormalizedPath) -> Result<Vec<VfsEntry>, VfsError> {
            self.inner.list(prefix)
        }
    }

    impl DenyVfs {
        fn denied(&self, path: &NormalizedPath) -> bool {
            match self.denied {
                DenyRule::Suffix(suffix) => path
                    .as_str()
                    .to_ascii_uppercase()
                    .ends_with(&suffix.to_ascii_uppercase()),
            }
        }
    }

    impl Vfs for DenyVfs {
        fn metadata(&self, path: &NormalizedPath) -> Result<VfsMetadata, VfsError> {
            if self.denied(path) {
                return Err(VfsError::NotFound(path.as_str().to_string()));
            }
            self.inner.metadata(path)
        }

        fn read(&self, path: &NormalizedPath) -> Result<Arc<[u8]>, VfsError> {
            if self.denied(path) {
                return Err(VfsError::NotFound(path.as_str().to_string()));
            }
            self.inner.read(path)
        }

        fn list(&self, prefix: &NormalizedPath) -> Result<Vec<VfsEntry>, VfsError> {
            self.inner.list(prefix).map(|entries| {
                entries
                    .into_iter()
                    .filter(|entry| !self.denied(&entry.path))
                    .collect()
            })
        }
    }
}
