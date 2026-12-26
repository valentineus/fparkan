use super::*;
use crate::{oracle, property};
use fparkan_x87::X87Stack;
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const REQUEST: usize = 336;
const RESPONSE: usize = 500;
const STORAGE: u32 = 0x200000;
const MANAGER: u32 = STORAGE + 8;
const IMAGE: u32 = 0x10000000;
const SCENES: [u32; 3] = [0, 0x400000, 0x401000];

fn get(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn heap_for(bytes: &[u8], owner: u32) -> Heap {
    let mut heap = Heap::default();
    heap.blocks.insert(
        STORAGE,
        bytes[136..REQUEST]
            .chunks_exact(4)
            .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
            .collect(),
    );
    super::super::construct_3ae0(&mut heap, MANAGER, SCENES[owner as usize], IMAGE);
    for at in (0x0c..=0x38).step_by(4).chain([0x50]) {
        heap.try_store_u32(MANAGER + at, get(bytes, 136 + 8 + at as usize))
            .unwrap();
    }
    heap
}

struct SceneHost {
    switch_at: u32,
    switch_owner: u32,
    writes: u32,
    successes: u32,
    action: u32,
    calls: u32,
    trace: [[u32; 6]; 8],
}

impl ActivationHost for SceneHost {
    fn query_interface(
        &mut self,
        heap: &mut Heap,
        arithmetic: &mut EffectArithmetic<'_>,
        receiver: u32,
        iid: u32,
        out: u32,
    ) -> Result<u32, TransformError> {
        if receiver == MANAGER {
            return query_manager_primary_3cf0(heap, receiver, iid, out, arithmetic, self);
        }
        if receiver == MANAGER + 4 {
            return query_manager_outer_3ca0(receiver, iid, |value, rva| {
                write_word(heap, out, value, rva)
            });
        }
        let owner = SCENES.iter().position(|&s| s == receiver).unwrap() as u32;
        let n = self.calls as usize;
        self.calls += 1;
        let t = &mut self.trace[n];
        t[0] = owner;
        t[1] = iid;
        t[2] = out.wrapping_sub(MANAGER);
        t[3] = read_word(heap, out, 0)?;
        if self.action & 1 != 0 {
            *arithmetic.cell ^= 0x91a2_b3c4;
        }
        if self.action & 2 != 0 {
            *arithmetic.mxcsr |= 0x20;
        }
        if self.action & 4 != 0 {
            arithmetic.stack.fld_m32(0x3f80_0000);
            arithmetic.stack.fstp_m32();
        }
        if self.action & 8 != 0 {
            let clock = read_word(heap, MANAGER + 0x38, 0)? ^ 0x8000_0000;
            write_word(heap, MANAGER + 0x38, clock, 0)?;
        }
        if self.writes & (1 << n) != 0 {
            write_word(heap, out, 0x7000_0000 | (owner << 16) | iid, 0)?;
        }
        t[4] = read_word(heap, out, 0)?;
        t[5] = (self.successes >> n) & 1;
        if n as u32 == self.switch_at {
            write_word(heap, MANAGER + 8, SCENES[self.switch_owner as usize], 0)?;
        }
        Ok(t[5])
    }

    fn import(
        &mut self,
        _: &mut Heap,
        _: &mut EffectArithmetic<'_>,
        _: ActivationImport,
    ) -> Result<u32, TransformError> {
        panic!("the isolated native vectors do not call imported getters")
    }
}

fn run(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESPONSE);
    let [op, owner, switch_at, switch_owner, writes, successes, iid, ticks, cw, sw, tw, mxcsr, action, cell] =
        std::array::from_fn(|i| get(bytes, i * 4));
    assert!(op <= 2 && (op != 0 || ticks != 0));
    let mut heap = heap_for(bytes, owner);
    let mut stack = X87Stack {
        status: sw as u16,
        tags: tw as u16,
        st: std::array::from_fn(|i| bytes[56 + i * 10..66 + i * 10].try_into().unwrap()),
    };
    let mut mxcsr = mxcsr;
    let mut cell = cell;
    let mut host = SceneHost {
        switch_at,
        switch_owner,
        writes,
        successes,
        action,
        calls: 0,
        trace: [[0; 6]; 8],
    };
    let mut arithmetic = EffectArithmetic {
        stack: &mut stack,
        mxcsr: &mut mxcsr,
        cell: &mut cell,
    };
    let result = match op {
        0 => activate_3d30(&mut heap, MANAGER, ticks, &mut arithmetic, &mut host),
        1 => query_manager_primary_3cf0(
            &mut heap,
            MANAGER,
            iid,
            MANAGER + 0x50,
            &mut arithmetic,
            &mut host,
        ),
        2 => query_manager_outer_3ca0(MANAGER + 4, iid, |value, rva| {
            write_word(&mut heap, MANAGER + 0x50, value, rva)
        }),
        _ => unreachable!(),
    }
    .unwrap();
    let out = &mut bytes[REQUEST..];
    for (i, word) in [
        result,
        host.calls,
        cw,
        u32::from(stack.status),
        u32::from(stack.tags),
        mxcsr,
        cell,
    ]
    .into_iter()
    .enumerate()
    {
        put(out, i * 4, word);
    }
    for (i, word) in host.trace.into_iter().flatten().enumerate() {
        put(out, 28 + i * 4, word);
    }
    for (dst, reg) in out[220..300].chunks_exact_mut(10).zip(stack.st) {
        dst.copy_from_slice(&reg);
    }
    for (i, word) in heap
        .blocks
        .remove(&STORAGE)
        .unwrap()
        .into_iter()
        .enumerate()
    {
        if i == 4 {
            assert!(SCENES.contains(&word));
        }
        put(out, 300 + i * 4, word);
    }
    0
}

