use super::*;
use crate::control::pose::{
    activation::{ActivationHistory, ActivationRecord},
    supports::{SupportMember, SupportReference},
};
use crate::{oracle, property};
use proptest::prelude::*;
use std::{convert::Infallible, path::PathBuf, process::Command};

const REQUEST: usize = 2568;
const RESPONSE: usize = 1420;
const ACTIVE: usize = 40;
const RECORDS: usize = 196;
const MEMBERS: usize = 1132;
const FALLBACK: usize = 1516;
const FALLBACK_MEMBERS: usize = 1672;
const REFERENCES: usize = 1736;
const VELOCITY: usize = 2104;
const INCOMING: usize = 2128;
const PREDECESSORS: usize = 2272;
const DISTANCES: usize = 2304;
const VISITED: usize = 2336;
const QUEUE: usize = 2344;
const FP: usize = 2472;
const OUT_RECORDS: usize = REQUEST + 32;
const OUT_FALLBACK: usize = OUT_RECORDS + 6 * 39 * 4;
const OUT_PREDECESSORS: usize = OUT_FALLBACK + 39 * 4;
const OUT_DISTANCES: usize = OUT_PREDECESSORS + 32;
const OUT_VISITED: usize = OUT_DISTANCES + 32;
const OUT_QUEUE: usize = OUT_VISITED + 8;
const OUT_FP: usize = OUT_QUEUE + 128;

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}
fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}
fn put_words(bytes: &mut [u8], at: usize, values: &[u32]) {
    for (i, &value) in values.iter().enumerate() {
        put(bytes, at + i * 4, value);
    }
}
fn words<const N: usize>(bytes: &[u8], at: usize) -> [u32; N] {
    std::array::from_fn(|i| word(bytes, at + i * 4))
}
fn put_fp(bytes: &mut [u8], at: usize, stack: &X87Stack, mxcsr: u32) {
    put_words(
        bytes,
        at,
        &[
            0x007f,
            u32::from(stack.status),
            u32::from(stack.tags),
            mxcsr,
        ],
    );
    bytes[at + 16..at + 96].copy_from_slice(stack.st.as_flattened());
}
fn read_fp(bytes: &[u8], at: usize) -> (X87Stack, u32) {
    assert_eq!(word(bytes, at), 0x007f);
    (
        X87Stack {
            status: word(bytes, at + 4).try_into().unwrap(),
            tags: word(bytes, at + 8).try_into().unwrap(),
            st: std::array::from_fn(|i| {
                bytes[at + 16 + i * 10..at + 26 + i * 10]
                    .try_into()
                    .unwrap()
            }),
        },
        word(bytes, at + 12),
    )
}

struct Allocator;
impl ActivationAllocator for Allocator {
    type Error = Infallible;
    fn allocate_entries(&mut self, capacity: u32) -> Result<Option<Vec<u32>>, Infallible> {
        Ok(Some(vec![
            0xfeed_0000;
            capacity.wrapping_mul(4) as usize / 4
        ]))
    }
}

fn support_group(words: [u32; 39], members: [[u32; 4]; 4]) -> SupportGroup {
    SupportGroup {
        words,
        raw_contact_word: Some(0),
        members: members.map(|words| SupportMember { words }).to_vec(),
    }
}

