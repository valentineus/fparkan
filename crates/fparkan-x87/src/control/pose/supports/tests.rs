use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const REQUEST: usize = 508;
const RESPONSE: usize = 6940; // Native return word followed by the response.
const SCRATCH: u32 = 0x6e62_9529;
const MAX_EVENTS: usize = 48;

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn words<const N: usize>(bytes: &[u8], at: usize) -> [u32; N] {
    std::array::from_fn(|i| word(bytes, at + 4 * i))
}

fn put(bytes: &mut [u8], at: usize, values: &[u32]) {
    for (i, value) in values.iter().enumerate() {
        bytes[at + 4 * i..at + 4 * i + 4].copy_from_slice(&value.to_le_bytes());
    }
}

fn read_stack(bytes: &[u8], at: usize) -> X87Stack {
    let short = |i| u16::from_le_bytes(bytes[at + i..at + i + 2].try_into().unwrap());
    assert_eq!(short(0), 0x007f);
    X87Stack {
        status: short(4),
        tags: short(8),
        st: std::array::from_fn(|i| {
            bytes[at + 28 + i * 10..at + 38 + i * 10]
                .try_into()
                .unwrap()
        }),
    }
}

fn put_stack(bytes: &mut [u8], at: usize, stack: &X87Stack) {
    bytes[at..at + 2].copy_from_slice(&0x007f_u16.to_le_bytes());
    bytes[at + 4..at + 6].copy_from_slice(&stack.status.to_le_bytes());
    bytes[at + 8..at + 10].copy_from_slice(&stack.tags.to_le_bytes());
    bytes[at + 28..at + 108].copy_from_slice(stack.st.as_flattened());
}

struct Host {
    points: [SupportPoint; 2],
    matrices: [[u32; 16]; 2],
    flags: [u32; 2],
    pivots: [[u32; 3]; 2],
    alpha: u32,
    mxcsr: u32,
    fail_allocation: bool,
    events: Vec<(u32, [u32; 4], u32, X87Stack)>,
}

impl Host {
    fn record(&mut self, kind: u32, args: [u32; 4], stack: &X87Stack) {
        self.events.push((kind, args, self.mxcsr, *stack));
    }
}

impl SupportsHost for Host {
    type Error = ();

    fn set_endpoints(
        &mut self,
        a: [u32; 2],
        b: [u32; 2],
        stack: &mut X87Stack,
        mxcsr: &mut u32,
        _: &mut u32,
    ) -> Result<(), ()> {
        self.mxcsr = *mxcsr;
        self.record(5, [a[0], a[1], b[0], b[1]], stack);
        Ok(())
    }

    fn set_sample(
        &mut self,
        a: u32,
        b: u32,
        stack: &mut X87Stack,
        mxcsr: &mut u32,
        _: &mut u32,
    ) -> Result<(), ()> {
        self.mxcsr = *mxcsr;
        self.record(4, [a, b, 0, 0], stack);
        self.alpha = a;
        Ok(())
    }

    fn query_pivot(
        &mut self,
        out: &mut [u32; 3],
        stack: &mut X87Stack,
        mxcsr: &mut u32,
        _: &mut u32,
    ) -> Result<(), ()> {
        self.mxcsr = *mxcsr;
        self.record(6, [0, 1, 0, 0], stack);
        *out = self.pivots[usize::from(self.alpha == ONE)];
        Ok(())
    }

    fn node_flags(&mut self, node: u32, stack: &mut X87Stack) -> Result<u32, ()> {
        self.record(2, [node, 0, 0, 0], stack);
        self.flags.get(node as usize).copied().ok_or(())
    }

    fn set_node_flags(
        &mut self,
        node: u32,
        mode: u32,
        mask: u32,
        stack: &mut X87Stack,
    ) -> Result<(), ()> {
        self.record(3, [node, mode, mask, 0], stack);
        let flags = self.flags.get_mut(node as usize).ok_or(())?;
        if mode & 1 != 0 {
            *flags &= !mask;
        } else {
            *flags |= mask;
        }
        Ok(())
    }

    fn lookup_point(&mut self, id: u32) -> Result<Option<SupportPoint>, ()> {
        Ok(self.points.get(id as usize).copied())
    }

