//! Unit DAT files from the local constructor directory.

use crate::{
    boarding::WARBOT_CLASS,
    build_control_device_projection_with_class, build_prototype_graph_report,
    extend_graph_report_with_visual_dependencies, native_control_class_for_root,
    normalize_engine_path,
    production::{
        component_tree_cost, free_duration_ms, player_factory_index, player_owner,
        with_clan_research, RESERVE_SLOTS,
    },
    research::load_technology_table,
    resolve_factory2_pair_from_assets, resource_name,
    robot_designer::{mission_player, restore_mounts},
    AssetManager, BehaviorProfileState, CachedResourceRepository, Engine, EngineError,
    Factory2PairOutcome, MissionAssets, MissionControlDeviceTableState, MissionDocument,
    MissionObjectDraft, ResourceRepository, StartingCockpit, PROTOTYPE_TYPE_EXTO,
};
use fparkan_path::NormalizedPath;
use fparkan_prototype::{
    decode_unit_dat, unit_component_tree, EffectivePrototype, PrototypeGraph, UnitDat,
};
use fparkan_vfs::{MemoryVfs, OverlayVfs, Vfs, VfsError};
use fparkan_world::{ObjectHandle, OriginalObjectId};
use std::{collections::BTreeMap, sync::Arc};

const UNSPAWNED: ObjectHandle = ObjectHandle {
    slot: 0,
    generation: 0,
};

/// A named Unit DAT from the original designer directory.
pub fn is_saved_factory_project_name(filename: &str) -> bool {
    let lower = filename.to_ascii_lowercase();
    lower.ends_with(".dat")
        && !["temp_unit", "bld_unit_", "view_unit_"]
            .iter()
            .any(|prefix| lower.starts_with(prefix))
}

/// Reads a saved robot if its size and equipment are available to this factory.
pub fn inspect_saved_factory_project(
    engine: &Engine,
    cockpit: StartingCockpit,
    plant: Option<ObjectHandle>,
    bytes: &[u8],
) -> Option<UnitDat> {
    let project = decode_unit_dat(bytes).ok()?;
    if !warbot_header(project.header_opaque) {
        return None;
    }
    let mission = engine.loaded.as_ref()?;
    let index = player_factory_index(engine, cockpit, plant).ok()?;
    let chassis = &project.records.first()?.resource_raw;
    free_duration_ms(
        &mission.object_drafts[index]
            .unit_components
            .first()?
            .resource_raw,
        chassis,
    )?;
    let owner = player_owner(&engine.world, cockpit).ok()?;
    // World3D.dll RVA 0x14ce0 filters the file list using the current clan.
    with_clan_research(&engine.services.vfs, mission, owner, |research| {
        component_tree_cost(
            &project.records,
            research,
            |row| mission.free_research.learned.contains(&(owner, row)),
            crate::world3d::component_cost,
        )
    })
    .ok()?;
    Some(project)
}

/// Resolves the model and materials of an inspected project without changing the mission.
pub fn prepare_saved_factory_preview(
    engine: &Engine,
    project: &UnitDat,
    bytes: Arc<[u8]>,
) -> Result<MissionAssets, EngineError> {
    let vfs = engine.services.vfs.clone().ok_or(EngineError::MissingVfs)?;
    let manager = AssetManager::new(CachedResourceRepository::new(vfs.clone()));
    let path = normalize_engine_path("project preview", "fparkan/preview-project.dat")?;
    Ok(prepare_geometry(&vfs, &manager, &path, project, bytes)?.assets)
}

/// Registers a compatible Unit DAT as a factory scheme in the running mission.
///
/// The caller can then prepare rendering for the appended object drafts before
/// queuing an order. Nothing is registered in the world until the first release.
pub fn register_saved_factory_project(
    engine: &mut Engine,
    cockpit: StartingCockpit,
    plant: Option<ObjectHandle>,
    bytes: Arc<[u8]>,
) -> Result<usize, EngineError> {
    match begin_saved_factory_project(engine, cockpit, plant, bytes)? {
        SavedFactoryProject::Existing(scheme) => Ok(scheme),
        SavedFactoryProject::New(job) => job.prepare()?.register(engine, cockpit, plant),
    }
}

