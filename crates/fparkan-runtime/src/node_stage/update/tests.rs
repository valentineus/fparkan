use super::*;
use proptest::prelude::*;
use std::path::Path;
use std::process::Command;

const REQUEST: usize = 104;
const RESPONSE: usize = 100;
const UNCHANGED: u32 = 0x3333_3333;

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn stack(mode: usize, seed: Option<u64>) -> X87Stack {
    X87Stack {
        status: [0, 0x120, 0x4020, 0x3022, 0x3800, 0x4501][mode],
        tags: [0xffff, 0xffff, 0xffff, 0x0fff, 0x3fff, 0xffff][mode],
        st: std::array::from_fn(|i| {
            let mut value = [0, 0, 0, 0, 0, 0, 0, 0x80 + i as u8, 0xff, 0x3f];
            if let Some(seed) = seed {
                let significand = seed.rotate_left((i * 7) as u32) | (1 << 63);
                value[..8].copy_from_slice(&significand.to_le_bytes());
                value[8..].copy_from_slice(&0x3fff_u16.to_le_bytes());
            }
            value
        }),
    }
}

fn packet(count: u32, ratio: u32, prior: u32, errno: u32, stack: X87Stack) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    for (i, value) in [
        count,
        ratio,
        prior,
        errno,
        u32::from(stack.status),
        u32::from(stack.tags),
    ]
    .into_iter()
    .enumerate()
    {
        put(&mut bytes, 4 * i, value);
    }
    for (destination, register) in bytes[24..REQUEST].chunks_exact_mut(10).zip(stack.st) {
        destination.copy_from_slice(&register);
    }
    bytes
}

fn run(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESPONSE);
    let [count, ratio, prior, mut errno, sw, tw] = std::array::from_fn(|i| word(bytes, i * 4));
    let mut stack = X87Stack {
        status: sw as u16,
        tags: tw as u16,
        st: std::array::from_fn(|i| bytes[24 + 10 * i..34 + 10 * i].try_into().unwrap()),
    };
    let stage = stage_from_ratio(count, ratio, &mut stack, &mut errno);
    let visible = if stage == prior {
        UNCHANGED
    } else if stage < count {
        stage
    } else {
        count.wrapping_sub(1)
    };
    let reply = &mut bytes[REQUEST..];
    for (i, value) in [
        stage,
        visible,
        errno,
        u32::from(stack.status),
        u32::from(stack.tags),
    ]
    .into_iter()
    .enumerate()
    {
        put(reply, 4 * i, value);
    }
    for (destination, register) in reply[20..].chunks_exact_mut(10).zip(stack.st) {
        destination.copy_from_slice(&register);
    }
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_NODE_UPDATE_ORACLE")
        .expect("set FPARKAN_CONTROL_NODE_UPDATE_ORACLE");
    let dll = std::env::var_os("FPARKAN_ANIMESH_DLL").expect("set FPARKAN_ANIMESH_DLL");
    let mut command = Command::new(exe);
    command.arg(Path::new(&dll)).arg("--stage-vectors");
    crate::oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

fn register(hex: &str) -> [u8; 10] {
    assert_eq!(hex.len(), 20);
    std::array::from_fn(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap())
}

#[test]
fn fixed_native_stage_and_x87_snapshots() {
    // Count, ratio, previous, initial stack mode, stage, visible stage,
    // status, tags, and the final contents of logical ST(7).
    let vectors = [
        (
            0,
            0,
            1,
            0,
            0,
            0xffff_ffff,
            0x4000,
            0xffff,
            "00000000000000000000",
        ),
        (
            1,
            0x3f80_0000,
            0,
            0,
            0,
            UNCHANGED,
            0x4000,
            0xffff,
            "0000000000000080ff3f",
        ),
        (
            8,
            0x3e80_0000,
            2,
            0,
            6,
            6,
            0x4000,
            0xffff,
            "00000000000000800040",
        ),
        (
            8,
            0x3e99_999a,
            5,
            1,
            5,
            UNCHANGED,
            0x0020,
            0xffff,
            "00000000000000c00040",
        ),
        (
            3,
            0x3f00_0000,
            0,
            3,
            1,
            1,
            0x3022,
            0x0fff,
            "00000000000000800040",
        ),
        (
            u32::MAX,
            0x3f7f_ffff,
            0,
            0,
            0xff,
            0xff,
            0x4020,
            0xffff,
            "0000000000ffffff1e40",
        ),
        (
            1,
            1,
            0,
            0,
            0,
            UNCHANGED,
            0x22,
            0xffff,
            "0000000000000080ff3f",
        ),
        (
            u32::MAX,
            0x8000_0000,
            0,
            2,
            u32::MAX,
            0xffff_fffe,
            0x4020,
            0xffff,
            "00000000000000000080",
        ),
        (
            0x8000_0001,
            0x3eaa_aaab,
            1,
            4,
            0x5555_5541,
            0x5555_5541,
            0x7820,
            0x3fff,
            "0000000000abaaaa1c40",
        ),
        (
            17,
            0x3f00_0001,
            0,
            5,
            8,
            8,
            0x21,
            0xffff,
            "00000000000000900240",
        ),
    ];
    for (count, ratio, prior, mode, stage, visible, sw, tw, last) in vectors {
        let initial = stack(mode, None);
        let mut bytes = packet(count, ratio, prior, 0x55ac_00ff, initial);
        assert_eq!(run(&mut bytes), 0);
        let reply = &bytes[REQUEST..];
        assert_eq!(
            std::array::from_fn::<_, 5, _>(|i| word(reply, 4 * i)),
            [stage, visible, 0x55ac_00ff, sw, tw],
            "count {count:#x}, ratio {ratio:#x}"
        );
        let mut expected = initial.st;
        expected[7] = register(last);
        for (actual, expected) in reply[20..].chunks_exact(10).zip(expected) {
            assert_eq!(actual, expected);
        }
    }
}