fn rust_result(bytes: &mut [u8]) -> u32 {
    let count = word(bytes, 0);
    let groups = word(bytes, 4);
    let current = word(bytes, 8);
    let action = word(bytes, 12);
    let reference_count = word(bytes, 16);
    let alias = word(bytes, 20);
    let length = word(bytes, 24);
    let capacity = word(bytes, 28);
    let reserved = word(bytes, 32);
    let eax = word(bytes, 36);
    let active: [u32; 39] = words(bytes, ACTIVE);
    let records: [[u32; 39]; 6] = std::array::from_fn(|i| words(bytes, RECORDS + i * 156));
    let members: [[[u32; 4]; 4]; 6] =
        std::array::from_fn(|i| std::array::from_fn(|j| words(bytes, MEMBERS + (i * 4 + j) * 16)));
    let fallback_words = words(bytes, FALLBACK);
    let fallback_members = std::array::from_fn(|i| words(bytes, FALLBACK_MEMBERS + i * 16));
    let references = (0..4)
        .map(|i| SupportReference {
            words: words(bytes, REFERENCES + i * 92),
        })
        .collect();
    let velocity: [u32; 6] = words(bytes, VELOCITY);
    let incoming: [u32; 36] = words(bytes, INCOMING);
    let mut predecessors: [u32; 8] = words(bytes, PREDECESSORS);
    let mut distances: [u32; 8] = words(bytes, DISTANCES);
    let mut visited: [u8; 8] = bytes[VISITED..VISITED + 8].try_into().unwrap();
    let queue: [u32; 32] = words(bytes, QUEUE);
    let (mut stack, mxcsr) = read_fp(bytes, FP);
    let contacts = if alias == u32::MAX {
        ActiveSupportContacts::Raw(0)
    } else {
        ActiveSupportContacts::Group(alias)
    };
    let mut history = ActivationHistory {
        state_index: current,
        backing: (capacity != 0).then(|| queue[..capacity as usize].to_vec()),
        length,
        capacity,
        physical_count: count,
        current: ActivationRecord {
            words: active,
            contacts,
        },
    };
    let mut support = SupportState {
        default_key: [0; 5],
        contact_count: 4,
        group_count: groups,
        physical_group_count: count,
        groups: (0..count as usize)
            .map(|i| support_group(records[i], members[i]))
            .collect(),
        fallback: support_group(fallback_words, fallback_members),
        references,
        reference_count,
        reference_capacity: 4,
        scale: [0; 3],
    };
    let selected = select_drive_state_51c0(
        &mut history,
        &mut support,
        &mut DriveRouteGraph {
            count,
            incoming: &incoming,
            predecessors: &mut predecessors,
            distances: &mut distances,
            visited: &mut visited,
        },
        velocity[..3].try_into().unwrap(),
        velocity[3..].try_into().unwrap(),
        action,
        &mut stack,
        &mut Allocator,
    )
    .unwrap();
    assert_eq!(
        history.current,
        ActivationRecord {
            words: active,
            contacts
        }
    );
    assert_eq!(history.state_index, current);
    let changed = history.capacity != capacity;
    let defined = if changed {
        length.max(history.length)
    } else {
        history.capacity
    };
    put_words(
        bytes,
        REQUEST,
        &[
            history.length,
            history.capacity,
            u32::from(history.backing.is_some()),
            u32::from(changed),
            reserved,
            defined,
            1,
            if selected.is_none() { eax } else { 0 },
        ],
    );
    for i in 0..6 {
        let value = support
            .groups
            .get(i)
            .map_or(&records[i], |group| &group.words);
        put_words(bytes, OUT_RECORDS + i * 156, value);
    }
    put_words(bytes, OUT_FALLBACK, &support.fallback.words);
    put_words(bytes, OUT_PREDECESSORS, &predecessors);
    put_words(bytes, OUT_DISTANCES, &distances);
    bytes[OUT_VISITED..OUT_VISITED + 8].copy_from_slice(&visited);
    if defined != 0 {
        put_words(
            bytes,
            OUT_QUEUE,
            &history.backing.as_ref().unwrap()[..defined as usize],
        );
    }
    put_fp(bytes, OUT_FP, &stack, mxcsr);
    0
}

