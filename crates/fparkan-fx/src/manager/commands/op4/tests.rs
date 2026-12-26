use super::*;
use crate::manager::{
    resources::RowAllocator,
    transforms::{write_word, EffectArithmetic},
};
use crate::{oracle, property};
use fparkan_x87::X87Stack;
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
fn next(seed: &mut u64) -> u32 {
    *seed = seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    (*seed >> 32) as u32
}
fn fixture(choices: u32, mut seed: u64) -> Vec<u8> {
    let mut packet = vec![0; REQUEST + RESPONSE];
    let mem = &mut packet[128..REQUEST];
    for word in mem.chunks_exact_mut(4) {
        word.copy_from_slice(&next(&mut seed).to_le_bytes());
    }
    for desc in [DESC, ALT] {
        for offset in (4..=0xc8).step_by(4) {
            let value = if choices & 0x100 != 0 {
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
            put(mem, (desc + offset) as usize, value);
        }
        for (offset, text) in [(0x88, b"effects.rlb" as &[u8]), (0xa8, b"NE_smalllight")] {
            let at = (desc + offset) as usize;
            mem[at..at + text.len()].copy_from_slice(text);
            mem[at + text.len()] = 0;
        }
    }
    let key: [u8; 64] = mem[(DESC + 0x88) as usize..(DESC + 0xc8) as usize]
        .try_into()
        .unwrap();
    mem[ROWS as usize..ROWS as usize + 64].copy_from_slice(&key);
    if choices & 0x80 == 0 {
        mem[ROWS as usize] = b'X';
        mem[ROWS as usize + 1] = 0;
    }
    put(mem, (MANAGER + 0x7c) as usize, (choices >> 6) & 1);
    put(mem, (MANAGER + 0x80) as usize, 4);
    put(mem, (COMMAND + 0x18) as usize, DESC);
    put(
        mem,
        (COMMAND + 0xfc) as usize,
        if choices & 0x200 != 0 { ALT } else { DESC },
    );
    for (i, value) in [
        choices & 63,
        ((choices >> 10) & 7) << 11,
        0xffff,
        if choices & 0x2000 != 0 {
            0x9f80
        } else {
            0x1f80
        },
        next(&mut seed),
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
    divisor: u32,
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
        if self.action & 16 != 0 {
            write_word(heap, BASE + COMMAND + 0xfc, BASE + ALT, 0)?;
        }
        if self.action & 32 != 0 {
            let desc = read_word(heap, BASE + COMMAND + 0xfc, 0)?;
            write_word(heap, desc + 0xc8, self.divisor, 0)?;
        }
        Ok(0x1234_abcd)
    }
}

fn run(packet: &mut [u8]) -> u32 {
    assert_eq!(packet.len(), REQUEST + RESPONSE);
    let mut stack = X87Stack {
        status: get(packet, 4) as u16,
        tags: get(packet, 8) as u16,
        st: std::array::from_fn(|i| packet[48 + i * 10..58 + i * 10].try_into().unwrap()),
    };
    let mut mxcsr = get(packet, 12);
    let original = &packet[128..REQUEST];
    let mut mem = original.to_vec();
    for at in [COMMAND + 0x18, COMMAND + 0xfc] {
        let offset = get(&mem, at as usize);
        put(&mut mem, at as usize, BASE + offset);
    }
    put(&mut mem, (MANAGER + 0x10) as usize, 0x1234);
    put(&mut mem, (MANAGER + 0x78) as usize, BASE + ROWS);
    let mut heap = Heap::default();
    heap.blocks
        .insert(BASE, mem.chunks_exact(4).map(|b| get(b, 0)).collect());
    heap.blocks.insert(SCRATCH, vec![0xa5a5_a5a5; 16]);
    let mut host = Host {
        action: get(packet, 0),
        divisor: get(packet, 16),
        calls: 0,
        count: 0,
        event: [0; 64],
    };
    initialize_op4_108c0(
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
    for at in [COMMAND + 0x18, COMMAND + 0xfc] {
        let offset = get(&mem, at as usize) - BASE;
        put(&mut mem, at as usize, offset);
    }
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
    let exe = std::env::var_os("FPARKAN_EFFECT_COMMAND_OP4_ORACLE").unwrap_or_else(|| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(
                "../../target/oracle/validation-20261226/effect_command_op4/effect-command-op4.exe",
            )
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
fn reciprocal_uses_the_current_descriptor_after_callback() {
    for (action, divisor, alternate, expected, exception) in [
        (0, 0x4396_0000, 0, 0x3b5a_740e, 0),
        (16, 0x4396_0000, 0x8000_0000, 0xff80_0000, 4),
        (48, 0x4396_0000, 0x4396_0000, 0x7f80_0000, 4),
    ] {
        let mut packet = fixture(action, 0x108c0);
        put(&mut packet, 16, 0);
        let mem = &mut packet[128..REQUEST];
        put(mem, (DESC + 0xc8) as usize, divisor);
        put(mem, (ALT + 0xc8) as usize, alternate);
        run(&mut packet);
        let out = &packet[REQUEST..];
        assert_eq!(get(out, 256 + (COMMAND + 0x100) as usize), expected);
        assert_eq!(get(out, 4) & 4, exception);
    }
}

#[test]
fn unreadable_divisor_leaves_the_loaded_one_on_the_stack() {
    let packet = fixture(0, 0x108c0);
    let mut mem = packet[128..REQUEST].to_vec();
    put(&mut mem, (COMMAND + 0x18) as usize, BASE + DESC);
    put(&mut mem, (COMMAND + 0xfc) as usize, 0);
    put(&mut mem, (MANAGER + 0x10) as usize, 0x1234);
    put(&mut mem, (MANAGER + 0x78) as usize, BASE + ROWS);
    let mut heap = Heap::default();
    heap.blocks
        .insert(BASE, mem.chunks_exact(4).map(|b| get(b, 0)).collect());
    heap.blocks.insert(SCRATCH, vec![0xa5a5_a5a5; 16]);
    let mut host = Host {
        action: 0,
        divisor: 0,
        calls: 0,
        count: 0,
        event: [0; 64],
    };
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut cell = 0;
    assert_eq!(
        initialize_op4_108c0(
            &mut heap,
            IMAGE,
            BASE + COMMAND,
            BASE + MANAGER,
            0,
            &mut EffectArithmetic {
                stack: &mut stack,
                mxcsr: &mut mxcsr,
                cell: &mut cell
            },
            &mut host,
        ),
        Err(TransformError::Read {
            rva: 0x108d9,
            address: 0xc8
        })
    );
    assert_eq!((stack.status >> 11) & 7, 7);
    assert_eq!(stack.fstp_m32(), 0x3f80_0000);
    assert_eq!(read_word(&heap, BASE + COMMAND + 0x40, 0), Ok(0xabcd_0000));
}

fn compare(inputs: Vec<Vec<u8>>, labels: Vec<&str>) {
    let expected = original(&inputs);
    for ((mut input, (eax, native)), name) in inputs.into_iter().zip(expected).zip(labels) {
        assert_eq!(run(&mut input), eax, "{name}");
        if let Some(at) = input.iter().zip(&native).position(|(a, b)| a != b) {
            panic!(
                "{name}, byte {at:#x}: Rust {:02x}, original {:02x}",
                input[at], native[at]
            );
        }
    }
}

#[test]
#[ignore = "requires the SHA-checked GOG images and x86 Effect oracle"]
fn fixed_op4_matches_original() {
    let choices = [
        0, 1, 2, 4, 8, 16, 32, 48, 63, 0x40, 0xc0, 0x100, 0x200, 0x3ff,
    ];
    let mut inputs = choices.map(|c| fixture(c, 0x108c0)).to_vec();
    for divisor in [0x4396_0000, 0x8000_0000, 0, 0x7f80_0000, 0x7fc5_6789, 1] {
        let mut packet = fixture(0, 0x108c0);
        put(&mut packet[128..REQUEST], (DESC + 0xc8) as usize, divisor);
        inputs.push(packet);
    }
    let labels = vec!["fixed"; inputs.len()];
    compare(inputs, labels);
}

#[test]
#[ignore = "requires the licensed GOG effects.rlb and x86 Effect oracle"]
fn licensed_op4_bodies_match_original() {
    let root = std::env::var_os("FPARKAN_CORPUS_PART1_ROOT")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let bytes =
        std::fs::read(std::path::Path::new(&root).join("effects.rlb")).expect("read effects.rlb");
    let archive = fparkan_nres::decode(bytes.into(), fparkan_nres::ReadProfile::Compatible)
        .expect("decode effects.rlb");
    let mut inputs = Vec::new();
    let names = ["rm_smalllight_r", "rm_smalllight_w"];
    for name in names {
        let entry = archive.find(name).expect("FXID entry");
        let doc = crate::decode_fxid(archive.payload(entry).expect("FXID payload").into())
            .expect("decode FXID");
        let command = doc
            .commands()
            .iter()
            .find(|c| c.opcode == crate::FxOpcode::Op4)
            .expect("Op4");
        let mut packet = fixture(0, 0x108c0);
        let mem = &mut packet[128..REQUEST];
        put(mem, DESC as usize, command.word);
        let start = DESC as usize + 4;
        mem[start..start + command.raw_body.len()].copy_from_slice(&command.raw_body);
        let mut output = packet.clone();
        run(&mut output);
        let out = &output[REQUEST..];
        assert_eq!(get(out, 256 + (COMMAND + 0x100) as usize), 0x3b5a_740e);
        assert_eq!(get(out, 4), 0x4020);
        inputs.push(packet.clone());
        if name == "rm_smalllight_w" {
            put(
                &mut packet[128..REQUEST],
                (DESC + 0xc8) as usize,
                0x8000_0000,
            );
            let mut output = packet.clone();
            run(&mut output);
            let out = &output[REQUEST..];
            assert_eq!(get(out, 256 + (COMMAND + 0x100) as usize), 0xff80_0000);
            assert_eq!(get(out, 4), 0x4024);
            inputs.push(packet);
        }
    }
    compare(
        inputs,
        vec![names[0], names[1], "rm_smalllight_w with negative zero"],
    );
}

#[test]
#[ignore = "requires the SHA-checked GOG images and x86 Effect oracle"]
fn generated_op4_matches_original() {
    property::compare(
        "Effect.dll RVA 0x108c0 Op4",
        property::seed(0x108c0),
        1024,
        (any::<u32>(), any::<u64>()),
        |(choices, seed)| fixture(choices, seed),
        original,
        run,
    );
}
