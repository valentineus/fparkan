//! Live contacts for the satellite map.

mod markers;
#[cfg(test)]
mod oracle_tests;

use crate::{Engine, MissionObjectDraft, StartingCockpit};
use fparkan_render::LegacyIron3dEulerTransform;
use fparkan_world::{
    handle_by_original_id, identity_metadata, registration_sequence, transform_state, ObjectHandle,
    TransformState,
};

pub(super) const OWN_TINT: [u8; 3] = [128, 128, 255];

/// The original icon crop and position within the 256-pixel satellite image.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BuildingContact {
    pub pixel: [i32; 2],
    pub icon_origin: [u32; 2],
    pub tint: [u8; 3],
}

/// The original mark for a moving unit within the satellite image.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UnitContact {
    pub pixel: [i32; 2],
    pub cross: bool,
    pub tint: [u8; 3],
    pub heading: Option<UnitHeading>,
    pub route: Vec<[i32; 2]>,
}

/// The selected vehicle or unboarded hero's outline and heading stroke.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct UnitHeading {
    pub tip_offset: [i32; 2],
    pub selected: bool,
}

/// Width of the original landscape square used by the map projection.
pub fn landscape_extent(engine: &Engine) -> Option<f32> {
    let source = engine.loaded.as_ref()?.terrain.source_mesh()?;
    let extent = source
        .positions
        .iter()
        .map(|position| position[0])
        .reduce(f32::max)?;
    (extent.is_finite() && extent > 0.0).then_some(extent)
}

/// Picks a live unit within 40 world units or a building within 80, in registry order.
pub fn pick_contact(
    engine: &Engine,
    cockpit: StartingCockpit,
    [x, y]: [f32; 2],
) -> Option<ObjectHandle> {
    let extent = landscape_extent(engine)?;
    visible_contacts(engine, cockpit, extent, |_, class| {
        let unit = unit_class(class);
        (unit || icon_origin(class).is_some()).then_some(unit)
    })
    .filter_map(|(_, handle, pose, _, unit)| {
        let [u, v, _] = pose.position.map(f32::from_bits);
        let limit = if unit { 40.0 } else { 80.0 };
        let distance = f64::from(u - x).hypot(f64::from(v - y));
        (distance < limit).then_some(())?;
        let sequence = registration_sequence(&engine.world, handle).ok()??;
        Some((!unit, sequence, handle))
    })
    .min_by_key(|&(building, sequence, _)| contact_priority(building, sequence))
    .map(|(_, _, handle)| handle)
}

// Units append to their registry; buildings prepend to theirs.
fn contact_priority(building: bool, sequence: u64) -> (bool, u64) {
    (building, if building { !sequence } else { sequence })
}

/// iron3d.dll RVA 0x349b0, partial. Building marks for the player's clan and radar contacts.
pub fn visible_buildings(
    engine: &Engine,
    cockpit: StartingCockpit,
    extent: f32,
    selected: Option<ObjectHandle>,
) -> impl Iterator<Item = BuildingContact> + '_ {
    let selected = selected.filter(|&target| {
        identity_metadata(&engine.world, target)
            .ok()
            .and_then(|identity| identity.owner_id)
            .is_some_and(|owner| {
                identity_metadata(&engine.world, cockpit.handle)
                    .is_ok_and(|identity| identity.owner_id == Some(owner))
            })
    });
    visible_contacts(engine, cockpit, extent, |_, class| icon_origin(class)).map(
        move |(pixel, handle, _, tint, icon_origin)| BuildingContact {
            pixel,
            icon_origin,
            tint: if Some(handle) == selected {
                [255; 3]
            } else {
                tint
            },
        },
    )
}

