use super::*;
use std::fmt::Write;
use std::path::PathBuf;
use std::process::Command;

const IMAGE: u32 = 0x1000_0000;
const LOGGER: u32 = IMAGE + 0x67010;
const TABLE: u32 = 0x9000;
const FILE: u32 = 0x8000;
const FILE_VALUE: u32 = 0x1122_3344;
const SIZE: usize = 0x140 / 4;

fn node(i: u32) -> u32 {
    if i == 0 {
        LOGGER
    } else {
        0x3000 + i * 0x1000
    }
}

fn fixture(mode: u32) -> Heap {
    let mut heap = Heap::default();
    for i in 0..5 {
        heap.blocks.insert(node(i), vec![0; SIZE]);
        let address = node(i);
        heap.set_word(address, TABLE, 0);
        heap.set_word(address + 4, if i < 4 { node(i + 1) } else { 0 }, 0);
        heap.set_word(address + 8, 2, 0);
        for (j, &byte) in b"stream\0".iter().enumerate() {
            heap.set_byte(address + 0x1c + j as u32, byte, 0);
        }
        heap.set_word(address + 0x120, u32::from(mode != 2), 0);
        heap.set_word(address + 0x124, if mode == 7 { u32::MAX } else { 3 }, 0);
    }
    if mode == 0 {
        heap.set_word(LOGGER + 4, 0, 0);
    }
    heap.blocks.insert(FILE, vec![0; SIZE]);
    heap.set_word(FILE + 4, FILE_VALUE, 0);
    let mut table = vec![0; 7];
    for slot in [0, 4, 0x14, 0x18] {
        table[slot / 4] = 0x20000 + slot as u32;
    }
    heap.blocks.insert(TABLE, table);
    heap
}

struct Host {
    mode: u32,
    formats: u32,
    events: Vec<u32>,
}

impl LogHost for Host {
    fn call(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        receiver: u32,
        method: u32,
        args: &[u32],
        _: u32,
    ) -> Result<u32, LogError> {
        let slot = method - 0x20000;
        let arg = args.first().copied().unwrap_or(0);
        self.events.extend([slot, receiver, arg]);
        let result = match slot {
            0 => {
                assert!(args.is_empty());
                if self.mode == 4 {
                    heap.set_word(receiver + 4, node(4), 0);
                }
                FILE
            }
            4 => {
                assert_eq!(args, [FILE]);
                if self.mode == 5 {
                    heap.set_word(receiver + 4, node(4), 0);
                }
                0xfedc_ba98
            }
            0x14 => {
                assert!(args.is_empty());
                if self.mode == 3 {
                    heap.set_word(receiver + 4, node(4), 0);
                }
                0xabc
            }
            0x18 => {
                assert!(args.is_empty());
                let enabled = heap.word(receiver + 0x120, 0) != 0;
                let current = heap.word(receiver + 0x128, 0) as i32;
                let limit = heap.word(receiver + 0x124, 0) as i32;
                u32::from(enabled && current <= limit)
            }
            _ => panic!("unexpected slot {slot:#x}"),
        };
        Ok(result)
    }

    fn format_file(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        file: u32,
        format: u32,
        text: LogText<'_>,
        _: u32,
    ) -> Result<i32, LogError> {
        self.events.extend([0x100, file, format]);
        match text {
            LogText::Address(address) => self.events.extend([0, address]),
            LogText::Bytes(bytes) => {
                self.events.push(1);
                self.events.extend(bytes.iter().map(|&b| u32::from(b)));
                self.events.push(0x100);
            }
        }
        self.formats += 1;
        if self.mode == 6 && self.formats == 1 {
            heap.set_word(LOGGER + 8, 1, 0);
        }
        Ok(if self.mode == 6 { -1 } else { 0 })
    }
}

