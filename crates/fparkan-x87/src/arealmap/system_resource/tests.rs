use super::*;
use crate::arealmap::arrays::player_rows::PlayerRowMemory;
use crate::arealmap::system_owner::{release_system_20d80, SystemReleaseHost};

const IMAGE: u32 = 0x1000_0000;
const SYSTEM: u32 = 0x4000;
const LIBRARY: u32 = 0x5000;
const TABLE: u32 = 0x6000;
const COUNT_DIRECTORY: u32 = 0x7000;
const SIZE_DIRECTORY: u32 = 0x8000;
const PAYLOAD: u32 = 0xc000;
const CONFIGURATION: u32 = 0xd000;
const GRID: u32 = 0xe000;
const RAW: [u32; 4] = [0x1234_5678, 0x8756_3210, 0xaaaa_5555, 0x7777_2222];
const CALL: PlayerRowCall = PlayerRowCall {
    image: IMAGE,
    exception: 0,
    seh: 0,
};

#[derive(Clone, Copy)]
enum Input {
    Stock,
    NoLibrary,
    NoEntry,
    NoData,
}

struct Host {
    input: Input,
    directory_read: usize,
    calls: Vec<(u32, u32)>,
}

impl PlayerRowMemory for Host {
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, site: u32) -> u32 {
        self.calls.push((site, bytes));
        let address = match site {
            0x297ed => 0x20_000,
            0x29dbd => 0x30_000,
            _ => panic!("unexpected allocation at {site:#x}"),
        };
        assert!(heap
            .blocks
            .insert(address, vec![0xcccc_cccc; bytes.div_ceil(4) as usize])
            .is_none());
        address
    }

    fn delete(&mut self, heap: &mut Heap, address: u32, site: u32) -> u32 {
        self.calls.push((site, address));
        assert!(heap.blocks.remove(&address).is_some());
        0xd0
    }
}

impl SystemAreaMemory for Host {
    fn release_aux(&mut self, _: &mut Heap, _: u32, _: u32, _: u32, site: u32) -> u32 {
        panic!("unexpected row auxiliary release at {site:#x}")
    }
}

impl SystemResourceHost for Host {
    fn open_map(&mut self, _: &mut Heap, name: u32, site: u32) -> u32 {
        self.calls.push((site, name));
        if matches!(self.input, Input::NoLibrary) {
            0
        } else {
            LIBRARY
        }
    }

    fn find_type(
        &mut self,
        heap: &mut Heap,
        library: u32,
        table: u32,
        kind: u32,
        site: u32,
    ) -> u32 {
        assert_eq!(heap.word(SYSTEM + 0x1c, site), library);
        assert_eq!((library, table, kind), (LIBRARY, TABLE, 12));
        self.calls.push((site, kind));
        if matches!(self.input, Input::NoEntry) {
            u32::MAX
        } else {
            2
        }
    }

    fn data(
        &mut self,
        _: &mut Heap,
        library: u32,
        table: u32,
        index: u32,
        flags: u32,
        site: u32,
    ) -> u32 {
        assert_eq!((library, table, index, flags), (LIBRARY, TABLE, 2, 0));
        self.calls.push((site, index));
        if matches!(self.input, Input::NoData) {
            0
        } else {
            0x9000
        }
    }

    fn directory(&mut self, heap: &mut Heap, library: u32, table: u32, site: u32) -> u32 {
        assert_eq!(
            (library, table),
            (LIBRARY, TABLE + self.directory_read as u32 * 4)
        );
        let address = [COUNT_DIRECTORY, SIZE_DIRECTORY][self.directory_read];
        self.directory_read += 1;
        heap.set_word(library, TABLE + self.directory_read as u32 * 4, site);
        self.calls.push((site, address));
        address
    }

    fn malloc_payload(&mut self, heap: &mut Heap, bytes: u32, site: u32) -> u32 {
        self.calls.push((site, bytes));
        assert_eq!(bytes, 16);
        assert!(heap.blocks.insert(PAYLOAD, vec![0xcdcd_cdcd; 4]).is_none());
        PAYLOAD
    }

    fn free_payload(&mut self, heap: &mut Heap, payload: u32, site: u32) {
        self.calls.push((site, payload));
        assert!(heap.blocks.remove(&payload).is_some());
    }

