use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::path::PathBuf;
use std::process::Command;

const IMAGE: u32 = 0x1000_0000;
const STREAM: u32 = 0x4000;
const FILE: u32 = 0x5000;
const SOURCE: u32 = 0x6000;
const EXCEPTION: u32 = 0x7000;
const CALL: PlayerRowCall = PlayerRowCall {
    image: IMAGE,
    exception: EXCEPTION,
    seh: 0,
};
const REQUEST: usize = 4 * 4;
const RESPONSE: usize = (3 + 0x134 / 4 + 2 * 0x400 / 4) * 4;

#[test]
fn result_and_flag_control_exception() {
    struct Formatter(i32);
    impl SystemStringFormatter for Formatter {
        fn format_2ec3f(
            &mut self,
            _: &mut Heap,
            _: &mut X87Stack,
            file: u32,
            format: u32,
            text: u32,
            site: u32,
        ) -> i32 {
            assert_eq!(
                (file, format, text, site),
                (0x2000, 0x1003ff2c, 0x3000, 0x2db77)
            );
            self.0
        }
    }
    let mut heap = Heap::default();
    heap.blocks.insert(0x1000, vec![0, 0x2000, 0]);
    let mut stack = X87Stack::EMPTY;
    for (result, flag) in [(0, 1), (i32::MAX, 1), (-1, 0), (i32::MIN, 0)] {
        heap.set_word(0x1008, flag, 0);
        assert_eq!(
            write_string_2db60(
                &mut heap,
                &mut stack,
                0x1000,
                0x3000,
                PlayerRowCall {
                    image: 0x1000_0000,
                    exception: 0x4000,
                    seh: 0
                },
                &mut Formatter(result),
            ),
            Ok(0x1000)
        );
    }
}

#[test]
fn negative_result_reloads_flag_after_formatter() {
    struct ChangeFlag(u32);
    impl SystemStringFormatter for ChangeFlag {
        fn format_2ec3f(
            &mut self,
            heap: &mut Heap,
            _: &mut X87Stack,
            _: u32,
            _: u32,
            _: u32,
            _: u32,
        ) -> i32 {
            heap.set_word(STREAM + 8, self.0, 0);
            -1
        }
    }
    for (before, after) in [(0, 1), (1, 0)] {
        let mut heap = Heap::default();
        heap.blocks.insert(STREAM, vec![0, FILE, before]);
        heap.blocks.insert(EXCEPTION, vec![0xcccc_cccc; 0x108 / 4]);
        heap.blocks.insert(IMAGE + 0x3ff68, vec![0; 64]);
        let mut stack = X87Stack::EMPTY;
        let result = write_string_2db60(
            &mut heap,
            &mut stack,
            STREAM,
            0,
            CALL,
            &mut ChangeFlag(after),
        );
        assert_eq!(heap.word(STREAM + 8, 0), after);
        assert_eq!(result.is_err(), after != 0);
        if after != 0 {
            assert_eq!(heap.word(EXCEPTION, 0), IMAGE + 0x39be0);
            assert_eq!(heap.word(EXCEPTION + 4, 0), 7);
            assert_eq!(heap.byte(EXCEPTION + 0x107, 0), 0xcc);
        } else {
            assert_eq!(heap.word(EXCEPTION, 0), 0xcccc_cccc);
        }
    }
}

fn next(seed: &mut u32) -> u32 {
    *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    *seed
}

fn packet(request: [u32; 4]) -> Vec<u8> {
    let mut bytes: Vec<_> = request.into_iter().flat_map(u32::to_le_bytes).collect();
    bytes.resize(REQUEST + RESPONSE, 0);
    bytes
}

struct Formatter {
    mode: u32,
    expected_text: u32,
    calls: u32,
}

impl SystemStringFormatter for Formatter {
    fn format_2ec3f(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        file: u32,
        format: u32,
        text: u32,
        site: u32,
    ) -> i32 {
        assert_eq!(
            (file, format, text, site),
            (FILE, IMAGE + 0x3ff2c, self.expected_text, 0x2db77)
        );
        if self.mode >= 5 {
            self.calls += 1;
            if self.mode == 9 {
                let flag = heap.word(STREAM + 8, site);
                heap.set_word(STREAM + 8, u32::from(flag == 0), site);
            }
            return match self.mode {
                5 => 0,
                6 => i32::MAX,
                10 => i32::MIN,
                _ => -1,
            };
        }
        if self.mode == 4 {
            return -1;
        }
        let mut offset = 0;
        loop {
            let byte = heap.byte(text + offset, site);
            if byte == 0 {
                return offset as i32;
            }
            heap.set_byte(FILE + offset, byte, site);
            offset += 1;
        }
    }
}

