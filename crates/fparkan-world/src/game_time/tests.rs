use super::GameTime;

#[test]
fn game_clock_getter_reads_only_the_game_word() {
    let state = clock(0x1234, 0x8000_0001, u64::MAX, 17);
    assert_eq!(state.get_game_time_7a30(), 0x8000_0001);
    assert_eq!(state, clock(0x1234, 0x8000_0001, u64::MAX, 17));
}

#[test]
#[ignore = "requires the 32-bit control_phase_event.exe and GOG DLLs"]
fn game_clock_getter_matches_world3d() {
    use std::{path::PathBuf, process::Command};
    const REQUEST: usize = 124;
    const RESPONSE: usize = 120;
    let exe = std::env::var_os("FPARKAN_CONTROL_PHASE_EVENT_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control_phase_event.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Control.dll"));
    let inputs: Vec<_> = (0..1024_u32)
        .map(|i| {
            let value = i.wrapping_mul(0x9e37_79b9).rotate_left(i % 32);
            let mut packet = vec![0; REQUEST + RESPONSE];
            packet[..4].copy_from_slice(&1_u32.to_le_bytes());
            packet[16..20].copy_from_slice(&value.to_le_bytes());
            packet[42..44].copy_from_slice(&u16::MAX.to_le_bytes());
            packet
        })
        .collect();
    for (input, (_, result)) in inputs.iter().zip(crate::oracle::standalone_results(
        command, REQUEST, RESPONSE, &inputs,
    )) {
        let value = u32::from_le_bytes(input[16..20].try_into().unwrap());
        let eax = u32::from_le_bytes(result[REQUEST..REQUEST + 4].try_into().unwrap());
        assert_eq!(clock(0x1234, value, u64::MAX, 17).get_game_time_7a30(), eax);
    }
}

const SET_GAME_TIME: u32 = 0x5140;
const PAUSE_GAME_TIME: u32 = 0x5160;
const RESUME_GAME_TIME: u32 = 0x5190;

type Input = (GameTime, u32, u32);
type Output = (u32, GameTime, u32);
type Vector = (Input, Output);

