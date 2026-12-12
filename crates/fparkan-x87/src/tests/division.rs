use crate::{ai, behavior, control, effect, oracle::compare_abi, Real, X87Stack};

type DivCore = fn(&mut [u8; 44], &mut X87Stack) -> u32;
type DivPair = fn(&mut [u8; 44], &mut X87Stack, u32) -> u32;

#[derive(Clone, Copy)]
enum Division {
    Core(DivCore),
    Pair(DivPair),
    Reverse(DivPair),
    Save(DivPair),
    ReverseSave(DivPair),
}

type Entry = (u32, Division);

// GOG module hashes are recorded in docs/reference/original-binaries.md.
const MODULES: [(&str, [Entry; 5]); 4] = [
    (
        "ai.dll",
        [
            (0x31af0, Division::Core(ai::division::fdiv_core)),
            (0x320a6, Division::Pair(ai::division::fdiv_pair)),
            (0x320b9, Division::Reverse(ai::division::fdiv_reverse)),
            (0x322cc, Division::Save(ai::division::fdiv_save)),
            (
                0x322e1,
                Division::ReverseSave(ai::division::fdiv_reverse_save),
            ),
        ],
    ),
    (
        "Behavior.dll",
        [
            (0x55340, Division::Core(behavior::division::fdiv_core)),
            (0x558f6, Division::Pair(behavior::division::fdiv_pair)),
            (0x55909, Division::Reverse(behavior::division::fdiv_reverse)),
            (0x55b1c, Division::Save(behavior::division::fdiv_save)),
            (
                0x55b31,
                Division::ReverseSave(behavior::division::fdiv_reverse_save),
            ),
        ],
    ),
    (
        "Control.dll",
        [
            (0x37d10, Division::Core(control::division::fdiv_core)),
            (0x382c6, Division::Pair(control::division::fdiv_pair)),
            (0x382d9, Division::Reverse(control::division::fdiv_reverse)),
            (0x384ec, Division::Save(control::division::fdiv_save)),
            (
                0x38501,
                Division::ReverseSave(control::division::fdiv_reverse_save),
            ),
        ],
    ),
    (
        "Effect.dll",
        [
            (0x19ab0, Division::Core(effect::division::fdiv_core)),
            (0x1a066, Division::Pair(effect::division::fdiv_pair)),
            (0x1a079, Division::Reverse(effect::division::fdiv_reverse)),
            (0x1a28c, Division::Save(effect::division::fdiv_save)),
            (
                0x1a2a1,
                Division::ReverseSave(effect::division::fdiv_reverse_save),
            ),
        ],
    ),
];

// Input divisor and numerator. The captured output records ST(0), SW, EAX,
// a replacement for the frame divisor, and whether the frame contains both CWs.
type Vector = (u128, u128, u128, u16, u32, Option<u128>, bool);