/// A project already in the catalog, or a new project that needs asset preparation.
pub enum SavedFactoryProject {
    Existing(usize),
    New(SavedFactoryProjectJob),
}

/// Owned inputs for preparing a new project without borrowing the running mission.
pub struct SavedFactoryProjectJob {
    source: Arc<dyn Vfs>,
    path: NormalizedPath,
    first: usize,
    project: UnitDat,
    bytes: Arc<[u8]>,
    combat: Option<crate::unit_combat::AutoDemoCombat>,
}

/// Compiled object slots and assets waiting to be installed in the mission.
pub struct PreparedSavedFactoryProject {
    job: SavedFactoryProjectJob,
    assets: MissionAssets,
    drafts: Vec<MissionObjectDraft>,
    controls: Vec<MissionControlDeviceTableState>,
    profiles: Vec<BehaviorProfileState>,
    chassis: BTreeMap<u32, fparkan_assets::ChassisFlags>,
    shield: Option<([f32; 3], f32)>,
}

/// New production slots and their shared presentation inputs.
pub struct SavedFactoryScene<'a> {
    /// First slot in the mission object table.
    pub first: usize,
    /// One draft for each reserve slot.
    pub drafts: &'a [MissionObjectDraft],
    /// All slots use the prepared assets at row zero.
    pub assets: &'a MissionAssets,
    /// Walking animation belongs to the shared chassis.
    pub walking: bool,
    /// Autonomous projectile types, in the mission's render-pool order.
    pub projectiles: &'a [crate::AutoDemoProjectileType],
    /// Autonomous shot effects in their shared resource order.
    pub weapon_effects: &'a [(String, String)],
}

/// Validates compatibility and snapshots the inputs for a new catalog entry.
pub fn begin_saved_factory_project(
    engine: &Engine,
    cockpit: StartingCockpit,
    plant: Option<ObjectHandle>,
    bytes: Arc<[u8]>,
) -> Result<SavedFactoryProject, EngineError> {
    let invalid = |message: &str| EngineError::Production(message.into());
    let project = inspect_saved_factory_project(engine, cockpit, plant, &bytes)
        .ok_or_else(|| invalid("saved project is incompatible with the player factory"))?;
    if let Some(scheme) = crate::factory_project_schemes(engine).find(|&scheme| {
        crate::factory_project_components(engine, scheme) == Some(project.records.as_slice())
    }) {
        return Ok(SavedFactoryProject::Existing(scheme));
    }
    let source = engine.services.vfs.clone().ok_or(EngineError::MissingVfs)?;
    let mission = engine
        .loaded
        .as_ref()
        .ok_or_else(|| invalid("no mission"))?;
    let production = engine
        .production
        .as_ref()
        .ok_or_else(|| invalid("no factory catalog"))?;
    Ok(SavedFactoryProject::New(SavedFactoryProjectJob {
        source,
        path: saved_factory_project_path(production.next_scheme())?,
        first: mission.object_drafts.len(),
        project,
        bytes,
        combat: engine
            .autodemo_combat
            .as_ref()
            .map(|combat| combat.prepare_reserve()),
    }))
}

fn saved_factory_project_path(scheme: usize) -> Result<NormalizedPath, EngineError> {
    normalize_engine_path(
        "live project",
        &format!("fparkan/saved-project-{scheme}.dat"),
    )
}