// World3D.dll (GOG), SHA-256 17e4a3089b2583a8cf2356c9db0390b1aba138356a09130d79b4e7e4791da61e.
// Input: (clock, sample, incoming EAX). Output: (EAX, clock, time reads).
#[rustfmt::skip]
const VECTORS: [(u32, &[Vector]); 3] = [
    (SET_GAME_TIME, &[
        ((clock(u32::MAX, 0x1234_5678, 0x1122_3344_5566_7788, 0x9988_7766_5544_3322), 0, 0xa55a_a55a),
         (0, clock(u32::MAX, 0, 0x1122_3344_5566_7788, 0x9988_7766_5544_3322), 0)),
        ((clock(0, 0, 0, 0), u32::MAX, 0),
         (u32::MAX, clock(0, u32::MAX, 0, 0), 0)),
        ((clock(0x0000_0001, u32::MAX, 0xfedc_ba98_7654_3210, 0x0000_0001_0000_0001), 0x8000_0001, 0x1234_5678),
         (0x8000_0001, clock(0x0000_0001, 0x8000_0001, 0xfedc_ba98_7654_3210, 0x0000_0001_0000_0001), 0)),
    ]),
    (PAUSE_GAME_TIME, &[
        ((clock(u32::MAX, 0x1234_5678, 0x1122_3344_5566_7788, 0), 0x1234_5678, 0xa55a_a55a),
         (0x1234_5678, clock(u32::MAX, 0x1234_5678, 0x1122_3344_5566_7788, 0x0000_0000_1234_5678), 1)),
        ((clock(u32::MAX, 0x1234_5678, 0, 0), 0, u32::MAX),
         (0, clock(u32::MAX, 0x1234_5678, 0, 0), 1)),
        ((clock(u32::MAX, 0x1234_5678, 0, 0), u32::MAX, 0x0123_4567),
         (u32::MAX, clock(u32::MAX, 0x1234_5678, 0, 0x0000_0000_ffff_ffff), 1)),
        ((clock(u32::MAX, 0x1234_5678, 0x7777_7777_8888_8888, 0x1234_5678_00ff_0099), 0x0000_0050, 0xa55a_a55a),
         (0x12ff_56f9, clock(u32::MAX, 0x1234_5678, 0x7777_7777_8888_8888, 0x1234_5678_00ff_0099), 0)),
        ((clock(u32::MAX, 0x1234_5678, 0x0000_0000_0000_0007, 0x0000_0001_0000_0000), 0x0000_0005, 0xa55a_a55a),
         (0x0000_0001, clock(u32::MAX, 0x1234_5678, 0x0000_0000_0000_0007, 0x0000_0001_0000_0000), 0)),
        ((clock(0, 0x1234_5678, 0x0000_0000_0000_0007, 0), 0x0000_0003, 0xa55a_a55a),
         (0, clock(0, 0x1234_5678, 0x0000_0000_0000_0007, 0), 0)),
        ((clock(0x0000_1234, 0x1234_5678, 0x0000_0000_0000_0007, 0x0000_0001_0000_0002), 0x0000_0003, 0xa55a_a55a),
         (0x0000_0003, clock(0x0000_1234, 0x1234_5678, 0x0000_0000_0000_0007, 0x0000_0001_0000_0002), 0)),
    ]),
    (RESUME_GAME_TIME, &[
        ((clock(0, 0x1234_5678, 0x0000_0000_0000_0007, 0x0000_0001_0000_0002), 0x0000_0003, 0xa55a_a55a),
         (0xa55a_a55a, clock(0, 0x1234_5678, 0x0000_0000_0000_0007, 0x0000_0001_0000_0002), 0)),
        ((clock(0x0000_1234, 0x1234_5678, 0x0000_0000_0000_0007, 0), 0x0000_0003, 0xdead_beef),
         (0xdead_beef, clock(0x0000_1234, 0x1234_5678, 0x0000_0000_0000_0007, 0), 0)),
        ((clock(u32::MAX, 0x1234_5678, 0x0000_0000_0000_0007, 0), 0x0000_0003, 0xa55a_a55a),
         (0, clock(u32::MAX, 0x1234_5678, 0x0000_0000_0000_0007, 0), 0)),
        ((clock(u32::MAX, 0x1234_5678, 0x0000_0000_0000_0007, 0x0000_0000_0000_0010), 0x0000_0030, 0xa55a_a55a),
         (0, clock(u32::MAX, 0x1234_5678, 0x0000_0000_0000_0027, 0), 1)),
        ((clock(u32::MAX, 0x1234_5678, 0x0000_0000_ffff_fffe, 0x0000_0000_0000_0010), 0x0000_0030, 0x1234_5678),
         (0, clock(u32::MAX, 0x1234_5678, 0x0000_0001_0000_001e, 0), 1)),
        ((clock(u32::MAX, 0x1234_5678, u64::MAX, 0x0000_0000_0000_0010), 0x0000_0011, 0x1234_5678),
         (0, clock(u32::MAX, 0x1234_5678, 0, 0), 1)),
        ((clock(u32::MAX, 0x1234_5678, 0, 0x0000_0000_ffff_fff0), 0x0000_0010, 0xa55a_a55a),
         (0, clock(u32::MAX, 0x1234_5678, 0xffff_ffff_0000_0020, 0), 1)),
        ((clock(u32::MAX, 0x1234_5678, 0x0000_0001_0000_0000, 0x0000_0001_0000_0000), 0, 0xa55a_a55a),
         (0, clock(u32::MAX, 0x1234_5678, 0, 0), 1)),
        ((clock(u32::MAX, 0x1234_5678, 0, 0x0000_0001_0000_0001), 0, 0xa55a_a55a),
         (0, clock(u32::MAX, 0x1234_5678, 0xffff_fffe_ffff_ffff, 0), 1)),
        ((clock(u32::MAX, 0x1234_5678, 0x0000_0000_0000_0007, 0x0000_0000_0000_0077), 0x0000_0077, 0xa55a_a55a),
         (0, clock(u32::MAX, 0x1234_5678, 0x0000_0000_0000_0007, 0), 1)),
        ((clock(u32::MAX, 0x1234_5678, 0x0000_0000_0000_0007, 0x0000_0000_0000_0010), u32::MAX, 0xa55a_a55a),
         (0, clock(u32::MAX, 0x1234_5678, 0x0000_0000_ffff_fff6, 0), 1)),
    ]),
];

const fn clock(mode: u32, game_ms: u32, paused_ms: u64, pause_start: u64) -> GameTime {
    GameTime {
        mode,
        game_ms,
        paused_ms,
        pause_start,
        clock_ms: 0,
        offset_ms: 0,
        last_sweep_ms: 0,
    }
}

fn run(rva: u32, (mut state, sample, incoming_eax): Input) -> Output {
    let mut reads = 0;
    let time_get_time = || {
        reads += 1;
        sample
    };
    let eax = match rva {
        SET_GAME_TIME => state.set_game_time(sample),
        PAUSE_GAME_TIME => state.pause_game_time(time_get_time),
        RESUME_GAME_TIME => state.resume_game_time(incoming_eax, time_get_time),
        _ => unreachable!("unexpected World3D.dll RVA {rva:#x}"),
    };
    (eax, state, reads)
}

#[test]
fn game_time_matches_saved_original_vectors() {
    for (rva, vectors) in VECTORS {
        for (index, &(input, (expected_eax, expected_state, expected_reads))) in
            vectors.iter().enumerate()
        {
            let (eax, state, reads) = run(rva, input);
            let context = format!("World3D.dll RVA {rva:#x}, vector {}", index + 1);
            assert_eq!(eax, expected_eax, "{context}: EAX");
            assert_eq!(state, expected_state, "{context}: clock state");
            assert_eq!(reads, expected_reads, "{context}: time reads");
        }
    }
}

