use super::*;
use crate::{oracle, property, X87Stack};
use proptest::prelude::*;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

const HEADER: usize = 112;
const REPLY: usize = 96;
const LIB: u32 = 0x20000;
const DEST: u32 = 0x80000;
const VIEW: u32 = 0x100000;
const RESOURCE_LEN: usize = 401;
const DEST_LEN: usize = 160;

fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn pattern(length: usize, seed: u32) -> Vec<u8> {
    let mut state = seed;
    (0..length)
        .map(|_| {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            (state >> 24) as u8
        })
        .collect()
}

fn resource(size: u32, seed: u32) -> Vec<u8> {
    let mut bytes = pattern(RESOURCE_LEN, seed);
    bytes[..16].fill(0);
    bytes[..4].copy_from_slice(b"NRes");
    put(&mut bytes, 4, 0x100);
    put(&mut bytes, 8, 2);
    put(&mut bytes, 12, RESOURCE_LEN as u32);
    // The 0x111 directory offset deliberately exercises unaligned DWORDs.
    let directory = RESOURCE_LEN - 128;
    for (i, (offset, name)) in [(16, b"A"), (144, b"B")].into_iter().enumerate() {
        let at = directory + i * 64;
        bytes[at..at + 64].fill(0);
        put(&mut bytes, at, 0x656c6946);
        put(&mut bytes, at + 12, size);
        bytes[at + 20] = name[0];
        put(&mut bytes, at + 56, offset);
        put(&mut bytes, at + 60, i as u32);
    }
    bytes
}

fn stack(seed: u32, full: bool, top: u16, flags: u16) -> X87Stack {
    let mut state = X87Stack {
        status: (top << 11) | flags,
        tags: if full { 0 } else { 0xffff },
        st: [[0; 10]; 8],
    };
    for (i, reg) in state.st.iter_mut().enumerate() {
        reg[..4].copy_from_slice(&seed.wrapping_add(i as u32 * 0x10101).to_le_bytes());
        reg[4..8].copy_from_slice(&0x8000_0000_u32.wrapping_add(i as u32).to_le_bytes());
        reg[8..].copy_from_slice(&(0x3fff_u16 + i as u16).to_le_bytes());
    }
    state
}

fn packet(
    mode: u32,
    index: u32,
    offset: u32,
    resource: &[u8],
    dest: &[u8],
    state: X87Stack,
) -> Vec<u8> {
    let mut bytes = vec![0; HEADER + resource.len() + dest.len() + REPLY + dest.len()];
    for (i, value) in [
        mode,
        index,
        resource.len() as u32,
        dest.len() as u32,
        offset,
        0x7f,
        u32::from(state.status),
        u32::from(state.tags),
    ]
    .into_iter()
    .enumerate()
    {
        put(&mut bytes, i * 4, value);
    }
    for (i, reg) in state.st.iter().enumerate() {
        bytes[32 + i * 10..42 + i * 10].copy_from_slice(reg);
    }
    bytes[HEADER..HEADER + resource.len()].copy_from_slice(resource);
    bytes[HEADER + resource.len()..HEADER + resource.len() + dest.len()].copy_from_slice(dest);
    bytes
}

fn run(bytes: &mut [u8]) -> u32 {
    let mode = word(bytes, 0);
    let index = word(bytes, 4);
    let resource_len = word(bytes, 8) as usize;
    let dest_len = word(bytes, 12) as usize;
    let offset = word(bytes, 16);
    assert_eq!(word(bytes, 20), 0x7f);
    let resource = &bytes[HEADER..HEADER + resource_len];
    let dest_at = HEADER + resource_len;
    let dest = &bytes[dest_at..dest_at + dest_len];
    let reply = dest_at + dest_len;
    assert_eq!(bytes.len(), reply + REPLY + dest_len);
    let count = word(resource, 8);
    let directory = VIEW + resource_len as u32 - count * 64;
    let mut heap = Heap::default();
    heap.map_view(VIEW, Arc::from(resource));
    let lib = vec![LIBRARY_VTABLE, count, VIEW, directory];
    heap.blocks.insert(LIB, lib.clone());
    heap.blocks.insert(
        DEST,
        dest.chunks_exact(4)
            .map(|p| u32::from_le_bytes(p.try_into().unwrap()))
            .collect(),
    );
    assert_eq!(dest_len % 4, 0);
    let mut state = X87Stack {
        status: word(bytes, 24) as u16,
        tags: word(bytes, 28) as u16,
        st: std::array::from_fn(|i| bytes[32 + i * 10..42 + i * 10].try_into().unwrap()),
    };
    let mut data = CtorData::default();
    data.dispatch[(0x3a1b8 - 0x3a058) / 4] = if mode & 1 == 0 {
        0x1002_6070
    } else {
        0x1001_e5d0
    };
    data.dispatch[super::super::texture_object::FINISH_ROWS] = if mode & 2 == 0 {
        super::super::texture_object::NO_EMMS
    } else {
        super::super::texture_object::EMMS_HELPER
    };
    let eax = copy_entry_12010(&mut heap, &data, &mut state, LIB, index, DEST + offset);
    assert_eq!(heap.blocks[&LIB], lib);
    assert_eq!(heap.blocks.len(), 2);
    put(bytes, reply, eax);
    put(bytes, reply + 4, 0x7f);
    put(bytes, reply + 8, u32::from(state.status));
    put(bytes, reply + 12, u32::from(state.tags));
    for (i, reg) in state.st.iter().enumerate() {
        bytes[reply + 16 + i * 10..reply + 26 + i * 10].copy_from_slice(reg);
    }
    bytes[reply + REPLY..].copy_from_slice(heap.bytes(DEST, 0x1203d));
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_NGI_RES_COPY_ENTRY_ORACLE").unwrap_or_else(|| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/oracle/layer1/render-vtable/s7m34-registration/ngi-res-copy-entry.exe")
            .into_os_string()
    });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy").into_os_string());
    let mut command = Command::new(exe);
    command
        .arg(Path::new(&root).join("Ngi32.dll"))
        .arg("--stdio");
    let dest_len = word(&inputs[0], 12) as usize;
    let response = REPLY + dest_len;
    oracle::standalone_results(command, inputs[0].len() - response, response, inputs)
}

