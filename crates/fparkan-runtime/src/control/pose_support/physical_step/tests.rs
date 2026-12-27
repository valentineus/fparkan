use super::*;
use crate::{
    control::body_phase::BodyPhaseScene,
    control::pose_support::{activation::ActiveSupportContacts, body_attachment::BodyOwner},
    MissionControlOwnerProfileLoadProjectionUnavailableReason,
};
use fparkan_msh::{
    animesh_pose::assembly::OwnedPoseMesh,
    animesh_scene::setter::{SceneArithmetic, SceneSetHost},
    animesh_scene::{SceneMatrixRequest, SceneMatrixSource, SceneTransform},
};
use fparkan_x87::control::pose::{
    activation::{ActivationHistory, ActivationRecord, ActivationScale},
    body_step::{BodyStepMotion, BodyStepState},
    clock::BodyClock,
    interpolation::PoseInterpolationState,
    supports::{SupportGroup, SupportState},
    transition::OwnerPhaseState,
};
use std::num::NonZeroU32;

mod packet {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tools/oracle/control_body_step_owner.rs"
    ));
}

const ONE: u32 = 0x3f80_0000;

struct Host {
    scene: SceneTransform,
    events: Vec<&'static str>,
    fail_scalar: bool,
}

struct Calls<'a> {
    matrix: &'a [u32; 16],
    events: &'a mut Vec<&'static str>,
}

impl SceneSetHost for Calls<'_> {
    fn input_matrix(&self, id: u32) -> Option<&[u32; 16]> {
        (id == 1).then_some(self.matrix)
    }
    fn source_138(&self) -> Option<u32> {
        Some(2)
    }
    fn child_count_14(&self) -> i32 {
        0
    }
    fn child_at_10(&self, _: usize) -> Option<u32> {
        None
    }
    fn notify(
        &mut self,
        receiver: u32,
        source: u32,
        kind: u32,
        _: &mut SceneTransform,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        assert_eq!((receiver, source), (2, 2));
        self.events.push(match kind {
            8 => "before",
            9 => "after",
            _ => panic!("unexpected scene notification {kind}"),
        });
        Ok(())
    }
    fn invalidate_child(
        &mut self,
        _: u32,
        _: &mut SceneTransform,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        panic!("no children")
    }
    fn query(
        &mut self,
        _: SceneMatrixRequest,
        _: &mut SceneTransform,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<SceneMatrixSource, MshError> {
        panic!("no parent or joint")
    }
}

fn missing(receiver: &str) -> MshError {
    MshError::InvalidGeometry(format!("missing test {receiver}"))
}

impl BodyPhaseHost for Host {
    type SceneCalls<'a> = Calls<'a>;

    fn sample_mesh(&mut self) -> Result<&mut OwnedPoseMesh, MshError> {
        self.events.push("sample");
        Err(missing("mesh"))
    }
    fn pivot_mesh(
        &mut self,
    ) -> Result<(&mut OwnedPoseMesh, &fparkan_assets::PreparedModel), MshError> {
        self.events.push("pivot");
        Err(missing("pivot"))
    }
    fn scene_for_publication<'a>(
        &'a mut self,
        matrix: &'a [u32; 16],
    ) -> Result<BodyPhaseScene<'a, Calls<'a>>, MshError> {
        self.events.push("scene");
        Ok(BodyPhaseScene {
            scene: &mut self.scene,
            input_id: NonZeroU32::new(1).unwrap(),
            calls: Calls {
                matrix,
                events: &mut self.events,
            },
        })
    }
    fn device_after_publish(&mut self) -> Result<Option<PhaseDevice<'_>>, MshError> {
        self.events.push("device");
        Ok(None)
    }
}

impl BodyPhysicalHost for Host {
    fn body_scalar_15887(
        &mut self,
        _: &BodyVelocityState,
        _: &mut X87Stack,
        _: &mut u32,
    ) -> Result<u32, MshError> {
        self.events.push("scalar");
        if self.fail_scalar {
            Err(missing("scalar"))
        } else {
            Ok(ONE)
        }
    }
}