fn run(op: u32, mode: u32, arg: u32) -> String {
    let mut heap = fixture(mode);
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(0x3f80_0000);
    stack.fld_m32(0);
    let original_stack = stack;
    let mut host = Host {
        mode,
        formats: 0,
        events: Vec::new(),
    };
    let result = match op {
        0 => log_number_45320(&mut heap, &mut stack, LOGGER, arg, IMAGE, &mut host),
        1 => log_text_45100(&mut heap, &mut stack, LOGGER, arg, IMAGE, &mut host),
        2 => log_stream_45590(&mut heap, &mut stack, LOGGER, arg, IMAGE, &mut host),
        3 => set_logic_id_8580(&mut heap, &mut stack, 0x1234, arg, IMAGE, &mut host),
        _ => unreachable!(),
    }
    .unwrap();
    assert_eq!(stack, original_stack);
    let mut output = String::new();
    writeln!(output, "C {op} {mode} {arg:08x} {result:08x}").unwrap();
    for event in host.events {
        write!(output, "{event:08x} ").unwrap();
    }
    output.push('\n');
    for i in 0..6 {
        let address = if i == 5 { FILE } else { node(i) };
        write!(output, "M {i}").unwrap();
        for j in 0..SIZE {
            write!(output, " {:08x}", heap.word(address + j as u32 * 4, 0)).unwrap();
        }
        output.push('\n');
    }
    output
}

#[test]
fn hexadecimal_format_and_explicit_boundaries() {
    for (value, expected) in [
        (0, b"0x0\0".as_slice()),
        (0x8000_0000, b"0x80000000\0"),
        (u32::MAX, b"0xFFFFFFFF\0"),
    ] {
        let mut storage = [0; 11];
        assert_eq!(hex_text(value, &mut storage), expected);
    }
    let mut heap = fixture(1);
    let mut stack = X87Stack::EMPTY;
    let mut host = Host {
        mode: 1,
        formats: 0,
        events: Vec::new(),
    };
    let before = heap.clone();
    assert_eq!(
        set_logic_id_8580(&mut heap, &mut stack, 0, 42, IMAGE, &mut host),
        Err(LogError::Unported {
            rva: 0x8594,
            value: 42
        })
    );
    assert_eq!(heap, before);
    assert!(host.events.is_empty());
    heap.set_word(FILE + 8, 1, 0);
    host.mode = 6;
    assert_eq!(
        write_string_4c250(
            &mut heap,
            &mut stack,
            FILE,
            LogText::Address(IMAGE),
            IMAGE,
            &mut host
        ),
        Err(LogError::UnportedException {
            rva: 0x4c285,
            code: 7,
            message: IMAGE + 0x63bbc
        })
    );
}

#[test]
fn stream_paths_preserve_mutable_state() {
    for op in 0..4 {
        for mode in 0..8 {
            let arg = argument(op, mode);
            assert!(!run(op, mode, arg).is_empty());
        }
    }
}

fn argument(op: u32, mode: u32) -> u32 {
    match op {
        3 => u32::MAX,
        1 => IMAGE + 0x5dcdc,
        2 => 0,
        _ => match mode {
            0 => 0,
            1 => 1,
            2 => u32::MAX,
            3 => 0x8000_0000,
            _ => 0x1234_5678,
        },
    }
}

#[test]
#[ignore = "requires x86 GOG Behavior.dll and the standalone oracle"]
fn native_log_paths() {
    let exe =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/oracle/behavior_log.exe");
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let output = Command::new(exe)
        .arg(root.join("Behavior.dll"))
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let actual = String::from_utf8(output.stdout).unwrap();
    let mut expected = String::new();
    for op in 0..4 {
        for mode in 0..8 {
            expected.push_str(&run(op, mode, argument(op, mode)));
        }
    }
    for (line, (actual, expected)) in actual.lines().zip(expected.lines()).enumerate() {
        assert_eq!(actual, expected, "line {line}");
    }
    assert_eq!(actual.lines().count(), expected.lines().count());
}
