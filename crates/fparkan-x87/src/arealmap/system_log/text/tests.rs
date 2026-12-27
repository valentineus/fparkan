use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::path::PathBuf;
use std::process::Command;

const IMAGE: u32 = 0x1000_0000;
const SOURCE: u32 = 0x4000;
const FIRST: u32 = 0x5000;
const SECOND: u32 = 0x6000;
const A: u32 = 0x7000;
const B: u32 = 0x7400;
const HANDLE: u32 = 0x8000;
const NUMBER_SLOT: u32 = 0x9000;
const WORDS: usize = 0x134 / 4;
const REQUEST: usize = 9 * 4;
const RESPONSE: usize = (1 + 3 * WORDS + 1 + 5 * 8) * 4;

fn next(seed: &mut u32) -> u32 {
    *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    *seed
}

fn packet(request: [u32; 9]) -> Vec<u8> {
    let mut bytes: Vec<_> = request.into_iter().flat_map(u32::to_le_bytes).collect();
    bytes.resize(REQUEST + RESPONSE, 0);
    bytes
}

fn fixture(request: [u32; 9]) -> Heap {
    let mut heap = Heap::default();
    let mut seed = request[8];
    let mut source = vec![0];
    source.extend((0..WORDS).map(|_| next(&mut seed)));
    heap.blocks.insert(SOURCE - 4, source);
    for address in [FIRST, SECOND] {
        heap.blocks
            .insert(address, (0..WORDS).map(|_| next(&mut seed)).collect());
    }
    heap.blocks
        .insert(A, vec![0x7100, 0x7104, 0, 0, 0, 0x7114, 0x7118]);
    heap.blocks
        .insert(B, vec![0x7500, 0x7504, 0, 0, 0, 0x7514, 0x7518]);
    heap.blocks.insert(NUMBER_SLOT, vec![request[7]]);
    let target = [0, FIRST, SOURCE, FIRST + 1, FIRST + 3, SOURCE - 4][request[2] as usize];
    for (offset, value) in [
        (0, if request[1] == 8 { B } else { A }),
        (4, target),
        (8, request[3]),
        (0x120, request[4]),
        (0x124, request[5]),
        (0x128, request[6]),
        (0x12c, request[7]),
    ] {
        heap.set_word(SOURCE + offset, value, 0);
    }
    let length = (request[8] >> 8) % 24;
    for i in 0..length {
        heap.set_byte(
            SOURCE + 0x1c + i,
            b'a' + (request[8].wrapping_add(i) % 26) as u8,
            0,
        );
    }
    heap.set_byte(SOURCE + 0x1c + length, 0, 0);
    heap
}

struct Host {
    mode: u32,
    events: Vec<[u32; 8]>,
    fail: Option<usize>,
}

impl Host {
    fn event(
        &mut self,
        heap: &Heap,
        kind: u32,
        site: u32,
        receiver: u32,
        method: u32,
        arg: u32,
    ) -> Result<(), usize> {
        let index = self.events.len();
        self.events.push([
            kind,
            site,
            receiver,
            method,
            arg,
            heap.word(SOURCE + 4, site),
            heap.word(SOURCE + 8, site),
            heap.word(SOURCE + 0x128, site),
        ]);
        if self.fail == Some(index) {
            Err(index)
        } else {
            Ok(())
        }
    }
    fn write(&mut self, heap: &mut Heap, stream: u32, value: u32, site: u32) -> Result<u32, usize> {
        self.event(heap, 4, site, stream, 0, value)?;
        if self.mode == 4 {
            heap.set_word(SOURCE, B, site);
            heap.set_word(SOURCE + 4, SECOND, site);
            heap.set_word(SOURCE + 0x12c, 0x8000_0000, site);
        }
        Ok(stream)
    }
}

impl SystemLogHost for Host {
    type Error = usize;
    fn open(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        logger: u32,
        method: u32,
        site: u32,
    ) -> Result<u32, usize> {
        self.event(heap, 3, site, logger, method, 0)?;
        if self.mode == 3 {
            heap.set_word(SOURCE, B, site);
            heap.set_word(SOURCE + 4, 0, site);
        }
        Ok(if self.mode == 6 { 0 } else { HANDLE })
    }
    fn write_2db60(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        stream: u32,
        text: u32,
        site: u32,
    ) -> Result<u32, usize> {
        self.write(heap, stream, text, site)
    }
    fn close(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        logger: u32,
        method: u32,
        stream: u32,
        site: u32,
    ) -> Result<u32, usize> {
        self.event(heap, 5, site, logger, method, stream)?;
        if self.mode == 5 {
            heap.set_word(SOURCE + 4, SECOND, site);
        }
        Ok(0xdead_beef)
    }
}

