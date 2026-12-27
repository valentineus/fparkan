use super::*;
use std::collections::VecDeque;

const LAND: u32 = 0x1000_0000;
const LIST: u32 = 0x2000_0000;
const OTHER_LIST: u32 = 0x2100_0000;
const A: u32 = 0x3000_0000;
const B: u32 = 0x3100_0000;
const C: u32 = 0x3200_0000;
const SELECTED: u32 = 0x3300_0000;
const ARG: u32 = 0x1234_5678;
const FLAGS: u32 = 0x8000_0002;
const LAST: u32 = 0x8765_4321;

enum Step {
    Query {
        item: u32,
        before: u32,
        output: Option<u32>,
        result: Result<u32, LightError>,
    },
    Prepass {
        item: u32,
        result: Result<u32, LightError>,
        writes: Vec<(u32, u32)>,
    },
}

struct Fixture {
    heap: Heap,
    steps: VecDeque<Step>,
}

impl Fixture {
    fn new(count: u32, steps: Vec<Step>) -> Self {
        let mut heap = Heap::default();
        heap.blocks.insert(LAND, vec![0xa5a5_a5a5; 0x7b60 / 4]);
        for (base, table) in [(A, 0x1010), (B, 0x2020), (C, 0x3030), (SELECTED, 0x4040)] {
            heap.blocks.insert(base, vec![table]);
            let mut slots = vec![0; 0x30 / 4];
            slots[0] = table + 0x10000;
            slots[0x2c / 4] = table + 0x20000;
            heap.blocks.insert(table, slots);
        }
        heap.blocks.insert(LIST, vec![A, B, C]);
        heap.blocks.insert(OTHER_LIST, vec![C, C, B]);
        heap.set_word(LAND + 0x7ae8, 0, 0);
        heap.set_word(LAND + 0x7a3c, LIST, 0);
        heap.set_word(LAND + 0x7a40, count, 0);
        Self {
            heap,
            steps: steps.into(),
        }
    }
}

impl FrameHost for Fixture {
    fn heap(&mut self) -> &mut Heap {
        &mut self.heap
    }

    fn query(
        &mut self,
        item: u32,
        method: u32,
        iid: u32,
        out: &mut u32,
    ) -> Result<u32, LightError> {
        assert_eq!(iid, 0x18);
        let table = self.heap.word(item, 0);
        assert_eq!(method, self.heap.word(table, 0));
        match self.steps.pop_front().expect("unexpected query") {
            Step::Query {
                item: expected,
                before,
                output,
                result,
            } => {
                assert_eq!((item, *out), (expected, before));
                if let Some(value) = output {
                    *out = value;
                }
                result
            }
            _ => panic!("unexpected query"),
        }
    }

    fn prepass(
        &mut self,
        item: u32,
        method: u32,
        argument: u32,
        flags: u32,
        last: u32,
    ) -> Result<u32, LightError> {
        let table = self.heap.word(item, 0);
        assert_eq!(method, self.heap.word(table + 0x2c, 0));
        assert_eq!((argument, flags, last), (ARG, FLAGS, LAST));
        match self.steps.pop_front().expect("unexpected prepass") {
            Step::Prepass {
                item: expected,
                result,
                writes,
            } => {
                assert_eq!(item, expected);
                for (address, value) in writes {
                    self.heap.set_word(address, value, 0);
                }
                result
            }
            _ => panic!("unexpected prepass"),
        }
    }
}

#[test]
fn active_guard_returns_raw_eax_without_touching_memory_or_scratch() {
    for guard in [1, 0x8000_0000, u32::MAX] {
        let mut host = Fixture::new(3, vec![]);
        host.heap.set_word(LAND + 0x7ae8, guard, 0);
        let before = host.heap.clone();
        let mut out = 0xfeed_beef;
        assert_eq!(
            prepare_16620(&mut host, LAND + 4, ARG, FLAGS, LAST, &mut out),
            Ok(FramePrepared::AlreadyActive(guard))
        );
        assert_eq!(host.heap, before);
        assert_eq!(out, 0xfeed_beef);
    }
}

#[test]
fn bypasses_preserve_unread_list_and_saved_flag_words() {
    for (count, flags) in [
        (3, 0x40),
        (3, 0x49),
        (0, 0),
        (0x8000_0000, 1),
        (u32::MAX, 8),
    ] {
        let mut host = Fixture::new(count, vec![]);
        host.heap.set_word(LAND + 0x7a3c, 0, 0);
        let mut expected = host.heap.clone();
        expected.set_word(LAND + 0x7ae8, 1, 0);
        expected.set_word(LAND + 0x7b50, 0, 0);
        let mut out = 0xface_cafe;
        assert_eq!(
            prepare_11340(&mut host, LAND, ARG, flags, LAST, &mut out),
            Ok(FramePrepared::Select {
                flag_40: flags & 0x40,
                clear_9: u32::from(flags & 9 == 0)
            })
        );
        assert_eq!(host.heap, expected);
        assert_eq!(out, 0xface_cafe);
    }
}

