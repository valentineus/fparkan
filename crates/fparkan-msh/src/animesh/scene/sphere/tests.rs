use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::path::{Path, PathBuf};
use std::process::Command;

const REQUEST: usize = 584;
const RESPONSE: usize = 580;
const MEMORY: usize = 480;
const SPHERE: usize = 0x114;
const ROOT: usize = 0x164;
const DATA: usize = 104;
const ONE: u32 = 0x3f80_0000;
const IDENTITY: [u32; 16] = [ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE];

fn read_word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn write_word(bytes: &mut [u8], at: usize, word: u32) {
    bytes[at..at + 4].copy_from_slice(&word.to_le_bytes());
}

fn write_words(bytes: &mut [u8], at: usize, words: impl IntoIterator<Item = u32>) {
    for (i, word) in words.into_iter().enumerate() {
        write_word(bytes, at + 4 * i, word);
    }
}

fn next(state: &mut u32) -> u32 {
    *state ^= *state << 13;
    *state ^= *state >> 17;
    *state ^= *state << 5;
    *state
}

#[allow(clippy::too_many_arguments)]
fn packet(
    mode: u32,
    output: usize,
    sphere: [u32; 4],
    root: [u32; 16],
    seed: u32,
    live: bool,
    flags: u16,
    mxcsr: u32,
) -> Vec<u8> {
    assert!(output <= MEMORY - 16);
    let mut bytes = vec![0; REQUEST + RESPONSE];
    write_words(
        &mut bytes,
        0,
        [
            mode,
            output as u32,
            0x007f,
            u32::from(flags & 0x473f) | if live { 0x3800 } else { 0 },
            if live { 0x3fff } else { 0xffff },
            mxcsr,
        ],
    );
    let mut state = seed | 1;
    for reg in bytes[24..DATA].chunks_exact_mut(10) {
        let n = next(&mut state);
        let significand = 0x8000_0000_0000_0000 | (u64::from(n) << 31);
        reg[..8].copy_from_slice(&significand.to_le_bytes());
        let exponent = 0x3f00 | ((n >> 16) as u16 & 0x80ff);
        reg[8..].copy_from_slice(&exponent.to_le_bytes());
    }
    let memory = &mut bytes[DATA..REQUEST];
    for byte in memory.iter_mut() {
        *byte = next(&mut state) as u8;
    }
    write_words(memory, SPHERE, sphere);
    write_words(memory, ROOT, root);
    bytes
}

fn fixed_packet(mode: u32, output: usize, sphere: [u32; 4], root: [u32; 16]) -> Vec<u8> {
    let mut bytes = packet(mode, output, sphere, root, 1, false, 0, 0x1f80);
    bytes[24..DATA].fill(0);
    bytes[DATA..DATA + MEMORY].fill(0xa5);
    write_words(&mut bytes[DATA..REQUEST], SPHERE, sphere);
    write_words(&mut bytes[DATA..REQUEST], ROOT, root);
    bytes
}

fn run_packet(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESPONSE);
    let mut stack = X87Stack {
        status: read_word(bytes, 12) as u16,
        tags: read_word(bytes, 16) as u16,
        st: [[0; 10]; 8],
    };
    stack
        .st
        .as_flattened_mut()
        .copy_from_slice(&bytes[24..DATA]);
    let mode = read_word(bytes, 0);
    let output = read_word(bytes, 4);
    let mxcsr = read_word(bytes, 20);
    let mut memory = [0; MEMORY];
    memory.copy_from_slice(&bytes[DATA..REQUEST]);
    let eax = mesh_sphere_in_memory_14580(
        &mut memory,
        SPHERE as u32,
        ROOT as u32,
        mode,
        output,
        &mut stack,
    )
    .unwrap();
    let reply = &mut bytes[REQUEST..];
    write_words(
        reply,
        0,
        [
            eax,
            0x007f,
            u32::from(stack.status),
            u32::from(stack.tags),
            mxcsr,
        ],
    );
    reply[20..100].copy_from_slice(stack.st.as_flattened());
    reply[100..].copy_from_slice(&memory);
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_ANIMESH_SPHERE_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/animesh-pose-20261226/sphere/animesh_sphere.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(Path::new(&root).join("AniMesh.dll"));
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

fn translated() -> [u32; 16] {
    let mut root = IDENTITY;
    root[3] = 0x4080_0000;
    root[7] = 0x40a0_0000;
    root[11] = 0x40c0_0000;
    root
}

