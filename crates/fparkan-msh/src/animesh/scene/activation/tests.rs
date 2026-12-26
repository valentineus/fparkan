use super::*;
use crate::{oracle, property};
use fparkan_x87::X87Stack;
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const REQUEST: usize = 232;
const RESPONSE: usize = 3400;
const SCENE: usize = 0x188;
const EVENT: usize = 120;
const ABSENT: u32 = u32::MAX;

#[derive(Clone, Debug)]
struct Case {
    slots: [u32; 11],
    source: u32,
    query_result: u32,
    query_write: u32,
    query_output: u32,
    query_slot: u32,
    query_receiver: u32,
    notify_at: u32,
    notify_slot: u32,
    notify_receiver: u32,
    results: [u32; 3],
    operands: [u32; 4],
    arithmetic: u32,
    calls: u32,
    payloads: [u32; 2],
    entry_eax: [u32; 2],
    cell: u32,
    stack: X87Stack,
    mxcsr: u32,
}

impl Case {
    fn new() -> Self {
        Self {
            slots: [0; 11],
            source: 0,
            query_result: 1,
            query_write: 1,
            query_output: 0x1234_5678,
            query_slot: ABSENT,
            query_receiver: 0,
            notify_at: 0,
            notify_slot: ABSENT,
            notify_receiver: 0,
            results: [0x1111_1111, 0x2222_2222, 0x3333_3333],
            operands: [0, 0x3f80_0000, 0xbf80_0000, 0x3fc0_0000],
            arithmetic: 0,
            calls: 1,
            payloads: [0, 1],
            entry_eax: [0x1234_5678, 0x8765_4321],
            cell: 0,
            stack: X87Stack::EMPTY,
            mxcsr: 0x1f80,
        }
    }
}

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn put_words(bytes: &mut [u8], at: usize, words: &[u32]) {
    for (i, &value) in words.iter().enumerate() {
        put(bytes, at + 4 * i, value);
    }
}

fn words<const N: usize>(bytes: &[u8], at: usize) -> [u32; N] {
    std::array::from_fn(|i| word(bytes, at + 4 * i))
}

fn put_fp(bytes: &mut [u8], at: usize, stack: &X87Stack, mxcsr: u32) {
    put_words(
        bytes,
        at,
        &[0x007f, stack.status.into(), stack.tags.into(), mxcsr],
    );
    bytes[at + 16..at + 96].copy_from_slice(stack.st.as_flattened());
}

fn read_fp(bytes: &[u8], at: usize) -> X87Stack {
    assert_eq!(word(bytes, at), 0x007f);
    X87Stack {
        status: word(bytes, at + 4).try_into().unwrap(),
        tags: word(bytes, at + 8).try_into().unwrap(),
        st: std::array::from_fn(|i| {
            bytes[at + 16 + i * 10..at + 26 + i * 10]
                .try_into()
                .unwrap()
        }),
    }
}

fn packet(case: &Case) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    put_words(&mut bytes, 0, &case.slots);
    put_words(
        &mut bytes,
        44,
        &[
            case.source,
            case.query_result,
            case.query_write,
            case.query_output,
            case.query_slot,
            case.query_receiver,
            case.notify_at,
            case.notify_slot,
            case.notify_receiver,
        ],
    );
    put_words(&mut bytes, 80, &case.results);
    put_words(&mut bytes, 92, &case.operands);
    put_words(&mut bytes, 108, &[case.arithmetic, case.calls]);
    put_words(&mut bytes, 116, &case.payloads);
    put_words(&mut bytes, 124, &case.entry_eax);
    put(&mut bytes, 132, case.cell);
    put_fp(&mut bytes, 136, &case.stack, case.mxcsr);
    bytes
}