fn run(bytes: &mut [u8]) -> u32 {
    let [mode, length, flag, mut seed] =
        std::array::from_fn(|i| u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap()));
    assert!(mode <= 10 && length <= 0x200);
    let mut heap = Heap::default();
    heap.blocks
        .insert(STREAM, (0..0x134 / 4).map(|_| next(&mut seed)).collect());
    let mut destination = [0u8; 0x400];
    for byte in &mut destination {
        *byte = (next(&mut seed) >> 24) as u8;
    }
    heap.blocks.insert(FILE, vec![0; 0x400 / 4]);
    for (i, &byte) in destination.iter().enumerate() {
        heap.set_byte(FILE + i as u32, byte, 0);
    }
    heap.blocks.insert(SOURCE, vec![0; 0x400 / 4]);
    for i in 0..0x400 {
        heap.set_byte(SOURCE + i, ((next(&mut seed) % 255) + 1) as u8, 0);
    }
    heap.set_byte(SOURCE + length, 0, 0);
    if mode == 4 {
        heap.set_byte(SOURCE + length + 1, 1, 0);
        heap.set_byte(SOURCE + length + 2, 0, 0);
    }
    heap.set_word(STREAM + 4, FILE, 0);
    heap.set_word(STREAM + 8, flag, 0);
    heap.blocks.insert(EXCEPTION, vec![0xcccc_cccc; 0x108 / 4]);
    heap.blocks.insert(IMAGE + 0x3ff68, vec![0x0074_7374; 64]);
    let text = match mode {
        8 => 0,
        1 => SOURCE + length,
        4 => SOURCE + length + 1,
        2 if length != 0 => SOURCE + 1,
        3 => SOURCE + length / 2,
        _ => SOURCE,
    };
    let mut host = Formatter {
        mode,
        expected_text: text,
        calls: 0,
    };
    let mut stack = X87Stack::EMPTY;
    let result = write_string_2db60(&mut heap, &mut stack, STREAM, text, CALL, &mut host);
    assert_eq!(stack, X87Stack::EMPTY);
    let caught = u32::from(result.is_err());
    match result {
        Ok(value) => assert_eq!(value, STREAM),
        Err(record) => {
            assert_eq!(
                record,
                [0xe06d_7363, 1, 3, 0x1993_0520, EXCEPTION, IMAGE + 0x3a53c]
            );
            assert_eq!(heap.word(EXCEPTION, 0), IMAGE + 0x39be0);
            assert_eq!(heap.word(EXCEPTION + 4, 0), 7);
            for index in 0..255 {
                let expected = b"tst".get(index).copied().unwrap_or(0);
                assert_eq!(heap.byte(EXCEPTION + 8 + index as u32, 0), expected);
            }
            assert_eq!(heap.byte(EXCEPTION + 0x107, 0), 0xcc);
        }
    }
    let header = [caught, if caught == 0 { 0x4000 } else { 0 }, host.calls];
    let mut output: Vec<u32> = header.into_iter().collect();
    output.extend_from_slice(&heap.blocks[&STREAM]);
    output.extend_from_slice(&heap.blocks[&FILE]);
    output.extend_from_slice(&heap.blocks[&SOURCE]);
    assert_eq!(output.len() * 4, RESPONSE);
    for (chunk, value) in bytes[REQUEST..].chunks_exact_mut(4).zip(output) {
        chunk.copy_from_slice(&value.to_le_bytes());
    }
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_AREALMAP_STRING_INSERT_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/arealmap-string-insert.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let mut command = Command::new(exe);
    command.arg(root.join("ArealMap.dll")).current_dir(root);
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
#[ignore = "requires GOG ArealMap.dll and the x86 string insertion oracle"]
fn fixed_and_generated_match_native() {
    let mut inputs = Vec::new();
    for mode in 0..=10 {
        for length in [0, 1, 2, 255, 256, 511, 512] {
            for flag in [0, 1, u32::MAX, 0x8000_0000] {
                inputs.push(packet([mode, length, flag, 0x1234_5678]));
            }
        }
    }
    for (input, (eax, expected)) in inputs.iter().zip(original(&inputs)) {
        let mut actual = input.clone();
        assert_eq!(run(&mut actual), eax);
        assert_eq!(actual, expected, "request {:02x?}", &input[..REQUEST]);
    }
    let lengths = prop_oneof![
        3 => proptest::sample::select(vec![0, 1, 2, 255, 256, 511, 512]),
        2 => 0u32..=512,
    ];
    let flags = prop_oneof![
        3 => proptest::sample::select(vec![0, 1, u32::MAX, 0x8000_0000]),
        2 => any::<u32>(),
    ];
    property::compare(
        "ArealMap.dll RVA 0x2db60, string insertion",
        property::seed(0x2db60),
        1024,
        (0u32..=10, lengths, flags, any::<u32>()),
        |(mode, length, flag, seed)| packet([mode, length, flag, seed]),
        original,
        run,
    );
}
