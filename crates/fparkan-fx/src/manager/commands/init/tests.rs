use super::*;
use crate::manager::{resources::RowAllocator, transforms::EffectArithmetic};
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const BASE: u32 = 0x20_0000;
const IMAGE: u32 = 0x1000_0000;
const MANAGER: u32 = 0x100;
const COMMAND: u32 = 0x200;
const DESC: u32 = 0x380;
const ALT: u32 = 0x480;
const ROWS: u32 = 0x700;
const SCRATCH: u32 = IMAGE + 0x23b70;
const ARENA: usize = 0x900;
const REQUEST: usize = 128 + ARENA;
const RESPONSE: usize = 256 + ARENA;

fn get(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}
fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}
fn write_text(mem: &mut [u8], at: u32, text: &[u8]) {
    let at = at as usize;
    mem[at..at + text.len()].copy_from_slice(text);
    mem[at + text.len()] = 0;
}
fn next(seed: &mut u64) -> u32 {
    *seed = seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    (*seed >> 32) as u32
}

fn fixture(choices: u32, seed: u64) -> Vec<u8> {
    let mut seed = seed;
    let mut packet = vec![0; REQUEST + RESPONSE];
    let mem = &mut packet[128..REQUEST];
    for word in mem.chunks_exact_mut(4) {
        word.copy_from_slice(&next(&mut seed).to_le_bytes());
    }
    let desc = if choices & 0x40 != 0 {
        COMMAND + 0x40
    } else {
        DESC
    };
    put(mem, (COMMAND + 0x18) as usize, desc);
    for d in [desc, ALT] {
        put(mem, (d + 4) as usize, next(&mut seed));
        for offset in (8..0x7c).step_by(4) {
            let value = if choices & 0x200 != 0 {
                [
                    0,
                    0x8000_0000,
                    1,
                    0x807f_ffff,
                    0x7f80_0000,
                    0xff80_0000,
                    0x7f81_2345,
                    0xffc5_6789,
                    0x3f80_0000,
                ][next(&mut seed) as usize % 9]
            } else {
                (((next(&mut seed) % 129) as i32 - 64) as f32 * 0.0625).to_bits()
            };
            put(mem, (d + offset) as usize, value);
        }
        write_text(
            mem,
            d + 0x88,
            if choices & 0x80 != 0 {
                b""
            } else {
                b"effects.rlb"
            },
        );
        write_text(
            mem,
            d + 0xa8,
            if choices & 0x100 != 0 {
                b""
            } else {
                b"NE_shield_g"
            },
        );
    }
    let key: [u8; 64] = mem[(desc + 0x88) as usize..(desc + 0xc8) as usize]
        .try_into()
        .unwrap();
    mem[ROWS as usize..ROWS as usize + 64].copy_from_slice(&key);
    if choices & 0x20 == 0 {
        mem[ROWS as usize] = b'X';
        mem[ROWS as usize + 1] = 0;
    }
    put(mem, (MANAGER + 0x7c) as usize, (choices >> 4) & 1);
    put(mem, (MANAGER + 0x80) as usize, 4);
    for (i, value) in [
        choices & 15,
        ((choices >> 12) & 7) << 11,
        0xffff,
        if choices & 0x10000 != 0 {
            0x9f80
        } else {
            0x1f80
        },
    ]
    .into_iter()
    .enumerate()
    {
        put(&mut packet, i * 4, value);
    }
    for reg in packet[48..128].chunks_exact_mut(10) {
        let sig = ((u64::from(next(&mut seed)) << 32) | u64::from(next(&mut seed))) | (1 << 63);
        reg[..8].copy_from_slice(&sig.to_le_bytes());
        reg[8..].copy_from_slice(&0x3fffu16.to_le_bytes());
    }
    packet
}

