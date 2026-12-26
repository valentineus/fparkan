use super::face::{face_10910, FaceScales};
use crate::{ngi32::driver::Heap, X87Stack};

const OBJECT: u32 = 0x1000_0000;
const DIRECTORY: u32 = 0x2000_0000;
const FACES: u32 = 0x3000_0000;
const POSITION: u32 = 0x4000_0000;
const NORMALS: u32 = 0x5000_0000;
const AUX: u32 = 0x6000_0000;
const UV0: u32 = 0x7000_0000;
const UV1: u32 = 0x8000_0000;
const EXTERNAL: u32 = 0x9000_0000;
const FACE_REPLY_SIZE: usize = 556;

fn bit(scenario: u32, n: u32) -> bool {
    scenario & (1 << n) != 0
}

fn put16(bytes: &mut [u8], at: usize, value: u16) {
    bytes[at..at + 2].copy_from_slice(&value.to_le_bytes());
}

fn words(bytes: &[u8]) -> Vec<u32> {
    bytes
        .chunks_exact(4)
        .map(|c| u32::from_le_bytes(c.try_into().unwrap()))
        .collect()
}

fn face_fixture(scenario: u32) -> (Heap, u32, u32, FaceScales) {
    let mut heap = Heap::default();
    let mut object: Vec<u32> = (0..0x7b48 / 4).map(|i| 0x5a00_0000 | i).collect();
    let mut position = Vec::new();
    let mut normals = Vec::new();
    let mut aux = Vec::new();
    let mut uv0 = Vec::new();
    let mut uv1 = Vec::new();
    for i in 0..8 {
        for axis in 0..4 {
            position.push(0x3f00_0000 + i * 0x10000 + axis * 0x100);
        }
        normals.push(0x7f00_8080 ^ (i * 0x0705_0301));
        aux.extend([0xabc0_0000 | i, 0xdef0_0000 | i]);
        uv0.extend([(0x1234 + i) | ((0xfedc - i) << 16), 0xabcd_ef00 | i]);
        uv1.extend([(0x8000 + i) | ((0x7fff - i) << 16), 0x9876_5400 | i]);
    }
    let mut external = [0x3f00_0000, 0xbf80_0000, 0x4000_0000];
    if bit(scenario, 11) {
        position[4] = 0x7fc1_2345;
        position[9] = 0x8000_0000;
        position[14] = 1;
        external[0] = 0x7f80_0001;
        external[2] = 0x8000_0000;
    }
    let mut faces = [[0u8; 28]; 2];
    let mut directory = [0u32; 4];
    for i in 0..2usize {
        let p = &mut faces[i];
        p[..4].copy_from_slice(&(0x0102_0304 + i as u32).to_le_bytes());
        p[4] = 0x39 + i as u8;
        p[5] = 0xa5 + i as u8;
        put16(p, 8, if i == 0 { 1 } else { 0 });
        put16(p, 10, 2);
        put16(p, 12, if i == 0 { 3 } else { 4 });
        put16(p, 14, 0xffff);
        put16(p, 16, 0x1234);
        put16(p, 18, 0xfffe);
        put16(p, 20, if i == 0 { (-12345_i16) as u16 } else { 32767 });
        put16(p, 22, if i == 0 { 23456 } else { u16::MAX });
        put16(p, 24, if i == 0 { 0x8000 } else { 0 });
        p[26] = 0x39;
        directory[2 * i] = FACES + 28 * i as u32;
        directory[2 * i + 1] = i as u32;
        let g = (0x14c + i * 0xd4) / 4;
        object[g + 0xc / 4] = POSITION + i as u32 * 16;
        object[g + 0x10 / 4] = 16;
        object[g + 0x14 / 4] = NORMALS + i as u32 * 4;
        object[g + 0x18 / 4] = 4;
        object[g + 0x2c / 4] = UV0 + i as u32 * 8;
        object[g + 0x30 / 4] = 8;
        object[g + 0x34 / 4] = UV1 + i as u32 * 8;
        object[g + 0x38 / 4] = 8;
        object[g + 0x64 / 4] = AUX + i as u32 * 8;
        object[g + 0x68 / 4] = 8;
    }
    let group = u32::from(bit(scenario, 13));
    if bit(scenario, 9) {
        directory[2 * group as usize] = if bit(scenario, 7) { 0xfff } else { 0x800 };
    }
    object[0x34 / 4] = if bit(scenario, 10) {
        EXTERNAL
    } else {
        OBJECT + 0x7b0c
    };
    object[0x13c / 4] = DIRECTORY;
    object[0x140 / 4] = 2;
    heap.blocks.insert(OBJECT, object);
    heap.blocks.insert(DIRECTORY, directory.into());
    heap.blocks
        .insert(FACES, faces.iter().flat_map(|p| words(p)).collect());
    heap.blocks.insert(POSITION, position);
    heap.blocks.insert(NORMALS, normals);
    heap.blocks.insert(AUX, aux);
    heap.blocks.insert(UV0, uv0);
    heap.blocks.insert(UV1, uv1);
    heap.blocks.insert(EXTERNAL, external.into());
    let mut flags = if bit(scenario, 7) {
        0x8000_10b0 & !0x214f
    } else {
        0
    };
    for (i, mask) in [1, 2, 4, 8, 0x40, 0x100, 0x2000].into_iter().enumerate() {
        if bit(scenario, i as u32) {
            flags |= mask;
        }
    }
    let ordinal = if bit(scenario, 8) {
        if bit(scenario, 9) {
            u32::MAX
        } else {
            2
        }
    } else {
        group
    };
    let scales = FaceScales {
        uv: if bit(scenario, 12) {
            0x3a80_0001
        } else {
            0x3a80_0000
        },
        normal_i8: 0x3c01_0204,
        normal_i16: if bit(scenario, 12) {
            0x7fc1_2345
        } else {
            0x3800_0100
        },
    };
    (heap, ordinal, flags, scales)
}