#[test]
#[ignore = "requires SHA-checked Control.dll, AniMesh.dll and the x86 stage oracle"]
fn generated_stage_calculations_match_original() {
    let count = prop_oneof![
        any::<u32>(),
        proptest::sample::select(vec![0, 1, 2, 3, 7, 8, 0x00ff_ffff, 0x8000_0000, u32::MAX]),
    ];
    let ratio = prop_oneof![
        0_u32..=0x3f80_0000,
        0x3e00_0000_u32..=0x3f80_0000,
        1_u32..=0x007f_ffff,
        proptest::sample::select(vec![
            0,
            0x8000_0000,
            1,
            0x007f_ffff,
            0x0080_0000,
            0x3eaa_aaab,
            0x3f00_0000,
            0x3f00_0001,
            0x3f7f_ffff,
            0x3f80_0000,
        ]),
    ];
    crate::property::compare(
        "Control.dll RVA 0x11220, stage calculation 0x11346",
        crate::property::seed(0x11220),
        1024,
        (
            count,
            ratio,
            any::<u32>(),
            any::<u32>(),
            0_usize..6,
            any::<u64>(),
            0_u8..5,
        ),
        |(count, ratio, previous, errno, mode, seed, prior_mode)| {
            let prior = match prior_mode {
                0 => 0,
                1 => count,
                2 => previous,
                3 => {
                    // Select the unchanged branch using an independent binary64 calculation.
                    let product = f64::from(count) * f64::from(f32::from_bits(ratio));
                    count.wrapping_sub(product.ceil() as u64 as u32).min(count)
                }
                _ => previous % count.wrapping_add(1).max(1),
            };
            packet(count, ratio, prior, errno, stack(mode, Some(seed)))
        },
        original,
        run,
    );
}

