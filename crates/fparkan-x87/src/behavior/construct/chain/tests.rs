use super::*;
use crate::behavior::{construct::vector::VectorDispatch, log::LogError};

const IMAGE: u32 = 0x1000_0000;
const OBJECT: u32 = 0x5000;
const BLOCK: u32 = 0x7000;
const TEMP: u32 = 0x200000;
const FRAME_ARGUMENT: u32 = 0x210000;
const FRAME_STATE: u32 = FRAME_ARGUMENT + 0x2c;
const OBJECT_WORDS: usize = 0xc3c / 4;
const REQUEST: usize = 15 * 4;
const EXTENDED_REQUEST: usize = 20 * 4;
const REGION_REQUEST: usize = 25 * 4;
const RESPONSE: usize = (1 + 4 + 2 + OBJECT_WORDS + 2 + 1 + 36 + 4 * 576 + 6 + 66 + 2 + 20) * 4;

struct Memory {
    fail: u32,
    allocations: u32,
    events: Vec<[u32; 3]>,
    mark_outer: bool,
    corrupt_unwind: bool,
    observed: Option<[u32; 2]>,
}

fn observe_frame(heap: &mut Heap, memory: &mut Memory) {
    if memory.observed.is_none() {
        memory.observed = Some([heap.word(FRAME_ARGUMENT, 0), heap.word(FRAME_STATE, 0)]);
        if memory.mark_outer {
            heap.try_store_u32(OBJECT + 0x7c, 0x1234_5678).unwrap();
            heap.try_store_u32(FRAME_ARGUMENT, 0x9876_5432).unwrap();
            if memory.fail == 0 || memory.corrupt_unwind {
                heap.try_store_u32(FRAME_STATE, 0xabcd_ef00).unwrap();
            }
        }
    }
}

impl VectorDispatch for Memory {
    fn call(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        _: u32,
        method: u32,
        _: u32,
        site: u32,
    ) -> Result<u32, LogError> {
        observe_frame(heap, self);
        Err(LogError::Unported {
            rva: site,
            value: method,
        })
    }
}

impl VectorMemory for Memory {
    fn allocate(&mut self, heap: &mut Heap, _: &mut X87Stack, bytes: u32, site: u32) -> u32 {
        assert!(bytes <= 2304 && self.allocations < 4);
        observe_frame(heap, self);
        self.events.push([1, bytes, site]);
        let index = self.allocations;
        self.allocations += 1;
        if self.fail == index + 1 {
            0
        } else {
            BLOCK + index * 0x1000
        }
    }

    fn free(&mut self, _: &mut Heap, _: &mut X87Stack, address: u32, site: u32) {
        self.events.push([2, address, site]);
    }

    fn resize(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        _: u32,
        _: u32,
        _: u32,
        _: u32,
    ) -> Result<u32, LogError> {
        panic!("unexpected vector resize");
    }
}

fn fixture(words: &[u32], messages: &[u32]) -> Heap {
    let seed = words[1];
    let mut heap = Heap::default();
    heap.blocks.insert(
        OBJECT,
        (0..OBJECT_WORDS as u32)
            .map(|i| seed ^ i.wrapping_mul(0x9e37_79b9))
            .collect(),
    );
    heap.blocks.insert(TEMP, vec![0xa5a5_a5a5; 66]);
    heap.blocks
        .insert(FRAME_ARGUMENT - 8, vec![0xfeed_face; 23]);
    heap.blocks.insert(IMAGE + 0x66b88, words[3..8].to_vec());
    heap.blocks.insert(IMAGE + 0x5d0e0, words[8..10].to_vec());
    heap.blocks.insert(IMAGE + 0x66f2c, words[10..15].to_vec());
    if words.len() >= 20 {
        heap.blocks.insert(IMAGE + 0x66c48, words[15..20].to_vec());
    }
    if words.len() >= 25 {
        heap.blocks.insert(IMAGE + 0x66cb4, words[20..25].to_vec());
    }
    heap.blocks.insert(IMAGE + 0x59670, vec![0x447a_0000]);
    heap.blocks.insert(IMAGE + 0x5d2d4, messages.to_vec());
    heap.blocks.insert(
        IMAGE + 0x5968c,
        vec![IMAGE + 0x4ccea, IMAGE + 0xe620, IMAGE + 0xe5b0],
    );
    heap.blocks.insert(
        IMAGE + 0x59674,
        vec![IMAGE + 0xe5d0, IMAGE + 0x20230, IMAGE + 0xe7a0],
    );
    heap.blocks.insert(
        IMAGE + 0x59618,
        vec![IMAGE + 0xdf10, IMAGE + 0x20230, IMAGE + 0x101e0],
    );
    for i in 0_u32..4 {
        let bytes: Vec<_> = (0_u32..2304)
            .map(|j| seed.wrapping_add(i * 31).wrapping_add(j * 17) as u8)
            .collect();
        heap.blocks.insert(
            BLOCK + i * 0x1000,
            bytes
                .chunks_exact(4)
                .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
                .collect(),
        );
    }
    heap
}

