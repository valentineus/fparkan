use super::*;
use crate::property;
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

struct Device {
    state: Tag2FinishState,
    value: u32,
    calls: Vec<u32>,
    new_charge: Option<u32>,
}

impl Tag2FinishHost for Device {
    type Error = ();

    fn finish_state(&mut self) -> &mut Tag2FinishState {
        &mut self.state
    }

    fn resource_value(&mut self, selector: u32, stack: &mut X87Stack) -> Result<(), ()> {
        self.calls.push(selector);
        if let Some(charge) = self.new_charge {
            self.state.charge = charge;
        }
        // The native 0x21d00 getter loads the word and stores a copy to its
        // local variable while leaving the returned value on ST(0).
        stack.fld_m32(self.value);
        let _ = stack.fst_m32();
        Ok(())
    }
}

#[test]
fn finish_clamps_and_preserves_live_callback_state() {
    let mut device = Device {
        state: Tag2FinishState {
            mode: 1,
            start_ms: 0,
            inverse_ms: ONE,
            charge: 0,
            indicator: 0,
        },
        value: 0x4120_0000, // 10
        calls: Vec::new(),
        new_charge: Some(0x4020_0000), // 2.5
    };
    let mut stack = X87Stack::EMPTY;
    finish_29be0(&mut device, 0, &mut stack).unwrap();
    assert_eq!(device.calls, [9]);
    assert_eq!(device.state.indicator, 0x3f40_0000);
    for (word, expected) in [
        (0x8000_0000, 0x8000_0000),
        (0xbf80_0000, ZERO),
        (0x7fc0_1234, ONE),
        (0x7f80_1234, ONE),
        (0x7f80_0000, ONE),
    ] {
        device.state.mode = 0;
        device.state.indicator = word;
        finish_29be0(&mut device, 0, &mut stack).unwrap();
        assert_eq!(device.state.indicator, expected);
    }
    assert_eq!(device.calls, [9]);
}

const REQUEST: usize = 116;
const RESPONSE: usize = 92;

fn packet((words, preload): ([u32; 7], Option<u32>)) -> Vec<u8> {
    let mut stack = X87Stack::EMPTY;
    if let Some(value) = preload {
        stack.fld_m32(value);
    }
    let mut bytes = Vec::with_capacity(REQUEST + RESPONSE);
    for word in words
        .into_iter()
        .chain([u32::from(stack.status), u32::from(stack.tags)])
    {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    for register in stack.st {
        bytes.extend_from_slice(&register);
    }
    bytes.resize(REQUEST + RESPONSE, 0);
    bytes
}

fn word(bytes: &[u8], index: usize) -> u32 {
    u32::from_le_bytes(bytes[index * 4..index * 4 + 4].try_into().unwrap())
}

fn run(bytes: &mut [u8]) -> u32 {
    let mut device = Device {
        state: Tag2FinishState {
            mode: word(bytes, 0),
            start_ms: word(bytes, 1),
            inverse_ms: word(bytes, 2),
            charge: word(bytes, 3),
            indicator: word(bytes, 4),
        },
        value: word(bytes, 5),
        calls: Vec::new(),
        new_charge: None,
    };
    let now = word(bytes, 6);
    let mut stack = X87Stack {
        status: word(bytes, 7) as u16,
        tags: word(bytes, 8) as u16,
        st: std::array::from_fn(|i| bytes[36 + i * 10..46 + i * 10].try_into().unwrap()),
    };
    finish_29be0(&mut device, now, &mut stack).unwrap();
    assert_eq!(device.calls.len(), usize::from(device.state.mode == 1));
    let result = &mut bytes[REQUEST..];
    for (dst, value) in result[..12].chunks_exact_mut(4).zip([
        device.state.indicator,
        u32::from(stack.status),
        u32::from(stack.tags),
    ]) {
        dst.copy_from_slice(&value.to_le_bytes());
    }
    for (dst, register) in result[12..].chunks_exact_mut(10).zip(stack.st) {
        dst.copy_from_slice(&register);
    }
    0
}

fn native(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_TAG2_FINISH_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-tag2-finish.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Control.dll"));
    crate::oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
#[ignore = "requires GOG Control.dll and the x86 tag2 finish oracle"]
fn fixed_finish_matches_original() {
    let cases = [
        [0, 0x447a_0000, 0x3c23_d70a, 0, 0, 0, 0x448c_0000],
        [1, 0, ONE, 0, 0x3e80_0000, 0, 0],
        [1, 0, ONE, 0x4020_0000, 0, 0x4120_0000, 0],
        [1, 0, ONE, 0x41a0_0000, 0, 0x4120_0000, 0],
        [1, 0, ONE, 0xc0a0_0000, 0, 0x4120_0000, 0],
        [1, 0, ONE, 0, 0, 0x7fc0_4321, 0],
        [4, 0x447a_0000, 0x3c23_d70a, 0, 0, 0, 0x4483_4000],
        [4, 0x447a_0000, 0x3c23_d70a, 0, 0, 0, 0x446d_8000],
        [4, 0x447a_0000, 0x3c23_d70a, 0, 0, 0, 0x7fc0_4321],
        [2, 0, ONE, 0, 0x8000_0000, 0, 0],
        [2, 0, ONE, 0, 0x7f80_1234, 0, 0],
        // Device and clock words from AutoDemo slots 10/11. The incoming
        // x87 image is synthetic because the capture did not record it.
        [0, 0x4de5_cf06, ONE, 0, 0, 0, 0x4de5_cf0c],
    ];
    let inputs: Vec<_> = cases.into_iter().map(|p| packet((p, None))).collect();
    for (index, (input, (_, expected))) in inputs.iter().zip(native(&inputs)).enumerate() {
        let mut actual = input.clone();
        run(&mut actual);
        assert_eq!(&actual[REQUEST..], &expected[REQUEST..], "case {index}");
    }
}

#[test]
#[ignore = "requires GOG Control.dll and the x86 tag2 finish oracle"]
fn generated_finish_matches_original() {
    let scalar = prop_oneof![
        2 => any::<u32>(),
        4 => (-8.0_f32..8.0).prop_map(f32::to_bits),
        3 => proptest::sample::select(vec![
            0, 0x8000_0000, 1, 0x807f_ffff, ONE, 0xbf80_0000, 0x3f00_0000,
            0x7f80_0000, 0xff80_0000, 0x7fc0_1234, 0x7f80_5678, 0x7f7f_ffff,
        ]),
    ];
    let strategy = (
        proptest::sample::select(vec![0, 1, 2, 3, 4, 7, u32::MAX]),
        proptest::collection::vec(scalar.clone(), 6),
        proptest::option::of(scalar),
    )
        .prop_map(|(mode, words, preload)| {
            let mut p = [0; 7];
            p[0] = mode;
            p[1..].copy_from_slice(&words);
            (p, preload)
        });
    for seed in [property::seed(0x29be0), 0, u64::MAX] {
        property::compare(
            "Control.dll RVA 0x29be0",
            seed,
            1024,
            strategy.clone(),
            packet,
            native,
            run,
        );
    }
}
