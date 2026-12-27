use super::*;
use std::collections::VecDeque;

const SHADE: u32 = 0x1000_0000;
const OTHER_SHADE: u32 = 0x1100_0000;
const VIEW: u32 = 0x2000_0000;
const TABLE: u32 = 0x3000_0000;
const OTHER_TABLE: u32 = 0x4000_0000;
const METHOD: u32 = 0x1111_2222;
const OTHER_METHOD: u32 = 0x3333_4444;
const WORD_4: u32 = 0xabcd_1234;
const WORD_5: u32 = 0x7654_3210;

enum Step {
    Report(Result<(), &'static str>),
    Query {
        method: u32,
        iid: u32,
        out: u32,
        result: Result<u32, &'static str>,
        writes: Vec<(u32, u32)>,
        count: Option<u32>,
    },
}

struct Fixture {
    heap: Heap,
    globals: ShadeGlobals,
    steps: VecDeque<Step>,
}

impl Fixture {
    fn new(steps: Vec<Step>) -> Self {
        let mut heap = Heap::default();
        heap.blocks.insert(SHADE, vec![0xa5a5_a5a5; 0xd20 / 4]);
        heap.blocks.insert(VIEW, vec![TABLE]);
        heap.blocks.insert(TABLE, vec![METHOD]);
        heap.blocks.insert(OTHER_TABLE, vec![OTHER_METHOD]);
        heap.set_word(SHADE + 0xccc, 0, 0);
        Self {
            heap,
            globals: ShadeGlobals {
                mesh_render_count_71f98: u32::MAX,
                ..ShadeGlobals::default()
            },
            steps: steps.into(),
        }
    }

    fn run(&mut self) -> Result<u32, StartMeshError<&'static str>> {
        self.run_at(SHADE)
    }

    fn run_at(&mut self, shade: u32) -> Result<u32, StartMeshError<&'static str>> {
        start_mesh_28980(self, shade, 0xf000_0002, VIEW, WORD_4, WORD_5, 0xf000_0006)
    }
}

fn query(iid: u32, result: Result<u32, &'static str>, writes: Vec<(u32, u32)>) -> Step {
    query_at(SHADE, iid, result, writes)
}

fn query_at(
    shade: u32,
    iid: u32,
    result: Result<u32, &'static str>,
    writes: Vec<(u32, u32)>,
) -> Step {
    Step::Query {
        method: METHOD,
        iid,
        out: shade + if iid == 1 { 0xcac } else { 0xcb4 },
        result,
        writes,
        count: None,
    }
}

impl StartMeshHost for Fixture {
    type Error = &'static str;

    fn heap(&mut self) -> &mut Heap {
        &mut self.heap
    }

    fn globals(&mut self) -> &mut ShadeGlobals {
        &mut self.globals
    }

    fn report(&mut self, module: u32, method: u32, message: u32) -> Result<(), Self::Error> {
        assert_eq!(
            (module, method, message),
            (0x1006_a3fc, 0x1006_c0b0, 0x1006_ac4c)
        );
        match self.steps.pop_front().expect("unexpected report") {
            Step::Report(result) => result,
            _ => panic!("unexpected report"),
        }
    }

    fn query(
        &mut self,
        receiver: u32,
        method: u32,
        iid: u32,
        out: u32,
    ) -> Result<u32, Self::Error> {
        assert_eq!(receiver, VIEW);
        match self.steps.pop_front().expect("unexpected query") {
            Step::Query {
                method: expected_method,
                iid: expected_iid,
                out: expected_out,
                result,
                writes,
                count,
            } => {
                assert_eq!(
                    (method, iid, out),
                    (expected_method, expected_iid, expected_out)
                );
                let shade = out.wrapping_sub(if iid == 1 { 0xcac } else { 0xcb4 });
                assert_eq!(self.heap.word(shade + 0xccc, 0), 1);
                assert_eq!(self.heap.word(shade + 0xcb0, 0), VIEW);
                if iid == 0x20 {
                    assert_eq!(self.heap.word(shade + 0xcb8, 0), WORD_4);
                    assert_eq!(self.heap.word(shade + 0xcbc, 0), WORD_5);
                }
                for (address, value) in writes {
                    self.heap.set_word(address, value, 0);
                }
                if let Some(count) = count {
                    self.globals.mesh_render_count_71f98 = count;
                }
                result
            }
            _ => panic!("unexpected query"),
        }
    }
}

#[test]
fn both_query_results_control_only_their_live_output_words() {
    for first in [0, 1, u32::MAX] {
        for second in [0, 1, 0x8000_0000] {
            let mut host = Fixture::new(vec![
                query(1, Ok(first), vec![(SHADE + 0xcac, 0x1111_1111)]),
                query(0x20, Ok(second), vec![(SHADE + 0xcb4, 0x2222_2222)]),
            ]);
            let mut expected = host.heap.clone();
            for (offset, value) in [
                (0xccc, 1),
                (0xcb0, VIEW),
                (0xcac, if first == 0 { 0 } else { 0x1111_1111 }),
                (0xcb8, WORD_4),
                (0xcbc, WORD_5),
                (0xcb4, if second == 0 { 0 } else { 0x2222_2222 }),
            ] {
                expected.set_word(SHADE + offset, value, 0);
            }
            assert_eq!(host.run(), Ok(0));
            assert_eq!(host.globals.mesh_render_count_71f98, 0);
            assert_eq!(host.heap, expected);
            assert!(host.steps.is_empty());
        }
    }
}

