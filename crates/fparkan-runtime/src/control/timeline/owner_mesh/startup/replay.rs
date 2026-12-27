//! Six calls of AniMesh +0x9510 while the first AutoDemo owner is assembled.

use super::super::{
    bounds::{BoundsEvent, BoundsEvents},
    events::{OwnerMeshEvents, SceneEventSlots, SceneStateWord},
    matrix::PoseEvents,
};
use super::*;
use crate::control::pose_support::body_attachment::tests::{replay::ReplayHost, FirstAttachment};
use crate::control::pose_support::body_attachment::BodyOwner;
use fparkan_msh::{
    animesh_pose::{cache::PoseMatrixMesh, vector::initialize_key_scale_13030},
    animesh_scene::{bounds::MeshBounds, query::query_interface_1320, setter::SceneArithmetic},
};
use fparkan_x87::terrain::scene::joint_55380;
use std::collections::HashMap;

mod boundary;
mod placement;

struct Part(HashMap<String, String>);

impl Part {
    fn read_rows(variable: &str) -> Vec<Self> {
        let text = std::fs::read_to_string(std::env::var_os(variable).expect(variable)).unwrap();
        let mut rows = text.lines();
        let keys: Vec<_> = rows.next().unwrap().split('\t').collect();
        rows.map(|row| {
            let fields: Vec<_> = row.split('\t').collect();
            assert_eq!(keys.len(), fields.len());
            Self(
                keys.iter()
                    .zip(fields)
                    .map(|(k, v)| (k.to_string(), v.to_owned()))
                    .collect(),
            )
        })
        .collect()
    }

    fn word(&self, name: &str) -> u32 {
        u32::from_str_radix(&self.0[name], 16).unwrap()
    }

    fn count(&self, name: &str) -> usize {
        self.0[name].parse().unwrap()
    }

    fn words(&self, name: &str) -> Vec<u32> {
        self.0[name]
            .split(',')
            .map(|v| u32::from_str_radix(v, 16).unwrap())
            .collect()
    }

    fn matrix(&self, name: &str) -> [u32; 16] {
        self.words(name).try_into().unwrap()
    }

    fn check_fp(&self, boundary: &str, arithmetic: &SceneArithmetic<'_>) {
        let word = |name| self.word(&format!("{boundary}_{name}"));
        assert_eq!(
            [
                0x007f,
                arithmetic.stack.status.into(),
                arithmetic.stack.tags.into(),
                *arithmetic.mxcsr
            ],
            [word("cw"), word("sw"), word("tw"), word("mxcsr")],
            "part {} {boundary}",
            self.count("part")
        );
    }

    fn check_mesh(&self, mesh: &mut OwnerMesh, incoming: bool) {
        let part = self.count("part");
        let when = if incoming { "before" } else { "after" };
        let bounds = mesh.bounds.as_ref().unwrap();
        assert_eq!(
            u32::from(bounds.dirty),
            self.word(&format!("bounds_dirty_{when}"))
        );
        assert_eq!(
            mesh.pose.scale_words(),
            (
                self.word(&format!("scale_on_{when}")) as u8,
                self.words(&format!("scale_{when}")).try_into().unwrap()
            )
        );
        let view = mesh.pose.view();
        assert_eq!(view.matrices.len(), self.count("nodes"));
        assert_eq!(
            *view.root_world,
            self.matrix(&format!("root_{when}")),
            "root at part {part}"
        );
        if incoming {
            assert_eq!(
                u32::from(view.interpolation.dirty),
                self.word("phase_dirty")
            );
            assert_eq!(u32::from(*view.world_dirty), self.word("world_dirty"));
        } else {
            assert_eq!(
                bounds.sphere[3],
                self.word("radius"),
                "radius at part {part}"
            );
            assert_eq!(
                view.matrices[0].world,
                self.matrix("node0_world"),
                "chassis at part {part}"
            );
            assert_eq!(
                view.matrices[self.count("last_node")].world,
                self.matrix("last_node_world"),
                "last at part {part}"
            );
        }
    }
}

