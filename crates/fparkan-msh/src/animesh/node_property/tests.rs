use super::*;
use crate::{oracle, property};
use std::process::Command;

const INPUT: usize = 0x5e0;
const STEP: usize = 0x64;

#[derive(Debug)]
struct Case {
    selectors: [u32; 2],
    address: Option<NodePropertyAddress>,
    scratch: NodePropertyScratch,
    flags: u32,
    link: u32,
    node: u32,
    stage: i32,
    scale: [u32; 3],
    has_rows: bool,
    rows: [u16; 38],
    slots: [[u32; 17]; 19],
    stack: X87Stack,
}

impl Case {
    fn fixture() -> Self {
        // Keep only the query operands. All unrelated slot words and rows are synthetic.
        let mut rows = [0xffff; 38];
        rows[19] = 0x10;
        rows[23] = 15;
        rows[28] = 18;
        let mut slots = [[0; 17]; 19];
        slots[15][12..14].copy_from_slice(&[0x41337564, 0x4056fdd3]);
        slots[18][12..14].copy_from_slice(&[0x4116eaf2, 0x403d314a]);
        Self {
            selectors: [0x0f, 0x10],
            address: None,
            scratch: NodePropertyScratch::new(0x11223344, 0x55667788),
            flags: 0x10,
            link: 0x12345678,
            node: 1,
            stage: 0,
            scale: [0x3f800000; 3],
            has_rows: true,
            rows,
            slots,
            stack: X87Stack::EMPTY,
        }
    }

    fn run(&self) -> [Vec<u8>; 2] {
        let mut packet = self.request();
        run_packet(&mut packet);
        std::array::from_fn(|i| packet[INPUT + i * STEP..INPUT + (i + 1) * STEP].to_vec())
    }
    fn request(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(INPUT + 2 * STEP);
        for word in [
            self.selectors[0],
            self.selectors[1],
            address_code(self.address),
            self.scratch.read(NodePropertyAddress::Geometry),
            self.scratch.read(NodePropertyAddress::Metadata),
            self.flags,
            self.link,
            self.node,
            self.stage as u32,
            self.scale[0],
            self.scale[1],
            self.scale[2],
            u32::from(self.has_rows),
        ] {
            bytes.extend(word.to_le_bytes());
        }
        bytes.extend(self.rows.iter().flat_map(|x| x.to_le_bytes()));
        bytes.extend(self.slots.iter().flatten().flat_map(|x| x.to_le_bytes()));
        bytes.extend(self.stack.status.to_le_bytes());
        bytes.extend(self.stack.tags.to_le_bytes());
        bytes.extend(self.stack.st.iter().flatten());
        assert_eq!(bytes.len(), INPUT);
        bytes.resize(INPUT + 2 * STEP, 0);
        bytes
    }
}

fn run_packet(packet: &mut [u8]) -> u32 {
    let (input, output) = packet.split_at_mut(INPUT);
    let word = |i: usize| crate::read_u32(input, i * 4).unwrap();
    let mut address = match word(2) {
        0 => None,
        1 => Some(NodePropertyAddress::Geometry),
        2 => Some(NodePropertyAddress::Metadata),
        _ => unreachable!(),
    };
    let mut scratch = NodePropertyScratch::new(word(3), word(4));
    let mut res2 = vec![0; 0x8c];
    res2.extend_from_slice(&input[0x80..INPUT - 84]);
    let slots = crate::parse_slots(&res2).unwrap();
    let source = NodePropertySource {
        flags_14: word(5),
        link_18: word(6),
        model_node: word(7),
        current_stage: word(8) as i32,
        scale: [word(9), word(10), word(11)],
        model_nodes: (word(12) != 0).then_some(&input[52..0x80]),
        model_slots: &slots,
    };
    let mut stack = X87Stack {
        status: read_u16(input, INPUT - 84).unwrap(),
        tags: read_u16(input, INPUT - 82).unwrap(),
        ..X87Stack::EMPTY
    };
    stack
        .st
        .as_flattened_mut()
        .copy_from_slice(&input[INPUT - 80..]);
    for (i, step) in output.chunks_exact_mut(STEP).enumerate() {
        let ok =
            node_property_51f0(&mut stack, &mut scratch, source, word(i), &mut address).unwrap();
        let words = [
            u32::from(ok),
            address_code(address),
            scratch.read(NodePropertyAddress::Geometry),
            scratch.read(NodePropertyAddress::Metadata),
        ];
        for (dst, value) in step[..16].chunks_exact_mut(4).zip(words) {
            dst.copy_from_slice(&value.to_le_bytes());
        }
        step[16..18].copy_from_slice(&stack.status.to_le_bytes());
        step[18..20].copy_from_slice(&stack.tags.to_le_bytes());
        step[20..].copy_from_slice(stack.st.as_flattened());
    }
    0
}

fn address_code(address: Option<NodePropertyAddress>) -> u32 {
    match address {
        None => 0,
        Some(NodePropertyAddress::Geometry) => 1,
        Some(NodePropertyAddress::Metadata) => 2,
    }
}

