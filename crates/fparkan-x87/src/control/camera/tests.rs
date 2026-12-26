use super::camera_matrix_2376e;
use crate::X87Stack;

// Control.dll 0x23788/0x2376e, CW 0x007f, MXCSR 0x1f80.
// The three bases and phase pairs were passed to the original DLL.
const BASES: [[u32; 16]; 3] = [
    [
        0x3f800000, 0x00000000, 0x00000000, 0x41a00000, 0x00000000, 0x3f800000, 0x00000000,
        0x41f00000, 0x00000000, 0x00000000, 0x3f800000, 0x42200000, 0x00000000, 0x00000000,
        0x00000000, 0x3f800000,
    ],
    [
        0x3f19999a, 0x00000000, 0x3f4ccccd, 0xc0e00000, 0x3f23d70a, 0x3f19999a, 0xbef5c28f,
        0x41500000, 0xbef5c28f, 0x3f4ccccd, 0x3eb851ec, 0x40400000, 0x00000000, 0x00000000,
        0x00000000, 0x3f800000,
    ],
    [
        0x3f800000, 0x3e000000, 0xbe800000, 0x42f70000, 0xbec00000, 0x3f600000, 0x3d800000,
        0xc0c80000, 0x3f000000, 0xbe000000, 0x3fa00000, 0x3d000000, 0x00000000, 0x00000000,
        0x00000000, 0x3f800000,
    ],
];

