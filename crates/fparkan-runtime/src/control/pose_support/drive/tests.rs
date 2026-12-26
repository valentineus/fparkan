use super::*;
use fparkan_x87::control::pose::{
    activation::{ActivationHistory, ActivationRecord, ActivationScale},
    body_step::{BodyStepMotion, BodyStepState},
    clock::BodyClock,
    interpolation::PoseInterpolationState,
    supports::{ActiveSupportContacts, SupportGroup, SupportMember, SupportState},
    transition::OwnerPhaseState,
};
use std::convert::Infallible;

mod owner_packet {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tools/oracle/control_body_step_owner.rs"
    ));
}

struct NoAllocation;

impl ActivationAllocator for NoAllocation {
    type Error = Infallible;

    fn allocate_entries(&mut self, _: u32) -> Result<Option<Vec<u32>>, Infallible> {
        panic!("the existing physical queue has space")
    }
}

#[test]
fn applying_the_head_publishes_its_effect_and_body_fields_from_the_physical_record() {
    let mut clock = BodyClock::new();
    let mut body = owner_packet::read_owner(&[0xa5; owner_packet::OWNER_BYTES], true, true);
    let before = body;
    let mut scale = ActivationScale {
        scale: [0x3f80_0000; 3],
        product: 0x3f80_0000,
        metrics: [0; 3],
    };
    let mut history = ActivationHistory {
        state_index: 0,
        backing: Some(vec![1, 0, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66]),
        length: 2,
        capacity: 8,
        physical_count: 2,
        current: ActivationRecord {
            words: [0; 39],
            contacts: ActiveSupportContacts::Raw(0),
        },
    };
    let words = std::array::from_fn(|index| 0x100 + index as u32);
    let mut support = SupportState {
        default_key: [0; 5],
        contact_count: 1,
        group_count: 2,
        physical_group_count: 2,
        groups: vec![
            SupportGroup::fallback_01220(),
            SupportGroup {
                words,
                raw_contact_word: None,
                members: vec![SupportMember {
                    words: [2, 0x100, 0, 0x8000_0000],
                }],
            },
        ],
        fallback: SupportGroup::fallback_01220(),
        references: Vec::new(),
        reference_count: 0,
        reference_capacity: 0,
        scale: [0x3f80_0000; 3],
    };
    let mut state = BodyAttachmentState {
        clock: &mut clock,
        body: &mut body,
        scale: &mut scale,
        history: &mut history,
        support: &mut support,
    };
    assert_eq!(
        state.consume_drive_queue(&mut NoAllocation).unwrap(),
        Some(BodyDriveActivation {
            ordinal: 1,
            effect_group: 0x124
        })
    );
    assert_eq!(state.history.current.words, words);
    assert_eq!(
        state.history.current.contacts,
        ActiveSupportContacts::Group(1)
    );
    assert_eq!(
        state.history.current.contacts.rows(state.support).unwrap()[0].words[3],
        0x8000_0000
    );
    assert_eq!(state.history.length, 1);
    assert_eq!(
        state.history.backing.as_deref(),
        Some(&[0, 0, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66][..])
    );
    assert_eq!(state.body.phase.pose.flags, 0x101);
    assert_eq!(state.body.selectors, 0x102);
    assert_eq!(state.body.mesh_rotation_first, [0x103, 0x104]);
    assert_eq!(state.body.mesh_rotation_second, [0x105, 0x106]);
    assert_eq!((state.body.blend, state.body.elapsed), (0x107, 0x108));
    assert_eq!(state.body.lower, [0x109, 0x10a, 0x10b]);
    assert_eq!(state.body.upper, [0x10c, 0x10d, 0x10e]);
    assert_eq!(state.body.first_direction, [0x116, 0x117, 0x118]);
    assert_eq!(state.body.first_duration, 0x119);
    assert_eq!(state.body.phase.pose.old_pivot, [0x11a, 0x11b, 0x11c]);
    assert_eq!(state.body.second_direction, [0x11d, 0x11e, 0x11f]);
    assert_eq!(state.body.second_duration, 0x120);
    assert_eq!(state.body.phase.pose.new_pivot, [0x121, 0x122, 0x123]);
    assert_eq!(state.body.phase.pose.published, before.phase.pose.published);
    assert_eq!(state.body.motion, before.motion);
    assert_eq!(state.body.clock, before.clock);
}