fn execute(
    heap: &mut Heap,
    owner: u32,
    memory: &mut Memory,
    extended: bool,
) -> (Result<NextConstructor, VectorError>, X87Stack) {
    execute_stage(heap, owner, memory, u8::from(extended))
}

fn execute_stage(
    heap: &mut Heap,
    owner: u32,
    memory: &mut Memory,
    stage: u8,
) -> (Result<NextConstructor, VectorError>, X87Stack) {
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(0x3f80_0000);
    stack.fld_m32(0);
    let frame = ConstructorFrame {
        state: FRAME_STATE,
        argument_slot: FRAME_ARGUMENT,
    };
    let call = VectorCall {
        image: IMAGE,
        temporary: TEMP,
    };
    let result = match stage {
        0 => construct_through_owner_3600(heap, &mut stack, OBJECT, owner, frame, call, memory),
        1 => construct_through_embedded_3600(heap, &mut stack, OBJECT, owner, frame, call, memory),
        2 => construct_through_region_3600(heap, &mut stack, OBJECT, owner, frame, call, memory),
        3 => construct_through_clock_3600(heap, &mut stack, OBJECT, owner, frame, call, memory),
        _ => unreachable!(),
    };
    (result, stack)
}

fn memory(fail: u32, mark_outer: bool) -> Memory {
    Memory {
        fail,
        allocations: 0,
        events: Vec::new(),
        mark_outer,
        corrupt_unwind: false,
        observed: None,
    }
}

fn append(out: &mut Vec<u8>, words: &[u32]) {
    out.extend(words.iter().copied().flat_map(u32::to_le_bytes));
}

fn packet<const N: usize>(words: [u32; N]) -> Vec<u8> {
    let mut bytes: Vec<_> = words.into_iter().flat_map(u32::to_le_bytes).collect();
    bytes.resize(N * 4 + RESPONSE, 0);
    bytes
}

