use super::*;
use crate::{oracle, property};
use fparkan_x87::X87Stack;
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const BASE: u32 = 0x10000;
const ARENA: usize = 0x900;
const REQUEST: usize = 128 + ARENA;
const RESPONSE: usize = 128 + ARENA;
const ABSENT: u32 = u32::MAX;
const INST: [u32; 2] = [0x100, 0x280];
const MESH: u32 = 0x400;
const SCENE: u32 = 0x500;
const MT: u32 = 0x600;
const ST: u32 = 0x640;
const SOURCE: u32 = 0x680;
const POSITION: u32 = 0x700;
const ONE: u32 = 0x3f80_0000;
const IDENTITY: [u32; 16] = [ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE];

fn get(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn put_matrix(bytes: &mut [u8], at: u32, matrix: [u32; 16]) {
    for (i, word) in matrix.into_iter().enumerate() {
        put(bytes, at as usize + i * 4, word);
    }
}

struct Host {
    position: u32,
    source: u32,
    action: u32,
    calls: u32,
    kind: u32,
    receiver: u32,
    node: u32,
    selector: u32,
    initial: u32,
    returned_source: u32,
}

impl MatrixQueryHost for Host {
    fn matrix(
        &mut self,
        query: MatrixQuery,
        heap: &mut Heap,
        arithmetic: &mut EffectArithmetic<'_>,
    ) -> Result<u32, TransformError> {
        let (kind, receiver, method, node, selector) = match query {
            MatrixQuery::Node {
                mesh,
                method,
                node,
                selector,
            } => (1, mesh, method, node, selector),
            MatrixQuery::Scene {
                scene,
                method,
                selector,
            } => (2, scene, method, ABSENT, selector),
        };
        assert_eq!(method, BASE + if kind == 1 { MT + 0x10 } else { ST + 0x20 });
        self.calls += 1;
        self.kind = kind;
        self.receiver = receiver - BASE;
        self.node = node;
        self.selector = selector;
        self.initial = selector;
        if self.action & 1 != 0 {
            let at = BASE + self.position;
            let value = read_word(heap, at, 0)? ^ 0x8000_0000;
            write_word(heap, at, value, 0)?;
        }
        if self.action & 2 != 0 {
            let at = BASE + self.source + 12;
            let value = read_word(heap, at, 0)? ^ 0x8000_0000;
            write_word(heap, at, value, 0)?;
        }
        if self.action & 4 != 0 {
            arithmetic.stack.fld_m32(ONE);
            arithmetic.stack.fstp_m32();
        }
        if self.action & 8 != 0 {
            *arithmetic.mxcsr |= 0x20;
        }
        self.returned_source = self.source;
        Ok(BASE + self.source)
    }
}

fn references(use_mesh: u32) -> [(usize, u32); 10] {
    [
        (0x0c, BASE + SCENE),
        (0x1c, if use_mesh != 0 { BASE + MESH } else { 0 }),
        (0x48, BASE + 0x80),
        (0x58, BASE + 0x88),
        (0x80, BASE + INST[0]),
        (0x84, BASE + INST[1]),
        (MESH as usize, BASE + MT),
        (SCENE as usize, BASE + ST),
        ((MT + 0x10) as usize, BASE + MT + 0x10),
        ((ST + 0x20) as usize, BASE + ST + 0x20),
    ]
}

fn run(packet: &mut [u8]) -> u32 {
    assert_eq!(packet.len(), REQUEST + RESPONSE);
    let [count, id, use_mesh, a0, a1, selector, position, source, action, sw, tw, mut mxcsr] =
        std::array::from_fn(|i| get(packet, i * 4));
    let mut stack = X87Stack {
        status: sw as u16,
        tags: tw as u16,
        st: std::array::from_fn(|i| packet[48 + i * 10..58 + i * 10].try_into().unwrap()),
    };
    let original: [u8; ARENA] = packet[128..REQUEST].try_into().unwrap();
    let mut memory = original;
    let refs = references(use_mesh);
    for (at, value) in refs {
        put(&mut memory, at, value);
    }
    for (at, value) in [(0x4c, count), (0x88, a0), (0x8c, a1)] {
        put(&mut memory, at, value);
    }
    let mut heap = Heap::default();
    heap.blocks
        .insert(BASE, memory.chunks_exact(4).map(|b| get(b, 0)).collect());
    let mut host = Host {
        position,
        source,
        action,
        calls: 0,
        kind: 0,
        receiver: 0,
        node: ABSENT,
        selector: 0,
        initial: 0,
        returned_source: ABSENT,
    };
    let result = set_instance_position_4830(
        &mut heap,
        BASE,
        id,
        selector,
        if position == ABSENT {
            0
        } else {
            BASE + position
        },
        PositionPointTransform::Sse1cef0,
        &mut EffectArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
            cell: &mut 0,
        },
        &mut host,
    )
    .unwrap();
    for (dst, value) in memory
        .chunks_exact_mut(4)
        .zip(heap.blocks.remove(&BASE).unwrap())
    {
        dst.copy_from_slice(&value.to_le_bytes());
    }
    for (at, value) in refs
        .into_iter()
        .chain([(0x4c, count), (0x88, a0), (0x8c, a1)])
    {
        assert_eq!(
            get(&memory, at),
            value,
            "fixture reference changed at {at:#x}"
        );
        put(&mut memory, at, get(&original, at));
    }
    let out = &mut packet[REQUEST..];
    for (i, value) in [
        if result == ABSENT {
            ABSENT
        } else {
            result - BASE
        },
        0x7f,
        u32::from(stack.status),
        u32::from(stack.tags),
        mxcsr,
        host.calls,
        host.kind,
        host.receiver,
        host.node,
        host.selector,
        host.initial,
        host.returned_source,
    ]
    .into_iter()
    .enumerate()
    {
        put(out, i * 4, value);
    }
    for (dst, reg) in out[48..128].chunks_exact_mut(10).zip(stack.st) {
        dst.copy_from_slice(&reg);
    }
    out[128..].copy_from_slice(&memory);
    0
}