impl SavedFactoryProjectJob {
    /// Loads files and compiles project geometry and Control tables off-thread.
    pub fn prepare(mut self) -> Result<PreparedSavedFactoryProject, EngineError> {
        let Self {
            source,
            path,
            first,
            project,
            bytes,
            combat,
        } = &mut self;
        let invalid = |message: &str| EngineError::Production(message.into());
        let manager = AssetManager::new(CachedResourceRepository::new(source.clone()));
        let PreparedGeometry {
            assets,
            graph,
            prototypes,
        } = prepare_geometry(source, &manager, path, project, bytes.clone())?;
        let mut drafts = Vec::with_capacity(RESERVE_SLOTS);
        for index in *first..*first + RESERVE_SLOTS {
            let id = u32::try_from(index).map_err(|_| invalid("factory draft ID overflow"))?;
            drafts.push(MissionObjectDraft {
                original_id: Some(OriginalObjectId(id)),
                resource_name_raw: path.as_bytes().to_vec(),
                raw_after_resource: u32::MAX,
                identity_or_clan_raw: u32::MAX,
                raw_after_name: 0,
                unit_dat_header_flags: graph.root_unit_dat_header_flags[0],
                position: [0.0; 3],
                orientation_raw: [0.0; 3],
                scale: [1.0; 3],
                visual_ids: assets.visuals_for_object(0).to_vec(),
                properties: Vec::new(),
                unit_components: project.records.clone(),
            });
        }
        let span = graph.root_prototype_request_spans.first();
        let class =
            native_control_class_for_root(drafts[0].unit_dat_header_flags, span, &prototypes);
        let mut asset_error = None;
        let projection = build_control_device_projection_with_class(
            0,
            &drafts[0],
            &assets,
            span,
            &prototypes,
            class,
            &mut |pair| match resolve_factory2_pair_from_assets(&manager, source.as_ref(), pair) {
                Ok(pair) => pair,
                Err(error) => {
                    asset_error = Some(error);
                    Factory2PairOutcome::Unrepresentable
                }
            },
        );
        if let Some(error) = asset_error {
            return Err(invalid(&error.to_string()));
        }
        let projection =
            projection.map_err(|reason| invalid(&format!("project control table: {reason:?}")))?;
        let template = projection.into_table(None, UNSPAWNED, class);
        let controls = drafts
            .iter()
            .map(|draft| MissionControlDeviceTableState {
                original_id: draft.original_id,
                ..template.clone()
            })
            .collect();
        let profiles = crate::behavior_profile::prepare_behavior_profile_states(source, &drafts)?
            .into_iter()
            .flatten()
            .map(|profile| BehaviorProfileState {
                original_id: profile.original_id,
                handle: UNSPAWNED,
                class_flags: profile.class_flags,
                profile_entry: profile.profile_entry,
                transfer_ore_off_board_bits: profile.transfer_ore_off_board_bits,
                transfer_power_out_bits: profile.transfer_power_out_bits,
                go_speed_percent_bits: profile.go_speed_percent_bits,
            })
            .collect();
        let chassis = crate::unit_chassis::load_flags(manager.repository(), &drafts);
        let shield = crate::projectile_shield::prepare_shield_spheres(&assets, &drafts[..1])[0];
        if let Some(combat) = combat {
            for (index, draft) in (*first..).zip(&drafts) {
                combat.add_unit(source, index, draft, UNSPAWNED, &assets, 0, true);
            }
        }
        Ok(PreparedSavedFactoryProject {
            job: self,
            assets,
            drafts,
            controls,
            profiles,
            chassis,
            shield,
        })
    }
}

impl PreparedSavedFactoryProject {
    /// Model inputs shared by the factory preview and the production slots.
    pub fn preview(&self) -> (&UnitDat, Arc<[u8]>, &MissionAssets) {
        (&self.job.project, self.job.bytes.clone(), &self.assets)
    }