struct Host {
    action: u32,
    calls: u32,
    count: u32,
    event: [u8; 64],
}
impl RowAllocator for Host {
    fn allocate(&mut self, _: &mut Heap, _: u32, _: u32) -> Result<u32, TransformError> {
        panic!("the fixture reserves four material rows")
    }
    fn free(&mut self, _: &mut Heap, _: u32, _: u32) -> Result<(), TransformError> {
        panic!("the fixture reserves four material rows")
    }
}
impl MaterialHost for Host {
    fn wear(
        &mut self,
        heap: &mut Heap,
        _: u32,
        text: u32,
        _: u32,
        arithmetic: &mut EffectArithmetic<'_>,
    ) -> Result<u32, TransformError> {
        self.calls += 1;
        assert_eq!(self.calls, 1);
        self.count = read_word(heap, BASE + MANAGER + 0x7c, 0)?;
        for (i, chunk) in self.event.chunks_exact_mut(4).enumerate() {
            chunk.copy_from_slice(&read_word(heap, text + i as u32 * 4, 0)?.to_le_bytes());
        }
        if self.action & 1 != 0 {
            write_word(heap, BASE + COMMAND + 0x18, BASE + ALT, 0)?;
        }
        if self.action & 2 != 0 {
            let desc = read_word(heap, BASE + COMMAND + 0x18, 0)?;
            heap.try_store_u8(desc + 0x88, b'Z')
                .map_err(|address| TransformError::Write { rva: 0, address })?;
        }
        if self.action & 4 != 0 {
            arithmetic.stack.fld_m32(0x3f80_0000);
            arithmetic.stack.fstp_m32();
        }
        if self.action & 8 != 0 {
            *arithmetic.mxcsr |= 0x20;
        }
        Ok(0x1234_abcd)
    }
}

fn run(packet: &mut [u8]) -> u32 {
    assert_eq!(packet.len(), REQUEST + RESPONSE);
    let action = get(packet, 0);
    let mut stack = X87Stack {
        status: get(packet, 4) as u16,
        tags: get(packet, 8) as u16,
        st: std::array::from_fn(|i| packet[48 + i * 10..58 + i * 10].try_into().unwrap()),
    };
    let mut mxcsr = get(packet, 12);
    let original = &packet[128..REQUEST];
    let mut mem = original.to_vec();
    let desc = get(&mem, (COMMAND + 0x18) as usize);
    put(&mut mem, (COMMAND + 0x18) as usize, BASE + desc);
    put(&mut mem, (MANAGER + 0x10) as usize, 0x1234);
    put(&mut mem, (MANAGER + 0x78) as usize, BASE + ROWS);
    let mut heap = Heap::default();
    heap.blocks
        .insert(BASE, mem.chunks_exact(4).map(|b| get(b, 0)).collect());
    heap.blocks.insert(SCRATCH, vec![0xa5a5_a5a5; 16]);
    let mut host = Host {
        action,
        calls: 0,
        count: 0,
        event: [0; 64],
    };
    initialize_command_103b0(
        &mut heap,
        IMAGE,
        BASE + COMMAND,
        BASE + MANAGER,
        0,
        &mut EffectArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
            cell: &mut 0,
        },
        &mut host,
    )
    .unwrap();
    for (dst, value) in mem
        .chunks_exact_mut(4)
        .zip(heap.blocks.remove(&BASE).unwrap())
    {
        dst.copy_from_slice(&value.to_le_bytes());
    }
    let desc = get(&mem, (COMMAND + 0x18) as usize) - BASE;
    put(&mut mem, (COMMAND + 0x18) as usize, desc);
    assert_eq!(get(&mem, (MANAGER + 0x78) as usize), BASE + ROWS);
    for at in [MANAGER + 0x10, MANAGER + 0x78] {
        put(&mut mem, at as usize, get(original, at as usize));
    }
    let out = &mut packet[REQUEST..];
    out.fill(0);
    for (i, value) in [
        0x7f,
        u32::from(stack.status),
        u32::from(stack.tags),
        mxcsr,
        host.calls,
        host.count,
    ]
    .into_iter()
    .enumerate()
    {
        put(out, i * 4, value);
    }
    for (dst, reg) in out[32..112].chunks_exact_mut(10).zip(stack.st) {
        dst.copy_from_slice(&reg);
    }
    out[128..192].copy_from_slice(&host.event);
    for (dst, word) in out[192..256]
        .chunks_exact_mut(4)
        .zip(heap.blocks.remove(&SCRATCH).unwrap())
    {
        dst.copy_from_slice(&word.to_le_bytes());
    }
    out[256..].copy_from_slice(&mem);
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_EFFECT_COMMAND_INIT_ORACLE").unwrap_or_else(|| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/oracle/validation-20261226/effect_command_init/effect-command-init.exe")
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
fn authored_tracks_and_bound_are_published() {
    let mut p = fixture(0x20, 0x103b0);
    let mem = &mut p[128..REQUEST];
    for (offset, bits) in [(8, 0xc000_0000), (12, 0x4040_0000), (16, 0x3f40_0000)] {
        put(mem, (DESC + offset) as usize, bits);
    }
    for start in [0x28, 0x64] {
        for (i, bits) in [0x4040_0000, 0x4080_0000, 0].into_iter().enumerate() {
            put(mem, (DESC + start + i as u32 * 4) as usize, bits);
        }
        for (i, bits) in [0, 0, 0x4140_0000].into_iter().enumerate() {
            put(mem, (DESC + start + 12 + i as u32 * 4) as usize, bits);
        }
    }
    run(&mut p);
    let mem = &p[REQUEST + 256..];
    for (offset, value) in [
        (0x14, 0x41c0_0000),
        (0x20, 0),
        (0x24, 0x4040_0000),
        (0x28, 0),
        (0x2c, 0x3f40_0000),
        (0x9c, 0xc040_0000),
        (0xa0, 0xc080_0000),
        (0xa4, 0x4140_0000),
    ] {
        assert_eq!(
            get(mem, (COMMAND + offset) as usize),
            value,
            "offset {offset:#x}"
        );
    }
}

