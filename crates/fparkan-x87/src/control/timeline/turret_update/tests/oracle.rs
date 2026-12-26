use super::*;
use crate::{
    control::{
        camera::points::{evaluate_point_1b4f0, CameraPoint, PointArithmetic, PointOutputs},
        timeline::turret_geometry::{point_in_pose_space, pose_matrix_15f20, TimelinePoseGeometry},
    },
    property,
};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const REQUEST: usize = 44 * 4;
const RESPONSE: usize = 50 * 4;
const ERRNO: u32 = 0x1234_5678;
const IDENTITY: [u32; 16] = [ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE];

fn packet(words: [u32; 44]) -> Vec<u8> {
    let mut bytes: Vec<_> = words.into_iter().flat_map(u32::to_le_bytes).collect();
    bytes.resize(REQUEST + RESPONSE, 0);
    bytes
}

fn fixture_cpt(
    point: CameraPoint,
    direction: bool,
    stack: &mut X87Stack,
    mxcsr: &mut u32,
) -> [[u32; 3]; 2] {
    let node = point.node;
    let mut memory = [0u8; 88];
    for (dst, word) in memory[..64].chunks_exact_mut(4).zip(IDENTITY) {
        dst.copy_from_slice(&word.to_le_bytes());
    }
    evaluate_point_1b4f0(
        point,
        [ONE; 3],
        0,
        PointOutputs {
            position: Some(64),
            direction: direction.then_some(76),
        },
        &mut memory,
        PointArithmetic { stack, mxcsr },
        |actual_node, mode, _, _, _| {
            assert_eq!((actual_node, mode), (node, 0));
            Some(0)
        },
    )
    .unwrap();
    [64, 76].map(|offset| {
        std::array::from_fn(|i| {
            let at = offset + i * 4;
            u32::from_le_bytes(memory[at..at + 4].try_into().unwrap())
        })
    })
}

fn fixture_geometry(
    mut point: [u32; 3],
    stack: &mut X87Stack,
    mxcsr: &mut u32,
) -> TimelinePoseGeometry {
    let [origin, normal] = fixture_cpt(
        CameraPoint {
            node: 0,
            position: [0x3e80_0000, 0xbe00_0000, ONE],
            direction: [0, 0x3e80_0000, ONE],
        },
        true,
        stack,
        mxcsr,
    );
    let [reference, _] = fixture_cpt(
        CameraPoint {
            node: 1,
            position: [0x3e80_0000, 0x3f00_0000, ONE],
            direction: [ONE, 0, 0],
        },
        false,
        stack,
        mxcsr,
    );
    let matrix = pose_matrix_15f20([ONE, 0, 0, 0], &IDENTITY, mxcsr, stack);
    point_in_pose_space(&matrix, &mut point, mxcsr);
    TimelinePoseGeometry {
        normal,
        origin,
        reference,
        point,
    }
}