struct Prepass<'a> {
    part: &'a Part,
    state: SceneStateWord,
    notifications: u32,
    joints: u32,
    queries: u32,
}

impl SceneEventSlots for Prepass<'_> {
    type Backing = u32;

    fn latch_children_17760(
        &mut self,
        _: &mut PoseMatrixMesh<'_>,
        _: &mut MeshBounds,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<(Option<u32>, u32), MshError> {
        Ok((
            Some(self.part.word("children_before")),
            self.part.count("child_count_before") as u32,
        ))
    }

    fn child_at(&self, backing: u32, index: u32) -> Option<u32> {
        assert_eq!(backing, self.part.word("children_before"));
        (index == 0).then(|| self.part.word("child"))
    }

    fn child_joint(
        &mut self,
        child: u32,
        _: &mut PoseMatrixMesh<'_>,
        _: &mut MeshBounds,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<u32, MshError> {
        assert_eq!(child, self.part.word("child"));
        self.joints += 1;
        // Only the actual joint field is observed at this virtual boundary.
        let mut scene = [0xfeed_abcd; 0x130 / 4];
        scene[3] = self.part.word("raw_joint");
        Ok(joint_55380(&scene))
    }

    fn notify_child(
        &mut self,
        receiver: u32,
        _: u32,
        kind: u32,
        _: &mut PoseMatrixMesh<'_>,
        _: &mut MeshBounds,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        panic!("unexpected notification {kind} to camera {receiver:#x}")
    }

    fn bounds_event(
        &mut self,
        event: BoundsEvent<'_>,
        _: &mut PoseMatrixMesh<'_>,
        _: &mut MeshBounds,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<Option<u32>, MshError> {
        let part = self.part;
        match event {
            BoundsEvent::QueryIid17 => {
                assert_eq!(self.notifications, 2);
                self.queries += 1;
                assert_eq!(part.word("qi_outer"), part.word("scene"));
                assert_eq!(part.word("qi_receiver"), part.word("scene"));
                assert_eq!(self.state.get_17d60()?, part.word("scene_at_query"));
                let mut out = 0xfeed_0001;
                let eax = query_interface_1320(
                    part.word("scene_outer"),
                    0x17,
                    &mut out,
                    |offset| {
                        assert_eq!(offset, 0x198 + 4 * 0x17);
                        Ok::<u32, MshError>(part.word("local_iid17"))
                    },
                    |_, _, _| panic!("external query"),
                )?;
                assert_eq!([eax, out], [part.word("qi_eax"), part.word("qi_provider")]);
                part.check_fp("qi", arithmetic);
                Ok((eax != 0).then_some(out))
            }
            BoundsEvent::SceneState => Ok(Some(self.state.get_17d60()?)),
            BoundsEvent::SupportSphere { provider, mode, .. } => {
                panic!("unexpected sphere {provider:#x} mode {mode}")
            }
            BoundsEvent::SceneMatrix { selector, .. } => {
                panic!("unexpected scene matrix selector {selector}")
            }
        }
    }
}

impl PoseEvents for Prepass<'_> {
    fn notify(
        &mut self,
        mesh: &mut PoseMatrixMesh<'_>,
        bounds: &mut MeshBounds,
        kind: u32,
        changed: &[u32],
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        assert_eq!(kind, self.notifications + 4);
        let event = format!("notify{kind}");
        assert_eq!(
            changed,
            self.part.words(&event),
            "part {} event {kind}",
            self.part.count("part")
        );
        self.part.check_fp(&event, arithmetic);
        self.notifications += 1;
        OwnerMeshEvents { scene: self }.notify(mesh, bounds, kind, changed, arithmetic)
    }
}

impl BoundsEvents for Prepass<'_> {
    fn bounds_event(
        &mut self,
        event: BoundsEvent<'_>,
        mesh: &mut PoseMatrixMesh<'_>,
        bounds: &mut MeshBounds,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<Option<u32>, MshError> {
        SceneEventSlots::bounds_event(self, event, mesh, bounds, arithmetic)
    }
}

struct Startup {
    snapshots: Vec<Part>,
    first: FirstAttachment,
    boundary: boundary::Boundary,
    placement: Option<placement::InitialPlacement>,
    next: usize,
    sample_scale: u32,
    state: SceneStateWord,
    cell: u32,
    expected_body: Option<BodyOwner>,
}

impl Startup {
    fn new() -> Self {
        let snapshots = Part::read_rows("FPARKAN_ANIMESH_POSE_EVENTS_REPLAY");
        assert_eq!(snapshots.len(), 6);
        let mut sample_scale = 0;
        initialize_key_scale_13030(&mut sample_scale, 0, 0x027f, &mut X87Stack::EMPTY.clone())
            .unwrap();
        let first = FirstAttachment::parse(
            &std::fs::read_to_string(
                std::env::var_os("FPARKAN_CONTROL_FIRST_ATTACHMENT_REPLAY").unwrap(),
            )
            .unwrap(),
        );
        let boundary = boundary::Boundary::read();
        let (fp, cell) = boundary.entry("PREPASS_INPUT");
        let first_pass = &snapshots[0];
        assert_eq!(
            fp,
            ["in_cw", "in_sw", "in_tw", "in_mxcsr"].map(|name| first_pass.word(name))
        );
        Self {
            snapshots,
            first,
            boundary,
            next: 0,
            sample_scale,
            state: SceneStateWord::default(),
            placement: None,
            cell,
            expected_body: None,
        }
    }

    fn prepass(
        &mut self,
        owner: &mut OwnerMesh,
        assets: &MissionAssets,
        component: u32,
        stack: &mut X87Stack,
    ) -> Result<(), MshError> {
        let part = &self.snapshots[self.next];
        assert_eq!(component, [0, 7, 10, 12, 14, 16][self.next]);
        assert_eq!(part.count("part"), self.next + 1);
        assert_eq!(
            part.word("caller"),
            if component == 0 { 0x70c2 } else { 0x7266 }
        );
        assert_eq!(part.word("scene_before"), self.state.get_17d60()?);
        // Status at each entry is an input. The preceding device messages
        // between these observations do not belong to the bounds calculation.
        assert_eq!(part.word("in_tw"), 0xffff);
        assert_eq!(stack.tags, 0xffff);
        stack.status = part.word("in_sw") as u16;
        let mut mxcsr = part.word("in_mxcsr");
        let mut arithmetic = SceneArithmetic {
            stack,
            mxcsr: &mut mxcsr,
            cell: &mut self.cell,
        };
        let mut events = Prepass {
            part,
            state: self.state,
            notifications: 0,
            joints: 0,
            queries: 0,
        };
        part.check_fp("in", &arithmetic);
        part.check_mesh(owner, true);
        owner.update_bounds_9510(assets, self.sample_scale, &mut events, &mut arithmetic)?;
        assert_eq!((events.notifications, events.queries), (2, 1));
        assert_eq!(events.joints, 2 * part.count("child_count_before") as u32);
        part.check_mesh(owner, false);
        part.check_fp("out", &arithmetic);
        self.next += 1;
        Ok(())
    }
}

impl Tag9Receiver for Startup {
    fn refresh_tag9(
        &mut self,
        _effects: &mut fparkan_x87::control::pose::activation_devices::tag9::Tag9EffectAttachment<
            u32,
        >,
    ) -> Result<(), u32> {
        // Both descriptors of this owner carry the same effect pair.
        Err(0x254e0)
    }
}

impl SceneAssembly for Startup {
    fn begin_owner(
        &mut self,
        _index: usize,
        _handle: ObjectHandle,
        draft: &MissionObjectDraft,
        terrain: &crate::TerrainWorld,
        assets: &MissionAssets,
    ) -> bool {
        if draft.original_id != Some(crate::OriginalObjectId(0)) {
            return false;
        }
        let placement = placement::InitialPlacement::from_mission(draft, terrain, assets);
        self.state.set_17d70(placement.scene_word());
        assert!(self.placement.replace(placement).is_none());
        true
    }

    fn exto_added(
        &mut self,
        mesh: &mut OwnerMesh,
        assets: &MissionAssets,
        component: u32,
        stack: &mut X87Stack,
    ) -> Result<(), MshError> {
        self.prepass(mesh, assets, component, stack)
    }

    fn devices_ready(
        &mut self,
        mesh: &mut OwnerMesh,
        component: u32,
        mut prefix: ComponentPrefix<'_>,
    ) -> Result<(), MshError> {
        if component == 0 {
            let (assets, stack) = prefix.mesh_inputs();
            self.placement
                .take()
                .unwrap()
                .install(mesh, stack, &mut self.cell)?;
            assert_eq!(*mesh.pose.view().root_world, self.first.scene_world);
            self.prepass(mesh, assets, component, stack)?;
            return self.activate(mesh, prefix);
        }
        Ok(())
    }
}

impl Startup {
    fn activate(
        &mut self,
        mesh: &mut OwnerMesh,
        prefix: ComponentPrefix<'_>,
    ) -> Result<(), MshError> {
        let first = &self.first;
        let root = prefix.root_control().unwrap();
        let mut state = first.initial_state(&root.support)?;
        let (tables, stack, mut slot) = prefix.into_body_with_slot()?;
        let mut scene = Prepass {
            part: &self.snapshots[0],
            state: self.state,
            notifications: 0,
            joints: 0,
            queries: 0,
        };
        let mut events = OwnerMeshEvents { scene: &mut scene };
        let [cw, sw, tw, mut mxcsr] = first.initial_fp;
        assert_eq!((cw, tw), (0x7f, 0xffff));
        assert_eq!(stack.tags, 0xffff);
        stack.status = sw as u16;
        let world = self.snapshots[0].matrix("root_after");
        let boundary = &self.boundary;
        let (activation, cell) = boundary.entry("ACTIVATION_INPUT");
        assert_eq!(activation, first.initial_fp);
        assert_eq!(self.cell, cell, "Ngi32 cell before +0x31868");
        let mut initial = |owner: &mut OwnerMesh,
                           devices: &mut [crate::EffectiveControlDevice],
                           arithmetic: &mut SceneArithmetic<'_>| {
            use fparkan_assets::PreparedControlEffectSection;
            let group = first.initial_effect_group.as_ref().unwrap();
            assert_eq!(root.initial_effect_group, Some(group.selection as usize));
            let PreparedControlEffectSection::Parsed(rows) = &root.effect_section else {
                panic!("missing root effects")
            };
            let actual: Vec<_> = rows
                .iter()
                .filter(|r| r.table_index == group.selection as usize)
                .collect();
            assert_eq!(actual.len(), group.rows.len());
            for (index, (row, expected)) in actual.into_iter().zip(&group.rows).enumerate() {
                assert_eq!(row.row_index, index);
                assert_eq!(row.raw_condition, expected[..3]);
                assert_eq!(row.opcode, expected[3]);
                assert_eq!(row.point_offsets, expected[4..7]);
                assert_eq!(row.selector, expected[7]);
                for (offset, key) in [(9, row.resource.archive), (17, row.resource.name)] {
                    let key: [u32; 8] = std::array::from_fn(|i| {
                        u32::from_le_bytes(key[i * 4..i * 4 + 4].try_into().unwrap())
                    });
                    assert_eq!(key, expected[offset..offset + 8]);
                }
            }
            assert_eq!(group.return_eax as usize, group.rows.len());
            let pose = owner.pose.view();
            for index in [5, 12] {
                assert_eq!(pose.caches[index].flags, 0x10);
                assert_eq!(pose.properties[index].world_rotation, 1);
            }
            boundary.play_effects(owner, devices.len(), arithmetic);
            Ok(())
        };
        let mut publish = |flags, arithmetic: &mut SceneArithmetic<'_>| {
            boundary.publish(flags, arithmetic);
            Ok(())
        };
        let mut host = ReplayHost::new(
            first,
            stack,
            &mut mxcsr,
            &mut self.cell,
            &world,
            self.sample_scale,
            &mut events,
        )
        .with_startup_callbacks(&mut initial, &mut publish);
        first.run(mesh, state.borrow(), tables, &mut host)?;
        let pose = &state.body.phase.pose;
        boundary.check_publication(&pose.prior, &pose.base, &pose.published);
        host.check_effects_completed()?;
        self.expected_body = Some(state.clone());
        slot.install(state, 0)
    }
}