fn run(data: &mut [u8], messages: &[u32], stage: u8) -> u32 {
    let request = match stage {
        0 => REQUEST,
        1 => EXTENDED_REQUEST,
        2 | 3 => REGION_REQUEST,
        _ => unreachable!(),
    };
    let words: Vec<_> = data[..request]
        .chunks_exact(4)
        .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
        .collect();
    assert!(words[0] <= 4);
    let mut heap = fixture(&words, messages);
    let mut memory = memory(words[0], false);
    let (result, stack) = execute_stage(&mut heap, words[2], &mut memory, stage);
    let (value, boundary, record) = match result {
        Ok(next) => {
            assert_eq!(
                next.frame,
                ConstructorFrame {
                    state: FRAME_STATE,
                    argument_slot: FRAME_ARGUMENT
                }
            );
            (
                OBJECT,
                [
                    next.receiver - OBJECT,
                    heap.word(
                        next.frame
                            .argument_slot
                            .wrapping_sub(if stage == 3 { 4 } else { 0 }),
                        0,
                    ),
                    next.previous_result - OBJECT,
                    heap.word(next.frame.state, 0),
                ],
                [0; 6],
            )
        }
        Err(VectorError::Exception(record)) => (u32::MAX, [0; 4], record),
        Err(VectorError::Dispatch(error)) => panic!("unexpected dispatch error {error:?}"),
    };
    let mut output = Vec::with_capacity(RESPONSE);
    append(&mut output, &[value]);
    append(&mut output, &boundary);
    append(&mut output, &memory.observed.unwrap());
    append(&mut output, &heap.blocks[&OBJECT]);
    append(&mut output, &heap.blocks[&(IMAGE + 0x5d0e0)]);
    append(&mut output, &[memory.events.len() as u32]);
    for i in 0..12 {
        append(&mut output, memory.events.get(i).unwrap_or(&[0; 3]));
    }
    for i in 0..4 {
        append(&mut output, &heap.blocks[&(BLOCK + i * 0x1000)]);
    }
    append(&mut output, &record);
    if record == [0; 6] {
        append(&mut output, &[0; 66]);
    } else {
        append(&mut output, &heap.blocks[&TEMP]);
    }
    append(
        &mut output,
        &[u32::from(stack.status), u32::from(stack.tags)],
    );
    for register in stack.st {
        output.extend(register);
    }
    assert_eq!(output.len(), RESPONSE);
    if stage >= 2 {
        let saved = if value == OBJECT {
            heap.word(FRAME_ARGUMENT + 0x34, 0) - OBJECT
        } else {
            0
        };
        append(&mut output, &[saved]);
    }
    if stage == 3 {
        let second = if value == OBJECT {
            heap.word(FRAME_ARGUMENT, 0)
        } else {
            0
        };
        append(&mut output, &[second]);
    }
    data[request..].copy_from_slice(&output);
    0
}

#[test]
fn outer_cleanup_runs_only_after_a_native_exception() {
    let words = [0; 15];
    for fail in 0..=4 {
        let mut heap = fixture(&words, &[0; 32]);
        let mut memory = memory(fail, true);
        let (result, _) = execute(&mut heap, 0x1234, &mut memory, false);
        assert_eq!(memory.observed, Some([0, 0]));
        if fail == 0 {
            assert_eq!(
                result,
                Ok(NextConstructor {
                    receiver: OBJECT + 0x220,
                    previous_result: OBJECT + 0xb8,
                    frame: ConstructorFrame {
                        state: FRAME_STATE,
                        argument_slot: FRAME_ARGUMENT
                    },
                })
            );
            assert_eq!(heap.word(OBJECT + 0x7c, 0), 0x1234_5678);
            assert_eq!(heap.word(FRAME_ARGUMENT, 0), 0);
            assert_eq!(heap.word(FRAME_STATE, 0), 0xabcd_ef01);
        } else {
            assert!(matches!(result, Err(VectorError::Exception(_))));
            assert_eq!(heap.word(OBJECT + 0x7c, 0), IMAGE + 0x5943c);
            assert_eq!(heap.word(FRAME_ARGUMENT, 0), 0x9876_5432);
            assert_eq!(heap.word(FRAME_STATE, 0), 0);
        }
    }
    let mut heap = fixture(&words, &[0; 32]);
    heap.try_store_u32(IMAGE + 0x59694, 0x1111).unwrap();
    let mut memory = memory(0, true);
    let (result, _) = execute(&mut heap, 0, &mut memory, false);
    assert_eq!(
        result,
        Err(VectorError::Dispatch(LogError::Unported {
            rva: 0x206c9,
            value: 0x1111
        }))
    );
    assert_eq!(heap.word(OBJECT + 0x7c, 0), 0x1234_5678);
    assert_eq!(memory.observed, Some([0, 0]));
    assert_eq!(heap.word(FRAME_ARGUMENT, 0), 0x9876_5432);
    assert_eq!(heap.word(FRAME_STATE, 0), 0xabcd_ef00);
}

