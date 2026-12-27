use super::*;
use crate::arealmap::area_record::record_07640;
use crate::arealmap::arrays::system_areas::construct_system_area_29900;
use crate::X87Stack;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::process::Command;

const SYSTEM: u32 = 0x1000;
const ROWS: u32 = 0x20_0000;
const RAW: u32 = 0x30_0000;
const LINKS: u32 = 0x40_0000;
const SCRATCH: u32 = 0x5000;
const NEXT: u32 = 0x7000;
const CALL: PlayerRowCall = PlayerRowCall {
    image: 0x1000_0000,
    exception: 0x8000,
    seh: 0,
};
const PENDING: u32 = CALL.image + 0x42fd0;
const CURRENT: u32 = CALL.image + 0x42fe4;
const TABLE: u32 = CALL.image + 0x39ae4;

#[derive(Debug, PartialEq, Eq)]
enum Call {
    Alloc(u32, u32),
    Free(u32, u32),
    Zone(u32, u32),
    Query(u32, u32),
    Field(u32, u32, AreaReference),
    Stream(u32),
    Log(u32, u32),
}

struct Host {
    calls: Vec<Call>,
    next: u32,
    owner: u32,
    zone: u32,
    field: u32,
    query_eax: u32,
    write_query_out: bool,
}

impl PlayerRowMemory for Host {
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, site: u32) -> u32 {
        self.calls.push(Call::Alloc(site, bytes));
        let address = self.next;
        self.next += bytes.next_multiple_of(64);
        assert!(heap
            .blocks
            .insert(address, vec![0xaaaa_aaaa; (bytes / 4) as usize])
            .is_none());
        address
    }

    fn delete(&mut self, heap: &mut Heap, address: u32, site: u32) -> u32 {
        assert!(heap.blocks.remove(&address).is_some());
        self.calls.push(Call::Free(site, address));
        0
    }
}

impl SystemLabelHost for Host {
    fn zone_owner_21020(
        &mut self,
        _: &mut Heap,
        system: u32,
        id: u32,
        site: u32,
    ) -> Result<u32, LabelError> {
        assert_eq!(system, SYSTEM);
        self.calls.push(Call::Zone(site, id));
        Ok(self.owner)
    }

    fn query_zone_303(
        &mut self,
        _: &mut Heap,
        object: u32,
        table: u32,
        out: &mut u32,
        site: u32,
    ) -> Result<u32, LabelError> {
        assert_eq!([object, table], [self.owner, 0x4400]);
        assert_eq!(*out, SYSTEM);
        self.calls.push(Call::Query(site, object));
        if self.write_query_out {
            *out = self.zone;
        }
        Ok(self.query_eax)
    }

    fn zone_field(
        &mut self,
        _: &mut Heap,
        zone: u32,
        table: u32,
        slot: u32,
        reference: AreaReference,
        site: u32,
    ) -> Result<u32, LabelError> {
        assert_eq!(
            [zone, table],
            [
                self.zone,
                if zone == SYSTEM {
                    CALL.image + 0x39810
                } else {
                    0x4500
                }
            ]
        );
        self.calls.push(Call::Field(site, slot, reference));
        Ok(self.field)
    }

    fn log_stream(&mut self, _: &mut Heap, owner: u32, channel: u32, site: u32) -> u32 {
        assert_eq!([owner, channel], [CALL.image + 0x43420, 0]);
        self.calls.push(Call::Stream(site));
        0x8800
    }

    fn log_string(&mut self, _: &mut Heap, stream: u32, text: u32, site: u32) {
        assert_eq!(stream, 0x8800);
        self.calls.push(Call::Log(site, text - CALL.image));
    }
}