#[test]
#[ignore = "requires AutoDemo, animesh_pose_events_live.py and control_first_attachment_live.py output"]
fn prepasses_on_physical_owner() {
    load_first_owner();
}

pub(crate) fn load_first_owner() -> crate::Engine {
    load_first_owner_with_expected().0
}

fn load_first_owner_with_expected() -> (crate::Engine, BodyOwner) {
    use crate::{create, EngineServices, MissionMode, MissionRequest, MissionStartupInput};
    use fparkan_vfs::DirectoryVfs;
    use std::sync::Arc;
    let mut startup = Startup::new();
    let root = std::env::var_os("FPARKAN_GOG_ROOT").expect("GOG root");
    let mut engine = create(EngineServices::new(Arc::new(DirectoryVfs::new(root)))).unwrap();
    crate::load_gameplay_mission_with_scene(
        &mut engine,
        MissionRequest {
            key: "MISSIONS/Autodemo.00/data.tma".into(),
            mode: MissionMode::AutoDemo,
        },
        MissionStartupInput {
            queue_time_ms: startup.first.game_time.get(),
            research_creation_gate: false,
        },
        None,
        &[],
        Some(&mut startup),
    )
    .unwrap();
    let mission = engine.loaded.as_ref().unwrap();
    for table in &mission.control_device_tables {
        assert!(
            !matches!(
                table.status,
                crate::MissionControlDeviceTableStatus::Unavailable(
                    crate::MissionControlDeviceTableUnavailableReason::Tag9Attachment { .. }
                )
            ),
            "lost tag-9 attachment on {:?}",
            table.original_id
        );
    }
    for handle in mission.control_meshes.keys() {
        assert!(
            fparkan_world::transform_state(&engine.world, *handle).is_ok(),
            "retired mesh {handle:?}"
        );
    }
    let table = mission
        .control_device_tables
        .iter()
        .find(|t| t.original_id == Some(crate::OriginalObjectId(0)))
        .unwrap();
    let mesh = mission
        .control_meshes
        .get(&table.handle)
        .unwrap()
        .as_ref()
        .unwrap();
    assert_eq!(startup.next, 6);
    assert_eq!(mesh.mesh.model_indices().iter().flatten().count(), 6);
    (engine, startup.expected_body.unwrap())
}

