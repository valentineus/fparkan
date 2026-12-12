use crate::{ai, behavior, control, effect, oracle::compare_abi, Real};

type ExpFraction = fn(Real, u8, &mut u8, &mut [u8; 24]) -> (Real, Option<Real>, u16);
type ExpZero = fn(Real) -> (Real, u16);

// GOG module hashes are recorded in docs/reference/original-binaries.md.
const FRACTION_MODULES: [(&str, u32, ExpFraction); 4] = [
    ("ai.dll", 0x2b63e, ai::exp_fraction),
    ("Behavior.dll", 0x519ee, behavior::exp_fraction),
    ("Control.dll", 0x3506e, control::exp_fraction),
    ("Effect.dll", 0x1613e, effect::exp_fraction),
];

const ZERO_MODULES: [(&str, u32, ExpZero); 4] = [
    ("ai.dll", 0x23b56, ai::exp_zero),
    ("Behavior.dll", 0x506d6, behavior::exp_zero),
    ("Control.dll", 0x343b6, control::exp_zero),
    ("Effect.dll", 0x162f6, effect::exp_zero),
];

// Input ST(0), CH, then captured DL, ST(0), ST(1), final SW, frame word and
// frame byte 16. An absent ST(1) records the return through the outer caller.
type Vector = (u128, u8, u8, u128, Option<u128>, u16, u16, u8);

#[rustfmt::skip]
const VECTORS: [Vector; 24] = [
    (0x0000_0000_0000_0000_0000, 0x00, 0x70, 0x0000_0000_0000_0000_0000, Some(0x0000_0000_0000_0000_0000), 0x7000, 0x7000, 0xa5),
    (0x8000_0000_0000_0000_0000, 0x00, 0x70, 0x0000_0000_0000_0000_0000, Some(0x8000_0000_0000_0000_0000), 0x7000, 0x7000, 0xa5),
    (0x3ffe_8000_0000_0000_0000, 0x00, 0x70, 0x3ffd_d413_cccf_e779_9211, Some(0x0000_0000_0000_0000_0000), 0x3020, 0x3020, 0xa5),
    (0xbffe_8000_0000_0000_0000, 0x00, 0x70, 0x3ffd_d413_cccf_e779_9211, Some(0x8000_0000_0000_0000_0000), 0x3120, 0x3120, 0xa5),
    (0x3fff_c000_0000_0000_0000, 0x00, 0x30, 0x3ffd_d413_cccf_e779_9211, Some(0x4000_8000_0000_0000_0000), 0x3120, 0x3120, 0xa5),
    (0xbfff_c000_0000_0000_0000, 0x00, 0x31, 0x3ffd_d413_cccf_e779_9211, Some(0xc000_8000_0000_0000_0000), 0x3020, 0x3020, 0xa5),
    (0x4000_a000_0000_0000_0000, 0x00, 0x30, 0x3ffd_d413_cccf_e779_9211, Some(0x4000_8000_0000_0000_0000), 0x3020, 0x3020, 0xa5),
    (0xc000_b000_0000_0000_0000, 0x00, 0x31, 0x3ffc_c1bf_828c_6dc5_4b7a, Some(0xc000_c000_0000_0000_0000), 0x3020, 0x3020, 0xa5),
    (0x3fff_8000_0000_0000_0001, 0x00, 0x30, 0x3fbf_b172_17f7_d1cf_79ac, Some(0x3fff_8000_0000_0000_0000), 0x3020, 0x3020, 0xa5),
    (0x3fff_8000_0000_0000_0000, 0x00, 0x30, 0x0000_0000_0000_0000_0000, Some(0x3fff_8000_0000_0000_0000), 0x7000, 0x7000, 0xa5),
    (0x0000_0000_0000_0000_0001, 0x00, 0x70, 0x0000_0000_0000_0000_0000, Some(0x0000_0000_0000_0000_0000), 0x7032, 0x7032, 0xa5),
    (0x8000_0000_0000_0000_0001, 0x00, 0x70, 0x0000_0000_0000_0000_0000, Some(0x8000_0000_0000_0000_0000), 0x7032, 0x7032, 0xa5),
    // Immediately below, at, and immediately above the cutoff.
    (0x400d_fffe_ffff_ffff_ffff, 0x00, 0x30, 0x3ffd_d413_cccf_e779_9211, Some(0x400d_fffe_0000_0000_0000), 0x3020, 0x3020, 0xa5),
    (0x400d_ffff_0000_0000_0000, 0x00, 0x78, 0x7fff_8000_0000_0000_0000, None, 0x3800, 0x3800, 0xa5),
    (0x400d_ffff_0000_0000_0000, 0x80, 0x78, 0xffff_8000_0000_0000_0000, None, 0x3800, 0x3800, 0xa5),
    (0xc00d_ffff_0000_0000_0000, 0x80, 0x78, 0x0000_0000_0000_0000_0000, None, 0x3900, 0x3900, 0x04),
    (0x400d_ffff_0000_0000_0001, 0x00, 0x78, 0x7fff_8000_0000_0000_0000, None, 0x3800, 0x3800, 0xa5),
    (0xc00d_ffff_0000_0000_0001, 0x00, 0x78, 0x0000_0000_0000_0000_0000, None, 0x3900, 0x3900, 0x04),
    // Infinities, quiet and signaling NaNs, and an unsupported encoding.
    (0x7fff_8000_0000_0000_0000, 0x80, 0x78, 0xffff_8000_0000_0000_0000, None, 0x3800, 0x3800, 0xa5),
    (0xffff_8000_0000_0000_0000, 0x00, 0x78, 0x0000_0000_0000_0000_0000, None, 0x3900, 0x3900, 0x04),
    (0x7fff_c000_0000_0000_0123, 0x80, 0x78, 0x0000_0000_0000_0000_0000, None, 0x7d01, 0x7d01, 0x04),
    (0x7fff_8000_0000_0000_0001, 0x00, 0x78, 0x0000_0000_0000_0000_0000, None, 0x7d01, 0x7d01, 0x04),
    (0x3fff_0000_0000_0000_0001, 0x00, 0x78, 0x0000_0000_0000_0000_0000, None, 0x7d01, 0x7d01, 0x04),
    // The rounded F2XM1 result changes C1 after the frame captures SW.
    (0x3ffd_aaaa_aaaa_aaaa_aaab, 0x00, 0x70, 0x3ffd_8514_5f7c_3414_ecbf, Some(0x0000_0000_0000_0000_0000), 0x3220, 0x3020, 0xa5),
];

