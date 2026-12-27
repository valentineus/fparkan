use crate::{
    control::{default_rate, resource_gate, resource_value, tag26_rate, update_multiplier},
    oracle::compare_abi,
    Real,
};

mod drive_rate;

// GOG Control.dll SHA-256 bcb86318089028548a178b03a21accdce15df0cc85ddd91674cf3c2f55012c6e
type Words = [u32; 36];
type WordChanges = &'static [(usize, u32)];

#[rustfmt::skip]
const BASE: Words = [
    5, 0x89ab_cdef, 0x3f00_0000, 0x3e4c_cccd, 0x3e99_999a, 0x3f33_3333, 0x8000_0000,
    0x3f80_0000, 0x300, 0, 0, 1, 0, 0xeeee_eeee, 0xdddd_dddd, 0,
    // Coefficients for selectors 0 through 15.
    0x3f80_0001, 0x4000_0000, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0xc040_0000,
    // ST(0), SW and the untouched trailing bytes.
    0xa5a5_a5a5, 0xa5a5_a5a5, 0xa5a5_a5a5, 0xa5a5_a5a5,
];

// Provider output bits, EAX, and x87 SW.
const GATE_CASES: [(u32, u32, u16); 8] = [
    (0, 1, 0x4000),
    (0x8000_0000, 1, 0x4000),
    (1, 0, 0x0002),
    (0x3f80_0000, 0, 0x0000),
    (0xbf80_0000, 0, 0x0100),
    (0x7f80_0000, 0, 0x0000),
    (0x7fc1_2345, 1, 0x4501),
    (0x7f81_2345, 1, 0x4501),
];

const RATE_CASES: [WordChanges; 9] = [
    &[(0, 0)],
    &[(9, 1)],
    &[],
    &[(9, 2), (6, 0x7fc0_0011)],
    &[
        (0, 0x8000_0000),
        (3, 0x7f7f_ffff),
        (4, 0x7f7f_ffff),
        (5, 0x4000_0000),
    ],
    &[(3, 1), (4, 0), (5, 0x3f00_0000)],
    &[(3, 0), (4, 0), (5, 0x7f80_0000)],
    &[(3, 0x7f81_2345), (4, 0), (5, 0xbf80_0000)],
    &[(3, 0x8000_0000), (4, 0x8000_0000), (5, 0x3f80_0000)],
];

// ST(0) in binary80, x87 SW, and whether the gate was called.
const DEFAULT_RATE_RESULTS: [(u128, u16, bool); 9] = [
    (0, 0x3800, false),
    (0, 0x3800, true),
    (0xbffc_8f5c_2900_0000_0000, 0x3820, true),
    (0xbffc_8f5c_2900_0000_0000, 0x3820, true),
    (0xc07f_ffff_ff00_0000_0000, 0x3800, true),
    (0xbf69_8000_0000_0000_0000, 0x3802, true),
    (0x7fff_c000_0000_0000_0000, 0x3801, true),
    (0xffff_c123_4500_0000_0000, 0x3801, true),
    (0, 0x3800, true),
];

const TAG26_RATE_RESULTS: [(u128, u16, bool); 9] = [
    (0, 0x3800, false),
    (0, 0x3800, true),
    (0xbffd_b333_3300_0000_0000, 0x3820, true),
    (0xbffd_b333_3300_0000_0000, 0x3820, true),
    (0xc080_ffff_ff00_0000_0000, 0x3800, true),
    (0xbf69_8000_0000_0000_0000, 0x3802, true),
    (0x7fff_c000_0000_0000_0000, 0x3801, true),
    (0xffff_c123_4500_0000_0000, 0x3801, true),
    (0, 0x3800, true),
];

// EAX, multiplier bits, and whether the gate was called. SW is always zero.
const MULTIPLIER_RESULTS: [(u32, u32, bool); 9] = [
    (0, 0x3f80_0000, false),
    (1, 0x3f80_0000, true),
    (0, 0x8000_0000, true),
    (2, 0x7fc0_0011, true),
    (0, 0x8000_0000, true),
    (0, 0x8000_0000, true),
    (0, 0x8000_0000, true),
    (0, 0x8000_0000, true),
    (0, 0x8000_0000, true),
];