#[test]
fn copy_order_and_raw_radius() {
    let sphere = [ONE, 0x4000_0000, 0x4040_0000, 0x7f81_2345];
    for mode in [0, 1, 3, 0x8000_0002, u32::MAX] {
        let mut output = [0; 4];
        let mut stack = X87Stack::EMPTY;
        let eax = mesh_sphere_14580(&sphere, &translated(), mode, &mut output, &mut stack);
        assert_eq!((eax, output, stack), (sphere[3], sphere, X87Stack::EMPTY));

        let mut memory = [0; 24];
        write_words(&mut memory, 4, sphere);
        let eax =
            mesh_sphere_in_memory_14580(&mut memory, 4, u32::MAX, mode, 8, &mut stack).unwrap();
        assert_eq!(eax, ONE);
        assert_eq!(
            std::array::from_fn::<_, 4, _>(|i| read_word(&memory, 8 + 4 * i)),
            [ONE; 4]
        );
        assert_eq!(stack, X87Stack::EMPTY);
    }
}

#[test]
fn translated_sphere_and_invalid_ranges() {
    let sphere = [ONE, 0x4000_0000, 0x4040_0000, 0x7f81_2345];
    let mut output = [0; 4];
    let mut stack = X87Stack::EMPTY;
    let eax = mesh_sphere_14580(&sphere, &translated(), 2, &mut output, &mut stack);
    assert_eq!(eax, sphere[3]);
    assert_eq!(output, [0x40a0_0000, 0x40e0_0000, 0x4110_0000, sphere[3]]);
    assert_eq!((stack.status, stack.tags), (0, 0xffff));

    for (sphere, root, output, field) in [
        (u32::MAX, 0, 0, "sphere"),
        (0, 0, u32::MAX, "output"),
        (0, u32::MAX, 0, "root matrix"),
    ] {
        let mut memory = [0xa5; 64];
        let before = memory;
        let mut stack = X87Stack::EMPTY;
        let error = mesh_sphere_in_memory_14580(&mut memory, sphere, root, 2, output, &mut stack)
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("0x14580") && error.contains(field),
            "{error}"
        );
        assert_eq!(memory, before);
    }
}

#[test]
fn authored_sphere_with_observed_root_native_vector() {
    // Sphere: bases.rlb/r_m_01.msh Res2+60. Root: the separate initial
    // mesh+0x164 observation in initial-20261226-102852-140/window-native.log.
    // The pair is a controlled hybrid, not a captured call to 0x14580.
    let sphere = [0x36ec_0000, 0xbd6b_1de0, 0xbfc7_6127, 0x4073_6f46];
    let root = [
        0xbf32_35bf,
        0x3f37_c929,
        0x8000_0000,
        0x43d1_0d35,
        0xbf37_c929,
        0xbf32_35bf,
        0,
        0x4433_5bb6,
        0x8000_0000,
        0,
        ONE,
        ONE,
        0,
        0,
        0,
        ONE,
    ];
    let mut bytes = fixed_packet(2, 0x1b0, sphere, root);
    assert_eq!(run_packet(&mut bytes), 0);
    let reply = &bytes[REQUEST..];
    assert_eq!(read_word(reply, 0), sphere[3]);
    assert_eq!(read_word(reply, 8), 0x0020);
    assert_eq!(read_word(reply, 12), 0xffff);
    assert_eq!(read_word(reply, 16), 0x1f80);
    assert_eq!(
        std::array::from_fn::<_, 4, _>(|i| read_word(reply, 100 + 0x1b0 + 4 * i)),
        [0x43d1_07ee, 0x4433_5e45, 0xbf0e_c24e, sphere[3]]
    );
    let registers = concat!(
        "00000000000000000000",
        "0000000000726da9edbf",
        "0000000000ee07d10740",
        "0000000000d7a6a3fa3f",
        "00000000000000000080",
        "0000000000455eb30840",
        "0000000000000080ff3f",
        "00000000004ec28efebf",
    );
    let expected: Vec<_> = (0..registers.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&registers[i..i + 2], 16).unwrap())
        .collect();
    assert_eq!(&reply[20..100], expected);
}

#[test]
#[ignore = "requires the SHA-checked x86 AniMesh sphere oracle"]
fn fixed_matches_native() {
    let sphere = [ONE, 0x4000_0000, 0x4040_0000, 0x7f81_2345];
    let inputs: Vec<_> = [
        (0, SPHERE + 4),
        (1, SPHERE - 4),
        (2, SPHERE),
        (2, ROOT + 4),
        (3, ROOT - 3),
        (u32::MAX, 0x1b0),
    ]
    .into_iter()
    .map(|(mode, output)| fixed_packet(mode, output, sphere, translated()))
    .collect();
    let results = original(&inputs);
    for (mut input, (eax, expected)) in inputs.into_iter().zip(results) {
        assert_eq!(run_packet(&mut input), eax);
        assert_eq!(input, expected);
    }
}