fn real(bits: u128) -> Real {
    bits.to_le_bytes()[..10].try_into().unwrap()
}

fn input_packet(value: u128, ch: u8) -> [u8; 64] {
    let mut packet = [0xa5; 64];
    packet[..10].copy_from_slice(&real(value));
    packet[10] = ch;
    packet[12..16].copy_from_slice(&0x1234_5678_u32.to_le_bytes());
    packet
}

fn fraction_packet(packet: &mut [u8], exp_fraction: ExpFraction) -> u32 {
    let value = packet[..10].try_into().unwrap();
    let ch = packet[10];
    let (registers, frame) = packet.split_at_mut(40);
    let (st0, st1, status) = exp_fraction(value, ch, &mut registers[12], frame.try_into().unwrap());
    registers[16..26].copy_from_slice(&st0);
    if let Some(st1) = st1 {
        registers[26..36].copy_from_slice(&st1);
    }
    registers[36..38].copy_from_slice(&status.to_le_bytes());
    u32::from(st1.is_none())
}

fn zero_packet(packet: &mut [u8], exp_zero: ExpZero) -> u32 {
    let (st0, status) = exp_zero(packet[..10].try_into().unwrap());
    packet[16..26].copy_from_slice(&st0);
    packet[36..38].copy_from_slice(&status.to_le_bytes());
    0
}

#[test]
fn exp_fraction_matches_captured_packets() {
    for (module, rva, exp_fraction) in FRACTION_MODULES {
        for (index, (value, ch, dl, st0, st1, status, frame_word, frame_flag)) in
            VECTORS.into_iter().enumerate()
        {
            let mut packet = input_packet(value, ch);
            let mut expected = packet;
            expected[12] = dl;
            expected[16..26].copy_from_slice(&real(st0));
            if let Some(st1) = st1 {
                expected[26..36].copy_from_slice(&real(st1));
            }
            expected[36..38].copy_from_slice(&status.to_le_bytes());
            expected[40..42].copy_from_slice(&frame_word.to_le_bytes());
            expected[56] = frame_flag;

            let returned = fraction_packet(&mut packet, exp_fraction);
            assert_eq!(
                (returned, packet),
                (u32::from(st1.is_none()), expected),
                "{module} RVA {rva:#x}, vector {index}, ST(0) {value:#022x}, CH {ch:#04x}",
            );
        }
    }
}

#[test]
fn exp_zero_matches_captured_packets() {
    for (module, rva, exp_zero) in ZERO_MODULES {
        for (index, (value, ch, ..)) in VECTORS.into_iter().enumerate() {
            let mut packet = input_packet(value, ch);
            let mut expected = packet;
            // All captured returns contain +0 and SW 0x3800.
            expected[16..26].fill(0);
            expected[36..38].copy_from_slice(&0x3800_u16.to_le_bytes());

            let returned = zero_packet(&mut packet, exp_zero);
            assert_eq!(
                (returned, packet),
                (0, expected),
                "{module} RVA {rva:#x}, vector {index}, ST(0) {value:#022x}, CH {ch:#04x}",
            );
        }
    }
}

fn live_inputs() -> Vec<Vec<u8>> {
    VECTORS
        .into_iter()
        .map(|(value, ch, ..)| input_packet(value, ch).to_vec())
        .collect()
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn exp_fraction_matches_original() {
    let inputs = live_inputs();
    for (module, rva, exp_fraction) in FRACTION_MODULES {
        compare_abi(module, rva, 0, "expfraction", &inputs, |packet| {
            fraction_packet(packet, exp_fraction)
        });
    }
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn exp_zero_matches_original() {
    let inputs = live_inputs();
    for (module, rva, exp_zero) in ZERO_MODULES {
        compare_abi(module, rva, 0, "expzero", &inputs, |packet| {
            zero_packet(packet, exp_zero)
        });
    }
}