    fn copy_entry(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        library: u32,
        table: u32,
        index: u32,
        destination: u32,
        site: u32,
    ) -> u32 {
        self.calls.push((site, destination));
        assert_eq!((library, table, index), (LIBRARY, TABLE + 8, 2));
        assert_eq!(heap.word(SYSTEM + 0x20, site), destination);
        let source: [u32; 4] = heap.blocks[&0x9000].as_slice().try_into().unwrap();
        heap.blocks
            .get_mut(&destination)
            .unwrap()
            .copy_from_slice(&source);
        assert_eq!(stack.status, 0x0020);
        1
    }

    fn close_map(&mut self, heap: &mut Heap, library: u32, table: u32, site: u32) {
        self.calls.push((site, library));
        assert_eq!((library, table), (LIBRARY, TABLE));
        assert!(heap.blocks.remove(&library).is_some());
    }

    fn release_configuration(&mut self, heap: &mut Heap, owner: u32, table: u32, site: u32) {
        assert_eq!(table, 0x98);
        self.calls.push((site, owner));
        assert!(heap.blocks.remove(&owner).is_some());
    }

    fn log_stream(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        owner: u32,
        argument: u32,
        site: u32,
    ) -> u32 {
        assert_eq!((owner, argument), (IMAGE + 0x43420, 0));
        self.calls.push((site, owner));
        0x9a00
    }

    fn log_string(&mut self, _: &mut Heap, _: &mut X87Stack, stream: u32, value: u32, site: u32) {
        assert_eq!(stream, 0x9a00);
        self.calls.push((site, value - IMAGE));
    }

    fn process_error(&mut self, _: &mut Heap, message: u32, site: u32) {
        self.calls.push((site, message - IMAGE));
    }
}

fn setup(input: Input, warm: bool) -> (Heap, Host) {
    let mut heap = Heap::default();
    heap.blocks.insert(SYSTEM, vec![0; 0x2ac / 4]);
    heap.blocks.insert(LIBRARY, vec![TABLE]);
    heap.blocks.insert(COUNT_DIRECTORY, vec![0; 3 * 16]);
    heap.blocks.insert(SIZE_DIRECTORY, vec![0; 3 * 16]);
    heap.blocks.insert(0x9000, RAW.to_vec());
    heap.set_word(COUNT_DIRECTORY + 2 * 64 + 4, 3, 0);
    heap.set_word(SIZE_DIRECTORY + 2 * 64 + 0xc, 16, 0);
    for (offset, vtable) in [(0x24, 0x39994), (0x38, 0x3997c), (0x1b8, 0x39928)] {
        heap.set_word(SYSTEM + offset, IMAGE + vtable, 0);
        if offset != 0x1b8 {
            heap.set_word(SYSTEM + offset + 0x10, 16, 0);
        }
    }
    if warm {
        heap.set_word(SYSTEM + 0x20, PAYLOAD, 0);
        heap.set_word(SYSTEM + 0x234, CONFIGURATION, 0);
        heap.set_word(SYSTEM + 0x1bc, 1, 0);
        heap.set_word(SYSTEM + 0x1c0, 1, 0);
        heap.set_word(SYSTEM + 0x1c4, GRID, 0);
        heap.set_word(SYSTEM + 0x1c8, PAYLOAD + 8, 0);
        heap.set_word(SYSTEM + 0x28, 3, 0);
        heap.set_word(SYSTEM + 0x3c, 3, 0);
        heap.blocks.insert(PAYLOAD, vec![0; 4]);
        heap.blocks.insert(CONFIGURATION, vec![0x98]);
        heap.blocks.insert(GRID, vec![0x0040_0001]);
    }
    (
        heap,
        Host {
            input,
            directory_read: 0,
            calls: Vec::new(),
        },
    )
}

#[test]
fn copies_after_two_live_directory_reads_and_both_area_allocations() {
    let (mut heap, mut host) = setup(Input::Stock, false);
    let mut stack = X87Stack {
        status: 0x0020,
        ..X87Stack::EMPTY
    };
    assert_eq!(
        load_system_payload_1e102(&mut heap, &mut stack, SYSTEM, 0x100, CALL, &mut host),
        Ok(Some(SystemPayload {
            address: PAYLOAD,
            bytes: 16,
            area_count: 3
        }))
    );
    assert_eq!(
        host.calls,
        [
            (0x1e102, 0x100),
            (0x1e152, 12),
            (0x1e1fe, 2),
            (0x1e252, COUNT_DIRECTORY),
            (0x1e265, SIZE_DIRECTORY),
            (0x297ed, 4 + 19 * 0x78),
            (0x29dbd, 4 + 19 * 0x2c),
            (0x1e287, 16),
            (0x1e29f, PAYLOAD)
        ]
    );
    assert_eq!(heap.blocks[&PAYLOAD], RAW);
    assert_eq!(heap.word(SYSTEM + 0x1c, 0), LIBRARY);
    for offset in [0x24, 0x38] {
        assert_eq!(heap.word(SYSTEM + offset + 4, 0), 3);
        assert_eq!(heap.word(SYSTEM + offset + 8, 0), 19);
        assert_ne!(heap.word(SYSTEM + offset + 0xc, 0), 0);
    }
}

