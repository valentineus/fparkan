use super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};

const IMAGE: u32 = 0x1000_0000;
const OBJECT: u32 = 0x5000;
const REQUEST: usize = 6 * 4;
const RESPONSE: usize = 4 + 64;

struct NoDispatch;

impl VectorDispatch for NoDispatch {
    fn call(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        _: u32,
        _: u32,
        _: u32,
        _: u32,
    ) -> Result<u32, LogError> {
        panic!("unexpected vector method");
    }
}

fn packet(request: [u32; 6]) -> Vec<u8> {
    let mut data: Vec<_> = request.into_iter().flat_map(u32::to_le_bytes).collect();
    data.resize(REQUEST + RESPONSE, 0);
    data
}

fn run(data: &mut [u8]) -> u32 {
    let mut request = [0; 6];
    for (word, bytes) in request.iter_mut().zip(data[..REQUEST].chunks_exact(4)) {
        *word = u32::from_le_bytes(bytes.try_into().unwrap());
    }
    let [op, offset, seed, eax, first, second] = request;
    assert!(op < 2 && offset <= 32 && first < 2 && second < 2);
    let mut heap = Heap::default();
    heap.blocks.insert(
        OBJECT,
        (0_u32..16)
            .map(|i| seed ^ i.wrapping_mul(0x9e37_79b9))
            .collect(),
    );
    let receiver = OBJECT + offset;
    let tables = [IMAGE + 0x59674, IMAGE + 0x59618];
    for table in tables {
        heap.blocks.insert(table, vec![0, IMAGE + 0x20230]);
    }
    let result = if op == 0 {
        reset_count_20230(&mut heap, receiver, eax)
    } else {
        heap.try_store_u32(receiver + 4, tables[first as usize])
            .unwrap();
        heap.try_store_u32(receiver + 0x18, tables[second as usize])
            .unwrap();
        let mut stack = X87Stack::EMPTY;
        reset_pair_e5b0(&mut heap, &mut stack, receiver, IMAGE, &mut NoDispatch).unwrap()
    };
    data[REQUEST..REQUEST + 4].copy_from_slice(&result.to_le_bytes());
    for (i, byte) in data[REQUEST + 4..].iter_mut().enumerate() {
        *byte = heap.byte(OBJECT + i as u32, 0);
    }
    0
}

#[test]
fn reset_count_preserves_eax_and_checks_the_whole_store() {
    let mut heap = Heap::default();
    heap.blocks.insert(OBJECT, vec![0x1234_5678, 0x8765_4321]);
    assert_eq!(reset_count_20230(&mut heap, OBJECT, 0xabcd), 0xabcd);
    assert_eq!(heap.blocks[&OBJECT], [0x1234_5678, 0]);
    let fault = catch_unwind(AssertUnwindSafe(|| {
        reset_count_20230(&mut heap, OBJECT + 3, 0)
    }));
    assert!(fault.is_err());
    assert_eq!(heap.blocks[&OBJECT], [0x1234_5678, 0]);
}

struct Calls {
    calls: Vec<(u32, u32, u32, u32)>,
    fail_first: bool,
}

impl VectorDispatch for Calls {
    fn call(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        receiver: u32,
        method: u32,
        eax: u32,
        site: u32,
    ) -> Result<u32, LogError> {
        self.calls.push((receiver, method, eax, site));
        if site == 0xe5b9 {
            heap.try_store_u32(OBJECT + 0x18, 0x6300).unwrap();
            stack.fld_m32(0x3f80_0000);
            if self.fail_first {
                return Err(LogError::Unported {
                    rva: site,
                    value: method,
                });
            }
            Ok(0x444)
        } else {
            Ok(0x555)
        }
    }
}

#[test]
fn pair_reloads_the_second_table_and_propagates_errors() {
    for fail_first in [false, true] {
        let mut heap = Heap::default();
        heap.blocks.insert(OBJECT, vec![0; 8]);
        heap.blocks.insert(0x6100, vec![0, 0x111]);
        heap.blocks.insert(0x6200, vec![0, 0x222]);
        heap.blocks.insert(0x6300, vec![0, 0x333]);
        heap.try_store_u32(OBJECT + 4, 0x6100).unwrap();
        heap.try_store_u32(OBJECT + 0x18, 0x6200).unwrap();
        let mut stack = X87Stack::EMPTY;
        let before = stack;
        let mut host = Calls {
            calls: Vec::new(),
            fail_first,
        };
        let result = reset_pair_e5b0(&mut heap, &mut stack, OBJECT, IMAGE, &mut host);
        assert_ne!(stack, before);
        if fail_first {
            assert_eq!(
                result,
                Err(LogError::Unported {
                    rva: 0xe5b9,
                    value: 0x111
                })
            );
            assert_eq!(host.calls, [(OBJECT + 4, 0x111, 0x6100, 0xe5b9)]);
        } else {
            assert_eq!(result, Ok(0x555));
            assert_eq!(
                host.calls,
                [
                    (OBJECT + 4, 0x111, 0x6100, 0xe5b9),
                    (OBJECT + 0x18, 0x333, 0x444, 0xe5c3),
                ]
            );
        }
    }
}

#[test]
#[ignore = "requires x86 GOG Behavior.dll and the standalone oracle"]
fn generated_vector_helpers_match_original() {
    use crate::{oracle, property};
    use proptest::prelude::*;
    use std::{path::PathBuf, process::Command};

    let exe =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/oracle/behavior_vector.exe");
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    property::compare(
        "Behavior.dll RVA 0x20230/0xe5b0",
        property::seed(0x20230),
        256,
        (
            0_u32..2,
            prop_oneof![Just(0), Just(1), Just(31), Just(32), 0_u32..=32],
            any::<u32>(),
            any::<u32>(),
            0_u32..2,
            0_u32..2,
        ),
        |(op, offset, seed, eax, first, second)| packet([op, offset, seed, eax, first, second]),
        |inputs| {
            let mut command = Command::new(&exe);
            command.arg(root.join("Behavior.dll"));
            oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
        },
        run,
    );
}
