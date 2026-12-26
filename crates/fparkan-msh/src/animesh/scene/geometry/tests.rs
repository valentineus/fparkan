use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::path::{Path, PathBuf};
use std::process::Command;

const REQUEST: usize = 244;
const REPLY: usize = 188;
const MATRIX_BASE: u32 = 0x0010_0000;

struct Host {
    model: [u32; 16],
    world: [u32; 16],
    slot: Option<GeometrySlot>,
    scale: Option<[u32; 3]>,
    refreshes: u32,
}

impl GeometryHost for Host {
    fn matrix_table(&self) -> NodeMatrixTable {
        NodeMatrixTable {
            base: MATRIX_BASE,
            count: 1,
        }
    }

    fn refresh_pose(
        &mut self,
        _table: &mut NodeMatrixTable,
        _arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        self.refreshes += 1;
        Ok(())
    }

    fn matrix(&self, address: u32) -> Option<&[u32; 16]> {
        match address.checked_sub(MATRIX_BASE)? {
            0x20 => Some(&self.world),
            0x60 => Some(&self.model),
            _ => None,
        }
    }

    fn slot(&self, node: u32) -> Result<Option<GeometrySlot>, MshError> {
        assert_eq!(node, 0);
        Ok(self.slot)
    }

    fn scale(&self) -> Option<[u32; 3]> {
        self.scale
    }
}

fn word(bytes: &[u8], index: usize) -> u32 {
    u32::from_le_bytes(bytes[index * 4..index * 4 + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], index: usize, value: u32) {
    bytes[index * 4..index * 4 + 4].copy_from_slice(&value.to_le_bytes());
}

fn matrix_fixture(mut matrix: [u32; 16], selector: u32, slot: u32) -> [u32; 16] {
    // Keep the input untouched in the selected slot. Give the other slots
    // distinct translations and a half turn around their respective axes.
    if selector != slot {
        let slot_offset = slot as f32;
        for (axis, coordinate) in [11.0 + slot_offset, -21.0 - slot_offset, 31.0 + slot_offset]
            .into_iter()
            .enumerate()
        {
            if axis as u32 != slot {
                for word in &mut matrix[axis * 4..axis * 4 + 3] {
                    *word ^= 0x8000_0000;
                }
            }
            let previous = &mut matrix[3 + axis * 4];
            let bits = coordinate.to_bits();
            *previous = if *previous == bits {
                bits ^ 0x8000_0000
            } else {
                bits
            };
        }
    }
    matrix
}

fn run(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + REPLY);
    let kind = word(bytes, 0);
    let selector = word(bytes, 1);
    let has_slot = word(bytes, 2);
    let scaled = word(bytes, 3);
    let options = std::array::from_fn(|i| word(bytes, 4 + i));
    let scale = std::array::from_fn(|i| word(bytes, 8 + i));
    let matrix = std::array::from_fn(|i| word(bytes, 11 + i));
    let bounds: [u32; 10] = std::array::from_fn(|i| word(bytes, 27 + i));
    let mut output: [u32; 24] = std::array::from_fn(|i| word(bytes, 37 + i));
    assert!(kind <= 1 && selector <= 2 && has_slot <= 1 && scaled <= 1 && options[3] == 1);
    let mut host = Host {
        model: matrix_fixture(matrix, selector, 0),
        world: matrix_fixture(matrix, selector, 2),
        slot: (has_slot != 0).then_some(GeometrySlot {
            minimum: bounds[..3].try_into().unwrap(),
            maximum: bounds[3..6].try_into().unwrap(),
            sphere: bounds[6..].try_into().unwrap(),
        }),
        scale: (scaled != 0).then_some(scale),
        refreshes: 0,
    };
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut cell = 0;
    let mut arithmetic = SceneArithmetic {
        stack: &mut stack,
        mxcsr: &mut mxcsr,
        cell: &mut cell,
    };
    let eax = if kind == 0 {
        let mut sphere: [u32; 4] = output[..4].try_into().unwrap();
        let eax = mesh_sphere_f3b0(
            &mut host,
            [0, 0],
            selector,
            options,
            &mut sphere,
            &mut arithmetic,
        )
        .unwrap();
        output[..4].copy_from_slice(&sphere);
        match eax {
            GeometrySphereEax::Word(value) => value,
            GeometrySphereEax::Output => panic!("mode 1 returns a data word"),
        }
    } else {
        let mut corners = std::array::from_fn(|i| output[3 * i..3 * i + 3].try_into().unwrap());
        mesh_corners_f760(
            &mut host,
            [0, 0],
            selector,
            options,
            &mut corners,
            &mut arithmetic,
        )
        .unwrap();
        for (destination, corner) in output.chunks_exact_mut(3).zip(corners) {
            destination.copy_from_slice(&corner);
        }
        0
    };
    assert_eq!(host.refreshes, u32::from(selector != 1));
    let reply = &mut bytes[REQUEST..];
    put(reply, 0, eax);
    for (i, value) in output.into_iter().enumerate() {
        put(reply, i + 1, value);
    }
    reply[100..102].copy_from_slice(&0x007f_u16.to_le_bytes());
    reply[102..104].copy_from_slice(&stack.status.to_le_bytes());
    reply[104..106].copy_from_slice(&stack.tags.to_le_bytes());
    reply[106..108].fill(0);
    for (destination, register) in reply[108..188].chunks_exact_mut(10).zip(stack.st) {
        destination.copy_from_slice(&register);
    }
    0
}

