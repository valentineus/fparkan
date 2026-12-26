use super::*;
use crate::tests::synthetic_node_provider_row;
use fparkan_x87::control::pose::{
    activation::{fallback_activation_words_01220, ActivationRecord},
    supports::{SupportGroup, SupportMember},
};

const ONE: u32 = 0x3f80_0000;

fn support() -> SupportState {
    SupportState {
        default_key: [0, u32::MAX - 1, u32::MAX, u32::MAX, u32::MAX],
        contact_count: 0,
        group_count: 0,
        physical_group_count: 0,
        groups: Vec::new(),
        fallback: SupportGroup::fallback_01220(),
        references: Vec::new(),
        reference_count: 0,
        reference_capacity: 0,
        scale: [ONE; 3],
    }
}

fn history(index: u32) -> ActivationHistory<ActiveSupportContacts> {
    ActivationHistory {
        state_index: index,
        backing: None,
        length: 0,
        capacity: 0,
        physical_count: 0,
        current: ActivationRecord {
            words: [0xcccc_cccc; 39],
            contacts: ActiveSupportContacts::Raw(0xcccc_cccc),
        },
    }
}

struct Allocator;

impl ActivationAllocator for Allocator {
    type Error = Infallible;

    fn allocate_entries(&mut self, capacity: u32) -> Result<Option<Vec<u32>>, Infallible> {
        Ok(Some(vec![0x11aa_eedd; capacity as usize]))
    }
}

#[test]
fn raw_disabled_mesh_scale_updates_the_actual_provider_words() {
    let mut mesh = OwnedPoseMesh::new();
    let (enabled, words) = mesh.scale_parts_mut();
    assert_eq!(*enabled, 0);
    let x = 3.0_f32.to_bits();
    *words = [x, ONE, ONE];
    let mut support = support();
    let mut scale = ActivationScale {
        scale: [ONE; 3],
        product: 2.0_f32.to_bits(),
        metrics: [2.0_f32.to_bits(), (-2.0_f32).to_bits(), 0x8000_0000],
    };
    let mut first = synthetic_node_provider_row(0, 0, ONE);
    first.current_amount_bits = 4.0_f32.to_bits();
    first.processed_amount_bits = 10.0_f32.to_bits();
    let second = synthetic_node_provider_row(1, 0, ONE);
    let mut rows = [first.clone(), second.clone()];
    let mut stack = X87Stack::EMPTY;
    apply_mesh_scale_09ee0(&mut scale, &mut support, &mesh, 1, &mut rows, &mut stack).unwrap();
    assert_eq!(mesh.scale_words(), (0, [x, ONE, ONE]));
    assert_eq!(scale.product, x);
    assert_eq!(scale.scale, [x, ONE, ONE]);
    assert_eq!(support.scale, [x, ONE, ONE]);
    assert_eq!(scale.metrics, [x, (-3.0_f32).to_bits(), 0x8000_0000]);
    first.current_amount_bits = 6.0_f32.to_bits();
    first.processed_amount_bits = 15.0_f32.to_bits();
    assert_eq!(rows, [first, second]);
    assert_eq!(stack.tags, 0xffff);
}

#[test]
fn active_fallback_uses_current_results_and_appends_the_outside_index() {
    let mut support = support();
    support.fallback.words[0x58 / 4 + 4] = 0x8000_0000;
    support.fallback.words[0x94 / 4] = 8;
    let mut history = history(u32::MAX);
    copy_active_support_3192c(&mut history, &support, &mut Allocator).unwrap();
    assert_eq!((history.length, history.capacity), (1, 8));
    assert_eq!(history.backing.as_ref().unwrap()[0], u32::MAX);
    assert_eq!(history.backing.as_ref().unwrap()[1..], [0x11aa_eedd; 7]);
    let mut expected = fallback_activation_words_01220();
    expected[0x58 / 4 + 4] = 0x8000_0000;
    expected[0x94 / 4] = 8;
    assert_eq!(history.current.words, expected);
    assert_eq!(history.current.contacts, ActiveSupportContacts::Raw(0));
    assert_eq!(history.current.contacts.rows(&support), None);
}

