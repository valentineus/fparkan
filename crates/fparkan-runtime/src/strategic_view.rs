//! Sources of the player's strategic camera.

use crate::{Engine, MissionControlDeviceTableStatus, StartingCockpit, SurfaceQuery};
use fparkan_render::{LegacyIron3dEulerTransform, RawCameraTransform};
use fparkan_world::{identity_metadata, registration_sequence, transform_state, ObjectHandle};
use std::f32::consts::FRAC_PI_2;

/// The object providing the command interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandPost {
    /// Hero at their own clan's bunker communicator.
    Bunker(ObjectHandle),
    /// The vehicle the hero is currently piloting.
    Warbot(ObjectHandle),
}

/// Returns the source of strategic control available to the player.
#[must_use]
pub fn command_post(engine: &Engine, cockpit: StartingCockpit) -> Option<CommandPost> {
    let mission = engine.loaded.as_ref()?;
    if let Some(vehicle) = crate::player_vehicle(engine) {
        if vehicle.handle != cockpit.handle {
            return None;
        }
        let table = mission.control_device_tables.iter().find(|table| {
            table.handle == vehicle.handle && !table.node_provider_depletion_marked
        })?;
        let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
            return None;
        };
        return has_command_link(devices).then_some(CommandPost::Warbot(vehicle.handle));
    }

    let owner = identity_metadata(&engine.world, cockpit.handle)
        .ok()?
        .owner_id?;
    let position = transform_state(&engine.world, cockpit.handle)
        .ok()?
        .position
        .map(f32::from_bits);
    mission
        .object_drafts
        .iter()
        .enumerate()
        .find_map(|(index, draft)| {
            let class = draft.unit_dat_header_flags?;
            if !matches!(class, 0x8001_0000 | 0x8002_0000 | 0x8004_0000) {
                return None;
            }
            let handle = crate::mission_object_handle(engine, draft.original_id?)?;
            if identity_metadata(&engine.world, handle).ok()?.owner_id != Some(owner) {
                return None;
            }
            let pose = transform_state(&engine.world, handle).ok()?;
            crate::mission_events::on_communicator(
                &mission.mission_assets,
                index,
                class,
                pose,
                position,
            )
            .then_some(CommandPost::Bunker(handle))
        })
}

fn has_command_link(devices: &[crate::EffectiveControlDevice]) -> bool {
    // iron3d+0x773a0 and Control+0x2c3c0 search the current tags from index zero.
    let index = devices.iter().position(|device| device.descriptor.tag == 1);
    // Control+0x2b410 uses the separate cached factory-1 pointer and the
    // descriptor currently applied to that device.
    index.is_some_and(|index| index > 0)
        && devices
            .iter()
            .rfind(|device| device.factory_tag == 1)
            .is_some_and(|device| device.descriptor.fixed_words[2] & 0x0800_0000 != 0)
}

/// Initial external viewpoint of a command post, sampled from the current world.
/// `building_height` returns the highest building hit on the downward segment.
#[must_use]
pub fn command_view(
    engine: &Engine,
    post: CommandPost,
    building_height: impl FnOnce([[f32; 3]; 2]) -> Option<f32>,
) -> Option<RawCameraTransform> {
    let (handle, clearance) = match post {
        CommandPost::Bunker(handle) => (handle, 36.0),
        CommandPost::Warbot(handle) => (handle, 2.5),
    };
    registration_sequence(&engine.world, handle).ok()??;
    let [x, y, z] = transform_state(&engine.world, handle)
        .ok()?
        .position
        .map(f32::from_bits);
    let terrain = &engine.loaded.as_ref()?.terrain;
    let ground = terrain.height_at([x, y]).ok()??;
    let [_, [_, _, top]] = terrain.surface_bounds()?;
    // iron3d+0xa1470 casts down from the map's upper plane and includes roofs.
    let surface = building_height([[x, y, top], [x, y, ground]]).unwrap_or(ground);
    // iron3d+0x63ec0/+0x64140 start at the post, looking north.
    // The first external update sets pitch and raises the eye over the surface.
    let matrix = LegacyIron3dEulerTransform {
        translation: [x, y, z.max(surface + clearance)],
        orientation_radians: [0.0, FRAC_PI_2 - 1.0, FRAC_PI_2],
    }
    .try_row_major()?;
    Some(RawCameraTransform {
        words: matrix.map(f32::to_bits),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::synthetic_effective_control_device;
    use crate::{
        create, load_gameplay_mission, starting_cockpit, EngineServices, MissionMode,
        MissionRequest, MissionStartupInput,
    };
    use fparkan_vfs::DirectoryVfs;
    use fparkan_world::OriginalObjectId;
    use std::sync::Arc;

    #[test]
    fn command_link_requires_a_nonzero_match_and_the_cached_pilot_flag() {
        let device =
            |factory, current| synthetic_effective_control_device(factory, current, 0, None, None);
        let generator = device(19, 19);
        let mut pilot = device(1, 1);
        pilot.descriptor.fixed_words[2] = 0x0800_0000;
        assert!(!has_command_link(&[pilot.clone(), generator.clone()]));
        assert!(has_command_link(&[generator.clone(), pilot.clone()]));

        let mut last_pilot = device(1, 1);
        last_pilot.descriptor.fixed_words[2] = 0x0400_0000;
        assert!(!has_command_link(&[generator, pilot, last_pilot]));
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn licensed_starting_bunker_supplies_strategy_camera() {
        let root = std::env::var_os("FPARKAN_CORPUS_PART1_ROOT").unwrap();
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
        let hero = starting_cockpit(&engine).unwrap();
        let bunker = crate::mission_object_handle(&engine, OriginalObjectId(0)).unwrap();
        let post = command_post(&engine, hero);
        assert_eq!(post, Some(CommandPost::Bunker(bunker)));
        let post = post.unwrap();
        let previous = command_view(&engine, post, |_| None).unwrap().translation();
        let native_roof = 108.54639;
        let raised = command_view(&engine, post, |[[x, y, top], [_, _, ground]]| {
            assert_eq!([x, y], [previous[0], previous[1]]);
            assert!(ground < native_roof && native_roof < top);
            Some(native_roof)
        })
        .unwrap();
        assert_eq!(raised.translation(), [previous[0], previous[1], 144.54639]);
    }
}