    /// Accesses the new slots without borrowing the live mission.
    pub fn scene(&self) -> SavedFactoryScene<'_> {
        let combat = self.job.combat.as_ref();
        SavedFactoryScene {
            first: self.job.first,
            drafts: &self.drafts,
            assets: &self.assets,
            walking: self
                .chassis
                .values()
                .any(|flags| flags.walk_chassis == Some(true)),
            projectiles: combat.map_or(&[], |combat| combat.types()),
            weapon_effects: combat.map_or(&[], |combat| combat.weapon_effects()),
        }
    }

    /// Manual weapon layout shared by all new slots.
    pub fn weapons(&self) -> crate::PlayerWeapons {
        crate::player_weapon::prepare_unit_weapons(&self.assets.object_component_controls[0])
    }

    /// Shield visuals shared by all new slots.
    pub fn shield_effects(&self) -> impl Iterator<Item = (String, String)> + '_ {
        crate::projectile_shield::shield_effects_for_components(
            &self.assets.object_component_controls[0],
        )
    }

    /// Reads a projectile prototype using the same VFS as the new slots.
    pub fn load_projectile(
        &self,
        archive: &str,
        name: &str,
    ) -> Result<crate::ProjectileAssets, String> {
        crate::projectile::load_projectile(&self.job.source, archive, name)
    }

    fn validate_registration(
        &self,
        engine: &Engine,
        cockpit: StartingCockpit,
        plant: Option<ObjectHandle>,
    ) -> Result<(), EngineError> {
        let invalid = |message: &str| EngineError::Production(message.into());
        inspect_saved_factory_project(engine, cockpit, plant, &self.job.bytes)
            .ok_or_else(|| invalid("saved project is incompatible with the player factory"))?;
        let mission = engine
            .loaded
            .as_ref()
            .ok_or_else(|| invalid("no mission"))?;
        let production = engine
            .production
            .as_ref()
            .ok_or_else(|| invalid("no factory catalog"))?;
        if mission.object_drafts.len() != self.job.first
            || saved_factory_project_path(production.next_scheme())? != self.job.path
        {
            return Err(invalid(
                "factory catalog changed while preparing the project",
            ));
        }
        Ok(())
    }

    /// Installs the compiled project if the destination still accepts it.
    pub fn register(
        self,
        engine: &mut Engine,
        cockpit: StartingCockpit,
        plant: Option<ObjectHandle>,
    ) -> Result<usize, EngineError> {
        self.register_after(engine, cockpit, plant, || Ok(()))
    }

    /// Validates the project, lets the caller install its presentation, and
    /// commits the catalog entry only if the presentation succeeded.
    pub fn register_after(
        self,
        engine: &mut Engine,
        cockpit: StartingCockpit,
        plant: Option<ObjectHandle>,
        install_presentation: impl FnOnce() -> Result<(), EngineError>,
    ) -> Result<usize, EngineError> {
        self.validate_registration(engine, cockpit, plant)?;
        install_presentation()?;
        let Self {
            job:
                SavedFactoryProjectJob {
                    source,
                    path,
                    first,
                    project,
                    bytes,
                    combat,
                },
            assets,
            drafts,
            controls,
            profiles,
            chassis,
            shield,
        } = self;
        let mission = engine.loaded.as_mut().expect("validated loaded mission");
        let production = engine.production.as_mut().expect("validated catalog");
        let mut pinned = MemoryVfs::default();
        pinned.insert(path.clone(), bytes);
        let previous = production.scheme_vfs.clone().unwrap_or(source);
        let vfs: Arc<dyn Vfs> = Arc::new(OverlayVfs::from_layers(vec![Arc::new(pinned), previous]));

        let mission_assets = &mut mission.mission_assets;
        let mut assets = assets;
        for _ in &drafts {
            mission_assets
                .object_visuals
                .push(assets.object_visuals[0].clone());
            mission_assets
                .object_component_controls
                .push(assets.object_component_controls[0].clone());
            mission_assets
                .object_component_bas
                .push(assets.object_component_bas[0].clone());
            mission.shield_spheres.push(shield);
        }
        macro_rules! merge_assets {
            ($field:ident) => {
                assets.$field.retain(|candidate| {
                    !mission_assets
                        .$field
                        .iter()
                        .any(|asset| asset.id == candidate.id)
                });
                mission_assets.$field.extend(assets.$field);
            };
        }
        merge_assets!(visuals);
        merge_assets!(models);
        merge_assets!(wears);
        merge_assets!(materials);
        merge_assets!(textures);
        mission.asset_plan = mission_assets.to_plan();
        if let Some((combat, prepared)) = engine.autodemo_combat.as_mut().zip(combat) {
            combat.install_reserve(prepared);
        }
        mission.object_drafts.extend(drafts);
        mission.unit_chassis_flags.extend(chassis);
        mission.behavior_profiles.extend(profiles);
        Ok(production.add_saved_scheme(path, first, controls, &project.records, vfs))
    }
}

