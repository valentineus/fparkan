use super::{transform_array_1d280, transform_points_1d280};
use crate::X87Stack;

const INPUT: usize = 376;
const OUTPUT: usize = 356;
const SPECIAL: [u32; 20] = [
    0,
    0x8000_0000,
    1,
    0x8000_0001,
    0x007f_ffff,
    0x807f_ffff,
    0x0080_0000,
    0x3f80_0000,
    0xbf80_0000,
    0x4000_0000,
    0x7f7f_ffff,
    0xff7f_ffff,
    0x7f80_0000,
    0xff80_0000,
    0x7fc1_2345,
    0xffc5_6789,
    0x7f80_1234,
    0xff80_5678,
    0x3380_0000,
    0x4b00_0000,
];

fn word(packet: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(packet[offset..offset + 4].try_into().unwrap())
}

fn input(scenario: u32) -> Vec<u8> {
    let matrix = [0, 16, 64, 128][(scenario & 3) as usize];
    let (dst, src, stride, count) = match (scenario >> 2) & 15 {
        0 => (160, 192, 12, 3),
        1 => (160, 160, 12, 3),
        2 => (164, 160, 12, 3),
        3 => (160, 164, 12, 3),
        4 => (matrix, 192, 12, 3),
        5 => (192, matrix, 12, 3),
        6 => (matrix + 4, matrix, 12, 3),
        7 => (matrix, matrix + 4, 12, 3),
        8 => (220, 208, 0xffff_fff4, 3),
        9 => (160, 160, 0, 3),
        10 => (160, 164, 1, 4),
        11 => (160, 192, 4, 4),
        12 => (160, 192, 16, 3),
        13 => (224, 208, 0, 1),
        14 => (u32::MAX, u32::MAX, u32::MAX, 0),
        _ => (128, 128, 16, 4),
    };
    let mut stack = X87Stack::EMPTY;
    for i in 0..((scenario >> 8) & 3) {
        stack.fld_m32(SPECIAL[7 + i as usize]);
    }
    if scenario & 0x400 != 0 {
        stack.fld_m32(0x3f00_0000);
        stack.fstp_st0();
    }
    let mxcsr = 0x1f80
        | ((scenario >> 11) & 3) << 13
        | if scenario & 0x2000 != 0 { 0x8040 } else { 0 }
        | ((scenario >> 7) & 0x3f);
    let mut packet = Vec::with_capacity(INPUT + OUTPUT);
    for value in [
        dst,
        if count == 0 { u32::MAX } else { matrix },
        src,
        stride,
        count,
        1 + ((scenario >> 10) % 3),
        mxcsr,
        0x007f,
        u32::from(stack.status),
        u32::from(stack.tags),
    ] {
        packet.extend(value.to_le_bytes());
    }
    packet.extend_from_slice(stack.st.as_flattened());
    let mut seed = scenario ^ 0x9e37_79b9;
    for _ in 0..64 {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let value = if scenario & 0x40 != 0 {
            SPECIAL[(seed as usize) % SPECIAL.len()]
        } else {
            (seed & 0x807f_ffff) | ((120 + ((seed >> 24) % 16)) << 23)
        };
        packet.extend(value.to_le_bytes());
    }
    assert_eq!(packet.len(), INPUT);
    packet.resize(INPUT + OUTPUT, 0);
    packet
}

fn run(packet: &[u8]) -> Vec<u8> {
    let [dst, matrix, src, stride, count, passes] = std::array::from_fn(|i| word(packet, i * 4));
    let mut mxcsr = word(packet, 24);
    let status = word(packet, 32) as u16;
    let tags = word(packet, 36) as u16;
    let mut memory = packet[120..INPUT].to_vec();
    for _ in 0..passes {
        assert_eq!(
            transform_array_1d280(&mut memory, dst, matrix, src, stride, count, &mut mxcsr),
            0
        );
    }
    let mut out = Vec::with_capacity(OUTPUT);
    for value in [0, mxcsr, 0x007f, u32::from(status), u32::from(tags)] {
        out.extend(value.to_le_bytes());
    }
    out.extend_from_slice(&packet[40..120]);
    out.extend(memory);
    out
}

