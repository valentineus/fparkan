use super::super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const IMAGE: u32 = 0x1000_0000;
const SYSTEM: u32 = 0x1000;
const BUCKET: u32 = 0x2000;
const ENTRIES: u32 = 0x3000;
const QUEUE: u32 = 0x4000;
const QUEUE_TABLE: u32 = 0x4100;
const OBJECT: u32 = 0x5000;
const OBJECT_TABLE: u32 = 0x5100;
const GET: u32 = 0x6000;
const QUERY: u32 = 0x6100;
const SYSTEM_TABLE: u32 = IMAGE + 0x39810;
const ID: u32 = 0x1300_0003;

fn fixture(value: u32, found: bool) -> Heap {
    let mut heap = Heap::default();
    for (address, size) in [
        (SYSTEM, 0x210 / 4),
        (BUCKET, 5),
        (ENTRIES, 4),
        (QUEUE, 1),
        (QUEUE_TABLE, 12),
        (OBJECT, 1),
        (OBJECT_TABLE, 2),
        (SYSTEM_TABLE, 0x5c / 4),
    ] {
        heap.blocks.insert(address, vec![0; size]);
    }
    for (address, word) in [
        (SYSTEM, SYSTEM_TABLE),
        (SYSTEM_TABLE + 0x58, IMAGE + 0x21070),
        (SYSTEM + 0x14, QUEUE),
        (SYSTEM + 0x1cc + 0x10, BUCKET),
        (SYSTEM + 0x1cc + 0x24, BUCKET),
        (BUCKET + 4, u32::from(found)),
        (BUCKET + 0xc, ENTRIES),
        (ENTRIES, ID),
        (ENTRIES + 4, value),
        (QUEUE, QUEUE_TABLE),
        (QUEUE_TABLE + 0x2c, GET),
        (OBJECT, OBJECT_TABLE),
        (OBJECT_TABLE, QUERY),
    ] {
        heap.set_word(address, word, 0);
    }
    heap
}

struct Host {
    object: u32,
    eax: u32,
    output: Option<u32>,
    calls: Vec<u32>,
}

impl SystemZoneHost for Host {
    fn get_object(
        &mut self,
        heap: &mut Heap,
        queue: u32,
        method: u32,
        id: u32,
        site: u32,
    ) -> Result<u32, LabelError> {
        assert_eq!(
            (queue, method, id, site),
            (QUEUE, GET, 0x1300_0004, 0x21040)
        );
        self.calls.push(site);
        // The query must read the returned object's current table after this call.
        if self.object == OBJECT {
            heap.set_word(OBJECT, OBJECT_TABLE + 4, 0);
        }
        Ok(self.object)
    }

    fn query(
        &mut self,
        _: &mut Heap,
        object: u32,
        method: u32,
        iid: u32,
        out: &mut u32,
        site: u32,
    ) -> Result<u32, LabelError> {
        assert_eq!(
            (object, method, iid, *out, site),
            (OBJECT, QUERY, 0x10, SYSTEM, 0x21055)
        );
        self.calls.push(site);
        if let Some(output) = self.output {
            *out = output;
        }
        Ok(self.eax)
    }
}

#[test]
fn zone_sentinels_and_missing_object_skip_later_calls() {
    for (value, found, object, calls) in [
        (0x1300_0004, false, OBJECT, 0),
        (0, true, OBJECT, 0),
        (u32::MAX, true, OBJECT, 0),
        (0x1300_0004, true, 0, 1),
    ] {
        let mut heap = fixture(value, found);
        let mut host = Host {
            object,
            eax: 1,
            output: Some(0x7777),
            calls: vec![],
        };
        assert_eq!(
            system_zone_21020(&mut heap, SYSTEM, ID, IMAGE, &mut host),
            Ok(0)
        );
        assert_eq!(host.calls.len(), calls);
    }
}

#[test]
fn zone_uses_raw_query_result_and_original_stack_argument() {
    for eax in [0, 1, 0x8000_0000, u32::MAX] {
        for output in [None, Some(0), Some(0x7777), Some(SYSTEM)] {
            let mut heap = fixture(0x1300_0004, true);
            heap.set_word(OBJECT_TABLE + 4, QUERY, 0);
            let mut host = Host {
                object: OBJECT,
                eax,
                output,
                calls: vec![],
            };
            let result = system_zone_21020(&mut heap, SYSTEM, ID, IMAGE, &mut host);
            assert_eq!(
                result,
                Ok(if eax == 0 {
                    0
                } else {
                    output.unwrap_or(SYSTEM)
                })
            );
            assert_eq!(host.calls, [0x21040, 0x21055]);
        }
    }
}

#[test]
fn unknown_system_table_stops_before_dispatch() {
    let mut heap = fixture(0x1300_0004, true);
    heap.set_word(SYSTEM_TABLE + 0x58, 0xdead_beef, 0);
    let mut host = Host {
        object: OBJECT,
        eax: 1,
        output: None,
        calls: vec![],
    };
    assert_eq!(
        system_zone_21020(&mut heap, SYSTEM, ID, IMAGE, &mut host),
        Err(LabelError::Unported(0x2102d))
    );
    assert!(host.calls.is_empty());
}