fn packet(words: [u32; 61]) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + REPLY];
    for (i, value) in words.into_iter().enumerate() {
        put(&mut bytes, i, value);
    }
    bytes
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_ANIMESH_GEOMETRY_ORACLE").unwrap_or_else(|| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/oracle/animesh-pose-20261226/geometry/animesh_geometry.exe")
            .into_os_string()
    });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| PathBuf::from("C:/GOG Games/Parkan - Iron Strategy").into_os_string());
    let mut command = Command::new(exe);
    command.arg(Path::new(&root).join("AniMesh.dll"));
    oracle::standalone_results(command, REQUEST, REPLY, inputs)
}

fn fixed_inputs() -> Vec<Vec<u8>> {
    let mut cases = Vec::new();
    for kind in 0..2 {
        for selector in 0..3 {
            for has_slot in 0..2 {
                for scaled in 0..2 {
                    let mut words = [0; 61];
                    words[..4].copy_from_slice(&[kind, selector, has_slot, scaled]);
                    words[7] = 1;
                    words[8..11].copy_from_slice(&[0x4000_0000, 0xbf80_0000, 0x4040_0000]);
                    words[11..27].copy_from_slice(&IDENTITY);
                    words[14] = 0x4020_0000;
                    words[18] = 0xc080_0000;
                    words[22] = 0x3f00_0000;
                    words[27..37].copy_from_slice(&[
                        0xbf80_0000,
                        0xc000_0000,
                        0xc040_0000,
                        0x3f80_0000,
                        0x4000_0000,
                        0x4040_0000,
                        0x3f00_0000,
                        0xbf00_0000,
                        0x3e80_0000,
                        0x3fc0_0000,
                    ]);
                    words[37..].fill(0xa5a5_a5a5);
                    cases.push(packet(words));
                }
            }
        }
    }
    cases
}

#[test]
fn box_order_is_native() {
    let mut stack = X87Stack::EMPTY;
    let corners = corners::box_corners_11850([0; 3], [0x3f80_0000; 3], &mut stack);
    assert_eq!(corners[2], [0x3f80_0000, 0x3f80_0000, 0]);
    assert_eq!(corners[4], [0, 0x3f80_0000, 0x3f80_0000]);
    assert_eq!(corners[7], [0x3f80_0000; 3]);
}

#[test]
fn all_mode_one_paths_have_expected_callbacks() {
    for mut input in fixed_inputs() {
        run(&mut input);
    }
}

#[test]
#[ignore = "requires GOG AniMesh.dll and the standalone x86 fixture"]
fn fixed_vectors_match_original_full() {
    let inputs = fixed_inputs();
    for (i, (mut input, (eax, expected))) in
        inputs.iter().cloned().zip(original(&inputs)).enumerate()
    {
        assert_eq!(run(&mut input), eax, "case {i} return");
        assert_eq!(input, expected, "case {i} memory");
    }
}