    fn node_matrix(
        &mut self,
        node: u32,
        mode: u32,
        stack: &mut X87Stack,
        mxcsr: &mut u32,
        _: &mut u32,
    ) -> Result<Option<[u32; 16]>, ()> {
        self.mxcsr = *mxcsr;
        self.record(1, [node, mode, 1, 0], stack);
        if mode != 0 {
            return Err(());
        }
        self.matrices
            .get(node as usize)
            .copied()
            .map(Some)
            .ok_or(())
    }

    fn allocate_references(&mut self, capacity: u32) -> Result<Option<Vec<SupportReference>>, ()> {
        if self.fail_allocation {
            return Ok(None);
        }
        Ok(Some(vec![SupportReference::default(); capacity as usize]))
    }
}

fn evaluate(input: &[u8]) -> Vec<u8> {
    assert_eq!(input.len(), REQUEST);
    let groups: [SupportGroup; 3] = std::array::from_fn(|i| {
        let at = 16 + i * 48;
        let mut record = [0; 39];
        record[3..7].copy_from_slice(&words::<4>(input, at));
        SupportGroup {
            words: record,
            raw_contact_word: Some(0),
            members: (0..2)
                .map(|j| SupportMember {
                    words: words(input, at + 16 + j * 16),
                })
                .collect(),
        }
    });
    let points = std::array::from_fn(|i| {
        let at = 160 + 32 * i;
        SupportPoint {
            point: CameraPoint {
                node: word(input, at),
                position: words(input, at + 8),
                direction: words(input, at + 20),
            },
            authored_node_08: word(input, at + 4),
        }
    });
    let capacity = word(input, 12);
    let mut groups = Vec::from(groups);
    let fallback = groups.pop().unwrap();
    let mut state = SupportState {
        default_key: [0; 5],
        contact_count: word(input, 8),
        group_count: word(input, 0),
        physical_group_count: word(input, 4),
        groups,
        fallback,
        references: vec![
            SupportReference {
                words: [0xb7b7_b7b7; 23]
            };
            capacity as usize
        ],
        reference_count: 0,
        reference_capacity: capacity,
        scale: words(input, 360),
    };
    let mut mxcsr = word(input, 396);
    let mut stack = read_stack(input, 400);
    let mut host = Host {
        points,
        matrices: [words(input, 224), words(input, 288)],
        flags: words(input, 352),
        pivots: [words(input, 372), words(input, 384)],
        alpha: 0,
        mxcsr,
        fail_allocation: false,
        events: Vec::new(),
    };
    let mut cell = 0;
    update_supports_19df0(
        &mut state,
        &SupportScratch {
            retained: [SCRATCH; 6],
            tail: SCRATCH,
        },
        &mut stack,
        &mut mxcsr,
        &mut cell,
        &mut host,
    )
    .unwrap();
    let mut output = vec![0; RESPONSE];
    let out = &mut output[4..];
    put(
        out,
        0,
        &[
            state.reference_count,
            state.reference_capacity,
            host.events.len() as u32,
        ],
    );
    put(out, 12, &state.default_key);
    for i in 0..state.reference_count as usize {
        put(out, 32 + i * 92, &state.references[i].words);
    }
    for (i, group) in state
        .groups
        .iter()
        .chain(std::iter::once(&state.fallback))
        .enumerate()
    {
        put(out, 216 + i * 56, group.result());
        for (j, member) in group.members.iter().enumerate() {
            put(out, 384 + (i * 2 + j) * 16, &member.words);
        }
    }
    put(out, 480, &host.flags);
    put(out, 488, &[mxcsr]);
    put_stack(out, 492, &stack);
    for (i, (kind, args, csr, fp)) in host.events.iter().enumerate() {
        assert!(i < MAX_EVENTS);
        let at = 600 + i * 132;
        put(out, at, &[*kind]);
        put(out, at + 4, args);
        put(out, at + 20, &[*csr]);
        put_stack(out, at + 24, fp);
    }
    output
}

