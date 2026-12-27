//! Writable ArealMap globals used by the System path.
//!
//! The native DLL's static constructors create these objects at load time.
//! The logger's stream has a separate allocation and points back to the
//! logger. Its address is private to the emulated address space.

use fparkan_x87::arealmap::system_owner::BUILD_DAT_CATEGORIES;
use fparkan_x87::ngi32::driver::Heap;
use std::sync::Arc;

const IMAGE: u32 = 0x1000_0000;
const LOGGER: u32 = IMAGE + 0x43420;
const STREAM: u32 = 0x09ff_0000;
const GROUPS: u32 = IMAGE + 0x42ff8;

fn insert_block(heap: &mut Heap, address: u32, words: usize) {
    let end = u64::from(address) + (words as u64) * 4;
    assert!(
        !heap.mapped(address),
        "ArealMap global overlaps {address:#x}"
    );
    for regions in [&heap.views, &heap.modules] {
        if let Some((&start, bytes)) = regions.range(..address).next_back() {
            assert!(u64::from(start) + bytes.len() as u64 <= u64::from(address));
        }
        if let Some((&start, _)) = regions.range(address..).next() {
            assert!(u64::from(start) >= end);
        }
    }
    if let Some((&start, block)) = heap.blocks.range(..address).next_back() {
        assert!(u64::from(start) + block.len() as u64 * 4 <= u64::from(address));
    }
    if let Some((&start, _)) = heap.blocks.range(address..).next() {
        assert!(u64::from(start) >= end);
    }
    heap.blocks.insert(address, vec![0; words]);
}

// ArealMap.dll +0x2caa0 and +0x2d6d0 construct the separately allocated stream.
// The allocator's other bytes remain unchanged.
fn construct_stream(heap: &mut Heap, stream: u32, logger: u32) {
    heap.set_word(stream + 8, 0, 0x2cb12);
    heap.set_word(stream + 0x10, 0, 0x2d6d2);
    heap.set_word(stream + 0x14, 1, 0x2d6d9);
    heap.set_byte(stream + 0x18, 0x20, 0x2d6e0);
    heap.set_word(stream + 0xc, IMAGE + 0x39c30, 0x2d6e4);
    for (offset, value, rva) in [
        (0x11c, 0, 0x2cb1f),
        (0x120, 1, 0x2cb25),
        (0x124, 2, 0x2cb2f),
        (0x12c, 2, 0x2cb35),
    ] {
        heap.set_word(stream + offset, value, rva);
    }
    heap.set_byte(stream + 0x1c, 0, 0x2cb3b);
    heap.set_word(stream + 4, 0, 0x2cb3e);
    heap.set_word(stream + 0x130, 0, 0x2cb41);
    heap.set_word(stream, IMAGE + 0x39bf0, 0x2cb47);
    heap.set_word(stream + 0x130, logger, 0x2cb58);
}