fn float_bits() -> impl Strategy<Value = u32> {
    prop_oneof![
        8 => any::<u32>(),
        1 => Just(0),
        1 => Just(0x8000_0000),
        1 => Just(0x3f80_0000),
        1 => Just(0xbf80_0000),
        1 => Just(0x7f80_0000),
        1 => Just(0x7fc0_1234),
        1 => Just(0x7f80_1234),
        1 => Just(1),
    ]
}

#[test]
#[ignore = "requires GOG AniMesh.dll and the standalone x86 fixture"]
fn generated_vectors_match_original_full() {
    property::compare(
        "AniMesh.dll RVA 0xf3b0/0xf760 mode 1",
        property::seed(0xf3b0),
        1024,
        (
            0_u32..2,
            0_u32..3,
            0_u32..2,
            0_u32..2,
            prop::collection::vec(float_bits(), 56),
        ),
        |(kind, selector, has_slot, scaled, values)| {
            let mut words = [0; 61];
            words[..4].copy_from_slice(&[kind, selector, has_slot, scaled]);
            words[4..7].copy_from_slice(&values[..3]);
            words[7] = 1;
            words[8..].copy_from_slice(&values[3..]);
            packet(words)
        },
        original,
        run,
    );
}

const AGGREGATE_REQUEST: usize = 908;
const AGGREGATE_REPLY: usize = 196;

#[derive(Clone, Copy)]
struct AggregateNode {
    flags: u16,
    parent: u32,
    slot: Option<GeometrySlot>,
    model: [u32; 16],
    world: [u32; 16],
}

struct AggregateHost {
    nodes: [AggregateNode; 4],
    count: u32,
    scene: [[u32; 16]; 3],
    spheres: [[u32; 4]; 2],
    corners: [[[u32; 3]; 8]; 2],
    scale: Option<[u32; 3]>,
}