/// iron3d.dll RVA 0x77ae0, partial. Unit marks for the player's clan and radar contacts.
pub fn visible_units(
    engine: &Engine,
    cockpit: StartingCockpit,
    extent: f32,
    selected: Option<ObjectHandle>,
) -> impl Iterator<Item = UnitContact> + '_ {
    let boarded = crate::player_vehicle(engine).map(|vehicle| vehicle.handle);
    let selected = selected.or(boarded);
    let patrol = engine
        .loaded
        .as_ref()
        .and_then(|mission| mission.unit_patrol.as_ref());
    visible_contacts(engine, cockpit, extent, move |draft, class| {
        if !unit_class(class) {
            return None;
        }
        // iron3d+0x77f33 reads Behavior property 0x207 (ChassisType).
        let flags = engine
            .loaded
            .as_ref()?
            .unit_chassis_flags
            .get(&draft.original_id?.0)?;
        Some((
            class == crate::HERO_UNIT_CLASS,
            flags.chassis_type == Some(1),
        ))
    })
    .map(move |(pixel, handle, pose, tint, (hero, cross))| {
        let selected = selected == Some(handle);
        UnitContact {
            pixel,
            cross,
            tint,
            heading: if hero || selected {
                unit_heading(pose, cross, selected)
            } else {
                None
            },
            route: patrol.filter(|_| selected).map_or_else(Vec::new, |patrol| {
                patrol
                    .satellite_route(handle)
                    .into_iter()
                    .filter_map(|xy| project(xy, extent))
                    .collect()
            }),
        }
    })
}

/// iron3d.dll RVA 0x753e0, partial. Only the horizontal direction is consumed here.
fn unit_heading(pose: TransformState, cross: bool, selected: bool) -> Option<UnitHeading> {
    // iron3d+0x753e0 takes the second column of the unit's world transform.
    let basis = LegacyIron3dEulerTransform {
        translation: [0.0; 3],
        orientation_radians: pose.orientation.map(f32::from_bits),
    }
    .try_row_major()?;
    // iron3d+0x77ae0 scales forward XY by the glyph width and inverts Y.
    let length = f64::from(if cross { 4 } else { 3 }) * f64::from(1.8_f32);
    let tip_offset =
        [basis[1], -basis[5]].map(|axis| (f64::from(axis) * length).round_ties_even() as i32);
    Some(UnitHeading {
        tip_offset,
        selected,
    })
}

/// iron3d.dll RVA 0x7ea80, partial. Owner check followed by clan visibility.
fn visible_contacts<'a, T>(
    engine: &'a Engine,
    cockpit: StartingCockpit,
    extent: f32,
    marker: impl Fn(&MissionObjectDraft, u32) -> Option<T> + Copy + 'a,
) -> impl Iterator<Item = ([i32; 2], ObjectHandle, TransformState, [u8; 3], T)> + 'a {
    let owner = identity_metadata(&engine.world, cockpit.handle)
        .ok()
        .and_then(|identity| identity.owner_id);
    engine.loaded.iter().flat_map(move |mission| {
        mission.object_drafts.iter().filter_map(move |draft| {
            let owner = owner?;
            let class = draft.unit_dat_header_flags?;
            let marker = marker(draft, class)?;
            let handle = handle_by_original_id(&engine.world, draft.original_id?)?;
            let clan = identity_metadata(&engine.world, handle).ok()?.owner_id?;
            registration_sequence(&engine.world, handle).ok()??;
            if mission
                .boarding
                .is_some_and(|boarding| boarding.hero.handle == handle)
            {
                return None;
            }
            let tint = if clan == owner {
                OWN_TINT
            } else {
                if !mission.radar.contains(owner, handle) {
                    return None;
                }
                let observer = mission.mission.clans.get(usize::from(owner.0))?;
                let target = mission.mission.clans.get(usize::from(clan.0))?;
                let relation = target
                    .relations
                    .iter()
                    .find(|entry| entry.other_clan_name.raw == observer.name.raw)
                    .map(|entry| entry.relation_value);
                // iron3d+0x77ae0 skips dormant hostile units, except the spatial clan.
                if unit_class(class)
                    && target.mode != 0
                    && relation == Some(0)
                    && mission
                        .unit_patrol
                        .as_ref()
                        .is_some_and(|patrol| patrol.is_shut_down(handle))
                {
                    return None;
                }
                clan_tint(owner, clan, target.mode, relation)
            };
            // Both native contact renderers reject Control's 0xfffe sentinel
            // even while the object is still registered as a ruin.
            if mission
                .control_device_tables
                .iter()
                .any(|table| table.handle == handle && table.node_provider_depletion_marked)
            {
                return None;
            }
            let pose = transform_state(&engine.world, handle).ok()?;
            let [world_x, world_y, _] = pose.position.map(f32::from_bits);
            Some((
                project([world_x, world_y], extent)?,
                handle,
                pose,
                tint,
                marker,
            ))
        })
    })
}