// Recorded in one World3D.dll instance without resetting globals between calls.
#[test]
fn replay_pause_sequence_across_timer_wrap() {
    let mut state = clock(u32::MAX, 0, 0, 0);
    let mut samples = [0, 0xffff_fff0, 0x10, 0x100, 0x105].into_iter();
    let mut read = || samples.next().expect("unexpected timeGetTime");
    assert_eq!(state.set_game_time(0x1234_5678), 0x1234_5678);
    assert_eq!(state.pause_game_time(&mut read), 0);
    assert_eq!(state, clock(u32::MAX, 0x1234_5678, 0, 0));
    assert_eq!(state.resume_game_time(0, &mut read), 0);
    assert_eq!(state, clock(u32::MAX, 0x1234_5678, 0, 0));

    for _ in 0..2 {
        assert_eq!(state.pause_game_time(&mut read), 0xffff_fff0);
        assert_eq!(state, clock(u32::MAX, 0x1234_5678, 0, 0xffff_fff0));
    }
    assert_eq!(state.set_game_time(0x1234_5679), 0x1234_5679);
    assert_eq!(state, clock(u32::MAX, 0x1234_5679, 0, 0xffff_fff0));
    let total = 0xffff_ffff_0000_0020;
    for _ in 0..2 {
        assert_eq!(state.resume_game_time(0, &mut read), 0);
        assert_eq!(state, clock(u32::MAX, 0x1234_5679, total, 0));
    }
    assert_eq!(state.pause_game_time(&mut read), 0x100);
    assert_eq!(state, clock(u32::MAX, 0x1234_5679, total, 0x100));
    assert_eq!(state.resume_game_time(0, read), 0);
    assert_eq!(
        state,
        clock(u32::MAX, 0x1234_5679, 0xffff_ffff_0000_0025, 0)
    );
    assert_eq!(samples.next(), None);
}

fn write_state(packet: &mut [u8], state: GameTime) {
    packet[0..4].copy_from_slice(&state.mode.to_le_bytes());
    packet[4..8].copy_from_slice(&state.game_ms.to_le_bytes());
    packet[8..16].copy_from_slice(&state.paused_ms.to_le_bytes());
    packet[16..24].copy_from_slice(&state.pause_start.to_le_bytes());
}

#[test]
#[ignore = "requires GOG World3D.dll and the x86 oracle"]
fn game_time_matches_original_dll() {
    for (rva, vectors) in VECTORS {
        let inputs: Vec<_> = vectors
            .iter()
            .map(|&((state, sample, incoming_eax), _)| {
                let mut packet = vec![0; 36];
                write_state(&mut packet, state);
                packet[24..28].copy_from_slice(&sample.to_le_bytes());
                packet[28..32].copy_from_slice(&incoming_eax.to_le_bytes());
                packet
            })
            .collect();

        crate::oracle::compare_abi(
            "World3D.dll",
            rva,
            0x2a470,
            "worldclock",
            &inputs,
            |packet| {
                let state = clock(
                    u32::from_le_bytes(packet[0..4].try_into().unwrap()),
                    u32::from_le_bytes(packet[4..8].try_into().unwrap()),
                    u64::from_le_bytes(packet[8..16].try_into().unwrap()),
                    u64::from_le_bytes(packet[16..24].try_into().unwrap()),
                );
                let sample = u32::from_le_bytes(packet[24..28].try_into().unwrap());
                let incoming_eax = u32::from_le_bytes(packet[28..32].try_into().unwrap());
                let (eax, state, reads) = run(rva, (state, sample, incoming_eax));
                write_state(packet, state);
                packet[32..36].copy_from_slice(&reads.to_le_bytes());
                eax
            },
        );
    }
}

#[test]
fn clock_line_vectors() {
    for (offset_ms, paused_ms, t, clock_ms, game_ms) in [
        (0, 0, 0x1234_5678, 0x1234_5678, 0x1234_5678),
        (0, 300, 100, 0xffff_ffff_ffff_ff38, 0xffff_ff38),
        (0x1_0000_0000, 0, 5, 0x1_0000_0005, 5),
        (1, 0, u32::MAX, 0x1_0000_0000, 0),
    ] {
        let mut clock = GameTime {
            offset_ms,
            paused_ms,
            ..Default::default()
        };
        clock.clock_lines(t);
        assert_eq!((clock.clock_ms, clock.game_ms), (clock_ms, game_ms));
    }
}

#[test]
fn game_clock_init_and_resume() {
    let mut clock = GameTime {
        pause_start: 77,
        paused_ms: 50,
        ..Default::default()
    };
    clock.init_game_13eb6(1000, u32::MAX);
    assert_eq!(
        clock,
        GameTime {
            clock_ms: 1000,
            game_ms: 1000,
            mode: u32::MAX,
            ..Default::default()
        }
    );
    clock.init_game_13eb6(0, u32::MAX);
    clock.pause_game_time(|| 1000);
    clock.resume_game_time(0, || 1500);
    assert_eq!(clock.paused_ms, 500);
    clock.queue_clock_6bf0(2000);
    assert_eq!((clock.clock_ms, clock.game_ms), (1500, 1500));
}

#[test]
#[should_panic(expected = "0x6c09")]
fn queue_clock_network_mode() {
    GameTime::default().queue_clock_6bf0(100);
}