impl GeometryHost for AggregateHost {
    fn matrix_table(&self) -> NodeMatrixTable {
        NodeMatrixTable {
            base: MATRIX_BASE,
            count: self.count,
        }
    }
    fn refresh_pose(
        &mut self,
        _table: &mut NodeMatrixTable,
        _arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        Ok(())
    }
    fn matrix(&self, address: u32) -> Option<&[u32; 16]> {
        let relative = address.checked_sub(MATRIX_BASE)?;
        let node = relative / 0x130;
        let fields = self
            .nodes
            .get(node as usize)
            .filter(|_| node < self.count)?;
        match relative % 0x130 {
            0x20 => Some(&fields.world),
            0x60 => Some(&fields.model),
            _ => None,
        }
    }
    fn slot(&self, node: u32) -> Result<Option<GeometrySlot>, MshError> {
        Ok(self.nodes[node as usize].slot)
    }
    fn scale(&self) -> Option<[u32; 3]> {
        self.scale
    }
    fn scene_matrix(
        &mut self,
        selector: u32,
        _arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<[u32; 16], MshError> {
        Ok(self.scene[selector as usize])
    }
    fn root_sphere(&self, filtered: bool) -> Result<[u32; 4], MshError> {
        Ok(self.spheres[usize::from(filtered)])
    }
    fn root_corners(&self, filtered: bool) -> Result<[[u32; 3]; 8], MshError> {
        Ok(self.corners[usize::from(filtered)])
    }
    fn node_flags(&self, node: u32) -> Result<u16, MshError> {
        Ok(self.nodes[node as usize].flags)
    }
    fn node_parent(&self, node: u32) -> Result<u32, MshError> {
        Ok(self.nodes[node as usize].parent)
    }
}

fn aggregate_run(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), AGGREGATE_REQUEST + AGGREGATE_REPLY);
    let kind = word(bytes, 0);
    let selector = word(bytes, 1);
    let node = word(bytes, 2);
    let count = word(bytes, 3);
    let scaled = word(bytes, 4);
    let options = std::array::from_fn(|i| word(bytes, 5 + i));
    let scale = std::array::from_fn(|i| word(bytes, 9 + i));
    let mut mxcsr = word(bytes, 12);
    let scene = std::array::from_fn(|i| word(bytes, 13 + i));
    let spheres = std::array::from_fn(|j| std::array::from_fn(|i| word(bytes, 29 + 4 * j + i)));
    let corners = std::array::from_fn(|j| {
        std::array::from_fn(|k| std::array::from_fn(|i| word(bytes, 37 + 24 * j + 3 * k + i)))
    });
    let nodes = std::array::from_fn(|n| {
        let at = 85 + 29 * n;
        let bounds: [u32; 10] = std::array::from_fn(|i| word(bytes, at + 19 + i));
        let matrix = std::array::from_fn(|i| word(bytes, at + 3 + i));
        AggregateNode {
            flags: word(bytes, at) as u16,
            parent: word(bytes, at + 1),
            slot: (word(bytes, at + 2) != 0).then_some(GeometrySlot {
                minimum: bounds[..3].try_into().unwrap(),
                maximum: bounds[3..6].try_into().unwrap(),
                sphere: bounds[6..].try_into().unwrap(),
            }),
            model: matrix_fixture(matrix, selector, 0),
            world: matrix_fixture(matrix, selector, 2),
        }
    });
    assert!(kind <= 1 && selector <= 2 && count > 0 && count <= 4 && node < count && scaled <= 1);
    let mut host = AggregateHost {
        nodes,
        count,
        scene: std::array::from_fn(|slot| matrix_fixture(scene, selector, slot as u32)),
        spheres,
        corners,
        scale: (scaled != 0).then_some(scale),
    };
    let mut output: [u32; 24] = std::array::from_fn(|i| word(bytes, 201 + i));
    let descriptor_word = word(bytes, 225);
    let options_word = word(bytes, 226);
    let mut stack = X87Stack::EMPTY;
    let mut cell = 0;
    let mut arithmetic = SceneArithmetic {
        stack: &mut stack,
        mxcsr: &mut mxcsr,
        cell: &mut cell,
    };
    let (eax, is_output) = if kind == 0 {
        let mut sphere: [u32; 4] = output[..4].try_into().unwrap();
        let result = mesh_sphere_f3b0(
            &mut host,
            [0, node],
            selector,
            options,
            &mut sphere,
            &mut arithmetic,
        )
        .unwrap();
        output[..4].copy_from_slice(&sphere);
        match result {
            GeometrySphereEax::Word(value) => (value, 0),
            GeometrySphereEax::Output => (0, 1),
        }
    } else {
        let mut corners = std::array::from_fn(|i| output[3 * i..3 * i + 3].try_into().unwrap());
        if descriptor_word == 0 && options_word == 0 {
            mesh_corners_f760(
                &mut host,
                [0, node],
                selector,
                options,
                &mut corners,
                &mut arithmetic,
            )
            .unwrap();
        } else {
            let descriptor = descriptor_word
                .checked_sub(1)
                .map(|offset| CornerArgument::OutputOffset(offset as usize))
                .unwrap_or(CornerArgument::Words([0, node]));
            let options = options_word
                .checked_sub(1)
                .map(|offset| CornerArgument::OutputOffset(offset as usize))
                .unwrap_or(CornerArgument::Words(options));
            mesh_corners_overlapping_f760(
                &mut host,
                descriptor,
                selector,
                options,
                &mut corners,
                &mut arithmetic,
            )
            .unwrap();
        }
        for (dst, corner) in output.chunks_exact_mut(3).zip(corners) {
            dst.copy_from_slice(&corner);
        }
        (0, 0)
    };
    let reply = &mut bytes[AGGREGATE_REQUEST..];
    put(reply, 0, eax);
    put(reply, 1, is_output);
    for (i, value) in output.into_iter().enumerate() {
        put(reply, i + 2, value);
    }
    reply[104..106].copy_from_slice(&0x007f_u16.to_le_bytes());
    reply[106..108].copy_from_slice(&stack.status.to_le_bytes());
    reply[108..110].copy_from_slice(&stack.tags.to_le_bytes());
    reply[110..112].fill(0);
    for (dst, register) in reply[112..192].chunks_exact_mut(10).zip(stack.st) {
        dst.copy_from_slice(&register);
    }
    reply[192..196].copy_from_slice(&mxcsr.to_le_bytes());
    0
}