// Input changes, ST(0), x87 SW, and whether the provider was queried.
#[rustfmt::skip]
const VALUE_CASES: [(WordChanges, u128, u16, bool); 12] = [
    (&[(8, 0)], 0x3fff_8000_0100_0000_0000, 0x3800, false),
    (&[(8, 0x101)], 0x3fff_8000_0000_0000_0000, 0x3800, true),
    (&[(8, 0x20f)], 0xc000_c000_0000_0000_0000, 0x3800, false),
    (&[(8, 0xffff_f30f), (7, 0xbf80_0000)], 0x3fff_c000_0000_0000_0000, 0x3800, true),
    // A provider that leaves its output alone passes through the selector bits.
    (&[(8, 0x300), (11, 0)], 0x3f73_c000_0200_0000_0000, 0x3822, true),
    (&[(8, 0x300), (2, 0x3f80_0001), (7, 0x3f80_0003)], 0x3fff_8000_0500_0000_0000, 0x3820, true),
    // The intermediate product exceeds binary32 range before scaling by the multiplier.
    (&[(8, 0x300), (2, 0x7f7f_ffff), (7, 0x0080_0000), (16, 0x4000_0000)],
        0x4001_ffff_ff00_0000_0000, 0x3800, true),
    (&[(8, 0x300), (2, 1), (7, 0x3f00_0000)], 0x3f69_8000_0100_0000_0000, 0x3802, true),
    (&[(8, 0), (16, 0x7f81_2345)], 0x7fff_c123_4500_0000_0000, 0x3801, false),
    (&[(8, 0x300), (2, 0x7fc1_1111), (16, 0x7f82_3456)], 0x7fff_c234_5600_0000_0000, 0x3801, true),
    (&[(8, 0x300), (2, 0), (7, 0x7f80_0000)], 0xffff_c000_0000_0000_0000, 0x3801, true),
    (&[(8, 0x100), (16, 0x7f80_0000)], 0x7fff_8000_0000_0000_0000, 0x3800, true),
];

fn words(changes: WordChanges) -> Words {
    let mut words = BASE;
    for &(index, value) in changes {
        words[index] = value;
    }
    words
}

fn gate_input(provider_value: u32) -> Words {
    let mut input = BASE;
    input[2] = provider_value;
    input[10] = provider_value & 1;
    input
}

fn encode(words: Words) -> Vec<u8> {
    words.into_iter().flat_map(u32::to_le_bytes).collect()
}

fn decode(packet: &[u8]) -> Words {
    std::array::from_fn(|index| {
        let offset = index * 4;
        u32::from_le_bytes(packet[offset..offset + 4].try_into().unwrap())
    })
}

fn query<'a>(input: &'a Words, output: &'a mut Words) -> impl FnOnce(u32, u32, &mut u32) + 'a {
    move |key, selector, value| {
        output[12] += 1;
        output[13] = key;
        output[14] = selector;
        if input[11] != 0 {
            *value = input[2];
        }
    }
}

fn gate<'a>(input: &'a Words, output: &'a mut Words) -> impl FnOnce() -> u32 + 'a {
    move || {
        output[15] += 1;
        input[9]
    }
}

fn write_result(packet: &mut [u8], words: Words, st0: Option<Real>, sw: u16) {
    packet.copy_from_slice(&encode(words));
    if let Some(st0) = st0 {
        packet[128..138].copy_from_slice(&st0);
    }
    packet[138..140].copy_from_slice(&sw.to_le_bytes());
}

fn run_gate(packet: &mut [u8]) -> u32 {
    let input = decode(packet);
    let mut output = input;
    let (eax, sw) = resource_gate(input[1], 0, query(&input, &mut output));
    write_result(packet, output, None, sw);
    eax
}