// basis, phase, published matrix, final x87 status, MXCSR
const NATIVE: &[(usize, [u32; 2], [u32; 16], u16, u32)] = &[
    // neutral (basis 0)
    (
        0,
        [0x3f000000, 0x3f000000],
        [
            0x3f800000, 0x00000000, 0x00000000, 0x41a00000, 0x00000000, 0x3f800000, 0x00000000,
            0x41f00000, 0x00000000, 0x00000000, 0x3f800000, 0x42200000, 0x00000000, 0x00000000,
            0x00000000, 0x3f800000,
        ],
        0x0000,
        0x00001f80,
    ),
    // neutral (basis 1)
    (
        1,
        [0x3f000000, 0x3f000000],
        [
            0x3f19999a, 0x00000000, 0x3f4ccccd, 0xc0e00000, 0x3f23d70a, 0x3f19999a, 0xbef5c28f,
            0x41500000, 0xbef5c28f, 0x3f4ccccd, 0x3eb851ec, 0x40400000, 0x00000000, 0x00000000,
            0x00000000, 0x3f800000,
        ],
        0x0000,
        0x00001f80,
    ),
    // neutral (basis 2)
    (
        2,
        [0x3f000000, 0x3f000000],
        [
            0x3f800000, 0x3e000000, 0xbe800000, 0x42f70000, 0xbec00000, 0x3f600000, 0x3d800000,
            0xc0c80000, 0x3f000000, 0xbe000000, 0x3fa00000, 0x3d000000, 0x00000000, 0x00000000,
            0x00000000, 0x3f800000,
        ],
        0x0000,
        0x00001f80,
    ),
    // input_x (basis 0)
    (
        0,
        [0x3f0e978d, 0x3f000000],
        [
            0x3f6fc1bc, 0x3eb37938, 0x00000000, 0x41a00000, 0xbeb37938, 0x3f6fc1bc, 0x00000000,
            0x41f00000, 0x00000000, 0x00000000, 0x3f800000, 0x42200000, 0x00000000, 0x00000000,
            0x00000000, 0x3f800000,
        ],
        0x0020,
        0x00001f80,
    ),
    // input_xy (basis 0)
    (
        0,
        [0x3f0e978d, 0x3f1a43ff],
        [
            0x3f6368d3, 0x3eb37938, 0x3e97e5e0, 0x41a00000, 0xbeaa3b12, 0x3f6fc1bc, 0xbde36934,
            0x41f00000, 0xbea23058, 0x00000000, 0x3f72d0f1, 0x42200000, 0x00000000, 0x00000000,
            0x00000000, 0x3f800000,
        ],
        0x0020,
        0x00001f80,
    ),
    // input_xy (basis 1)
    (
        1,
        [0x3f0e978d, 0x3f1a43ff],
        [
            0x3e8f23eb, 0x3e575e44, 0x3f6fd284, 0xc0e00000, 0x3f0565ed, 0x3f49491c, 0xbeaa0020,
            0x41500000, 0xbf4e715e, 0x3f14bb56, 0x3de1bce0, 0x40400000, 0x00000000, 0x00000000,
            0x00000000, 0x3f800000,
        ],
        0x0020,
        0x00001fa0,
    ),
    // input_xy (basis 2)
    (
        2,
        [0x3f0e978d, 0x3f1a43ff],
        [
            0x3f6d0b2d, 0x3eef69a7, 0x3d3b10ec, 0x42f70000, 0xbf24d2aa, 0x3f3022ca, 0xbe18b633,
            0xc0c80000, 0x3db7cf1c, 0x3d6e6168, 0x3fac8625, 0x3d000000, 0x00000000, 0x00000000,
            0x00000000, 0x3f800000,
        ],
        0x0020,
        0x00001fa0,
    ),
    // up (basis 0)
    (
        0,
        [0x3f000000, 0x3f1a43fe],
        [
            0x3f72d0f2, 0x00000000, 0x3ea23052, 0x41a00000, 0x00000000, 0x3f800000, 0x00000000,
            0x41f00000, 0xbea23052, 0x00000000, 0x3f72d0f2, 0x42200000, 0x00000000, 0x00000000,
            0x00000000, 0x3f800000,
        ],
        0x0020,
        0x00001f80,
    ),
    // lower (basis 0)
    (
        0,
        [0x3f000000, 0x00000000],
        [
            0x33800000, 0x00000000, 0xbf7fffff, 0x41a00000, 0x00000000, 0x3f800000, 0x00000000,
            0x41f00000, 0x3f7fffff, 0x00000000, 0x33800000, 0x42200000, 0x00000000, 0x00000000,
            0x00000000, 0x3f800000,
        ],
        0x0020,
        0x00001f80,
    ),
    // upper (basis 0)
    (
        0,
        [0x3f000000, 0x3f800000],
        [
            0x33800000, 0x00000000, 0x3f7fffff, 0x41a00000, 0x00000000, 0x3f800000, 0x00000000,
            0x41f00000, 0xbf7fffff, 0x00000000, 0x33800000, 0x42200000, 0x00000000, 0x00000000,
            0x00000000, 0x3f800000,
        ],
        0x0020,
        0x00001f80,
    ),
    // mixed (basis 0)
    (
        0,
        [0x3f400000, 0x3f400000],
        [
            0x34000000, 0x3f7ffffe, 0x00000000, 0x41a00000, 0xbf3504f2, 0x34000000, 0xbf3504f3,
            0x41f00000, 0xbf3504f3, 0x00000000, 0x3f3504f4, 0x42200000, 0x00000000, 0x00000000,
            0x00000000, 0x3f800000,
        ],
        0x0020,
        0x00001f80,
    ),
    // mixed (basis 1)
    (
        1,
        [0x3f400000, 0x3f400000],
        [
            0xbf10d0c2, 0x3f199999, 0x3f10d0c3, 0xc0e00000, 0xbdadc744, 0x3f23d70a, 0xbf43803a,
            0x41500000, 0xbf51fb81, 0xbef5c28a, 0xbe9f4c09, 0x40400000, 0x00000000, 0x00000000,
            0x00000000, 0x3f800000,
        ],
        0x0020,
        0x00001fa0,
    ),
    // mixed (basis 2)
    (
        2,
        [0x3f400000, 0x3f400000],
        [
            0x3db50504, 0x3f7ffffe, 0xbe87c3b7, 0x42f70000, 0xbf29b4a4, 0xbebffffa, 0xbf131406,
            0xc0c80000, 0xbf4ba591, 0x3efffffe, 0x3f78e6cf, 0x3d000000, 0x00000000, 0x00000000,
            0x00000000, 0x3f800000,
        ],
        0x0020,
        0x00001fa0,
    ),
    // x_zero (basis 0)
    (
        0,
        [0x00000000, 0x3f000000],
        [
            0xbf800000, 0x33bbbd2e, 0x00000000, 0x41a00000, 0xb3bbbd2e, 0xbf800000, 0x00000000,
            0x41f00000, 0x80000000, 0x00000000, 0x3f800000, 0x42200000, 0x00000000, 0x00000000,
            0x00000000, 0x3f800000,
        ],
        0x0020,
        0x00001f80,
    ),
    // x_one (basis 0)
    (
        0,
        [0x3f800000, 0x3f000000],
        [
            0xbf800000, 0xb3bbbd2e, 0x00000000, 0x41a00000, 0x33bbbd2e, 0xbf800000, 0x00000000,
            0x41f00000, 0x00000000, 0x00000000, 0x3f800000, 0x42200000, 0x00000000, 0x00000000,
            0x00000000, 0x3f800000,
        ],
        0x0020,
        0x00001f80,
    ),
    // below_half (basis 0)
    (
        0,
        [0x3effffff, 0x3effffff],
        [
            0x3f800000, 0xb4490fdb, 0xb3c90fdb, 0x41a00000, 0x34490fdb, 0x3f800000, 0xa89de9e7,
            0x41f00000, 0x33c90fdb, 0x00000000, 0x3f800000, 0x42200000, 0x00000000, 0x00000000,
            0x00000000, 0x3f800000,
        ],
        0x0020,
        0x00001f80,
    ),
    // above_half (basis 0)
    (
        0,
        [0x3f000001, 0x3f000001],
        [
            0x3f800000, 0x34c90fdb, 0x34490fdb, 0x41a00000, 0xb4c90fdb, 0x3f800000, 0xa99de9e7,
            0x41f00000, 0xb4490fdb, 0x00000000, 0x3f800000, 0x42200000, 0x00000000, 0x00000000,
            0x00000000, 0x3f800000,
        ],
        0x0020,
        0x00001f80,
    ),
    // near_zero (basis 0)
    (
        0,
        [0x00000001, 0x80000001],
        [
            0x33800000, 0x33bbbd2e, 0x3f7fffff, 0x41a00000, 0x00000000, 0xbf7ffffe, 0x33bbbd2e,
            0x41f00000, 0x3f7fffff, 0x00000000, 0x337fffff, 0x42200000, 0x00000000, 0x00000000,
            0x00000000, 0x3f800000,
        ],
        0x0022,
        0x00001f80,
    ),
    // near_one (basis 0)
    (
        0,
        [0x3f7fffff, 0x3f800001],
        [
            0x34c00000, 0x34d110b4, 0xbf800000, 0x41a00000, 0x2a400000, 0xbf800001, 0xb4d110b4,
            0x41f00000, 0xbf800000, 0x00000000, 0xb5000001, 0x42200000, 0x00000000, 0x00000000,
            0x00000000, 0x3f800000,
        ],
        0x0020,
        0x00001f80,
    ),
    // signed_zero (basis 0)
    (
        0,
        [0x80000000, 0x00000000],
        [
            0x33800000, 0x33bbbd2e, 0x3f7fffff, 0x41a00000, 0x00000000, 0xbf7ffffe, 0x33bbbd2e,
            0x41f00000, 0x3f7fffff, 0x00000000, 0x337fffff, 0x42200000, 0x00000000, 0x00000000,
            0x00000000, 0x3f800000,
        ],
        0x0020,
        0x00001f80,
    ),
    // small (basis 0)
    (
        0,
        [0x007fffff, 0x807fffff],
        [
            0x33800000, 0x33bbbd2e, 0x3f7fffff, 0x41a00000, 0x00000000, 0xbf7ffffe, 0x33bbbd2e,
            0x41f00000, 0x3f7fffff, 0x00000000, 0x337fffff, 0x42200000, 0x00000000, 0x00000000,
            0x00000000, 0x3f800000,
        ],
        0x0022,
        0x00001f80,
    ),
    // qnan (basis 0)
    (
        0,
        [0x7fc12345, 0xffc54321],
        [
            0xffc54321, 0x7fc54321, 0xffc54321, 0x41a00000, 0xffc54321, 0x7fc54321, 0xffc54321,
            0x41f00000, 0xffc54321, 0xffc54321, 0x7fc54321, 0x42200000, 0x00000000, 0x00000000,
            0x00000000, 0x3f800000,
        ],
        0x0000,
        0x00001f80,
    ),
    // qnan (basis 1)
    (
        1,
        [0x7fc12345, 0xffc54321],
        [
            0xffc54321, 0x7fc54321, 0xffc54321, 0xc0e00000, 0xffc54321, 0x7fc54321, 0xffc54321,
            0x41500000, 0xffc54321, 0xffc54321, 0x7fc54321, 0x40400000, 0x00000000, 0x00000000,
            0x00000000, 0x3f800000,
        ],
        0x0000,
        0x00001f80,
    ),
    // qnan (basis 2)
    (
        2,
        [0x7fc12345, 0xffc54321],
        [
            0xffc54321, 0x7fc54321, 0xffc54321, 0x42f70000, 0xffc54321, 0x7fc54321, 0xffc54321,
            0xc0c80000, 0xffc54321, 0xffc54321, 0x7fc54321, 0x3d000000, 0x00000000, 0x00000000,
            0x00000000, 0x3f800000,
        ],
        0x0000,
        0x00001f80,
    ),
    // snan (basis 0)
    (
        0,
        [0x7fa12345, 0xffa54321],
        [
            0xffe54321, 0x7fe54321, 0xffe54321, 0x41a00000, 0xffe54321, 0x7fe54321, 0xffe54321,
            0x41f00000, 0xffe54321, 0xffe54321, 0x7fe54321, 0x42200000, 0x00000000, 0x00000000,
            0x00000000, 0x3f800000,
        ],
        0x0001,
        0x00001f80,
    ),
    // snan (basis 1)
    (
        1,
        [0x7fa12345, 0xffa54321],
        [
            0xffe54321, 0x7fe54321, 0xffe54321, 0xc0e00000, 0xffe54321, 0x7fe54321, 0xffe54321,
            0x41500000, 0xffe54321, 0xffe54321, 0x7fe54321, 0x40400000, 0x00000000, 0x00000000,
            0x00000000, 0x3f800000,
        ],
        0x0001,
        0x00001f80,
    ),
    // snan (basis 2)
    (
        2,
        [0x7fa12345, 0xffa54321],
        [
            0xffe54321, 0x7fe54321, 0xffe54321, 0x42f70000, 0xffe54321, 0x7fe54321, 0xffe54321,
            0xc0c80000, 0xffe54321, 0xffe54321, 0x7fe54321, 0x3d000000, 0x00000000, 0x00000000,
            0x00000000, 0x3f800000,
        ],
        0x0001,
        0x00001f80,
    ),
];