#[test]
#[ignore = "requires SHA-checked GOG images and the x86 Effect oracle"]
fn fixed_initializers_match_original() {
    let inputs: Vec<_> = [
        0, 1, 2, 4, 8, 15, 0x20, 0x40, 0x60, 0x80, 0x100, 0x200, 0x2ff, 0x1020,
    ]
    .into_iter()
    .map(|c| fixture(c, 0x103b0))
    .collect();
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
#[ignore = "requires the licensed GOG effects.rlb and the x86 Effect oracle"]
fn licensed_command_bodies_match_original() {
    let root = std::env::var_os("FPARKAN_CORPUS_PART1_ROOT")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let bytes = std::fs::read(std::path::Path::new(&root).join("effects.rlb"))
        .expect("read GOG effects.rlb");
    let archive = fparkan_nres::decode(bytes.into(), fparkan_nres::ReadProfile::Compatible)
        .expect("decode GOG effects.rlb");
    let mut cases = Vec::new();
    for (name, expected_count) in [
        ("f_brige_ray", 1),
        ("exp_m_wing_pizdec2", 1),
        ("r_shield_g", 3),
    ] {
        let entry = archive.find(name).expect("FXID entry");
        let document = crate::decode_fxid(archive.payload(entry).expect("FXID payload").into())
            .expect("decode FXID");
        let commands: Vec<_> = document
            .commands()
            .iter()
            .filter(|command| matches!(command.opcode, crate::FxOpcode::Op3 | crate::FxOpcode::Op9))
            .collect();
        assert_eq!(commands.len(), expected_count, "{name}");
        for command in commands {
            let mut packet = fixture(0, 0x103b0);
            let mem = &mut packet[128..REQUEST];
            put(mem, DESC as usize, command.word);
            let start = DESC as usize + 4;
            mem[start..start + command.raw_body.len()].copy_from_slice(&command.raw_body);
            cases.push((name, packet));
        }
    }
    let inputs: Vec<_> = cases.iter().map(|(_, packet)| packet.clone()).collect();
    let expected = original(&inputs);
    for ((name, mut input), (eax, native)) in cases.into_iter().zip(expected) {
        assert_eq!(run(&mut input), eax, "{name}");
        if let Some(at) = input.iter().zip(&native).position(|(a, b)| a != b) {
            panic!(
                "{name}, byte {at:#x}: Rust {:02x}, original {:02x}",
                input[at], native[at]
            );
        }
        let mem = &input[REQUEST + 256..];
        assert_eq!(get(mem, (COMMAND + 0x40) as usize), 0xabcd_0000, "{name}");
        if name == "f_brige_ray" {
            assert_eq!(get(mem, (COMMAND + 0x14) as usize), 0x402e_d9ec);
        } else if name == "exp_m_wing_pizdec2" {
            assert_eq!(get(mem, (COMMAND + 0x14) as usize), 0x405d_b3d7);
        }
    }
}

#[test]
#[ignore = "requires SHA-checked GOG images and the x86 Effect oracle"]
fn generated_initializers_match_original() {
    property::compare(
        "Effect.dll RVA 0x103b0 command initialization",
        property::seed(0x103b0),
        1024,
        (any::<u32>(), any::<u64>()),
        |(choices, seed)| fixture(choices, seed),
        original,
        run,
    );
}