// The native observations are from Control.dll 0x11220 with real AniMesh
// setters. Each case starts from an independent provider and mesh snapshot.
#[test]
fn fixed_native_stage_lifecycle() {
    use super::effects::tests::Fixture;
    use fparkan_msh::change_node_flags_5500;

    const ONE: u32 = 0x3f80_0000;
    const UNTOUCHED_MESH: u32 = 0x3333_3333;
    // flags, ratio, previous, count, effects, parent ratio/stage,
    // expected flags/ratio/stage/mesh, early return, hidden setup, cleanup.
    let cases = [
        (
            0,
            ONE,
            0,
            1,
            0,
            ONE,
            0,
            0,
            ONE,
            0,
            UNTOUCHED_MESH,
            false,
            false,
            false,
        ),
        (
            0x50,
            ONE,
            0,
            1,
            1,
            ONE,
            0,
            0x50,
            ONE,
            0,
            UNTOUCHED_MESH,
            true,
            false,
            false,
        ),
        (
            0x100,
            ONE,
            0,
            1,
            1,
            ONE,
            0,
            0,
            ONE,
            0,
            UNTOUCHED_MESH,
            false,
            true,
            false,
        ),
        (
            6,
            ONE,
            0,
            3,
            0,
            0x3e80_0000,
            0,
            0x206,
            0x3e80_0000,
            2,
            2,
            false,
            false,
            false,
        ),
        (
            10, ONE, 0, 3, 0, ONE, 2, 0x20a, ONE, 2, 2, false, false, false,
        ),
        (
            2, 0, 0, 1, 0x100, ONE, 0, 0x202, 0, 1, 0, false, false, false,
        ),
        (
            2, 0, 0, 1, 0x101, ONE, 0, 0x202, 0, 1, 0, false, false, true,
        ),
        (
            2, ONE, 1, 1, 1, ONE, 0, 0x202, ONE, 0, 0, false, false, true,
        ),
        (2, 0, 0, 1, 0, ONE, 0, 0x202, 0, 1, 0, false, false, false),
    ];
    for (
        case,
        (
            flags,
            ratio,
            previous,
            count,
            effects,
            parent_ratio,
            parent_stage,
            expected_flags,
            expected_ratio,
            expected_stage,
            expected_mesh,
            early,
            hidden,
            cleanup,
        ),
    ) in cases.into_iter().enumerate()
    {
        let mut fixture = Fixture::new();
        fixture.providers[0][5] = parent_ratio;
        fixture.providers[0][6] = parent_stage;
        fixture.providers[1][1] = 0;
        fixture.providers[1][2] = 0x4409_8000;
        fixture.providers[1][3] = 0x4218_0000;
        fixture.providers[1][5] = ratio;
        fixture.providers[1][6] = previous;
        fixture.providers[1][7] = count;
        fixture.providers[1][9] = u32::MAX;
        fixture.providers[1][10] = flags;
        fixture.nodes[1].state.visible_stage = UNTOUCHED_MESH;
        if hidden {
            change_node_flags_5500(
                &mut fixture.nodes,
                &mut fixture.caches,
                &mut fixture.interpolation,
                &mut fixture.visible,
                1,
                0,
                4,
            )
            .unwrap();
        }
        let mut expected = fixture.providers;
        expected[1][5] = expected_ratio;
        expected[1][6] = expected_stage;
        expected[1][10] = expected_flags;
        if !early {
            expected[1][3] = expected[1][2];
        }
        let mut stack = X87Stack::EMPTY;
        let changed = update_stage_11220(&mut fixture, &mut stack, &mut 0, 1, effects).unwrap();
        assert_eq!(changed, !early && previous != expected_stage, "case {case}");
        assert_eq!(fixture.providers, expected, "case {case}");
        assert_eq!(
            fixture.nodes[1].state.visible_stage, expected_mesh,
            "case {case}"
        );
        assert_eq!(fixture.nodes[1].hidden, 0, "case {case}");
        assert_eq!(fixture.visible.active(), &[0, 1], "case {case}");
        let mut expected_events = Vec::new();
        if hidden {
            expected_events.push(0x5500_0000);
        }
        if cleanup {
            expected_events.extend([
                0x11af_0000,
                0x4000_0000,
                0x4000_0001,
                0x1600_0001,
                0x4000_0002,
                0x1600_0002,
                0x1c00_0002,
                0x4000_0003,
                0x1600_0003,
                0x1c00_0003,
            ]);
        }
        if expected_mesh != UNTOUCHED_MESH {
            expected_events.push(0x5810_0000 | expected_mesh);
        }
        assert_eq!(fixture.events(), expected_events, "case {case}");
    }
}

#[test]
fn retirement_removes_first_matching_motion_row_before_mesh_callback() {
    use super::effects::tests::Fixture;
    use fparkan_x87::control::detached::queue::DetachedQueue;

    let mut fixture = Fixture::new();
    fixture.providers[1][1] = 0;
    fixture.providers[1][2] = 0x42c8_0000;
    fixture.providers[1][3] = 0;
    fixture.providers[1][5] = 0x3f80_0000;
    fixture.providers[1][6] = 0;
    fixture.providers[1][7] = 1;
    fixture.providers[1][10] = 0x40;
    let rows: Vec<_> = [1_u32, 0, 1, 7]
        .into_iter()
        .enumerate()
        .map(|(i, ordinal)| {
            let mut row = [i as u8; 0x88];
            row[0x64..0x68].copy_from_slice(&ordinal.to_le_bytes());
            row
        })
        .collect();
    fixture.motion = DetachedQueue::from_slots(0x1234, 4, rows.clone()).unwrap();
    let mut stack = X87Stack::EMPTY;
    let changed = update_stage_11220(&mut fixture, &mut stack, &mut 0, 1, 0).unwrap();
    assert!(!changed);
    assert_eq!(fixture.providers[1][10], 0);
    assert_eq!(fixture.providers[1][3], 0x42c8_0000);
    assert_eq!(fixture.motion.marker(), 0x1234);
    assert_eq!(fixture.motion.count(), 3);
    assert_eq!(
        fixture
            .motion
            .active_rows()
            .unwrap()
            .copied()
            .collect::<Vec<_>>(),
        rows[1..]
    );
    assert_eq!(fixture.events(), [0x5500_0000]);
}