fn fixture(count: u32) -> (Heap, Host) {
    let mut heap = Heap::default();
    heap.blocks.insert(SYSTEM, vec![0; 0x2ac / 4]);
    heap.blocks
        .insert(ROWS, vec![0; (0x78 * count / 4) as usize]);
    heap.blocks.insert(SCRATCH, vec![0; 2]);
    heap.blocks.insert(CALL.exception, vec![0; 0x108 / 4]);
    heap.blocks.insert(NEXT, vec![0]);
    heap.blocks
        .insert(PENDING, vec![TABLE, 0, 0, 0, 16, TABLE, 0, 0, 0, 16]);
    heap.set_word(SYSTEM, CALL.image + 0x39810, 0);
    heap.set_word(SYSTEM + 0x28, count, 0);
    heap.set_word(SYSTEM + 0x30, ROWS, 0);
    let host = Host {
        calls: Vec::new(),
        next: 0x80_0000,
        owner: 0,
        zone: 0,
        field: 0,
        query_eax: 1,
        write_query_out: true,
    };
    (heap, host)
}

#[test]
fn world_query_keeps_raw_eax_independent_from_its_output_word() {
    let (mut heap, mut host) = fixture(0);
    host.owner = 0x4000;
    host.zone = 0x4100;
    host.field = 0x6100;
    heap.blocks.insert(host.owner, vec![0x4400]);
    heap.blocks.insert(host.zone, vec![0x4500]);
    let reference = [3, 0x1234];

    host.query_eax = 0;
    host.write_query_out = true;
    assert_eq!(
        system_area_label_1ebe0(&mut heap, SYSTEM, reference, CALL.image, &mut host),
        Ok(0)
    );
    assert_eq!(
        host.calls,
        [
            Call::Zone(0x1ecdb, reference[1]),
            Call::Query(0x1ecf1, host.owner)
        ]
    );

    host.calls.clear();
    host.query_eax = 1;
    host.write_query_out = false;
    host.zone = SYSTEM;
    assert_eq!(
        system_area_label_1ebe0(&mut heap, SYSTEM, reference, CALL.image, &mut host),
        Ok(host.field)
    );
    assert_eq!(
        host.calls,
        [
            Call::Zone(0x1ecdb, reference[1]),
            Call::Query(0x1ecf1, host.owner),
            Call::Field(0x1ed00, 0x60, reference),
        ]
    );
}

fn set_stock_row(heap: &mut Heap, index: u32, enabled: bool, target_indexes: &[u32]) {
    let row = ROWS + 0x78 * index;
    let raw = RAW + 0x100 * index;
    let links = LINKS + 0x100 * index;
    let mut raw_words = vec![0; 9];
    raw_words[8] = u32::from(enabled);
    heap.blocks.insert(raw, raw_words);
    heap.blocks.insert(
        links,
        target_indexes
            .iter()
            .flat_map(|target| [0xffff_fff1, *target, 0, 0])
            .collect(),
    );
    heap.set_word(row + 4, raw, 0);
    heap.set_word(row + 0x24, 0x55, 0);
    heap.set_word(row + 0x38, 0xffff_fff1, 0);
    heap.set_word(row + 0x3c, index, 0);
    heap.set_word(row + 0x40, target_indexes.len() as u32, 0);
    heap.set_word(row + 0x44, links, 0);
}