#[rustfmt::skip]
const VECTORS: [Vector; 42] = [
    // Ordinary values, signed zeros, infinities, NaNs and an unsupported encoding.
    (0x4000_c000_0000_0000_0000, 0x3fff_8000_0000_0000_0000, 0x3ffd_aaaa_ab00_0000_0000, 0x3a20, 0x8e00_0000, None, false),
    (0x3fff_8000_0000_0000_0000, 0x4000_c000_0000_0000_0000, 0x4000_c000_0000_0000_0000, 0x3800, 0x0e00_0000, None, false),
    (0xbfff_8000_0000_0000_0000, 0x4000_8000_0000_0000_0000, 0xc000_8000_0000_0000_0000, 0x3800, 0x0e00_0000, None, false),
    (0x0000_0000_0000_0000_0000, 0x3fff_8000_0000_0000_0000, 0x7fff_8000_0000_0000_0000, 0x3804, 0x0000_0000, None, false),
    (0x8000_0000_0000_0000_0000, 0x3fff_8000_0000_0000_0000, 0xffff_8000_0000_0000_0000, 0x3804, 0x0000_0000, None, false),
    (0x0000_0000_0000_0000_0000, 0x0000_0000_0000_0000_0000, 0xffff_c000_0000_0000_0000, 0x3801, 0x0000_0000, None, false),
    (0x7fff_8000_0000_0000_0000, 0x3fff_8000_0000_0000_0000, 0x0000_0000_0000_0000_0000, 0x3800, 0x0e00_0000, None, false),
    (0x7fff_c000_0000_0000_0123, 0x3fff_8000_0000_0000_0000, 0x7fff_c000_0000_0000_0123, 0x3800, 0x8e00_0000, None, false),
    (0x7fff_8000_0000_0000_0001, 0x3fff_8000_0000_0000_0000, 0x7fff_c000_0000_0000_0001, 0x3801, 0x0e00_0000, None, false),
    (0x3fff_0000_0000_0000_0001, 0x3fff_8000_0000_0000_0000, 0xffff_c000_0000_0000_0000, 0x3801, 0x0000_3fff, None, false),
    // Both scale factors and the exponent guards.
    (0x3fff_8f00_0000_0000_0000, 0x3fff_8000_0000_0000_0000, 0x3ffe_e525_9800_0000_0000, 0x3820, 0x0000_3fff, None, true),
    (0x3fff_8f00_0000_0000_0000, 0x0001_8000_0000_0000_0000, 0x0000_7292_cc00_0000_0000, 0x3830, 0x0000_0001, None, true),
    (0xbfff_8f00_0000_0000_0000, 0xc000_c000_0000_0000_0000, 0x4000_abdc_3200_0000_0000, 0x3820, 0x0000_4000, None, true),
    (0x0000_8f00_0000_0000_0000, 0x4000_c000_0000_0000_0000, 0x7ffe_abdc_3200_0000_0000, 0x3822, 0x0000_0000, None, false),
    (0x7fff_8f00_0000_0000_0000, 0x3fff_8000_0000_0000_0000, 0x7fff_cf00_0000_0000_0000, 0x3801, 0x0000_7fff, None, false),
    // All sixteen significand table indices.
    (0x3fff_8700_0000_0000_0001, 0x4000_c000_0000_0000_0000, 0x4000_b60b_6100_0000_0000, 0x3a20, 0x0000_0000, None, false),
    (0x3fff_8f00_0000_0000_0001, 0x4000_c000_0000_0000_0000, 0x4000_abdc_3200_0000_0000, 0x3820, 0x0000_4000, None, true),
    (0x3fff_9700_0000_0000_0001, 0x4000_c000_0000_0000_0000, 0x4000_a2c1_4600_0000_0000, 0x3a20, 0x0000_0002, None, false),
    (0x3fff_9f00_0000_0000_0001, 0x4000_c000_0000_0000_0000, 0x4000_9a90_e800_0000_0000, 0x3a20, 0x0000_0003, None, false),
    (0x3fff_a700_0000_0000_0001, 0x4000_c000_0000_0000_0000, 0x4000_9329_6400_0000_0000, 0x3a20, 0x0000_4000, None, true),
    (0x3fff_af00_0000_0000_0001, 0x4000_c000_0000_0000_0000, 0x4000_8c6f_2d00_0000_0000, 0x3820, 0x0000_0005, None, false),
    (0x3fff_b700_0000_0000_0001, 0x4000_c000_0000_0000_0000, 0x4000_864b_8a00_0000_0000, 0x3820, 0x0000_0006, None, false),
    (0x3fff_bf00_0000_0000_0001, 0x4000_c000_0000_0000_0000, 0x4000_80ab_8f00_0000_0000, 0x3820, 0x0000_4000, None, true),
    (0x3fff_c700_0000_0000_0001, 0x4000_c000_0000_0000_0000, 0x3fff_f6fe_b700_0000_0000, 0x3a20, 0x0000_0008, None, false),
    (0x3fff_cf00_0000_0000_0001, 0x4000_c000_0000_0000_0000, 0x3fff_ed73_0400_0000_0000, 0x3a20, 0x0000_0009, None, false),
    (0x3fff_d700_0000_0000_0001, 0x4000_c000_0000_0000_0000, 0x3fff_e49d_2c00_0000_0000, 0x3820, 0x0000_4000, None, true),
    (0x3fff_df00_0000_0000_0001, 0x4000_c000_0000_0000_0000, 0x3fff_dc69_9d00_0000_0000, 0x3820, 0x0000_000b, None, false),
    (0x3fff_e700_0000_0000_0001, 0x4000_c000_0000_0000_0000, 0x3fff_d4c7_7b00_0000_0000, 0x3820, 0x0000_000c, None, false),
    (0x3fff_ef00_0000_0000_0001, 0x4000_c000_0000_0000_0000, 0x3fff_cda8_2b00_0000_0000, 0x3a20, 0x0000_4000, None, true),
    (0x3fff_f700_0000_0000_0001, 0x4000_c000_0000_0000_0000, 0x3fff_c6fe_f700_0000_0000, 0x3a20, 0x0000_000e, None, false),
    (0x3fff_ff00_0000_0000_0001, 0x4000_c000_0000_0000_0000, 0x3fff_c0c0_c100_0000_0000, 0x3a20, 0x0000_000f, None, false),
    // Subnormal divisors, including normalization and both restore paths.
    (0x0000_0000_0000_0000_0001, 0x3fff_8000_0000_0000_0000, 0x7fff_8000_0000_0000_0000, 0x3a2a, 0x0e00_0000, Some(0x0001_8000_0000_0000_0000), true),
    (0x0000_0000_0000_0000_0001, 0x0000_0000_0000_0000_0001, 0x3fff_8000_0000_0000_0000, 0x3802, 0x0e00_0000, Some(0x0001_8000_0000_0000_0000), true),
    (0x0000_0000_0000_0000_0001, 0x0000_0000_0000_0000_0000, 0x0000_0000_0000_0000_0000, 0x3802, 0x0e00_0000, Some(0x0001_8000_0000_0000_0000), true),
    (0x0000_0000_0000_0000_0001, 0x7fff_8000_0000_0000_0000, 0x7fff_8000_0000_0000_0000, 0x3802, 0x0000_7fff, None, true),
    (0x0000_0000_0000_0000_0001, 0x3fff_0000_0000_0000_0001, 0xffff_c000_0000_0000_0000, 0x3801, 0x0000_0000, None, true),
    (0x0000_0000_0000_0000_0001, 0x0000_8000_0000_0000_0000, 0x403e_8000_0000_0000_0000, 0x3802, 0x0000_0000, None, true),
    (0x0000_0000_0000_0000_0001, 0xbfff_8000_0000_0000_0000, 0xffff_8000_0000_0000_0000, 0x3a2a, 0x0e00_0000, Some(0x0001_8000_0000_0000_0000), true),
    (0x0000_4780_0000_0000_0000, 0x3fff_8000_0000_0000_0000, 0x7ffd_e525_9800_0000_0000, 0x3822, 0x0000_3fff, Some(0x003f_8f00_0000_0000_0000), true),
    (0x0000_7fff_ffff_ffff_ffff, 0x4000_c000_0000_0000_0000, 0x7ffe_c000_0000_0000_0000, 0x3822, 0x0000_000f, Some(0x003f_ffff_ffff_ffff_fffe), true),
    // High exponents and a significand outside the table test.
    (0x7ffe_ef00_0000_0000_0001, 0x7ffe_ffff_ffff_ffff_ffff, 0x3fff_891a_c700_0000_0000, 0x3820, 0x0000_7ffe, None, true),
    (0x3fff_ffff_0000_0000_0000, 0x3fff_8f00_0000_0000_0001, 0x3ffe_8f00_8f00_0000_0000, 0x3820, 0x0000_000f, None, false),
];