#[derive(Clone)]
struct Case {
    count: u32,
    groups: u32,
    current: u32,
    action: u32,
    reference_count: u32,
    alias: u32,
    length: u32,
    capacity: u32,
    reserved: u32,
    eax: u32,
    active: [u32; 39],
    records: [[u32; 39]; 6],
    members: [[[u32; 4]; 4]; 6],
    fallback: [u32; 39],
    fallback_members: [[u32; 4]; 4],
    references: [[u32; 23]; 4],
    velocity: [u32; 6],
    incoming: [u32; 36],
    predecessors: [u32; 8],
    distances: [u32; 8],
    visited: [u8; 8],
    queue: [u32; 32],
    stack: X87Stack,
    mxcsr: u32,
}

fn record() -> [u32; 39] {
    let mut words = [0; 39];
    words[1] = 1;
    words[37] = 1;
    words[38] = u32::MAX;
    words
}

impl Case {
    fn new(count: u32, current: u32) -> Self {
        let mut value = Self {
            count,
            groups: count,
            current,
            action: 0,
            reference_count: 0,
            alias: if count == 0 { u32::MAX } else { current },
            length: 0,
            capacity: 8,
            reserved: 0x1234_5678,
            eax: 0x8765_4321,
            active: record(),
            records: std::array::from_fn(|i| {
                let mut row = record();
                row[37] = i as u32 + 2;
                row
            }),
            members: [[[0; 4]; 4]; 6],
            fallback: record(),
            fallback_members: [[0; 4]; 4],
            references: [[0; 23]; 4],
            velocity: [0; 6],
            incoming: [SENTINEL; 36],
            predecessors: std::array::from_fn(|i| 0xa0 + i as u32),
            distances: std::array::from_fn(|i| 0xb0 + i as u32),
            visited: std::array::from_fn(|i| 0xc0 + i as u8),
            queue: std::array::from_fn(|i| 0xd0 + i as u32),
            stack: X87Stack::EMPTY,
            mxcsr: 0x1f80,
        };
        for i in 0..count as usize {
            value.incoming[i * count as usize + i] = 0;
        }
        value
    }
    fn reject_active(&mut self) {
        self.active[0] = 1;
        self.active[9] = 0x3f80_0000;
        self.active[12] = 0x4000_0000;
    }
    fn packet(&self) -> Vec<u8> {
        let mut bytes = vec![0; REQUEST + RESPONSE];
        put_words(
            &mut bytes,
            0,
            &[
                self.count,
                self.groups,
                self.current,
                self.action,
                self.reference_count,
                self.alias,
                self.length,
                self.capacity,
                self.reserved,
                self.eax,
            ],
        );
        put_words(&mut bytes, ACTIVE, &self.active);
        for i in 0..6 {
            put_words(&mut bytes, RECORDS + i * 156, &self.records[i]);
            for j in 0..4 {
                put_words(&mut bytes, MEMBERS + (i * 4 + j) * 16, &self.members[i][j]);
            }
        }
        put_words(&mut bytes, FALLBACK, &self.fallback);
        for i in 0..4 {
            put_words(
                &mut bytes,
                FALLBACK_MEMBERS + i * 16,
                &self.fallback_members[i],
            );
            put_words(&mut bytes, REFERENCES + i * 92, &self.references[i]);
        }
        put_words(&mut bytes, VELOCITY, &self.velocity);
        put_words(&mut bytes, INCOMING, &self.incoming);
        put_words(&mut bytes, PREDECESSORS, &self.predecessors);
        put_words(&mut bytes, DISTANCES, &self.distances);
        bytes[VISITED..VISITED + 8].copy_from_slice(&self.visited);
        put_words(&mut bytes, QUEUE, &self.queue);
        put_fp(&mut bytes, FP, &self.stack, self.mxcsr);
        bytes
    }
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_DRIVE_SELECTOR_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
                "../../target/oracle/control-drive-selection/selector/control-drive-selector.exe",
            )
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Control.dll"));
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