fn fixture(header: [u32; 14], mut seed: u64) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    for (i, word) in header.into_iter().enumerate() {
        put(&mut bytes, i * 4, word);
    }
    let mut next = || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 32) as u32
    };
    for reg in bytes[56..136].chunks_exact_mut(10) {
        let significand = ((u64::from(next()) << 32) | u64::from(next())) | (1 << 63);
        reg[..8].copy_from_slice(&significand.to_le_bytes());
        reg[8..].copy_from_slice(&0x3fffu16.to_le_bytes());
    }
    for word in bytes[136..REQUEST].chunks_exact_mut(4) {
        word.copy_from_slice(&next().to_le_bytes());
    }
    bytes
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_EFFECT_MANAGER_ACTIVATION_ORACLE").unwrap_or_else(|| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/oracle/layer1/render-vtable/contact-support-18800/stage-cascade/effect-manager-activation.exe")
            .into_os_string()
    });
    let dll = std::env::var_os("FPARKAN_ANIMESH_DLL").unwrap_or_else(|| {
        PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy\AniMesh.dll").into_os_string()
    });
    let mut command = Command::new(exe);
    command.arg(dll).arg("--vectors");
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    Query(u32, u32),
    Import(ActivationImport),
}

struct InitialHost {
    events: Vec<Event>,
    fail_at: Option<usize>,
    clear_table_after_first: bool,
}

impl ActivationHost for InitialHost {
    fn query_interface(
        &mut self,
        heap: &mut Heap,
        _: &mut EffectArithmetic<'_>,
        receiver: u32,
        iid: u32,
        out: u32,
    ) -> Result<u32, TransformError> {
        assert_eq!(receiver, MANAGER);
        let n = self.events.len();
        self.events.push(Event::Query(iid, out));
        write_word(heap, out, 0x7000_0000 | iid, 0)?;
        if self.clear_table_after_first && n == 0 {
            write_word(heap, MANAGER, 0, 0)?;
        }
        if self.fail_at == Some(n) {
            return Err(TransformError::Call {
                rva: 0x3f79,
                address: 0,
            });
        }
        // The caller ignores even a zero QI result.
        Ok(0)
    }

    fn import(
        &mut self,
        heap: &mut Heap,
        _: &mut EffectArithmetic<'_>,
        import: ActivationImport,
    ) -> Result<u32, TransformError> {
        let n = self.events.len();
        self.events.push(Event::Import(import));
        // The previous imported return has already been stored.
        if n == 9 {
            assert_eq!(read_word(heap, MANAGER + 0x14, 0), Ok(0x6100_0001));
        } else if n == 10 {
            assert_eq!(read_word(heap, MANAGER + 0x30, 0), Ok(0x6100_0002));
        }
        if self.fail_at == Some(n) {
            return Err(TransformError::Call {
                rva: 0x3ff4,
                address: 0,
            });
        }
        Ok(0x6100_0001 + (n as u32 - 8))
    }
}