fn words(step: &[u8]) -> [u32; 4] {
    std::array::from_fn(|i| u32::from_le_bytes(step[4 * i..4 * i + 4].try_into().unwrap()))
}

#[test]
fn geometry_and_aliases_match_native_vectors() {
    // Native 0x51f0, stages 0, 1, 2. The last F and 10 share one word.
    for (scale, expected) in [
        (
            [0x3f800000; 3],
            [[0x41337564, 0x4056fdd3], [0x4116eaf2, 0x403d314a]],
        ),
        (
            [0x40000000, 0x40400000, 0x40800000],
            [[0x4286980b, 0x42a13e5e], [0x4262606b, 0x428de4f8]],
        ),
        (
            [0x80000000, 0x7fc12345, 0x7fa54321],
            [[0x7fc12345, 0x7fe54321]; 2],
        ),
    ] {
        for stage in 0..3 {
            let mut case = Case::fixture();
            case.scale = scale;
            case.stage = stage;
            let [f, v] = case.run();
            let pair = if stage == 2 {
                [0, 0]
            } else {
                expected[stage as usize]
            };
            assert_eq!(words(&f), [1, 1, pair[0], 0x55667788]);
            assert_eq!(words(&v), [1, 1, pair[1], 0x55667788]);
        }
    }
    let mut scratch = NodePropertyScratch::default();
    let mut stack = X87Stack::EMPTY;
    let mut out = None;
    let rows = 0x10u16.to_le_bytes();
    let source = NodePropertySource {
        flags_14: 0x10,
        link_18: 0x12345678,
        model_node: 0,
        current_stage: 0,
        scale: [0; 3],
        model_nodes: Some(&rows),
        model_slots: &[],
    };
    assert!(node_property_51f0(&mut stack, &mut scratch, source, 0x0a, &mut out).unwrap());
    let earlier = out.unwrap();
    assert!(node_property_51f0(&mut stack, &mut scratch, source, 0x0d, &mut out).unwrap());
    assert_eq!(scratch.read(earlier), 0x12345678);
    assert!(node_property_51f0(&mut stack, &mut scratch, source, 0x0e, &mut out).unwrap());
    assert_eq!(scratch.read(earlier), 0x10);
}

#[test]
fn unsupported_selectors_and_missing_data() {
    let mut case = Case::fixture();
    case.has_rows = false;
    let [f, v] = case.run();
    assert_eq!(words(&f), [1, 1, 0, 0x55667788]);
    assert_eq!(words(&v), [1, 1, 0, 0x55667788]);

    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(0x3f812345);
    let before = stack;
    let mut scratch = NodePropertyScratch::new(0x12345678, 0x87654321);
    let source = NodePropertySource {
        flags_14: 0,
        link_18: 0,
        model_node: 0,
        current_stage: 0,
        scale: [0; 3],
        model_nodes: None,
        model_slots: &[],
    };
    for selector in (0..=255).chain([0x1000000a, u32::MAX]) {
        if matches!(selector, 0x0a | 0x0d..=0x10) {
            continue;
        }
        let mut out = Some(NodePropertyAddress::Metadata);
        assert!(!node_property_51f0(&mut stack, &mut scratch, source, selector, &mut out).unwrap());
        assert_eq!(out, Some(NodePropertyAddress::Metadata));
        assert_eq!(scratch, NodePropertyScratch::new(0x12345678, 0x87654321));
        assert_eq!(stack, before);
    }
    let mut out = Some(NodePropertyAddress::Geometry);
    assert!(node_property_51f0(&mut stack, &mut scratch, source, 0x0e, &mut out).is_err());
    assert_eq!(out, Some(NodePropertyAddress::Geometry));
    let mut short = source;
    short.model_nodes = Some(&[0, 0]);
    assert!(node_property_51f0(&mut stack, &mut scratch, short, 0x0f, &mut out).is_err());
    let mut missing_slot = Case::fixture();
    missing_slot.rows[23] = 18;
    let raw: Vec<u8> = missing_slot
        .rows
        .iter()
        .flat_map(|x| x.to_le_bytes())
        .collect();
    let source = NodePropertySource {
        model_node: 1,
        model_nodes: Some(&raw),
        ..source
    };
    assert!(node_property_51f0(&mut stack, &mut scratch, source, 0x10, &mut out).is_err());
    assert_eq!(scratch, NodePropertyScratch::new(0, 0x87654321));
    assert_eq!(out, Some(NodePropertyAddress::Geometry));
    assert_eq!(stack, before);
}