fn run(bytes: &mut [u8]) -> u32 {
    let p: [u32; 44] =
        std::array::from_fn(|i| u32::from_le_bytes(bytes[4 * i..4 * i + 4].try_into().unwrap()));
    let bindings: [TimelineBinding; 2] = std::array::from_fn(|i| {
        let at = 28 + 5 * i;
        TimelineBinding {
            node: i as u32,
            initial: p[at],
            rate: p[at + 1],
            binding_flags: p[at + 3],
            authored_flags: p[at + 4],
        }
    });
    let mut rows: [TimelineTrack; 2] = std::array::from_fn(|i| {
        let at = 20 + 4 * i;
        TimelineTrack {
            binding: i as u32,
            current: p[at],
            previous: p[at + 1],
            target: p[at + 2],
            wrap: p[at + 3] as u8,
        }
    });
    let mut state = TimelinePoseState {
        clock: TimelineClock {
            start_ms: p[6],
            end_ms: p[7],
            inverse_ms: p[8],
        },
        flags: p[1],
        mode: p[0],
        raw: p[11..14].try_into().unwrap(),
        cache: p[14..17].try_into().unwrap(),
        cache_elapsed_ms: p[17],
        // On a zero ID, 28640 sets +ec=2 and returns before any x87 instruction.
        validity: if p[0] == 0x400 { 2 } else { p[18] },
        readiness: p[19],
    };
    let accepted = p[4] != 0;
    let input = TimelinePoseInput {
        owner_start_ms: p[9],
        owner_end_ms: p[10],
        hold_end: p[3] != 0,
        complement: p[2] != 0,
        mode_400_accepted: accepted,
        spans: [p[30], p[35]],
        delta_ms: p[5],
    };
    let mut stack = X87Stack::EMPTY;
    if p[38] != 0 {
        stack.fld_m32(p[39]);
    }
    if accepted {
        // This fixture returns raw position words and zero speed. The separate
        // 28640 oracle compares the provider path and its entire stack image.
        stack.fld_m32(ZERO);
        stack.fcomp_m32(ZERO);
        state.validity = 1;
        state.raw = p[41..44].try_into().unwrap();
    }
    let point = state.raw;
    let mut geometry = None;
    let (mut mxcsr, mut errno) = (p[40], ERRNO);
    update_phases_27470(
        &mut state,
        input,
        &bindings,
        &mut rows,
        &mut stack,
        &mut mxcsr,
        &mut errno,
        |axis, stack, mxcsr, errno| {
            assert!(accepted);
            let geometry = geometry.get_or_insert_with(|| fixture_geometry(point, stack, mxcsr));
            if axis == 0 {
                geometry.yaw(stack, mxcsr, errno);
            } else {
                geometry.pitch(stack, mxcsr, errno);
            }
            Ok::<_, ()>(())
        },
    )
    .unwrap();

    let result = &mut bytes[REQUEST..];
    let words = [state.flags, state.mode]
        .into_iter()
        .chain(state.raw)
        .chain(state.cache)
        .chain([
            state.cache_elapsed_ms,
            state.validity,
            state.readiness,
            state.clock.start_ms,
            state.clock.end_ms,
            state.clock.inverse_ms,
        ])
        .chain(rows.into_iter().enumerate().flat_map(|(i, row)| {
            [
                row.current,
                row.previous,
                row.target,
                (p[23 + 4 * i] & !0xff) | u32::from(row.wrap),
            ]
        }))
        .chain([0x007f_0000 | u32::from(stack.status), u32::from(stack.tags)]);
    for (dst, word) in result[..96].chunks_exact_mut(4).zip(words) {
        dst.copy_from_slice(&word.to_le_bytes());
    }
    for (dst, register) in result[96..176].chunks_exact_mut(10).zip(stack.st) {
        dst.copy_from_slice(&register);
    }
    let (id, part) = if accepted {
        (0x1300_0000_u32, 7_u32)
    } else {
        (0, 0xffff_fffe)
    };
    let tail = [mxcsr, errno, id, part, id, part];
    for (dst, word) in result[176..].chunks_exact_mut(4).zip(tail) {
        dst.copy_from_slice(&word.to_le_bytes());
    }
    0
}