fn run(packet: &mut [u8]) -> u32 {
    let mut output = evaluate(&packet[..REQUEST]);
    let capacity = word(packet, 12);
    if capacity < 4 {
        for i in preserved_slots(capacity)..word(&output, 4) as usize {
            output[4 + 32 + i * 92 + 91] = 0;
        }
    }
    packet[REQUEST..].copy_from_slice(&output);
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_POSE_SUPPORT_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/oracle/animesh-pose-20261226/initial/pose-support/control-pose-support.exe"));
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("AniMesh.dll"));
    let mut results = oracle::standalone_results(command, REQUEST, RESPONSE, inputs);
    // Allocation padding has no defined value. Preserve and compare all bytes
    // of pre-existing slots and all initialized fields of newly allocated ones.
    for (input, (_, output)) in inputs.iter().zip(&mut results) {
        let preserved = preserved_slots(word(input, 12));
        for i in preserved..word(output, REQUEST + 4) as usize {
            output[REQUEST + 4 + 32 + i * 92 + 91] = 0;
        }
    }
    results
}

fn preserved_slots(capacity: u32) -> usize {
    match capacity {
        0 => 0,
        2 => 1,
        _ => 2,
    }
}

fn fixture(
    states: u32,
    physical: u32,
    contacts: u32,
    capacity: u32,
    heading: u32,
    swap: bool,
    pivot: u32,
) -> Vec<u8> {
    let mut input = vec![0; REQUEST + RESPONSE];
    put(&mut input, 0, &[states, physical, contacts, capacity]);
    let layouts = [
        [0, 0, ONE, ONE, 0, 0x125, 3, 0, 1, 0x125, 4, 0],
        [ONE, ONE, 0, 0, 0, 0x204, 3, 0, 1, 0x20, 4, 0],
        [0, 0, ONE, ONE, 0, 0x20, 3, 0, 1, 2, 4, 0],
    ];
    for (i, layout) in layouts.iter().enumerate() {
        put(&mut input, 16 + 48 * i, layout);
    }
    put(
        &mut input,
        160,
        &[
            0,
            u32::from(swap),
            0x3e80_0000,
            0,
            0xbe00_0000,
            0,
            0,
            ONE,
            1,
            u32::from(!swap),
            0xbe80_0000,
            0,
            0xbe00_0000,
            0,
            0,
            ONE,
        ],
    );
    let matrix = [ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, heading, 0, 0, 0, 0, ONE];
    put(&mut input, 224, &matrix);
    put(&mut input, 288, &matrix);
    put(
        &mut input,
        352,
        &[
            8,
            0,
            ONE,
            ONE,
            ONE,
            0,
            0,
            pivot,
            0,
            0x3d80_0000,
            0x3e00_0000,
            0x1f80,
        ],
    );
    put_stack(&mut input, 400, &X87Stack::EMPTY);
    input
}

#[test]
fn fixed_boundaries_preserve_contacts_and_call_order() {
    let input = fixture(1, 1, 2, 4, ONE, true, 0x3e80_0000);
    let output = evaluate(&input[..REQUEST]);
    let out = &output[4..];
    assert_eq!(words::<3>(out, 0), [2, 4, 26]);
    assert_eq!(words::<5>(out, 12), DEFAULT_KEY);
    assert_eq!(word(out, 32 + 4), 0);
    assert_eq!(word(out, 32 + 91) & 0xff, 0xb7); // low byte of adjacent word
    assert_eq!(word(out, 480), 0x18);
    assert_eq!(word(out, 484), 0x10);
    assert_eq!(word(out, 600), 5);
    assert_eq!(word(out, 600 + 132), 4);
    assert_eq!(word(out, 600 + 264), 6);
}

#[test]
fn allocation_failure_keeps_the_count_and_earlier_node_change() {
    let point = SupportPoint {
        point: CameraPoint {
            node: 0,
            position: [0; 3],
            direction: [0, 0, ONE],
        },
        authored_node_08: 0,
    };
    let mut identity = [0; 16];
    for i in [0, 5, 10, 15] {
        identity[i] = ONE;
    }
    let mut host = Host {
        points: [point; 2],
        matrices: [identity; 2],
        flags: [8, 0],
        pivots: [[0; 3]; 2],
        alpha: 0,
        mxcsr: 0x1f80,
        fail_allocation: true,
        events: Vec::new(),
    };
    let mut state = SupportState {
        default_key: [0xdead_beef; 5],
        contact_count: 1,
        group_count: 0,
        physical_group_count: 0,
        groups: Vec::new(),
        fallback: SupportGroup {
            members: vec![SupportMember::default()],
            ..SupportGroup::fallback_01220()
        },
        references: Vec::new(),
        reference_count: 0,
        reference_capacity: 0,
        scale: [ONE; 3],
    };
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut cell = 0;
    assert_eq!(
        update_supports_19df0(
            &mut state,
            &SupportScratch::default(),
            &mut stack,
            &mut mxcsr,
            &mut cell,
            &mut host
        ),
        Err(SupportsError::ReferenceStorage {
            index: 0,
            capacity: 0
        })
    );
    assert_eq!(state.default_key, DEFAULT_KEY);
    assert_eq!((state.reference_count, state.reference_capacity), (1, 0));
    assert_eq!(host.flags[0], 0);
    assert_eq!(
        host.events.iter().map(|event| event.0).collect::<Vec<_>>(),
        [5, 4, 6, 2, 3, 1, 1]
    );
}