fn next(seed: &mut u64) -> u32 {
    *seed = seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    (*seed >> 32) as u32
}

fn fixture(choices: u32, seed: u64) -> Vec<u8> {
    let mut rng = seed;
    let mut packet = vec![0; REQUEST + RESPONSE];
    let memory: &mut [u8] = &mut packet[128..REQUEST];
    for word in memory.chunks_exact_mut(4) {
        word.copy_from_slice(&next(&mut rng).to_le_bytes());
    }
    for inst in INST {
        put(memory, (inst + 0x10) as usize, 7);
        for i in 0..3 {
            put(memory, (inst + 0x38 + i * 4) as usize, ONE);
        }
        put_matrix(memory, inst + 0x50, IDENTITY);
    }
    let mut matrix = IDENTITY;
    matrix[3] = 0x4000_0000;
    matrix[7] = 0x4040_0000;
    matrix[11] = 0x4080_0000;
    if choices & 0x1000 != 0 {
        for (i, value) in matrix.iter_mut().enumerate() {
            *value = if choices & 0x2000 != 0 && i % 3 == 0 {
                [
                    0,
                    0x8000_0000,
                    1,
                    0x007f_ffff,
                    0x7f80_0000,
                    0x7f81_2345,
                    0xffc5_6789,
                ][next(&mut rng) as usize % 7]
            } else {
                (((next(&mut rng) % 33) as i32 - 16) as f32 * 0.125).to_bits()
            };
        }
    }
    put_matrix(memory, SOURCE, matrix);
    let point = if choices & 0x4000 != 0 {
        [
            0,
            0x8000_0000,
            1,
            0x007f_ffff,
            0x7f80_0000,
            0x7f81_2345,
            0xffc5_6789,
        ]
    } else {
        [0x40a0_0000, 0x4130_0000, 0x4188_0000, ONE, 0, 0, 0]
    };
    for i in 0..3 {
        put(
            memory,
            POSITION as usize + i * 4,
            point[next(&mut rng) as usize % 7],
        );
    }
    let count = choices % 3;
    let id = if choices & 4 == 0 { 7 } else { 8 };
    let use_mesh = (choices >> 3) & 1;
    let anchor = |shift| {
        if choices & (1u32 << shift) == 0u32 {
            ABSENT
        } else {
            0x5ab
        }
    };
    let position = [
        POSITION,
        INST[0] + 0x40,
        INST[0] + 0x44,
        INST[0] + 0x48,
        INST[0] + 0x50,
        INST[1] + 0x44,
        POSITION + 1,
        POSITION,
    ][((choices >> 4) & 7) as usize];
    let source =
        [SOURCE, INST[0] + 0x50, INST[0] + 0xe4, INST[1] + 0x50][((choices >> 7) & 3) as usize];
    let action = (choices >> 16) & 15;
    let top = (choices >> 20) & 7;
    let depth = (choices >> 23) % 3;
    let mut tags = 0xffff;
    for i in 0..depth {
        tags &= !(3 << (((top + i) & 7) * 2));
    }
    let sw = (top << 11) | if choices & 0x1000_0000 != 0 { 0x20 } else { 0 };
    let mxcsr = (if choices & 0x2000_0000 != 0 {
        0x9f80
    } else {
        0x1f80
    }) | if choices & 0x4000_0000 != 0 { 0x20 } else { 0 };
    for (i, value) in [
        count,
        id,
        use_mesh,
        anchor(9),
        anchor(10),
        next(&mut rng),
        position,
        source,
        action,
        sw,
        tags,
        mxcsr,
    ]
    .into_iter()
    .enumerate()
    {
        put(&mut packet, i * 4, value);
    }
    for reg in packet[48..128].chunks_exact_mut(10) {
        let sig = ((u64::from(next(&mut rng)) << 32) | u64::from(next(&mut rng))) | (1 << 63);
        reg[..8].copy_from_slice(&sig.to_le_bytes());
        reg[8..].copy_from_slice(&0x3fffu16.to_le_bytes());
    }
    packet
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_EFFECT_INSTANCE_POSITION_ORACLE").unwrap_or_else(|| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/oracle/validation-20261226/effect_instance_position/effect-instance-position.exe")
            .into_os_string()
    });
    let dll = std::env::var_os("FPARKAN_ANIMESH_DLL").unwrap_or_else(|| {
        PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy\AniMesh.dll").into_os_string()
    });
    let mut command = Command::new(exe);
    command.arg(dll).arg("--stdio");
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
fn direct_and_anchored_positions_use_the_current_input() {
    for (kind, expected, calls) in [
        (0, [0x40a0_0000, 0x4130_0000, 0x4188_0000], 0),
        (1, [0x4040_0000, 0x4100_0000, 0x4150_0000], 1),
        (2, [0xc0e0_0000, 0x4100_0000, 0x4150_0000], 1),
    ] {
        let mut p = fixture(1, 7);
        for (i, value) in [
            1,
            7,
            u32::from(kind == 2),
            if kind == 0 { ABSENT } else { 0x5ab },
            ABSENT,
            0x12,
            POSITION,
            SOURCE,
            u32::from(kind == 2),
            0,
            0xffff,
            0x1f80,
        ]
        .into_iter()
        .enumerate()
        {
            put(&mut p, i * 4, value);
        }
        let mem = &mut p[128..REQUEST];
        let mut m = IDENTITY;
        m[3] = 0x4000_0000;
        m[7] = 0x4040_0000;
        m[11] = 0x4080_0000;
        put_matrix(mem, SOURCE, m);
        for (i, value) in [0x40a0_0000, 0x4130_0000, 0x4188_0000]
            .into_iter()
            .enumerate()
        {
            put(mem, POSITION as usize + i * 4, value);
        }
        run(&mut p);
        let out = &p[REQUEST..];
        assert_eq!(get(out, 0), INST[0] + 0xe4);
        assert_eq!(get(out, 20), calls);
        for (i, value) in expected.into_iter().enumerate() {
            assert_eq!(get(out, 128 + INST[0] as usize + 0x44 + i * 4), value);
        }
    }
}