fn warbot_header(header: [u8; 8]) -> bool {
    let flags = WARBOT_CLASS.to_le_bytes();
    header[..4] == 0xf0f1_u32.to_le_bytes() && header[4..] == flags
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        capture_neutral_building, clan_factory_schemes, create, deploy_mine,
        factory_project_components, factory_project_schemes, factory_saved_schemes, frame,
        load_gameplay_mission, loaded_mission_object_drafts, order_factory_design,
        restore_factory_design, starting_cockpit, EngineServices, MissionControlDeviceTableStatus,
        MissionMode, MissionRequest, MissionStartupInput,
    };
    use fparkan_vfs::DirectoryVfs;
    use fparkan_world::{handle_by_original_id, set_transform, transform_state, OriginalObjectId};

    #[test]
    #[ignore = "requires licensed corpus"]
    fn field_camp_can_order_a_saved_design_with_other_mounts() {
        field_camp_order(false);
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn field_camp_can_order_a_design_registered_after_start() {
        field_camp_order(true);
    }

    fn field_camp_order(register_live: bool) {
        let corpus = std::env::var_os("FPARKAN_CORPUS_PART1_ROOT").expect("licensed root");
        let directory = Arc::new(DirectoryVfs::new(corpus));
        let path = |p| normalize_engine_path("test project", p).unwrap();
        let source = directory
            .read(&path("UNITS/UNITS/PREBLD/14swlk.dat"))
            .unwrap();
        // Remove the second gun and its internal ammunition slot from the
        // original turret's four-child tree.
        let mut bytes = source[..8 + 12 * 112].to_vec();
        bytes[8 + 7 * 112 + 108..8 + 8 * 112].copy_from_slice(&3_u32.to_le_bytes());
        let bytes: Arc<[u8]> = bytes.into();
        let mut local = MemoryVfs::default();
        if !register_live {
            local.insert(path("UNITS/Imported.dat"), bytes.clone());
            local.insert(path("UNITS/ImportedCopy.dat"), bytes.clone());
        }
        local.insert(path("UNITS/Unknown.dat"), Arc::from(&b"truncated"[..]));
        let vfs = Arc::new(OverlayVfs::from_layers(vec![Arc::new(local), directory]));
        let mut engine = create(EngineServices::new(vfs)).unwrap();
        load_gameplay_mission(
            &mut engine,
            MissionRequest {
                key: "MISSIONS/CAMPAIGN/CAMPAIGN.00/Mission.03/data.tma".into(),
                mode: MissionMode::SingleMission,
            },
            MissionStartupInput {
                queue_time_ms: 0,
                research_creation_gate: false,
            },
            None,
        )
        .unwrap();
        frame(&mut engine, 0).unwrap();
        let cockpit = starting_cockpit(&engine).unwrap();
        let plant = handle_by_original_id(&engine.world, OriginalObjectId(7)).unwrap();
        let recent = clan_factory_schemes(&engine, cockpit).unwrap();
        let recent = recent
            .into_iter()
            .filter(|&(factory, _, _)| factory == plant)
            .map(|(_, scheme, _)| scheme)
            .collect::<Vec<_>>();
        assert_eq!(recent.len(), 2);
        assert!(restore_factory_design(&engine, cockpit, recent, &bytes).is_none());
        let saved = factory_saved_schemes(&engine, cockpit, Some(plant)).unwrap();
        let roots = loaded_mission_object_drafts(&engine).unwrap().len();
        let loose = inspect_saved_factory_project(&engine, cockpit, Some(plant), &bytes).unwrap();
        let preview = prepare_saved_factory_preview(&engine, &loose, bytes.clone()).unwrap();
        assert_eq!(preview.visuals_for_object(0).len(), loose.records.len());
        assert_eq!(loaded_mission_object_drafts(&engine).unwrap().len(), roots);
        let scheme = if register_live {
            assert!(saved.is_empty());
            let SavedFactoryProject::New(job) =
                begin_saved_factory_project(&engine, cockpit, Some(plant), bytes.clone()).unwrap()
            else {
                panic!("new assembly must prepare its own slots");
            };
            let worker = std::thread::spawn(|| job.prepare().unwrap());
            frame(&mut engine, 1).unwrap();
            let project = worker.join().unwrap();
            assert_eq!(loaded_mission_object_drafts(&engine).unwrap().len(), roots);
            assert!(factory_saved_schemes(&engine, cockpit, Some(plant))
                .unwrap()
                .is_empty());
            let SavedFactoryProject::New(rejected) =
                begin_saved_factory_project(&engine, cockpit, Some(plant), bytes.clone()).unwrap()
            else {
                panic!("unpublished assembly must still need its own slots");
            };
            let rejected = rejected.prepare().unwrap().register_after(
                &mut engine,
                cockpit,
                Some(plant),
                || Err(EngineError::Production("presentation upload failed".into())),
            );
            assert!(rejected.is_err());
            assert_eq!(loaded_mission_object_drafts(&engine).unwrap().len(), roots);
            let scheme = project.register(&mut engine, cockpit, Some(plant)).unwrap();
            let first = crate::factory_project_root(&engine, scheme).unwrap();
            assert_eq!(first, roots);
            let draft = &loaded_mission_object_drafts(&engine).unwrap()[first];
            assert!(handle_by_original_id(&engine.world, draft.original_id.unwrap()).is_none());
            assert_eq!(
                register_saved_factory_project(&mut engine, cockpit, Some(plant), bytes.clone())
                    .unwrap(),
                scheme
            );
            assert_eq!(
                loaded_mission_object_drafts(&engine).unwrap().len(),
                roots + RESERVE_SLOTS
            );
            scheme
        } else {
            assert_eq!(saved.len(), 1, "identical geometry shares the reserve");
            let (scheme, changes) =
                restore_factory_design(&engine, cockpit, saved, &bytes).unwrap();
            assert!(changes.is_empty());
            scheme
        };
        assert!(factory_project_schemes(&engine).any(|index| index == scheme));
        let expected = decode_unit_dat(&bytes).unwrap().records;
        assert_eq!(
            factory_project_components(&engine, scheme).unwrap(),
            expected
        );
        assert_eq!(
            order_factory_design(&mut engine, cockpit, Some(plant), scheme, &[], 1).unwrap(),
            5_000
        );

        // Supply the stock factory using the field camp's two neutral facilities.
        let mut pose = transform_state(&engine.world, cockpit.handle).unwrap();
        let handle = handle_by_original_id(&engine.world, OriginalObjectId(0)).unwrap();
        let state = transform_state(&engine.world, handle).unwrap();
        let mission = engine.loaded.as_ref().unwrap();
        let [a, b, c] = crate::mission_events::communicator_triangles(
            &mission.mission_assets,
            0,
            mission.object_drafts[0].unit_dat_header_flags.unwrap(),
            state,
        )
        .unwrap()[0];
        pose.position = std::array::from_fn(|axis| ((a[axis] + b[axis] + c[axis]) / 3.0).to_bits());
        set_transform(&mut engine.world, cockpit.handle, pose).unwrap();
        assert_eq!(
            capture_neutral_building(&mut engine, cockpit).unwrap(),
            Some(OriginalObjectId(0))
        );
        pose.position = [1026.08_f32, 902.706, 81.24426].map(f32::to_bits);
        set_transform(&mut engine.world, cockpit.handle, pose).unwrap();
        deploy_mine(&mut engine, cockpit).unwrap();
        pose.position = [659.4_f32, 1050.6, 80.04].map(f32::to_bits);
        set_transform(&mut engine.world, cockpit.handle, pose).unwrap();
        assert_eq!(
            capture_neutral_building(&mut engine, cockpit).unwrap(),
            Some(OriginalObjectId(9))
        );
        let robot = (1..190_100)
            .step_by(50)
            .find_map(|time| {
                let tick = frame(&mut engine, time).unwrap();
                assert!(
                    tick.production_failure.is_none(),
                    "{:?}",
                    tick.production_failure
                );
                tick.produced_unit
            })
            .expect("the factory released the saved assembly");
        let draft = &loaded_mission_object_drafts(&engine).unwrap()[robot.object_index];
        assert_eq!(draft.unit_components, expected);
        assert_eq!(
            crate::loaded_mission_assets(&engine)
                .unwrap()
                .visuals_for_object(robot.object_index),
            preview.visuals_for_object(0),
        );
        assert!(crate::loaded_mission_control_device_tables(&engine)
            .unwrap()
            .iter()
            .any(|table| table.handle == robot.handle
                && matches!(table.status, MissionControlDeviceTableStatus::Available(_))));
        if register_live {
            let weapons = crate::prepared_warbot_weapons(&engine)
                .find(|(index, _)| *index == robot.object_index)
                .unwrap()
                .1;
            assert_eq!(weapons.weapons().len(), 1);
            assert!(engine
                .autodemo_combat
                .as_ref()
                .and_then(|combat| combat.poses_for_collision(robot.object_index))
                .is_some());
        }
    }
}