fn unit_class(class: u32) -> bool {
    class & crate::autodemo::MOBILE_UNIT != 0 || class == crate::projectile::ANIMAL_UNIT_CLASS
}

pub(super) fn clan_tint(
    observer: fparkan_world::OwnerId,
    target: fparkan_world::OwnerId,
    mode: u32,
    relation: Option<i32>,
) -> [u8; 3] {
    // The mission snapshot supplies a fixed answer for this observer.
    // Missing rows keep the existing unmatched-relation color.
    let argb = markers::contact_color(observer.0.into(), target.0.into(), mode, &mut |_| {
        relation.unwrap_or(-1)
    });
    let [_, r, g, b] = argb.to_be_bytes();
    [r, g, b]
}

/// iron3d.dll RVA 0x65370, partial. Origins of the 24x24 contact tiles.
fn icon_origin(class: u32) -> Option<[u32; 2]> {
    const X: [u32; 10] = [0, 24, 48, 72, 96, 120, 144, 48, 168, 216];
    let x = *X.get(markers::building_icon(class) as usize)?;
    // The recorded warehouse and laboratory tiles share X. The other
    // classes retain the previous row until their crops are established.
    let y = if class == 0x8000_0008 { 0 } else { 24 };
    Some([x, y])
}

/// Projects world XY onto the original 256-pixel map, including the inverted Y axis.
pub fn project([x, y]: [f32; 2], extent: f32) -> Option<[i32; 2]> {
    if !x.is_finite() || !y.is_finite() || !extent.is_finite() || extent <= 0.0 {
        return None;
    }
    // iron3d.dll 0x34a57 and 0x34a6f round Y then X before calling 0x745f0.
    let y = fparkan_x87::fistp64(fparkan_x87::fld32(y)) as i32;
    let x = fparkan_x87::fistp64(fparkan_x87::fld32(x)) as i32;
    // The contact layer is local to the 256x256 interior in either layout.
    let mut pixel = [0; 2];
    fparkan_x87::iron3d::project_map([x, y], extent, 0, [[-5, 261]; 2], &mut pixel);
    Some(pixel)
}

#[cfg(test)]
mod tests {
    use super::{icon_origin, project, unit_heading, TransformState, UnitHeading};

    #[test]
    fn satellite_coordinates_match_the_original_inset_and_rounding() {
        assert_eq!(project([300.31543, 556.2101], 1696.6862), Some([45, 172]));
        assert_eq!(project([0.0, 0.0], 256.0), Some([0, 256]));
        assert_eq!(project([256.0, 256.0], 256.0), Some([256, 0]));
        assert_eq!(project([2.5, 3.5], 256.0), Some([2, 252]));
        assert_eq!(project([91.0, 91.0], 3584.0), Some([7, 249]));
        assert_eq!(icon_origin(0x8000_0010), Some([72, 24]));
        assert_eq!(icon_origin(0x8000_0400), Some([48, 24]));
        assert_eq!(icon_origin(0x0100_8000), None);
    }

    #[test]
    fn contact_priority_follows_unit_tail_and_building_head_registries() {
        use super::contact_priority;

        let entries = [(true, 5, 90), (true, 9, 2), (false, 8, 77), (false, 3, 99)];
        for order in [entries.to_vec(), entries.into_iter().rev().collect()] {
            let choose = |rows: &[(bool, u64, i32)]| {
                rows.iter()
                    .min_by_key(|&&(building, sequence, _)| contact_priority(building, sequence))
                    .map(|&(_, _, id)| id)
            };
            assert_eq!(choose(&order), Some(99));
            let buildings: Vec<_> = order.iter().copied().filter(|row| row.0).collect();
            assert_eq!(choose(&buildings), Some(2));
            assert_eq!(choose(&[]), None);
        }
        assert!(contact_priority(true, u64::MAX) < contact_priority(true, 0));
        assert!(contact_priority(false, 0) < contact_priority(false, u64::MAX));
        assert!(contact_priority(false, u64::MAX) < contact_priority(true, u64::MAX));
    }