fn fixture() -> (BodyOwner, MissionControlOwnerProfile, Host) {
    let mut raw = [0u8; packet::OWNER_BYTES];
    let put = |raw: &mut [u8], offset: usize, word: u32| {
        raw[offset..offset + 4].copy_from_slice(&word.to_le_bytes());
    };
    for (offset, value) in [
        (0x50, 4),
        (0xdc, 1000.0_f32.to_bits()),
        (0xf0, ONE),
        (0xf8, ONE),
        (0x104, 0x10000),
        (0x120, 20.0_f32.to_bits()),
    ] {
        put(&mut raw, offset, value);
    }
    for offset in [0x20c, 0x234, 0x244] {
        put(&mut raw, offset, ONE);
    }
    for offset in [0x264, 0x2a4, 0x2e4] {
        for i in [0, 5, 10, 15] {
            put(&mut raw, offset + 4 * i, ONE);
        }
    }
    let body = packet::read_owner(&raw, false, true);
    let support = SupportState {
        default_key: [0; 5],
        contact_count: 0,
        group_count: 0,
        physical_group_count: 0,
        groups: Vec::new(),
        fallback: SupportGroup::fallback_01220(),
        references: Vec::new(),
        reference_count: 0,
        reference_capacity: 0,
        scale: [ONE; 3],
    };
    let history = ActivationHistory {
        state_index: 0,
        backing: None,
        length: 0,
        capacity: 0,
        physical_count: 0,
        current: ActivationRecord {
            words: [0; 39],
            contacts: ActiveSupportContacts::Raw(0),
        },
    };
    let owner = BodyOwner::new(
        BodyClock {
            enabled: 1,
            now: 1100.0_f32.to_bits(),
            elapsed: 100.0_f32.to_bits(),
            baseline: 0,
        },
        body,
        ActivationScale {
            scale: [ONE; 3],
            product: ONE,
            metrics: [0; 3],
        },
        history,
        support,
    );
    let mut current_words = [ONE; 27];
    current_words[21] = 3;
    let profile = MissionControlOwnerProfile {
        source: fparkan_resource::ResourceKey {
            archive: fparkan_path::normalize_relative(
                b"fixture.rlb",
                fparkan_path::PathPolicy::StrictLegacy,
            )
            .unwrap(),
            name: fparkan_resource::resource_name(b"fixture.ctl"),
            type_id: None,
        },
        unit_component_index: 0,
        native_component_id: 0,
        original_words: [ONE; 27],
        current_words,
        scalars: Default::default(),
        load_projection: Err(
            MissionControlOwnerProfileLoadProjectionUnavailableReason::MissingProfileCacheOnInto,
        ),
        // FCA0 can succeed for class 9 even when the FAC0 projection is unavailable.
        fca0_projection: Ok(()),
    };
    let host = Host {
        scene: SceneTransform {
            parent: None,
            joint: -1,
            provider: None,
            local: [0; 16],
            relative: [0; 16],
            world: [0; 16],
            local_ready: 0,
            relative_ready: 0,
            world_ready: 1,
        },
        events: Vec::new(),
        fail_scalar: false,
    };
    (owner, profile, host)
}

fn step(
    owner: &mut BodyOwner,
    profile: &MissionControlOwnerProfile,
    host: &mut Host,
) -> Result<(), MshError> {
    let mut stack = X87Stack::EMPTY;
    owner.borrow().physical_step_c38c(
        profile,
        &mut [0x1234_5678, 0, 0],
        &mut stack,
        &mut 0x1f80,
        &mut 0,
        &mut 0,
        host,
    )
}

#[test]
fn step_uses_current_profile_and_body_clock_after_queue_application() {
    let (mut owner, profile, mut host) = fixture();
    let clock = owner.clock;
    let start = owner.body.clock;
    step(&mut owner, &profile, &mut host).unwrap();
    assert_eq!(owner.clock, clock);
    assert_eq!(owner.body.phase.start, start);
    assert_ne!(owner.body.clock, start);
    assert_eq!(owner.body.elapsed, 20.0_f32.to_bits());
    assert_eq!(host.events.last(), Some(&"scalar"));
    assert_eq!(
        host.events
            .iter()
            .filter(|&&event| event == "scalar")
            .count(),
        1
    );
}

#[test]
fn missing_mesh_and_scalar_leave_only_earlier_effects() {
    let (mut owner, profile, mut host) = fixture();
    owner.body.phase.mesh_attached = true;
    let before = owner.body.clock;
    assert!(step(&mut owner, &profile, &mut host).is_err());
    assert_eq!(host.events, ["sample"]);
    assert_eq!(owner.body.clock, before);

    owner.body.phase.mesh_attached = false;
    host.events.clear();
    host.fail_scalar = true;
    assert!(step(&mut owner, &profile, &mut host).is_err());
    assert_eq!(host.events.last(), Some(&"scalar"));
    assert_ne!(owner.body.clock, before);
    assert_eq!(owner.body.phase.start, before);
}