pub(super) fn prepare<R: ResourceRepository>(
    vfs: Arc<dyn Vfs>,
    manager: &AssetManager<R>,
    mission: &MissionDocument,
    existing: &[NormalizedPath],
) -> (Arc<dyn Vfs>, Vec<NormalizedPath>) {
    let directory =
        normalize_engine_path("saved projects", "UNITS").expect("static project directory");
    let files = match vfs.list_files(&directory) {
        Ok(files) => files,
        Err(VfsError::NotFound(_)) => return (vfs, Vec::new()),
        Err(error) => {
            eprintln!("factory_project_directory_unavailable {error}");
            return (vfs, Vec::new());
        }
    };
    let mut files = files
        .into_iter()
        .filter(|path| {
            path.as_str()
                .rsplit_once('/')
                .is_some_and(|(_, name)| is_saved_factory_project_name(name))
                && !existing.contains(path)
        })
        .peekable();
    if files.peek().is_none() {
        return (vfs, Vec::new());
    }
    let Some(owner) = mission_player(mission) else {
        return (vfs, Vec::new());
    };
    let Ok(research) = load_technology_table(vfs.as_ref(), mission, owner) else {
        return (vfs, Vec::new());
    };
    let mut shapes = existing
        .iter()
        .filter_map(|path| decode_unit_dat(&vfs.read(path).ok()?).ok())
        .collect::<Vec<_>>();
    let mut snapshot = MemoryVfs::default();
    let mut projects = Vec::new();
    for path in files {
        let Ok(bytes) = vfs.read(&path) else { continue };
        let Ok(project) = decode_unit_dat(&bytes) else {
            continue;
        };
        // A part may become known during the mission. The designer checks
        // actual research again when it lists the file.
        if !warbot_header(project.header_opaque)
            || component_tree_cost(
                &project.records,
                &research,
                |_| true,
                crate::world3d::component_cost,
            )
            .is_err()
            || shapes.iter().any(|base| {
                base.header_opaque == project.header_opaque
                    && restore_mounts(&base.records, &project.records).is_some()
            })
        {
            continue;
        }
        if let Err(error) = prepare_geometry(&vfs, manager, &path, &project, bytes.clone()) {
            eprintln!(
                "factory_project_geometry_unavailable path={} {error}",
                path.as_str()
            );
            continue;
        }
        snapshot.insert(path.clone(), bytes);
        projects.push(path);
        shapes.push(project);
    }
    if projects.is_empty() {
        (vfs, projects)
    } else {
        (
            Arc::new(OverlayVfs::from_layers(vec![Arc::new(snapshot), vfs])),
            projects,
        )
    }
}