#[test]
fn directed_labels_mark_on_enqueue_and_reuse_both_allocations() {
    let (mut heap, mut host) = fixture(6);
    set_stock_row(&mut heap, 0, true, &[2, 1, 2]);
    set_stock_row(&mut heap, 1, true, &[3]);
    set_stock_row(&mut heap, 2, true, &[3]);
    set_stock_row(&mut heap, 3, true, &[0]);
    set_stock_row(&mut heap, 4, true, &[0]);
    set_stock_row(&mut heap, 5, false, &[]);

    for repeat in [false, true] {
        assert_eq!(
            label_system_areas_1e790(&mut heap, SYSTEM, SCRATCH, CALL, &mut host),
            Ok(6)
        );
        assert_eq!(
            (0..6)
                .map(|index| heap.word(ROWS + 0x78 * index + 0x24, 0))
                .collect::<Vec<_>>(),
            [1, 1, 1, 1, 2, u32::MAX]
        );
        for array in [PENDING, CURRENT] {
            assert_eq!(heap.word(array + 4, 0), 0);
            assert_eq!(heap.word(array + 8, 0), 17);
            assert_eq!(heap.word(array + 0x10, 0), 16);
        }
        let pending = heap.word(PENDING + 0xc, 0);
        let current = heap.word(CURRENT + 0xc, 0);
        assert_ne!(pending, current);
        assert_eq!(
            &heap.blocks[&pending][..4],
            &[0xffff_fff1, 3, 0xffff_fff1, 1]
        );
        assert_eq!(
            &heap.blocks[&current][..4],
            &[0xffff_fff1, 4, 0xffff_fff1, 1]
        );
        let expected_log = [Call::Stream(0x1ef08), Call::Log(0x1ef0f, 0x3ebc8)];
        if repeat {
            assert_eq!(host.calls, expected_log);
        } else {
            assert_eq!(
                &host.calls[..2],
                &[Call::Alloc(0x2af79, 136), Call::Alloc(0x2af79, 136)]
            );
            assert_eq!(&host.calls[2..], expected_log);
        }
        host.calls.clear();
    }
}

#[test]
fn auxiliary_rows_and_dynamic_resolution_use_their_own_owner() {
    let (mut heap, mut host) = fixture(1);
    let aux_owner = 0x9000;
    let aux_rows = 0xa000;
    heap.blocks.insert(aux_owner, vec![0; 16]);
    heap.blocks.insert(aux_rows, vec![0; 0x140 / 4]);
    heap.set_word(ROWS + 0x48, 1, 0);
    heap.set_word(ROWS + 0x4c, aux_owner, 0);
    heap.set_word(aux_owner + 0x34, 2, 0);
    heap.set_word(aux_owner + 0x3c, aux_rows, 0);
    for index in 0..2 {
        heap.set_word(aux_rows + index * 0xa0 + 0x40, 0xfff2 | (index << 16), 0);
    }
    assert_eq!(
        label_system_areas_1e790(&mut heap, SYSTEM, SCRATCH, CALL, &mut host),
        Ok(1)
    );
    assert_eq!(heap.word(ROWS + 0x24, 0), u32::MAX);
    assert_eq!(heap.word(aux_rows + 0x2c, 0), 1);
    assert_eq!(heap.word(aux_rows + 0xa0 + 0x2c, 0), 2);
    assert_eq!(host.calls, [Call::Alloc(0x2af79, 136)]);

    host.calls.clear();
    host.owner = 0x4000;
    host.zone = 0x4100;
    host.field = aux_rows + 0x30;
    heap.blocks.insert(host.owner, vec![0x4400]);
    heap.blocks.insert(host.zone, vec![0x4500]);
    let reference = [0xffff_fff6, 0xabcd];
    assert_eq!(
        system_area_provider_1e8c0(&mut heap, SYSTEM, reference, CALL.image, &mut host),
        Ok(host.field)
    );
    assert_eq!(
        host.calls,
        [
            Call::Zone(0x1e9bb, 0xabcd),
            Call::Query(0x1e9d0, host.owner),
            Call::Field(0x1e9de, 0x58, reference),
            Call::Stream(0x1ea1c),
            Call::Log(0x1ea23, 0x3eba8)
        ]
    );
    host.calls.clear();
    assert_eq!(
        system_area_label_1ebe0(&mut heap, SYSTEM, reference, CALL.image, &mut host),
        Ok(host.field)
    );
    assert_eq!(
        host.calls,
        [
            Call::Zone(0x1ecdb, 0xabcd),
            Call::Query(0x1ecf1, host.owner),
            Call::Field(0x1ed00, 0x60, reference)
        ]
    );
}

fn read_u32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