#[test]
fn dispatch_uses_the_current_system_table_slot() {
    let mut heap = fixture(0x1300_0004, true);
    let alternate_table = 0x4200;
    heap.blocks.insert(alternate_table, vec![0; 0x5c / 4]);
    heap.set_word(alternate_table + 0x58, IMAGE + 0x21070, 0);
    heap.set_word(SYSTEM, alternate_table, 0);
    let mut host = Host {
        object: 0,
        eax: 1,
        output: None,
        calls: vec![],
    };
    assert_eq!(
        system_zone_21020(&mut heap, SYSTEM, ID, IMAGE, &mut host),
        Ok(0)
    );
    assert_eq!(host.calls, [0x21040]);
}

const TARGET: u32 = 0x5200;
const REQUEST: usize = 6 * 4;
const RESPONSE: usize = 4 * 4;

fn identity(value: u32) -> u32 {
    match value {
        0 => 0,
        SYSTEM => 1,
        TARGET => 2,
        OBJECT => 3,
        _ => panic!("unexpected pointer {value:#x}"),
    }
}

struct NativeHost {
    input: [u32; 6],
    queue_calls: u32,
    query_calls: u32,
    query_out: u32,
}

impl SystemZoneHost for NativeHost {
    fn get_object(
        &mut self,
        _: &mut Heap,
        queue: u32,
        method: u32,
        id: u32,
        site: u32,
    ) -> Result<u32, LabelError> {
        assert_eq!(
            (queue, method, id, site),
            (QUEUE, GET, self.input[2], 0x21040)
        );
        self.queue_calls += 1;
        Ok(if self.input[3] != 0 { OBJECT } else { 0 })
    }

    fn query(
        &mut self,
        _: &mut Heap,
        object: u32,
        method: u32,
        iid: u32,
        out: &mut u32,
        site: u32,
    ) -> Result<u32, LabelError> {
        assert_eq!(
            (object, method, iid, *out, site),
            (OBJECT, QUERY, 0x10, SYSTEM, 0x21055)
        );
        self.query_calls += 1;
        *out = match self.input[5] {
            1 => 0,
            2 => TARGET,
            3 => OBJECT,
            _ => *out,
        };
        self.query_out = identity(*out);
        Ok(self.input[4])
    }
}

fn packet(input: [u32; 6]) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    for (dst, value) in bytes[..REQUEST].chunks_exact_mut(4).zip(input) {
        dst.copy_from_slice(&value.to_le_bytes());
    }
    bytes
}

fn run(bytes: &mut [u8]) -> u32 {
    let input: [u32; 6] =
        std::array::from_fn(|i| u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap()));
    let mut heap = fixture(input[2], input[1] != 0);
    heap.set_word(ENTRIES, input[0], 0);
    heap.set_word(OBJECT_TABLE + 4, QUERY, 0);
    let before = heap.clone();
    let mut host = NativeHost {
        input,
        queue_calls: 0,
        query_calls: 0,
        query_out: 0xdead_beef,
    };
    let result = system_zone_21020(&mut heap, SYSTEM, input[0], IMAGE, &mut host).unwrap();
    assert_eq!(heap, before);
    let output = [
        identity(result),
        host.queue_calls,
        host.query_calls,
        host.query_out,
    ];
    for (dst, value) in bytes[REQUEST..].chunks_exact_mut(4).zip(output) {
        dst.copy_from_slice(&value.to_le_bytes());
    }
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let exe = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/oracle/arealmap-system-zone.exe");
    let mut command = Command::new(exe);
    command.arg(root.join("ArealMap.dll")).current_dir(root);
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
#[ignore = "requires GOG ArealMap.dll and the x86 system zone oracle"]
fn fixed_matches_original() {
    let mut inputs = Vec::new();
    for id in [0, 0x8000_0000, u32::MAX] {
        for found in [0, 1] {
            for value in [0, u32::MAX, 0x1300_0004] {
                for object in [0, 1] {
                    for eax in [0, 1, 0x8000_0000, u32::MAX] {
                        for out in 0..4 {
                            inputs.push(packet([id, found, value, object, eax, out]));
                        }
                    }
                }
            }
        }
    }
    for (input, (eax, expected)) in inputs.iter().zip(original(&inputs)) {
        let mut actual = input.clone();
        assert_eq!(run(&mut actual), eax);
        assert_eq!(actual, expected, "request {:02x?}", &input[..REQUEST]);
    }
}

#[test]
#[ignore = "requires GOG ArealMap.dll and the x86 system zone oracle"]
fn generated_matches_original() {
    let bits = prop_oneof![
        3 => proptest::sample::select(vec![0, 1, 0x8000_0000, u32::MAX]),
        2 => any::<u32>(),
    ];
    let strategy = (
        bits.clone(),
        any::<bool>(),
        bits.clone(),
        any::<bool>(),
        bits,
        0u32..4,
    );
    for seed in [property::seed(0x21020), property::seed(1)] {
        property::compare(
            "ArealMap.dll RVA 0x21020",
            seed,
            1024,
            strategy.clone(),
            |(id, found, value, object, eax, out)| {
                packet([id, found.into(), value, object.into(), eax, out])
            },
            original,
            run,
        );
    }
}
