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
