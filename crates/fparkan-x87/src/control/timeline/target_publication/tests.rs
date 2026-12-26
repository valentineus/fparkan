use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const WORDS: usize = 76;
const STACK_AT: usize = WORDS * 4;
const REQUEST: usize = STACK_AT + 108;
const EVENTS: usize = 12;
const EVENT_WORDS: usize = 22;
const STACK_OUT: usize = (44 + EVENTS * EVENT_WORDS) * 4;
const RESPONSE: usize = STACK_OUT + 96;
const OVERRIDE_EAX: u32 = 0xfedc_ba98;

#[derive(Clone, Copy, Debug, Default)]
struct Child {
    target: [u32; 2],
    cpt_b: u32,
    cpt_a: u32,
    state: u32,
    sample: u32,
    indicator: u32,
}

#[derive(Clone, Debug)]
struct Case {
    op: u32,
    repeat: u32,
    source: u32,
    turret: bool,
    secondary: u32,
    override_inner: bool,
    count: u32,
    mode: u32,
    flags: u32,
    ready: u8,
    aim: TurretAimReset,
    current: [u32; 2],
    published: [u32; 2],
    command: [u32; 2],
    secondary_pairs: [[u32; 2]; 2],
    axes: [u32; 2],
    mask: u32,
    next_current: [u32; 2],
    next_mode: u32,
    next_count: u32,
    next_axes: [u32; 2],
    next_command: [u32; 2],
    next_secondary: u32,
    next_turret: bool,
    next_secondary_0: [u32; 2],
    children: [Child; 3],
    samples: [u32; EVENTS],
    seed: Vec<u32>,
}

fn base() -> Case {
    Case {
        op: 0,
        repeat: 1,
        source: 0,
        turret: true,
        secondary: 1,
        override_inner: false,
        count: 3,
        mode: 0x400,
        flags: 0x0015_0000,
        ready: 0,
        aim: TurretAimReset { ec: 3, f0: 0 },
        current: [0x1400_0008, 0x12],
        published: [0x1400_0008, 0x12],
        command: [0x1400_0008, 0x12],
        secondary_pairs: [[0x1111_1111, 0xffff_ffff], [0x2222_2222, 0xffff_fffe]],
        axes: [12, 15],
        mask: 0,
        next_current: [0x1234_5678, 0x8765_4321],
        next_mode: 0x200,
        next_count: 2,
        next_axes: [0xffff_ffff, 17],
        next_command: [0x3333_3333, 0x4444_4444],
        next_secondary: 2,
        next_turret: false,
        next_secondary_0: [0x5555_5555, 0x6666_6666],
        children: std::array::from_fn(|i| Child {
            target: [0xdead_beef + i as u32, 0x8888_7777],
            cpt_b: 90 + i as u32,
            cpt_a: 80 + i as u32,
            state: 5,
            sample: 0x4050_0000,
            indicator: 0x3f00_0000,
        }),
        samples: std::array::from_fn(|i| {
            [0x3f80_0000, 0xbf80_0000, 0x8000_0000, 0x7fc0_1234][i % 4]
        }),
        seed: vec![0x8000_0000, 0x3f80_0000],
    }
}

fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}
fn put(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn encode(case: Case) -> Vec<u8> {
    assert!(case.seed.len() <= 3 && (1..=2).contains(&case.repeat));
    let mut bytes = vec![0; REQUEST + RESPONSE];
    let header = [
        case.op,
        case.repeat,
        case.source,
        u32::from(case.turret),
        case.secondary,
        u32::from(case.override_inner),
        case.count,
        case.mode,
        case.flags,
        u32::from(case.ready),
        case.aim.ec,
        case.aim.f0,
        case.current[0],
        case.current[1],
        case.published[0],
        case.published[1],
        case.command[0],
        case.command[1],
        case.secondary_pairs[0][0],
        case.secondary_pairs[0][1],
        case.secondary_pairs[1][0],
        case.secondary_pairs[1][1],
        case.axes[0],
        case.axes[1],
        case.mask,
        case.next_current[0],
        case.next_current[1],
        case.next_mode,
        case.next_count,
        case.next_axes[0],
        case.next_axes[1],
        case.next_command[0],
        case.next_command[1],
        case.next_secondary,
        u32::from(case.next_turret),
        case.next_secondary_0[0],
        case.next_secondary_0[1],
    ];
    for (i, value) in header.into_iter().enumerate() {
        put(&mut bytes, 4 * i, value);
    }
    for (i, child) in case.children.into_iter().enumerate() {
        for (j, value) in [
            child.target[0],
            child.target[1],
            child.cpt_b,
            child.cpt_a,
            child.state,
            child.sample,
            child.indicator,
        ]
        .into_iter()
        .enumerate()
        {
            put(&mut bytes, (40 + 7 * i + j) * 4, value);
        }
    }
    for (i, sample) in case.samples.into_iter().enumerate() {
        put(&mut bytes, (64 + i) * 4, sample);
    }
    let mut stack = X87Stack::EMPTY;
    for value in case.seed {
        stack.fld_m32(value);
    }
    put(&mut bytes, STACK_AT, 0x007f);
    put(&mut bytes, STACK_AT + 4, u32::from(stack.status));
    put(&mut bytes, STACK_AT + 8, u32::from(stack.tags));
    for (i, register) in stack.st.iter().enumerate() {
        let at = STACK_AT + 28 + 10 * i;
        bytes[at..at + 10].copy_from_slice(register);
    }
    bytes
}

fn decode(bytes: &[u8]) -> (Case, X87Stack) {
    let w = |i| word(bytes, 4 * i);
    let pair = |i| [w(i), w(i + 1)];
    assert_eq!(word(bytes, STACK_AT), 0x007f);
    let mut stack = X87Stack {
        status: word(bytes, STACK_AT + 4) as u16,
        tags: word(bytes, STACK_AT + 8) as u16,
        ..X87Stack::EMPTY
    };
    for (i, register) in stack.st.iter_mut().enumerate() {
        let at = STACK_AT + 28 + 10 * i;
        register.copy_from_slice(&bytes[at..at + 10]);
    }
    (
        Case {
            op: w(0),
            repeat: w(1),
            source: w(2),
            turret: w(3) != 0,
            secondary: w(4),
            override_inner: w(5) != 0,
            count: w(6),
            mode: w(7),
            flags: w(8),
            ready: w(9) as u8,
            aim: TurretAimReset {
                ec: w(10),
                f0: w(11),
            },
            current: pair(12),
            published: pair(14),
            command: pair(16),
            secondary_pairs: [pair(18), pair(20)],
            axes: pair(22),
            mask: w(24),
            next_current: pair(25),
            next_mode: w(27),
            next_count: w(28),
            next_axes: pair(29),
            next_command: pair(31),
            next_secondary: w(33),
            next_turret: w(34) != 0,
            next_secondary_0: pair(35),
            children: std::array::from_fn(|i| {
                let at = 40 + 7 * i;
                Child {
                    target: pair(at),
                    cpt_b: w(at + 2),
                    cpt_a: w(at + 3),
                    state: w(at + 4),
                    sample: w(at + 5),
                    indicator: w(at + 6),
                }
            }),
            samples: std::array::from_fn(|i| w(64 + i)),
            seed: Vec::new(),
        },
        stack,
    )
}

struct Host {
    state: Case,
    events: Vec<[u32; EVENT_WORDS]>,
    fail_axis: Option<ChildAxis>,
    missing_child: Option<u32>,
    outer_present: bool,
}

impl Host {
    fn new(state: Case) -> Self {
        Self {
            state,
            events: Vec::new(),
            fail_axis: None,
            missing_child: None,
            outer_present: true,
        }
    }
    fn mutate(&mut self) {
        let s = &mut self.state;
        if s.mask & 1 != 0 {
            s.current = s.next_current;
        }
        if s.mask & 2 != 0 {
            s.mode = s.next_mode;
        }
        if s.mask & 4 != 0 {
            s.count = s.next_count;
        }
        if s.mask & 8 != 0 {
            s.axes = s.next_axes;
        }
        if s.mask & 16 != 0 {
            s.command = s.next_command;
        }
        if s.mask & 32 != 0 {
            s.secondary = s.next_secondary;
        }
        if s.mask & 64 != 0 {
            s.turret = s.next_turret;
        }
        if s.mask & 128 != 0 {
            s.secondary_pairs[0] = s.next_secondary_0;
        }
    }
    fn run(&mut self, stack: &mut X87Stack) -> [u32; 2] {
        let mut result = [0; 2];
        for i in 0..self.state.repeat as usize {
            let source = TargetPairSource::Borrowed(self.state.source);
            result[i] = match self.state.op {
                0 => send_target_2edf0(
                    self,
                    (),
                    0xabcdef01,
                    self.state.command[0],
                    self.state.command[1],
                    stack,
                )
                .unwrap(),
                1 => publish_owner_2cb00(self, (), source, stack)
                    .unwrap()
                    .map_or(0, |i| i as u32 + 1),
                2 => set_target_280d0(self, (), source, stack).unwrap(),
                3 => publish_28130(self, (), stack).unwrap(),
                4 => sample_auxiliary_2a160(self, 0, 0, stack).unwrap(),
                _ => unreachable!(),
            };
        }
        result
    }
}

impl TurretTargetHost for Host {
    type Error = &'static str;
    type Turret = ();
    type Auxiliary = usize;
    type SelectorReturn = u32;
    fn publication_view(&mut self, _: ()) -> Option<PublicationView<'_>> {
        let s = &mut self.state;
        let [c, d] = &mut s.published;
        Some(PublicationView {
            mode: &s.mode,
            current: [&s.current[0], &s.current[1]],
            published: [c, d],
        })
    }
    fn auxiliary_count(&mut self, _: ()) -> Result<u32, Self::Error> {
        Ok(self.state.count)
    }
    fn auxiliary_at(&mut self, _: (), index: u32) -> Result<Option<usize>, Self::Error> {
        Ok((index < 3 && self.missing_child != Some(index)).then_some(index as usize))
    }
    fn auxiliary_view(&mut self, child: usize) -> Option<AuxiliaryTargetView<'_>> {
        let child = self.state.children.get_mut(child)?;
        let [a, b] = &mut child.target;
        Some(AuxiliaryTargetView {
            target: [a, b],
            cpt_b: &mut child.cpt_b,
            cpt_a: &mut child.cpt_a,
            state: &mut child.state,
            selector_sample: &mut child.sample,
            indicator: &mut child.indicator,
        })
    }
    fn selector_9(&mut self, child: usize, stack: &mut X87Stack) -> Result<u32, Self::Error> {
        let i = self.events.len();
        if i >= EVENTS {
            return Err("selector script exhausted");
        }
        let s = &self.state;
        let c = s.children[child];
        self.events.push([
            child as u32,
            i as u32,
            c.target[0],
            c.target[1],
            c.cpt_b,
            c.cpt_a,
            c.state,
            c.sample,
            c.indicator,
            s.mode,
            s.current[0],
            s.current[1],
            s.count,
            s.axes[0],
            s.axes[1],
            s.secondary,
            s.command[0],
            s.command[1],
            s.flags,
            u32::from(s.ready),
            s.aim.ec,
            s.aim.f0,
        ]);
        let sample = s.samples[i];
        if i == 0 {
            self.mutate();
        }
        stack.fld_m32(sample);
        Ok(0xa000_0000 | i as u32)
    }
    fn axis_cpt(
        &mut self,
        _: (),
        axis: ChildAxis,
        column: CptColumn,
    ) -> Result<Option<u32>, Self::Error> {
        if self.fail_axis == Some(axis) {
            return Ok(None);
        }
        Ok(match (axis, column) {
            (ChildAxis::First, CptColumn::A) => Some(self.state.axes[0]),
            (ChildAxis::Second, CptColumn::B) => Some(self.state.axes[1]),
            _ => None,
        })
    }
}

