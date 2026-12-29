//! Prepare and populate the shared projectile body and trail draw pools.

use super::{
    append_static_preview_component, cross3, fixed_effect_field, normalize3, projectile_sound,
    projectile_trail, shot_sound, static_preview_component_materials, static_preview_wear_rows,
    world3d_system, EffectMaterials, MaterialAnimationBinding, ModelMaterialStyle,
    StaticPreviewScene, VulkanStaticMaterial,
};
use fparkan_assets::{
    load_resource_entry_bytes_from_root, PreparedControlEffectRow, PreparedControlEffectSection,
};
use fparkan_fx::{ambient_sound::Op2SoundCommand, decode_fxid, FxDocument};
use fparkan_render::LegacyIron3dEulerTransform;
use fparkan_render_vulkan::{
    project_msh_to_static_mesh_in_world_space_with_node_fallback_poses, VulkanStaticMesh,
    VulkanStaticVertex,
};
use fparkan_runtime::{
    autonomous_projectile_effect_samples, load_player_projectile, Engine, PlayerProjectile,
    ProjectileAssets,
};
use fparkan_world::ObjectHandle;
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    path::Path,
};

pub(super) struct ProjectileDraw {
    pub(super) speed: f32,
    pub(super) lifetime_ms: u32,
    pub(super) volume: Option<f32>,
    pub(super) sight_convergence: bool,
    pub(super) launch_sounds: Vec<Op2SoundCommand>,
    pub(super) engine_sounds: Vec<projectile_sound::EngineSound>,
    pub(super) local_vertices: Vec<VulkanStaticVertex>,
    pub(super) instances: Vec<ProjectileDrawSlot>,
}

pub(super) struct ProjectileDrawSlot {
    pub(super) flight: Option<PlayerProjectile>,
    // Body and trail pools can have different owners on an impact/release frame.
    autonomous_flight_id: Option<u64>,
    autonomous_trail_id: Option<u64>,
    pub(super) sound_born_ms: Option<u32>,
    pub(super) shooter: Option<ObjectHandle>,
    pub(super) vertex_start: usize,
    pub(super) draw_ranges: Range<usize>,
    pub(super) trails: Vec<projectile_trail::ProjectileTrail>,
    pub(super) trail_segment: Option<[[f32; 3]; 2]>,
}

pub(super) enum ProjectilePreparationError {
    Geometry(String),
    Effect(String),
}

impl From<String> for ProjectilePreparationError {
    fn from(error: String) -> Self {
        Self::Geometry(error)
    }
}

impl From<&str> for ProjectilePreparationError {
    fn from(error: &str) -> Self {
        Self::Geometry(error.into())
    }
}

pub(super) type ProjectileLoader<'a> = dyn Fn(&str, &str) -> Result<ProjectileAssets, String> + 'a;

#[allow(clippy::too_many_arguments)]
pub(super) fn prepare_player_draws(
    root: &Path,
    load_projectile: &ProjectileLoader<'_>,
    weapons_by_object: impl IntoIterator<Item = (usize, fparkan_runtime::PlayerWeapons)>,
    first_pool: usize,
    mesh: &mut VulkanStaticMesh,
    materials: &mut Vec<VulkanStaticMaterial>,
    animations: &mut Vec<MaterialAnimationBinding>,
    wear_requests: &mut Vec<world3d_system::WearRequest>,
    effect_materials: &mut EffectMaterials,
) -> Result<
    (
        HashMap<usize, super::PlayerWeaponLayout>,
        Vec<Option<ProjectileDraw>>,
    ),
    String,
