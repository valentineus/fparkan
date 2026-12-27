use super::*;
use crate::behavior::log::LogText;
use crate::{oracle, property};
use proptest::prelude::*;
use std::fmt::Write;
use std::path::PathBuf;
use std::process::Command;

const IMAGE: u32 = 0x10000000;
const OWNER: u32 = 0x1000;
const HOLDER: u32 = 0x2000;
const RECEIVER: u32 = 0x3000;
const TABLE: u32 = 0x4000;
const SOURCE: u32 = 0x5000;
const OUTPUT: u32 = 0x6000;
const LOG_TABLE: u32 = 0x7000;
const QUERY_METHOD: u32 = 0x8000;
const LOG_METHOD: u32 = 0x9000;

#[derive(Default)]
struct Host {
    logs: u32,
}

impl LogHost for Host {
    fn call(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        receiver: u32,
        method: u32,
        args: &[u32],
        site: u32,
    ) -> Result<u32, LogError> {
        assert_eq!(
            (receiver, method, site),
            (IMAGE + 0x67010, LOG_METHOD, 0x45105)
        );
        assert!(args.is_empty());
        self.logs += 1;
        Ok(0)
    }

    fn format_file(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        _: u32,
        _: u32,
        _: LogText<'_>,
        _: u32,
    ) -> Result<i32, LogError> {
        panic!("the controlled logger is disabled")
    }
}

fn fixture(mode: u32) -> Heap {
    let mut heap = Heap::default();
    for (address, size) in [
        (OWNER, 32),
        (HOLDER, 24),
        (RECEIVER, 1),
        (TABLE, 9),
        (SOURCE, 16),
        (OUTPUT, 5),
        (LOG_TABLE, 7),
        (IMAGE + 0x67010, 0x140 / 4),
    ] {
        heap.blocks.insert(address, vec![0; size]);
    }
    for (address, value) in [
        (OWNER + 0xc, 0x3f800000),
        (OWNER + 0x1c, 0x40000000),
        (OWNER + 0x2c, 0x40400000),
        (OWNER + 0x20, HOLDER),
        (HOLDER + 0x5c, RECEIVER),
        (RECEIVER, TABLE),
        (TABLE + 0x20, QUERY_METHOD),
        (SOURCE + 0xc, 0x3f000000),
        (SOURCE + 0x1c, 0xbf800000),
        (SOURCE + 0x2c, 0x40600000),
        (IMAGE + 0x67010, LOG_TABLE),
        (LOG_TABLE + 0x18, LOG_METHOD),
    ] {
        heap.set_word(address, value, 0);
    }
    for i in 0..5 {
        heap.set_word(OUTPUT + i * 4, 0x12340000 + i, 0);
    }
    if mode == 5 {
        for (offset, value) in [(0xc, 0x7f800001), (0x1c, 0x80000000), (0x2c, 1)] {
            heap.set_word(SOURCE + offset, value, 0);
        }
    }
    if mode == 8 {
        for (offset, value) in [(0xc, 0x7fc12345), (0x1c, 0x7f800000), (0x2c, 0xff800000)] {
            heap.set_word(SOURCE + offset, value, 0);
        }
    }
    if mode == 9 || mode == 10 {
        heap.blocks.insert(SOURCE, vec![0xa5a5_a5a5; 16]);
        for (offset, value) in [(0xc, 0x3f000000), (0x1c, 0xbf800000), (0x2c, 0x40600000)] {
            heap.try_store_u32(SOURCE + 1 + offset, value).unwrap();
        }
    }
    heap
}

fn execute(mode: u32, values: Option<[u32; 6]>) -> (Heap, X87Stack, bool, u32, u32) {
    let mut heap = fixture(mode);
    if let Some(values) = values {
        for (address, value) in [
            OWNER + 0xc,
            OWNER + 0x1c,
            OWNER + 0x2c,
            SOURCE + 0xc + u32::from(mode == 9 || mode == 10),
            SOURCE + 0x1c + u32::from(mode == 9 || mode == 10),
            SOURCE + 0x2c + u32::from(mode == 9 || mode == 10),
        ]
        .into_iter()
        .zip(values)
        {
            heap.try_store_u32(address, value).unwrap();
        }
    }
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(0x3f800000);
    stack.fld_m32(0);
    let mut host = Host::default();
    let output = match mode {
        3 => SOURCE + 0x1c,
        6 => OWNER + 0x1c,
        7 => SOURCE + 0x24,
        10 => SOURCE + 0x1d,
        9 | 11 => OUTPUT + 5,
        _ => OUTPUT + 4,
    };
    let mut queries = 0;
    let result = position_14f90(
        &mut heap,
        &mut stack,
        OWNER,
        output,
        IMAGE,
        &mut host,
        |heap, _, _, receiver, method, selector, scene| {
            assert_eq!(
                (receiver, method, selector, *scene),
                (RECEIVER, QUERY_METHOD, 2, OWNER)
            );
            queries += 1;
            match mode {
                1 | 11 => *scene = 0,
                2 => (),
                6 => *scene = OWNER,
                9 | 10 => *scene = SOURCE + 1,
                _ => *scene = SOURCE,
            }
            if mode == 4 {
                for (offset, value) in [(0xc, 0x80000000), (0x1c, 0x7f800000), (0x2c, 0xff800000)] {
                    heap.set_word(SOURCE + offset, value, 0);
                }
            }
            Ok(())
        },
    )
    .unwrap();
    (heap, stack, result == output, queries, host.logs)
}

