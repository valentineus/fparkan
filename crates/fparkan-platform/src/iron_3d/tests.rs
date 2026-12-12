use std::cell::RefCell;
use std::ffi::CStr;

use super::{init_launch_block, load_iron3d};

const EXE: &str = "iron_3d.exe";
const CALL_NAMES: [&[u8]; 9] = [
    b"iron3d.dll\0",
    b"getIShell\0",
    b"createShell\0",
    b"deleteShell\0",
    b"getIGame\0",
    b"createGame\0",
    b"deleteGame\0",
    b"createSubsystems\0",
    b"deleteSubsystems\0",
];

fn init_vectors() -> [Vec<u8>; 4] {
    [
        vec![0; 352],
        vec![0x55; 352],
        vec![0xff; 352],
        (0..352).map(|index| index as u8).collect(),
    ]
}

fn run_init(packet: &mut [u8]) -> u32 {
    init_launch_block((&mut packet[4..348]).try_into().unwrap())
}

#[test]
fn initializes_launch_block() {
    for (index, mut packet) in init_vectors().into_iter().enumerate() {
        let mut expected = packet.clone();
        expected[4..332].fill(0);
        expected[332..348]
            .copy_from_slice(&[0xff, 0xff, 0xff, 0xff, 1, 0, 0, 0, 2, 0, 0, 0, 1, 1, 0, 0]);
        assert_eq!(run_init(&mut packet), 0, "vector {index}");
        assert_eq!(packet, expected, "vector {index}");
    }
}

#[test]
#[ignore = "requires the original GOG iron_3d.exe"]
fn original_initializes_launch_block() {
    crate::oracle::compare(EXE, 0x1000, 0x654c, &init_vectors(), run_init);
}

struct LoadVector {
    module: u32,
    exports: [u32; 8],
    eax: u32,
}

impl LoadVector {
    fn packet(&self) -> Vec<u8> {
        let mut packet = vec![0xcd; 300];
        packet[..44].copy_from_slice(&std::array::from_fn::<_, 44, _>(|i| 0x80 + i as u8));
        packet[44..48].copy_from_slice(&self.module.to_le_bytes());
        write_exports(&mut packet[48..80], self.exports);
        packet
    }
}

fn load_vectors() -> impl Iterator<Item = LoadVector> {
    let library_missing = LoadVector {
        module: 0,
        exports: [0; 8],
        eax: 0,
    };
    let lookup_masks = (0..=u8::MAX).map(|mask| LoadVector {
        module: 0x8123_4567,
        exports: std::array::from_fn(|i| {
            if mask & (1 << i) != 0 {
                0xabcd_e001 + i as u32
            } else {
                0
            }
        }),
        eax: u32::from(mask == u8::MAX),
    });
    let original_dll = LoadVector {
        module: 0x1000_0000,
        exports: [
            0x1005_ba80,
            0x1005_ba90,
            0x1005_bb00,
            0x1005_ba60,
            0x1005_bb20,
            0x1005_bb90,
            0x1005_bbc0,
            0x1005_c1c0,
        ],
        eax: 1,
    };
    std::iter::once(library_missing)
        .chain(lookup_masks)
        .chain(std::iter::once(original_dll))
}

fn read_word(bytes: &[u8]) -> u32 {
    u32::from_le_bytes(bytes.try_into().unwrap())
}

fn write_exports(bytes: &mut [u8], exports: [u32; 8]) {
    for (slot, address) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(exports) {
        slot.copy_from_slice(&address.to_le_bytes());
    }
}

fn run_load(packet: &mut [u8]) -> u32 {
    // 44 bytes of globals and guards, nine Win32 answers, then the Win32 call log.
    let mut module = read_word(&packet[36..40]);
    let mut exports = std::array::from_fn(|i| read_word(&packet[4 + i * 4..8 + i * 4]));
    let library_answer = read_word(&packet[44..48]);
    let proc_answers: [u32; 8] =
        std::array::from_fn(|i| read_word(&packet[48 + i * 4..52 + i * 4]));
    let mut proc_answers = proc_answers.into_iter();
    let calls = RefCell::new(packet[84..].as_chunks_mut::<24>().0.iter_mut());
    let record = |handle: u32, name: &CStr| {
        let mut calls = calls.borrow_mut();
        let entry = calls.next().expect("at most nine Win32 calls");
        let name = name.to_bytes_with_nul();
        entry[..4].copy_from_slice(&handle.to_le_bytes());
        entry[4..4 + name.len()].copy_from_slice(name);
    };
    let result = load_iron3d(
        &mut module,
        &mut exports,
        |name| {
            record(0, name);
            library_answer
        },
        |handle, name| {
            record(handle, name);
            proc_answers.next().expect("at most eight export lookups")
        },
    );
    let count = 9 - calls.into_inner().len() as u32;
    write_exports(&mut packet[4..36], exports);
    packet[36..40].copy_from_slice(&module.to_le_bytes());
    packet[80..84].copy_from_slice(&count.to_le_bytes());
    result
}

#[test]
fn loads_iron3d_and_resolves_exports_in_order() {
    for (index, vector) in load_vectors().enumerate() {
        let mut packet = vector.packet();
        let mut expected = packet.clone();
        expected[36..40].copy_from_slice(&vector.module.to_le_bytes());
        let names = if vector.module == 0 {
            &CALL_NAMES[..1]
        } else {
            write_exports(&mut expected[4..36], vector.exports);
            CALL_NAMES.as_slice()
        };
        expected[80..84].copy_from_slice(&(names.len() as u32).to_le_bytes());
        for (i, name) in names.iter().enumerate() {
            let offset = 84 + 24 * i;
            let handle = if i == 0 { 0 } else { vector.module };
            expected[offset..offset + 4].copy_from_slice(&handle.to_le_bytes());
            expected[offset + 4..offset + 4 + name.len()].copy_from_slice(name);
        }

        assert_eq!(run_load(&mut packet), vector.eax, "vector {index}");
        assert_eq!(packet, expected, "vector {index}");
    }
}

#[test]
#[ignore = "requires the original GOG iron_3d.exe"]
fn original_loads_iron3d_and_resolves_exports_in_order() {
    let inputs: Vec<_> = load_vectors().map(|vector| vector.packet()).collect();
    crate::oracle::compare_abi(EXE, 0x1080, 0x66a8, "launcher", &inputs, run_load);
}
