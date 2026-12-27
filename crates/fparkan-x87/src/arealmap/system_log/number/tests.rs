use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::path::PathBuf;
use std::process::Command;

const IMAGE: u32 = 0x1000_0000;
const STREAM: u32 = 0x4000;
const FILE: u32 = 0x5000;
const VALUE: u32 = 0x6000;
const EXCEPTION: u32 = 0x7000;
const WORDS: usize = 0x134 / 4;
const REQUEST: usize = 5 * 4;
const RESPONSE: usize = (3 + WORDS) * 4;
const CALL: PlayerRowCall = PlayerRowCall {
    image: IMAGE,
    exception: EXCEPTION,
    seh: 0,
};

fn packet(request: [u32; 5]) -> Vec<u8> {
    let mut bytes: Vec<_> = request.into_iter().flat_map(u32::to_le_bytes).collect();
    bytes.resize(REQUEST + RESPONSE, 0);
    bytes
}

struct Formatter {
    result: i32,
    flag: u32,
    value: u32,
    calls: u32,
}

impl SystemStringFormatter for Formatter {
    fn format_2ec3f(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        file: u32,
        format: u32,
        value: u32,
        site: u32,
    ) -> i32 {
        assert_eq!(
            (file, format, value, site),
            (FILE, IMAGE + 0x3ff20, self.value, 0x2da49)
        );
        self.calls += 1;
        heap.set_word(STREAM + 8, self.flag, site);
        self.result
    }
}

fn run(bytes: &mut [u8]) -> u32 {
    let [mut seed, result, before, after, value] =
        std::array::from_fn(|i| u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap()));
    let mut heap = Heap::default();
    let words = (0..WORDS)
        .map(|_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            seed
        })
        .collect();
    heap.blocks.insert(STREAM, words);
    heap.blocks.insert(VALUE, vec![value]);
    heap.set_word(STREAM + 4, FILE, 0);
    heap.set_word(STREAM + 8, before, 0);
    heap.blocks.insert(EXCEPTION, vec![0xcccc_cccc; 0x108 / 4]);
    // The synthetic message is checked against its own bytes below.
    heap.blocks.insert(IMAGE + 0x3ff30, vec![0x0074_7374; 64]);
    let mut formatter = Formatter {
        result: result as i32,
        flag: after,
        value,
        calls: 0,
    };
    let mut stack = X87Stack::EMPTY;
    let outcome = write_number_2da30(&mut heap, &mut stack, STREAM, VALUE, CALL, &mut formatter);
    assert_eq!(stack, X87Stack::EMPTY);
    let caught = u32::from(outcome.is_err());
    assert_eq!(caught, u32::from((result as i32) < 0 && after != 0));
    if let Err(record) = outcome {
        assert_eq!(
            record,
            [0xe06d_7363, 1, 3, 0x1993_0520, EXCEPTION, IMAGE + 0x3a53c]
        );
        assert_eq!(heap.word(EXCEPTION, 0), IMAGE + 0x39be0);
        assert_eq!(heap.word(EXCEPTION + 4, 0), 7);
        for i in 0..255 {
            let expected = b"tst".get(i).copied().unwrap_or(0);
            assert_eq!(heap.byte(EXCEPTION + 8 + i as u32, 0), expected);
        }
        assert_eq!(heap.byte(EXCEPTION + 0x107, 0), 0xcc);
    } else {
        assert_eq!(outcome, Ok(STREAM));
    }
    let mut output = vec![
        caught,
        if caught != 0 { 0 } else { STREAM },
        formatter.calls,
    ];
    output.extend_from_slice(&heap.blocks[&STREAM]);
    for (chunk, word) in bytes[REQUEST..].chunks_exact_mut(4).zip(output) {
        chunk.copy_from_slice(&word.to_le_bytes());
    }
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_AREALMAP_SYSTEM_INSERT_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/arealmap-system-insert.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let mut command = Command::new(exe);
    command
        .arg(root.join("ArealMap.dll"))
        .arg("number")
        .current_dir(root);
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
fn formatter_result_and_reloaded_flag() {
    for result in [0, 1, i32::MAX as u32, u32::MAX, i32::MIN as u32] {
        for before in [0, 1] {
            for after in [0, 1, u32::MAX] {
                run(&mut packet([123, result, before, after, 0x8000_0000]));
            }
        }
    }
}

#[test]
#[should_panic(expected = "RVA 0x2da3d")]
fn value_is_read_before_the_stream() {
    let mut heap = Heap::default();
    let mut stack = X87Stack::EMPTY;
    let mut formatter = Formatter {
        result: 0,
        flag: 0,
        value: 0,
        calls: 0,
    };
    let _ = write_number_2da30(&mut heap, &mut stack, STREAM, VALUE, CALL, &mut formatter);
}

#[test]
fn value_can_alias_the_stream_file_field() {
    let mut heap = Heap::default();
    heap.blocks.insert(STREAM, vec![0; WORDS]);
    heap.set_word(STREAM + 4, FILE, 0);
    let mut stack = X87Stack::EMPTY;
    let mut formatter = Formatter {
        result: 0,
        flag: 0,
        value: FILE,
        calls: 0,
    };
    assert_eq!(
        write_number_2da30(
            &mut heap,
            &mut stack,
            STREAM,
            STREAM + 4,
            CALL,
            &mut formatter
        ),
        Ok(STREAM)
    );
    assert_eq!(formatter.calls, 1);
}

#[test]
#[ignore = "requires GOG ArealMap.dll and the x86 system insertion oracle"]
fn fixed_and_generated_match_native() {
    let inputs: Vec<_> = [0, 1, i32::MAX as u32, u32::MAX, i32::MIN as u32]
        .into_iter()
        .flat_map(|result| {
            [0, 1, u32::MAX].into_iter().flat_map(move |before| {
                [0, 1, u32::MAX]
                    .into_iter()
                    .map(move |after| packet([123, result, before, after, 0x8000_0000]))
            })
        })
        .collect();
    for (input, (eax, expected)) in inputs.iter().zip(original(&inputs)) {
        let mut actual = input.clone();
        assert_eq!(run(&mut actual), eax);
        assert_eq!(actual, expected, "request {:02x?}", &input[..REQUEST]);
    }
    let bits = prop_oneof![3 => proptest::sample::select(vec![0, 1, u32::MAX, 0x8000_0000, 0x7fff_ffff]), 2 => any::<u32>()];
    property::compare(
        "ArealMap.dll RVA 0x2da30, numeric insertion",
        property::seed(0x2da30),
        1024,
        (any::<u32>(), bits.clone(), bits.clone(), bits.clone(), bits),
        |(seed, result, before, after, value)| packet([seed, result, before, after, value]),
        original,
        run,
    );
}
