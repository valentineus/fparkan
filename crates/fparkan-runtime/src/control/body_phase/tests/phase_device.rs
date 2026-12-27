use super::*;
use crate::{
    control::device_mode::turret::phase::phase_device_5c8, control::timeline::OwnerTimeline,
    create, load_gameplay_mission, EffectiveControlDevice, EngineServices,
    MissionControlDeviceTableStatus, MissionMode, MissionRequest, MissionStartupInput,
    ObjectHandle, OriginalObjectId,
};
use fparkan_msh::animesh_scene::query::query_interface_1320;
use fparkan_vfs::DirectoryVfs;
use fparkan_x87::control::owner_dispatch::query_owner_77f0;
use std::collections::HashMap;

const SCENE: u32 = 0x1000_0000;
const CONTROL: u32 = 0x2000_0000;
struct LoadedHost<'a> {
    fixture: Host,
    owner_38: u32,
    selected: ObjectHandle,
    interfaces: HashMap<u32, ObjectHandle>,
    timeline: &'a OwnerTimeline,
    devices: &'a mut [EffectiveControlDevice],
    controls: &'a [Option<fparkan_assets::PreparedComponentControl>],
}

impl BodyPhaseHost for LoadedHost<'_> {
    type SceneCalls<'a>
        = Calls<'a>
    where
        Self: 'a;
    fn sample_mesh(&mut self) -> Result<&mut OwnedPoseMesh, MshError> {
        self.fixture.sample_mesh()
    }
    fn pivot_mesh(&mut self) -> Result<(&mut OwnedPoseMesh, &PreparedModel), MshError> {
        self.fixture.pivot_mesh()
    }
    fn scene_for_publication<'a>(
        &'a mut self,
        matrix: &'a [u32; 16],
    ) -> Result<BodyPhaseScene<'a, Calls<'a>>, MshError> {
        self.fixture.scene_for_publication(matrix)
    }
    fn device_after_publish(&mut self) -> Result<Option<PhaseDevice<'_>>, MshError> {
        self.fixture.events.push("device");
        if self.owner_38 == 0 {
            return Ok(None);
        }
        if self.interfaces.get(&self.owner_38) != Some(&self.selected) {
            return Err(MshError::InvalidGeometry(
                "Control.dll RVA 0x5a88: interface belongs to another owner".into(),
            ));
        }
        let Some(slot) = self.timeline.physical_turret_5c8() else {
            return Ok(None);
        };
        phase_device_5c8(
            &mut self.devices[slot as usize],
            self.timeline,
            self.controls,
        )
        .map(Some)
    }
}

#[test]
#[ignore = "requires licensed AutoDemo mission resources"]
fn autodemo_scene_interface_resolves_the_same_physical_turret() {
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
    let mission = engine.loaded.as_mut().unwrap();
    let at = mission
        .control_device_tables
        .iter()
        .position(|t| t.original_id == Some(OriginalObjectId(3)))
        .unwrap();
    let selected = mission.control_device_tables[at].handle;
    let other = mission
        .control_device_tables
        .iter()
        .find(|candidate| candidate.handle != selected)
        .unwrap()
        .handle;
    let controls = &mission.mission_assets.object_component_controls[at];
    let table = &mut mission.control_device_tables[at];
    assert_eq!(table.timeline.physical_turret_5c8(), Some(6));
    let MissionControlDeviceTableStatus::Available(devices) = &mut table.status else {
        panic!("missing table");
    };
    // The loader and its publication are checked in fparkan-msh control_link.
    // Model the published address here and bind it to this mission's owner.
    let interfaces = HashMap::from([(CONTROL + 0xc, selected), (CONTROL + 0x10c, other)]);
    let mut scene = [0u32; 0x32c / 4];
    scene[0x328 / 4] = CONTROL + 0xc;
    let mut stack = X87Stack::EMPTY;
    let mut output = 0;
    let status = query_owner_77f0(
        CONTROL,
        SCENE,
        0x204,
        &mut output,
        &mut stack,
        |receiver, selector, output, _| {
            assert_eq!(receiver, SCENE);
            query_interface_1320(
                0,
                selector,
                output,
                |offset| scene.get(offset as usize / 4).copied().ok_or("scene slot"),
                |_, _, _| Err("unexpected outer scene"),
            )
        },
    )
    .unwrap();
    assert_eq!((status, output), (1, CONTROL + 0xc));
    let binding = devices[6].timeline_tracks[0].binding;
    let divisor = table
        .timeline
        .source(binding)
        .unwrap()
        .resolve(controls)
        .unwrap()
        .raw_parameters[3];
    let old = phase_device_5c8(&mut devices[6], &table.timeline, controls).unwrap();
    assert_eq!(old.divisor, divisor);
    let (old_rate, old_phase) = (*old.rate, *old.phase);
    let mut host = LoadedHost {
        fixture: Host::new(),
        owner_38: output,
        selected,
        interfaces,
        timeline: &table.timeline,
        devices,
        controls,
    };
    // The separate host below uses a synthetic mesh and transform with the loaded
    // physical turret. The eight native scene captures exercise another session.
    let mut mxcsr = 0x1f80;
    let mut cell = 0x1122_3344;
    let mut state = state();
    update_body_phase_59a0(
        &mut state,
        0x3f00_0000,
        &mut stack,
        &mut mxcsr,
        &mut cell,
        &mut host,
    )
    .unwrap();
    assert_eq!(host.interfaces.get(&host.owner_38), Some(&selected));
    assert_eq!(
        host.fixture.events,
        ["sample", "pivot", "scene", "before", "after", "device"]
    );
    let current = phase_device_5c8(&mut host.devices[6], host.timeline, host.controls).unwrap();
    let mut expected_stack = X87Stack::EMPTY;
    let expected_rate = fparkan_x87::control::pose::phase_leaves::movement_rate_28990(
        0x3fc0_0000,
        current.flags,
        divisor,
        &mut expected_stack,
    );
    assert_eq!(
        (*current.rate, *current.phase),
        (expected_rate, 0x4000_0000)
    );
    assert_ne!((*current.rate, *current.phase), (old_rate, old_phase));
    let sentinel = (0x1234_5678, 0x8765_4321);
    (*current.rate, *current.phase) = sentinel;
    host.owner_38 = 0;
    host.fixture.events.clear();
    update_body_phase_59a0(
        &mut state,
        0x3f00_0000,
        &mut stack,
        &mut mxcsr,
        &mut cell,
        &mut host,
    )
    .unwrap();
    assert_eq!(host.fixture.events.last(), Some(&"device"));
    let current = phase_device_5c8(&mut host.devices[6], host.timeline, host.controls).unwrap();
    assert_eq!((*current.rate, *current.phase), sentinel);
    host.owner_38 = CONTROL + 0x10c;
    let error = update_body_phase_59a0(
        &mut state,
        0x3f00_0000,
        &mut stack,
        &mut mxcsr,
        &mut cell,
        &mut host,
    )
    .unwrap_err();
    assert!(error
        .to_string()
        .contains("interface belongs to another owner"));
    let current = phase_device_5c8(&mut host.devices[6], host.timeline, host.controls).unwrap();
    assert_eq!((*current.rate, *current.phase), sentinel);
}