impl TargetPublicationHost for Host {
    type OwnerReturn = u32;
    type Outer = ();
    type Owner = ();
    type Secondary = usize;
    type Source = u32;
    fn setter_view(&mut self, _: ()) -> Option<TargetSetterView<'_>> {
        let s = &mut self.state;
        let [a, b] = &mut s.current;
        Some(TargetSetterView {
            flags: &mut s.flags,
            ready: &mut s.ready,
            aim: &mut s.aim,
            current: [a, b],
        })
    }
    fn inner_owner(&mut self, _: ()) -> Result<Option<()>, Self::Error> {
        Ok(self.outer_present.then_some(()))
    }
    fn send_owner_40(
        &mut self,
        _: (),
        pair: &mut [u32; 2],
        stack: &mut X87Stack,
    ) -> Result<u32, Self::Error> {
        if self.state.override_inner {
            return Ok(OVERRIDE_EAX);
        }
        publish_owner_2cb00(self, (), TargetPairSource::Fixed(*pair), stack)
            .map(|r| r.map_or(0, |i| i as u32 + 1))
            .map_err(|_| "inner publication failed")
    }
    fn turret(&mut self, _: ()) -> Result<Option<()>, Self::Error> {
        Ok(self.state.turret.then_some(()))
    }
    fn secondary(&mut self, _: ()) -> Result<Option<usize>, Self::Error> {
        Ok(self.state.secondary.checked_sub(1).map(|i| i as usize))
    }
    fn secondary_view(&mut self, secondary: usize) -> Option<SecondaryTargetView<'_>> {
        let [a, b] = self.state.secondary_pairs.get_mut(secondary)?;
        Some(SecondaryTargetView { target: [a, b] })
    }
    fn source_word(&mut self, source: u32, word: usize) -> Result<u32, Self::Error> {
        let pair = match source {
            0 => &self.state.command,
            1 => &self.state.secondary_pairs[0],
            2 => &self.state.secondary_pairs[1],
            3 => &self.state.current,
            4 => &self.state.children[0].target,
            _ => return Err("missing source"),
        };
        pair.get(word).copied().ok_or("missing source word")
    }
}