> {
    let mut pools = Vec::<(String, String, Vec<u32>)>::new();
    let mut layouts = HashMap::new();
    let mut projectile_draws = Vec::new();
    for (index, weapons) in weapons_by_object {
        let slots = weapons
            .weapons()
            .iter()
            .map(|weapon| {
                let pool = pools
                    .iter()
                    .position(|(archive, name, _)| {
                        archive.eq_ignore_ascii_case(&weapon.projectile_archive)
                            && name.eq_ignore_ascii_case(&weapon.projectile)
                    })
                    .unwrap_or_else(|| {
                        pools.push((
                            weapon.projectile_archive.clone(),
                            weapon.projectile.clone(),
                            Vec::new(),
                        ));
                        pools.len() - 1
                    });
                pools[pool].2.push(weapon.interval_ms());
                let sound = weapon
                    .effect
                    .as_ref()
                    .and_then(|(archive, name)| shot_sound::load(root, archive, name));
                (first_pool + pool, sound)
            })
            .collect();
        layouts.insert(index, super::PlayerWeaponLayout { weapons, slots });
    }
    for (archive, name, intervals) in pools {
        let capacity = |lifetime: u32| {
            intervals.iter().fold(0_u32, |total, &interval| {
                total.saturating_add(lifetime.div_ceil(interval))
            })
        };
        let draw = match prepare_projectile_draw_into(
            root,
            load_projectile,
            &archive,
            &name,
            capacity,
            mesh,
            materials,
            animations,
            wear_requests,
            effect_materials,
        ) {
            Ok(draw @ Some(_)) => draw,
            Ok(None) => {
                eprintln!("sim_coverage player_projectile_visual_stub=1 projectile={name} (effect-only body)");
                None
            }
            Err(ProjectilePreparationError::Effect(error)) => return Err(error),
            Err(ProjectilePreparationError::Geometry(error)) => {
                eprintln!(
                    "sim_coverage player_projectile_layout_stub=1 projectile={name} reason={error}"
                );
                None
            }
        };
        projectile_draws.push(draw);
    }
    Ok((layouts, projectile_draws))
}