#[test]
fn native_matrices_and_floating_state() {
    for &(basis, phase, expected, status, expected_mxcsr) in NATIVE {
        let mut stack = X87Stack::EMPTY;
        let mut mxcsr = 0x1f80;
        let actual = camera_matrix_2376e(0x200, BASES[basis], phase, &mut stack, &mut mxcsr);
        assert_eq!(actual, Some(expected), "basis={basis} phase={phase:08x?}");
        assert_eq!(stack.status, status, "basis={basis} phase={phase:08x?}");
        assert_eq!(stack.tags, X87Stack::EMPTY.tags);
        assert_eq!(mxcsr, expected_mxcsr, "basis={basis} phase={phase:08x?}");
    }
}

#[test]
fn selector_preserves_floating_state_when_rotation_is_skipped() {
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(0x3fc0_0000);
    stack.status |= 0x0020;
    let initial = stack;
    let mut mxcsr = 0x9fa0;
    let phase = [0x7fa1_2345, 0xff80_0000];
    assert_eq!(
        camera_matrix_2376e(0x100, BASES[1], phase, &mut stack, &mut mxcsr),
        Some(BASES[1])
    );
    for mode in [0, 1, 0xff, 0x101, 0x201, u32::MAX] {
        assert_eq!(
            camera_matrix_2376e(mode, BASES[1], phase, &mut stack, &mut mxcsr),
            None
        );
    }
    assert_eq!(stack, initial);
    assert_eq!(mxcsr, 0x9fa0);
}

