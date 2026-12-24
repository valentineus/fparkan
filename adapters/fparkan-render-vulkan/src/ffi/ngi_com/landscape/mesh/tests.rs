use std::sync::Arc;
use std::{
    panic::{catch_unwind, AssertUnwindSafe},
    path::Path,
};

use super::*;
use crate::ffi::dx7_tests::started_textures;
use crate::ffi::NgiFiles;
use fparkan_x87::X87Stack;

const PATH: &[u8] = b"DATA\\MAPS\\test\\land.msh";

struct MeshFile(Option<Arc<[u8]>>);

impl NgiFiles for MeshFile {
    fn read(&self, name: &[u8]) -> Option<Arc<[u8]>> {
        if name.eq_ignore_ascii_case(PATH) {
            self.0.clone()
        } else {
            None
        }
    }

    fn attributes(&self, name: &[u8]) -> Option<u32> {
        (name.eq_ignore_ascii_case(PATH) && self.0.is_some()).then_some(0x20)
    }
}

fn write_word(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn synthetic_mesh(height: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    for word in [0x7365524eu32, 0x100, 9, 0] {
        bytes.extend(word.to_le_bytes());
    }
    let mut directory = Vec::new();
    for (i, (kind, count, width, size)) in [
        (1u32, 6u32, 3u32, 228usize),
        (2, 1, 0, 208),
        (3, 2, 0, 24),
        (4, 2, 0, 8),
        (5, 2, 0, 8),
        (18, 1, 0, 4),
        (14, 1, 0, 4),
        (21, 2, 0, 56),
        (11, 1, 0, 4),
    ]
    .into_iter()
    .enumerate()
    {
        let offset = bytes.len() as u32;
        for word in [kind, count, width, size as u32, 0] {
            directory.extend(word.to_le_bytes());
        }
        let mut name = [0; 36];
        name[0] = b'a' + i as u8;
        directory.extend(name);
        directory.extend(offset.to_le_bytes());
        directory.extend((i as u32).to_le_bytes());
        let mut payload = vec![0; size];
        match kind {
            2 => {
                write_word(&mut payload, 0, 0x40400000);
                write_word(&mut payload, 4, 0xc0800000);
                for (i, word) in [
                    0x3f800000, 0x40000000, 0x40400000, 0x40a00000, 0x41200000, 0x41000000,
                ]
                .into_iter()
                .enumerate()
                {
                    write_word(&mut payload, 0x94 + i * 4, word);
                }
            }
            3 => write_word(&mut payload, 20, height),
            21 => {
                write_word(&mut payload, 28, 0x20000);
                payload[36..38].copy_from_slice(&1u16.to_le_bytes());
            }
            _ => {}
        }
        bytes.extend(payload);
    }
    bytes.extend(directory);
    let size = bytes.len() as u32;
    write_word(&mut bytes, 12, size);
    bytes
}

fn install(dx7: &mut Dx7, bytes: Option<Arc<[u8]>>) {
    dx7.set_files(Arc::new(MeshFile(bytes)));
    dx7.set_clock(Arc::new(|| 0));
}

pub(in crate::ffi::ngi_com::landscape) fn install_mesh_ee54(
    dx7: &mut Dx7,
    height: u32,
) -> Arc<[u8]> {
    let bytes: Arc<[u8]> = synthetic_mesh(height).into();
    install(dx7, Some(Arc::clone(&bytes)));
    bytes
}

const OWNER: u32 = 0x3a870000;
const GRID: u32 = 0x3a879000;
const LIBRARY: u32 = 0x3a87a000;
const NATIVE_VIEW: u32 = 0x3b000000;
const FILL: u32 = 0xbaadf00d;
const NAMES: [u32; 4] = [0x1af7d8, 0x1af8d8, 0x1af9d8, 0x1afad8];

fn read_word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn directory_entry(bytes: &[u8], kind: u32) -> usize {
    let count = read_word(bytes, 8) as usize;
    let directory = read_word(bytes, 12) as usize - count * 0x40;
    (0..count)
        .map(|i| directory + i * 0x40)
        .find(|&offset| read_word(bytes, offset) == kind)
        .unwrap_or_else(|| panic!("missing fixture type {kind:#x}"))
}

fn modify_mesh(bytes: &mut [u8], mode: u32) -> (usize, usize, u32) {
    let grid_entry = directory_entry(bytes, 1);
    let bounds_entry = directory_entry(bytes, 2);
    let face_entry = directory_entry(bytes, 21);
    let normals_entry = directory_entry(bytes, 14);
    let bounds = read_word(bytes, bounds_entry + 0x38) as usize;
    let face_data = read_word(bytes, face_entry + 0x38) as usize;
    let face_count = read_word(bytes, face_entry + 4);
    let original_x0 = read_word(bytes, bounds + 0x94);
    let original_y0 = read_word(bytes, bounds + 0x98);
    let mut edited_coordinates: &[u32] = &[];
    match mode {
        0 | 1 => {}
        2 => write_word(bytes, grid_entry + 8, 0),
        3 => {
            write_word(bytes, grid_entry + 4, 0x80000000);
            write_word(bytes, grid_entry + 8, u32::MAX);
        }
        4 => {
            write_word(bytes, grid_entry + 4, !12);
            write_word(bytes, grid_entry + 8, 3);
        }
        5 => {
            write_word(bytes, grid_entry + 4, 0x1d);
            write_word(bytes, grid_entry + 8, 7);
        }
        6 => write_word(bytes, face_entry + 4, 0),
        7 => write_word(bytes, normals_entry, 0xfefefefe),
        8 => {
            write_word(bytes, bounds + 0xa0, original_x0);
            write_word(bytes, bounds + 0xa4, original_y0);
        }
        9 => edited_coordinates = &[0x3f801234, 0x48912345, 0xc1510134, 0xbef13fbd],
        10 => {
            write_word(bytes, bounds + 0x94, 0x7f812345);
            write_word(bytes, bounds + 0xa4, 0xffc00057);
        }
        11 => edited_coordinates = &[0x80000000, 0, 0x80000001, 0x007fffff],
        12 => edited_coordinates = &[0xff7fffff, 0x7f800000, 0x7f7fffff, 0x7f800000],
        13 => edited_coordinates = &[0x80000000, 0, 0x3eaaaaab, 0x80000000],
        14 => {
            let flags = read_word(bytes, face_data);
            write_word(bytes, face_data, flags | 0x20000);
        }
        15 => {
            for i in 0..face_count as usize {
                let offset = face_data + i * 0x1c;
                let flags = read_word(bytes, offset);
                write_word(bytes, offset, flags & !0x20000);
            }
        }
        _ => panic!("unknown input modification {mode:#x}"),
    }
    for (&value, offset) in edited_coordinates.iter().zip([0x94, 0x98, 0xa0, 0xa4]) {
        write_word(bytes, bounds + offset, value);
    }
    let first_water = (0..read_word(bytes, face_entry + 4))
        .find(|&i| read_word(bytes, face_data + i as usize * 0x1c) & 0x20000 != 0)
        .unwrap_or(u32::MAX);
    (grid_entry, bounds, first_water)
}

fn mesh_fixture(bytes: Option<Arc<[u8]>>, fail_grid: bool) -> (Dx7, Ngi) {
    let (mut dx7, mut ngi) = started_textures();
    install(&mut dx7, bytes);
    assert!(ngi
        .heap
        .blocks
        .insert(OWNER, vec![FILL; 0x7d40 / 4])
        .is_none());
    for (address, name) in NAMES.into_iter().zip([
        &b"DATA\\MAPS\\test\\land.msh\0"[..],
        b"DATA\\MAPS\\test\\land1.wea\0",
        b"DATA\\MAPS\\test\\land2.wea\0",
        b"DATA\\MAPS\\test\\land.map\0",
    ]) {
        let words = name
            .chunks(4)
            .map(|chunk| {
                let mut word = [0; 4];
                word[..chunk.len()].copy_from_slice(chunk);
                u32::from_le_bytes(word)
            })
            .collect();
        assert!(ngi.heap.blocks.insert(address, words).is_none());
    }
    ngi.terrain_view.stack = X87Stack::EMPTY;
    dx7.queue_news([LIBRARY, if fail_grid { 0 } else { GRID }]);
    (dx7, ngi)
}

fn replay_mesh(input: &str, root: Option<&Path>) -> (usize, Option<usize>) {
    let files = ["AutoMAP", "Tut_1", "Tut_2", "11", "23", "31", "41"];
    let mut count = 0;
    let mut reported = None;
    for (row, line) in input.lines().filter(|line| !line.is_empty()).enumerate() {
        let mut fields = line.split_whitespace();
        let kind = fields.next().unwrap();
        assert!(reported.is_none());
        if kind == "OK" {
            reported = Some(fields.next().unwrap().parse().unwrap());
            assert!(fields.next().is_none());
            continue;
        }
        assert_eq!(kind, "M");
        let mut words = fields.map(|word| u32::from_str_radix(word, 16).unwrap());
        let [file_index, mode, size, total, width, v0, v1, x0, y0, z0, x1, y1, z1, first_water, ip, address, write, exception, status, eax] =
            std::array::from_fn(|_| words.next().unwrap());
        let grid: [u32; 10] = std::array::from_fn(|_| words.next().unwrap());
        let owner: [u32; 22] = std::array::from_fn(|_| words.next().unwrap());
        assert!(words.next().is_none());
        let mut bytes = if file_index == 7 {
            synthetic_mesh(0x7f812345)
        } else {
            let path = root
                .expect("set the GOG root for original mesh files")
                .join("DATA")
                .join("MAPS")
                .join(files[file_index as usize])
                .join("Land.msh");
            std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
        };
        assert_eq!(bytes.len(), size as usize, "mesh row {row} file size");
        let (grid_entry, bounds, observed_water) = modify_mesh(&mut bytes, mode);
        assert_eq!(
            [
                read_word(&bytes, grid_entry + 4),
                read_word(&bytes, grid_entry + 8)
            ],
            [total, width],
            "mesh row {row} grid input"
        );
        assert_eq!(
            observed_water, first_water,
            "mesh row {row} first water face"
        );
        assert_eq!(
            [read_word(&bytes, bounds), read_word(&bytes, bounds + 4)],
            [v0, v1],
            "mesh row {row} initial view words"
        );
        for (i, expected) in [x0, y0, z0, x1, y1, z1].into_iter().enumerate() {
            assert_eq!(
                read_word(&bytes, bounds + 0x94 + i * 4),
                expected,
                "mesh row {row} bound {i}"
            );
        }
        let bounds_snapshot: [u32; 24] = std::array::from_fn(|i| read_word(&bytes, bounds + i * 4));
        let (mut dx7, mut ngi) = mesh_fixture(Some(bytes.into()), mode == 1);
        let log_start = dx7.release_log.len();

        let result = if ip == 0 {
            assert_eq!([address, write, exception], [0; 3], "mesh row {row}");
            Some(ngi.load_mesh_ee54(&mut dx7, OWNER, NAMES))
        } else {
            let fault = catch_unwind(AssertUnwindSafe(|| {
                ngi.load_mesh_ee54(&mut dx7, OWNER, NAMES)
            }))
            .expect_err("expected mesh fault");
            let message = fault
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| fault.downcast_ref::<&str>().copied())
                .expect("mesh fault message");
            let reason = match (ip, address, write, exception) {
                (0xf0d1, 4, 1, 0xc0000005) => "access to unmapped write address 0x4",
                (0xf14f, 0, 0, 0xc0000094) => "integer division by zero",
                (0xf14f, 0, 0, 0xc0000095) => "integer division overflow",
                _ => panic!("unexpected native exception on mesh row {row}"),
            };
            assert_eq!(
                message,
                format!("Terrain.dll RVA {ip:#x}: {reason}"),
                "mesh row {row}"
            );
            assert_eq!(eax, 0xfceccccc, "mesh row {row} unwound EAX");
            None
        };

        assert_eq!(ngi.res_files.head, LIBRARY, "mesh row {row} library head");
        let view = ngi.heap.word(LIBRARY + 8, 0);
        assert!(ngi.heap.mapped(view), "mesh row {row} library view");
        let relocate = |value: u32| {
            let offset = value.wrapping_sub(NATIVE_VIEW);
            if offset < size {
                view.wrapping_add(offset)
            } else {
                value
            }
        };
        if let Some(result) = result {
            assert_eq!(result, relocate(eax), "mesh row {row} EAX");
            assert_eq!(
                &dx7.release_log[log_start..],
                &NAMES.map(|address| [2, address, 0, 0]),
                "mesh row {row} frees"
            );
            assert!(
                NAMES.into_iter().all(|address| !ngi.heap.mapped(address)),
                "mesh row {row} name allocations"
            );
        } else {
            assert_eq!(
                dx7.release_log.len(),
                log_start,
                "mesh row {row} frees before fault"
            );
            assert!(
                NAMES.into_iter().all(|address| ngi.heap.mapped(address)),
                "mesh row {row} names at fault"
            );
        }
        assert_eq!(
            u32::from(ngi.terrain_view.stack.status),
            status,
            "mesh row {row} x87 status"
        );
        assert_eq!(
            ngi.terrain_view.stack.tags, 0xffff,
            "mesh row {row} x87 tags"
        );
        if mode == 1 {
            assert!(!ngi.heap.mapped(GRID));
            assert_eq!(
                grid, [FILL; 10],
                "native grid was untouched on allocation failure"
            );
        } else {
            assert_eq!(ngi.heap.blocks[&GRID], grid, "mesh row {row} grid");
        }
        for (off, value) in [
            0x148, 0x14c, 0x150, 0x284, 0x288, 0x28c, 0x294, 0x298, 0x29c, 0x2a0, 0x2a4, 0x2ac,
            0x2b4, 0x2b8, 0x2bc, 0x2c0, 0x2ec, 0x2f0, 0x2f4, 0x7b60, 0x7c28, 0x7cdc,
        ]
        .into_iter()
        .zip(owner)
        {
            let expected = if matches!(
                off,
                0x148 | 0x14c | 0x150 | 0x294 | 0x29c | 0x2b4 | 0x2bc | 0x2ec | 0x2f4
            ) {
                relocate(value)
            } else {
                value
            };
            assert_eq!(
                ngi.heap.word(OWNER + off, 0),
                expected,
                "mesh row {row} owner offset {off:#x}"
            );
        }
        let actual = &ngi.heap.blocks[&OWNER][0x7b80 / 4..0x7be0 / 4];
        assert_eq!(actual, bounds_snapshot, "mesh row {row} copied bounds");
        count += 1;
    }
    (count, reported)
}