// EFFECT_POSITION and EFFECT_TRANSFORM from the activation trace. The trace
// omits the manager's anchor slots and the queried matrix. Use a synthetic
// nonempty anchor and identity frame for these four calls.
const RECORDED: [(u32, u32, [u32; 3]); 4] = [
    (0, 0x3f86_9458, [0, 0x3c9b_04c0, 0x3bd4_3c40]),
    (1, 0x3f86_9458, [0, 0x3c9b_04c0, 0x3bd4_3c40]),
    (0x65, 0x3f34_fe6a, [0x3400_0000, 0xbebc_abdc, 0xbe7b_5308]),
    (0x66, 0x3f34_fe6a, [0xb6b7_0000, 0xbebd_36cf, 0xbe77_b6a6]),
];

fn recorded_position(serial: u32, scale: u32, point: [u32; 3]) -> Vec<u8> {
    let mut packet = fixture(1, 0x4830);
    for (i, value) in [
        1, serial, 1, 1, ABSENT, 1, POSITION, SOURCE, 0, 0, 0xffff, 0x1f80,
    ]
    .into_iter()
    .enumerate()
    {
        put(&mut packet, i * 4, value);
    }
    let memory = &mut packet[128..REQUEST];
    put(memory, (INST[0] + 0x10) as usize, serial);
    for i in 0..3 {
        put(memory, (INST[0] + 0x38 + i * 4) as usize, scale);
    }
    put_matrix(memory, SOURCE, IDENTITY);
    for (i, value) in point.into_iter().enumerate() {
        put(memory, POSITION as usize + i * 4, value);
    }
    packet
}