fn aggregate_original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_ANIMESH_GEOMETRY_ORACLE").unwrap_or_else(|| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/oracle/animesh-pose-20261226/geometry/animesh_geometry.exe")
            .into_os_string()
    });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| PathBuf::from("C:/GOG Games/Parkan - Iron Strategy").into_os_string());
    let mut command = Command::new(exe);
    command
        .arg(Path::new(&root).join("AniMesh.dll"))
        .arg("--aggregate");
    oracle::standalone_results(command, AGGREGATE_REQUEST, AGGREGATE_REPLY, inputs)
}

fn aggregate_packet(words: [u32; 225]) -> Vec<u8> {
    let mut bytes = vec![0; AGGREGATE_REQUEST + AGGREGATE_REPLY];
    for (i, word) in words.into_iter().enumerate() {
        put(&mut bytes, i, word);
    }
    bytes
}

fn overlapping_queries() -> [Vec<u8>; 2] {
    let mut common = [0; 225];
    common[..13].copy_from_slice(&[1, 0, 0, 2, 0, 0xfff, 0, 0, 1, 0, 0, 0, 0x9f80]);
    common[13..29].copy_from_slice(&IDENTITY);
    for (axis, position) in [100.0f32, 200.0, 300.0].into_iter().enumerate() {
        common[16 + 4 * axis] = position.to_bits();
    }
    for i in 0..24 {
        common[37 + i] = (1.0 + i as f32).to_bits();
    }
    for (index, translation) in [0.0f32, 10.0].into_iter().enumerate() {
        let node = 85 + index * 29;
        common[node + 1] = if index == 0 { u32::MAX } else { 0 };
        common[node + 3..node + 19].copy_from_slice(&IDENTITY);
        common[node + 6] = translation.to_bits();
    }
    let mut options = aggregate_packet(common);
    for word_index in 0..4 {
        put(&mut options, 201 + word_index, common[5 + word_index]);
    }
    put(&mut options, 226, 1);

    common[2] = 1;
    common[8] = 2;
    common[201] = 0x5971_7741;
    common[202] = 1;
    let mut descriptor = aggregate_packet(common);
    put(&mut descriptor, 225, 1);
    [options, descriptor]
}

#[test]
fn publishes_corners_before_rereading_overlapping_arguments() {
    let expected = [
        0x42ca0000, 0x434a0000, 0x43978000, 0x42d00000, 0x434d0000, 0x43990000, 0x42d60000,
        0x43500000, 0x439a8000, 0x42dc0000, 0x43530000, 0x439c0000, 0x42e20000, 0x43560000,
        0x439d8000, 0x42e80000, 0x43590000, 0x439f0000, 0x42ee0000, 0x435c0000, 0x43a08000,
        0x42f40000, 0x435f0000, 0x43a20000,
    ];
    for mut input in overlapping_queries() {
        aggregate_run(&mut input);
        let output = std::array::from_fn(|i| word(&input[AGGREGATE_REQUEST..], 2 + i));
        assert_eq!(output, expected);
    }
}

#[test]
#[ignore = "requires GOG AniMesh.dll and the standalone x86 fixture"]
fn overlapping_arguments_match_original_full() {
    let inputs = overlapping_queries();
    for (index, (mut input, (eax, expected))) in inputs
        .iter()
        .cloned()
        .zip(aggregate_original(&inputs))
        .enumerate()
    {
        assert_eq!(aggregate_run(&mut input), eax, "case {index} return");
        assert_eq!(input, expected, "case {index} memory and arithmetic state");
    }
}