/// Initialize once without resetting state on subsequent landscape loads.
pub(super) fn initialize(heap: &mut Heap) {
    // The System's indexed lookup slots and Terrain's scene bounds slot.
    for (address, value) in [
        (IMAGE + 0x39348, IMAGE + 0x42d0),
        (IMAGE + 0x39818, IMAGE + 0x1fe00),
        (IMAGE + 0x39824, IMAGE + 0x20300),
        (IMAGE + 0x39828, IMAGE + 0x20310),
        (IMAGE + 0x39868, IMAGE + 0x21070),
        (IMAGE + 0x39bf0, IMAGE + 0x2cb70),
        (IMAGE + 0x39bf4, IMAGE + 0x2cb80),
        (IMAGE + 0x39c04, IMAGE + 0x2cb90),
        (IMAGE + 0x39c28, IMAGE + 0x2cea0),
        (IMAGE + 0x39c08, IMAGE + 0x2d430),
        (IMAGE + 0x39c10, IMAGE + 0x2cd50),
        (IMAGE + 0x39c14, IMAGE + 0x2cda0),
        (IMAGE + 0x39c24, IMAGE + 0x2ce50),
        (IMAGE + 0x6442c, IMAGE + 0x11240),
        (IMAGE + 0x394fc, 0),
    ] {
        if !heap.mapped(address) {
            heap.map_module(address, Arc::from(value.to_le_bytes()));
        }
    }
    for (address, words) in [
        (IMAGE + 0x3ff84, 1),
        (IMAGE + 0x3ffcc, 1),
        (IMAGE + 0x42d7c, 6),
        (IMAGE + 0x42fc8, 12),
        (GROUPS, BUILD_DAT_CATEGORIES.len() * 0x58 / 4),
        (LOGGER, 0x130 / 4),
    ] {
        if let Some(block) = heap.blocks.get(&address) {
            assert_eq!(block.len(), words, "ArealMap global size at {address:#x}");
            continue;
        }
        insert_block(heap, address, words);
        match address - IMAGE {
            0x3ff84 => heap.set_word(address, 64, 0),
            0x3ffcc => heap.set_word(address, 1, 0),
            0x42fc8 => {
                for offset in [0x8, 0x1c] {
                    heap.set_word(address + offset, IMAGE + 0x39ae4, 0);
                    heap.set_word(address + offset + 0x10, 16, 0);
                }
            }
            0x42ff8 => {
                for (index, &(name, mask)) in BUILD_DAT_CATEGORIES.iter().enumerate() {
                    let group = address + index as u32 * 0x58;
                    heap.bytes_mut(group, 0)[..name.len()].copy_from_slice(name.as_bytes());
                    heap.set_word(group + 0x40, mask, 0);
                    heap.set_word(group + 0x44, IMAGE + 0x397e0, 0);
                    heap.set_word(group + 0x54, 16, 0);
                }
            }
            0x43420 => {
                insert_block(heap, STREAM, 0x134 / 4);
                for (offset, value) in [
                    (0, IMAGE + 0x39c10),
                    (4, STREAM),
                    (0xc, IMAGE + 0x39c30),
                    (0x14, 1),
                    (0x18, 32),
                ] {
                    heap.set_word(address + offset, value, 0);
                }
                construct_stream(heap, STREAM, LOGGER);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initializes_once_and_preserves_mutations() {
        let mut heap = Heap::default();
        initialize(&mut heap);
        assert_eq!(heap.word(IMAGE + 0x3ff84, 0), 64);
        assert_eq!(heap.word(IMAGE + 0x39868, 0), IMAGE + 0x21070);
        assert_eq!(heap.word(IMAGE + 0x3ffcc, 0), 1);
        assert_eq!(heap.word(IMAGE + 0x42fc8, 0), 0);
        for at in [IMAGE + 0x42fd0, IMAGE + 0x42fe4] {
            assert_eq!(heap.word(at, 0), IMAGE + 0x39ae4);
            assert_eq!(heap.word(at + 0x10, 0), 16);
        }
        for (i, &(name, mask)) in BUILD_DAT_CATEGORIES.iter().enumerate() {
            let at = GROUPS + i as u32 * 0x58;
            assert_eq!(&heap.bytes(at, 0)[..name.len()], name.as_bytes());
            assert_eq!(heap.word(at + 0x40, 0), mask);
            assert_eq!(heap.word(at + 0x44, 0), IMAGE + 0x397e0);
            assert_eq!(heap.word(at + 0x54, 0), 16);
        }
        assert_eq!(heap.word(LOGGER + 4, 0), STREAM);
        assert_eq!(heap.word(STREAM + 0x130, 0), LOGGER);
        assert_eq!(heap.word(IMAGE + 0x39c28, 0), IMAGE + 0x2cea0);
        assert_eq!(heap.word(IMAGE + 0x39c08, 0), IMAGE + 0x2d430);
        for (slot, method) in [
            (0x39bf0, 0x2cb70),
            (0x39bf4, 0x2cb80),
            (0x39c04, 0x2cb90),
            (0x39c10, 0x2cd50),
            (0x39c14, 0x2cda0),
            (0x39c24, 0x2ce50),
        ] {
            assert_eq!(heap.word(IMAGE + slot, 0), IMAGE + method);
        }
        heap.set_word(IMAGE + 0x3ffcc, 99, 0);
        heap.set_word(GROUPS + 0x4c, 7, 0);
        heap.set_word(STREAM + 0x128, 9, 0);
        initialize(&mut heap);
        assert_eq!(heap.word(IMAGE + 0x3ffcc, 0), 99);
        assert_eq!(heap.word(GROUPS + 0x4c, 0), 7);
        assert_eq!(heap.word(STREAM + 0x128, 0), 9);
    }

    #[test]
    fn stream_preserves_allocator_bytes() {
        let mut heap = Heap::default();
        heap.blocks.insert(STREAM, vec![0xa5a5_a5a5; 0x134 / 4]);
        construct_stream(&mut heap, STREAM, LOGGER);
        assert_eq!(
            &heap.bytes(STREAM, 0)[0x18..0x20],
            &[0x20, 0xa5, 0xa5, 0xa5, 0, 0xa5, 0xa5, 0xa5]
        );
        assert!(heap.bytes(STREAM, 0)[0x20..0x11c]
            .iter()
            .all(|&byte| byte == 0xa5));
        assert_eq!(heap.word(STREAM + 0x130, 0), LOGGER);
    }

    #[test]
    #[ignore = "requires GOG ArealMap.dll and the x86 globals oracle"]
    fn globals_match_native() {
        use std::path::PathBuf;
        use std::process::Command;
        let root = std::env::var_os("FPARKAN_GOG_ROOT")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
        let oracle = std::env::var_os("FPARKAN_AREALMAP_SYSTEM_GLOBALS_CONTROLLED_ORACLE")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../target/oracle/arealmap-system-globals-controlled.exe")
            });
        let result = Command::new(oracle)
            .arg(root.join("ArealMap.dll"))
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let mut heap = Heap::default();
        initialize(&mut heap);
        let mut expected = Vec::new();
        for (address, size) in [
            (IMAGE + 0x3ff84, 4),
            (IMAGE + 0x3ffcc, 4),
            (IMAGE + 0x42d7c, 0x18),
            (IMAGE + 0x42fc8, 0x30),
            (GROUPS, 12 * 0x58),
            (LOGGER, 0x130),
        ] {
            expected.extend_from_slice(&heap.bytes(address, 0)[..size]);
        }
        for fill in [0, 0xa5a5_a5a5] {
            let mut scratch = Heap::default();
            scratch.blocks.insert(STREAM, vec![fill; 0x134 / 4]);
            construct_stream(&mut scratch, STREAM, LOGGER);
            expected.extend_from_slice(&scratch.bytes(STREAM, 0)[..0x134]);
        }
        assert_eq!(result.stdout.len(), expected.len());
        let difference = result
            .stdout
            .iter()
            .zip(&expected)
            .position(|(a, b)| a != b);
        assert!(
            difference.is_none(),
            "native global byte mismatch at offset {difference:#x?}"
        );
    }
}