fn execute(bytes: &mut [u8]) -> u32 {
    let (input, output) = bytes.split_at_mut(REQUEST);
    assert_eq!(output.len(), RESPONSE);
    let (state, mut stack) = decode(input);
    let mut host = Host::new(state);
    let result = host.run(&mut stack);
    output.fill(0);
    let s = &host.state;
    let header = [
        result[0],
        result[1],
        u32::from(s.turret),
        s.secondary,
        s.count,
        s.mode,
        s.flags,
        u32::from(s.ready),
        s.aim.ec,
        s.aim.f0,
        s.current[0],
        s.current[1],
        s.published[0],
        s.published[1],
        s.command[0],
        s.command[1],
        s.secondary_pairs[0][0],
        s.secondary_pairs[0][1],
        s.secondary_pairs[1][0],
        s.secondary_pairs[1][1],
        s.axes[0],
        s.axes[1],
    ];
    for (i, value) in header.into_iter().enumerate() {
        put(output, 4 * i, value);
    }
    for (i, child) in s.children.iter().enumerate() {
        for (j, value) in [
            child.target[0],
            child.target[1],
            child.cpt_b,
            child.cpt_a,
            child.state,
            child.sample,
            child.indicator,
        ]
        .into_iter()
        .enumerate()
        {
            put(output, (22 + 7 * i + j) * 4, value);
        }
    }
    put(output, 43 * 4, host.events.len() as u32);
    for (i, event) in host.events.iter().enumerate() {
        for (j, value) in event.iter().enumerate() {
            put(output, (44 + EVENT_WORDS * i + j) * 4, *value);
        }
    }
    put(output, STACK_OUT, 0x007f);
    put(output, STACK_OUT + 4, u32::from(stack.status));
    put(output, STACK_OUT + 8, u32::from(stack.tags));
    let abridged = (0..8).fold(0_u32, |mask, i| {
        mask | (u32::from((stack.tags >> (2 * i)) & 3 != 3) << i)
    });
    put(output, STACK_OUT + 12, abridged);
    for (i, register) in stack.st.iter().enumerate() {
        let at = STACK_OUT + 16 + 10 * i;
        output[at..at + 10].copy_from_slice(register);
    }
    0
}

#[test]
fn publication_rereads_live_fields_and_secondary_after_callbacks() {
    let mut case = base();
    case.op = 1;
    case.source = 0;
    case.command = [42, u32::MAX];
    case.mode = 0x200;
    case.mask = 1 | 2 | 4 | 8 | 16 | 32 | 64;
    case.next_count = 1;
    let mut host = Host::new(case);
    let mut stack = X87Stack::EMPTY;
    assert_eq!(
        publish_owner_2cb00(&mut host, (), TargetPairSource::Borrowed(0), &mut stack),
        Ok(Some(1))
    );
    assert_eq!(host.events.len(), 2);
    assert_eq!(host.events[0][10..12], [42, 0]);
    assert_eq!(
        host.events[1][2..9],
        [0x1234_5678, 0x8765_4321, 17, u32::MAX, 2, 0x4050_0000, 0]
    );
    assert_eq!(host.state.published, [0x1234_5678, 0x8765_4321]);
    assert_eq!(host.state.secondary_pairs[1], [0x3333_3333, 0x4444_4444]);
    assert!(!host.state.turret);
}