#[test]
fn typed_points_match_byte_entry() {
    for scenario in 0..4096 {
        let packet = input(scenario);
        let matrix: [u32; 12] = std::array::from_fn(|i| word(&packet, 120 + 4 * i));
        let mut points: [[u32; 3]; 3] = std::array::from_fn(|i| {
            std::array::from_fn(|j| word(&packet, 120 + 48 + 12 * i + 4 * j))
        });
        let mut memory = packet[120..INPUT].to_vec();
        let mut a = word(&packet, 24);
        let mut b = a;
        transform_points_1d280(&matrix, &mut points, &mut a);
        transform_array_1d280(&mut memory, 48, 0, 48, 12, 3, &mut b);
        assert_eq!(a, b);
        for (i, point) in points.iter().enumerate() {
            for (j, &value) in point.iter().enumerate() {
                assert_eq!(value, word(&memory, 48 + 12 * i + 4 * j));
            }
        }
    }
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    use crate::oracle;
    use std::{path::PathBuf, process::Command};
    let exe = std::env::var_os("FPARKAN_NGI_TRANSFORM_POINTS_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/ngi_transform_points.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("AniMesh.dll"));
    oracle::standalone_results(command, INPUT, OUTPUT, inputs)
}

// Ngi32.dll bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
#[test]
#[ignore = "requires the x86 Ngi32 FastProc fixture and GOG installation"]
fn native_transform_points() {
    let inputs: Vec<_> = (0..1u32 << 14).map(input).collect();
    let results = original(&inputs);
    for (scenario, (packet, (_, original))) in inputs.iter().zip(results).enumerate() {
        let actual = run(packet);
        let expected = &original[INPUT..];
        if let Some(i) = actual.iter().zip(expected).position(|(a, b)| a != b) {
            panic!(
                "Ngi32 1d280 scenario {scenario:#x}, byte {i}: Rust {:02x}, native {:02x}",
                actual[i], expected[i]
            );
        }
    }
}

#[test]
#[ignore = "requires the x86 Ngi32 FastProc fixture and GOG installation"]
fn overlapping_arrays_match_original() {
    use crate::property;
    use proptest::prelude::*;

    let layout = (
        0u32..=8,
        0u32..=13,
        prop_oneof![
            3 => proptest::sample::select(vec![-16i32, -12, -1, 0, 1, 4, 12, 16]),
            1 => -244i32..=244,
        ],
    )
        .prop_flat_map(|(count, row, stride)| {
            let matrix = row * 16;
            let limit = 244 / count.saturating_sub(1).max(1) as i32;
            let stride = stride.clamp(-limit, limit);
            let end = stride * count.saturating_sub(1) as i32;
            let low = (-end).max(0) as u32;
            let high = 244 - end.max(0) as u32;
            let base = matrix.clamp(low, high);
            // Keep the complete first and last vectors inside the same 256 bytes
            // through every shrink, including backwards and unaligned walks.
            let address = prop_oneof![
                3 => low..=high, 1 => Just(low), 1 => Just(high), 2 => Just(base),
            ];
            (
                Just((count, matrix, stride as u32)),
                address.clone(),
                address,
                prop::option::weighted(0.5, -11i32..=11),
            )
        });
    property::compare(
        "Ngi32.dll RVA 0x1d280",
        property::seed(0x1d280),
        1024,
        (layout, 1u32..=3, any::<u16>(), any::<bool>()),
        |(((count, matrix, stride), src, dst, alias), passes, seed, special)| {
            let mut packet = input((u32::from(seed) & !0x40) | (u32::from(special) << 6));
            let end = (stride as i32) * count.saturating_sub(1) as i32;
            let dst = alias.map_or(dst, |delta| {
                (src as i32 + delta).clamp((-end).max(0), 244 - end.max(0)) as u32
            });
            for (bytes, value) in packet
                .chunks_exact_mut(4)
                .zip([dst, matrix, src, stride, count, passes])
            {
                bytes.copy_from_slice(&value.to_le_bytes());
            }
            packet
        },
        original,
        |packet| {
            let output = run(packet);
            packet[INPUT..].copy_from_slice(&output);
            0
        },
    );
}