    #[test]
    #[ignore = "requires licensed mission resources"]
    fn single_mission_contact_selection_follows_registry_order() {
        use super::{landscape_extent, pick_contact, visible_contacts};
        use crate::{
            create, frame, load_gameplay_mission, starting_cockpit, strategic_map_readout,
            strategic_orders, strategic_roster, EngineServices, MissionMode, MissionRequest,
            MissionStartupInput,
        };
        use fparkan_vfs::DirectoryVfs;
        use fparkan_world::{
            identity_metadata, registration_sequence, set_transform, transform_state,
        };
        use std::sync::Arc;

        let root = std::env::var_os("FPARKAN_CORPUS_PART1_ROOT").expect("licensed corpus");
        let mut engine = create(EngineServices::new(Arc::new(DirectoryVfs::new(root)))).unwrap();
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
        frame(&mut engine, 1).unwrap();
        let cockpit = starting_cockpit(&engine).unwrap();
        let extent = landscape_extent(&engine).unwrap();
        let candidates: Vec<_> = visible_contacts(&engine, cockpit, extent, |_, class| {
            let unit = super::unit_class(class);
            (unit || super::icon_origin(class).is_some()).then_some(unit)
        })
        .map(|(_, handle, pose, _, unit)| {
            let [x, y, _] = pose.position.map(f32::from_bits);
            let sequence = registration_sequence(&engine.world, handle)
                .unwrap()
                .unwrap();
            (handle, [x, y], unit, sequence)
        })
        .collect();
        let actor = strategic_roster::warbot_rows(&engine, cockpit)
            .into_iter()
            .find(|row| row.selectable)
            .expect("selectable warbot")
            .handle;
        let check = |engine: &mut crate::Engine, point, expected| {
            assert_eq!(pick_contact(engine, cockpit, point), Some(expected));
            let readout = strategic_map_readout::contact_readout(engine, cockpit, expected)
                .expect("selected contact readout");
            assert_eq!(
                strategic_map_readout::contact_at(engine, cockpit, point),
                Some(readout)
            );
            assert!(strategic_orders::patrol_at(
                engine,
                cockpit,
                actor,
                strategic_orders::PatrolTarget::Object(expected),
            ));
            assert!(engine
                .loaded
                .as_ref()
                .unwrap()
                .unit_patrol
                .as_ref()
                .unwrap()
                .has_object_order(actor, expected));
        };

        // The command map maps (379+i, 68+j) into the 256 by 256 inset.
        // Search the unchanged mission before constructing any controlled overlap.
        let mut natural = None;
        'points: for j in 0..256 {
            for i in 0..256 {
                let point = [i as f32 * extent / 256.0, (256 - j) as f32 * extent / 256.0];
                let mut buildings = Vec::new();
                let mut unit_found = false;
                for &(handle, [x, y], unit, sequence) in &candidates {
                    let distance = f64::from(x - point[0]).hypot(f64::from(y - point[1]));
                    if unit && distance < 40.0 {
                        unit_found = true;
                        break;
                    }
                    if !unit && distance < 80.0 {
                        buildings.push((handle, sequence, distance));
                    }
                }
                if !unit_found && buildings.len() >= 2 {
                    let first = buildings.iter().min_by_key(|row| row.1).unwrap();
                    let last = buildings.iter().max_by_key(|row| row.1).unwrap();
                    if first.1 != last.1 {
                        natural = Some(([379 + i, 68 + j], point, *first, *last));
                        break 'points;
                    }
                }
            }
        }
        if let Some((pointer, point, first, last)) = natural {
            eprintln!("natural pointer={pointer:?} point={point:?} earlier={first:?} later={last:?} ids={:?}/{:?}",
                identity_metadata(&engine.world, first.0).unwrap().original_id,
                identity_metadata(&engine.world, last.0).unwrap().original_id);
            check(&mut engine, point, last.0);
        } else {
            eprintln!(
                "no natural overlapping buildings without an eligible unit on the sampled map"
            );
        }