#[test]
fn equal_pair_preserves_stale_cache_and_only_id_change_sets_flags() {
    let mut case = base();
    case.current = [42, 0];
    case.published = [7, 9];
    case.flags = 0x10;
    let mut host = Host::new(case);
    let mut stack = X87Stack::EMPTY;
    assert_eq!(
        set_target_280d0(
            &mut host,
            (),
            TargetPairSource::Fixed([42, u32::MAX]),
            &mut stack
        ),
        Ok(0)
    );
    assert_eq!(host.state.published, [7, 9]);
    assert!(host.events.is_empty());
    host.state.count = 0;
    assert_eq!(
        set_target_280d0(
            &mut host,
            (),
            TargetPairSource::Fixed([42, 0xffff_fffe]),
            &mut stack
        ),
        Ok(42)
    );
    assert_eq!(host.state.flags, 0x10);
    assert_eq!(
        set_target_280d0(&mut host, (), TargetPairSource::Fixed([43, 1]), &mut stack),
        Ok(43)
    );
    assert_eq!(host.state.flags, 0x140010);
}

#[test]
fn selector_sign_unordered_and_negative_zero_follow_fcomp() {
    for (sample, expected) in [
        (0xbf80_0000, [0, 0xffff_fffe]),
        (0x7fc0_1234, [0, 0xffff_fffe]),
        (0x7f80_1234, [0, 0xffff_fffe]),
        (0x8000_0000, [8, 9]),
        (0, [8, 9]),
        (0x3f80_0000, [8, 9]),
    ] {
        let mut case = base();
        case.count = 1;
        case.mode = 0x200;
        case.current = [8, 9];
        case.samples[0] = sample;
        let mut host = Host::new(case);
        let mut stack = X87Stack::EMPTY;
        assert_eq!(publish_28130(&mut host, (), &mut stack), Ok(8));
        assert_eq!(host.state.children[0].target, expected);
        assert_eq!(host.events[1][6], 2);
        assert_eq!(host.events[1][8], 0);
    }
}

#[test]
fn missing_second_axis_retains_first_cpt_and_earlier_writes() {
    let mut case = base();
    case.count = 1;
    case.current = [8, 9];
    let mut host = Host::new(case);
    host.fail_axis = Some(ChildAxis::Second);
    let mut stack = X87Stack::EMPTY;
    assert_eq!(
        publish_28130(&mut host, (), &mut stack),
        Err(TargetPublicationError::MissingAxis {
            axis: ChildAxis::Second,
            column: CptColumn::B
        })
    );
    assert_eq!(host.state.children[0].target, [8, 9]);
    assert_eq!(host.state.children[0].cpt_a, 12);
    assert_eq!(host.state.children[0].cpt_b, 90);
    assert_eq!(host.events.len(), 1);
    host.missing_child = Some(0);
    assert_eq!(
        publish_28130(&mut host, (), &mut stack),
        Err(TargetPublicationError::MissingAuxiliary { index: 0 })
    );
    host.outer_present = false;
    assert_eq!(
        send_target_2edf0(&mut host, (), 0, 0, 0, &mut stack),
        Err(TargetPublicationError::MissingOwner)
    );
}

#[test]
fn outer_preserves_the_inner_raw_eax() {
    let mut case = base();
    case.override_inner = true;
    let mut host = Host::new(case);
    let mut stack = X87Stack::EMPTY;
    assert_eq!(
        send_target_2edf0(&mut host, (), 77, 42, u32::MAX, &mut stack),
        Ok(OVERRIDE_EAX)
    );
    assert_eq!(stack, X87Stack::EMPTY);
    assert!(host.events.is_empty());
}