fn run_default_rate(packet: &mut [u8]) -> u32 {
    let input = decode(packet);
    let mut output = input;
    let (st0, sw) = default_rate(input[0], input[3], input[5], gate(&input, &mut output));
    write_result(packet, output, Some(st0), sw);
    0
}

fn run_tag26_rate(packet: &mut [u8]) -> u32 {
    let input = decode(packet);
    let mut output = input;
    let (st0, sw) = tag26_rate(
        input[0],
        input[3],
        input[4],
        input[5],
        gate(&input, &mut output),
    );
    write_result(packet, output, Some(st0), sw);
    0
}

fn run_update_multiplier(packet: &mut [u8]) -> u32 {
    let input = decode(packet);
    let mut output = input;
    let mut multiplier = input[7];
    let eax = update_multiplier(
        input[0],
        &mut multiplier,
        input[5],
        input[6],
        gate(&input, &mut output),
    );
    output[7] = multiplier;
    write_result(packet, output, None, 0);
    eax
}

fn run_value(packet: &mut [u8]) -> u32 {
    let input = decode(packet);
    let mut output = input;
    let coefficients: &[u32; 16] = input[16..32].try_into().unwrap();
    let (st0, sw) = resource_value(
        input[1],
        input[8],
        coefficients,
        input[7],
        query(&input, &mut output),
    );
    write_result(packet, output, Some(st0), sw);
    0
}

fn assert_captured(
    run: fn(&mut [u8]) -> u32,
    input: Words,
    output: Words,
    eax: u32,
    sw: u16,
    st0: Option<u128>,
) {
    let mut expected = encode(output);
    write_result(
        &mut expected,
        output,
        st0.map(|bits| bits.to_le_bytes()[..10].try_into().unwrap()),
        sw,
    );
    let mut actual = encode(input);
    assert_eq!(run(&mut actual), eax, "EAX for {input:08x?}");
    assert_eq!(actual, expected, "packet for {input:08x?}");
}

#[test]
fn resource_gate_matches_captured_results() {
    for (provider_value, eax, sw) in GATE_CASES {
        let input = gate_input(provider_value);
        let mut output = input;
        output[12..15].copy_from_slice(&[1, 0x89ab_cdef, 1]);
        assert_captured(run_gate, input, output, eax, sw, None);
    }
}

#[test]
fn resource_rates_match_captured_results() {
    for (run, results) in [
        (
            run_default_rate as fn(&mut [u8]) -> u32,
            DEFAULT_RATE_RESULTS,
        ),
        (run_tag26_rate, TAG26_RATE_RESULTS),
    ] {
        for (changes, (st0, sw, gate_called)) in RATE_CASES.into_iter().zip(results) {
            let input = words(changes);
            let mut output = input;
            output[15] = u32::from(gate_called);
            assert_captured(run, input, output, 0, sw, Some(st0));
        }
    }
}

#[test]
fn update_multiplier_matches_captured_results() {
    for (changes, (eax, multiplier, gate_called)) in RATE_CASES.into_iter().zip(MULTIPLIER_RESULTS)
    {
        let input = words(changes);
        let mut output = input;
        output[7] = multiplier;
        output[15] = u32::from(gate_called);
        assert_captured(run_update_multiplier, input, output, eax, 0, None);
    }
}

#[test]
fn resource_value_matches_captured_results() {
    for (changes, st0, sw, queried) in VALUE_CASES {
        let input = words(changes);
        let mut output = input;
        if queried {
            output[12..15].copy_from_slice(&[1, 0x89ab_cdef, 1]);
        }
        assert_captured(run_value, input, output, 0, sw, Some(st0));
    }
}