// All input packets carry this EAX, and the saved variants return it.
const INPUT_EAX: u32 = 0x1234_5678;

fn real(bits: u128) -> Real {
    bits.to_le_bytes()[..10].try_into().unwrap()
}

impl Division {
    fn abi(self) -> &'static str {
        match self {
            Self::Core(_) => "divcore",
            Self::Pair(_) | Self::Reverse(_) => "divpair",
            Self::Save(_) | Self::ReverseSave(_) => "divsave",
        }
    }

    fn packet_arguments(self, divisor: Real, numerator: Real) -> [u8; 88] {
        let mut packet = [0xa5; 88];
        let (st0, st1) = match self {
            Self::Reverse(_) | Self::ReverseSave(_) => (numerator, divisor),
            _ => (divisor, numerator),
        };
        packet[44..54].copy_from_slice(&st0);
        packet[54..64].copy_from_slice(&st1);
        packet[64..68].copy_from_slice(&INPUT_EAX.to_le_bytes());
        packet
    }

    fn input_packet(self, divisor: Real, numerator: Real) -> [u8; 88] {
        let mut packet = self.packet_arguments(divisor, numerator);
        if let Self::Core(_) = self {
            packet[..10].copy_from_slice(&divisor);
            packet[12..22].copy_from_slice(&numerator);
        }
        packet
    }

    fn run_packet(self, packet: &mut [u8]) -> u32 {
        let (frame, registers) = packet.split_at_mut(44);
        let frame = frame.try_into().unwrap();
        let mut stack = X87Stack {
            status: 0,
            tags: 0xffff,
            st: [[0; 10]; 8],
        };
        let eax = match self {
            Self::Core(divide) => divide(frame, &mut stack),
            Self::Pair(divide)
            | Self::Reverse(divide)
            | Self::Save(divide)
            | Self::ReverseSave(divide) => {
                stack.status = 0x3000;
                stack.tags = 0x0fff;
                stack.st[0].copy_from_slice(&registers[..10]);
                stack.st[1].copy_from_slice(&registers[10..20]);
                let eax = u32::from_le_bytes(registers[20..24].try_into().unwrap());
                divide(frame, &mut stack, eax)
            }
        };
        registers[28..38].copy_from_slice(&stack.st[0]);
        registers[38..40].copy_from_slice(&stack.status.to_le_bytes());
        eax
    }
}