fn stack_seed(seed: u8) -> X87Stack {
    let mut stack = X87Stack::EMPTY;
    match seed {
        0 => {}
        1 => stack.fld_m32(0x3fc0_0000),
        2 => {
            stack.fld_m32(0x8000_0000);
            stack.fld_m32(0x7fc0_1234);
        }
        3 => {
            stack.fld_m32(1);
            stack.fcomp_m32(0);
            stack.fld_m32(0x3f80_0000);
        }
        _ => unreachable!(),
    }
    stack
}

#[test]
fn winner_rebuilds_queue_then_decrements_only_its_physical_timer() {
    let mut case = Case::new(2, 0);
    case.reject_active();
    case.incoming[2] = 0x3f80_0000;
    let mut packet = case.packet();
    rust_result(&mut packet);
    assert_eq!((word(&packet, REQUEST), word(&packet, OUT_QUEUE)), (1, 1));
    assert_eq!(word(&packet, OUT_RECORDS + 37 * 4), 2);
    assert_eq!(word(&packet, OUT_RECORDS + 156 + 37 * 4), 2);
}

#[test]
fn disabled_gate_preserves_queue_timers_and_x87() {
    let mut case = Case::new(2, 0);
    case.active[1] &= !1;
    case.stack = stack_seed(2);
    let mut packet = case.packet();
    rust_result(&mut packet);
    assert_eq!(word(&packet, REQUEST + 28), case.eax);
    assert_eq!(&packet[OUT_FP..OUT_FP + 96], &packet[FP..FP + 96]);
    assert_eq!(
        &packet[OUT_RECORDS..OUT_RECORDS + 6 * 156],
        &packet[RECORDS..RECORDS + 6 * 156]
    );
    assert_eq!((word(&packet, REQUEST), word(&packet, REQUEST + 4)), (0, 8));
}

#[test]
fn fallback_and_zero_groups_keep_existing_queue_and_preserve_special_timers() {
    for timer in [0, 1, u32::MAX] {
        let mut case = Case::new(0, 9);
        case.fallback[37] = timer;
        case.length = 7;
        let mut packet = case.packet();
        rust_result(&mut packet);
        assert_eq!(word(&packet, REQUEST), 8);
        assert_eq!(word(&packet, OUT_QUEUE + 7 * 4), 9);
        assert_eq!(
            word(&packet, OUT_FALLBACK + 37 * 4),
            timer.saturating_sub(u32::from(timer == 1))
        );
    }
}

#[test]
fn equal_cost_candidates_keep_the_first_record() {
    let mut case = Case::new(3, 0);
    case.reject_active();
    case.incoming[3] = 0x3f80_0000;
    case.incoming[6] = 0x3f80_0000;
    let mut packet = case.packet();
    rust_result(&mut packet);
    assert_eq!(word(&packet, OUT_QUEUE), 1);
    assert_eq!(word(&packet, OUT_RECORDS + 156 + 37 * 4), 2);
    assert_eq!(word(&packet, OUT_RECORDS + 312 + 37 * 4), 4);
}

#[test]
fn missing_timer_record_preserves_the_completed_queue_write() {
    let active = ActivationRecord {
        words: record(),
        contacts: ActiveSupportContacts::Raw(0),
    };
    let mut history = ActivationHistory {
        state_index: 0,
        backing: None,
        length: 0,
        capacity: 0,
        physical_count: 1,
        current: active,
    };
    let mut support = SupportState {
        default_key: [0; 5],
        contact_count: 0,
        group_count: 0,
        physical_group_count: 1,
        groups: Vec::new(),
        fallback: support_group(record(), [[0; 4]; 4]),
        references: Vec::new(),
        reference_count: 0,
        reference_capacity: 0,
        scale: [0; 3],
    };
    let mut stack = X87Stack::EMPTY;
    assert_eq!(
        select_drive_state_51c0(
            &mut history,
            &mut support,
            &mut DriveRouteGraph {
                count: 1,
                incoming: &[],
                predecessors: &mut [],
                distances: &mut [],
                visited: &mut []
            },
            [0; 3],
            [0; 3],
            0,
            &mut stack,
            &mut Allocator,
        ),
        Err(DriveSelectorError::MissingGroup(0))
    );
    assert_eq!(history.length, 1);
    assert_eq!(history.backing.unwrap()[0], 0);
}