fn replay_points(input: &str) -> (usize, Option<usize>) {
    let mut count = 0;
    let mut reported = None;
    for (row, line) in input.lines().filter(|line| !line.is_empty()).enumerate() {
        let mut fields = line.split_whitespace();
        let kind = fields.next().unwrap();
        assert!(reported.is_none());
        if kind == "OK" {
            reported = Some(fields.next().unwrap().parse().unwrap());
            assert!(fields.next().is_none());
            continue;
        }
        assert_eq!(kind, "V");
        let mut words = fields.map(|word| u32::from_str_radix(word, 16).unwrap());
        let [address, x, y, z, eax, x_after, y_after, z_after] =
            std::array::from_fn(|_| words.next().unwrap());
        assert!(words.next().is_none());
        let mut arena = [0xd3; 20];
        let offset = (address - GRID) as usize + 4;
        let dst: &mut [u8; 12] = (&mut arena[offset..offset + 12]).try_into().unwrap();
        let pointer = dst.as_ptr();
        let result = point_d780(dst, x, y, z);
        assert_eq!(result.as_ptr(), pointer, "point row {row} destination");
        assert_eq!(eax, address, "point row {row} native destination");
        let mut expected = [0xd3; 20];
        for (i, value) in [x_after, y_after, z_after].into_iter().enumerate() {
            write_word(&mut expected, offset + i * 4, value);
        }
        assert_eq!(arena, expected, "point row {row} words and guard bytes");
        count += 1;
    }
    (count, reported)
}