pub(super) fn prepare_projectile_draw(
    root: &Path,
    engine: &Engine,
    archive: &str,
    name: &str,
    capacity: impl FnOnce(u32) -> u32,
    preview: &mut StaticPreviewScene,
    trail_materials: &mut EffectMaterials,
) -> Result<Option<ProjectileDraw>, ProjectilePreparationError> {
    prepare_projectile_draw_into(
        root,
        &|archive, name| load_player_projectile(engine, archive, name),
        archive,
        name,
        capacity,
        &mut preview.mesh,
        &mut preview.materials,
        &mut preview.material_animations,
        &mut preview.wear_requests,
        trail_materials,
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn prepare_projectile_draw_into(
    root: &Path,
    load_projectile: &ProjectileLoader<'_>,
    archive: &str,
    name: &str,
    capacity: impl FnOnce(u32) -> u32,
    mesh: &mut VulkanStaticMesh,
    materials: &mut Vec<VulkanStaticMaterial>,
    material_animations: &mut Vec<MaterialAnimationBinding>,
    wear_requests: &mut Vec<world3d_system::WearRequest>,
    trail_materials: &mut EffectMaterials,
) -> Result<Option<ProjectileDraw>, ProjectilePreparationError> {
    let projectile = load_projectile(archive, name)?;
    let assets = &projectile.assets;
    let [id] = assets.visuals_for_object(0) else {
        return Err("projectile has no single visual".into());
    };
    let visual = assets
        .visual_by_id(*id)
        .ok_or("projectile visual unavailable")?;
    let geometry = if let Some(model) = visual.model_id.and_then(|id| assets.model_by_id(id)) {
        project_msh_to_static_mesh_in_world_space_with_node_fallback_poses(
            &model.validated,
            LegacyIron3dEulerTransform {
                translation: [0.0; 3],
                orientation_radians: [0.0; 3],
            },
            [1.0; 3],
        )
        .map_err(|error| error.to_string())?
    } else {
        VulkanStaticMesh {
            vertices: Vec::new(),
            indices: Vec::new(),
            draw_ranges: Vec::new(),
        }
    };
    let effects = initial_effects(root, &projectile, name);
    let layers = projectile_trail::prepare(&effects, name, materials, trail_materials)
        .map_err(ProjectilePreparationError::Effect)?;
    if geometry.draw_ranges.is_empty() && layers.is_empty() {
        return Ok(None);
    }
    // The wear set of the projectile type, a material manager of its own.
    // The original loads a manager per projectile instance (AniMesh, on
    // each shot) and releases it with the instance; the port prepares a
    // type once, so the creations are the same and the reference counts
    // are not. The wear is followed by this type's effect sets in the same manager.
    let wear_rows = static_preview_wear_rows(assets, visual)?;
    if wear_rows.is_empty() && !layers.is_empty() {
        return Err(ProjectilePreparationError::Effect(format!(
            "Effect.dll RVA 0x6400: projectile {archive}/{name} has a trail but no WEAR"
        )));
    }
    if !wear_rows.is_empty() {
        let manager = wear_requests
            .iter()
            .filter(|request| matches!(request.manager, world3d_system::WearManager::Projectile(_)))
            .count();
        wear_requests.push(world3d_system::WearRequest::new(
            world3d_system::WearManager::Projectile(manager),
            wear_rows,
            Vec::new(),
            Vec::new(),
        ));
        if let Some(control) = projectile.assets.object_component_controls[0][0].as_ref() {
            super::effect_wears::EffectWearBuilder::new(root)
                .component(
                    control,
                    world3d_system::WearManager::Projectile(manager),
                    &mut super::effect_wears::FxMaterialList::default(),
                    wear_requests,
                )
                .map_err(ProjectilePreparationError::Effect)?;
        }
    }
    let selector_remap = static_preview_component_materials(
        assets,
        visual,
        &geometry,
        None,
        materials,
        material_animations,
        ModelMaterialStyle::Scene,
    )?;
    let capacity = capacity(projectile.lifetime_ms).min(128);
    let mut instances = Vec::new();
    for _ in 0..capacity {
        let vertex_start = mesh.vertices.len();
        let range_start = mesh.draw_ranges.len();
        append_static_preview_component(
            mesh,
            geometry.clone(),
            &selector_remap,
            Some(material_animations),
        )?;
        let draw_ranges = range_start..mesh.draw_ranges.len();
        let trails = layers
            .iter()
            .map(|&layer| projectile_trail::ProjectileTrail::allocate(mesh, layer))
            .collect::<Result<_, _>>()?;
        instances.push(ProjectileDrawSlot {
            flight: None,
            autonomous_flight_id: None,
            autonomous_trail_id: None,
            sound_born_ms: None,
            shooter: None,
            vertex_start,
            draw_ranges,
            trails,
            trail_segment: None,
        });
    }
    Ok(Some(ProjectileDraw {
        speed: projectile.speed,
        lifetime_ms: projectile.lifetime_ms,
        volume: projectile.volume,
        sight_convergence: projectile.sight_convergence,
        launch_sounds: shot_sound::projectile_launch(effects.iter().map(|effect| &effect.document)),
        engine_sounds: projectile_sound::prepare(&projectile, &effects),
        local_vertices: geometry.vertices,
        instances,
    }))
}

pub(super) struct ProjectileEffect<'a> {
    pub(super) row: &'a PreparedControlEffectRow,
    pub(super) resource: String,
    pub(super) document: FxDocument,
}

pub(super) fn initial_effects<'a>(
    root: &Path,
    projectile: &'a ProjectileAssets,
    name: &str,
) -> Vec<ProjectileEffect<'a>> {
    let Some(control) = projectile.assets.object_component_controls[0][0].as_ref() else {
        return Vec::new();
    };
    let PreparedControlEffectSection::Parsed(rows) = &control.effect_section else {
        return Vec::new();
    };
    rows.iter()
        .filter(|row| {
            row.opcode == 4
                && Some(row.table_index) == control.initial_effect_group
                && row.raw_condition == [0; 3]
        })
        .filter_map(|row| {
            let archive = fixed_effect_field(&row.resource.archive);
            let fx = fixed_effect_field(&row.resource.name);
            let effect = load_resource_entry_bytes_from_root(root, &archive, &fx)
                .map_err(|error| error.to_string())
                .and_then(|bytes| decode_fxid(bytes).map_err(|error| error.to_string()));
            match effect {
                Ok(document) => Some(ProjectileEffect {
                    row,
                    resource: format!("{archive}/{fx}"),
                    document,
                }),
                Err(_) => {
                    eprintln!("sim_coverage projectile_trail_resource_stub=1 projectile={name} effect={archive}/{fx}");
                    None
                }
            }
        })
        .collect()
}

pub(super) fn flight_basis(forward: [f32; 3]) -> [[f32; 3]; 3] {
    let right = normalize3(cross3(forward, [0.0, 0.0, 1.0])).unwrap_or([1.0, 0.0, 0.0]);
    [right, forward, cross3(right, forward)]
}