#[test]
fn missing_active_contact_stops_before_queue_and_timer() {
    let active = ActivationRecord {
        words: record(),
        contacts: ActiveSupportContacts::Raw(0),
    };
    let mut history = ActivationHistory {
        state_index: 0,
        backing: None,
        length: 0,
        capacity: 0,
        physical_count: 0,
        current: active,
    };
    let mut support = SupportState {
        default_key: [0; 5],
        contact_count: 1,
        group_count: 0,
        physical_group_count: 0,
        groups: Vec::new(),
        fallback: support_group(record(), [[0; 4]; 4]),
        references: vec![SupportReference::default()],
        reference_count: 1,
        reference_capacity: 1,
        scale: [0; 3],
    };
    let mut stack = X87Stack::EMPTY;
    assert_eq!(
        select_drive_state_51c0(
            &mut history,
            &mut support,
            &mut DriveRouteGraph {
                count: 0,
                incoming: &[],
                predecessors: &mut [],
                distances: &mut [],
                visited: &mut []
            },
            [0; 3],
            [0; 3],
            0,
            &mut stack,
            &mut Allocator,
        ),
        Err(DriveSelectorError::Predicate(
            DriveSelectionError::MissingContact { index: 0 }
        ))
    );
    assert_eq!((history.length, history.capacity), (0, 0));
    assert_eq!(support.fallback.words[37], 1);
}

fn fixed_cases() -> Vec<Case> {
    let mut cases = Vec::new();
    let mut tie = Case::new(3, 0);
    tie.reject_active();
    tie.incoming[3] = 0x3f80_0000;
    tie.incoming[6] = 0x3f80_0000;
    cases.push(tie);
    let mut fallback = Case::new(0, 0);
    fallback.groups = 2;
    fallback.reject_active();
    cases.push(fallback);
    let mut extra_groups = Case::new(2, 0);
    extra_groups.groups = 4;
    extra_groups.reject_active();
    extra_groups.fallback[1] = 0;
    cases.push(extra_groups);
    for count in 0..=4 {
        for groups in 0..=count {
            for current in 0..count.max(1) {
                for pattern in 0..12 {
                    let mut case = Case::new(count, current);
                    case.groups = groups;
                    case.stack = stack_seed((pattern % 4) as u8);
                    case.length = if pattern & 1 != 0 { 7 } else { 0 };
                    if pattern & 2 != 0 {
                        case.capacity = 0;
                        case.length = 0;
                    }
                    if pattern & 4 != 0 {
                        case.active[1] &= !1;
                    }
                    if pattern & 8 != 0 {
                        case.reject_active();
                    }
                    for row in 0..count as usize {
                        for col in 0..count as usize {
                            case.incoming[row * count as usize + col] = if row == col {
                                0
                            } else {
                                match pattern % 4 {
                                    0 => SENTINEL,
                                    1 => 0x3f80_0000,
                                    2 => ((row + col + 1) as f32).to_bits(),
                                    _ => [0x7fc0_1234, 0x7f80_0001, 0xbf80_0000][(row + col) % 3],
                                }
                            };
                        }
                        case.records[row][37] = [0, 1, u32::MAX, 2][(row + pattern as usize) % 4];
                        if (row + pattern as usize) % 3 == 0 {
                            case.records[row][1] = 0;
                        }
                    }
                    cases.push(case);
                }
            }
        }
    }
    cases
}