fn aggregate_fixed() -> Vec<Vec<u8>> {
    let mut cases = Vec::new();
    for kind in 0..2 {
        for (node, mode, required, excluded, root_flags, own_flags) in [
            (0, 2, 0, 0, 0, 0),
            (0, 2, 0, 1, 0, 0),
            (1, 0, 0, 0, 0, 0),
            (1, 0, 0, 0, 4, 0),
            (1, 2, 0, 0, 4, 0),
            (1, 0, 0, 0, 0, 16),
            (1, 0, 0x8000, 0, 0, 0),
            (1, 0, 0, 0x8000, 0, 0),
        ] {
            for (scaled, has_slot) in [(0, 0), (0, 1), (1, 1)] {
                let mut words = [0; 225];
                words[..13].copy_from_slice(&[
                    kind,
                    0,
                    node,
                    4,
                    scaled,
                    0xfff,
                    required,
                    excluded,
                    mode,
                    0x4000_0000,
                    0xc040_0000,
                    0x3f00_0000,
                    0x9f80,
                ]);
                words[13..29].copy_from_slice(&IDENTITY);
                words[16] = 0x42c8_0000;
                for i in 29..85 {
                    words[i] = (i as f32 + 1.0).to_bits();
                }
                for n in 0..4 {
                    let at = 85 + n * 29;
                    words[at] = match n {
                        0 => root_flags,
                        1 => own_flags,
                        3 => 0x8000,
                        _ => 0,
                    };
                    words[at + 1] = match n {
                        0 => u32::MAX,
                        2 => 1,
                        3 => 2,
                        _ => 0,
                    };
                    words[at + 2] = has_slot;
                    words[at + 3..at + 19].copy_from_slice(&IDENTITY);
                    words[at + 3] = 0;
                    words[at + 4] = 0xbf80_0000;
                    words[at + 7] = 0x3f80_0000;
                    words[at + 8] = 0;
                    words[at + 6] = ((n * 10) as f32).to_bits();
                    for i in 0..10 {
                        words[at + 19 + i] = (i as f32 - 3.0 + n as f32).to_bits();
                    }
                }
                words[201..].fill(0xa5a5_a5a5);
                cases.push(aggregate_packet(words));
            }
        }
    }
    cases
}

#[test]
#[ignore = "requires GOG AniMesh.dll and the standalone x86 fixture"]
fn aggregate_fixed_match_original_full() {
    let inputs = aggregate_fixed();
    for (i, (mut input, (eax, expected))) in inputs
        .iter()
        .cloned()
        .zip(aggregate_original(&inputs))
        .enumerate()
    {
        assert_eq!(aggregate_run(&mut input), eax, "case {i} return");
        assert_eq!(input, expected, "case {i} memory");
    }
}

#[test]
#[ignore = "requires GOG AniMesh.dll and the standalone x86 fixture"]
fn aggregate_generated_match_original_full() {
    let flags = prop_oneof![
        4 => Just(0_u16),
        2 => Just(4_u16),
        2 => Just(16_u16),
        1 => Just(0x8000_u16),
        3 => any::<u16>(),
    ];
    let options = prop_oneof![
        3 => Just([0xfff, 0, 1, 2]),
        2 => (0_u32..16, 0_u32..16, 0_u32..3)
            .prop_map(|(required, excluded, mode)| [0xfff, required, excluded, mode]),
        2 => (any::<u32>(), any::<u16>(), any::<u16>(), any::<u32>())
            .prop_map(|(first, required, excluded, mode)| {
                [first, u32::from(required), u32::from(excluded), mode]
            }),
    ];
    let mxcsr = prop_oneof![
        Just(0x1f80_u32),
        Just(0x9f80),
        Just(0x3f80),
        Just(0x5f80),
        Just(0x7f80),
        Just(0x1fbf),
    ];
    property::compare(
        "AniMesh.dll RVA 0xf3b0/0xf760 aggregate",
        property::seed(0xf760),
        1024,
        (
            0_u32..2,
            0_u32..3,
            1_u32..5,
            any::<u32>(),
            any::<bool>(),
            options,
            mxcsr,
            prop::collection::vec((flags, 0_u32..5, any::<bool>()), 4),
            prop::collection::vec(float_bits(), 212),
            prop::array::uniform3(float_bits()),
        ),
        |(kind, selector, count, node_seed, scaled, options, mxcsr, nodes, values, scale)| {
            let mut words = [0; 225];
            words[..5].copy_from_slice(&[
                kind,
                selector,
                node_seed % count,
                count,
                u32::from(scaled),
            ]);
            words[5..9].copy_from_slice(&options);
            words[9..12].copy_from_slice(&scale);
            words[12] = mxcsr;
            words[13..].copy_from_slice(&values);
            for (n, (flags, parent, has_slot)) in nodes.into_iter().enumerate() {
                let at = 85 + 29 * n;
                words[at] = u32::from(flags);
                words[at + 1] = if n == 0 || parent == 4 {
                    u32::MAX
                } else {
                    parent % n as u32
                };
                words[at + 2] = u32::from(has_slot);
            }
            aggregate_packet(words)
        },
        aggregate_original,
        aggregate_run,
    );
}