#[test]
fn landscape_mesh_matches_original() {
    assert_eq!(replay_mesh(MESH_VECTORS, None), (16, None));
    assert_eq!(replay_points(POINT_VECTORS), (18, None));
}

#[test]
#[ignore = "requires native mesh and point tables and a local GOG installation"]
fn landscape_mesh_matches_original_full() {
    let mesh = std::env::var_os("FPARKAN_S7M25_MESH").expect("set FPARKAN_S7M25_MESH");
    let point = std::env::var_os("FPARKAN_S7M25_POINT").expect("set FPARKAN_S7M25_POINT");
    let root = std::env::var_os("FPARKAN_S7M25_ROOT").expect("set FPARKAN_S7M25_ROOT");
    assert_eq!(
        replay_mesh(
            &std::fs::read_to_string(mesh).unwrap(),
            Some(Path::new(&root))
        ),
        (128, Some(128))
    );
    assert_eq!(
        replay_points(&std::fs::read_to_string(point).unwrap()),
        (192, Some(192))
    );
}

#[test]
fn landscape_mesh_reports_missing_file_and_mandatory_entries() {
    for (entry, rva) in [
        (None, 0xee77),
        (Some(3), 0xeeba),
        (Some(4), 0xef19),
        (Some(5), 0xef5d),
        (Some(0x12), 0xefab),
        (Some(0x15), 0xf035),
        (Some(2), 0xf086),
        (Some(1), 0xf10a),
        (Some(0xb), 0xf2b5),
    ] {
        let bytes = entry.map(|kind| {
            let mut bytes = synthetic_mesh(0x7f812345);
            let offset = directory_entry(&bytes, kind);
            write_word(&mut bytes, offset, 0xfefefefe);
            Arc::from(bytes)
        });
        let (mut dx7, mut ngi) = mesh_fixture(bytes, false);
        let before = dx7.release_log.len();
        let fault = catch_unwind(AssertUnwindSafe(|| {
            ngi.load_mesh_ee54(&mut dx7, OWNER, NAMES)
        }))
        .expect_err("expected missing mesh data");
        assert!(fault
            .downcast_ref::<String>()
            .unwrap()
            .contains(&format!("Terrain.dll RVA {rva:#x}: 0x4fe60")));
        assert_eq!(dx7.release_log.len(), before);
        assert_eq!(
            ngi.heap.word(OWNER + 0x7c28, 0),
            if entry.is_some() { LIBRARY } else { 0 }
        );
        assert_eq!(ngi.heap.word(OWNER + 0x7cdc, 0), FILL);
        assert!(NAMES.into_iter().all(|address| ngi.heap.mapped(address)));
    }
}