const PACKET_WORDS: usize = 43;
const PACKET_BYTES: usize = PACKET_WORDS * 4;

fn read_word(packet: &[u8], index: usize) -> u32 {
    u32::from_le_bytes(packet[index * 4..index * 4 + 4].try_into().unwrap())
}

fn write_word(packet: &mut [u8], index: usize, value: u32) {
    packet[index * 4..index * 4 + 4].copy_from_slice(&value.to_le_bytes());
}

fn abridged_tags(tags: u16) -> u32 {
    (0..8).fold(0, |bits, i| {
        bits | (u32::from((tags >> (i * 2)) & 3 != 3) << i)
    })
}

fn run_packet(packet: &mut [u8]) -> u32 {
    assert_eq!(packet.len(), PACKET_BYTES);
    let mode = read_word(packet, 0);
    let basis = std::array::from_fn(|i| read_word(packet, i + 1));
    let phase = [read_word(packet, 17), read_word(packet, 18)];
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let matrix = camera_matrix_2376e(mode, basis, phase, &mut stack, &mut mxcsr);
    write_word(packet, 19, u32::from(matrix.is_some()));
    write_word(packet, 20, if matrix.is_some() { 0 } else { u32::MAX });
    for (i, word) in matrix.unwrap_or([0; 16]).into_iter().enumerate() {
        write_word(packet, 21 + i, word);
    }
    write_word(packet, 37, 0);
    write_word(packet, 38, 0);
    write_word(packet, 39, 0x1f80);
    write_word(packet, 40, u32::from(stack.status));
    write_word(packet, 41, abridged_tags(stack.tags));
    write_word(packet, 42, mxcsr);
    0
}