#[test]
fn unknown_outer_unwind_state_stops_before_cleanup() {
    let mut heap = fixture(&[0; 15], &[0; 32]);
    let mut memory = memory(1, true);
    memory.corrupt_unwind = true;
    let (result, _) = execute(&mut heap, 0, &mut memory, false);
    assert_eq!(
        result,
        Err(VectorError::Dispatch(LogError::Unported {
            rva: 0x57635,
            value: 0xabcd_ef00,
        }))
    );
    assert_eq!(heap.word(OBJECT + 0x7c, 0), 0x1234_5678);
    assert_eq!(heap.word(FRAME_STATE, 0), 0xabcd_ef00);
}

#[test]
fn embedded_constructor_advances_the_live_frame_only_after_success() {
    for fail in 0..=4 {
        let mut words = [0; 20];
        words[1] = 0xa5a5_5a5a;
        words[15..20].copy_from_slice(&[1, 2, 3, 4, 5]);
        let mut heap = fixture(&words, &[0; 32]);
        let old = heap.word(OBJECT + 0x220, 0);
        let mut memory = memory(fail, true);
        let (result, _) = execute(&mut heap, 0, &mut memory, true);
        assert_eq!(memory.observed, Some([0, 0]));
        if fail == 0 {
            assert_eq!(
                result,
                Ok(NextConstructor {
                    receiver: OBJECT + 0x35c,
                    previous_result: OBJECT + 0x220,
                    frame: ConstructorFrame {
                        state: FRAME_STATE,
                        argument_slot: FRAME_ARGUMENT
                    },
                })
            );
            assert_eq!(heap.word(FRAME_ARGUMENT, 0), 0);
            assert_eq!(heap.word(FRAME_STATE, 0), 0xabcd_ef02);
            assert_eq!(heap.word(OBJECT + 0x220, 0), IMAGE + 0x5987c);
            assert_eq!(heap.word(OBJECT + 0x244, 0), 0);
        } else {
            assert!(matches!(result, Err(VectorError::Exception(_))));
            assert_eq!(heap.word(FRAME_ARGUMENT, 0), 0x9876_5432);
            assert_eq!(heap.word(FRAME_STATE, 0), 0);
            assert_eq!(heap.word(OBJECT + 0x220, 0), old);
        }
    }
    let mut heap = fixture(&[0; 20], &[0; 32]);
    let old = heap.word(OBJECT + 0x220, 0);
    heap.try_store_u32(IMAGE + 0x59694, 0x1111).unwrap();
    let mut memory = memory(0, true);
    let (result, _) = execute(&mut heap, 0, &mut memory, true);
    assert_eq!(
        result,
        Err(VectorError::Dispatch(LogError::Unported {
            rva: 0x206c9,
            value: 0x1111,
        }))
    );
    assert_eq!(heap.word(OBJECT + 0x220, 0), old);
    assert_eq!(heap.word(FRAME_ARGUMENT, 0), 0x9876_5432);
    assert_eq!(heap.word(FRAME_STATE, 0), 0xabcd_ef00);
}

#[test]
fn region_constructor_advances_the_same_owner_and_preserves_frame_order() {
    for fail in 0..=4 {
        let mut words = [0; 25];
        words[1] = 0x9abc_def0;
        words[15..20].copy_from_slice(&[1, 2, 3, 4, 5]);
        words[20..25].copy_from_slice(&[11, 22, 33, 44, 55]);
        let mut heap = fixture(&words, &[0; 32]);
        let old = heap.word(OBJECT + 0x35c, 0);
        let mut memory = memory(fail, true);
        let (result, _) = execute_stage(&mut heap, 0, &mut memory, 2);
        if fail == 0 {
            assert_eq!(
                result,
                Ok(NextConstructor {
                    receiver: OBJECT + 0x3d4,
                    previous_result: OBJECT + 0x35c,
                    frame: ConstructorFrame {
                        state: FRAME_STATE,
                        argument_slot: FRAME_ARGUMENT
                    },
                })
            );
            assert_eq!(heap.word(FRAME_ARGUMENT, 0), IMAGE + 0x66b88);
            assert_eq!(heap.word(FRAME_ARGUMENT + 0x34, 0), OBJECT + 0x3d0);
            assert_eq!(heap.word(FRAME_STATE, 0), 0xabcd_ef03);
            assert_eq!(heap.word(OBJECT + 0x35c, 0), IMAGE + 0x5956c);
            for (offset, value) in [
                (4, 11),
                (8, 22),
                (0xc, 33),
                (0x10, 44),
                (0x14, 55),
                (0x24, 0),
            ] {
                assert_eq!(heap.word(OBJECT + 0x35c + offset, 0), value);
            }
            let bytes = heap.word(OBJECT + 0x35c + 0x44, 0);
            assert_eq!(bytes, 0x000f_001f);
            let untouched = 0x9abc_def0 ^ ((0x35c + 0x64) / 4u32).wrapping_mul(0x9e37_79b9);
            assert_eq!(heap.word(OBJECT + 0x35c + 0x64, 0), untouched);
        } else {
            assert!(matches!(result, Err(VectorError::Exception(_))));
            assert_eq!(heap.word(OBJECT + 0x35c, 0), old);
            assert_eq!(heap.word(FRAME_ARGUMENT + 0x34, 0), 0xfeed_face);
            assert_eq!(heap.word(FRAME_STATE, 0), 0);
        }
    }
}