#[test]
#[ignore = "requires local AutoDemo and the saved scene and attachment replay"]
fn body_state_survives_root_exto_into_and_rejects_other_generations() {
    let (mut engine, expected) = load_first_owner_with_expected();
    let handle = engine
        .loaded
        .as_ref()
        .unwrap()
        .control_device_tables
        .iter()
        .find(|table| table.original_id == Some(crate::OriginalObjectId(0)))
        .unwrap()
        .handle;
    let mut stale = handle;
    stale.generation = stale.generation.wrapping_add(1);
    assert!(super::super::loaded_owner_body_mut(&mut engine, stale).is_none());
    let (_, retained) = super::super::loaded_owner_body_mut(&mut engine, handle)
        .expect("root body must survive the complete component chain");
    assert_eq!(*retained, expected);
    assert!(super::super::loaded_owner_body_profile_mut(&mut engine, stale).is_none());
    let (_, _, profile) = super::super::loaded_owner_body_profile_mut(&mut engine, handle).unwrap();
    let original = profile.original_words;
    let changed = profile.current_words[3] ^ 0x1234;
    profile.current_words[3] = changed;
    let (_, _, profile) = super::super::loaded_owner_body_profile_mut(&mut engine, handle).unwrap();
    assert_eq!(profile.current_words[3], changed);
    assert_eq!(profile.original_words, original);
    let table_profile = engine
        .loaded
        .as_ref()
        .unwrap()
        .control_device_tables
        .iter()
        .find(|table| table.handle == handle)
        .unwrap()
        .owner_profile
        .as_ref()
        .unwrap();
    assert_eq!(table_profile.current_words[3], changed);
    // A second event must report the component and preserve the first body.
    let mut stored = None;
    let mut slot = super::BodySlot { body: &mut stored };
    slot.install(expected.clone(), 0).unwrap();
    let mut second = expected.clone();
    second.clock.now ^= 1;
    let error = slot.install(second, 7).unwrap_err().to_string();
    assert!(error.contains("0x31868") && error.contains("component 7"));
    assert_eq!(**stored.as_ref().unwrap(), expected);
    for other in engine
        .loaded
        .as_ref()
        .unwrap()
        .control_meshes
        .keys()
        .copied()
        .collect::<Vec<_>>()
    {
        if other != handle {
            assert!(super::super::loaded_owner_body_mut(&mut engine, other).is_none());
        }
    }
    fparkan_world::request_delete(&mut engine.world, handle).unwrap();
    let next = fparkan_world::construct_replacement(
        &mut engine.world,
        fparkan_world::ObjectDraft { original_id: None },
    )
    .unwrap();
    assert_eq!(next.slot, handle.slot);
    assert_ne!(next.generation, handle.generation);
    assert!(super::super::loaded_owner_body_mut(&mut engine, handle).is_none());
    assert!(super::super::loaded_owner_body_mut(&mut engine, next).is_none());
    assert!(super::super::loaded_owner_body_profile_mut(&mut engine, handle).is_none());
    assert!(super::super::loaded_owner_body_profile_mut(&mut engine, next).is_none());
}

