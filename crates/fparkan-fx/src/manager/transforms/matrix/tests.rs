use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const ARENA: usize = 0x1300;
const REQUEST: usize = 136 + ARENA;
const RESPONSE: usize = 132 + ARENA;
const BASE: u32 = 0x10000;
const ABSENT: u32 = u32::MAX;
const INST: [u32; 2] = [0x100, 0x260];
const MESH: u32 = 0x400;
const SCENE: u32 = 0x600;
const MT: u32 = 0xe00;
const ST: u32 = 0xe40;
const NODES: u32 = 0xf00;

fn get(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}
fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}
fn offset(address: u32) -> u32 {
    if address == ABSENT {
        ABSENT
    } else {
        address - BASE
    }
}

#[derive(Clone, Copy)]
struct Case {
    kind: u32,
    count: u32,
    id: u32,
    order: u32,
    anchors: [u32; 2],
    selector: u32,
    input: u32,
    source: u32,
    action: u32,
    sw: u32,
    tw: u32,
    mxcsr: u32,
    cell: u32,
}

struct Host {
    case: Case,
    calls: u32,
    kind: u32,
    receiver: u32,
    node: u32,
    selector: u32,
    source: u32,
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
        self.calls += 1;
        self.kind = kind;
        self.receiver = offset(receiver);
        self.node = node;
        self.selector = selector;
        assert_eq!(
            offset(method),
            if kind == 1 { MT + 0x10 } else { ST + 0x20 }
        );
        if self.case.action & 1 != 0 {
            *arithmetic.cell ^= 0x91a2_b3c4;
        }
        if self.case.action & 2 != 0 {
            *arithmetic.mxcsr |= 0x20;
        }
        if self.case.action & 4 != 0 {
            arithmetic.stack.fld_m32(0x3f80_0000);
            arithmetic.stack.fstp_m32();
        }
        if self.case.action & 8 != 0 {
            let at = BASE + self.case.input + 12;
            let value = read_word(heap, at, 0x4a45)? ^ 0x8000_0000;
            write_word(heap, at, value, 0x4a45)?;
        }
        self.source = match self.case.kind {
            3 => {
                NODES
                    + node * 0x130
                    + match selector {
                        0 => 0x60,
                        2 => 0x20,
                        _ => unreachable!(),
                    }
            }
            4 => {
                SCENE
                    + match selector {
                        0 => 0x738,
                        1 => 0x6f8,
                        2 => 0x778,
                        _ => unreachable!(),
                    }
            }
            _ => self.case.source,
        };
        Ok(BASE + self.source)
    }
}

fn packet(case: Case, stack: X87Stack, memory: &[u8; ARENA]) -> Vec<u8> {
    let mut p = vec![0; REQUEST + RESPONSE];
    for (i, word) in [
        case.kind,
        case.count,
        case.id,
        case.order,
        case.anchors[0],
        case.anchors[1],
        case.selector,
        case.input,
        case.source,
        case.action,
        case.sw,
        case.tw,
        case.mxcsr,
        case.cell,
    ]
    .into_iter()
    .enumerate()
    {
        put(&mut p, i * 4, word);
    }
    for (dst, reg) in p[56..136].chunks_exact_mut(10).zip(stack.st) {
        dst.copy_from_slice(&reg);
    }
    p[136..REQUEST].copy_from_slice(memory);
    p
}