#[test]
fn fdiv_matches_captured_packets() {
    for (module, entries) in MODULES {
        for (rva, division) in entries {
            for (index, (divisor, numerator, st0, status, eax, frame_divisor, has_cws)) in
                VECTORS.into_iter().enumerate()
            {
                let mut packet = division.input_packet(real(divisor), real(numerator));

                let mut expected = division.packet_arguments(real(divisor), real(numerator));
                expected[..10].copy_from_slice(&real(frame_divisor.unwrap_or(divisor)));
                expected[12..22].copy_from_slice(&real(numerator));
                if has_cws {
                    expected[24..26].copy_from_slice(&0x007f_u16.to_le_bytes());
                    expected[28..32].copy_from_slice(&0x037f_u32.to_le_bytes());
                }
                expected[72..82].copy_from_slice(&real(st0));
                expected[82..84].copy_from_slice(&status.to_le_bytes());
                let expected_eax = match division {
                    Division::Save(_) | Division::ReverseSave(_) => INPUT_EAX,
                    _ => eax,
                };

                let returned = division.run_packet(&mut packet);
                assert_eq!(
                    (returned, packet),
                    (expected_eax, expected),
                    "{module} RVA {rva:#x}, vector {index}, divisor {divisor:#022x}, numerator {numerator:#022x}",
                );
            }
        }
    }
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn fdiv_matches_original() {
    for (module, entries) in MODULES {
        for (rva, division) in entries {
            let inputs: Vec<_> = VECTORS
                .into_iter()
                .map(|(divisor, numerator, ..)| {
                    division
                        .input_packet(real(divisor), real(numerator))
                        .to_vec()
                })
                .collect();
            compare_abi(module, rva, 0, division.abi(), &inputs, |packet| {
                division.run_packet(packet)
            });
        }
    }
}