#[test]
fn mesh_callback_changes_are_read_before_stage_and_amount_publication() {
    use super::effects::tests::Fixture;

    let mut fixture = Fixture::new();
    fixture.providers[1][1] = 0;
    fixture.providers[1][2] = 0x42c8_0000;
    fixture.providers[1][3] = 0;
    fixture.providers[1][5] = 0;
    fixture.providers[1][6] = 0;
    fixture.providers[1][7] = 1;
    fixture.providers[1][10] = 0;
    fixture.after_set_stage = Some(|fixture, _| {
        fixture.providers[1][2] = 0x4224_0000;
        fixture.providers[1][10] |= 2;
    });
    let mut stack = X87Stack::EMPTY;
    let changed = update_stage_11220(&mut fixture, &mut stack, &mut 0, 1, 0).unwrap();
    assert!(changed);
    assert_eq!(fixture.providers[1][6], 1);
    assert_eq!(fixture.providers[1][3], 0x4224_0000);
    assert_eq!(fixture.providers[1][10], 0x202);
    assert_eq!(fixture.events(), [0x5810_0000]);
}

#[test]
fn retirement_keeps_the_latched_row_and_reloads_flags_after_callback() {
    use super::effects::tests::Fixture;

    let mut fixture = Fixture::new();
    fixture.providers[0][5] = 0x3e80_0000;
    fixture.providers[0][6] = 1;
    fixture.providers[1][1] = 0;
    fixture.providers[1][5] = 0x3f80_0000;
    fixture.providers[1][6] = 0;
    fixture.providers[1][7] = 3;
    fixture.providers[1][10] = 0x104;
    fixture.after_change_flags = Some(|fixture, _| {
        fixture.current_rows[1] = 0;
        fixture.providers[1][10] |= 8;
    });
    let parent = fixture.providers[0];
    let mut stack = X87Stack::EMPTY;
    let changed = update_stage_11220(&mut fixture, &mut stack, &mut 0, 1, 0).unwrap();
    assert!(changed);
    assert_eq!(fixture.providers[0], parent);
    assert_eq!(fixture.providers[1][5], 0x3e80_0000);
    assert_eq!(fixture.providers[1][6], 1);
    assert_eq!(fixture.providers[1][10], 0x20c);
    assert_eq!(fixture.nodes[1].state.visible_stage, 1);
    assert_eq!(fixture.events(), [0x5500_0000, 0x5810_0001]);
}

#[test]
fn visibility_uses_count_and_previous_stage_after_mesh_callback() {
    use super::effects::tests::Fixture;
    use fparkan_msh::change_node_flags_5500;

    let mut fixture = Fixture::new();
    fixture.class = 9;
    fixture.providers[1][5] = 0;
    fixture.providers[1][6] = 0;
    fixture.providers[1][7] = 1;
    fixture.providers[1][10] = 2;
    change_node_flags_5500(
        &mut fixture.nodes,
        &mut fixture.caches,
        &mut fixture.interpolation,
        &mut fixture.visible,
        1,
        0,
        4,
    )
    .unwrap();
    fixture.after_set_stage = Some(|fixture, _| {
        fixture.providers[1][6] = 2;
        fixture.providers[1][7] = 2;
        fixture.providers[1][10] = 0x220;
    });
    let mut stack = X87Stack::EMPTY;
    let changed = update_stage_11220(&mut fixture, &mut stack, &mut 0, 1, 0).unwrap();
    assert!(changed);
    assert_eq!(fixture.nodes[1].state.visible_stage, 0);
    assert_eq!(fixture.nodes[1].hidden, 0);
    assert_eq!(fixture.visible.active(), &[0, 1]);
    assert_eq!(fixture.providers[1][6], 1);
    assert_eq!(fixture.providers[1][10], 0x200);
    assert_eq!(fixture.events(), [0x5810_0000, 0x5500_0000, 0xfca0]);
}

#[test]
fn reaching_the_last_stage_runs_visibility_before_publication() {
    use super::effects::tests::Fixture;

    let mut fixture = Fixture::new();
    fixture.class = 9;
    fixture.providers[1][5] = 0;
    fixture.providers[1][6] = 0;
    fixture.providers[1][7] = 1;
    fixture.providers[1][10] = 0;
    let mut stack = X87Stack::EMPTY;
    let changed = update_stage_11220(&mut fixture, &mut stack, &mut 0, 1, 0).unwrap();
    assert!(changed);
    assert_eq!(fixture.providers[1][6], 1);
    assert_eq!(fixture.providers[1][10], 0x220);
    assert_eq!(fixture.events(), [0x5810_0000, 0x5500_0000, 0xfca0]);
}