fn initial_host(fail_at: Option<usize>, clear_table_after_first: bool) -> InitialHost {
    InitialHost {
        events: Vec::new(),
        fail_at,
        clear_table_after_first,
    }
}

#[test]
fn later_activation_only_publishes_unsigned_clock() {
    for (ticks, expected) in [
        (1, 0x3f80_0000),
        (0x0100_0001, 0x4b80_0000),
        (0x8000_0001, 0x4f00_0000),
        (u32::MAX, 0x4f80_0000),
    ] {
        let input = fixture([0; 14], 17);
        let mut heap = heap_for(&input, 0);
        let mut expected_storage = heap.blocks[&STORAGE].clone();
        expected_storage[2 + 0x38 / 4] = expected;
        let mut stack = X87Stack::EMPTY;
        let mut mxcsr = 0x1f80;
        let mut cell = 0;
        let mut host = initial_host(None, false);
        assert_eq!(
            activate_3d30(
                &mut heap,
                MANAGER,
                ticks,
                &mut EffectArithmetic {
                    stack: &mut stack,
                    mxcsr: &mut mxcsr,
                    cell: &mut cell,
                },
                &mut host,
            ),
            Ok(0)
        );
        assert!(host.events.is_empty());
        assert_eq!(heap.blocks[&STORAGE], expected_storage);
    }
}

#[test]
fn primary_query_routes_to_the_current_owner() {
    let input = fixture([0; 14], 17);
    let mut heap = heap_for(&input, 1);
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut cell = 0;
    let mut host = SceneHost {
        switch_at: 0,
        switch_owner: 2,
        writes: 3,
        successes: 1,
        action: 0,
        calls: 0,
        trace: [[0; 6]; 8],
    };
    let mut arithmetic = EffectArithmetic {
        stack: &mut stack,
        mxcsr: &mut mxcsr,
        cell: &mut cell,
    };
    assert_eq!(
        query_manager_primary_3cf0(
            &mut heap,
            MANAGER,
            6,
            MANAGER + 0x50,
            &mut arithmetic,
            &mut host
        ),
        Ok(1)
    );
    assert_eq!(
        query_manager_primary_3cf0(
            &mut heap,
            MANAGER,
            6,
            MANAGER + 0x50,
            &mut arithmetic,
            &mut host
        ),
        Ok(0)
    );
    assert_eq!((host.trace[0][0], host.trace[1][0]), (1, 2));
    assert_eq!(read_word(&heap, MANAGER + 0x50, 0), Ok(0x7002_0006));
}

#[test]
fn initial_activation_orders_queries_imports_and_clock() {
    let input = fixture([0; 14], 17);
    let mut heap = heap_for(&input, 0);
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut cell = 0;
    let mut host = initial_host(None, false);
    let result = activate_3d30(
        &mut heap,
        MANAGER,
        0,
        &mut EffectArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
            cell: &mut cell,
        },
        &mut host,
    );
    assert_eq!(result, Ok(0x6100_0003));
    let queries = [
        (6, 0x0c),
        (0x0b, 0x1c),
        (0x18, 0x18),
        (0x0a, 0x20),
        (0x16, 0x24),
        (0x0d, 0x10),
        (0x0e, 0x28),
        (0x109, 0x2c),
    ];
    let mut expected: Vec<_> = queries
        .into_iter()
        .map(|(iid, off)| Event::Query(iid, MANAGER + off))
        .collect();
    expected.extend([
        Event::Import(ActivationImport::TerrainShade),
        Event::Import(ActivationImport::WorldQueue),
        Event::Import(ActivationImport::TerrainWorld),
    ]);
    assert_eq!(host.events, expected);
    for (iid, off) in queries {
        assert_eq!(read_word(&heap, MANAGER + off, 0), Ok(0x7000_0000 | iid));
    }
    for (off, value) in [
        (0x14, 0x6100_0001),
        (0x30, 0x6100_0002),
        (0x34, 0x6100_0003),
        (0x38, 0),
    ] {
        assert_eq!(read_word(&heap, MANAGER + off, 0), Ok(value));
    }
}