#[test]
fn clock_constructor_uses_the_same_owner_and_x87_stack() {
    for fail in 0..=4 {
        let mut words = [0; 25];
        words[0] = fail;
        words[1] = 0x9abc_def0;
        words[3..8].copy_from_slice(&[11, 22, 33, 44, 55]);
        let mut heap = fixture(&words, &[0; 32]);
        let mut memory = memory(fail, true);
        let (result, _) = execute_stage(&mut heap, 0, &mut memory, 3);
        if fail == 0 {
            assert_eq!(
                result,
                Ok(NextConstructor {
                    receiver: OBJECT + 0x404,
                    previous_result: OBJECT + 0x3f8,
                    frame: ConstructorFrame {
                        state: FRAME_STATE,
                        argument_slot: FRAME_ARGUMENT
                    },
                })
            );
            assert_eq!(heap.word(FRAME_ARGUMENT - 4, 0), 0x3dcc_cccd);
            assert_eq!(heap.word(FRAME_ARGUMENT, 0), 0x3dcc_cccd);
            assert_eq!(heap.word(FRAME_ARGUMENT - 8, 0), 0xfeed_face);
            assert_eq!(heap.word(FRAME_ARGUMENT + 0x34, 0), OBJECT + 0x3d0);
            assert_eq!(heap.word(FRAME_STATE, 0), 0xabcd_ef03);
            for (offset, value) in [
                (0, 11),
                (4, 22),
                (8, 33),
                (0xc, 44),
                (0x10, 55),
                (0x14, 0),
                (0x18, 0),
                (0x1c, 0),
                (0x20, 0),
                (0x24, 0),
                (0x28, 0x0001_0001),
                (0x2c, 0),
            ] {
                assert_eq!(heap.word(OBJECT + 0x3d4 + offset, 0), value);
            }
            assert_eq!(heap.word(IMAGE + 0x5d0e0, 0), 100);
        } else {
            assert!(matches!(result, Err(VectorError::Exception(_))));
            assert_eq!(heap.word(FRAME_ARGUMENT - 8, 0), 0xfeed_face);
            assert_eq!(heap.word(FRAME_STATE, 0), 0);
        }
    }
}