pub(super) fn sample_autonomous(draws: &mut [Option<ProjectileDraw>], engine: &Engine) {
    sample_autonomous_effects(draws, autonomous_projectile_effect_samples(engine));
}

fn sample_autonomous_effects(
    draws: &mut [Option<ProjectileDraw>],
    samples: impl IntoIterator<Item = (u64, usize, Option<PlayerProjectile>, Option<[[f32; 3]; 2]>)>,
) {
    let samples: Vec<_> = samples.into_iter().collect();
    // Select in source order before retaining old slots. Active segments precede
    // finished ones, including when a finished flight owned the slot last tick.
    let mut flights = HashSet::new();
    let mut trails = HashSet::new();
    let mut counts = vec![(0, 0); draws.len()];
    for &(id, slot, flight, segment) in &samples {
        let Some(draw) = draws.get(slot).and_then(Option::as_ref) else {
            continue;
        };
        let (flight_count, trail_count) = &mut counts[slot];
        if flight.is_some() && *flight_count < draw.instances.len() {
            flights.insert(id);
            *flight_count += 1;
        }
        if segment.is_some() && *trail_count < draw.instances.len() {
            trails.insert(id);
            *trail_count += 1;
        }
    }
    for instance in draws
        .iter_mut()
        .flatten()
        .flat_map(|draw| &mut draw.instances)
    {
        instance.flight = None;
        instance.trail_segment = None;
        if instance
            .autonomous_flight_id
            .is_some_and(|id| !flights.contains(&id))
        {
            instance.autonomous_flight_id = None;
        }
        if instance
            .autonomous_trail_id
            .is_some_and(|id| !trails.contains(&id))
        {
            instance.autonomous_trail_id = None;
        }
    }
    for (id, slot, flight, segment) in samples {
        if let Some(draw) = draws.get_mut(slot).and_then(Option::as_mut) {
            if let Some(flight) = flight.filter(|_| flights.contains(&id)) {
                let index = draw
                    .instances
                    .iter()
                    .position(|instance| instance.autonomous_flight_id == Some(id))
                    .or_else(|| {
                        draw.instances
                            .iter()
                            .position(|instance| instance.autonomous_flight_id.is_none())
                    });
                if let Some(index) = index {
                    let instance = &mut draw.instances[index];
                    instance.autonomous_flight_id = Some(id);
                    instance.flight = Some(flight);
                }
            }
            if let Some(segment) = segment.filter(|_| trails.contains(&id)) {
                let index = draw
                    .instances
                    .iter()
                    .position(|instance| instance.autonomous_trail_id == Some(id))
                    .or_else(|| {
                        draw.instances
                            .iter()
                            .position(|instance| instance.autonomous_trail_id.is_none())
                    });
                if let Some(index) = index {
                    let instance = &mut draw.instances[index];
                    instance.autonomous_trail_id = Some(id);
                    instance.trail_segment = Some(segment);
                }
            }
        }
    }
}

#[test]
#[ignore = "requires GOG data (FPARKAN_GOG_ROOT)"]
fn s4e_gog_projectile_trail_without_wear_is_error() {
    use fparkan_runtime::{create, EngineServices};
    use fparkan_vfs::DirectoryVfs;
    use std::{path::PathBuf, sync::Arc};
    let root = PathBuf::from(std::env::var_os("FPARKAN_GOG_ROOT").expect("FPARKAN_GOG_ROOT"));
    let engine = create(EngineServices::new(Arc::new(DirectoryVfs::new(&root)))).unwrap();
    let result = prepare_projectile_draw_into(
        &root,
        &|archive, name| {
            let mut projectile = load_player_projectile(&engine, archive, name)?;
            // Remove the wear from the prepared visual only; the GOG data
            // and its trail control remain intact.
            projectile.assets.visuals[0].wear_id = None;
            Ok(projectile)
        },
        "objects.rlb",
        "bl_m_01",
        |_| 1,
        &mut VulkanStaticMesh {
            vertices: vec![],
            indices: vec![],
            draw_ranges: vec![],
        },
        &mut Vec::new(),
        &mut Vec::new(),
        &mut Vec::new(),
        &mut EffectMaterials::new(&root),
    );
    match result {
        Err(ProjectilePreparationError::Effect(error)) => {
            assert!(error.contains("0x6400"));
            assert!(error.contains("bl_m_01"));
        }
        _ => panic!("expected explicit effect error for missing wear of bl_m_01"),
    }
}