fn face_reply(scenario: u32) -> Vec<u8> {
    let (mut heap, ordinal, flags, scales) = face_fixture(scenario);
    let before = heap.clone();
    let mut stack = X87Stack {
        status: 0x0120,
        ..X87Stack::EMPTY
    };
    let eax = face_10910(&mut heap, &mut stack, OBJECT, ordinal, flags, scales);
    let object = &heap.blocks[&OBJECT];
    let old = &before.blocks[&OBJECT];
    for i in 0..object.len() {
        let offset = 4 * i;
        if (0x88..0x7a00).contains(&offset) {
            assert_eq!(object[i], old[i]);
        }
    }
    for (&address, block) in &heap.blocks {
        if address != OBJECT {
            assert_eq!(block, &before.blocks[&address]);
        }
    }
    let mut reply = Vec::with_capacity(FACE_REPLY_SIZE);
    for word in [eax, u32::from(stack.status), u32::from(stack.tags)] {
        reply.extend(word.to_le_bytes());
    }
    reply.extend_from_slice(stack.st.as_flattened());
    for &word in &object[..0x88 / 4] {
        reply.extend(word.to_le_bytes());
    }
    for &word in &object[0x7a00 / 4..] {
        reply.extend(word.to_le_bytes());
    }
    assert_eq!(reply.len(), FACE_REPLY_SIZE);
    reply
}

#[test]
fn face_selectors_leave_other_fields_and_sources_untouched() {
    for selector in 0..128 {
        for variant in [0, 0x80, 0x300, 0x400, 0x1800, 0x2000] {
            face_reply(selector | variant);
        }
    }
}

// GOG Terrain.dll AF87D1B2E728A0BE73C52BE3B44CC196AB46DA7799F25A15D40F8C9B0B425EAD.
#[test]
#[ignore = "requires the x86 Terrain.dll landscape fixture and GOG installation"]
fn native_face_exhaustive() {
    use crate::oracle;
    use std::{path::PathBuf, process::Command};
    let exe = std::env::var_os("FPARKAN_TERRAIN_LANDSCAPE_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/terrain_landscape_ray.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Terrain.dll")).arg("--face-stdio");
    let inputs: Vec<_> = (0..1u32 << 14)
        .map(|i| {
            let mut packet = Vec::with_capacity(4 + FACE_REPLY_SIZE);
            packet.extend(i.to_le_bytes());
            packet.resize(4 + FACE_REPLY_SIZE, 0);
            packet
        })
        .collect();
    let original = oracle::standalone_results(command, 4, FACE_REPLY_SIZE, &inputs);
    for (scenario, (_, packet)) in original.iter().enumerate() {
        let actual = face_reply(scenario as u32);
        let expected = &packet[4..];
        if let Some(i) = actual.iter().zip(expected).position(|(a, b)| a != b) {
            panic!(
                "Terrain face scenario {scenario:#06x}, reply byte {i}: Rust {:02x}, native {:02x}",
                actual[i], expected[i]
            );
        }
    }
}