fn native(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_TIMELINE_PHASE_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control_timeline_phase.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Control.dll"));
    crate::oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

fn baseline() -> [u32; 44] {
    let mut p = [0; 44];
    p[0] = 0x200;
    p[1] = 0x0102_0305;
    p[2] = 1;
    p[3] = 1;
    p[5] = 0x3fc0_0000;
    p[6..11].copy_from_slice(&[0x447a_0000, 0x448c_a000, ONE, 0x4496_0000, 0x4498_8000]);
    p[11..17].copy_from_slice(&[
        0x3e80_0000,
        0x3e00_0000,
        0x3e80_0000,
        0x3f00_0000,
        0x3de3_8e39,
        0,
    ]);
    p[17] = 0x4379_0000;
    p[18] = 0x4321;
    p[19] = 0x42ab_cdef;
    p[20..28].copy_from_slice(&[
        0x3f30_0000,
        0x3f20_0000,
        0x3f10_0000,
        0xabc0_1201,
        0x3e90_0000,
        0x3e80_0000,
        0x3e70_0000,
        0xdefa_bc00,
    ]);
    p[28..38].copy_from_slice(&[
        0x3f00_0000,
        0x3f26_6666,
        0x40c8_f5c3,
        3,
        3,
        0x3de3_8e39,
        0x3f19_999a,
        0x3fc9_0f4f,
        0,
        0,
    ]);
    p[38] = 1;
    p[39] = 0x3f40_0000;
    p[40] = 0x1f80;
    p[41..44].copy_from_slice(&[0x4000_0000, 0xbf80_0000, 0x3f40_0000]);
    p
}

#[test]
#[ignore = "requires the GOG Control.dll and x86 control_timeline_phase oracle"]
fn fixed_phase_packets_match_original() {
    let cases: &[&[(usize, u32)]] = &[
        &[],
        &[(5, ONE)],
        &[(5, 0x3f00_0000)],
        &[(5, 0xbf80_0000)],
        &[(5, 0x7fc0_1234)],
        &[(11, 0x7f80_1234)],
        &[(2, 0), (12, 0x8000_0000)],
        &[(0, 0x100)],
        &[(0, 0x100), (7, 0x447a_0000)],
        &[(0, 0x100), (7, 0x7fc0_1234)],
        &[(0, 0x100), (9, 0x44b0_0000)],
        &[(0, 0x400)],
        &[(0, 0x400), (2, 0), (7, 0x447a_0000)],
        &[(0, 0x400), (28, 0x8000_0000), (33, 0x7f80_1234)],
        &[(0, 0x400), (4, 1)],
        &[(0, 0x400), (3, 0), (4, 1)],
        &[(0, 0x400), (4, 1), (7, 0x447a_0000)],
        &[(0, 0x400), (4, 1), (7, 0x7fc0_1234)],
        &[(0, 0x400), (4, 1), (31, 0), (41, 0x8000_0000)],
        &[(0, 0x400), (4, 1), (41, 0x7f80_1234)],
        &[(0, 0)],
    ];
    let inputs: Vec<_> = cases
        .iter()
        .map(|changes| {
            let mut p = baseline();
            for &(i, value) in *changes {
                p[i] = value;
            }
            packet(p)
        })
        .collect();
    for (i, (input, (code, expected))) in inputs.iter().zip(native(&inputs)).enumerate() {
        let mut actual = input.clone();
        assert_eq!(run(&mut actual), code);
        for (j, (actual, expected)) in actual[REQUEST..]
            .chunks_exact(4)
            .zip(expected[REQUEST..].chunks_exact(4))
            .enumerate()
        {
            assert_eq!(actual, expected, "phase case {}, result word {j}", i + 1);
        }
    }
}

#[test]
#[ignore = "requires the GOG Control.dll and x86 control_timeline_phase oracle"]
fn generated_phase_packets_match_original() {
    let scalar = prop_oneof![
        2 => any::<u32>(),
        4 => (-8.0_f32..8.0).prop_map(f32::to_bits),
        3 => proptest::sample::select(vec![
            0, 0x8000_0000, 1, 0x807f_ffff, ONE, 0xbf80_0000, 0x3f00_0000, 0x437a_0000,
            0x7f80_0000, 0xff80_0000, 0x7fc0_1234, 0x7f80_5678, 0x7f7f_ffff,
        ]),
    ];
    let strategy =
        (any::<u32>(), proptest::collection::vec(scalar, 44)).prop_map(|(flags, bits)| {
            let mut p: [u32; 44] = bits.try_into().unwrap();
            p[0] = [0x100, 0x200, 0x400, 0][(flags & 3) as usize];
            p[2] = (flags >> 2) & 1;
            p[3] = (flags >> 3) & 1;
            p[4] = u32::from(p[0] == 0x400 && flags & (1 << 9) != 0);
            p[23] = (p[23] & !0xff) | ((flags >> 4) & 1);
            p[27] = (p[27] & !0xff) | ((flags >> 5) & 1);
            if flags & (1 << 6) != 0 {
                p[7] = p[6];
            }
            if flags & (1 << 7) != 0 {
                p.copy_within(11..14, 14);
            }
            p[38] = (flags >> 8) & 1;
            // The pose normalizer's game entry uses round to nearest, with
            // either FTZ setting. Paths without SSE accept any rounding mode.
            let mxcsr_bits = if p[4] != 0 { 0x803f } else { 0xe03f };
            p[40] = 0x1f80 | (flags & mxcsr_bits);
            p
        });
    for seed in [property::seed(0x27470), 0, u64::MAX] {
        property::compare(
            "Control.dll RVA 0x27470 phase paths",
            seed,
            1024,
            strategy.clone(),
            packet,
            native,
            run,
        );
    }
}