#[test]
fn failure_sites_follow_their_different_release_orders() {
    for (input, message, site, cleanup) in [
        (Input::NoLibrary, 0x3e954, 0x1e143, &[][..]),
        (
            Input::NoEntry,
            0x3e9dc,
            0x1e194,
            &[
                (0x2545b, GRID),
                (0x1e1c3, LIBRARY),
                (0x1e1d1, PAYLOAD),
                (0x1e1ec, CONFIGURATION),
            ][..],
        ),
        (Input::NoData, 0x3ea68, 0x1e23b, &[(0x1e244, LIBRARY)][..]),
    ] {
        let (mut heap, mut host) = setup(input, true);
        let mut stack = X87Stack::EMPTY;
        assert_eq!(
            load_system_payload_1e102(&mut heap, &mut stack, SYSTEM, 0x100, CALL, &mut host),
            Ok(None)
        );
        assert_eq!(heap.word(SYSTEM + 0x1c, 0), 0);
        let error = host
            .calls
            .iter()
            .position(|record| *record == (site, message))
            .unwrap();
        assert_eq!(&host.calls[error + 1..], cleanup);
        if matches!(input, Input::NoEntry) {
            for offset in [0x20, 0x28, 0x3c, 0x1bc, 0x1c0, 0x1c4, 0x234] {
                assert_eq!(heap.word(SYSTEM + offset, 0), 0);
            }
        } else {
            assert_eq!(heap.word(SYSTEM + 0x20, 0), PAYLOAD);
            assert_eq!(heap.word(SYSTEM + 0x28, 0), 3);
            assert_eq!(heap.word(SYSTEM + 0x234, 0), CONFIGURATION);
        }
        assert_eq!(heap.word(SYSTEM + 0x1c8, 0), PAYLOAD + 8);
    }
}

impl SystemReleaseHost for Host {
    fn delete_system(&mut self, heap: &mut Heap, system: u32, flags: u32, site: u32) {
        assert_eq!((system, flags), (SYSTEM, 1));
        for offset in [0x1c, 0x20, 0x28, 0x3c, 0x1bc, 0x1c0, 0x1c4, 0x234] {
            assert_eq!(heap.word(system + offset, site), 0);
        }
        assert_eq!(heap.word(system + 0x1c8, site), PAYLOAD + 8);
        self.delete(heap, system, site);
    }
}

#[test]
fn release_system_clears_then_releases_each_owned_resource_in_order() {
    let optional = [
        (0x1c4, GRID, 0x2545b),
        (0x1c, LIBRARY, 0x20dad),
        (0x20, PAYLOAD, 0x20dbf),
        (0x234, CONFIGURATION, 0x20dda),
    ];
    for present in 0..16 {
        let (mut heap, mut host) = setup(Input::Stock, true);
        heap.set_word(SYSTEM, IMAGE + 0x39810, 0);
        heap.set_word(SYSTEM + 0x1c, LIBRARY, 0);
        let mut expected = Vec::new();
        for (index, (offset, address, site)) in optional.into_iter().enumerate() {
            if present & (1 << index) != 0 {
                expected.push((site, address));
            } else {
                heap.set_word(SYSTEM + offset, 0, 0);
                assert!(heap.blocks.remove(&address).is_some());
            }
        }
        expected.push((0x20ded, SYSTEM));

        assert_eq!(release_system_20d80(&mut heap, SYSTEM, IMAGE, &mut host), 0);

        assert_eq!(host.calls, expected);
        assert!(!heap.mapped(SYSTEM));
        for (_, address, _) in optional {
            assert!(!heap.mapped(address));
        }
        assert_eq!(heap.blocks[&0x9000], RAW);
    }
}