#[test]
#[ignore = "requires the x86 Control drive selector oracle and GOG DLLs"]
fn fixed_cases_match_original() {
    let inputs: Vec<_> = fixed_cases().iter().map(Case::packet).collect();
    for (i, (input, (returned, expected))) in inputs.iter().zip(original(&inputs)).enumerate() {
        let mut actual = input.clone();
        assert_eq!(rust_result(&mut actual), returned, "case {i}");
        assert_eq!(actual, expected, "case {i}");
    }
}

fn bits() -> impl Strategy<Value = u32> {
    prop_oneof![
        4 => prop::sample::select(vec![0, 0x8000_0000, 1, 0x8000_0001, 0x007f_ffff,
            0x0080_0000, 0x3f80_0000, 0xbf80_0000, SENTINEL, 0x7f80_0000,
            0xff80_0000, 0x7fc0_1234, 0xffc0_1234, 0x7f80_0001, 0xff80_0001]),
        4 => (-64i32..=64).prop_map(|v| ((v as f32) / 8.0).to_bits()),
        2 => any::<u32>(),
    ]
}

#[test]
#[ignore = "requires the x86 Control drive selector oracle and GOG DLLs"]
fn generated_cases_match_original() {
    let strategy = || {
        (
            (0u32..=6, any::<u32>(), any::<u32>(), any::<u32>(), 0u8..8),
            (0u32..=12, 0u32..=8, any::<u32>(), any::<u32>()),
            (
                prop::collection::vec(any::<u32>(), 42),
                prop::collection::vec(bits(), 36),
                prop::collection::vec(bits(), 6),
                prop::collection::vec(any::<u8>(), 8),
                prop::collection::vec(any::<u32>(), 32),
            ),
            (
                0u8..4,
                prop::sample::select(vec![0x1f80u32, 0x1fa2, 0x9f80]),
            ),
        )
    };
    for seed in [property::seed(0x51c0), property::seed(0x51c1)] {
        property::compare(
            "Control.dll RVA 0x51c0",
            seed,
            512,
            strategy(),
            |(
                (count, current, groups, action, mode),
                (length, extra, alias, reference_count),
                (controls, incoming, velocity, visited, queue),
                (fp, mxcsr),
            )| {
                let n = count.max(1);
                let mut case = Case::new(count, current % n);
                case.groups = groups % (count + 1);
                case.action = action;
                case.alias = if count == 0 { u32::MAX } else { alias % count };
                case.reference_count = if count == 0 { 0 } else { reference_count % 5 };
                case.length = length;
                case.capacity = length + extra;
                case.reserved = controls[0];
                case.eax = controls[1];
                if mode & 1 == 0 {
                    case.active[1] &= !1;
                }
                if mode & 2 != 0 {
                    case.reject_active();
                }
                if mode & 4 != 0 {
                    case.active[38] = action;
                }
                for i in 0..6 {
                    let c = &controls[2 + i * 6..2 + (i + 1) * 6];
                    case.records[i][0] = if c[0] & 1 != 0 { 1 } else { 0 };
                    case.records[i][1] = c[1];
                    case.records[i][9] = if c[2] & 1 != 0 {
                        0x3f80_0000
                    } else {
                        0xbf80_0000
                    };
                    case.records[i][12] = 0x4000_0000;
                    case.records[i][37] = [0, 1, u32::MAX, c[3]][(c[4] & 3) as usize];
                    case.records[i][38] = if c[5] & 1 != 0 { action } else { u32::MAX };
                    for j in 0..4 {
                        case.members[i][j][1] = ((c[(j + 1) % 6] >> 4) & 3) << 8;
                    }
                }
                for i in 0..4 {
                    case.references[i][22] = ((controls[i] >> 8) & 1) << 8;
                }
                case.incoming.copy_from_slice(&incoming);
                case.velocity.copy_from_slice(&velocity);
                case.visited.copy_from_slice(&visited);
                case.queue.copy_from_slice(&queue);
                case.stack = stack_seed(fp);
                case.mxcsr = mxcsr;
                case.packet()
            },
            original,
            rust_result,
        );
    }
}

mod live;