#[test]
#[ignore = "requires x86 GOG Behavior.dll and the standalone oracle"]
fn generated_clock_chain_matches_original() {
    use crate::{oracle, property};
    use proptest::prelude::*;
    use std::{path::PathBuf, process::Command};

    let exe = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/oracle/behavior_construct_chain.exe");
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let dll = root.join("Behavior.dll");
    let messages = image_messages(&dll);
    property::compare(
        "Behavior.dll RVA 0x3600/0xda90/0xdf60",
        property::seed(0xdf60),
        256,
        (
            0_u32..=4,
            any::<u32>(),
            any::<u32>(),
            any::<[u32; 5]>(),
            any::<[u32; 2]>(),
            any::<[u32; 5]>(),
            any::<[u32; 5]>(),
            any::<[u32; 5]>(),
        ),
        |(fail, seed, owner, prefix, scratch, nested, embedded, region)| {
            let mut words = [0; 25];
            words[..3].copy_from_slice(&[fail, seed, owner]);
            words[3..8].copy_from_slice(&prefix);
            words[8..10].copy_from_slice(&scratch);
            words[10..15].copy_from_slice(&nested);
            words[15..20].copy_from_slice(&embedded);
            words[20..25].copy_from_slice(&region);
            let mut packet = packet(words);
            packet.extend([0; 8]);
            packet
        },
        |inputs| {
            let mut command = Command::new(&exe);
            command.arg(&dll).arg("--clock");
            oracle::standalone_results(command, REGION_REQUEST, RESPONSE + 8, inputs)
        },
        |data| run(data, &messages, 3),
    );
}

#[test]
#[ignore = "requires x86 GOG Behavior.dll and the standalone oracle"]
fn generated_region_chain_matches_original() {
    use crate::{oracle, property};
    use proptest::prelude::*;
    use std::{path::PathBuf, process::Command};

    let exe = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/oracle/behavior_construct_chain.exe");
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let dll = root.join("Behavior.dll");
    let messages = image_messages(&dll);
    property::compare(
        "Behavior.dll RVA 0x3600/0x23e80/0x260f0",
        property::seed(0x23e80),
        256,
        (
            0_u32..=4,
            any::<u32>(),
            any::<u32>(),
            any::<[u32; 5]>(),
            any::<[u32; 2]>(),
            any::<[u32; 5]>(),
            any::<[u32; 5]>(),
            any::<[u32; 5]>(),
        ),
        |(fail, seed, owner, prefix, scratch, nested, embedded, region)| {
            let mut words = [0; 25];
            words[..3].copy_from_slice(&[fail, seed, owner]);
            words[3..8].copy_from_slice(&prefix);
            words[8..10].copy_from_slice(&scratch);
            words[10..15].copy_from_slice(&nested);
            words[15..20].copy_from_slice(&embedded);
            words[20..25].copy_from_slice(&region);
            let mut packet = packet(words);
            packet.extend([0; 4]);
            packet
        },
        |inputs| {
            let mut command = Command::new(&exe);
            command.arg(&dll).arg("--region");
            oracle::standalone_results(command, REGION_REQUEST, RESPONSE + 4, inputs)
        },
        |data| run(data, &messages, 2),
    );
}

#[test]
fn owner_table_reset_preserves_eax() {
    let mut heap = fixture(&[0; 15], &[0; 32]);
    for eax in [0, 1, 0xdead_beef, u32::MAX] {
        assert_eq!(
            reset_owner_vtable_eb50(&mut heap, OBJECT + 0x7c, IMAGE, eax),
            eax
        );
        assert_eq!(heap.word(OBJECT + 0x7c, 0), IMAGE + 0x5943c);
    }
}

#[test]
#[ignore = "requires x86 GOG Behavior.dll and the standalone oracle"]
fn generated_owner_table_reset_matches_original() {
    use crate::{oracle, property};
    use proptest::prelude::*;
    use std::{path::PathBuf, process::Command};

    const REQUEST: usize = 8;
    const RESPONSE: usize = 16;
    let exe = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/oracle/behavior_construct_chain.exe");
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    property::compare(
        "Behavior.dll RVA 0xeb50",
        property::seed(0xeb50),
        256,
        (any::<u32>(), any::<u32>()),
        |(eax, seed)| {
            let mut packet: Vec<_> = [eax, seed].into_iter().flat_map(u32::to_le_bytes).collect();
            packet.resize(REQUEST + RESPONSE, 0);
            packet
        },
        |inputs| {
            let mut command = Command::new(&exe);
            command.arg(root.join("Behavior.dll")).arg("--reset");
            oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
        },
        |data| {
            let eax = u32::from_le_bytes(data[0..4].try_into().unwrap());
            let seed = u32::from_le_bytes(data[4..8].try_into().unwrap());
            let mut heap = Heap::default();
            heap.blocks
                .insert(OBJECT, vec![seed, !seed, seed ^ 0x9e37_79b9]);
            let result = reset_owner_vtable_eb50(&mut heap, OBJECT + 4, IMAGE, eax);
            let mut output = Vec::with_capacity(RESPONSE);
            append(&mut output, &[result]);
            append(&mut output, &heap.blocks[&OBJECT]);
            data[REQUEST..].copy_from_slice(&output);
            0
        },
    );
}