#[cfg(test)]
mod identity_tests {
    use super::*;

    fn draw() -> ProjectileDraw {
        ProjectileDraw {
            speed: 10.0,
            lifetime_ms: 1000,
            volume: None,
            sight_convergence: false,
            launch_sounds: Vec::new(),
            engine_sounds: Vec::new(),
            local_vertices: Vec::new(),
            instances: (0..3)
                .map(|_| ProjectileDrawSlot {
                    flight: None,
                    autonomous_flight_id: None,
                    autonomous_trail_id: None,
                    sound_born_ms: None,
                    shooter: None,
                    vertex_start: 0,
                    draw_ranges: 0..0,
                    trails: Vec::new(),
                    trail_segment: None,
                })
                .collect(),
        }
    }

    #[test]
    fn autonomous_slots_follow_ids_through_reorder_finish_and_reuse() {
        let pose = PlayerProjectile::new([0.0; 3], [0.0, 1.0, 0.0], 10.0, 1000, 0)
            .expect("valid projectile");
        let segment = [[0.0; 3], [0.0, 1.0, 0.0]];
        let mut draws = [Some(draw())];
        sample_autonomous_effects(
            &mut draws,
            [(7, 0, Some(pose), None), (8, 0, Some(pose), None)],
        );
        let slots = |draws: &[Option<ProjectileDraw>]| {
            draws[0]
                .as_ref()
                .unwrap()
                .instances
                .iter()
                .map(|slot| {
                    (
                        slot.autonomous_flight_id,
                        slot.autonomous_trail_id,
                        slot.flight.is_some(),
                        slot.trail_segment,
                    )
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            slots(&draws),
            [
                (Some(7), None, true, None),
                (Some(8), None, true, None),
                (None, None, false, None)
            ]
        );
        // Equal positions cannot identify a flight. Reordering preserves each slot.
        sample_autonomous_effects(
            &mut draws,
            [
                (8, 0, Some(pose), Some(segment)),
                (9, 0, Some(pose), None),
                (7, 0, None, Some(segment)),
            ],
        );
        assert_eq!(
            slots(&draws),
            [
                (Some(9), Some(8), true, Some(segment)),
                (Some(8), Some(7), true, Some(segment)),
                (None, None, false, None),
            ]
        );
        sample_autonomous_effects(
            &mut draws,
            [(9, 0, Some(pose), Some(segment)), (10, 0, Some(pose), None)],
        );
        assert_eq!(
            slots(&draws),
            [
                (Some(9), Some(9), true, Some(segment)),
                (Some(10), None, true, None),
                (None, None, false, None),
            ]
        );
        sample_autonomous_effects(&mut draws, []);
        assert_eq!(slots(&draws), [(None, None, false, None); 3]);
    }

    #[test]
    fn active_trail_precedes_finished_trail_in_a_full_pool() {
        let pose = PlayerProjectile::new([0.0; 3], [0.0, 1.0, 0.0], 10.0, 100, 0)
            .expect("valid projectile");
        let a = [[0.0; 3], [0.0, 1.0, 0.0]];
        let b = [[0.0, 1.0, 0.0], [0.0, 2.0, 0.0]];
        let mut draw = draw();
        draw.instances.truncate(1);
        let mut draws = [Some(draw)];
        sample_autonomous_effects(
            &mut draws,
            [(7, 0, Some(pose), Some(a)), (8, 0, Some(pose), None)],
        );
        let slot = &draws[0].as_ref().unwrap().instances[0];
        assert_eq!(slot.autonomous_flight_id, Some(7));
        assert_eq!(slot.autonomous_trail_id, Some(7));
        assert_eq!(slot.trail_segment, Some(a));

        // The active segment is emitted before the finished segment. A's
        // previous reservation must not evict B from the one-slot pool.
        sample_autonomous_effects(
            &mut draws,
            [(8, 0, Some(pose), Some(b)), (7, 0, None, Some(a))],
        );
        let slot = &draws[0].as_ref().unwrap().instances[0];
        assert_eq!(slot.autonomous_flight_id, Some(8));
        assert_eq!(slot.autonomous_trail_id, Some(8));
        assert_eq!(slot.trail_segment, Some(b));
    }
}