fn fixed_inputs() -> Vec<Vec<u8>> {
    let mut inputs = Vec::new();
    for mode in 0..4 {
        // Aligned zero counts still call the finish slot. A non-empty x87
        // stack distinguishes the scalar return from EMMS without a MOVQ.
        for offset in [8, 12, 16] {
            if mode & 1 != 0 && offset == 12 {
                continue;
            }
            inputs.push(packet(
                mode,
                0,
                offset,
                &resource(0, offset),
                &pattern(DEST_LEN, offset),
                stack(offset, true, 3, 0x25),
            ));
        }
        for size in [1, 3, 4, 7, 8, 9, 15, 16, 17, 96] {
            for offset in 8..16 {
                let seed = 0x12010 ^ (size * 31 + offset);
                let res = resource(size, seed);
                let dest = pattern(DEST_LEN, !seed);
                inputs.push(packet(
                    mode,
                    offset & 1,
                    offset,
                    &res,
                    &dest,
                    stack(
                        seed,
                        offset & 2 != 0,
                        (offset - 8) as u16,
                        (size & 0x3f) as u16,
                    ),
                ));
            }
        }
        for index in [2, u32::MAX, 0x8000_0000] {
            inputs.push(packet(
                mode,
                index,
                8,
                &resource(17, index),
                &pattern(DEST_LEN, index),
                stack(index, true, 7, 0x3f),
            ));
        }
    }
    inputs
}

#[test]
fn valid_entries_and_bounds_preserve_guards() {
    for mut input in fixed_inputs() {
        let resource_len = word(&input, 8) as usize;
        let dest_len = word(&input, 12) as usize;
        let index = word(&input, 4);
        let offset = word(&input, 16) as usize;
        let before = input[HEADER + resource_len..HEADER + resource_len + dest_len].to_vec();
        let mut expected = before;
        if index < 2 {
            let row = HEADER + resource_len - 128 + index as usize * 64;
            let size = word(&input, row + 12) as usize;
            let source = HEADER + word(&input, row + 56) as usize;
            expected[offset..offset + size].copy_from_slice(&input[source..source + size]);
        }
        run(&mut input);
        let reply = HEADER + resource_len + dest_len;
        assert_eq!(word(&input, reply), u32::from(index < 2));
        assert_eq!(&input[reply + REPLY..], &expected);
    }
}

#[test]
#[ignore = "requires GOG Ngi32.dll and the standalone x86 fixture"]
fn fixed_vectors_match_original_full() {
    let inputs = fixed_inputs();
    for (i, (mut actual, (eax, expected))) in
        inputs.iter().cloned().zip(original(&inputs)).enumerate()
    {
        assert_eq!(run(&mut actual), eax, "case {i} EAX");
        assert_eq!(actual, expected, "case {i} memory and x87");
    }
}

#[test]
#[ignore = "requires GOG Ngi32.dll and the standalone x86 fixture"]
fn generated_vectors_match_original_full() {
    let strategy = (
        0_u32..4,
        prop_oneof![Just(0), Just(1), Just(2), Just(u32::MAX)],
        8_u32..16,
        1_u32..=96,
        any::<u32>(),
        any::<bool>(),
        0_u16..8,
        0_u16..64,
    );
    property::compare(
        "Ngi32.dll RVA 0x12010",
        property::seed(0x12010),
        1024,
        strategy,
        |(mode, index, offset, size, seed, full, top, flags)| {
            packet(
                mode,
                index,
                offset,
                &resource(size, seed),
                &pattern(DEST_LEN, !seed),
                stack(seed, full, top, flags),
            )
        },
        original,
        run,
    );
}

#[test]
#[ignore = "requires the GOG AutoMAP land.map and standalone x86 fixture"]
fn automap_matches_original_full() {
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy").into_os_string());
    let resource = std::fs::read(Path::new(&root).join("DATA/MAPS/AutoMAP/land.map")).unwrap();
    assert_eq!(word(&resource, 8), 1);
    let row = resource.len() - 64;
    assert_eq!(
        (word(&resource, row + 12), word(&resource, row + 56)),
        (0x24dea, 0x10)
    );
    let dest = pattern((0x24dea + 24 + 7) & !7, 0x12010);
    for mode in 0..4 {
        let input = packet(mode, 0, 8, &resource, &dest, stack(0x12010, true, 3, 0x21));
        let (eax, expected) = original(std::slice::from_ref(&input)).pop().unwrap();
        let mut actual = input;
        assert_eq!(run(&mut actual), eax);
        assert!(actual == expected, "AutoMAP mode {mode} differs");
    }
}