        // Move two actual visible buildings to an otherwise empty point. This
        // exercises the live picker and its consumers without claiming a GOG trace.
        let mut buildings: Vec<_> = candidates
            .iter()
            .filter(|&&(handle, _, unit, _)| {
                !unit && strategic_map_readout::contact_readout(&engine, cockpit, handle).is_some()
            })
            .map(|&(handle, _, _, sequence)| (handle, sequence))
            .collect();
        buildings.sort_unstable_by_key(|row| row.1);
        assert!(buildings.len() >= 2);
        let (earlier, earlier_sequence) = buildings[0];
        let (later, later_sequence) = buildings[1];
        assert!(earlier_sequence < later_sequence);
        let point = [extent + 1000.0, extent + 1000.0];
        let place = |engine: &mut crate::Engine, handle, xy: [f32; 2]| {
            let mut pose = transform_state(&engine.world, handle).unwrap();
            pose.position[0] = xy[0].to_bits();
            pose.position[1] = xy[1].to_bits();
            set_transform(&mut engine.world, handle, pose).unwrap();
        };
        place(&mut engine, earlier, [point[0] - 2.0, point[1]]);
        place(&mut engine, later, [point[0] + 71.0, point[1]]);
        check(&mut engine, point, later);
        place(&mut engine, later, [point[0] + 80.0, point[1]]);
        check(&mut engine, point, earlier);
        place(&mut engine, earlier, [point[0] - 80.0, point[1]]);
        assert_eq!(pick_contact(&engine, cockpit, point), None);