fn decode(bytes: &[u8]) -> Case {
    Case {
        slots: words(bytes, 0),
        source: word(bytes, 44),
        query_result: word(bytes, 48),
        query_write: word(bytes, 52),
        query_output: word(bytes, 56),
        query_slot: word(bytes, 60),
        query_receiver: word(bytes, 64),
        notify_at: word(bytes, 68),
        notify_slot: word(bytes, 72),
        notify_receiver: word(bytes, 76),
        results: words(bytes, 80),
        operands: words(bytes, 92),
        arithmetic: word(bytes, 108),
        calls: word(bytes, 112),
        payloads: words(bytes, 116),
        entry_eax: words(bytes, 124),
        cell: word(bytes, 132),
        stack: read_fp(bytes, 136),
        mxcsr: word(bytes, 148),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Event {
    words: [u32; 6],
    stack: X87Stack,
    mxcsr: u32,
}

struct Host {
    case: Case,
    scene: [u8; SCENE],
    events: Vec<Event>,
    counts: [u32; 3],
    notifications: u32,
    reads: Vec<SceneActivationSlot>,
}

impl Host {
    fn new(case: Case) -> Self {
        let mut scene = [0xa5; SCENE];
        put(&mut scene, 0, 0);
        put(&mut scene, 0x138, case.source);
        for (slot, id) in SLOTS.into_iter().zip(case.slots) {
            put(&mut scene, slot as usize, id);
        }
        Self {
            case,
            scene,
            events: Vec::new(),
            counts: [0; 3],
            notifications: 0,
            reads: Vec::new(),
        }
    }

    fn event(&mut self, words: [u32; 5], arithmetic: &SceneArithmetic<'_>) {
        self.events.push(Event {
            words: [
                words[0],
                words[1],
                words[2],
                words[3],
                words[4],
                *arithmetic.cell,
            ],
            stack: *arithmetic.stack,
            mxcsr: *arithmetic.mxcsr,
        });
    }

    fn change_slot(&mut self, slot: u32, id: u32) {
        if slot != ABSENT {
            put(&mut self.scene, SLOTS[slot as usize] as usize, id);
        }
    }

    fn math(&self, id: u32, arithmetic: &mut SceneArithmetic<'_>) {
        if self.case.arithmetic == 0 {
            return;
        }
        arithmetic.stack.fld_m32(self.case.operands[id as usize]);
        arithmetic.stack.fadd_m32(0x3f80_0000);
        let result = arithmetic.stack.fstp_m32();
        *arithmetic.mxcsr ^= 0x20;
        *arithmetic.cell = arithmetic.cell.rotate_left(5) ^ result ^ id;
    }
}

impl SceneActivationHost for Host {
    type Receiver = u32;
    type Error = ();

    fn query_6(&mut self, arithmetic: &mut SceneArithmetic<'_>) -> Result<u32, ()> {
        let result = self.case.query_result;
        self.event([0, 0, 6, 0x138, result], arithmetic);
        if self.case.query_write != 0 {
            put(&mut self.scene, 0x138, self.case.query_output);
        }
        self.change_slot(self.case.query_slot, self.case.query_receiver);
        self.math(0, arithmetic);
        Ok(result)
    }

    fn slot(&mut self, slot: SceneActivationSlot) -> Option<u32> {
        self.reads.push(slot);
        match word(&self.scene, slot as usize) {
            0 => None,
            id => Some(id),
        }
    }

    fn activate_4(
        &mut self,
        id: u32,
        payload: u32,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<u32, ()> {
        let result = self.case.results[id as usize - 1];
        self.event([1, id, 4, payload, result], arithmetic);
        self.notifications += 1;
        self.counts[id as usize - 1] += 1;
        if self.notifications == self.case.notify_at {
            self.change_slot(self.case.notify_slot, self.case.notify_receiver);
        }
        self.math(id, arithmetic);
        Ok(result)
    }
}

fn rust_result(bytes: &mut [u8]) -> u32 {
    let case = decode(bytes);
    let mut stack = case.stack;
    let mut mxcsr = case.mxcsr;
    let mut cell = case.cell;
    let mut host = Host::new(case.clone());
    let mut arithmetic = SceneArithmetic {
        stack: &mut stack,
        mxcsr: &mut mxcsr,
        cell: &mut cell,
    };
    for index in 0..case.calls as usize {
        let eax = activate_scene_1a80(
            case.payloads[index],
            case.entry_eax[index],
            &mut host,
            &mut arithmetic,
        )
        .unwrap();
        put(bytes, REQUEST + index * 4, eax);
    }
    assert_eq!(host.reads.len(), case.calls as usize * SLOTS.len());
    put(bytes, REQUEST + 8, host.events.len() as u32);
    for (index, event) in host.events.iter().enumerate() {
        let at = REQUEST + 12 + index * EVENT;
        put_words(bytes, at, &event.words);
        put_fp(bytes, at + 24, &event.stack, event.mxcsr);
    }
    bytes[REQUEST + 2892..REQUEST + 2892 + SCENE].copy_from_slice(&host.scene);
    put_words(bytes, REQUEST + 3284, &host.counts);
    put_words(bytes, REQUEST + 3296, &[cell, 1]);
    put_fp(bytes, REQUEST + 3304, &stack, mxcsr);
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_ANIMESH_SCENE_ACTIVATION_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/animesh-scene-activation/animesh-scene-activation.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("AniMesh.dll"));
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

fn stack_seed(seed: u8) -> X87Stack {
    let mut stack = X87Stack::EMPTY;
    match seed {
        0 => {}
        1 => stack.fld_m32(0x3fc0_0000),
        2 => {
            stack.fld_m32(0x8000_0000);
            stack.fld_m32(0x7fc0_1234);
        }
        3 => {
            stack.fld_m32(1);
            stack.fcomp_m32(0);
            stack.fld_m32(0x3f80_0000);
        }
        _ => unreachable!(),
    }
    stack
}

fn fixed_cases() -> Vec<Case> {
    let mut cases = Vec::new();
    for payload in [0, 1, u32::MAX] {
        for slots in [[0; 11], [1; 11], [1, 2, 0, 3, 1, 0, 2, 3, 0, 2, 1]] {
            for arithmetic in [0, 1] {
                for seed in 0..4 {
                    let mut case = Case::new();
                    case.slots = slots;
                    case.payloads = [payload, 0];
                    case.arithmetic = arithmetic;
                    case.stack = stack_seed(seed);
                    case.mxcsr = 0x1fa2;
                    cases.push(case);
                }
            }
        }
    }
    for slot in 0..11 {
        for id in 0..=3 {
            for mutation in 0..3 {
                let mut case = Case::new();
                case.slots = [1, 0, 2, 0, 3, 0, 1, 0, 2, 0, 3];
                case.calls = 2;
                case.arithmetic = 1;
                case.stack = stack_seed(2);
                case.query_result = 0;
                case.query_write = id & 1;
                if mutation == 0 {
                    case.query_slot = slot;
                    case.query_receiver = id;
                } else {
                    case.notify_at = mutation;
                    case.notify_slot = slot;
                    case.notify_receiver = id;
                }
                cases.push(case);
            }
        }
    }
    cases
}

#[test]
fn reads_live_slots_in_order_and_keeps_eax_on_nulls() {
    let mut case = Case::new();
    case.slots[0] = 1;
    case.slots[1] = 2;
    case.query_slot = 0;
    case.query_receiver = 0;
    case.notify_at = 1;
    case.notify_slot = 10;
    case.notify_receiver = 3;
    let mut host = Host::new(case);
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut cell = 0;
    let mut arithmetic = SceneArithmetic {
        stack: &mut stack,
        mxcsr: &mut mxcsr,
        cell: &mut cell,
    };
    assert_eq!(
        activate_scene_1a80(0, 0xabcdef01, &mut host, &mut arithmetic),
        Ok(0x33333333)
    );
    assert_eq!(host.reads, SLOTS);
    assert_eq!(host.counts, [0, 1, 1]);
    assert_eq!(
        host.events
            .iter()
            .map(|event| event.words[1])
            .collect::<Vec<_>>(),
        [0, 2, 3]
    );
    let case = Case::new();
    let mut host = Host::new(case);
    assert_eq!(
        activate_scene_1a80(1, 0xabcdef01, &mut host, &mut arithmetic),
        Ok(0xabcdef01)
    );
    assert!(host.events.is_empty());
}

#[test]
fn host_failure_stops_before_later_slots() {
    struct Failing {
        reads: usize,
        query_fails: bool,
    }
    impl SceneActivationHost for Failing {
        type Receiver = u32;
        type Error = u32;
        fn query_6(&mut self, _: &mut SceneArithmetic<'_>) -> Result<u32, u32> {
            if self.query_fails {
                Err(6)
            } else {
                Ok(9)
            }
        }
        fn slot(&mut self, _: SceneActivationSlot) -> Option<u32> {
            self.reads += 1;
            Some(self.reads as u32)
        }
        fn activate_4(&mut self, id: u32, _: u32, _: &mut SceneArithmetic<'_>) -> Result<u32, u32> {
            if id == 2 {
                Err(4)
            } else {
                Ok(id)
            }
        }
    }
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut cell = 0;
    let mut arithmetic = SceneArithmetic {
        stack: &mut stack,
        mxcsr: &mut mxcsr,
        cell: &mut cell,
    };
    let mut host = Failing {
        reads: 0,
        query_fails: true,
    };
    assert_eq!(
        activate_scene_1a80(0, 0, &mut host, &mut arithmetic),
        Err(6)
    );
    assert_eq!(host.reads, 0);
    host.query_fails = false;
    assert_eq!(
        activate_scene_1a80(0, 0, &mut host, &mut arithmetic),
        Err(4)
    );
    assert_eq!(host.reads, 2);
}

#[test]
#[ignore = "requires the x86 AniMesh scene activation oracle and GOG DLLs"]
fn fixed_cases_match_original() {
    let inputs: Vec<_> = fixed_cases().iter().map(packet).collect();
    for (index, (input, (returned, expected))) in inputs.iter().zip(original(&inputs)).enumerate() {
        let mut actual = input.clone();
        assert_eq!(rust_result(&mut actual), returned);
        assert_eq!(actual, expected, "fixed case {index}");
    }
}

#[test]
#[ignore = "requires the x86 AniMesh scene activation oracle and GOG DLLs"]
fn generated_cases_match_original() {
    for seed in [property::seed(0x1a80), property::seed(0x1a81)] {
        let slot = prop_oneof![3 => Just(0u32), 3 => 1u32..=3];
        let mutation_slot =
            || prop_oneof![3 => Just(ABSENT), 2 => Just(0u32), 2 => Just(10u32), 3 => 0u32..11];
        let operand = prop_oneof![
            4 => prop::sample::select(vec![0u32, 0x8000_0000, 1, 0x3f80_0000, 0xbf80_0000,
                0x7f80_0000, 0x7fc0_1234, 0x7fa0_1234]),
            2 => any::<u32>(),
        ];
        let strategy = (
            proptest::array::uniform11(slot),
            (any::<u32>(), any::<u32>(), 0u32..=1, any::<u32>()),
            (mutation_slot(), 0u32..=3),
            (0u32..=22, mutation_slot(), 0u32..=3),
            proptest::array::uniform3(any::<u32>()),
            proptest::array::uniform4(operand),
            (0u32..=1, 1u32..=2, 0u8..4),
            (prop_oneof![Just(0u32), any::<u32>()], any::<u32>()),
            (any::<u32>(), any::<u32>(), any::<u32>()),
            prop::sample::select(vec![0x1f80u32, 0x1fa2, 0x9f80]),
        );
        property::compare(
            "AniMesh.dll RVA 0x1a80",
            seed,
            1024,
            strategy,
            |(slots, source, query, notify, results, operands, control, payloads, tail, mxcsr)| {
                let mut case = Case::new();
                case.slots = slots;
                (
                    case.source,
                    case.query_result,
                    case.query_write,
                    case.query_output,
                ) = source;
                (case.query_slot, case.query_receiver) = query;
                (case.notify_at, case.notify_slot, case.notify_receiver) = notify;
                case.results = results;
                case.operands = operands;
                (case.arithmetic, case.calls, _) = control;
                case.stack = stack_seed(control.2);
                case.payloads = [payloads.0, payloads.1];
                case.entry_eax = [tail.0, tail.1];
                case.cell = tail.2;
                case.mxcsr = mxcsr;
                packet(&case)
            },
            original,
            rust_result,
        );
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Boundary {
    eax: u32,
    source: u32,
    fp: [u32; 4],
}

impl Boundary {
    fn entry(row: &[u32]) -> Self {
        assert_eq!(row.len(), 9);
        assert_eq!(row[5], 0x007f);
        Self {
            eax: row[2],
            source: row[3],
            fp: row[5..9].try_into().unwrap(),
        }
    }

    fn slot(row: &[u32]) -> Self {
        assert_eq!(row.len(), 11);
        assert_eq!(row[7], 0x007f);
        Self {
            eax: row[5],
            source: row[6],
            fp: row[7..11].try_into().unwrap(),
        }
    }
}

struct LiveSlot {
    receiver: u32,
    boundary: Boundary,
}

struct LiveCall {
    payload: u32,
    entry: Boundary,
    slots: [u32; 11],
    reads: Vec<LiveSlot>,
    exit: Boundary,
    final_slots: [u32; 11],
}

fn live_calls(text: &str) -> Vec<LiveCall> {
    let mut lines = text.lines();
    let mut row = |label: &str| -> Vec<u32> {
        let mut fields = lines.next().expect(label).split_ascii_whitespace();
        assert_eq!(fields.next(), Some(label));
        fields
            .map(|v| u32::from_str_radix(v, 16).unwrap())
            .collect()
    };
    let mut calls = Vec::new();
    for seq in 0..2 {
        let entry = row("IN");
        assert_eq!(entry[0], seq);
        let slots = row("SLOTS_IN");
        assert_eq!(slots[0], seq);
        let mut reads = Vec::new();
        for (index, slot) in SLOTS.into_iter().enumerate() {
            let record = row("SLOT");
            assert_eq!(&record[..3], &[seq, index as u32, slot as u32]);
            assert_eq!(record[3] != 0, record[4] != 0);
            reads.push(LiveSlot {
                receiver: record[3],
                boundary: Boundary::slot(&record),
            });
        }
        let exit = row("OUT");
        assert_eq!(&exit[..2], &entry[..2]);
        assert_eq!(exit[4], entry[4]);
        let final_slots = row("SLOTS_OUT");
        assert_eq!(final_slots[0], seq);
        calls.push(LiveCall {
            payload: entry[1],
            entry: Boundary::entry(&entry),
            slots: slots[1..].try_into().unwrap(),
            reads,
            exit: Boundary::entry(&exit),
            final_slots: final_slots[1..].try_into().unwrap(),
        });
    }
    assert!(lines.next().is_none());
    calls
}

struct LiveHost<'a> {
    call: &'a LiveCall,
    current: Boundary,
    index: usize,
    queried: bool,
}

impl LiveHost<'_> {
    fn check_fp(&self, arithmetic: &SceneArithmetic<'_>) {
        assert_eq!(u32::from(arithmetic.stack.status), self.current.fp[1]);
        assert_eq!(u32::from(arithmetic.stack.tags), self.current.fp[2]);
        assert_eq!(*arithmetic.mxcsr, self.current.fp[3]);
    }

    // Only the recorded boundary state is supplied by these opaque callbacks.
    // The capture does not contain raw 80-bit payloads.
    fn resume(&mut self, next: Boundary, arithmetic: &mut SceneArithmetic<'_>) -> u32 {
        arithmetic.stack.status = next.fp[1].try_into().unwrap();
        arithmetic.stack.tags = next.fp[2].try_into().unwrap();
        *arithmetic.mxcsr = next.fp[3];
        self.current = next;
        next.eax
    }
}

impl SceneActivationHost for LiveHost<'_> {
    type Receiver = u32;
    type Error = ();

    fn query_6(&mut self, arithmetic: &mut SceneArithmetic<'_>) -> Result<u32, ()> {
        assert_eq!(self.call.payload, 0);
        assert!(!self.queried);
        assert_eq!(self.index, 0);
        self.check_fp(arithmetic);
        self.queried = true;
        Ok(self.resume(self.call.reads[0].boundary, arithmetic))
    }

    fn slot(&mut self, slot: SceneActivationSlot) -> Option<u32> {
        let index = self.index;
        assert_eq!(slot, SLOTS[index]);
        let observed = &self.call.reads[index];
        assert_eq!(self.current, observed.boundary);
        self.index += 1;
        (observed.receiver != 0).then_some(observed.receiver)
    }

    fn activate_4(
        &mut self,
        receiver: u32,
        payload: u32,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<u32, ()> {
        assert_eq!(payload, self.call.payload);
        assert_eq!(receiver, self.call.reads[self.index - 1].receiver);
        self.check_fp(arithmetic);
        let next = self
            .call
            .reads
            .get(self.index)
            .map_or(self.call.exit, |slot| slot.boundary);
        Ok(self.resume(next, arithmetic))
    }
}

#[test]
#[ignore = "requires FPARKAN_ANIMESH_SCENE_ACTIVATION_REPLAY capture"]
fn captured_scene_activation_boundaries() {
    let path = std::env::var_os("FPARKAN_ANIMESH_SCENE_ACTIVATION_REPLAY").expect("capture path");
    let calls = live_calls(&std::fs::read_to_string(path).unwrap());
    for call in calls {
        let mut host = LiveHost {
            call: &call,
            current: call.entry,
            index: 0,
            queried: false,
        };
        let mut stack = X87Stack {
            status: call.entry.fp[1].try_into().unwrap(),
            tags: call.entry.fp[2].try_into().unwrap(),
            ..X87Stack::EMPTY
        };
        let mut mxcsr = call.entry.fp[3];
        let mut cell = 0;
        let mut arithmetic = SceneArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
            cell: &mut cell,
        };
        let eax =
            activate_scene_1a80(call.payload, call.entry.eax, &mut host, &mut arithmetic).unwrap();
        assert_eq!(eax, call.exit.eax);
        assert_eq!(host.current, call.exit);
        assert_eq!(host.index, SLOTS.len());
        assert_eq!(host.queried, call.payload == 0);
        assert_eq!(call.slots, call.final_slots);
        host.check_fp(&arithmetic);
    }
}