fn run(mode: u32) -> String {
    let (heap, stack, result, queries, logs) = execute(mode, None);
    let mut text = String::new();
    writeln!(text, "C {mode} {} {queries} {}", u32::from(result), logs).unwrap();
    for (label, address, count) in [("O", OWNER, 32), ("S", SOURCE, 16), ("D", OUTPUT, 5)] {
        write!(text, "{label}").unwrap();
        for i in 0..count {
            write!(text, " {:08x}", heap.word(address + i * 4, 0)).unwrap();
        }
        text.push('\n');
    }
    write!(text, "F {:04x} {:04x}", stack.status, stack.tags).unwrap();
    for byte in stack.st.iter().flatten() {
        write!(text, "{byte:02x}").unwrap();
    }
    text.push('\n');
    text
}

#[test]
fn null_alias_and_special_values() {
    for mode in 0..12 {
        let result = run(mode);
        assert!(result.starts_with(&format!(
            "C {mode} 1 1 {}\n",
            u32::from(mode == 1 || mode == 11)
        )));
    }
    let mut heap = fixture(0);
    let mut stack = X87Stack::EMPTY;
    let mut host = Host::default();
    let before = heap.clone();
    let error = LogError::Dispatch {
        rva: 0x14fa1,
        receiver: RECEIVER,
        method: QUERY_METHOD,
    };
    assert_eq!(
        position_14f90(
            &mut heap,
            &mut stack,
            OWNER,
            OUTPUT,
            IMAGE,
            &mut host,
            |_, _, _, _, _, _, _| Err(error)
        ),
        Err(error)
    );
    assert_eq!(heap, before);
    assert_eq!(stack, X87Stack::EMPTY);
}

#[test]
#[ignore = "requires x86 GOG Behavior.dll and the position oracle"]
fn native_position() {
    let exe =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/oracle/behavior_position.exe");
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let output = Command::new(exe)
        .arg(root.join("Behavior.dll"))
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let actual = String::from_utf8(output.stdout).unwrap();
    let expected: String = (0..12).map(run).collect();
    for (line, (actual, expected)) in actual.lines().zip(expected.lines()).enumerate() {
        assert_eq!(actual, expected, "line {line}");
    }
    assert_eq!(actual.lines().count(), expected.lines().count());
}

const REQUEST: usize = 7 * 4;
const RESPONSE: usize = 78 * 4;

fn run_packet(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESPONSE);
    let request: [u32; 7] =
        std::array::from_fn(|i| u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap()));
    assert!(request[0] < 12);
    let (heap, stack, result, queries, logs) =
        execute(request[0], Some(request[1..].try_into().unwrap()));
    let response = &mut bytes[REQUEST..];
    let mut words = Vec::with_capacity(78);
    words.extend([u32::from(result), queries, logs]);
    for (base, size) in [(OWNER, 32), (SOURCE, 16), (OUTPUT, 5)] {
        words.extend((0..size).map(|i| heap.word(base + i * 4, 0)));
    }
    words.extend([u32::from(stack.status), u32::from(stack.tags)]);
    assert_eq!(words.len(), 58);
    for (word, dst) in words.into_iter().zip(response.chunks_exact_mut(4)) {
        dst.copy_from_slice(&word.to_le_bytes());
    }
    response[58 * 4..].copy_from_slice(stack.st.as_flattened());
    0
}

#[test]
#[ignore = "requires x86 GOG Behavior.dll and the position oracle"]
fn generated_position_matches_original() {
    let exe =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/oracle/behavior_position.exe");
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let bits = prop_oneof![
        3 => proptest::sample::select(vec![
            0, 0x80000000, 1, 0x007fffff, 0x00800000, 0x3f800000,
            0x7f800000, 0xff800000, 0x7f800001, 0x7fc12345, 0xffffffff,
        ]),
        5 => any::<u32>(),
    ];
    let strategy = (0u32..12, proptest::array::uniform6(bits));
    for seed in [property::seed(0x14f90), property::seed(1)] {
        property::compare(
            "Behavior.dll RVA 0x14f90",
            seed,
            1024,
            strategy.clone(),
            |(mode, values)| {
                let mut packet = vec![0; REQUEST + RESPONSE];
                for (dst, word) in packet[..REQUEST]
                    .chunks_exact_mut(4)
                    .zip(std::iter::once(mode).chain(values))
                {
                    dst.copy_from_slice(&word.to_le_bytes());
                }
                packet
            },
            |inputs| {
                let mut command = Command::new(&exe);
                command
                    .arg(PathBuf::from(&root).join("Behavior.dll"))
                    .arg("--batch");
                oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
            },
            run_packet,
        );
    }
}
