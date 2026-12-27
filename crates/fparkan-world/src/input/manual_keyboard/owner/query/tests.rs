use super::*;
use proptest::{prelude::*, sample};
use std::{convert::Infallible, path::PathBuf, process::Command};

#[path = "../../../../../../../tools/oracle/property.rs"]
mod property;

const OWNER: u32 = 0x1000;
const OTHER: u32 = 0x2000;
const OUTPUT: u32 = 0x3000;

#[test]
fn queries_preserve_registers_and_output_on_each_selector() {
    for receiver in [0, 3, 4, OWNER + 4, u32::MAX] {
        for edx in [0, 1, 0x18, 0x19, 0x1a, u32::MAX] {
            let mut output = 0xfeed_beef;
            let result = query_manual_b1f0(receiver, edx, OUTPUT, &mut output);
            let accepted = edx == 0 || edx == 0x19;
            assert_eq!(result.eax, u32::from(accepted));
            assert_eq!(result.edx, if edx == 0 { OUTPUT } else { edx });
            assert_eq!(
                output,
                if accepted {
                    receiver.wrapping_sub(4)
                } else {
                    0xfeed_beef
                }
            );
        }
    }
}

#[test]
fn dispatch_preserves_callback_registers_stack_and_partial_writes() {
    for (owner, outer, receiver) in [
        (OWNER, 0, OWNER + 4),
        (OWNER, OTHER + 4, OTHER + 4),
        (u32::MAX, 0, 3),
    ] {
        let mut output = 0x1111_1111;
        let mut stack = X87Stack::EMPTY;
        let result = query_manual_ec40(
            owner,
            outer,
            0x19,
            OUTPUT,
            &mut output,
            &mut stack,
            |actual, edx, address, out, stack| {
                assert_eq!(
                    (actual, edx, address, *out),
                    (receiver, 0x19, OUTPUT, 0x1111_1111)
                );
                *out = 0x2222_2222;
                stack.fld_m32(0x3f80_0000);
                Ok::<_, Infallible>(ManualQueryRegisters {
                    eax: 0xabcdef01,
                    edx: 0x76543210,
                })
            },
        );
        assert_eq!(
            result,
            Ok(ManualQueryRegisters {
                eax: 0xabcdef01,
                edx: 0x76543210
            })
        );
        assert_eq!(output, 0x2222_2222);
        assert_eq!(stack.fstp_m32(), 0x3f80_0000);
    }
    let mut output = 7;
    let mut stack = X87Stack::EMPTY;
    let result = query_manual_ec40(
        OWNER,
        OTHER + 4,
        0,
        OUTPUT,
        &mut output,
        &mut stack,
        |_, _, _, out, stack| {
            *out = 9;
            stack.fld_m32(0x4000_0000);
            Err("dispatch failed")
        },
    );
    assert_eq!(result, Err("dispatch failed"));
    assert_eq!(output, 9);
    assert_eq!(stack.fstp_m32(), 0x4000_0000);
}

const REQUEST: usize = 3 * 4;
const RESPONSE: usize = 3 * 4;

#[derive(Clone, Copy, Debug)]
struct Case {
    mode: u32,
    selector: u32,
    initial: u32,
}

fn packet(case: Case) -> Vec<u8> {
    let mut bytes: Vec<_> = [case.mode, case.selector, case.initial]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect();
    bytes.resize(REQUEST + RESPONSE, 0);
    bytes
}

fn run_packet(bytes: &mut [u8]) -> u32 {
    let word = |offset| u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap());
    let (mode, selector, mut output) = (word(0), word(4), word(8));
    let regs = match mode {
        0 => query_manual_b1f0(OWNER + 4, selector, OUTPUT, &mut output),
        1 | 2 => {
            let mut stack = X87Stack::EMPTY;
            query_manual_ec40(
                OWNER,
                if mode == 2 { OTHER + 4 } else { 0 },
                selector,
                OUTPUT,
                &mut output,
                &mut stack,
                |receiver, edx, address, out, _| {
                    Ok::<_, Infallible>(query_manual_b1f0(receiver, edx, address, out))
                },
            )
            .unwrap()
        }
        _ => unreachable!(),
    };
    for (slot, word) in bytes[REQUEST..]
        .chunks_exact_mut(4)
        .zip([regs.eax, regs.edx, output])
    {
        slot.copy_from_slice(&word.to_le_bytes());
    }
    0
}

fn native(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_WORLD3D_MANUAL_QUERY_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/world3d_manual_query.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let mut command = Command::new(exe);
    command.current_dir(&root).arg(root.join("World3D.dll"));
    crate::oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
#[ignore = "requires the x86 World3D manual query oracle and GOG"]
fn native_vectors() {
    let inputs: Vec<_> = (0..3)
        .flat_map(|mode| {
            [0, 1, 0x18, 0x19, 0x1a, u32::MAX]
                .into_iter()
                .flat_map(move |selector| {
                    [0, 0xfeed_beef, u32::MAX].into_iter().map(move |initial| {
                        packet(Case {
                            mode,
                            selector,
                            initial,
                        })
                    })
                })
        })
        .collect();
    let original = native(&inputs);
    for (input, (status, expected)) in inputs.iter().zip(original) {
        let mut actual = input.clone();
        assert_eq!(run_packet(&mut actual), status);
        assert_eq!(actual, expected, "input {input:02x?}");
    }
}

#[test]
#[ignore = "requires the x86 World3D manual query oracle and GOG"]
fn native_properties() {
    let selector = prop_oneof![
        3 => Just(0), 3 => Just(0x19),
        2 => sample::select(vec![1, 0x18, 0x1a, u32::MAX]),
        2 => any::<u32>(),
    ];
    let strategy = (0u32..3, selector, any::<u32>()).prop_map(|(mode, selector, initial)| Case {
        mode,
        selector,
        initial,
    });
    for seed in [property::seed(0xec40), 0, u64::MAX] {
        property::compare(
            "World3D.dll RVA 0xec40 and 0xb1f0",
            seed,
            1024,
            strategy.clone(),
            packet,
            native,
            run_packet,
        );
    }
}
