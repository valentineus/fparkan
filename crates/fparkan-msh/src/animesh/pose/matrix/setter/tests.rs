use super::*;
use crate::animesh::pose::{PoseInterpolation, PoseNodeCache};
use crate::animesh::VisibleNodeTable;

const REQUEST: usize = 976;
const RESPONSE: usize = 1252;

fn read(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn write(bytes: &mut [u8], at: usize, word: u32) {
    bytes[at..at + 4].copy_from_slice(&word.to_le_bytes());
}

fn words<const N: usize>(bytes: &[u8], at: usize) -> [u32; N] {
    std::array::from_fn(|i| read(bytes, at + 4 * i))
}

fn put_words(bytes: &mut [u8], at: usize, words: impl IntoIterator<Item = u32>) {
    for (i, word) in words.into_iter().enumerate() {
        write(bytes, at + 4 * i, word);
    }
}

fn replace_translation(matrix: &mut [u32; 16], xyz: [u32; 3]) {
    for (column, value) in [3, 7, 11].into_iter().zip(xyz) {
        matrix[column] = value;
    }
}

fn set_node_word(node: &mut PoseMatrixNode, index: usize, value: u32) {
    match index {
        0..=15 => node.world[index] = value,
        16..=31 => node.model[index - 16] = value,
        32..=47 => node.local[index - 32] = value,
        _ => panic!("invalid source word"),
    }
}

fn run_packet(packet: &mut [u8]) -> u32 {
    assert_eq!(packet.len(), REQUEST + RESPONSE);
    let header = words::<9>(packet, 0);
    let [ordinal, mode, source_kind, source_node, start, flags, initial_radius, post_radius, dirty] =
        header;
    assert!(ordinal < 2 && source_kind < 2 && source_node < 2 && start <= 32);
    assert!(
        flags < 16 && (source_kind == 0 && flags & 2 == 0 || source_kind == 1 && flags & 1 == 0)
    );
    let mut root = words::<16>(packet, 9 * 4);
    let external = words::<16>(packet, 25 * 4);
    let post_translation = words::<3>(packet, 41 * 4);
    let post_center = words::<3>(packet, 44 * 4);
    let pre_word = read(packet, 47 * 4);
    let mut nodes: [PoseMatrixNode; 4] = std::array::from_fn(|i| {
        let at = (48 + 49 * i) * 4;
        PoseMatrixNode {
            component: 0,
            authored_node: 0,
            sampled_phases: [0; 2],
            world: words(packet, at),
            model: words(packet, at + 16 * 4),
            local: words(packet, at + 32 * 4),
            world_quaternions: [[0; 4]; 2],
        }
    });
    let cache_words: [u32; 4] = std::array::from_fn(|i| read(packet, (48 + 49 * i + 48) * 4));
    let mut caches = cache_words.map(|word| PoseNodeCache {
        flags: 0,
        valid: word as u8,
    });
    let mut interpolation = PoseInterpolation {
        phase_words: [[0; 2]; 2],
        alpha: 0,
        weight: 0,
        dirty: dirty as u8,
    };
    let mut world_dirty = 0;
    let mut visible = VisibleNodeTable::default();
    let (first, alternate) = nodes.split_at_mut(2);
    let (first_caches, alternate_caches) = caches.split_at_mut(2);
    let mut alternate = Some(alternate);
    let mut alternate_caches = Some(alternate_caches);
    let mut mesh = PoseMatrixMesh {
        matrices: first,
        properties: &mut [],
        phases: &mut [],
        caches: first_caches,
        visible: &mut visible,
        interpolation: &mut interpolation,
        world_dirty: &mut world_dirty,
        root_world: &mut root,
        scale: None,
    };
    let mut radius = initial_radius;
    let mut active = 0usize;
    let mut observations = [[0; 37]; 2];
    let mut events = 0;
    let mut stack = X87Stack::EMPTY;
    let mut cell = 0x1234_5678;
    let mut mxcsr = 0x1f80;
    let source = if source_kind == 0 {
        MatrixWriteSource::External(&external)
    } else {
        MatrixWriteSource::NodeWords {
            ordinal: source_node,
            start: start as usize,
        }
    };
    set_node_matrix_53b0(
        &mut mesh,
        &mut radius,
        ordinal,
        mode,
        source,
        &mut stack,
        &mut cell,
        &mut mxcsr,
        |mesh, radius, node, event, _, _, _| {
            assert_eq!((node, event), (ordinal, 4 + events as u32));
            let observation = &mut observations[events];
            let target = &mesh.matrices[node as usize];
            observation[..5].copy_from_slice(&[
                event,
                active as u32,
                *radius,
                (dirty & 0xffff_ff00) | u32::from(mesh.interpolation.dirty),
                (cache_words[2 * active + node as usize] & 0xffff_ff00)
                    | u32::from(mesh.caches[node as usize].valid),
            ]);
            observation[5..21].copy_from_slice(&target.world);
            observation[21..37].copy_from_slice(&target.model);
            events += 1;
            if event == 4 {
                if flags & 1 != 0 {
                    active = 1;
                    mesh.matrices = alternate.take().unwrap();
                    mesh.caches = alternate_caches.take().unwrap();
                }
                if flags & 2 != 0 {
                    set_node_word(
                        &mut mesh.matrices[source_node as usize],
                        start as usize,
                        pre_word,
                    );
                }
            } else {
                if flags & 4 != 0 {
                    replace_translation(&mut mesh.matrices[node as usize].world, post_translation);
                }
                if flags & 8 != 0 {
                    replace_translation(mesh.root_world, post_center);
                    *radius = post_radius;
                }
            }
            Ok(())
        },
    )
    .unwrap();
    assert_eq!((events, cell), (2, 0x1234_5678));
    let root = *mesh.root_world;
    let dirty = (dirty & 0xffff_ff00) | u32::from(mesh.interpolation.dirty);
    drop(mesh);

    let output = &mut packet[REQUEST..];
    put_words(
        output,
        0,
        [
            active as u32,
            radius,
            dirty,
            0x007f,
            u32::from(stack.status),
            u32::from(stack.tags),
            mxcsr,
        ],
    );
    for (i, observation) in observations.into_iter().enumerate() {
        put_words(output, (7 + 37 * i) * 4, observation);
    }
    put_words(output, 81 * 4, root);
    for (i, node) in nodes.into_iter().enumerate() {
        put_words(
            output,
            (97 + 49 * i) * 4,
            node.world
                .into_iter()
                .chain(node.model)
                .chain(node.local)
                .chain([(cache_words[i] & 0xffff_ff00) | u32::from(caches[i].valid)]),
        );
    }
    let top = usize::from((stack.status >> 11) & 7);
    for (i, reg) in stack.st.into_iter().enumerate() {
        let at = 293 * 4 + 10 * ((i + top) & 7);
        output[at..at + 10].copy_from_slice(&reg);
    }
    0
}

fn next(state: &mut u32) -> u32 {
    *state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    *state
}

fn number(state: &mut u32) -> u32 {
    const SPECIAL: [u32; 12] = [
        0,
        0x8000_0000,
        1,
        0x8000_0001,
        0x0080_0000,
        0x3f80_0000,
        0xbf80_0000,
        0x7f80_0000,
        0xff80_0000,
        0x7fc1_2345,
        0x7f81_2345,
        0x3586_37bd,
    ];
    let n = next(state);
    match n & 3 {
        0 => SPECIAL[(n as usize >> 8) % SPECIAL.len()],
        1 => n,
        _ => (n & 0x807f_ffff) | ((112 + (n >> 24) % 31) << 23),
    }
}

fn request(seed: u32, ordinal: u32, kind: u32, source: u32, start: u32, flags: u32) -> Vec<u8> {
    let mut state = seed;
    let mut packet = vec![0; REQUEST + RESPONSE];
    let header = [
        ordinal,
        next(&mut state),
        kind,
        source,
        start,
        flags,
        number(&mut state),
        number(&mut state),
        next(&mut state),
    ];
    put_words(&mut packet, 0, header);
    for i in 9..244 {
        write(&mut packet, 4 * i, number(&mut state));
    }
    packet
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe =
        std::env::var_os("FPARKAN_ANIMESH_NODE_MATRIX_SETTER_ORACLE").expect("oracle executable");
    let dll = std::env::var_os("FPARKAN_ANIMESH_DLL").expect("AniMesh.dll path");
    let mut command = std::process::Command::new(exe);
    command.arg(dll);
    crate::oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

const IDENTITY: [u32; 16] = [
    0x3f80_0000,
    0,
    0,
    0,
    0,
    0x3f80_0000,
    0,
    0,
    0,
    0,
    0x3f80_0000,
    0,
    0,
    0,
    0,
    0x3f80_0000,
];

fn hex_bytes(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

#[test]
fn fixed_radius_and_notification_snapshots() {
    for (radius, expected_radius, status) in [
        (0x3f80_0000, 0x40a0_0000, 0x0100),
        (0x4120_0000, 0x4120_0000, 0x0000),
        (0x7fc1_2345, 0x40a0_0000, 0x4501),
    ] {
        let mut packet = vec![0; REQUEST + RESPONSE];
        put_words(&mut packet, 0, [0, 2, 0, 0, 0, 0, radius, 0, 0x9876_5412]);
        let mut root = IDENTITY;
        replace_translation(&mut root, [0x3f80_0000, 0x4000_0000, 0x4040_0000]);
        let mut external = IDENTITY;
        replace_translation(&mut external, [0x4080_0000, 0x40c0_0000, 0x4040_0000]);
        put_words(&mut packet, 9 * 4, root);
        put_words(&mut packet, 25 * 4, external);
        write(&mut packet, (48 + 48) * 4, 0xa1b2_c3ee);
        assert_eq!(run_packet(&mut packet), 0);
        let output = &packet[REQUEST..];
        assert_eq!(
            words::<7>(output, 0),
            [
                0,
                expected_radius,
                0x9876_5401,
                0x7f,
                status,
                0xffff,
                0x1f80
            ]
        );
        assert_eq!(
            words::<5>(output, 7 * 4),
            [4, 0, radius, 0x9876_5412, 0xa1b2_c3ee]
        );
        assert_eq!(
            words::<5>(output, (7 + 37) * 4),
            [5, 0, radius, 0x9876_5401, 0xa1b2_c300]
        );
        assert_eq!(words::<16>(output, (7 + 37 + 5) * 4), external);
        assert_eq!(words::<16>(output, (7 + 37 + 21) * 4), external);
        if radius == 0x3f80_0000 {
            let expected = concat!(
                "00000000000000000000",
                "00000000000000000000",
                "00000000000000000000",
                "00000000000000900240",
                "00000000000000a00140",
                "00000000000000000000",
                "000000000000008001c0",
                "0000000000000080ff3f",
            );
            assert_eq!(&output[293 * 4..], hex_bytes(expected));
        }
    }
}

#[test]
fn detached_matrix_radius_native_bridge() {
    // The matrix was published by Control+0x13180 for AutoDemo node 5.
    let external = [
        0xbebe_9530,
        0x3f6d_7b27,
        0x3cf3_b930,
        0x43aa_769d,
        0xbf6a_3bae,
        0xbeb9_0734,
        0xbe37_d2fc,
        0x4425_0156,
        0xbe1f_846f,
        0xbdc0_99c9,
        0x3f7b_b9be,
        0xc285_0bf9,
        0,
        0,
        0,
        0x3f80_0000,
    ];
    let mut packet = vec![0; REQUEST + RESPONSE];
    put_words(&mut packet, 0, [1, 2, 0, 0, 0, 0, 0, 0, 0x0100_0101]);
    let mut root = [0; 16];
    replace_translation(&mut root, [0x43d1_0d64, 0x4433_5b6f, 0x4043_a24c]);
    put_words(&mut packet, 9 * 4, root);
    put_words(&mut packet, 25 * 4, external);
    write(&mut packet, (48 + 49 + 48) * 4, 1);
    assert_eq!(run_packet(&mut packet), 0);
    let output = &packet[REQUEST..];
    assert_eq!(
        words::<7>(output, 0),
        [0, 0x42ed_6e97, 0x0100_0101, 0x7f, 0x0120, 0xffff, 0x1f80]
    );
    assert_eq!(words::<16>(output, (97 + 49) * 4), external);
    assert_eq!(words::<16>(output, (97 + 49 + 16) * 4), external);
    let expected = concat!(
        "00000000000000000000",
        "00000000000000000000",
        "00000000000000000000",
        "00000000007c23ba0b40",
        "0000000000976eed0540",
        "00000000000b298b0540",
        "000000000090a1e50440",
        "00000000000000000000",
    );
    assert_eq!(&output[293 * 4..], hex_bytes(expected));
}

#[test]
#[ignore = "requires the SHA-checked x86 AniMesh.dll matrix setter oracle"]
fn generated_matches_native() {
    use proptest::prelude::*;
    let strategy = (
        any::<u32>(),
        0_u32..2,
        0_u32..2,
        0_u32..2,
        0_u32..=32,
        0_u32..16,
    );
    crate::property::compare(
        "AniMesh.dll RVA 0x53b0",
        crate::property::seed(0x53b0),
        1024,
        strategy,
        |(seed, node, kind, source, start, flags)| {
            let flags = if kind == 0 { flags & !2 } else { flags & !1 };
            request(seed, node, kind, source, start, flags)
        },
        original,
        run_packet,
    );
}