fn original_packets(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    use std::io::Write;
    use std::path::Path;
    use std::process::{Command, Stdio};

    let exe = std::env::var_os("FPARKAN_CONTROL_CAMERA_ORACLE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/oracle/control-camera.exe")
        });
    let gog = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut child = Command::new(&exe)
        .arg(gog.join("Control.dll"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|error| panic!("could not start {}: {error}", exe.display()));
    let mut stdin = child.stdin.take().expect("piped oracle stdin");
    let request: Vec<u8> = inputs.iter().flatten().copied().collect();
    // Drain stdout concurrently with writing a batch larger than the pipe.
    let writer = std::thread::spawn(move || stdin.write_all(&request));
    let output = child.wait_with_output().expect("wait for camera oracle");
    let written = writer.join().expect("camera oracle writer");
    assert!(
        output.status.success(),
        "camera oracle exited {} after {} bytes: {}",
        output.status,
        output.stdout.len(),
        String::from_utf8_lossy(&output.stderr)
    );
    written.expect("write camera oracle inputs");
    assert_eq!(output.stdout.len(), inputs.len() * PACKET_BYTES);
    output
        .stdout
        .chunks_exact(PACKET_BYTES)
        .map(|packet| (0, packet.to_vec()))
        .collect()
}

#[test]
#[ignore = "requires target/oracle/control-camera.exe and the original 32-bit GOG Control.dll"]
fn camera_matrix_matches_original() {
    use crate::property;
    use proptest::prelude::*;

    const SPECIAL: [u32; 19] = [
        0,
        0x8000_0000,
        1,
        0x8000_0001,
        0x007f_ffff,
        0x0080_0000,
        0x3eff_ffff,
        0x3f00_0000,
        0x3f00_0001,
        0x3f80_0000,
        0xbf80_0000,
        0x5f00_0000,
        0xdf00_0000,
        0x7f7f_ffff,
        0x7f80_0000,
        0xff80_0000,
        0x7fc1_2345,
        0xffc5_4321,
        0x7fa1_2345,
    ];
    let normal = || {
        (any::<u32>(), 0x7d_u32..=0x81)
            .prop_map(|(bits, exponent)| (bits & 0x807f_ffff) | (exponent << 23))
    };
    let phase = || {
        prop_oneof![
            3 => normal(),
            2 => (proptest::sample::select(SPECIAL.to_vec()), -4_i32..=4)
                .prop_map(|(base, delta)| base.wrapping_add(delta as u32)),
            2 => proptest::sample::select(SPECIAL.to_vec()),
            1 => any::<u32>(),
        ]
    };
    let bases = prop_oneof![
        3 => proptest::sample::select(BASES.to_vec()),
        4 => proptest::array::uniform16(normal()),
        2 => proptest::array::uniform16(proptest::sample::select(SPECIAL.to_vec())),
        1 => proptest::array::uniform16(any::<u32>()),
    ];
    let modes = prop_oneof![
        6 => Just(0x200_u32),
        2 => Just(0x100_u32),
        1 => proptest::sample::select(vec![0_u32, 1, 0xff, 0x101, 0x201, u32::MAX]),
        1 => any::<u32>(),
    ];
    property::compare(
        "Control.dll RVA 0x2376e",
        property::seed(0x2376e),
        1024,
        (modes, bases, proptest::array::uniform2(phase())),
        |(mode, basis, phase)| {
            let mut packet = vec![0; PACKET_BYTES];
            write_word(&mut packet, 0, mode);
            for (i, word) in basis.into_iter().enumerate() {
                write_word(&mut packet, i + 1, word);
            }
            write_word(&mut packet, 17, phase[0]);
            write_word(&mut packet, 18, phase[1]);
            packet
        },
        original_packets,
        run_packet,
    );
}