fn run(p: &mut [u8]) -> u32 {
    assert_eq!(p.len(), REQUEST + RESPONSE);
    let [kind, count, id, order, a0, a1, selector, input, source, action, sw, tw, mxcsr, cell] =
        std::array::from_fn(|i| get(p, i * 4));
    let case = Case {
        kind,
        count,
        id,
        order,
        anchors: [a0, a1],
        selector,
        input,
        source,
        action,
        sw,
        tw,
        mxcsr,
        cell,
    };
    let mut stack = X87Stack {
        status: sw as u16,
        tags: tw as u16,
        st: std::array::from_fn(|i| p[56 + 10 * i..66 + 10 * i].try_into().unwrap()),
    };
    let original: [u8; ARENA] = p[136..REQUEST].try_into().unwrap();
    let mut memory = original;
    let refs = [
        (0x0c, BASE + SCENE),
        (
            0x1c,
            if matches!(kind, 1 | 3) {
                BASE + MESH
            } else {
                0
            },
        ),
        (0x48, BASE + 0xc0),
        (0x58, BASE + 0xd0),
        (0xc0, BASE + INST[(order & 1) as usize]),
        (0xc4, BASE + INST[((order >> 1) & 1) as usize]),
        (MESH as usize, BASE + MT),
        ((MESH + 0x1a8) as usize, BASE + NODES),
        (SCENE as usize, BASE + ST),
        ((MT + 0x10) as usize, BASE + MT + 0x10),
        ((ST + 0x20) as usize, BASE + ST + 0x20),
    ];
    for (at, value) in refs {
        put(&mut memory, at, value);
    }
    for (at, value) in [
        (0x4c, count),
        (0xd0, a0),
        (0xd4, a1),
        ((MESH + 0x1ac) as usize, 2),
    ] {
        put(&mut memory, at, value);
    }
    let mut heap = Heap::default();
    heap.blocks.insert(
        BASE,
        memory
            .chunks_exact(4)
            .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
            .collect(),
    );
    let mut host = Host {
        case,
        calls: 0,
        kind: 0,
        receiver: 0,
        node: ABSENT,
        selector: 0,
        source: ABSENT,
    };
    let mut mxcsr = mxcsr;
    let mut cell = cell;
    let result = set_instance_matrix_4930(
        &mut heap,
        BASE,
        id,
        selector,
        if input == ABSENT { 0 } else { BASE + input },
        &mut EffectArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
            cell: &mut cell,
        },
        &mut host,
    )
    .unwrap();
    for (dst, word) in memory
        .chunks_exact_mut(4)
        .zip(heap.blocks.remove(&BASE).unwrap())
    {
        dst.copy_from_slice(&word.to_le_bytes());
    }
    for (at, value) in refs {
        assert_eq!(
            get(&memory, at),
            value,
            "fixture reference changed at {at:#x}"
        );
        put(&mut memory, at, get(&original, at));
    }
    for (at, value) in [
        (0x4c, count),
        (0xd0, a0),
        (0xd4, a1),
        ((MESH + 0x1ac) as usize, 2),
    ] {
        assert_eq!(get(&memory, at), value);
        put(&mut memory, at, get(&original, at));
    }
    let out = &mut p[REQUEST..];
    for (i, word) in [
        offset(result),
        0x7f,
        u32::from(stack.status),
        u32::from(stack.tags),
        mxcsr,
        cell,
        host.calls,
        host.kind,
        host.receiver,
        host.node,
        host.selector,
        host.source,
        if host.kind == 0 {
            0
        } else if host.kind == 1 {
            MT + 0x10
        } else {
            ST + 0x20
        },
    ]
    .into_iter()
    .enumerate()
    {
        put(out, i * 4, word);
    }
    for (dst, reg) in out[52..132].chunks_exact_mut(10).zip(stack.st) {
        dst.copy_from_slice(&reg);
    }
    out[132..].copy_from_slice(&memory);
    0
}

fn next(seed: &mut u64) -> u32 {
    *seed = seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    (*seed >> 32) as u32
}

fn matrix(seed: &mut u64) -> [u32; 16] {
    let mut result = std::array::from_fn(|i| {
        let n = next(seed);
        let value = if i / 4 == i % 4 {
            (2 + n % 7) as f32
        } else {
            ((n % 9) as i32 - 4) as f32 * 0.125
        };
        value.to_bits()
    });
    // Permuting a strictly diagonally dominant matrix preserves invertibility
    // and exercises the native pivot exchanges.
    for row in (1..4).rev() {
        let other = next(seed) as usize % (row + 1);
        for col in 0..4 {
            result.swap(row * 4 + col, other * 4 + col);
        }
    }
    result
}

fn fill_matrix(memory: &mut [u8; ARENA], at: u32, words: [u32; 16]) {
    for (i, word) in words.into_iter().enumerate() {
        put(memory, at as usize + i * 4, word);
    }
}