#[test]
fn active_copy_uses_the_current_physical_timer_and_shares_contact_rows() {
    let mut support = support();
    support.contact_count = 1;
    support.group_count = 1;
    support.physical_group_count = 1;
    let mut words = [0; 39];
    words[0x94 / 4] = 3;
    support.groups.push(SupportGroup {
        words,
        raw_contact_word: None,
        members: vec![SupportMember {
            words: [0, 0x100, 0, 0],
        }],
    });
    let mut history = history(0);
    copy_active_support_3192c(&mut history, &support, &mut Allocator).unwrap();
    assert_eq!(history.current.words, words);
    assert_eq!(history.current.contacts, ActiveSupportContacts::Group(0));

    support.groups[0].words[0x94 / 4] = 2;
    support.groups[0].members[0].words[1] = 0x200;
    assert_eq!(history.current.words[0x94 / 4], 3);
    assert_eq!(
        history.current.contacts.rows(&support).unwrap()[0].words[1],
        0x200
    );
    copy_active_support_3192c(&mut history, &support, &mut Allocator).unwrap();
    assert_eq!(history.current.words[0x94 / 4], 2);
    assert_eq!(history.current.contacts, ActiveSupportContacts::Group(0));
}

#[test]
fn empty_contacts_copy_the_raw_last_word_with_the_active_record() {
    let mut support = support();
    support.group_count = 1;
    support.physical_group_count = 1;
    support.groups.push(SupportGroup {
        words: [0; 39],
        raw_contact_word: Some(0xdeaf_beef),
        members: Vec::new(),
    });
    let mut history = history(0);
    copy_active_support_3192c(&mut history, &support, &mut Allocator).unwrap();
    assert_eq!(
        history.current.contacts,
        ActiveSupportContacts::Raw(0xdeaf_beef)
    );
    assert!(history.current.contacts.rows(&support).is_none());
    support.groups[0].raw_contact_word = Some(0x8000_0000);
    assert_eq!(
        history.current.contacts,
        ActiveSupportContacts::Raw(0xdeaf_beef)
    );
    copy_active_support_3192c(&mut history, &support, &mut Allocator).unwrap();
    assert_eq!(
        history.current.contacts,
        ActiveSupportContacts::Raw(0x8000_0000)
    );
}

#[test]
#[ignore = "requires GOG AutoDemo and the physical CTLD words captured on entry to 0x19df0"]
fn first_active_record_is_sourced_from_the_captured_physical_table() {
    use crate::{
        create, load_mission_with_init_stubs, EngineServices, MissionMode, MissionRequest,
        MissionStartupInput,
    };
    use fparkan_vfs::DirectoryVfs;
    use std::sync::Arc;

    let path = std::env::var_os("FPARKAN_CONTROL_POSE_ACTIVATION_REPLAY").unwrap();
    let capture = std::fs::read_to_string(path).unwrap();
    let mut lines = capture.lines();
    let mut row = |label| {
        let mut fields = lines.next().unwrap().split_ascii_whitespace();
        assert_eq!(fields.next(), Some(label));
        fields
            .map(|word| u32::from_str_radix(word, 16).unwrap())
            .collect::<Vec<_>>()
    };
    let table = row("TABLE");
    let scale = row("SCALE");
    let source_0 = row("SOURCE_0");
    assert_eq!(source_0.len(), 39);
    assert!(lines.next().is_none());

    let root = std::env::var_os("FPARKAN_GOG_ROOT").expect("GOG root");
    let mut engine = create(EngineServices::new(Arc::new(DirectoryVfs::new(root)))).unwrap();
    load_mission_with_init_stubs(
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
    let mission = engine.loaded.as_ref().unwrap();
    let control = mission.mission_assets.object_component_controls[0][0]
        .as_ref()
        .unwrap();
    let mut support = support();
    super::super::load_support_groups_8b10(&mut support, &control.support);
    assert_eq!(
        table,
        [
            support.physical_group_count,
            support.contact_count,
            control.model_node_count as u32
        ]
    );
    assert_eq!(scale, support.scale);

    let mut history = history(0);
    copy_active_support_3192c(&mut history, &support, &mut Allocator).unwrap();
    assert_eq!(history.current.words.as_slice(), source_0.as_slice());
    assert_eq!(history.current.contacts, ActiveSupportContacts::Group(0));
    assert_eq!(
        history.current.contacts.rows(&support).unwrap().len(),
        support.contact_count as usize
    );
    let original = support.groups[0].members[0].words[1];
    support.groups[0].members[0].words[1] ^= 0x80;
    assert_eq!(
        history.current.contacts.rows(&support).unwrap()[0].words[1],
        original ^ 0x80
    );
    support.groups[0].words[0x58 / 4 + 4] ^= 0x8000_0000;
    assert_eq!(history.current.words.as_slice(), source_0.as_slice());
}