fn number() -> impl Strategy<Value = u32> + Clone {
    prop_oneof![
        4 => proptest::sample::select(vec![
            0, 0x8000_0000, 1, 0x8000_0001, 0x0080_0000, ONE,
            0xbf80_0000, 0x7f80_0000, 0xff80_0000, 0x7fc1_2345, 0x7f81_2345,
        ]),
        3 => any::<u32>(),
        4 => (0_u32..=0x807f_ffff, 112_u32..=142)
            .prop_map(|(bits, exponent)| (bits & 0x807f_ffff) | (exponent << 23)),
    ]
}

#[test]
#[ignore = "requires the SHA-checked x86 AniMesh sphere oracle"]
fn generated_matches_native() {
    let modes = prop_oneof![
        4 => Just(2u32),
        2 => Just(0u32),
        2 => Just(1u32),
        2 => Just(3u32),
        2 => any::<u32>(),
    ];
    let outputs = prop_oneof![
        4 => (SPHERE - 15) as u32..=(SPHERE + 15) as u32,
        4 => (ROOT - 15) as u32..=(ROOT + 47) as u32,
        2 => 0u32..=(MEMORY - 16) as u32,
    ];
    let strategy = (
        modes,
        outputs,
        proptest::array::uniform4(number()),
        proptest::array::uniform16(number()),
        any::<u32>(),
        any::<bool>(),
        any::<u16>(),
        proptest::sample::select(vec![0x1f80, 0x3f81, 0x5fa0, 0x9fc0]),
    );
    property::compare(
        "AniMesh.dll RVA 0x14580",
        property::seed(0x14580),
        1024,
        strategy,
        |(mode, output, sphere, root, seed, live, flags, mxcsr)| {
            packet(
                mode,
                output as usize,
                sphere,
                root,
                seed,
                live,
                flags,
                mxcsr,
            )
        },
        original,
        run_packet,
    );
}

fn capture_value<'a>(line: &'a str, name: &str) -> &'a str {
    line.split_whitespace()
        .filter_map(|field| field.split_once('='))
        .find_map(|(key, value)| (key == name).then_some(value))
        .unwrap_or_else(|| panic!("missing {name} in {line}"))
}

#[test]
#[ignore = "requires the provider5 Terrain child-query TSV"]
fn autodemo_building_projects_its_live_local_sphere() {
    let path = std::env::var_os("FPARKAN_TERRAIN_CHILDREN_REPLAY")
        .expect("set FPARKAN_TERRAIN_CHILDREN_REPLAY to the provider5 TSV");
    let capture = std::fs::read_to_string(path).unwrap();
    let row = |prefix: &str| {
        let mut rows = capture.lines().filter_map(|line| line.strip_prefix(prefix));
        let output: Vec<_> = rows
            .next()
            .expect("missing live replay row")
            .split('\t')
            .collect();
        assert_eq!(rows.next(), None, "duplicate {prefix} record");
        output
    };
    let word = |value: &str| u32::from_str_radix(value, 16).unwrap();
    let fpu = |prefix: &str| {
        let fields = row(prefix);
        assert_eq!(fields.len(), 11);
        assert_eq!(word(fields[0]), 0x007f);
        X87Stack {
            status: u16::try_from(word(fields[1])).unwrap(),
            tags: u16::try_from(word(fields[2])).unwrap(),
            st: std::array::from_fn(|slot| {
                let bits = fields[slot + 3];
                assert_eq!(bits.len(), 20);
                std::array::from_fn(|byte| {
                    u8::from_str_radix(&bits[2 * byte..2 * byte + 2], 16).unwrap()
                })
            }),
        }
    };
    let fields: Vec<_> = row("mesh-sphere\t").into_iter().map(word).collect();
    assert_eq!(fields.len(), 35);
    assert_eq!(fields[1], fields[2] + 4, "building mesh IID18 receiver");
    assert_eq!(fields[4], 2);
    let sphere: [u32; 4] = fields[7..11].try_into().unwrap();
    let root: [u32; 16] = fields[11..27].try_into().unwrap();
    let mut output: [u32; 4] = fields[27..31].try_into().unwrap();
    let mut stack = fpu("fpu\tmesh-sphere-before\t");
    let eax = mesh_sphere_14580(&sphere, &root, fields[4], &mut output, &mut stack);
    assert_eq!(eax, fields[6]);
    assert_eq!(output, fields[31..35]);
    assert_eq!(stack, fpu("fpu\tmesh-sphere-after\t"));
}

fn capture_hex(line: &str, name: &str) -> u32 {
    u32::from_str_radix(capture_value(line, name), 16).unwrap()
}

