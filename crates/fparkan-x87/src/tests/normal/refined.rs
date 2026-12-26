use super::*;
use crate::X87Stack;

fn refined_packet(value: u32, scratch: u32, mode: u32) -> Vec<u8> {
    let mut bytes = packet(0x1d690, 0, mode);
    bytes[8..12].copy_from_slice(&scratch.to_le_bytes());
    bytes[12..16].copy_from_slice(&value.to_le_bytes());
    bytes
}

#[test]
fn register_scratch_and_caller_stack() {
    // Captured Ngi32+0x1d690 results, with an initially empty x87 stack.
    #[rustfmt::skip]
    let cases = [
        (0x0000_0000, 0xffc0_0000, 0x1f81, 0xffffc000000000000000_u128),
        (0x8000_0000, 0xffc0_0000, 0x1f81, 0xffffc000000000000000),
        (0x0000_0001, 0xff80_0000, 0x1f82, 0xffff8000000000000000),
        (0x7fc0_1234, 0x7fc0_1234, 0x1f80, 0x7fffc012340000000000),
        (0x7f80_7777, 0x7fc0_7777, 0x1f81, 0x7fffc077770000000000),
        (0xbf80_0000, 0xffc0_0000, 0x1f80, 0xffffc000000000000000),
    ];
    for (value, expected, final_mxcsr, real) in cases {
        let mut scratch = 0x1234_5678;
        let mut mxcsr = 0x1f80;
        let (result, status) = rsqrt_1d690(value, &mut scratch, &mut mxcsr);
        assert_eq!(scratch, expected, "{value:08x}");
        assert_eq!(mxcsr, final_mxcsr, "{value:08x}");
        assert_eq!(status, 0x3800, "{value:08x}");
        assert_eq!(result, real.to_le_bytes()[..10], "{value:08x}");
    }

    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(0x3f80_0000);
    let prior = stack.st[0];
    let mut scratch = 0;
    let mut mxcsr = 0x1f80;
    rsqrt_1d690_stack(&mut stack, 0, &mut scratch, &mut mxcsr);
    assert_eq!(stack.status & 0x3800, 0x3000);
    assert_eq!(stack.st[1], prior);
    assert_eq!(scratch, 0xffc0_0000);
    assert_eq!(mxcsr, 0x1f81);

    let mut rough = 0;
    let mut rough_mxcsr = 0x1f80;
    rsqrt_1d6d0(0, &mut rough, &TABLE, &mut rough_mxcsr);
    assert_eq!(rough, 0x7f80_0000);
    assert_eq!(rough_mxcsr, 0x1f80);
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    crate::oracle::original_results("Ngi32.dll", 0x1d690, 0x3a058, "normal", inputs)
}

#[test]
#[ignore = "requires GOG Ngi32.dll and the Windows x86 oracle"]
fn fixed_matches_original() {
    let inputs: Vec<_> = [0x1f80, 0x9f80]
        .into_iter()
        .flat_map(|mode| {
            VECTORS
                .iter()
                .map(|v| v[0])
                .chain([0x3c80_0000])
                .map(move |value| refined_packet(value, 0x1234_5678, mode))
        })
        .collect();
    for (i, (input, (code, expected))) in inputs.iter().zip(original(&inputs)).enumerate() {
        let mut actual = input.clone();
        assert_eq!(run(0x1d690, &mut actual), code);
        assert_eq!(actual, expected, "fixed case {i}");
    }
}

fn generated(seed: u64) {
    use crate::property;
    use proptest::prelude::*;
    let value = prop_oneof![
        5 => any::<u32>(),
        3 => any::<u32>().prop_map(|v| (v & 0x007f_ffff) | 0x3f00_0000),
        4 => proptest::sample::select(vec![
            0, 0x8000_0000, 1, 0x8000_0001, 0x007f_ffff, 0x0080_0000,
            0x3c80_0000, 0x3f80_0000, 0x4000_0000, 0x7f7f_ffff, 0xff7f_ffff,
            0x7f80_0000, 0xff80_0000, 0x7fc0_1234, 0xffc0_5678, 0x7f80_7777, 0xff80_2345,
        ]),
    ];
    property::compare(
        "Ngi32.dll RVA 0x1d690",
        seed,
        1024,
        (value, any::<u32>(), any::<bool>(), 0u32..64),
        |(value, scratch, flush, sticky)| {
            refined_packet(
                value,
                scratch,
                (if flush { 0x9f80 } else { 0x1f80 }) | sticky,
            )
        },
        original,
        |bytes| run(0x1d690, bytes),
    );
}

#[test]
#[ignore = "requires GOG Ngi32.dll and the Windows x86 oracle"]
fn generated_matches_original() {
    generated(crate::property::seed(0x1d690));
    generated(0);
    generated(u64::MAX);
}
