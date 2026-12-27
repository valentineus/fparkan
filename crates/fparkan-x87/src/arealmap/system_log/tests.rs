use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::path::PathBuf;
use std::process::Command;

const IMAGE: u32 = 0x1000_0000;
const SOURCE: u32 = 0x4000;
const FIRST: u32 = 0x5000;
const SECOND: u32 = 0x6000;
const TABLE_A: u32 = 0x7000;
const TABLE_B: u32 = 0x7400;
const HANDLE: u32 = 0x8000;
const WORDS: usize = 0x134 / 4;
const REQUEST: usize = 7 * 4;
const RESPONSE: usize = (1 + 3 * WORDS + 1 + 10 * 8) * 4;
const COUNTS: [u32; 6] = [0, 1, 2, 3, u32::MAX, 0x8000_0000];

fn live_stack() -> X87Stack {
    let mut stack = X87Stack::EMPTY;
    stack.status = 0x3800;
    stack.tags = 0x3fff;
    stack.st[0] = [0, 0, 0, 0, 0, 0, 0, 0x80, 0xff, 0x3f];
    stack
}

fn packet(request: [u32; 7]) -> Vec<u8> {
    let mut bytes: Vec<_> = request.into_iter().flat_map(u32::to_le_bytes).collect();
    bytes.resize(REQUEST + RESPONSE, 0);
    bytes
}

fn next(seed: &mut u32) -> u32 {
    *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    *seed
}

fn fixture(request: [u32; 7]) -> Heap {
    let mut heap = Heap::default();
    let mut seed = request[6];
    let mut source = vec![0];
    source.extend((0..WORDS).map(|_| next(&mut seed)));
    heap.blocks.insert(SOURCE - 4, source);
    for address in [FIRST, SECOND] {
        heap.blocks
            .insert(address, (0..WORDS).map(|_| next(&mut seed)).collect());
    }
    heap.blocks.insert(TABLE_A, vec![0x7100, 0x7104]);
    heap.blocks.insert(TABLE_B, vec![0x7500, 0x7504]);
    let target = [0, FIRST, SOURCE, FIRST + 1, FIRST + 3, SOURCE - 4][request[1] as usize];
    for (offset, value) in [
        (0, if request[0] == 8 { TABLE_B } else { TABLE_A }),
        (4, target),
        (8, request[5]),
        (0x120, request[2]),
        (0x124, request[4]),
    ] {
        heap.set_word(SOURCE + offset, value, 0);
    }
    let length = (request[6] >> 8) % 24;
    for i in 0..length {
        heap.set_byte(
            SOURCE + 0x1c + i,
            b'a' + (request[6].wrapping_add(i) % 26) as u8,
            0,
        );
    }
    heap.set_byte(SOURCE + 0x1c + length, 0, 0);
    heap
}

struct Host {
    mode: u32,
    calls: u32,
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
    ) -> Result<u32, Self::Error> {
        assert_eq!(logger, SOURCE);
        self.event(heap, 1, site, logger, method, 0)?;
        match self.mode {
            1 => {
                heap.set_word(SOURCE, TABLE_B, site);
                heap.set_word(SOURCE + 4, SECOND, site);
            }
            2 => heap.set_word(SOURCE + 8, 0, site),
            3 => heap.set_word(SOURCE + 8, 3, site),
            4 => {
                heap.set_word(SOURCE, TABLE_B, site);
                heap.set_word(SOURCE + 4, 0, site);
            }
            _ => {}
        }
        Ok(if self.mode == 5 { 0 } else { HANDLE })
    }

    fn write_2db60(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        stream: u32,
        text: u32,
        site: u32,
    ) -> Result<u32, Self::Error> {
        self.event(heap, 2, site, stream, 0, text)?;
        self.calls += 1;
        if self.mode == 2 && self.calls == 1 {
            heap.set_word(SOURCE + 8, 3, site);
        }
        if self.mode == 3 && self.calls == 2 {
            heap.set_word(SOURCE + 8, 1, site);
        }
        if self.mode == 6 && self.calls == 1 {
            heap.set_word(SOURCE, TABLE_B, site);
            heap.set_word(SOURCE + 8, 1, site);
        }
        Ok(stream)
    }

    fn close(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        logger: u32,
        method: u32,
        stream: u32,
        site: u32,
    ) -> Result<u32, Self::Error> {
        self.event(heap, 3, site, logger, method, stream)?;
        if self.mode == 7 {
            heap.set_word(SOURCE + 4, SECOND, site);
        }
        Ok(0xdead_beef)
    }
}