fn fixture(kind: u32, count: u32, order: u32, choices: u32, seed: u64) -> Vec<u8> {
    let mut rng = seed;
    let mut memory = [0; ARENA];
    for at in (0..ARENA).step_by(4) {
        put(&mut memory, at, next(&mut rng));
    }
    memory[MESH as usize..MESH as usize + 0x1c0].fill(0);
    memory[SCENE as usize..SCENE as usize + 0x800].fill(0);
    memory[NODES as usize..NODES as usize + 0x260].fill(0);
    for at in [
        INST[0] + 0x50,
        INST[1] + 0x50,
        INST[0] + 0xe4,
        INST[1] + 0xe4,
        0x1250,
    ] {
        fill_matrix(&mut memory, at, matrix(&mut rng));
    }
    for node in 0..2 {
        for off in [0x20, 0x60] {
            fill_matrix(&mut memory, NODES + node * 0x130 + off, matrix(&mut rng));
        }
    }
    for off in [0x6f8, 0x738, 0x778] {
        fill_matrix(&mut memory, SCENE + off, matrix(&mut rng));
    }
    memory[(SCENE + 0x7b8) as usize..(SCENE + 0x7bb) as usize].fill(1);
    for (i, inst) in INST.into_iter().enumerate() {
        put(
            &mut memory,
            (inst + 0x10) as usize,
            if choices & 1 == 0 {
                0x42 + i as u32
            } else {
                0x42
            },
        );
        for (off, value) in [
            (0x38, 0x3f80_0000),
            (0x3c, 0x4000_0000),
            (0x40, 0x3f00_0000),
            (0x44, 0x42ca_0000),
            (0x48, 0x42cc_0000),
            (0x4c, 0x42ce_0000),
        ] {
            put(&mut memory, (inst + off) as usize, value);
        }
    }
    let specials = [
        0,
        0x8000_0000,
        1,
        0x007f_ffff,
        0x7f80_0000,
        0x7f81_2345,
        0xffc5_6789,
    ];
    let input_words = std::array::from_fn(|i| {
        let r = next(&mut rng);
        if (choices >> 3) & 1 != 0 && i % 3 == 0 {
            specials[r as usize % specials.len()]
        } else {
            (((r % 65) as i32 - 32) as f32).to_bits()
        }
    });
    fill_matrix(&mut memory, 0x1200, input_words);
    let id = match (choices >> 1) % 4 {
        0 => 0x42,
        1 => 0x43,
        2 => 0x44,
        _ => ABSENT,
    };
    let anchor = |shift: u32| match (choices >> shift) % 3 {
        0 => ABSENT,
        1 => 0,
        _ => 1,
    };
    let anchors = if kind == 0 {
        [ABSENT; 2]
    } else {
        [anchor(4), anchor(6)]
    };
    let selector = if kind == 3 {
        if choices & 0x100 != 0 {
            0
        } else {
            2
        }
    } else if kind == 4 {
        (choices >> 8) % 3
    } else {
        [0, 1, 2, ABSENT][((choices >> 8) & 3) as usize]
    };
    let input = [
        0x1200,
        INST[0] + 0x50,
        INST[0] + 0x54,
        INST[0] + 0xe4,
        INST[0] + 0xe8,
        INST[1] + 0x50,
        INST[1] + 0xe4,
        0x1201,
    ][((choices >> 10) & 7) as usize];
    let source =
        [0x1250, INST[0] + 0x50, INST[0] + 0xe4, INST[1] + 0x50][((choices >> 13) & 3) as usize];
    let top = (choices >> 15) & 7;
    let depth = (choices >> 18) % 3;
    let mut tags = 0xffffu32;
    for i in 0..depth {
        tags &= !(3 << (((top + i) & 7) * 2));
    }
    let sw = (top << 11) | if choices & 0x200000 != 0 { 0x20 } else { 0 };
    let stack = X87Stack {
        status: sw as u16,
        tags: tags as u16,
        st: std::array::from_fn(|_| {
            let mut reg = [0; 10];
            let significand =
                ((u64::from(next(&mut rng)) << 32) | u64::from(next(&mut rng))) | 1 << 63;
            reg[..8].copy_from_slice(&significand.to_le_bytes());
            reg[8..].copy_from_slice(&0x3fffu16.to_le_bytes());
            reg
        }),
    };
    let case = Case {
        kind,
        count,
        id,
        order,
        anchors,
        selector,
        input,
        source,
        action: (choices >> 22) & 15,
        sw,
        tw: tags,
        mxcsr: 0x1f80 | if choices & 0x4000000 != 0 { 0x20 } else { 0 },
        cell: next(&mut rng),
    };
    packet(case, stack, &memory)
}