#[test]
fn resource_value_preserves_the_caller_and_provider_stack() {
    use crate::{control::resource_value_on_stack, X87Stack};

    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(0xc000_0000);
    stack.status |= 0x20;
    let caller = stack;
    resource_value_on_stack(
        &mut stack,
        7,
        0x301,
        &[0, 0x4000_0000],
        0x3f00_0000,
        |key, selector, value, nested| {
            assert_eq!((key, selector, *value), (7, 1, 0x301));
            assert_eq!(nested.status, caller.status);
            assert_eq!(nested.tags, caller.tags);
            assert_eq!(nested.st[0], caller.st[0]);
            // A denormal operand in the provider leaves the sticky DE flag.
            nested.fld_m32(1);
            nested.fstp_st0();
            *value = 0x3f40_0000;
        },
    );
    assert_eq!(stack.status, 0x3022);
    assert_eq!(stack.tags, 0x0fff);
    assert_eq!(stack.st[1], caller.st[0]);
    assert_eq!(stack.fstp_m32(), 0x3f40_0000);
    assert_eq!(stack.status, caller.status | 2);
    assert_eq!(stack.tags, caller.tags);
    assert_eq!(stack.st[0], caller.st[0]);
}

fn compare_original(rva: u32, inputs: &[Vec<u8>], run: fn(&mut [u8]) -> u32) {
    compare_abi("Control.dll", rva, 0x3b18c, "controlresource", inputs, run);
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn resource_gate_matches_original() {
    let inputs = GATE_CASES.map(|(value, _, _)| encode(gate_input(value)));
    compare_original(0x21820, &inputs, run_gate);
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn resource_rates_match_original() {
    let inputs = RATE_CASES.map(|changes| encode(words(changes)));
    compare_original(0x21860, &inputs, run_default_rate);
    let mut tag26 = Vec::from(inputs);
    tag26.push(encode(words(&[
        (3, 0x7f7f_ffff),
        (4, 0x7f7f_ffff),
        (5, 0x3f00_0000),
    ])));
    compare_original(0x2e540, &tag26, run_tag26_rate);
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn update_multiplier_matches_original() {
    let inputs = RATE_CASES.map(|changes| encode(words(changes)));
    compare_original(0x21890, &inputs, run_update_multiplier);
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn resource_value_matches_original() {
    let inputs = VALUE_CASES.map(|(changes, _, _, _)| encode(words(changes)));
    compare_original(0x21d00, &inputs, run_value);
}

#[test]
#[ignore = "requires GOG Control.dll and the x86 oracle"]
fn resource_value_generated_matches_original() {
    use crate::{oracle, property};
    use proptest::prelude::*;

    let number = || {
        prop_oneof![
            3 => any::<u32>(),
            2 => proptest::sample::select(vec![
                0, 0x8000_0000, 1, 0x007f_ffff, 0x0080_0000, 0x3f80_0000,
                0x3f80_0001, 0xbf80_0000, 0x7f7f_ffff, 0x7f80_0000,
                0xff80_0000, 0x7f81_2345, 0xffc0_1234,
            ]),
        ]
    };
    let index = prop_oneof![
        2 => 0_usize..16,
        1 => proptest::sample::select(vec![0_usize, 1, 9, 15]),
    ];
    property::compare(
        "Control.dll RVA 0x21d00",
        property::seed(0x21d00),
        1024,
        (
            index,
            any::<u32>(),
            any::<u32>(),
            any::<bool>(),
            number(),
            number(),
            number(),
        ),
        |(index, flags, key, write, coefficient, multiplier, response)| {
            let mut input = BASE;
            input[1] = key;
            input[2] = response;
            input[7] = multiplier;
            input[8] = (flags & !0xff) | index as u32;
            input[11] = u32::from(write);
            input[16 + index] = coefficient;
            encode(input)
        },
        |inputs| {
            oracle::original_results("Control.dll", 0x21d00, 0x3b18c, "controlresource", inputs)
        },
        run_value,
    );
}

const RESOURCE_DEVICE: u32 = 0x3000;
const RESOURCE_DESCRIPTOR: u32 = 0x4000;
const RESOURCE_NODE: u32 = 0x5000;
const RESOURCE_TABLE: u32 = 0x2000;
const RESOURCE_OWNER: u32 = 0x1000_0000;

struct LiveResource {
    state: u32,
    descriptor: u32,
    coefficient: u32,
    multiplier: u32,
    answer: u32,
    replace_descriptor: bool,
    write_answer: bool,
    fail_query: bool,
    events: Vec<(u32, u32, u32)>,
    outputs: [u32; 2],
}

impl LiveResource {
    fn new() -> Self {
        Self {
            state: 1,
            descriptor: RESOURCE_DESCRIPTOR,
            coefficient: 0x3f00_0000,
            multiplier: 0xdead_beef,
            answer: 0x3f80_0000,
            replace_descriptor: false,
            write_answer: true,
            fail_query: false,
            events: Vec::new(),
            outputs: [0; 2],
        }
    }
}

impl crate::control::ResourceDeviceHost for LiveResource {
    type Error = ();

    fn read_word(&mut self, address: u32) -> Result<u32, ()> {
        self.events.push((0, address, 0));
        match address {
            a if a == RESOURCE_DEVICE + 4 => Ok(0x6000),
            a if a == RESOURCE_DEVICE + 0x44 => Ok(RESOURCE_NODE),
            a if a == RESOURCE_DEVICE + 0x48 => Ok(self.descriptor),
            a if a == RESOURCE_DEVICE + 0x4c => Ok(self.multiplier),
            a if a == RESOURCE_DEVICE + 0x50 => Ok(self.state),
            a if a == RESOURCE_DESCRIPTOR + 0x20 => Ok(self.coefficient),
            _ => Err(()),
        }
    }

    fn write_word(&mut self, address: u32, value: u32) -> Result<(), ()> {
        self.events.push((2, address, value));
        if address != RESOURCE_DEVICE + 0x4c {
            return Err(());
        }
        self.multiplier = value;
        Ok(())
    }

    fn query(
        &mut self,
        node: u32,
        key: u32,
        selector: u32,
        value: &mut u32,
        stack: &mut crate::X87Stack,
    ) -> Result<(), ()> {
        assert_eq!(
            (node, key, selector, *value),
            (RESOURCE_NODE, 0x6000, 1, RESOURCE_DEVICE)
        );
        self.events.push((1, node, key));
        if self.fail_query {
            stack.fld_m32(1);
            stack.fstp_st0();
            return Err(());
        }
        if self.write_answer {
            *value = self.answer;
        }
        if self.replace_descriptor {
            self.descriptor = RESOURCE_DESCRIPTOR;
        }
        Ok(())
    }
}

#[test]
fn base_resource_device_uses_live_gate_and_extended_rate() {
    use crate::control::{default_rate_21860, update_multiplier_21890};
    use crate::X87Stack;

    let mut host = LiveResource::new();
    host.descriptor = 0x7000;
    host.replace_descriptor = true;
    host.coefficient = 0xbf00_0000;
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(0x4000_0000);
    let caller = stack;

    // The live result is +2^-150. Storing it to binary32 would produce +0.
    default_rate_21860(&mut host, RESOURCE_DEVICE, 1, &mut stack).unwrap();
    let mut raw = [0_u8; 16];
    raw[..10].copy_from_slice(&stack.st[0]);
    assert_eq!(u128::from_le_bytes(raw), 0x3f69_8000_0000_0000_0000);
    assert_eq!(stack.st[1], caller.st[0]);
    assert_eq!(stack.fstp_m32(), 0);
    assert_eq!(stack.st[0], caller.st[0]);
    assert_eq!(stack.tags, caller.tags);
    assert_eq!(
        host.events,
        [
            (0, RESOURCE_DEVICE + 0x50, 0),
            (0, RESOURCE_DEVICE + 0x44, 0),
            (0, RESOURCE_DEVICE + 4, 0),
            (1, RESOURCE_NODE, 0x6000),
            (0, RESOURCE_DEVICE + 0x48, 0),
            (0, RESOURCE_DESCRIPTOR + 0x20, 0),
        ]
    );

    host.events.clear();
    assert_eq!(
        update_multiplier_21890(&mut host, RESOURCE_DEVICE, 0x7f81_2345, &mut stack),
        Ok(0)
    );
    assert_eq!(host.multiplier, 0x7f81_2345);
    assert_eq!(
        host.events.last(),
        Some(&(2, RESOURCE_DEVICE + 0x4c, 0x7f81_2345))
    );

    for answer in [0, 0x8000_0000, 0x7fc0_1234] {
        host.answer = answer;
        host.events.clear();
        assert_eq!(
            update_multiplier_21890(&mut host, RESOURCE_DEVICE, 0, &mut stack),
            Ok(1)
        );
        assert_eq!(host.multiplier, 0x7f81_2345);
        assert!(!host.events.iter().any(|event| event.0 == 2));
        default_rate_21860(&mut host, RESOURCE_DEVICE, 0x3f80_0000, &mut stack).unwrap();
        assert_eq!(stack.fstp_m32(), 0);
    }

    host.state = 0;
    host.events.clear();
    assert_eq!(
        update_multiplier_21890(&mut host, RESOURCE_DEVICE, 0, &mut stack),
        Ok(0)
    );
    default_rate_21860(&mut host, RESOURCE_DEVICE, 0x3f80_0000, &mut stack).unwrap();
    assert_eq!(stack.fstp_m32(), 0);
    assert_eq!(host.events, [(0, RESOURCE_DEVICE + 0x50, 0); 2]);
    assert_eq!(stack.st[0], caller.st[0]);
}

impl crate::control::pose::physical_budget::PhysicalBudgetHost for LiveResource {
    type Error = ();

    fn read_word(
        &mut self,
        _: &crate::control::owner_init::ControlInitImage,
        address: u32,
    ) -> Result<u32, ()> {
        if address == RESOURCE_TABLE {
            Ok(RESOURCE_DEVICE)
        } else {
            crate::control::ResourceDeviceHost::read_word(self, address)
        }
    }

    fn write_word(
        &mut self,
        _: &mut crate::control::owner_init::ControlInitImage,
        address: u32,
        value: u32,
    ) -> Result<(), ()> {
        let index = match address.wrapping_sub(RESOURCE_OWNER) {
            0x5dc => 0,
            0x5e0 => 1,
            _ => return Err(()),
        };
        self.outputs[index] = value;
        Ok(())
    }

    fn rate(
        &mut self,
        _: &mut crate::control::owner_init::ControlInitImage,
        device: u32,
        seconds: u32,
        _: &mut [u32; 6],
        stack: &mut crate::X87Stack,
    ) -> Result<(), ()> {
        assert_eq!(device, RESOURCE_DEVICE);
        self.events.push((3, device, seconds));
        crate::control::default_rate_21860(self, device, seconds, stack)
    }

    fn category(
        &mut self,
        _: &mut crate::control::owner_init::ControlInitImage,
        ordinal: u32,
        _: &mut [u32; 6],
        _: &mut crate::X87Stack,
    ) -> Result<u32, ()> {
        self.events.push((4, ordinal, 0));
        Ok(0)
    }

    fn apply(
        &mut self,
        _: &mut crate::control::owner_init::ControlInitImage,
        device: u32,
        seconds: u32,
        allocation: u32,
        _: &mut [u32; 6],
        stack: &mut crate::X87Stack,
    ) -> Result<(), ()> {
        assert_eq!(device, RESOURCE_DEVICE);
        self.events.push((5, device, seconds));
        crate::control::update_multiplier_21890(self, device, allocation, stack)?;
        Ok(())
    }
}

#[test]
fn physical_budget_calls_the_base_device_on_the_same_stack() {
    use crate::control::pose::physical_budget::update_physical_budget_2d340;
    use crate::X87Stack;
    use std::num::NonZeroU32;

    let mut owner = [0; std::mem::size_of::<crate::control::owner_init::ControlInitImage>() / 4];
    owner[0x5bc / 4] = RESOURCE_TABLE;
    owner[0x5c0 / 4] = 1;
    let mut scratch = [0xdead_beef; 6];
    let mut host = LiveResource::new();
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(0xc000_0000);
    let caller = stack;
    update_physical_budget_2d340(
        &mut owner,
        NonZeroU32::new(RESOURCE_OWNER).unwrap(),
        0x3f80_0000,
        &mut scratch,
        &mut stack,
        &mut host,
    )
    .unwrap();

    assert_eq!(scratch, [0x8000_0000, 0, 0, 0, 0, 0]);
    assert_eq!(host.multiplier, 0);
    assert_eq!(host.outputs, [0x8000_0000; 2]);
    assert_eq!(stack.st[0], caller.st[0]);
    assert_eq!(stack.tags, caller.tags);
    assert_eq!(host.events.iter().filter(|event| event.0 == 3).count(), 1);
    assert_eq!(host.events.iter().filter(|event| event.0 == 5).count(), 1);
    assert_eq!(host.events.iter().filter(|event| event.0 == 1).count(), 2);
}

#[test]
fn base_resource_device_matches_native_live_stack_vectors() {
    use crate::control::{default_rate_21860, update_multiplier_21890};
    use crate::X87Stack;

    // Captured from GOG Control.dll +21860/+21890 with the actual +3c448
    // table, CW=007f, a live -2 in ST(0), interval 00000001 and descriptor
    // bf000000. The node answers 1, 0 and qNaN. The final case has state 0.
    // Reproduce with tools/oracle/control_resource_live.cpp and its build script.
    let cases = [
        (
            1,
            0x3f80_0000,
            0x3002,
            0x3f69_8000_0000_0000_0000_u128,
            2,
            0x7f81_2345,
        ),
        (1, 0, 0x7000, 0, 2, 0xdead_beef),
        (1, 0x7fc0_1234, 0x7501, 0, 2, 0xdead_beef),
        (0, 0x3f80_0000, 0x3000, 0, 0, 0xdead_beef),
    ];
    for (state, answer, status, expected, queries, multiplier) in cases {
        let mut host = LiveResource::new();
        host.state = state;
        host.answer = answer;
        host.coefficient = 0xbf00_0000;
        let mut stack = X87Stack::EMPTY;
        stack.fld_m32(0xc000_0000);
        let caller = stack;
        default_rate_21860(&mut host, RESOURCE_DEVICE, 1, &mut stack).unwrap();
        let mut raw = [0_u8; 16];
        raw[..10].copy_from_slice(&stack.st[0]);
        assert_eq!(u128::from_le_bytes(raw), expected);
        assert_eq!(stack.status, status);
        assert_eq!(stack.st[1], caller.st[0]);
        assert_eq!(stack.fstp_m32(), 0);
        assert_eq!(stack.st[0], caller.st[0]);
        update_multiplier_21890(&mut host, RESOURCE_DEVICE, 0x7f81_2345, &mut stack).unwrap();
        assert_eq!(host.multiplier, multiplier);
        assert_eq!(
            host.events.iter().filter(|event| event.0 == 1).count(),
            queries
        );
    }
}

#[test]
#[ignore = "requires the x86 control-resource-live probe and GOG Control.dll"]
fn base_resource_device_and_budget_match_native_live_probe() {
    use crate::control::pose::physical_budget::update_physical_budget_2d340;
    use crate::control::{default_rate_21860, update_multiplier_21890};
    use crate::X87Stack;
    use std::fmt::Write as _;
    use std::num::NonZeroU32;

    fn hex(bytes: &[u8]) -> String {
        let mut text = String::new();
        for byte in bytes {
            write!(&mut text, "{byte:02x}").unwrap();
        }
        text
    }

    let mut lines = Vec::new();
    for (i, (state, answer, write_answer)) in [
        (1, 0x3f80_0000, true),
        (1, 0, true),
        (1, 0x7fc0_1234, true),
        (0, 0x3f80_0000, true),
        (1, 0, false),
    ]
    .into_iter()
    .enumerate()
    {
        let mut host = LiveResource::new();
        host.state = state;
        host.answer = answer;
        host.write_answer = write_answer;
        host.coefficient = 0xbf00_0000;
        let mut stack = X87Stack::EMPTY;
        stack.fld_m32(0xc000_0000);
        default_rate_21860(&mut host, RESOURCE_DEVICE, 1, &mut stack).unwrap();
        let status = stack.status;
        let st0 = stack.st[0];
        let st1 = stack.st[1];
        let rounded = stack.fstp_m32();
        let lower = stack.st[0];
        stack.fld_st(0);
        stack.fstp_st0();
        update_multiplier_21890(&mut host, RESOURCE_DEVICE, 0x7f81_2345, &mut stack).unwrap();
        let queries = host.events.iter().filter(|event| event.0 == 1).count();
        lines.push(format!(
            "case={i} sw={status:04x} queries={queries} multiplier={:08x} st0={} st1={} lower={} rounded={rounded:08x} update_sw={:04x} update_st0={}",
            host.multiplier, hex(&st0), hex(&st1), hex(&lower), stack.status, hex(&stack.st[0]),
        ));
    }

    let mut owner = [0; std::mem::size_of::<crate::control::owner_init::ControlInitImage>() / 4];
    owner[0x5bc / 4] = RESOURCE_TABLE;
    owner[0x5c0 / 4] = 1;
    let mut scratch = [0xdead_beef; 6];
    let mut host = LiveResource::new();
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(0xc000_0000);
    update_physical_budget_2d340(
        &mut owner,
        NonZeroU32::new(RESOURCE_OWNER).unwrap(),
        0x3f80_0000,
        &mut scratch,
        &mut stack,
        &mut host,
    )
    .unwrap();
    let queries = host.events.iter().filter(|event| event.0 == 1).count();
    let categories = host.events.iter().filter(|event| event.0 == 4).count();
    lines.push(format!(
        "budget sw={:04x} queries={queries} categories={categories} multiplier={:08x} scratch={:08x},{:08x},{:08x},{:08x},{:08x},{:08x} outputs={:08x},{:08x} st0={}",
        stack.status, host.multiplier, scratch[0], scratch[1], scratch[2],
        scratch[3], scratch[4], scratch[5], host.outputs[0], host.outputs[1], hex(&stack.st[0]),
    ));

    let exe = std::env::var_os("FPARKAN_CONTROL_RESOURCE_LIVE_ORACLE").expect("oracle executable");
    let dll = std::env::var_os("FPARKAN_CONTROL_DLL").expect("Control.dll path");
    let output = std::process::Command::new(exe).arg(dll).output().unwrap();
    assert!(
        output.status.success(),
        "native probe failed: {:?}",
        output.status
    );
    let native = String::from_utf8(output.stdout).unwrap();
    assert_eq!(native.lines().map(str::trim_end).collect::<Vec<_>>(), lines);
}

#[test]
fn resource_gate_preserves_unwritten_local_and_failed_callback_stack() {
    use crate::control::{default_rate_21860, resource_gate_21820, update_multiplier_21890};
    use crate::X87Stack;

    let mut host = LiveResource::new();
    host.write_answer = false;
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(0x4000_0000);
    let caller = stack;
    assert_eq!(
        resource_gate_21820(&mut host, RESOURCE_DEVICE, &mut stack),
        Ok(0)
    );
    assert_eq!(stack.tags, caller.tags);
    assert_eq!(stack.st[0], caller.st[0]);
    assert_eq!(stack.status & 0x3f, 2);

    for update in [false, true] {
        let mut host = LiveResource::new();
        host.fail_query = true;
        let mut stack = X87Stack::EMPTY;
        stack.fld_m32(0x4000_0000);
        let caller = stack;
        let result = if update {
            update_multiplier_21890(&mut host, RESOURCE_DEVICE, 0x1234, &mut stack).map(|_| ())
        } else {
            default_rate_21860(&mut host, RESOURCE_DEVICE, 0x3f80_0000, &mut stack)
        };
        assert_eq!(result, Err(()));
        assert_eq!(stack.tags, caller.tags);
        assert_eq!(stack.st[0], caller.st[0]);
        assert_eq!(stack.status & 0x3f, 2);
        assert_eq!(host.multiplier, 0xdead_beef);
        assert_eq!(host.events.last(), Some(&(1, RESOURCE_NODE, 0x6000)));
    }
}