#[test]
fn query_scratch_and_live_list_count_follow_callback_changes() {
    let mut host = Fixture::new(
        2,
        vec![
            Step::Query {
                item: A,
                before: 0,
                output: Some(SELECTED),
                result: Ok(0),
            },
            Step::Query {
                item: B,
                before: SELECTED,
                output: None,
                result: Ok(7),
            },
            Step::Prepass {
                item: SELECTED,
                result: Ok(0),
                writes: vec![(LAND + 0x7a3c, OTHER_LIST), (LAND + 0x7a40, 4)],
            },
            Step::Query {
                item: B,
                before: SELECTED,
                output: Some(C),
                result: Ok(1),
            },
            Step::Prepass {
                item: C,
                result: Ok(u32::MAX),
                writes: vec![(LAND + 0x7a40, 3)],
            },
        ],
    );
    let mut out = 0;
    assert_eq!(
        prepare_11340(&mut host, LAND, ARG, FLAGS, LAST, &mut out),
        Ok(FramePrepared::Select {
            flag_40: 0,
            clear_9: 1
        })
    );
    assert!(host.steps.is_empty());
    assert_eq!(out, C);
    assert_eq!(host.heap.word(LAND + 0x7ae8, 0), 1);
    assert_eq!(host.heap.word(LAND + 0x7b50, 0), 0);
}

#[test]
fn failed_calls_leave_guard_and_skip_later_stores() {
    let error = LightError::MissingBinding {
        rva: 0x113ba,
        receiver: SELECTED,
        slot: 0x2c,
    };
    for fail_query in [false, true] {
        let query = Step::Query {
            item: A,
            before: 0,
            output: Some(SELECTED),
            result: if fail_query {
                Err(error.clone())
            } else {
                Ok(1)
            },
        };
        let mut steps = vec![query];
        if !fail_query {
            steps.push(Step::Prepass {
                item: SELECTED,
                result: Err(error.clone()),
                writes: vec![],
            });
        }
        let mut host = Fixture::new(2, steps);
        let before = host.heap.word(LAND + 0x7b50, 0);
        let mut out = 0;
        assert_eq!(
            prepare_11340(&mut host, LAND, ARG, FLAGS, LAST, &mut out),
            Err(error.clone())
        );
        assert_eq!(host.heap.word(LAND + 0x7ae8, 0), 1);
        assert_eq!(host.heap.word(LAND + 0x7b50, 0), before);
        assert_eq!(out, SELECTED);
        assert!(host.steps.is_empty());
    }
}

#[test]
fn successful_query_reads_the_live_scratch_pointer_only_on_success() {
    let mut host = Fixture::new(
        1,
        vec![Step::Query {
            item: A,
            before: 0,
            output: Some(0),
            result: Ok(1),
        }],
    );
    let mut out = 0;
    assert_eq!(
        prepare_11340(&mut host, LAND, ARG, FLAGS, LAST, &mut out),
        Err(LightError::Read {
            rva: 0x113b6,
            address: 0
        })
    );
    assert_eq!(host.heap.word(LAND + 0x7ae8, 0), 1);
    assert_eq!(host.heap.word(LAND + 0x7b50, 0), 0xa5a5_a5a5);
}

#[test]
fn missing_virtual_slots_fault_at_their_call_instructions() {
    let mut host = Fixture::new(1, vec![]);
    host.heap.blocks.remove(&0x1010);
    let mut expected = host.heap.clone();
    expected.set_word(LAND + 0x7ae8, 1, 0);
    let mut out = 0xfeed_beef;
    assert_eq!(
        prepare_11340(&mut host, LAND, ARG, FLAGS, LAST, &mut out),
        Err(LightError::Read {
            rva: 0x113a3,
            address: 0x1010
        })
    );
    assert_eq!(host.heap, expected);
    assert_eq!(out, 0xfeed_beef);

    let mut host = Fixture::new(
        1,
        vec![Step::Query {
            item: A,
            before: out,
            output: Some(SELECTED),
            result: Ok(1),
        }],
    );
    host.heap.blocks.remove(&0x4040);
    let mut expected = host.heap.clone();
    expected.set_word(LAND + 0x7ae8, 1, 0);
    assert_eq!(
        prepare_11340(&mut host, LAND, ARG, FLAGS, LAST, &mut out),
        Err(LightError::Read {
            rva: 0x113ba,
            address: 0x406c
        })
    );
    assert_eq!(host.heap, expected);
    assert_eq!(out, SELECTED);
    assert!(host.steps.is_empty());
}