// GOG Terrain.dll SHA-256 AF87D1B2E728A0BE73C52BE3B44CC196AB46DA7799F25A15D40F8C9B0B425EAD.
// The 16 synthetic rows from s7m25-mesh.log for RVA 0xe8a0 @0xee54..0xf346.
const MESH_VECTORS: &str = r#"M 7 0 470 6 3 40400000 c0800000 3f800000 40000000 40400000 40a00000 41200000 41000000 1 0 0 0 0 0 3b0001d0 baadf00d 40400000 c0800000 40800000 41000000 3e800000 3e000000 3 2 6 3b000010 3b0000f4 3b00022c 1 2 2 3b0001c4 c 3b0001dc 4 0 0 3b0001e4 4 3b0001ec 4 3b0001f0 4 3b0001f4 3a879000 3a87a000 7f812345
M 7 1 470 6 3 40400000 c0800000 3f800000 40000000 40400000 40a00000 41200000 41000000 1 f0d1 4 1 c0000005 0 fceccccc baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d 3b0000f4 baadf00d 1 2 2 3b0001c4 c 3b0001dc 4 0 0 3b0001e4 4 3b0001ec 4 3b0001f0 4 3b0001f4 0 3a87a000 baadf00d
M 7 2 470 6 0 40400000 c0800000 3f800000 40000000 40400000 40a00000 41200000 41000000 1 f14f 0 0 c0000094 0 fceccccc baadf00d 40400000 c0800000 baadf00d baadf00d baadf00d baadf00d 0 baadf00d 6 3b000010 3b0000f4 baadf00d 1 2 2 3b0001c4 c 3b0001dc 4 0 0 3b0001e4 4 3b0001ec 4 3b0001f0 4 3b0001f4 3a879000 3a87a000 baadf00d
M 7 3 470 80000000 ffffffff 40400000 c0800000 3f800000 40000000 40400000 40a00000 41200000 41000000 1 f14f 0 0 c0000095 0 fceccccc baadf00d 40400000 c0800000 baadf00d baadf00d baadf00d baadf00d ffffffff baadf00d 80000000 3b000010 3b0000f4 baadf00d 1 2 2 3b0001c4 c 3b0001dc 4 0 0 3b0001e4 4 3b0001ec 4 3b0001f0 4 3b0001f4 3a879000 3a87a000 baadf00d
M 7 4 470 fffffff3 3 40400000 c0800000 3f800000 40000000 40400000 40a00000 41200000 41000000 1 0 0 0 0 0 3b0001d0 baadf00d 40400000 c0800000 40800000 41000000 3e800000 3e000000 3 fffffffc fffffff3 3b000010 3b0000f4 3b00022c 1 2 2 3b0001c4 c 3b0001dc 4 0 0 3b0001e4 4 3b0001ec 4 3b0001f0 4 3b0001f4 3a879000 3a87a000 7f812345
M 7 5 470 1d 7 40400000 c0800000 3f800000 40000000 40400000 40a00000 41200000 41000000 1 0 0 0 0 0 3b0001d0 baadf00d 40400000 c0800000 40800000 41000000 3e800000 3e000000 7 4 1d 3b000010 3b0000f4 3b00022c 1 2 2 3b0001c4 c 3b0001dc 4 0 0 3b0001e4 4 3b0001ec 4 3b0001f0 4 3b0001f4 3a879000 3a87a000 7f812345
M 7 6 470 6 3 40400000 c0800000 3f800000 40000000 40400000 40a00000 41200000 41000000 ffffffff 0 0 0 0 0 0 baadf00d 40400000 c0800000 40800000 41000000 3e800000 3e000000 3 2 6 3b000010 3b0000f4 3b00022c 1 2 0 3b0001c4 c 3b0001dc 4 0 0 3b0001e4 4 3b0001ec 4 3b0001f0 4 3b0001f4 3a879000 3a87a000 bf800000
M 7 7 470 6 3 40400000 c0800000 3f800000 40000000 40400000 40a00000 41200000 41000000 1 0 0 0 0 0 3b0001d0 baadf00d 40400000 c0800000 40800000 41000000 3e800000 3e000000 3 2 6 3b000010 3b0000f4 3b00022c 1 2 2 3b0001c4 c 3b0001dc 4 0 0 3b0001e4 4 3b0001ec 4 0 baadf00d 3b0001f4 3a879000 3a87a000 7f812345
M 7 8 470 6 3 40400000 c0800000 3f800000 40000000 40400000 3f800000 40000000 41000000 1 0 0 0 0 4 3b0001d0 baadf00d 40400000 c0800000 0 0 7f800000 7f800000 3 2 6 3b000010 3b0000f4 3b00022c 1 2 2 3b0001c4 c 3b0001dc 4 0 0 3b0001e4 4 3b0001ec 4 3b0001f0 4 3b0001f4 3a879000 3a87a000 7f812345
M 7 9 470 6 3 40400000 c0800000 3f801234 48912345 40400000 c1510134 bef13fbd 41000000 1 0 0 0 0 20 3b0001d0 baadf00d 40400000 c0800000 c161037a c8912354 bd91a074 b661c576 3 2 6 3b000010 3b0000f4 3b00022c 1 2 2 3b0001c4 c 3b0001dc 4 0 0 3b0001e4 4 3b0001ec 4 3b0001f0 4 3b0001f4 3a879000 3a87a000 7f812345
M 7 a 470 6 3 40400000 c0800000 7f812345 40000000 40400000 40a00000 ffc00057 41000000 1 0 0 0 0 1 3b0001d0 baadf00d 40400000 c0800000 7fc12345 ffc00057 7fc12345 ffc00057 3 2 6 3b000010 3b0000f4 3b00022c 1 2 2 3b0001c4 c 3b0001dc 4 0 0 3b0001e4 4 3b0001ec 4 3b0001f0 4 3b0001f4 3a879000 3a87a000 7f812345
M 7 b 470 6 3 40400000 c0800000 80000000 0 40400000 80000001 7fffff 41000000 1 0 0 0 0 2a 3b0001d0 baadf00d 40400000 c0800000 80000001 7fffff ff800000 7e800001 3 2 6 3b000010 3b0000f4 3b00022c 1 2 2 3b0001c4 c 3b0001dc 4 0 0 3b0001e4 4 3b0001ec 4 3b0001f0 4 3b0001f4 3a879000 3a87a000 7f812345
M 7 c 470 6 3 40400000 c0800000 ff7fffff 7f800000 40400000 7f7fffff 7f800000 41000000 1 0 0 0 0 29 3b0001d0 baadf00d 40400000 c0800000 7f800000 ffc00000 0 ffc00000 3 2 6 3b000010 3b0000f4 3b00022c 1 2 2 3b0001c4 c 3b0001dc 4 0 0 3b0001e4 4 3b0001ec 4 3b0001f0 4 3b0001f4 3a879000 3a87a000 7f812345
M 7 d 470 6 3 40400000 c0800000 80000000 0 40400000 3eaaaaab 80000000 41000000 1 0 0 0 0 24 3b0001d0 baadf00d 40400000 c0800000 3eaaaaab 80000000 40400000 ff800000 3 2 6 3b000010 3b0000f4 3b00022c 1 2 2 3b0001c4 c 3b0001dc 4 0 0 3b0001e4 4 3b0001ec 4 3b0001f0 4 3b0001f4 3a879000 3a87a000 7f812345
M 7 e 470 6 3 40400000 c0800000 3f800000 40000000 40400000 40a00000 41200000 41000000 0 0 0 0 0 0 3b0001c4 baadf00d 40400000 c0800000 40800000 41000000 3e800000 3e000000 3 2 6 3b000010 3b0000f4 3b00022c 1 2 2 3b0001c4 c 3b0001dc 4 0 0 3b0001e4 4 3b0001ec 4 3b0001f0 4 3b0001f4 3a879000 3a87a000 0
M 7 f 470 6 3 40400000 c0800000 3f800000 40000000 40400000 40a00000 41200000 41000000 ffffffff 0 0 0 0 0 2 baadf00d 40400000 c0800000 40800000 41000000 3e800000 3e000000 3 2 6 3b000010 3b0000f4 3b00022c 1 2 2 3b0001c4 c 3b0001dc 4 0 0 3b0001e4 4 3b0001ec 4 3b0001f0 4 3b0001f4 3a879000 3a87a000 bf800000
"#;