fn image_messages(path: &std::path::Path) -> Vec<u32> {
    let bytes = std::fs::read(path).unwrap();
    let u16_at = |o: usize| u16::from_le_bytes(bytes[o..o + 2].try_into().unwrap()) as usize;
    let u32_at = |o: usize| u32::from_le_bytes(bytes[o..o + 4].try_into().unwrap()) as usize;
    let pe = u32_at(0x3c);
    let sections = pe + 24 + u16_at(pe + 20);
    for i in 0..u16_at(pe + 6) {
        let section = sections + i * 40;
        let rva = u32_at(section + 12);
        let size = u32_at(section + 16);
        if rva <= 0x5d2d4 && 0x5d2d4 + 128 <= rva + size {
            let start = u32_at(section + 20) + 0x5d2d4 - rva;
            return bytes[start..start + 128]
                .chunks_exact(4)
                .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
                .collect();
        }
    }
    panic!("Behavior.dll message section not found");
}

#[test]
#[ignore = "requires x86 GOG Behavior.dll and the standalone oracle"]
fn generated_chain_matches_original() {
    use crate::{oracle, property};
    use proptest::prelude::*;
    use std::{path::PathBuf, process::Command};

    let exe = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/oracle/behavior_construct_chain.exe");
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let dll = root.join("Behavior.dll");
    let messages = image_messages(&dll);
    property::compare(
        "Behavior.dll RVA 0x3600/0x36290",
        property::seed(0x3600),
        256,
        (
            0_u32..=4,
            any::<u32>(),
            any::<u32>(),
            any::<[u32; 5]>(),
            any::<[u32; 2]>(),
            any::<[u32; 5]>(),
        ),
        |(fail, seed, owner, prefix, scratch, nested)| {
            let mut words = [0; 15];
            words[..3].copy_from_slice(&[fail, seed, owner]);
            words[3..8].copy_from_slice(&prefix);
            words[8..10].copy_from_slice(&scratch);
            words[10..15].copy_from_slice(&nested);
            packet(words)
        },
        |inputs| {
            let mut command = Command::new(&exe);
            command.arg(&dll);
            oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
        },
        |data| run(data, &messages, 0),
    );
}

#[test]
#[ignore = "requires x86 GOG Behavior.dll and the standalone oracle"]
fn generated_extended_chain_matches_original() {
    use crate::{oracle, property};
    use proptest::prelude::*;
    use std::{path::PathBuf, process::Command};

    let exe = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/oracle/behavior_construct_chain.exe");
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let dll = root.join("Behavior.dll");
    let messages = image_messages(&dll);
    property::compare(
        "Behavior.dll RVA 0x3600/0x1f290",
        property::seed(0x1f290),
        256,
        (
            0_u32..=4,
            any::<u32>(),
            any::<u32>(),
            any::<[u32; 5]>(),
            any::<[u32; 2]>(),
            any::<[u32; 5]>(),
            any::<[u32; 5]>(),
        ),
        |(fail, seed, owner, prefix, scratch, nested, embedded)| {
            let mut words = [0; 20];
            words[..3].copy_from_slice(&[fail, seed, owner]);
            words[3..8].copy_from_slice(&prefix);
            words[8..10].copy_from_slice(&scratch);
            words[10..15].copy_from_slice(&nested);
            words[15..20].copy_from_slice(&embedded);
            packet(words)
        },
        |inputs| {
            let mut command = Command::new(&exe);
            command.arg(&dll).arg("--extended");
            oracle::standalone_results(command, EXTENDED_REQUEST, RESPONSE, inputs)
        },
        |data| run(data, &messages, 1),
    );
}