#[test]
#[ignore = "requires GOG maps and the x86 system-grid oracle"]
fn labels_match_stock_maps_and_automap_frontier_headers() {
    let gog = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let oracle = std::env::var_os("FPARKAN_AREALMAP_SYSTEM_GRID_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/arealmap-system-grid.exe")
        });
    let mut map_count = 0;
    let mut area_count = 0;
    let mut zones = 0;
    for child in std::fs::read_dir(gog.join(r"DATA\MAPS")).unwrap() {
        let map_dir = child.unwrap().path();
        let map = map_dir.join("Land.map");
        if !map.is_file() {
            continue;
        }
        let output = Command::new(&oracle)
            .current_dir(&gog)
            .arg("--links")
            .arg(map.strip_prefix(&gog).unwrap())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{map:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let data = output.stdout;
        let count = read_u32(&data, 8);
        let bytes = read_u32(&data, 12) as usize;
        let payload = 48 + read_u32(&data, 28) as usize * 4;
        let mut at = payload + bytes;
        let mut raw = RAW;
        let (mut heap, mut host) = fixture(count);
        heap.blocks.insert(
            RAW,
            data[payload..at]
                .chunks(4)
                .map(|chunk| {
                    let mut word = [0; 4];
                    word[..chunk.len()].copy_from_slice(chunk);
                    u32::from_le_bytes(word)
                })
                .collect(),
        );
        let mut stack = X87Stack::EMPTY;
        let mut expected = Vec::new();
        let mut link_storage = Vec::new();
        for index in 0..count {
            let row = ROWS + index * 0x78;
            construct_system_area_29900(&mut heap, row, CALL.image);
            record_07640(&mut heap, &mut stack, row, raw, NEXT);
            raw = heap.word(NEXT, 0);
            expected.push(read_u32(&data, at));
            let kind = read_u32(&data, at + 5 * 4);
            let id = read_u32(&data, at + 6 * 4);
            let count = read_u32(&data, at + 7 * 4);
            let cap = read_u32(&data, at + 13 * 4) as usize;
            assert_eq!(read_u32(&data, at + 10 * 4), 0, "{map:?}, area {index}");
            at += 14 * 4;
            heap.set_word(row + 0x38, kind, 0);
            heap.set_word(row + 0x3c, id, 0);
            heap.set_word(row + 0x40, count, 0);
            let links = if count > 0 {
                LINKS + link_storage.len() as u32 * 4
            } else {
                0
            };
            heap.set_word(row + 0x44, links, 0);
            for word in 0..cap * 4 {
                link_storage.push(read_u32(&data, at + word * 4));
            }
            at += cap * 16;
        }
        assert_eq!(at, data.len(), "{map:?}");
        heap.blocks.insert(LINKS, link_storage);
        assert_eq!(
            label_system_areas_1e790(&mut heap, SYSTEM, SCRATCH, CALL, &mut host),
            Ok(count),
            "{map:?}"
        );
        for (index, label) in expected.iter().enumerate() {
            assert_eq!(
                heap.word(ROWS + index as u32 * 0x78 + 0x24, 0),
                *label,
                "{map:?}, area {index}"
            );
        }
        if map_dir.file_name().unwrap().eq_ignore_ascii_case("AutoMAP") {
            assert_eq!(count, 343);
            for array in [PENDING, CURRENT] {
                assert_eq!(
                    [
                        heap.word(array + 4, 0),
                        heap.word(array + 8, 0),
                        heap.word(array + 0x10, 0)
                    ],
                    [0, 17, 16]
                );
            }
            assert_ne!(heap.word(PENDING + 0xc, 0), heap.word(CURRENT + 0xc, 0));
        }
        zones += expected
            .into_iter()
            .filter(|label| *label != u32::MAX)
            .collect::<BTreeSet<_>>()
            .len();
        area_count += count;
        map_count += 1;
    }
    assert_eq!([map_count, area_count, zones as u32], [33, 34_662, 92]);
}