impl SystemTextLogHost for Host {
    fn enabled(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        logger: u32,
        method: u32,
        site: u32,
    ) -> Result<u32, usize> {
        self.event(heap, 1, site, logger, method, 0)?;
        let result = match method {
            0x7118 => logger_enabled_2cea0(heap, logger),
            0x7518 => stream_enabled_2d430(heap, logger),
            _ => panic!("unexpected gate"),
        };
        if self.mode == 1 {
            heap.set_word(SOURCE, B, site);
            heap.set_word(SOURCE + 4, SECOND, site);
        }
        Ok(result)
    }
    fn prepare(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        logger: u32,
        method: u32,
        site: u32,
    ) -> Result<(), usize> {
        self.event(heap, 2, site, logger, method, 0)?;
        if self.mode == 2 {
            heap.set_word(SOURCE, B, site);
            heap.set_word(SOURCE + 4, SECOND, site);
        }
        Ok(())
    }
}

impl SystemNumberLogHost for Host {
    fn write_2da30(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        stream: u32,
        value_address: u32,
        site: u32,
    ) -> Result<u32, usize> {
        let value = heap.word(value_address, 0x2da3d);
        self.write(heap, stream, value, site)
    }
}

fn run(bytes: &mut [u8]) -> u32 {
    let request =
        std::array::from_fn(|i| u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap()));
    let mut heap = fixture(request);
    let mut host = Host {
        mode: request[1],
        events: Vec::new(),
        fail: None,
    };
    let mut stack = X87Stack::EMPTY;
    let result = if request[0] == 0 {
        log_text_2ced0(&mut heap, &mut stack, SOURCE, IMAGE + 0x3ea9c, &mut host)
    } else {
        log_number_2cfe0(&mut heap, &mut stack, SOURCE, NUMBER_SLOT, &mut host)
    }
    .unwrap();
    assert_eq!(stack, X87Stack::EMPTY);
    let mut output = vec![result];
    output.extend_from_slice(&heap.blocks[&(SOURCE - 4)][1..]);
    output.extend_from_slice(&heap.blocks[&FIRST]);
    output.extend_from_slice(&heap.blocks[&SECOND]);
    output.push(host.events.len() as u32);
    host.events.resize(5, [0; 8]);
    output.extend(host.events.into_iter().flatten());
    assert_eq!(output.len() * 4, RESPONSE);
    for (chunk, value) in bytes[REQUEST..].chunks_exact_mut(4).zip(output) {
        chunk.copy_from_slice(&value.to_le_bytes());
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
    command.arg(root.join("ArealMap.dll")).current_dir(root);
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
fn callback_errors_stop_before_the_next_operation() {
    for kind in 0..2 {
        for fail in 0..5 {
            let mut heap = fixture([kind, 0, 1, 0, 1, 2, 0, 0, 123]);
            let mut host = Host {
                mode: 0,
                events: Vec::new(),
                fail: Some(fail),
            };
            let mut stack = X87Stack::EMPTY;
            let result = if kind == 0 {
                log_text_2ced0(&mut heap, &mut stack, SOURCE, 123, &mut host)
            } else {
                log_number_2cfe0(&mut heap, &mut stack, SOURCE, NUMBER_SLOT, &mut host)
            };
            assert_eq!(result, Err(fail));
            assert_eq!(host.events.len(), fail + 1);
        }
    }
}

struct LiveHost {
    expected: X87Stack,
    calls: usize,
}

impl LiveHost {
    fn touch(&mut self, stack: &mut X87Stack) {
        assert_eq!(*stack, self.expected);
        stack.fadd_m32(1.0_f32.to_bits());
        self.expected = *stack;
        self.calls += 1;
    }
}

impl SystemLogHost for LiveHost {
    type Error = ();

    fn open(
        &mut self,
        _: &mut Heap,
        stack: &mut X87Stack,
        _: u32,
        _: u32,
        _: u32,
    ) -> Result<u32, ()> {
        self.touch(stack);
        Ok(HANDLE)
    }

    fn write_2db60(
        &mut self,
        _: &mut Heap,
        stack: &mut X87Stack,
        stream: u32,
        _: u32,
        _: u32,
    ) -> Result<u32, ()> {
        self.touch(stack);
        Ok(stream)
    }

    fn close(
        &mut self,
        _: &mut Heap,
        stack: &mut X87Stack,
        _: u32,
        _: u32,
        stream: u32,
        _: u32,
    ) -> Result<u32, ()> {
        self.touch(stack);
        Ok(stream)
    }
}

impl SystemTextLogHost for LiveHost {
    fn enabled(
        &mut self,
        _: &mut Heap,
        stack: &mut X87Stack,
        _: u32,
        _: u32,
        _: u32,
    ) -> Result<u32, ()> {
        self.touch(stack);
        Ok(1)
    }

    fn prepare(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        _: u32,
        _: u32,
        site: u32,
    ) -> Result<(), ()> {
        self.touch(stack);
        heap.set_word(NUMBER_SLOT, 0xdead_beef, site);
        Ok(())
    }
}

impl SystemNumberLogHost for LiveHost {
    fn write_2da30(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        stream: u32,
        value_address: u32,
        _: u32,
    ) -> Result<u32, ()> {
        self.touch(stack);
        assert_eq!(value_address, NUMBER_SLOT);
        assert_eq!(heap.word(value_address, 0x2da3d), 0xdead_beef);
        Ok(stream)
    }
}

#[test]
fn callbacks_share_live_x87_and_number_slot_is_read_after_prepare() {
    for numeric in [false, true] {
        let mut heap = fixture([u32::from(numeric), 0, 1, 0, 1, 2, 0, 123, 123]);
        let mut stack = X87Stack::EMPTY;
        stack.fld_m32(1.0_f32.to_bits());
        stack.fld_m32(2.0_f32.to_bits());
        let mut host = LiveHost {
            expected: stack,
            calls: 0,
        };
        let result = if numeric {
            log_number_2cfe0(&mut heap, &mut stack, SOURCE, NUMBER_SLOT, &mut host)
        } else {
            log_text_2ced0(&mut heap, &mut stack, SOURCE, IMAGE + 0x3ea9c, &mut host)
        };
        assert_eq!(result, Ok(FIRST));
        assert_eq!(host.calls, 5);
        assert_eq!(stack, host.expected);
        assert_eq!(stack.fstp_m32(), 7.0_f32.to_bits());
        assert_eq!(stack.fstp_m32(), 1.0_f32.to_bits());
    }
}

#[test]
#[ignore = "requires GOG ArealMap.dll and the x86 system insertion oracle"]
fn fixed_and_generated_match_native() {
    let mut inputs = Vec::new();
    for kind in 0..2 {
        for mode in 0..=8 {
            for target in 0..=5 {
                for enabled in [0, 1] {
                    for (limit, current) in [
                        (0, 0),
                        (0, 1),
                        (1, 0),
                        (0x8000_0000, 0x7fff_ffff),
                        (0x7fff_ffff, 0x8000_0000),
                        (u32::MAX, u32::MAX),
                    ] {
                        inputs.push(packet([
                            kind, mode, target, 1, enabled, limit, current, current, 123,
                        ]));
                    }
                }
            }
        }
    }
    for (input, (eax, expected)) in inputs.iter().zip(original(&inputs)) {
        let mut actual = input.clone();
        assert_eq!(run(&mut actual), eax);
        if let Some(i) = actual.iter().zip(&expected).position(|(a, b)| a != b) {
            panic!(
                "request {:02x?}, byte {i:#x}: Rust {:02x}, native {:02x}",
                &input[..REQUEST],
                actual[i],
                expected[i]
            );
        }
    }
    let bits = prop_oneof![3 => proptest::sample::select(vec![0, 1, u32::MAX, 0x8000_0000, 0x7fff_ffff]), 2 => any::<u32>()];
    property::compare(
        "ArealMap.dll RVA 0x2ced0 and 0x2cfe0, virtual insertion",
        property::seed(0x2ced0),
        1024,
        (
            0u32..2,
            0u32..=8,
            0u32..=5,
            bits.clone(),
            bits.clone(),
            bits.clone(),
            bits.clone(),
            bits,
            any::<u32>(),
        ),
        |(kind, mode, target, flag, enabled, limit, current, value, seed)| {
            packet([
                kind, mode, target, flag, enabled, limit, current, value, seed,
            ])
        },
        original,
        run,
    );
}