fn native(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_TARGET_PUBLICATION_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control_target_publication.exe")
        });
    let dll = std::env::var_os("FPARKAN_ORIGINAL_CONTROL_DLL")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy\Control.dll".into());
    let mut command = Command::new(exe);
    command.arg(dll);
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
#[ignore = "requires x86 Control target publication oracle and GOG Control.dll"]
fn fixed_matches_original() {
    let mut cases = vec![base()];
    for op in 0..5 {
        for source in 0..5 {
            let mut case = base();
            case.op = op;
            case.source = source;
            case.repeat = 2;
            case.command = [42, u32::MAX];
            case.mode = 0x200;
            case.mask = 255;
            cases.push(case);
        }
    }
    for sample in [
        0,
        0x8000_0000,
        0xbf80_0000,
        0x7f80_0000,
        0xff80_0000,
        0x7fc0_1234,
        0x7f80_1234,
    ] {
        let mut case = base();
        case.op = 3;
        case.mode = 0x200;
        case.samples.fill(sample);
        cases.push(case);
    }
    let mut absent = base();
    absent.turret = false;
    absent.secondary = 0;
    cases.push(absent);
    let mut overridden = base();
    overridden.override_inner = true;
    cases.push(overridden);
    let inputs: Vec<_> = cases.into_iter().map(encode).collect();
    for (input, (code, expected)) in inputs.iter().zip(native(&inputs)) {
        let mut actual = input.clone();
        assert_eq!(execute(&mut actual), code);
        assert_eq!(actual, expected, "input {input:02x?}");
    }
}

#[test]
#[ignore = "requires x86 Control target publication oracle and GOG Control.dll"]
fn generated_matches_original() {
    let bits = || {
        prop_oneof![2 => any::<u32>(), 4 => proptest::sample::select(vec![
            0, 1, u32::MAX, 0xffff_fffe, 0x8000_0000, 0x3f80_0000, 0xbf80_0000,
            0x7f80_0000, 0xff80_0000, 0x7fc0_1234, 0x7f80_1234,
        ])]
    };
    let pair = || proptest::array::uniform2(bits());
    let child = (pair(), bits(), bits(), bits(), bits(), bits()).prop_map(
        |(target, cpt_b, cpt_a, state, sample, indicator)| Child {
            target,
            cpt_b,
            cpt_a,
            state,
            sample,
            indicator,
        },
    );
    let strategy = (
        (
            0u32..5,
            1u32..=2,
            0u32..5,
            any::<bool>(),
            0u32..3,
            any::<bool>(),
            0u32..=3,
            prop_oneof![2 => bits(), 4 => proptest::sample::select(vec![0x200,0x400])],
            bits(),
        ),
        (
            any::<u8>(),
            pair(),
            pair(),
            pair(),
            pair(),
            proptest::array::uniform2(pair()),
            pair(),
            0u32..=255,
            pair(),
        ),
        (
            bits(),
            0u32..=3,
            pair(),
            pair(),
            0u32..3,
            any::<bool>(),
            pair(),
            proptest::array::uniform3(child),
            proptest::array::uniform12(bits()),
            proptest::collection::vec(bits(), 0..=3),
        ),
    )
        .prop_map(
            |(
                (op, repeat, source, turret, secondary, override_inner, count, mode, flags),
                (
                    ready,
                    aim,
                    current,
                    published,
                    command,
                    secondary_pairs,
                    axes,
                    mask,
                    next_current,
                ),
                (
                    next_mode,
                    next_count,
                    next_axes,
                    next_command,
                    next_secondary,
                    next_turret,
                    next_secondary_0,
                    children,
                    samples,
                    seed,
                ),
            )| Case {
                op,
                repeat,
                source,
                turret,
                secondary,
                override_inner,
                count,
                mode,
                flags,
                ready,
                aim: TurretAimReset {
                    ec: aim[0],
                    f0: aim[1],
                },
                current,
                published,
                command,
                secondary_pairs,
                axes,
                mask,
                next_current,
                next_mode,
                next_count,
                next_axes,
                next_command,
                next_secondary,
                next_turret,
                next_secondary_0,
                children,
                samples,
                seed,
            },
        );
    property::compare(
        "Control.dll 0x2edf0 / 0x2cb00 / 0x280d0 / 0x28130 / 0x2a160",
        property::seed(0x280d0),
        1024,
        strategy,
        encode,
        native,
        execute,
    );
}