fn capture_words<const N: usize>(line: &str, address: u32) -> [u32; N] {
    let mut words = line.split_whitespace();
    assert_eq!(
        u32::from_str_radix(words.next().unwrap(), 16).unwrap(),
        address,
        "{line}"
    );
    let result = std::array::from_fn(|_| u32::from_str_radix(words.next().unwrap(), 16).unwrap());
    assert_eq!(words.next(), None, "{line}");
    result
}

#[test]
#[ignore = "requires a local PHASE_SW Terrain-to-AniMesh capture"]
fn terrain_sphere_matches_live_projection() {
    let path = std::env::var_os("FPARKAN_ANIMESH_SPHERE_LIVE_REPLAY")
        .expect("path to window-native.log from the PHASE_SW boundary capture");
    let bytes = std::fs::read(path).unwrap();
    // CDB may use a local code page in its diagnostics. Capture records are ASCII.
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<_> = text.lines().collect();
    let mut route = None;
    let mut pending = None;
    let mut first_root = None;
    let mut root_changed = false;
    let mut completed = 0;
    let mut last_sequence = None;
    for (i, &line) in lines.iter().enumerate() {
        if line.starts_with("PHASE_SW_CALL ") && capture_value(line, "stage") == "5" {
            route = Some(line);
        } else if line.starts_with("PHASE_SW_SPHERE_IN ") {
            assert!(
                pending.is_none(),
                "sphere input arrived before its previous output"
            );
            let parent_call = route.take().expect("missing Terrain call");
            let sequence = capture_value(line, "seq").parse::<u32>().unwrap();
            assert_eq!(
                capture_value(parent_call, "seq").parse::<u32>().unwrap(),
                sequence
            );
            assert!(last_sequence.is_none_or(|previous| previous < sequence));
            assert_eq!(capture_value(parent_call, "kind"), "1");
            assert_eq!(
                capture_hex(line, "caller"),
                capture_hex(parent_call, "target") + (0x13619 - 0x13530),
                "return to Terrain+13619 for seq {sequence}"
            );
            let mesh = capture_hex(line, "mesh");
            assert_eq!(capture_hex(line, "receiver"), mesh + 4);
            assert_eq!(capture_hex(line, "selector"), 2);
            assert_eq!(capture_hex(line, "cw"), 0x007f);
            assert_eq!(
                capture_hex(line, "tw"),
                0xffff,
                "expected an empty x87 stack"
            );
            let sphere = capture_words::<4>(lines[i + 1], mesh + 0x114);
            let mut root = [0; 16];
            for row in 0..4 {
                let values = capture_words::<4>(lines[i + 2 + row], mesh + 0x164 + 16 * row as u32);
                root[4 * row..4 * row + 4].copy_from_slice(&values);
            }
            root_changed |= *first_root.get_or_insert(root) != root;
            pending = Some((sequence, parent_call, line, sphere, root));
        } else if line.starts_with("PHASE_SW_TERRAIN_SPHERE ") {
            let (sequence, parent_call, input, sphere, root) = pending
                .take()
                .expect("sphere output arrived without an input");
            assert_eq!(capture_value(line, "seq").parse::<u32>().unwrap(), sequence);
            assert_eq!(capture_value(line, "kind"), "1");
            assert_eq!(
                capture_hex(line, "parent"),
                capture_hex(parent_call, "receiver")
            );
            assert_eq!(
                capture_hex(line, "child"),
                capture_hex(parent_call, "source")
            );
            let output_address = capture_hex(line, "output");
            assert_eq!(output_address, capture_hex(input, "output"));
            let expected = capture_words::<4>(lines[i + 1], output_address);

            let mut output = [0; 4];
            let mut stack = X87Stack {
                status: capture_hex(input, "sw").try_into().unwrap(),
                tags: capture_hex(input, "tw").try_into().unwrap(),
                ..X87Stack::EMPTY
            };
            let eax = mesh_sphere_14580(&sphere, &root, 2, &mut output, &mut stack);
            assert_eq!(output, expected, "sphere output at seq {sequence}");
            assert_eq!(eax, capture_hex(line, "eax"), "EAX at seq {sequence}");
            assert_eq!(
                u32::from(stack.status),
                capture_hex(line, "sw"),
                "SW at seq {sequence}"
            );
            assert_eq!(
                u32::from(stack.tags),
                capture_hex(line, "tw"),
                "TW at seq {sequence}"
            );
            assert_eq!(capture_hex(input, "cw"), capture_hex(line, "cw"));
            assert_eq!(capture_hex(input, "mxcsr"), capture_hex(line, "mxcsr"));
            last_sequence = Some(sequence);
            completed += 1;
        }
    }
    assert!(pending.is_none(), "missing final sphere output");
    assert!(
        completed >= 2 && root_changed,
        "expected two complete projections with different roots"
    );
}