#[test]
#[ignore = "requires local AutoDemo resources"]
fn ordinary_loading_keeps_mesh_without_body() {
    use crate::{
        create, load_gameplay_mission, EngineServices, MissionMode, MissionRequest,
        MissionStartupInput,
    };
    use fparkan_vfs::DirectoryVfs;
    use std::sync::Arc;
    let root = std::env::var_os("FPARKAN_GOG_ROOT").expect("GOG root");
    let mut engine = create(EngineServices::new(Arc::new(DirectoryVfs::new(root)))).unwrap();
    load_gameplay_mission(
        &mut engine,
        MissionRequest {
            key: "MISSIONS/Autodemo.00/data.tma".into(),
            mode: MissionMode::AutoDemo,
        },
        MissionStartupInput {
            queue_time_ms: 0,
            research_creation_gate: false,
        },
        None,
    )
    .unwrap();
    let handle = engine
        .loaded
        .as_ref()
        .unwrap()
        .control_device_tables
        .iter()
        .find(|table| table.original_id == Some(crate::OriginalObjectId(0)))
        .unwrap()
        .handle;
    assert!(super::super::loaded_owner_mesh(&engine, handle)
        .unwrap()
        .is_ok());
    assert!(super::super::loaded_owner_body_mut(&mut engine, handle).is_none());
}