#[test]
#[ignore = "requires the x86 animesh_node_property oracle and the GOG AniMesh.dll"]
fn matches_original_batch() {
    let mut cases = Vec::new();
    for scale in [
        [0x3f800000; 3],
        [0x40000000, 0x40400000, 0x40800000],
        [0x80000000, 0x40000000, 0x40400000],
        [0x80000000, 0x7fc12345, 0x7fa54321],
        [1, 0x7f800000, 0xff800000],
    ] {
        for stage in 0..3 {
            for live in [false, true] {
                let mut c = Case::fixture();
                c.scale = scale;
                c.stage = stage;
                if live {
                    c.stack.fld_m32(0x3f812345);
                }
                cases.push(c);
            }
        }
    }
    for selector in (0..=255).chain([0x1000000a, 0x8000000f, u32::MAX]) {
        let mut c = Case::fixture();
        c.selectors = [selector, 0x0b];
        c.address = Some(NodePropertyAddress::Metadata);
        if selector == 0x0e {
            c.node = 0;
            c.rows[0] = 0xf321;
        }
        cases.push(c);
    }
    let mut absent = Case::fixture();
    absent.has_rows = false;
    cases.push(absent);
    let mut metadata = Case::fixture();
    metadata.selectors = [0x0a, 0x0d];
    cases.push(metadata);
    compare_cases(&cases);
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_ANIMESH_NODE_PROPERTY_ORACLE")
        .expect("set oracle executable path");
    let dll = std::env::var_os("FPARKAN_ANIMESH_DLL")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy\AniMesh.dll".into());
    let mut command = Command::new(exe);
    command.arg(dll).arg("--stdio");
    oracle::standalone_results(command, INPUT, 2 * STEP, inputs)
}

fn compare_cases(cases: &[Case]) {
    let inputs: Vec<_> = cases.iter().map(Case::request).collect();
    let results = original(&inputs);
    for (i, (c, (_, packet))) in cases.iter().zip(results).enumerate() {
        let actual = &packet[INPUT..];
        for (j, expected) in c.run().iter().enumerate() {
            let actual = &actual[j * STEP..(j + 1) * STEP];
            assert_eq!(
                expected.as_slice(),
                actual,
                "case {i} step {j} selectors={:x?} scale={:x?} stage={}",
                c.selectors,
                c.scale,
                c.stage
            );
        }
    }
}

#[test]
#[ignore = "requires the x86 node property oracle, AniMesh.dll and licensed model archives"]
fn all_node38_geometry_queries_match_original() {
    use crate::{selected_slot, Group, Lod, NodeId};
    let mut cases = Vec::new();
    crate::tests::validate_licensed_corpus_msh_assets("IS", 435, |model| {
        if model.node_stride != 38 {
            return;
        }
        for node in 0..model.node_count as u32 {
            for stage in 0..3 {
                let mut case = Case::fixture();
                case.rows.fill(0xffff);
                case.stage = stage;
                if let Some(slot) = selected_slot(model, NodeId(node), Lod(stage as u8), Group(0)) {
                    // Move the selected pair to one valid slot in the small fixture.
                    // The complete slot address calculation is tested in animesh_tests.
                    case.rows[23 + stage as usize * 5] = 0;
                    case.slots[0][12..14]
                        .copy_from_slice(&model.slots[slot.0 as usize].opaque[..2]);
                }
                cases.push(case);
            }
        }
    });
    assert_eq!(cases.len(), 5535);
    compare_cases(&cases);
}

#[test]
#[ignore = "requires the x86 node property oracle and GOG AniMesh.dll"]
fn property_sequences_match_original() {
    use proptest::array::{uniform2, uniform3};
    use proptest::prelude::*;

    let selector = prop_oneof![
        5 => prop::sample::select(vec![0x0a, 0x0d, 0x0e, 0x0f, 0x10]),
        1 => any::<u32>(),
    ];
    let number = || {
        prop_oneof![
            3 => any::<u32>(),
            2 => prop::sample::select(vec![
                0, 0x8000_0000, 1, 0x007f_ffff, 0x0080_0000, 0x3f80_0000,
                0x7f7f_ffff, 0x7f80_0000, 0xff80_0000, 0x7f80_0001, 0xffc0_4321,
            ]),
        ]
    };
    property::compare(
        "AniMesh.dll RVA 0x51f0",
        property::seed(0x51f0),
        1024,
        (
            uniform2(selector),
            prop::sample::select(vec![
                None,
                Some(NodePropertyAddress::Geometry),
                Some(NodePropertyAddress::Metadata),
            ]),
            uniform2(any::<u32>()),
            0u32..2,
            0i32..3,
            prop_oneof![4 => 0u16..19, 1 => Just(u16::MAX)],
            uniform3(number()),
            uniform2(number()),
            any::<bool>(),
            any::<bool>(),
            any::<u16>(),
        ),
        |(
            selectors,
            address,
            metadata,
            node,
            stage,
            slot,
            scale,
            geometry,
            present,
            occupied,
            status,
        )| {
            let mut case = Case::fixture();
            case.selectors = selectors;
            case.address = address;
            [case.flags, case.link] = metadata;
            case.node = node;
            case.stage = stage;
            case.scale = scale;
            case.has_rows = present || selectors.contains(&0x0e);
            let row = node as usize * 19;
            case.rows[row] = metadata[0] as u16;
            case.rows[row + stage as usize * 5 + 4] = slot;
            if slot != u16::MAX {
                case.slots[slot as usize][12..14].copy_from_slice(&geometry);
            }
            if occupied {
                case.stack.fld_m32(0x3f81_2345);
            }
            case.stack.status |= status & 0x473f;
            case.request()
        },
        original,
        run_packet,
    );
}