fn run(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESPONSE);
    let request =
        std::array::from_fn(|i| u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap()));
    let mut heap = fixture(request);
    let mut host = Host {
        mode: request[0],
        calls: 0,
        events: Vec::new(),
        fail: None,
    };
    let mut stack = live_stack();
    let result =
        log_stream_2d360(&mut heap, &mut stack, SOURCE, request[3], IMAGE, &mut host).unwrap();
    assert_eq!(stack, live_stack());
    let mut values = vec![result];
    values.extend_from_slice(&heap.blocks[&(SOURCE - 4)][1..]);
    values.extend_from_slice(&heap.blocks[&FIRST]);
    values.extend_from_slice(&heap.blocks[&SECOND]);
    values.push(host.events.len() as u32);
    host.events.resize(10, [0; 8]);
    values.extend(host.events.into_iter().flatten());
    assert_eq!(values.len() * 4, RESPONSE);
    for (chunk, value) in bytes[REQUEST..].chunks_exact_mut(4).zip(values) {
        chunk.copy_from_slice(&value.to_le_bytes());
    }
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_AREALMAP_SYSTEM_LOG_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/arealmap-system-log.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let mut command = Command::new(exe);
    command.arg(root.join("ArealMap.dll")).current_dir(root);
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
fn callback_errors_stop_the_sequence() {
    for fail in 0..6 {
        let request = [2, 1, 1, 0, 0, 0, 123];
        let mut heap = fixture(request);
        let mut host = Host {
            mode: 2,
            calls: 0,
            events: Vec::new(),
            fail: Some(fail),
        };
        let mut stack = X87Stack::EMPTY;
        assert_eq!(
            log_stream_2d360(&mut heap, &mut stack, SOURCE, 0, IMAGE, &mut host),
            Err(fail)
        );
        assert_eq!(host.events.len(), fail + 1);
    }
}

struct StackHost(Host);

impl SystemLogHost for StackHost {
    type Error = usize;

    fn open(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        logger: u32,
        method: u32,
        site: u32,
    ) -> Result<u32, Self::Error> {
        assert_eq!(*stack, live_stack());
        stack.status |= 0x20;
        stack.st[0][0] = 0x42;
        self.0.open(heap, stack, logger, method, site)
    }

    fn write_2db60(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        stream: u32,
        text: u32,
        site: u32,
    ) -> Result<u32, Self::Error> {
        assert_eq!((stack.status, stack.st[0][0]), (0x3820, 0x42));
        self.0.write_2db60(heap, stack, stream, text, site)
    }

    fn close(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        logger: u32,
        method: u32,
        stream: u32,
        site: u32,
    ) -> Result<u32, Self::Error> {
        assert_eq!((stack.status, stack.st[0][0]), (0x3820, 0x42));
        self.0.close(heap, stack, logger, method, stream, site)
    }
}

#[test]
fn callbacks_share_the_live_x87_stack() {
    let mut heap = fixture([0, 1, 1, 0, 0, 1, 123]);
    let mut host = StackHost(Host {
        mode: 0,
        calls: 0,
        events: Vec::new(),
        fail: None,
    });
    let mut stack = live_stack();
    log_stream_2d360(&mut heap, &mut stack, SOURCE, 0, IMAGE, &mut host).unwrap();
    assert_eq!((stack.status, stack.st[0][0]), (0x3820, 0x42));
    assert_eq!(host.0.events.len(), 4);
}

#[test]
#[ignore = "requires GOG ArealMap.dll and the x86 System log oracle"]
fn fixed_and_generated_match_native() {
    let mut inputs = Vec::new();
    let thresholds = [
        (0, 0),
        (1, 0),
        (0, 1),
        (0x8000_0000, 0x7fff_ffff),
        (0x7fff_ffff, 0x8000_0000),
        (u32::MAX, u32::MAX),
    ];
    for mode in 0..=8 {
        for target in 0..=5 {
            for enabled in [0, u32::MAX] {
                for (level, limit) in thresholds {
                    for count in COUNTS {
                        inputs.push(packet([
                            mode,
                            target,
                            enabled,
                            level,
                            limit,
                            count,
                            0x1234_5678,
                        ]));
                    }
                }
            }
        }
    }
    for (input, (eax, expected)) in inputs.iter().zip(original(&inputs)) {
        let mut actual = input.clone();
        assert_eq!(run(&mut actual), eax);
        if actual != expected {
            let at = actual
                .iter()
                .zip(&expected)
                .position(|(a, b)| a != b)
                .unwrap();
            panic!(
                "fixed System log input {:02x?}, byte {at:#x}: expected {:02x}, got {:02x}",
                &input[..REQUEST],
                expected[at],
                actual[at]
            );
        }
    }
    let bits = prop_oneof![
        3 => proptest::sample::select(vec![0, 1, u32::MAX, 0x7fff_ffff, 0x8000_0000]),
        2 => any::<u32>(),
    ];
    property::compare(
        "ArealMap.dll RVA 0x2d360, System log",
        property::seed(0x2d360),
        1024,
        (
            0u32..=8,
            0u32..=5,
            bits.clone(),
            bits.clone(),
            bits,
            proptest::sample::select(COUNTS.to_vec()),
            any::<u32>(),
        ),
        |(mode, target, enabled, level, limit, count, seed)| {
            packet([mode, target, enabled, level, limit, count, seed])
        },
        original,
        run,
    );
}