        let mut units: Vec<_> = candidates
            .iter()
            .filter(|&&(_, _, unit, _)| unit)
            .map(|&(handle, _, _, sequence)| (handle, sequence))
            .collect();
        units.sort_unstable_by_key(|row| row.1);
        assert!(units.len() >= 2);
        let (unit_first, unit_first_sequence) = units[0];
        let (unit_later, unit_later_sequence) = units[1];
        assert!(unit_first_sequence < unit_later_sequence);
        place(&mut engine, earlier, [point[0] - 2.0, point[1]]);
        place(&mut engine, later, [point[0] + 71.0, point[1]]);
        place(&mut engine, unit_first, [point[0] - 10.0, point[1]]);
        place(&mut engine, unit_later, [point[0] + 20.0, point[1]]);
        assert_eq!(pick_contact(&engine, cockpit, point), Some(unit_first));
        place(&mut engine, unit_first, [point[0] - 40.0, point[1]]);
        assert_eq!(pick_contact(&engine, cockpit, point), Some(unit_later));
        place(&mut engine, unit_later, [point[0] + 40.0, point[1]]);
        check(&mut engine, point, later);
    }

    #[test]
    fn warehouse_and_laboratory_have_distinct_contact_crops() {
        use super::BuildingContact;

        assert_eq!(icon_origin(0x8000_0008), Some([48, 0]));
        assert_eq!(icon_origin(0x8000_0400), Some([48, 24]));
        let warehouse = BuildingContact {
            pixel: [100, 100],
            icon_origin: icon_origin(0x8000_0008).unwrap(),
            tint: [128, 128, 255],
        };
        let laboratory = BuildingContact {
            icon_origin: icon_origin(0x8000_0400).unwrap(),
            ..warehouse
        };
        assert_ne!(warehouse, laboratory);
    }

    #[test]
    #[ignore = "requires licensed mission resources"]
    fn two_fortresses_contacts_preserve_building_crops_at_live_positions() {
        use super::{landscape_extent, project, visible_buildings, BuildingContact, OWN_TINT};
        use crate::{
            create, frame, load_gameplay_mission, starting_cockpit, strategic_buildings,
            EngineServices, MissionMode, MissionRequest, MissionStartupInput,
        };
        use fparkan_vfs::DirectoryVfs;
        use fparkan_world::transform_state;
        use std::sync::Arc;

        let root = std::env::var_os("FPARKAN_CORPUS_PART1_ROOT").expect("licensed corpus");
        let mut engine = create(EngineServices::new(Arc::new(DirectoryVfs::new(root)))).unwrap();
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
        frame(&mut engine, 1).unwrap();
        let cockpit = starting_cockpit(&engine).unwrap();
        let extent = landscape_extent(&engine).unwrap();
        let rows = strategic_buildings::building_rows(
            &engine,
            cockpit,
            strategic_buildings::BuildingSection::Other,
        );
        let contacts: Vec<_> = visible_buildings(&engine, cockpit, extent, None).collect();
        for (label, class, icon_origin) in [
            (0x1794, 0x8000_0008, [48, 0]),
            (0x179e, 0x8000_0400, [48, 24]),
        ] {
            let row = rows
                .iter()
                .find(|row| row.label == label)
                .expect("building row");
            assert_eq!(row.class, class);
            let [x, y, _] = transform_state(&engine.world, row.handle)
                .unwrap()
                .position
                .map(f32::from_bits);
            assert!(contacts.contains(&BuildingContact {
                pixel: project([x, y], extent).unwrap(),
                icon_origin,
                tint: OWN_TINT,
            }));
        }
    }

    #[test]
    fn satellite_heading_uses_chassis_glyph_width_and_inverts_world_y() {
        let mut pose = TransformState::default();
        pose.orientation[2] = std::f32::consts::FRAC_PI_2.to_bits();
        assert_eq!(
            unit_heading(pose, false, false),
            Some(UnitHeading {
                tip_offset: [-5, 0],
                selected: false,
            }),
        );
        pose.orientation[2] = (-0.6_f32).atan2(0.8).to_bits();
        assert_eq!(unit_heading(pose, false, true).unwrap().tip_offset, [3, -4]);
        assert_eq!(unit_heading(pose, true, true).unwrap().tip_offset, [4, -6]);
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn captured_warbot_mark_uses_its_live_owner_and_position() {
        use super::{landscape_extent, visible_units, UnitContact};
        use crate::{
            create, load_gameplay_mission, starting_cockpit, EngineServices, MissionMode,
            MissionRequest, MissionStartupInput,
        };
        use fparkan_vfs::DirectoryVfs;
        use fparkan_world::{
            handle_by_original_id, identity_metadata, set_owner, set_transform, transform_state,
            OriginalObjectId,
        };
        use std::sync::Arc;

        let root = std::env::var_os("FPARKAN_CORPUS_PART1_ROOT").expect("licensed corpus");
        let mut engine = create(EngineServices::new(Arc::new(DirectoryVfs::new(root)))).unwrap();
        load_gameplay_mission(
            &mut engine,
            MissionRequest {
                key: "MISSIONS/CAMPAIGN/CAMPAIGN.00/Mission.01/data.tma".into(),
                mode: MissionMode::SingleMission,
            },
            MissionStartupInput {
                queue_time_ms: 0,
                research_creation_gate: false,
            },
            None,
        )
        .unwrap();
        let cockpit = starting_cockpit(&engine).unwrap();
        let extent = landscape_extent(&engine).unwrap();
        let handle = handle_by_original_id(&engine.world, OriginalObjectId(11)).unwrap();
        let owner = identity_metadata(&engine.world, cockpit.handle)
            .unwrap()
            .owner_id;
        assert_ne!(
            identity_metadata(&engine.world, handle).unwrap().owner_id,
            owner
        );
        let mut pose = transform_state(&engine.world, handle).unwrap();
        let [x, y, _] = pose.position.map(f32::from_bits);
        let start = project([x, y], extent).unwrap();
        assert!(!visible_units(&engine, cockpit, extent, Some(handle))
            .any(|contact| contact.pixel == start));
        set_owner(&mut engine.world, handle, owner).unwrap();
        let destination = [x, y + 50.0];
        engine
            .loaded
            .as_mut()
            .unwrap()
            .unit_patrol
            .get_or_insert_with(crate::unit_patrol::UnitPatrol::scripted)
            .move_to(&engine.world, handle, destination, false);
        let chosen = visible_units(&engine, cockpit, extent, Some(handle))
            .find(|contact| contact.pixel == start)
            .expect("selected warbot mark");
        assert!(chosen.heading.is_some_and(|heading| heading.selected));
        assert_eq!(chosen.route, [project(destination, extent).unwrap()]);
        let captured = visible_units(&engine, cockpit, extent, None)
            .find(|contact| contact.pixel == start)
            .expect("captured warbot mark");
        assert_eq!(captured.heading, None);
        assert!(captured.route.is_empty());
        engine
            .loaded
            .as_mut()
            .unwrap()
            .unit_patrol
            .as_mut()
            .unwrap()
            .clear_move(handle);

        pose.position[0] = (x + extent / 8.0).to_bits();
        set_transform(&mut engine.world, handle, pose).unwrap();
        let moved = project([x + extent / 8.0, y], extent).unwrap();
        assert_eq!(moved, [start[0] + 32, start[1]]);
        let units: Vec<_> = visible_units(&engine, cockpit, extent, None).collect();
        let moved_contact = UnitContact {
            pixel: moved,
            ..captured
        };
        assert!(units.contains(&moved_contact));
        assert!(!units.iter().any(|contact| contact.pixel == start));
        assert!(units
            .iter()
            .any(|contact| contact.heading.is_some_and(|heading| !heading.selected)));

        let mut hero_pose = transform_state(&engine.world, cockpit.handle).unwrap();
        hero_pose.position = pose.position;
        hero_pose.position[0] = (f32::from_bits(pose.position[0]) - 15.0).to_bits();
        set_transform(&mut engine.world, cockpit.handle, hero_pose).unwrap();
        let vehicle = crate::board_friendly_warbot(&mut engine, Some(handle))
            .unwrap()
            .unwrap();
        let headings: Vec<_> = visible_units(&engine, vehicle, extent, None)
            .filter(|unit| unit.heading.is_some())
            .collect();
        assert_eq!(
            headings,
            [UnitContact {
                heading: unit_heading(pose, moved_contact.cross, true),
                ..moved_contact
            }]
        );
        assert_eq!(crate::disembark_warbot(&mut engine).unwrap(), Some(cockpit));
        let headings: Vec<_> = visible_units(&engine, cockpit, extent, None)
            .filter_map(|unit| unit.heading)
            .collect();
        assert_eq!(headings, [unit_heading(pose, false, false).unwrap()]);
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn captured_factory_mark_disappears_at_control_depletion() {
        use super::{landscape_extent, visible_buildings, BuildingContact};
        use crate::{
            apply_loaded_mission_control_node_delta, create, load_gameplay_mission,
            loaded_mission_control_device_tables, starting_cockpit, EngineServices,
            MissionControlNodeProviderTableStatus, MissionMode, MissionRequest,
            MissionStartupInput,
        };
        use fparkan_vfs::DirectoryVfs;
        use fparkan_world::{
            handle_by_original_id, identity_metadata, registration_sequence, set_owner,
            transform_state,
        };
        use std::sync::Arc;

        let root = std::env::var_os("FPARKAN_CORPUS_PART1_ROOT").expect("licensed corpus");
        let mut engine = create(EngineServices::new(Arc::new(DirectoryVfs::new(root)))).unwrap();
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
            None,
        )
        .unwrap();
        let cockpit = starting_cockpit(&engine).unwrap();
        let extent = landscape_extent(&engine).unwrap();
        assert_eq!(extent.to_bits(), 1696.6862f32.to_bits());
        let factory = engine
            .loaded
            .as_ref()
            .unwrap()
            .object_drafts
            .iter()
            .find(|draft| draft.unit_dat_header_flags == Some(0x8000_0010))
            .unwrap();
        let handle = handle_by_original_id(&engine.world, factory.original_id.unwrap()).unwrap();
        let [x, y, _] = transform_state(&engine.world, handle)
            .unwrap()
            .position
            .map(f32::from_bits);
        let marker = BuildingContact {
            pixel: project([x, y], extent).unwrap(),
            icon_origin: [72, 24],
            tint: super::OWN_TINT,
        };
        assert!(!visible_buildings(&engine, cockpit, extent, None).any(|contact| contact == marker));

        let owner = identity_metadata(&engine.world, cockpit.handle)
            .unwrap()
            .owner_id;
        assert!(owner.is_some());
        set_owner(&mut engine.world, handle, owner).unwrap();
        assert!(visible_buildings(&engine, cockpit, extent, None).any(|contact| contact == marker));

        let table = loaded_mission_control_device_tables(&engine)
            .unwrap()
            .iter()
            .find(|table| table.handle == handle)
            .unwrap();
        let MissionControlNodeProviderTableStatus::Available(rows) = &table.node_provider_status
        else {
            panic!("factory provider");
        };
        let root_amount = f32::from_bits(rows[0].current_amount_bits);
        assert!(root_amount > 0.0);
        let publication =
            apply_loaded_mission_control_node_delta(&mut engine, handle, 0, -root_amount)
                .unwrap()
                .unwrap();
        assert_eq!(publication.type1_value_bits, 0);
        assert!(registration_sequence(&engine.world, handle)
            .unwrap()
            .is_some());
        assert!(!visible_buildings(&engine, cockpit, extent, None).any(|contact| contact == marker));
    }
}