struct PreparedGeometry {
    assets: MissionAssets,
    graph: PrototypeGraph,
    prototypes: Vec<EffectivePrototype>,
}

fn prepare_geometry<R: ResourceRepository>(
    vfs: &Arc<dyn Vfs>,
    manager: &AssetManager<R>,
    path: &NormalizedPath,
    project: &UnitDat,
    bytes: Arc<[u8]>,
) -> Result<PreparedGeometry, EngineError> {
    let invalid = |message: &str| EngineError::Production(message.into());
    let mut candidate = MemoryVfs::default();
    candidate.insert(path.clone(), bytes);
    let source = OverlayVfs::from_layers(vec![Arc::new(candidate), vfs.clone()]);
    let (mut graph, prototypes, mut report) = build_prototype_graph_report(
        manager.repository(),
        &source,
        &[resource_name(path.as_bytes())],
    );
    extend_graph_report_with_visual_dependencies(
        manager.repository(),
        &mut report,
        &mut graph,
        &prototypes,
    );
    if !report.is_success() {
        return Err(EngineError::PrototypeGraph {
            failures: report.failures,
        });
    }
    if graph.root_unit_components.first() != Some(&project.records) {
        return Err(invalid("project preview records do not match Unit DAT"));
    }
    let assets = manager
        .prepare_mission_assets(&graph.root_prototype_request_spans, &prototypes)
        .map_err(|source| EngineError::AssetPreparation {
            mission: path.as_str().into(),
            source,
        })?;
    let tree = unit_component_tree(&project.records)
        .map_err(|error| EngineError::Production(error.to_string()))?;
    let model_nodes = assets
        .visuals_for_object(0)
        .iter()
        .map(|id| {
            assets
                .visual_by_id(*id)
                .map(|visual| (visual.source_type, visual.model_nodes))
        })
        .collect::<Vec<_>>();
    let mounts_available = model_nodes.len() == project.records.len()
        && matches!(model_nodes.first(), Some(Some((_, nodes))) if *nodes != 0)
        && model_nodes
            .iter()
            .enumerate()
            .skip(1)
            .all(|(index, visual)| {
                let Some((kind, nodes)) = visual else {
                    return false;
                };
                if *kind != Some(PROTOTYPE_TYPE_EXTO) {
                    return true;
                }
                let Some(parent) = tree[index].parent_index else {
                    return false;
                };
                let Some((parent_kind, parent_nodes)) = model_nodes[parent] else {
                    return false;
                };
                *nodes != 0
                    && (parent == 0 || parent_kind == Some(PROTOTYPE_TYPE_EXTO))
                    && usize::try_from(project.records[index].parent_or_link)
                        .is_ok_and(|socket| socket < parent_nodes)
            });
    if !mounts_available {
        return Err(invalid("project has an unavailable model mount"));
    }
    Ok(PreparedGeometry {
        assets,
        graph,
        prototypes,
    })
}