#[test]
#[ignore = "requires the 32-bit control-pose-support.exe and GOG DLLs"]
fn support_native_vectors_match() {
    let cases = [
        (0, 0, 0, 4, ONE, false, 0),
        (1, 1, 2, 4, ONE, false, 0),
        (2, 2, 2, 4, 0x3f70_a3d7, false, 0),
        (1, 0, 2, 0, ONE, false, 0),
        (1, 1, 2, 2, 0xbdcc_cccd, false, 0),
        (1, 1, 2, 4, ONE, true, 0x3e80_0000),
        (1, 1, 2, 4, 0x3f73_3333, false, 0x3e80_0000),
        (1, 1, 2, 4, 0x3f73_3334, false, 0x3e80_0000),
        (1, 1, 2, 4, 0x7fc0_4321, false, 0),
    ];
    let inputs: Vec<_> = cases
        .into_iter()
        .map(|(s, p, c, k, h, w, z)| fixture(s, p, c, k, h, w, z))
        .collect();
    for (case, (input, (ret, expected))) in inputs.iter().zip(original(&inputs)).enumerate() {
        let mut actual = input.clone();
        assert_eq!(run(&mut actual), ret);
        let mismatch = actual.iter().zip(&expected).position(|(a, b)| a != b);
        if let Some(i) = mismatch {
            panic!(
                "case {case}, byte {i:#x}, original {:02x}, Rust {:02x}",
                expected[i], actual[i]
            );
        }
    }
}

#[test]
#[ignore = "requires the 32-bit control-pose-support.exe and GOG DLLs"]
fn support_property_matches_original() {
    let float = prop_oneof![
        6 => any::<u32>().prop_map(|v| (v & 0x807f_ffff) | 0x3f00_0000),
        2 => proptest::sample::select(vec![0, 0x8000_0000, ONE, 0xbf80_0000,
            0x3f73_3333, 0x3f73_3334, 0x7fc0_4321, 0x7f80_0000, 0xff80_0000]),
    ];
    let strategy = (
        (0_u32..3, 0_u32..3, 0_u32..3, any::<bool>()),
        proptest::sample::select(vec![0, 2, 4]),
        proptest::array::uniform6(any::<u32>().prop_map(|v| v & 0x103f)),
        proptest::array::uniform4(float.clone()),
        any::<u16>(),
        any::<bool>(),
    );
    for seed in [property::seed(0x19df0), property::seed(0x1b4f0)] {
        property::compare(
            "Control.dll RVA 0x19df0",
            seed,
            256,
            strategy.clone(),
            |((s, c, physical, swap), capacity, flags, values, status, occupied)| {
                let mut input =
                    fixture(s, physical.min(s), c, capacity, values[0], swap, values[1]);
                for group in 0..3 {
                    for contact in 0..2 {
                        put(
                            &mut input,
                            16 + group * 48 + 16 + contact * 16 + 4,
                            &[flags[group * 2 + contact]],
                        );
                    }
                }
                // The scale, point positions and directions vary independently.
                put(
                    &mut input,
                    168,
                    &[
                        values[2], values[3], values[1], values[0], values[2], values[3],
                    ],
                );
                put(
                    &mut input,
                    200,
                    &[
                        values[3], values[2], values[0], values[1], values[3], values[2],
                    ],
                );
                put(&mut input, 360, &[values[2], values[3], ONE]);
                let mut stack = X87Stack::EMPTY;
                if occupied {
                    stack.tags = 0x3fff;
                    stack.st[0][7..].copy_from_slice(&[0x80, 0xff, 0x3f]);
                }
                stack.status = (status & 0x473f) | if occupied { 0x3800 } else { 0 };
                put_stack(&mut input, 400, &stack);
                input
            },
            original,
            run,
        );
    }
}