#[test]
fn recorded_positions_with_identity_frame() {
    for (serial, scale, point) in RECORDED {
        let mut packet = recorded_position(serial, scale, point);
        run(&mut packet);
        let output = &packet[REQUEST + 128 + INST[0] as usize..];
        for (i, word) in point.into_iter().enumerate() {
            assert_eq!(get(output, 0x44 + i * 4), word, "serial {serial:#x}");
        }
        let mut world = IDENTITY;
        for (i, word) in [0, 5, 10].into_iter().zip([scale; 3]) {
            world[i] = word;
        }
        for (i, word) in [3, 7, 11].into_iter().zip(point) {
            world[i] = word;
        }
        for (offset, matrix) in [(0x50, IDENTITY), (0xe4, world)] {
            for (i, word) in matrix.into_iter().enumerate() {
                assert_eq!(
                    get(output, offset + i * 4),
                    word,
                    "serial {serial:#x}, {offset:#x}"
                );
            }
        }
    }
}

#[test]
fn unsupported_target_is_checked_after_query_and_input_reads() {
    let mut heap = Heap::default();
    let mut mem = vec![0; ARENA / 4];
    mem[0x4c / 4] = 1;
    for (at, value) in references(0) {
        mem[at / 4] = value;
    }
    mem[0x88 / 4] = 1;
    mem[(INST[0] + 0x10) as usize / 4] = 7;
    heap.blocks.insert(BASE, mem);
    let mut host = Host {
        position: POSITION,
        source: SOURCE,
        action: 0,
        calls: 0,
        kind: 0,
        receiver: 0,
        node: ABSENT,
        selector: 0,
        initial: 0,
        returned_source: ABSENT,
    };
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut cell = 0;
    let mut arithmetic = EffectArithmetic {
        stack: &mut stack,
        mxcsr: &mut mxcsr,
        cell: &mut cell,
    };
    assert_eq!(
        set_instance_position_4830(
            &mut heap,
            BASE,
            8,
            0,
            0,
            PositionPointTransform::Unsupported { address: 123 },
            &mut arithmetic,
            &mut host
        ),
        Ok(ABSENT)
    );
    assert_eq!(
        set_instance_position_4830(
            &mut heap,
            BASE,
            7,
            0,
            0,
            PositionPointTransform::Unsupported { address: 123 },
            &mut arithmetic,
            &mut host
        ),
        Err(TransformError::Read {
            rva: 0x48b0,
            address: 0
        })
    );
    assert_eq!(host.calls, 1);
    assert_eq!(
        set_instance_position_4830(
            &mut heap,
            BASE,
            7,
            0,
            BASE + POSITION,
            PositionPointTransform::Unsupported { address: 123 },
            &mut arithmetic,
            &mut host
        ),
        Err(TransformError::Call {
            rva: 0x48d1,
            address: 123
        })
    );
    assert_eq!(host.calls, 2);
}

#[test]
#[ignore = "requires SHA-checked GOG images and the x86 Effect oracle"]
fn fixed_positions_match_original() {
    let mut inputs: Vec<_> = [0, 1, 3, 8, 9, 11, 0x7ff, 0xffff, 0x7000_3fff]
        .into_iter()
        .map(|c| fixture(c, 0x4830))
        .collect();
    inputs.extend(RECORDED.map(|(serial, scale, point)| recorded_position(serial, scale, point)));
    let expected = original(&inputs);
    for (i, (mut input, (eax, native))) in inputs.into_iter().zip(expected).enumerate() {
        assert_eq!(run(&mut input), eax, "case {i}");
        if let Some(at) = input.iter().zip(&native).position(|(a, b)| a != b) {
            panic!(
                "case {i}, byte {at:#x}: Rust {:02x}, original {:02x}",
                input[at], native[at]
            );
        }
    }
}

#[test]
#[ignore = "requires SHA-checked GOG images and the x86 Effect oracle"]
fn generated_positions_match_original() {
    property::compare(
        "Effect.dll RVA 0x4830 position and 0x7c90",
        property::seed(0x4830),
        1024,
        (any::<u32>(), any::<u64>()),
        |(choices, seed)| fixture(choices, seed),
        original,
        run,
    );
}