// Rows from s7m25-point.log for Terrain.dll RVA 0xd780.
const POINT_VECTORS: &str = r#"V 3a879000 0 0 42bd0506 3a879000 0 0 42bd0506
V 3a879000 0 0 ffffffff 3a879000 0 0 ffffffff
V 3a879000 ffffffff 0 ffffffff 3a879000 ffffffff 0 ffffffff
V 3a879000 ffffffff 3f800001 42bd0506 3a879000 ffffffff 3f800001 42bd0506
V 3a879000 7f812345 4314d653 ffffffff 3a879000 7f812345 4314d653 ffffffff
V 3a879000 3f800000 4314d653 ffffffff 3a879000 3f800000 4314d653 ffffffff
V 3a879001 0 0 42bd0506 3a879001 0 0 42bd0506
V 3a879001 80000000 4314d653 ffffffff 3a879001 80000000 4314d653 ffffffff
V 3a879001 4314d653 0 42bd0506 3a879001 4314d653 0 42bd0506
V 3a879001 3f800000 4314d653 ffffffff 3a879001 3f800000 4314d653 ffffffff
V 3a879002 0 0 42bd0506 3a879002 0 0 42bd0506
V 3a879002 80000000 4314d653 ffffffff 3a879002 80000000 4314d653 ffffffff
V 3a879002 4314d653 0 42bd0506 3a879002 4314d653 0 42bd0506
V 3a879002 3f800000 4314d653 ffffffff 3a879002 3f800000 4314d653 ffffffff
V 3a879003 0 0 42bd0506 3a879003 0 0 42bd0506
V 3a879003 ffffffff 0 42bd0506 3a879003 ffffffff 0 42bd0506
V 3a879003 4314d653 0 ffffffff 3a879003 4314d653 0 ffffffff
V 3a879003 3f800000 4314d653 ffffffff 3a879003 3f800000 4314d653 ffffffff
"#;