#[test]
fn initial_activation_preserves_effects_before_failure() {
    for (fail_at, clear, error, count) in [
        (
            Some(2),
            false,
            TransformError::Call {
                rva: 0x3f79,
                address: 0,
            },
            3,
        ),
        (
            Some(9),
            false,
            TransformError::Call {
                rva: 0x3ff4,
                address: 0,
            },
            10,
        ),
        (
            None,
            true,
            TransformError::Read {
                rva: 0x3f88,
                address: 0,
            },
            1,
        ),
    ] {
        let input = fixture([0; 14], 17);
        let mut heap = heap_for(&input, 0);
        let old_clock = read_word(&heap, MANAGER + 0x38, 0).unwrap();
        let mut stack = X87Stack::EMPTY;
        let mut mxcsr = 0x1f80;
        let mut cell = 0;
        let mut host = initial_host(fail_at, clear);
        let result = activate_3d30(
            &mut heap,
            MANAGER,
            0,
            &mut EffectArithmetic {
                stack: &mut stack,
                mxcsr: &mut mxcsr,
                cell: &mut cell,
            },
            &mut host,
        );
        assert_eq!(result, Err(error));
        assert_eq!(host.events.len(), count);
        assert_eq!(read_word(&heap, MANAGER + 0x0c, 0), Ok(0x7000_0006));
        assert_eq!(read_word(&heap, MANAGER + 0x38, 0), Ok(old_clock));
        assert_eq!(stack, X87Stack::EMPTY);
        if fail_at == Some(9) {
            assert_eq!(read_word(&heap, MANAGER + 0x14, 0), Ok(0x6100_0001));
        }
    }
}

#[test]
#[ignore = "requires SHA-checked GOG images and the x86 Effect oracle"]
fn fixed_query_and_nonzero_clock_vectors_match_original() {
    let mut inputs = Vec::new();
    for op in 0..3 {
        for owner in 0..3 {
            for iid in [0, 0x13, 0x12, u32::MAX] {
                inputs.push(fixture(
                    [
                        op,
                        owner,
                        0,
                        2,
                        1,
                        1,
                        iid,
                        0x8000_0001,
                        0x7f,
                        0,
                        0xffff,
                        0x1f80,
                        15,
                        7,
                    ],
                    9,
                ));
            }
        }
    }
    let outputs = original(&inputs);
    for (index, (mut input, (eax, expected))) in inputs.into_iter().zip(outputs).enumerate() {
        assert_eq!(run(&mut input), eax, "case {index}");
        for (at, (&actual, &want)) in input.iter().zip(&expected).enumerate() {
            assert_eq!(actual, want, "case {index} byte {at:#x}");
        }
    }
}

#[test]
#[ignore = "requires SHA-checked GOG images and the x86 Effect oracle"]
fn generated_matches_original() {
    let iid = prop_oneof![Just(0), Just(0x13), Just(0x12), any::<u32>()];
    let ticks = prop_oneof![Just(1), Just(0x8000_0000), Just(u32::MAX), 1u32..=u32::MAX];
    property::compare(
        "Effect.dll RVA 0x3cf0/0x3ca0/0x3d30 event 4 nonzero",
        property::seed(0x3d30),
        1024,
        (
            0u32..3,
            0u32..3,
            0u32..3,
            iid,
            ticks,
            any::<u32>(),
            any::<u64>(),
        ),
        |(op, owner, switch_owner, iid, ticks, action, seed)| {
            let top = (seed as u32 >> 5) & 7;
            let depth = (seed as u32 >> 8) & 7;
            let sw = (top << 11) | ((seed as u32 >> 16) & 0x473f);
            let mut tw = 0xffff;
            for i in 0..depth {
                tw &= !(3 << (((top + i) & 7) * 2));
            }
            fixture(
                [
                    op,
                    owner,
                    0,
                    switch_owner,
                    action,
                    action >> 8,
                    iid,
                    ticks,
                    0x7f,
                    sw,
                    tw,
                    0x1f80,
                    action,
                    seed as u32,
                ],
                seed,
            )
        },
        original,
        run,
    );
}
