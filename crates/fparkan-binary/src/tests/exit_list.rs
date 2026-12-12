use std::cell::Cell;

use crate::{misload::exit as misload, wizard::exit as wizard};

const IMAGE_BASE: u32 = 0x1000_0000;
const PACKET_BYTES: usize = 128;
const HEAP_BEGIN: u32 = 64;
const HEAP_MOVED: u32 = 96;

const INPUTS: [(u32, u32, u32); 6] = [
    (64, 0, 0x1234_5678),
    (76, 96, 0x1234_5678),
    (80, 64, 0x1234_5678),
    (80, 96, 0x1234_5678),
    (80, 0, 0x1234_5678),
    (72, 0, 0),
];

type Snapshot = (u32, &'static [(usize, u32)]);
type Snapshots = [Snapshot; INPUTS.len()];

// EAX и изменившиеся слова каждого снимка, снятого с DLL GOG при базе 0x10000000.
// SHA-256 MisLoad.dll: c607762bb67db14ca530927c8e1347339b62b0a163ac90c708ee83142292e2bf
// SHA-256 Wizard.dll: 9916de6fb6c06dbc0b2b97f81c658e64618a89a613b8cf0819be5792ea8b0e13
#[rustfmt::skip]
const MISLOAD_STARTUP_110C0: Snapshots = [
    (0, &[(1, 0x1000_e28c), (4, 0x44), (8, 1), (16, 0x1000_4a30)]),
    (0, &[(1, 0x1000_e28c), (2, 0), (4, 0x50), (8, 1), (19, 0x1000_4a30)]),
    (0, &[(1, 0x1000_e28c), (2, 0), (4, 0x54), (8, 0x70), (9, 0x20), (20, 0x1000_4a30)]),
    (0, &[(1, 0x1000_e28c), (2, 0), (4, 0x74), (5, 0x60), (8, 0x70), (9, 0x20), (24, 0xa500_0010), (25, 0xa500_0011), (26, 0xa500_0012), (27, 0xa500_0013), (28, 0x1000_4a30)]),
    (0xffff_ffff, &[(1, 0x1000_e28c), (2, 0), (8, 0x70), (9, 0x20)]),
    (0, &[(1, 0x1000_e28c), (2, 0), (4, 0x4c), (8, 1), (18, 0x1000_4a30)]),
];

#[rustfmt::skip]
const OBJECT_ONE: Snapshots = [
    (1, &[]),
    (1, &[]),
    (1, &[]),
    (1, &[]),
    (1, &[]),
    (1, &[]),
];

#[rustfmt::skip]
const MISLOAD_CLEANUP: Snapshots = [
    (0, &[(1, 0x1000_e28c)]),
    (0, &[(1, 0x1000_e28c)]),
    (0, &[(1, 0x1000_e28c)]),
    (0, &[(1, 0x1000_e28c)]),
    (0, &[(1, 0x1000_e28c)]),
    (0, &[(1, 0x1000_e28c)]),
];

#[rustfmt::skip]
const MISLOAD_STARTUP_11258: Snapshots = [
    (0, &[(1, 0x1000_e28c), (4, 0x44), (8, 1), (16, 0x1000_5d40)]),
    (0, &[(1, 0x1000_e28c), (2, 0), (4, 0x50), (8, 1), (19, 0x1000_5d40)]),
    (0, &[(1, 0x1000_e28c), (2, 0), (4, 0x54), (8, 0x70), (9, 0x20), (20, 0x1000_5d40)]),
    (0, &[(1, 0x1000_e28c), (2, 0), (4, 0x74), (5, 0x60), (8, 0x70), (9, 0x20), (24, 0xa500_0010), (25, 0xa500_0011), (26, 0xa500_0012), (27, 0xa500_0013), (28, 0x1000_5d40)]),
    (0xffff_ffff, &[(1, 0x1000_e28c), (2, 0), (8, 0x70), (9, 0x20)]),
    (0, &[(1, 0x1000_e28c), (2, 0), (4, 0x4c), (8, 1), (18, 0x1000_5d40)]),
];

#[rustfmt::skip]
const MISLOAD_INIT: Snapshots = [
    (0, &[(1, 0x1000_e28c)]),
    (0, &[(1, 0x1000_e28c), (2, 0)]),
    (0, &[(1, 0x1000_e28c), (2, 0)]),
    (0, &[(1, 0x1000_e28c), (2, 0)]),
    (0, &[(1, 0x1000_e28c), (2, 0)]),
    (0, &[(1, 0x1000_e28c), (2, 0)]),
];

#[rustfmt::skip]
const MISLOAD_REGISTER_11258: Snapshots = [
    (0, &[(4, 0x44), (8, 1), (16, 0x1000_5d40)]),
    (0, &[(4, 0x50), (8, 1), (19, 0x1000_5d40)]),
    (0, &[(4, 0x54), (8, 0x70), (9, 0x20), (20, 0x1000_5d40)]),
    (0, &[(4, 0x74), (5, 0x60), (8, 0x70), (9, 0x20), (24, 0xa500_0010), (25, 0xa500_0011), (26, 0xa500_0012), (27, 0xa500_0013), (28, 0x1000_5d40)]),
    (0xffff_ffff, &[(8, 0x70), (9, 0x20)]),
    (0, &[(4, 0x4c), (8, 1), (18, 0x1000_5d40)]),
];

#[rustfmt::skip]
const MISLOAD_STARTUP_114C8: Snapshots = [
    (0, &[(1, 0x1000_e28c), (4, 0x44), (8, 1), (16, 0x1000_6670)]),
    (0, &[(1, 0x1000_e28c), (2, 0), (4, 0x50), (8, 1), (19, 0x1000_6670)]),
    (0, &[(1, 0x1000_e28c), (2, 0), (4, 0x54), (8, 0x70), (9, 0x20), (20, 0x1000_6670)]),
    (0, &[(1, 0x1000_e28c), (2, 0), (4, 0x74), (5, 0x60), (8, 0x70), (9, 0x20), (24, 0xa500_0010), (25, 0xa500_0011), (26, 0xa500_0012), (27, 0xa500_0013), (28, 0x1000_6670)]),
    (0xffff_ffff, &[(1, 0x1000_e28c), (2, 0), (8, 0x70), (9, 0x20)]),
    (0, &[(1, 0x1000_e28c), (2, 0), (4, 0x4c), (8, 1), (18, 0x1000_6670)]),
];

#[rustfmt::skip]
const MISLOAD_REGISTER_114C8: Snapshots = [
    (0, &[(4, 0x44), (8, 1), (16, 0x1000_6670)]),
    (0, &[(4, 0x50), (8, 1), (19, 0x1000_6670)]),
    (0, &[(4, 0x54), (8, 0x70), (9, 0x20), (20, 0x1000_6670)]),
    (0, &[(4, 0x74), (5, 0x60), (8, 0x70), (9, 0x20), (24, 0xa500_0010), (25, 0xa500_0011), (26, 0xa500_0012), (27, 0xa500_0013), (28, 0x1000_6670)]),
    (0xffff_ffff, &[(8, 0x70), (9, 0x20)]),
    (0, &[(4, 0x4c), (8, 1), (18, 0x1000_6670)]),
];

#[rustfmt::skip]
const ON_EXIT: Snapshots = [
    (0x1234_5678, &[(4, 0x44), (8, 1), (16, 0x1234_5678)]),
    (0x1234_5678, &[(4, 0x50), (8, 1), (19, 0x1234_5678)]),
    (0x1234_5678, &[(4, 0x54), (8, 0x70), (9, 0x20), (20, 0x1234_5678)]),
    (0x1234_5678, &[(4, 0x74), (5, 0x60), (8, 0x70), (9, 0x20), (24, 0xa500_0010), (25, 0xa500_0011), (26, 0xa500_0012), (27, 0xa500_0013), (28, 0x1234_5678)]),
    (0, &[(8, 0x70), (9, 0x20)]),
    (0, &[(4, 0x4c), (8, 1), (18, 0)]),
];

#[rustfmt::skip]
const AT_EXIT: Snapshots = [
    (0, &[(4, 0x44), (8, 1), (16, 0x1234_5678)]),
    (0, &[(4, 0x50), (8, 1), (19, 0x1234_5678)]),
    (0, &[(4, 0x54), (8, 0x70), (9, 0x20), (20, 0x1234_5678)]),
    (0, &[(4, 0x74), (5, 0x60), (8, 0x70), (9, 0x20), (24, 0xa500_0010), (25, 0xa500_0011), (26, 0xa500_0012), (27, 0xa500_0013), (28, 0x1234_5678)]),
    (0xffff_ffff, &[(8, 0x70), (9, 0x20)]),
    (0xffff_ffff, &[(4, 0x4c), (8, 1), (18, 0)]),
];

#[rustfmt::skip]
const WIZARD_STARTUP_10380: Snapshots = [
    (0, &[(1, 0x1000_c15c), (4, 0x44), (8, 1), (16, 0x1000_1410)]),
    (0, &[(1, 0x1000_c15c), (2, 0), (4, 0x50), (8, 1), (19, 0x1000_1410)]),
    (0, &[(1, 0x1000_c15c), (2, 0), (4, 0x54), (8, 0x70), (9, 0x20), (20, 0x1000_1410)]),
    (0, &[(1, 0x1000_c15c), (2, 0), (4, 0x74), (5, 0x60), (8, 0x70), (9, 0x20), (24, 0xa500_0010), (25, 0xa500_0011), (26, 0xa500_0012), (27, 0xa500_0013), (28, 0x1000_1410)]),
    (0xffff_ffff, &[(1, 0x1000_c15c), (2, 0), (8, 0x70), (9, 0x20)]),
    (0, &[(1, 0x1000_c15c), (2, 0), (4, 0x4c), (8, 1), (18, 0x1000_1410)]),
];

#[rustfmt::skip]
const WIZARD_INIT: Snapshots = [
    (0, &[(1, 0x1000_c15c)]),
    (0, &[(1, 0x1000_c15c), (2, 0)]),
    (0, &[(1, 0x1000_c15c), (2, 0)]),
    (0, &[(1, 0x1000_c15c), (2, 0)]),
    (0, &[(1, 0x1000_c15c), (2, 0)]),
    (0, &[(1, 0x1000_c15c), (2, 0)]),
];

#[rustfmt::skip]
const WIZARD_REGISTER_10380: Snapshots = [
    (0, &[(4, 0x44), (8, 1), (16, 0x1000_1410)]),
    (0, &[(4, 0x50), (8, 1), (19, 0x1000_1410)]),
    (0, &[(4, 0x54), (8, 0x70), (9, 0x20), (20, 0x1000_1410)]),
    (0, &[(4, 0x74), (5, 0x60), (8, 0x70), (9, 0x20), (24, 0xa500_0010), (25, 0xa500_0011), (26, 0xa500_0012), (27, 0xa500_0013), (28, 0x1000_1410)]),
    (0xffff_ffff, &[(8, 0x70), (9, 0x20)]),
    (0, &[(4, 0x4c), (8, 1), (18, 0x1000_1410)]),
];

#[rustfmt::skip]
const WIZARD_CLEANUP: Snapshots = [
    (0, &[(1, 0x1000_c15c)]),
    (0, &[(1, 0x1000_c15c)]),
    (0, &[(1, 0x1000_c15c)]),
    (0, &[(1, 0x1000_c15c)]),
    (0, &[(1, 0x1000_c15c)]),
    (0, &[(1, 0x1000_c15c)]),
];

const ORIGINALS: &[(&str, u32, &Snapshots)] = &[
    ("MisLoad.dll", 0x4a00, &MISLOAD_STARTUP_110C0),
    ("MisLoad.dll", 0x4a20, &OBJECT_ONE),
    ("MisLoad.dll", 0x4a30, &MISLOAD_CLEANUP),
    ("MisLoad.dll", 0x5d00, &MISLOAD_STARTUP_11258),
    ("MisLoad.dll", 0x5d10, &MISLOAD_INIT),
    ("MisLoad.dll", 0x5d30, &MISLOAD_REGISTER_11258),
    ("MisLoad.dll", 0x5d40, &MISLOAD_CLEANUP),
    ("MisLoad.dll", 0x6630, &MISLOAD_STARTUP_114C8),
    ("MisLoad.dll", 0x6640, &MISLOAD_INIT),
    ("MisLoad.dll", 0x6660, &MISLOAD_REGISTER_114C8),
    ("MisLoad.dll", 0x6670, &MISLOAD_CLEANUP),
    ("MisLoad.dll", 0x78d7, &ON_EXIT),
    ("MisLoad.dll", 0x7944, &AT_EXIT),
    ("Wizard.dll", 0x13c0, &WIZARD_STARTUP_10380),
    ("Wizard.dll", 0x13d0, &WIZARD_INIT),
    ("Wizard.dll", 0x13f0, &OBJECT_ONE),
    ("Wizard.dll", 0x1400, &WIZARD_REGISTER_10380),
    ("Wizard.dll", 0x1410, &WIZARD_CLEANUP),
    ("Wizard.dll", 0x418b, &ON_EXIT),
    ("Wizard.dll", 0x41f8, &AT_EXIT),
];

fn make_input(rva: u32, index: usize) -> [u8; PACKET_BYTES] {
    let (end, grow_to, callback) = INPUTS[index];
    let mut words: [u32; PACKET_BYTES / 4] = std::array::from_fn(|word| 0xa500_0000 + word as u32);
    words[1] = match rva {
        0x4a20 => 0x1000_e28c,
        0x13f0 => 0x1000_c15c,
        _ if index == 0 => 0,
        _ => 0x1234_abcd,
    };
    words[2] = [
        0,
        u32::MAX,
        0xdead_beef,
        0xdead_beef,
        0xdead_beef,
        0xdead_beef,
    ][index];
    words[4..11].copy_from_slice(&[end, HEAP_BEGIN, callback, grow_to, 0, 0, 16]);

    let mut packet = [0; PACKET_BYTES];
    for (bytes, word) in packet.chunks_exact_mut(4).zip(words) {
        bytes.copy_from_slice(&word.to_le_bytes());
    }
    packet
}

fn read_word(packet: &[u8], word: usize) -> u32 {
    u32::from_le_bytes(packet[word * 4..word * 4 + 4].try_into().unwrap())
}

fn write_word(packet: &mut [u8], word: usize, value: u32) {
    packet[word * 4..word * 4 + 4].copy_from_slice(&value.to_le_bytes());
}

fn run(rva: u32, packet: &mut [u8]) -> u32 {
    let mut object = [read_word(packet, 1), read_word(packet, 2)];
    let mut list = [read_word(packet, 4), read_word(packet, 5)];
    let callback = read_word(packet, 6);
    let grow_to = read_word(packet, 7);
    let order = Cell::new(read_word(packet, 8));
    let requested = Cell::new(read_word(packet, 9));
    let capacity = read_word(packet, 10);
    let header: [u8; HEAP_BEGIN as usize] = packet[..HEAP_BEGIN as usize].try_into().unwrap();

    let msize = |begin| {
        assert_eq!(begin, HEAP_BEGIN, "RVA {rva:#06x}, msize");
        order.set(order.get() * 10 + 1);
        capacity
    };
    let realloc = |memory: &mut [u8], begin, bytes| {
        assert_eq!(begin, HEAP_BEGIN, "RVA {rva:#06x}, realloc");
        order.set(order.get() * 10 + 2);
        requested.set(bytes);
        if grow_to == HEAP_MOVED {
            memory.copy_within(
                begin as usize..(begin + capacity) as usize,
                grow_to as usize,
            );
        }
        grow_to
    };

    let eax = match rva {
        0x4a00 => {
            misload::startup_110c0(&mut object, IMAGE_BASE, &mut list, packet, msize, realloc)
        }
        0x4a20 => misload::object_one(&object),
        0x4a30 => {
            misload::cleanup_110c0(&mut object, IMAGE_BASE);
            0
        }
        0x5d00 => {
            misload::startup_11258(&mut object, IMAGE_BASE, &mut list, packet, msize, realloc)
        }
        0x5d10 => {
            misload::init_11258(&mut object, IMAGE_BASE);
            0
        }
        0x5d30 => misload::register_11258(IMAGE_BASE, &mut list, packet, msize, realloc),
        0x5d40 => {
            misload::cleanup_11258(&mut object, IMAGE_BASE);
            0
        }
        0x6630 => {
            misload::startup_114c8(&mut object, IMAGE_BASE, &mut list, packet, msize, realloc)
        }
        0x6640 => {
            misload::init_114c8(&mut object, IMAGE_BASE);
            0
        }
        0x6660 => misload::register_114c8(IMAGE_BASE, &mut list, packet, msize, realloc),
        0x6670 => {
            misload::cleanup_114c8(&mut object, IMAGE_BASE);
            0
        }
        0x78d7 => misload::on_exit(callback, &mut list, packet, msize, realloc),
        0x7944 => misload::at_exit(callback, &mut list, packet, msize, realloc),
        0x13c0 => wizard::startup_10380(&mut object, IMAGE_BASE, &mut list, packet, msize, realloc),
        0x13d0 => {
            wizard::init_10380(&mut object, IMAGE_BASE);
            0
        }
        0x13f0 => wizard::object_one(&object),
        0x1400 => wizard::register_10380(IMAGE_BASE, &mut list, packet, msize, realloc),
        0x1410 => {
            wizard::cleanup_10380(&mut object, IMAGE_BASE);
            0
        }
        0x418b => wizard::on_exit(callback, &mut list, packet, msize, realloc),
        0x41f8 => wizard::at_exit(callback, &mut list, packet, msize, realloc),
        _ => unreachable!("unknown RVA {rva:#06x}"),
    };

    assert_eq!(
        &packet[..header.len()],
        &header,
        "RVA {rva:#06x}, heap writes outside the list buffers"
    );
    for (word, value) in [
        (1, object[0]),
        (2, object[1]),
        (4, list[0]),
        (5, list[1]),
        (8, order.get()),
        (9, requested.get()),
    ] {
        write_word(packet, word, value);
    }
    eax
}

#[test]
fn matches_recorded_snapshots() {
    for &(module, rva, snapshots) in ORIGINALS {
        for (index, &(expected_eax, writes)) in snapshots.iter().enumerate() {
            let mut actual = make_input(rva, index);
            let mut expected = actual;
            for &(word, value) in writes {
                write_word(&mut expected, word, value);
            }
            let eax = run(rva, &mut actual);
            assert_eq!(
                eax, expected_eax,
                "{module} RVA {rva:#06x}, vector {index}, EAX"
            );
            assert_eq!(
                actual, expected,
                "{module} RVA {rva:#06x}, vector {index}, packet"
            );
        }
    }
}

#[test]
#[ignore = "requires original GOG DLLs and the Windows x86 oracle"]
fn matches_original_dlls() {
    for &(module, rva, _) in ORIGINALS {
        let inputs: Vec<_> = (0..INPUTS.len())
            .map(|index| make_input(rva, index).to_vec())
            .collect();
        crate::oracle::compare_abi(module, rva, 0x1000, "exitlist", &inputs, |packet| {
            run(rva, packet)
        });
    }
}