#[test]
fn second_query_rereads_the_table_and_counter_after_callbacks() {
    let mut first = query(1, Ok(1), vec![(VIEW, OTHER_TABLE)]);
    if let Step::Query { count, .. } = &mut first {
        *count = Some(0x1234_5678);
    }
    let second = Step::Query {
        method: OTHER_METHOD,
        iid: 0x20,
        out: SHADE + 0xcb4,
        result: Ok(1),
        writes: vec![],
        count: Some(u32::MAX),
    };
    let mut host = Fixture::new(vec![first, second]);
    assert_eq!(host.run(), Ok(0));
    assert_eq!(host.globals.mesh_render_count_71f98, 0);
    assert_eq!(host.heap.word(VIEW, 0), OTHER_TABLE);
    // A successful query is allowed to leave the output unchanged.
    assert_eq!(host.heap.word(SHADE + 0xcac, 0), 0xa5a5_a5a5);
    assert_eq!(host.heap.word(SHADE + 0xcb4, 0), 0xa5a5_a5a5);
    assert!(host.steps.is_empty());
}

#[test]
fn successive_shades_share_the_counter_after_a_host_reset() {
    let mut host = Fixture::new(vec![query(1, Ok(1), vec![]), query(0x20, Ok(1), vec![])]);
    host.heap
        .blocks
        .insert(OTHER_SHADE, vec![0xa5a5_a5a5; 0xd20 / 4]);
    host.heap.set_word(OTHER_SHADE + 0xccc, 0, 0);
    host.globals.mesh_render_count_71f98 = 40;
    assert_eq!(host.run(), Ok(41));

    // The host owns the same cell cleared by native +0x28220 and +0x276d0.
    host.globals.mesh_render_count_71f98 = 0;
    for expected in [1, 2] {
        let shade = if expected == 1 { OTHER_SHADE } else { SHADE };
        if shade == SHADE {
            host.heap.set_word(SHADE + 0xccc, 0, 0);
        }
        host.steps = vec![
            query_at(shade, 1, Ok(1), vec![]),
            query_at(shade, 0x20, Ok(1), vec![]),
        ]
        .into();
        assert_eq!(host.run_at(shade), Ok(expected));
        // Native +0x2b96d reads this same cell.
        assert_eq!(host.globals.mesh_render_count_71f98, expected);
        assert!(host.steps.is_empty());
    }
}

#[test]
fn active_guard_reports_then_continues_or_preserves_state_on_failure() {
    let mut host = Fixture::new(vec![Step::Report(Err("report failed"))]);
    host.heap.set_word(SHADE + 0xccc, 0x8000_0000, 0);
    let before = host.heap.clone();
    assert_eq!(
        host.run(),
        Err(StartMeshError::Call {
            rva: 0x2899e,
            error: "report failed"
        })
    );
    assert_eq!(host.heap, before);
    assert_eq!(host.globals.mesh_render_count_71f98, u32::MAX);

    host.steps = vec![
        Step::Report(Ok(())),
        query(1, Ok(0), vec![]),
        query(0x20, Ok(0), vec![]),
    ]
    .into();
    assert_eq!(host.run(), Ok(0));
    assert_eq!(host.heap.word(SHADE + 0xccc, 0), 1);
    assert_eq!(host.heap.word(SHADE + 0xcac, 0), 0);
    assert_eq!(host.heap.word(SHADE + 0xcb4, 0), 0);
    assert!(host.steps.is_empty());
}

#[test]
fn failed_calls_and_unmapped_slots_leave_completed_stores() {
    for second in [false, true] {
        let mut steps = Vec::new();
        if second {
            steps.push(query(1, Ok(1), vec![(SHADE + 0xcac, 0x1234)]));
        }
        steps.push(query(
            if second { 0x20 } else { 1 },
            Err("call failed"),
            vec![],
        ));
        let mut host = Fixture::new(steps);
        assert_eq!(
            host.run(),
            Err(StartMeshError::Call {
                rva: if second { 0x289f1 } else { 0x289c5 },
                error: "call failed",
            })
        );
        assert_eq!(host.heap.word(SHADE + 0xccc, 0), 1);
        assert_eq!(host.heap.word(SHADE + 0xcb0, 0), VIEW);
        assert_eq!(
            host.heap.word(SHADE + 0xcb8, 0),
            if second { WORD_4 } else { 0xa5a5_a5a5 }
        );
        assert_eq!(host.globals.mesh_render_count_71f98, u32::MAX);
    }

    let mut host = Fixture::new(vec![]);
    host.heap.blocks.remove(&TABLE);
    assert_eq!(
        host.run(),
        Err(StartMeshError::Read {
            rva: 0x289c5,
            address: TABLE
        })
    );
    assert_eq!(host.heap.word(SHADE + 0xccc, 0), 1);
    assert_eq!(host.heap.word(SHADE + 0xcb0, 0), VIEW);
    assert_eq!(host.globals.mesh_render_count_71f98, u32::MAX);
}