#[test]
fn fixed_native_publication_vectors() {
    let identity = [
        1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
    ]
    .map(f32::to_bits);
    let incoming = [
        1., 0., 0., 4., 0., 2., 0., -5., 0., 0., 3., 6., 0., 0., 0., 1.,
    ]
    .map(f32::to_bits);
    let scaled = [
        1., 0., 0., 4., 0., 4., 0., -5., 0., 0., 1.5, 6., 0., 0., 0., 1.,
    ]
    .map(f32::to_bits);
    for (kind, alias, miss, duplicate) in [
        (0, false, true, false),
        (0, false, false, false),
        (0, true, false, false),
        (1, false, false, false),
        (2, false, false, false),
        (3, false, false, false),
        (4, false, false, false),
        (0, false, false, true),
    ] {
        let order = u32::from(duplicate);
        let mut p = fixture(kind, 2, order, 0, 0x4930);
        for (i, value) in [
            kind,
            2,
            if miss { 0x44 } else { 0x42 },
            order,
            if kind == 0 { ABSENT } else { 1 },
            ABSENT,
            2,
            if alias { 0x1e4 } else { 0x1200 },
            0x1250,
            0,
            0,
            0xffff,
            0x1f80,
            0,
        ]
        .into_iter()
        .enumerate()
        {
            put(&mut p, i * 4, value);
        }
        p[56..136].fill(0);
        let memory: &mut [u8; ARENA] = (&mut p[136..REQUEST]).try_into().unwrap();
        for inst in INST {
            put(memory, (inst + 0x10) as usize, 0x42);
        }
        for at in [
            0x1250,
            NODES + 0x20,
            NODES + 0x60,
            NODES + 0x130 + 0x20,
            NODES + 0x130 + 0x60,
            SCENE + 0x6f8,
            SCENE + 0x738,
            SCENE + 0x778,
        ] {
            fill_matrix(memory, at, identity);
        }
        fill_matrix(memory, 0x1200, incoming);
        if alias {
            fill_matrix(memory, 0x1e4, incoming);
        }
        let mut expected = *memory;
        if !miss {
            let inst = INST[usize::from(duplicate)] as usize;
            let position = if alias {
                [101., 102., 103.]
            } else {
                [4., -5., 6.]
            }
            .map(f32::to_bits);
            for (i, value) in position.into_iter().enumerate() {
                put(&mut expected, inst + 0x44 + i * 4, value);
            }
            for (i, value) in incoming.into_iter().enumerate() {
                put(&mut expected, inst + 0x50 + i * 4, value);
            }
            let mut world = scaled;
            if alias {
                world[3] = position[0];
                world[7] = position[1];
                world[11] = position[2];
            }
            for (i, value) in world.into_iter().enumerate() {
                put(&mut expected, inst + 0xe4 + i * 4, value);
            }
        }
        run(&mut p);
        let out = &p[REQUEST..];
        let (calls, qkind, receiver, node, selector, source, method) = match kind {
            1 => (1, 1, MESH, 1, 2, 0x1250, MT + 0x10),
            2 => (1, 2, SCENE, ABSENT, 2, 0x1250, ST + 0x20),
            3 => (1, 1, MESH, 1, 2, NODES + 0x130 + 0x20, MT + 0x10),
            4 => (1, 2, SCENE, ABSENT, 2, SCENE + 0x778, ST + 0x20),
            _ => (0, 0, 0, ABSENT, 0, ABSENT, 0),
        };
        let result = if miss {
            ABSENT
        } else if duplicate {
            0x344
        } else {
            0x1e4
        };
        assert_eq!(
            std::array::from_fn::<_, 13, _>(|i| get(out, i * 4)),
            [
                result, 0x7f, 0, 0xffff, 0x1f80, 0, calls, qkind, receiver, node, selector, source,
                method
            ]
        );
        let mut regs = [[0u8; 10]; 8];
        if !miss {
            regs[7] = [0, 0, 0, 0, 0, 0, 0, 0xc0, 0xff, 0x3f];
        }
        for (actual, expected) in out[52..132].chunks_exact(10).zip(regs) {
            assert_eq!(actual, expected);
        }
        if let Some(at) = out[132..].iter().zip(expected).position(|(a, b)| *a != b) {
            panic!(
                "kind {kind}, alias {alias}, duplicate {duplicate}, byte {at:#x}: {:02x} != {:02x}",
                out[132 + at],
                expected[at]
            );
        }
    }
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_EFFECT_INSTANCE_MATRIX_ORACLE").unwrap_or_else(|| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/oracle/layer1/render-vtable/contact-support-18800/stage-cascade/effect-instance-matrix.exe").into_os_string()
    });
    let dll = std::env::var_os("FPARKAN_EFFECT_DLL").unwrap_or_else(|| {
        PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy\Effect.dll").into_os_string()
    });
    let mut command = Command::new(exe);
    command.arg(dll).arg("--vectors");
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
#[ignore = "requires the SHA-checked GOG DLLs and x86 Effect matrix oracle"]
fn generated_matches_original() {
    property::compare(
        "Effect.dll RVA 0x4930/0x63d0",
        property::seed(0x4930),
        1024,
        (0u32..5, 0u32..3, 0u32..4, any::<u32>(), any::<u64>()),
        |(kind, count, order, choices, seed)| fixture(kind, count, order, choices, seed),
        original,
        run,
    );
}
