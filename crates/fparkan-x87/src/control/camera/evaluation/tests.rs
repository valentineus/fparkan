use super::*;

mod live;

fn bytes(hex: &str) -> Vec<u8> {
    assert_eq!(hex.len() % 2, 0);
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

fn words(bytes: &[u8]) -> Vec<u32> {
    assert_eq!(bytes.len() % 4, 0);
    bytes
        .chunks_exact(4)
        .map(|w| u32::from_le_bytes(w.try_into().unwrap()))
        .collect()
}

fn put_words(out: &mut Vec<u8>, words: &[u32]) {
    for word in words {
        out.extend_from_slice(&word.to_le_bytes());
    }
}

fn motion(words: &[u32]) -> CameraMotion {
    CameraMotion {
        time_origin: words[0],
        power: words[1],
        frequency: words[2],
        transition_seconds: words[3],
        target: words[4..7].try_into().unwrap(),
        offset: words[7..10].try_into().unwrap(),
        previous: words[10..13].try_into().unwrap(),
        transitioning: words[13] as u8,
    }
}

fn motion_words(motion: &CameraMotion, original_last_word: u32) -> Vec<u32> {
    let mut words = vec![
        motion.time_origin,
        motion.power,
        motion.frequency,
        motion.transition_seconds,
    ];
    words.extend(motion.target);
    words.extend(motion.offset);
    words.extend(motion.previous);
    // Only the low byte at +0xd4 is the transition flag. The native call
    // leaves the three adjacent bytes intact.
    words.push((original_last_word & 0xffff_ff00) | u32::from(motion.transitioning));
    words
}

struct Host {
    clock: u32,
    clock_after_flags: Option<u32>,
    clock_read_after: Option<usize>,
    flags: u32,
    mode: u32,
    phase: [u32; 2],
    points: [CameraPoint; 2],
    scale: [u32; 3],
    matrices: [[u32; 16]; 2],
    refresh: Option<fn(u32, &mut u32) -> Result<(), u32>>,
    events: Vec<[u32; 6]>,
    published: [u32; 16],
}

impl Host {
    fn event(&mut self, kind: u32, argument: u32, motion: &CameraMotion, stack: &X87Stack) {
        self.events.push([
            kind,
            argument,
            u32::from(stack.status),
            motion.offset[0],
            motion.offset[1],
            motion.offset[2],
        ]);
    }
}

impl CameraEvaluationHost for Host {
    type MeshError = u32;

    fn query_receiver(
        &mut self,
        iid: u32,
        motion: &mut CameraMotion,
        stack: &mut X87Stack,
        _: &mut u32,
    ) {
        self.event(1, iid, motion, stack);
    }

    fn receiver_flags(
        &mut self,
        slot: u32,
        motion: &mut CameraMotion,
        stack: &mut X87Stack,
        _: &mut u32,
    ) -> u32 {
        assert_eq!(slot, 0x50);
        self.event(2, self.flags, motion, stack);
        if let Some(clock) = self.clock_after_flags {
            self.clock = clock;
        }
        self.flags
    }

    fn clock(&mut self) -> u32 {
        assert!(self.clock_read_after.replace(self.events.len()).is_none());
        self.clock
    }

    fn binding(&mut self) -> Option<u32> {
        Some(1)
    }

    fn point(&mut self, binding: u32, slot: u32) -> Option<(CameraPoint, [u32; 3])> {
        assert_eq!(binding, 1);
        self.points
            .get(slot as usize)
            .copied()
            .map(|point| (point, self.scale))
    }

    fn mesh(
        &mut self,
        node: u32,
        mode: u32,
        motion: &mut CameraMotion,
        arithmetic: PointArithmetic<'_>,
        cell: &mut u32,
    ) -> Result<Option<[u32; 16]>, u32> {
        assert_eq!(mode, 0);
        self.event(3, node, motion, arithmetic.stack);
        if let Some(refresh) = self.refresh {
            refresh(node, cell)?;
        }
        Ok(self
            .points
            .iter()
            .position(|point| point.node == node)
            .map(|i| self.matrices[i]))
    }

    fn camera_parameters(&mut self) -> (u32, [u32; 2]) {
        (self.mode, self.phase)
    }

    fn publish(
        &mut self,
        selector: u32,
        matrix: &[u32; 16],
        motion: &mut CameraMotion,
        stack: &mut X87Stack,
        _: &mut u32,
    ) {
        self.event(4, selector, motion, stack);
        self.published = *matrix;
    }
}

fn evaluate(request: &[u8]) -> Vec<u8> {
    assert_eq!(request.len(), 372);
    let r = words(&request[..292]);
    let point = |i: usize| CameraPoint {
        node: r[i],
        position: r[i + 1..i + 4].try_into().unwrap(),
        direction: r[i + 4..i + 7].try_into().unwrap(),
    };
    let mut host = Host {
        clock: r[0],
        clock_after_flags: (r[4] == 2).then_some(0x44fa_0000),
        clock_read_after: None,
        flags: r[5],
        mode: r[1],
        phase: r[2..4].try_into().unwrap(),
        points: [point(27), point(34)],
        scale: r[24..27].try_into().unwrap(),
        matrices: [r[41..57].try_into().unwrap(), r[57..73].try_into().unwrap()],
        refresh: None,
        events: Vec::new(),
        published: [0; 16],
    };
    let mut motion = motion(&r[10..24]);
    let mut stack = X87Stack {
        status: r[8] as u16,
        tags: r[9] as u16,
        ..X87Stack::EMPTY
    };
    for (slot, raw) in stack.st.iter_mut().zip(request[292..].chunks_exact(10)) {
        slot.copy_from_slice(raw);
    }
    let mut mxcsr = r[6];
    let mut cell = r[7];
    let result = evaluate_camera_234c0(
        &mut motion,
        if r[4] != 0 { Some(&mut host) } else { None },
        PointArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
        },
        &mut cell,
    );
    assert_eq!(result, Ok(()));
    assert_eq!(
        host.clock_read_after,
        (r[4] != 0 && r[5] & 1 != 0).then_some(2)
    );
    let mut actual = Vec::new();
    put_words(&mut actual, &motion_words(&motion, r[23]));
    put_words(&mut actual, &[host.events.len() as u32]);
    for event in &host.events {
        put_words(&mut actual, event);
    }
    actual.resize(15 * 4 + 5 * 6 * 4, 0);
    put_words(
        &mut actual,
        &[mxcsr, cell, u32::from(stack.status), u32::from(stack.tags)],
    );
    put_words(&mut actual, &host.published);
    actual.extend_from_slice(stack.st.as_flattened());
    actual
}

#[test]
fn evaluation_matches_native_vectors() {
    for &(name, request, expected) in CASES {
        assert_eq!(
            evaluate(&bytes(request)),
            bytes(expected),
            "{name} native response"
        );
    }
}

#[test]
#[ignore = "requires the 32-bit control-camera-evaluation.exe and GOG DLLs"]
fn receiver_can_change_clock_with_zero_query_result() {
    let packets: Vec<_> = CASES
        .iter()
        .map(|(_, input, _)| {
            let mut packet = bytes(input);
            packet[..4].copy_from_slice(&0x459c_4000_u32.to_le_bytes());
            packet[16..20].copy_from_slice(&2_u32.to_le_bytes());
            packet.resize(372 + 340, 0);
            packet
        })
        .collect();
    for (i, (status, native)) in original(&packets).into_iter().enumerate() {
        let mut actual = packets[i].clone();
        assert_eq!(run_packet(&mut actual), status);
        assert_eq!(actual, native, "receiver callback for {}", CASES[i].0);
    }
}

fn run_packet(packet: &mut [u8]) -> u32 {
    assert_eq!(packet.len(), 372 + 340);
    let result = evaluate(&packet[..372]);
    packet[372..].copy_from_slice(&result);
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    use std::path::PathBuf;
    use std::process::Command;
    let exe = std::env::var_os("FPARKAN_CONTROL_CAMERA_EVALUATION_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-camera-evaluation.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Control.dll"));
    crate::oracle::standalone_results(command, 372, 340, inputs)
}

#[derive(Debug)]
struct CameraInputs {
    phase: [u32; 2],
    cell: u32,
    speed: u32,
    motion: [u32; 9],
    scale: [u32; 3],
    points: [[u32; 6]; 2],
    matrices: [[u32; 12]; 2],
}

fn generated_packet(
    inputs: CameraInputs,
    clock: u32,
    mode: u32,
    flags: u32,
    has_receiver: bool,
    transition: bool,
) -> Vec<u8> {
    let mut words = [0_u32; 73];
    words[0] = clock;
    words[1] = mode;
    words[2..4].copy_from_slice(&inputs.phase);
    words[4] = u32::from(has_receiver);
    words[5] = flags;
    words[6] = if flags & 2 == 0 { 0x1f80 } else { 0x9f80 };
    words[7] = inputs.cell;
    words[8] = if flags & 4 == 0 { 0 } else { 0x20 };
    words[9] = 0xffff;
    words[10..14].copy_from_slice(&[
        0x3f80_0000,
        if flags & 8 == 0 {
            0x3f80_0000
        } else {
            0x4040_0000
        },
        inputs.speed,
        if flags & 0x40 == 0 { 0x4020_0000 } else { 0 },
    ]);
    words[14..23].copy_from_slice(&inputs.motion);
    words[23] = (clock & 0xffff_ff00) | u32::from(transition);
    words[24..27].copy_from_slice(&inputs.scale);
    if flags & 0x80 != 0 {
        words[24..27].copy_from_slice(&[0, 0x8000_0000, 0x3f80_0000]);
    }
    words[27] = 11;
    words[34] = 8;
    words[28..34].copy_from_slice(&inputs.points[0]);
    words[35..41].copy_from_slice(&inputs.points[1]);
    if flags & 0x10 != 0 {
        let direction = [words[31], words[32], words[33]];
        words[38..41].copy_from_slice(&direction);
    }
    if flags & 0x20 != 0 {
        words[31..34].fill(0);
    }
    if flags & 0x100 != 0 {
        // Distinct payloads make the native Y/Z add operand order observable.
        words[14..17].copy_from_slice(&[0x7fc1_2345, 0xffc5_4321, 0x7fa1_5678]);
        words[20..23].copy_from_slice(&[0xffc3_4567, 0x7fc2_3456, 0xffa4_5678]);
        words[28..31].copy_from_slice(&[0xffc7_6543, 0x7fc9_8765, 0xffa6_789a]);
    }
    if flags & 0x200 != 0 {
        words[31..34].copy_from_slice(&[0x8000_0001, 0x7f80_0000, 0x7fc1_2345]);
        words[38..41].copy_from_slice(&[0x7fa5_4321, 0xff80_0000, 0x8000_0000]);
    }
    for (matrix, transform) in words[41..73].chunks_exact_mut(16).zip(inputs.matrices) {
        matrix[..12].copy_from_slice(&transform);
        matrix[15] = 0x3f80_0000;
    }
    let mut packet = Vec::with_capacity(712);
    put_words(&mut packet, &words);
    packet.resize(712, 0);
    packet
}

#[test]
#[ignore = "requires the 32-bit control-camera-evaluation.exe and GOG DLLs"]
fn evaluation_generated_matches_original() {
    use crate::property;
    use proptest::array::{uniform12, uniform2, uniform3, uniform6, uniform9};
    use proptest::prelude::*;

    // Give each input its own shrinker. In particular, changing a phase must
    // not also move a node or replace a direction in the reproduction.
    let finite =
        || any::<u32>().prop_map(|bits| (bits & 0x807f_ffff) | ((125 + ((bits >> 24) & 3)) << 23));
    let phase = prop_oneof![
        3 => finite(),
        2 => prop::sample::select(vec![0, 0x8000_0000, 0x3eff_ffff, 0x3f00_0000, 0x3f00_0001, 0x3f80_0000]),
    ];
    let inputs = (
        uniform2(phase),
        any::<u32>(),
        finite(),
        uniform9(finite()),
        uniform3(finite()),
        uniform2(uniform6(finite())),
        uniform2(uniform12(finite())),
    )
        .prop_map(
            |(phase, cell, speed, motion, scale, points, matrices)| CameraInputs {
                phase,
                cell,
                speed,
                motion,
                scale,
                points,
                matrices,
            },
        );
    property::compare(
        "Control.dll RVA 0x234c0",
        property::seed(0x234c0),
        1024,
        (
            inputs,
            proptest::sample::select(vec![
                0,
                0x8000_0000,
                0x447a_0000,
                0x449a_5000,
                0x45fa_0000,
                0xc47a_0000,
            ]),
            proptest::sample::select(vec![0x100, 0x200, 0x400, 0, u32::MAX]),
            0_u32..1024,
            prop_oneof![4 => Just(true), 1 => Just(false)],
            any::<bool>(),
        ),
        |(inputs, clock, mode, flags, receiver, transition)| {
            generated_packet(inputs, clock, mode, flags, receiver, transition)
        },
        original,
        run_packet,
    );
}

// Control.dll RVA 0x234c0, SHA-256 bcb86318089028548a178b03a21accdce15df0cc85ddd91674cf3c2f55012c6e.
// Each pair contains the 372-byte input and 340-byte native response.
#[rustfmt::skip]
const CASES: &[(&str, &str, &str)] = &[
    ("ltw_100",
        concat!(
            "00a08c44000100008d970e3fff431a3f0100000001000000801f00007856341200000000ffff00000000803f00004040",
            "0000404000002040cdcc4c3ecdcccc3e9a99193fcdcccc3dcdcc4c3e9a99993e0000003f9a99193f3333333f00000000",
            "0000803f0000803f0000803f0b00000000000000000000000000000000000000000000000000803f0800000000000000",
            "0000003f00000000000000000000803f00000000000000009bff7fbf0000000040f365b0c84d713f0000000070c7aabe",
            "00d1403eb3c7aa3e00000000694d713f107e4c3f0000000000000000000000000000803f000000009bff7fbf00000000",
            "40f365b0c84d713f0000000070c7aabe00d1403eb3c7aa3e00000000694d713f107e4c3f000000000000000000000000",
            "0000803f0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
            "000000000000000000000000000000000000000000000000000000000000000000000000",
        ),
        concat!(
            "0000803f000040400000404000002040cdcc4c3ecdcccc3e9a99193f7331ef3d73316f3e1765b33e0000003f9a99193f",
            "3333333f0000000005000000010000000800000000000000cdcccc3dcdcc4c3e9a99993e020000000100000000000000",
            "cdcccc3dcdcc4c3e9a99993e030000000b000000200000007331ef3d73316f3e1765b33e030000000800000020000000",
            "7331ef3d73316f3e1765b33e0400000000000000200000007331ef3d73316f3e1765b33ea01f00006cfd7f3f20000000",
            "ffff00009bff7fbf00000080000000006415193b000000001f5c71bf96d1aabeab99453e00000000d9d1aabec05b713f",
            "50494e3f0000000000000000000000000000803f0000000000000000000000000000009bfffffebf0000000000000000",
            "000000000000000c6dfbfb3f0000000000b48dc3fc3f0000000000681599f63f000000000000000000800000000000c0",
            "5bf1fe3f",
        ),
    ),
    ("mtw_100",
        concat!(
            "00609c44000100000000403f0000403f0100000001000000801f00007856341200000000ffff00000000803f00004040",
            "0000404000002040cdcc4c3ecdcccc3e9a99193fcdcccc3dcdcc4c3e9a99993e0000003f9a99193f3333333f01000000",
            "0000803f0000803f0000803f0800000000000080000000000000000000000000000000000000803f0700000000000000",
            "0000003f00000000000000000000803f0000000016fa1db3000080bf23dfcab2c60f2444a46a573f2ebd3bb341510a3f",
            "8f6d7d4441510abf00000000a46a573fe08b10430000000000000000000000000000803f16fa1db3000080bf23dfcab2",
            "c60f2444a46a573f2ebd3bb341510a3f8f6d7d4441510abf00000000a46a573fe08b1043000000000000000000000000",
            "0000803f0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
            "000000000000000000000000000000000000000000000000000000000000000000000000",
        ),
        concat!(
            "0000803f000040400000404000002040cdcc4c3ecdcccc3e9a99193f1c94f03ea375143f38a1303f0000003f9a99193f",
            "3333333f0100000005000000010000000800000000000000cdcccc3dcdcc4c3e9a99993e020000000100000000000000",
            "cdcccc3dcdcc4c3e9a99993e0300000008000000200000001c94f03ea375143f38a1303f030000000700000020000000",
            "1c94f03ea375143f38a1303f0400000000000000200000001c94f03ea375143f38a1303fa01f000000f87f3f20000000",
            "ffff0000000080bf26f51d33cbd8cab25d1024442ebd3bb3e96357bfee4c0a3f4a6e7d4400000000ee4c0a3fe963573f",
            "5a8f10430000000000000000000000000000803f000000000000000000000000000000000080ffbf00000000002ebdbb",
            "e6bf000000000025bcf3fd3f0000000000e83d84ff3f0000000000127b97f83f00000000009aade7cdbf0000000000e9",
            "63d7fe3f",
        ),
    ),
    ("ltw_200",
        concat!(
            "00a08c44000200008d970e3fff431a3f0100000001000000801f00007856341200000000ffff00000000803f00004040",
            "0000404000002040cdcc4c3ecdcccc3e9a99193fcdcccc3dcdcc4c3e9a99993e0000003f9a99193f3333333f00000000",
            "0000803f0000803f0000803f0b00000000000000000000000000000000000000000000000000803f0800000000000000",
            "0000003f00000000000000000000803f00000000000000009bff7fbf0000000040f365b0c84d713f0000000070c7aabe",
            "00d1403eb3c7aa3e00000000694d713f107e4c3f0000000000000000000000000000803f000000009bff7fbf00000000",
            "40f365b0c84d713f0000000070c7aabe00d1403eb3c7aa3e00000000694d713f107e4c3f000000000000000000000000",
            "0000803f0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
            "000000000000000000000000000000000000000000000000000000000000000000000000",
        ),
        concat!(
            "0000803f000040400000404000002040cdcc4c3ecdcccc3e9a99193f7331ef3d73316f3e1765b33e0000003f9a99193f",
            "3333333f0000000005000000010000000800000000000000cdcccc3dcdcc4c3e9a99993e020000000100000000000000",
            "cdcccc3dcdcc4c3e9a99993e030000000b000000200000007331ef3d73316f3e1765b33e030000000800000020000000",
            "7331ef3d73316f3e1765b33e0400000000000000200000007331ef3d73316f3e1765b33ea01f00006cfd7f3f20000000",
            "ffff0000796863bff178b3bea4e597be6415193b509bd63ea90b62bf26d758beab99453e843c40be2ffb9fbe9d696e3f",
            "50494e3f0000000000000000000000000000803f0000000000000000000000000000009bfffffebf0000000000000000",
            "0000000000000000000000000000000000e0e597fd3f0000000000123baafdbf00000000000000000000000000000050",
            "49cefe3f",
        ),
    ),
    ("mtw_200",
        concat!(
            "00609c44000200000000403f0000403f0100000001000000801f00007856341200000000ffff00000000803f00004040",
            "0000404000002040cdcc4c3ecdcccc3e9a99193fcdcccc3dcdcc4c3e9a99993e0000003f9a99193f3333333f01000000",
            "0000803f0000803f0000803f0800000000000080000000000000000000000000000000000000803f0700000000000000",
            "0000003f00000000000000000000803f0000000016fa1db3000080bf23dfcab2c60f2444a46a573f2ebd3bb341510a3f",
            "8f6d7d4441510abf00000000a46a573fe08b10430000000000000000000000000000803f16fa1db3000080bf23dfcab2",
            "c60f2444a46a573f2ebd3bb341510a3f8f6d7d4441510abf00000000a46a573fe08b1043000000000000000000000000",
            "0000803f0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
            "000000000000000000000000000000000000000000000000000000000000000000000000",
        ),
        concat!(
            "0000803f000040400000404000002040cdcc4c3ecdcccc3e9a99193f1c94f03ea375143f38a1303f0000003f9a99193f",
            "3333333f0100000005000000010000000800000000000000cdcccc3dcdcc4c3e9a99993e020000000100000000000000",
            "cdcccc3dcdcc4c3e9a99993e0300000008000000200000001c94f03ea375143f38a1303f030000000700000020000000",
            "1c94f03ea375143f38a1303f0400000000000000200000001c94f03ea375143f38a1303fa01f000000f87f3f20000000",
            "ffff000072fe09b4feff7fbffc6837b35d102444f00a5a3e40a11ab4e0187a3f4a6e7d44de187abfee4c8a33f80a5a3e",
            "5a8f10430000000000000000000000000000803f000000000000000000000000000000000080ffbf00000000002ebdbb",
            "e6bf00000000000000000000000000000000000000000000000000f204b5febf0000000000000000000000000000005a",
            "8f900640",
        ),
    ),
    ("ltw_400",
        concat!(
            "00a08c44000400008d970e3fff431a3f0100000001000000801f00007856341200000000ffff00000000803f00004040",
            "0000404000002040cdcc4c3ecdcccc3e9a99193fcdcccc3dcdcc4c3e9a99993e0000003f9a99193f3333333f00000000",
            "0000803f0000803f0000803f0b00000000000000000000000000000000000000000000000000803f0800000000000000",
            "0000003f00000000000000000000803f00000000000000009bff7fbf0000000040f365b0c84d713f0000000070c7aabe",
            "00d1403eb3c7aa3e00000000694d713f107e4c3f0000000000000000000000000000803f000000009bff7fbf00000000",
            "40f365b0c84d713f0000000070c7aabe00d1403eb3c7aa3e00000000694d713f107e4c3f000000000000000000000000",
            "0000803f0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
            "000000000000000000000000000000000000000000000000000000000000000000000000",
        ),
        concat!(
            "0000803f000040400000404000002040cdcc4c3ecdcccc3e9a99193f7331ef3d73316f3e1765b33e0000003f9a99193f",
            "3333333f0000000004000000010000000800000000000000cdcccc3dcdcc4c3e9a99993e020000000100000000000000",
            "cdcccc3dcdcc4c3e9a99993e030000000b000000200000007331ef3d73316f3e1765b33e030000000800000020000000",
            "7331ef3d73316f3e1765b33e000000000000000000000000000000000000000000000000a01f00006cfd7f3f20000000",
            "ffff00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
            "00000000000000000000000000000000000000000000000000000000000000000000009bfffffebf0000000000000000",
            "000000000000000c6dfbfb3f0000000000b48dc3fc3f0000000000681599f63f000000000000000000800000000000c0",
            "5bf1fe3f",
        ),
    ),
    ("mtw_400",
        concat!(
            "00609c44000400000000403f0000403f0100000001000000801f00007856341200000000ffff00000000803f00004040",
            "0000404000002040cdcc4c3ecdcccc3e9a99193fcdcccc3dcdcc4c3e9a99993e0000003f9a99193f3333333f01000000",
            "0000803f0000803f0000803f0800000000000080000000000000000000000000000000000000803f0700000000000000",
            "0000003f00000000000000000000803f0000000016fa1db3000080bf23dfcab2c60f2444a46a573f2ebd3bb341510a3f",
            "8f6d7d4441510abf00000000a46a573fe08b10430000000000000000000000000000803f16fa1db3000080bf23dfcab2",
            "c60f2444a46a573f2ebd3bb341510a3f8f6d7d4441510abf00000000a46a573fe08b1043000000000000000000000000",
            "0000803f0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
            "000000000000000000000000000000000000000000000000000000000000000000000000",
        ),
        concat!(
            "0000803f000040400000404000002040cdcc4c3ecdcccc3e9a99193f1c94f03ea375143f38a1303f0000003f9a99193f",
            "3333333f0100000004000000010000000800000000000000cdcccc3dcdcc4c3e9a99993e020000000100000000000000",
            "cdcccc3dcdcc4c3e9a99993e0300000008000000200000001c94f03ea375143f38a1303f030000000700000020000000",
            "1c94f03ea375143f38a1303f000000000000000000000000000000000000000000000000a01f000000f87f3f20000000",
            "ffff00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
            "0000000000000000000000000000000000000000000000000000000000000000000000000080ffbf00000000002ebdbb",
            "e6bf000000000025bcf3fd3f0000000000e83d84ff3f0000000000127b97f83f00000000009aade7cdbf0000000000e9",
            "63d7fe3f",
        ),
    ),
    ("parallel_sse",
        concat!(
            "00a08c44000100000000003f0000003f0100000001000000801f00007856341200000000ffff00000000803f00004040",
            "0000404000002040cdcc4c3ecdcccc3e9a99193fcdcccc3dcdcc4c3e9a99993e0000003f9a99193f3333333f00000000",
            "0000803f0000803f0000803f0b00000000000000000000000000000000000000000000000000803f0800000000000000",
            "0000003f00000000000000000000803f000000000000803f000000000000000000002041000000000000803f00000000",
            "0000a04100000000000000000000803f0000f0410000000000000000000000000000803f0000803f0000000000000000",
            "0000e0c00000000000000000000080bf00005041000000000000803f0000000000004040000000000000000000000000",
            "0000803f0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
            "000000000000000000000000000000000000000000000000000000000000000000000000",
        ),
        concat!(
            "0000803f000040400000404000002040cdcc4c3ecdcccc3e9a99193f7331ef3d73316f3e1765b33e0000003f9a99193f",
            "3333333f0000000005000000010000000800000000000000cdcccc3dcdcc4c3e9a99993e020000000100000000000000",
            "cdcccc3dcdcc4c3e9a99993e030000000b000000200000007331ef3d73316f3e1765b33e030000000800000020000000",
            "7331ef3d73316f3e1765b33e0400000000000000200000007331ef3d73316f3e1765b33e801f00000062ca2020000000",
            "ffff0000000000000000000000000000910920410000000000000000000000009109a0410000803f0000000000000000",
            "5a0ef0410000000000000000000000000000803f00000000000000000000000000000000000000000000000000000000",
            "000000000000000c6dfbfb3f0000000000b48dc3fc3f0000000000681599f63f00000000000000000000000000000000",
            "00000000",
        ),
    ),
    ("fallback_overflow",
        concat!(
            "00a08c44000100000000003f0000003f0100000001000000801f00007856341200000000ffff00000000803f00004040",
            "0000404000002040cdcc4c3ecdcccc3e9a99193fcdcccc3dcdcc4c3e9a99993e0000003f9a99193f3333333f00000000",
            "0000803f0000803f0000803f0b00000000000000000000000000000000000000000000000000803f0800000000000000",
            "0000003f00000000000000000000803f000000000000803f000000000000000000002041000000000000803f00000000",
            "0000a04100000000000000000000803f0000f0410000000000000000000000000000803f0000803fffff7f7f00000000",
            "0000e0c00000000000000000000080bf00005041000000000000803f0000000000004040000000000000000000000000",
            "0000803f0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
            "000000000000000000000000000000000000000000000000000000000000000000000000",
        ),
        concat!(
            "0000803f000040400000404000002040cdcc4c3ecdcccc3e9a99193f7331ef3d73316f3e1765b33e0000003f9a99193f",
            "3333333f0000000005000000010000000800000000000000cdcccc3dcdcc4c3e9a99993e020000000100000000000000",
            "cdcccc3dcdcc4c3e9a99993e030000000b000000200000007331ef3d73316f3e1765b33e030000000800000020000000",
            "7331ef3d73316f3e1765b33e0400000000000000210000007331ef3d73316f3e1765b33ea91f00000000c0ff21000000",
            "ffff0000ffff7f7f00000000000080bf91092041000000000000803f000000009109a0410000803f00000000ffff7f7f",
            "5a0ef0410000000000000000000000000000803f000000000000000000000000000000ffffff7e400000000000000000",
            "000000000000000c6dfbfb3f0000000000b48dc3fc3f000000000000000000000000000000000000000000000000005a",
            "0ef00340",
        ),
    ),
    ("nan_length_floor",
        concat!(
            "00a08c44000100000000003f0000003f0100000001000000801f00007856341200000000ffff00000000803f00004040",
            "0000404000002040cdcc4c3ecdcccc3e9a99193fcdcccc3dcdcc4c3e9a99993e0000003f9a99193f3333333f00000000",
            "0000803f0000803f0000803f0b00000000000000000000000000000000000000000000000000803f0800000000000000",
            "0000003f00000000000000000000803f000000000000803f000000000000000000002041000000000000803f00000000",
            "0000a04100000000000000000000803f0000f0410000000000000000000000000000803f0000803f4523c17f00000000",
            "0000e0c00000000000000000000080bf00005041000000000000803f0000000000004040000000000000000000000000",
            "0000803f0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
            "000000000000000000000000000000000000000000000000000000000000000000000000",
        ),
        concat!(
            "0000803f000040400000404000002040cdcc4c3ecdcccc3e9a99193f7331ef3d73316f3e1765b33e0000003f9a99193f",
            "3333333f0000000005000000010000000800000000000000cdcccc3dcdcc4c3e9a99993e020000000100000000000000",
            "cdcccc3dcdcc4c3e9a99993e030000000b000000200000007331ef3d73316f3e1765b33e030000000800000020000000",
            "7331ef3d73316f3e1765b33e0400000000000000200000007331ef3d73316f3e1765b33e811f00000062ca2020000000",
            "ffff00004523c17f000000004523c17f91092041000000004523c17f4523c17f9109a0410000803f4523c17f4523c17f",
            "5a0ef0410000000000000000000000000000803f0000000000000000000000000000004523c1ff7f0000000000000000",
            "000000000000000c6dfbfb3f0000000000b48dc3fc3f0000000000681599f63f00000000000000000000000000000045",
            "23c1ff7f",
        ),
    ),
    ("disabled",
        concat!(
            "00a08c44000200000000003f0000003f0100000000000000801f00007856341200000000ffff00000000803f00004040",
            "0000404000002040cdcc4c3ecdcccc3e9a99193fcdcccc3dcdcc4c3e9a99993e0000003f9a99193f3333333f00000000",
            "0000803f0000803f0000803f0b00000000000000000000000000000000000000000000000000803f0800000000000000",
            "0000003f00000000000000000000803f000000000000803f000000000000000000002041000000000000803f00000000",
            "0000a04100000000000000000000803f0000f0410000000000000000000000000000803f0000803f0000000000000000",
            "0000e0c00000000000000000000080bf00005041000000000000803f0000000000004040000000000000000000000000",
            "0000803f0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
            "000000000000000000000000000000000000000000000000000000000000000000000000",
        ),
        concat!(
            "0000803f000040400000404000002040cdcc4c3ecdcccc3e9a99193fcdcccc3dcdcc4c3e9a99993e0000003f9a99193f",
            "3333333f0000000002000000010000000800000000000000cdcccc3dcdcc4c3e9a99993e020000000000000000000000",
            "cdcccc3dcdcc4c3e9a99993e000000000000000000000000000000000000000000000000000000000000000000000000",
            "000000000000000000000000000000000000000000000000000000000000000000000000801f00007856341200000000",
            "ffff00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
            "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
            "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
            "00000000",
        ),
    ),
    ("no_receiver",
        concat!(
            "00a08c44000200000000003f0000003f0000000001000000801f00007856341200000000ffff00000000803f00004040",
            "0000404000002040cdcc4c3ecdcccc3e9a99193fcdcccc3dcdcc4c3e9a99993e0000003f9a99193f3333333f00000000",
            "0000803f0000803f0000803f0b00000000000000000000000000000000000000000000000000803f0800000000000000",
            "0000003f00000000000000000000803f000000000000803f000000000000000000002041000000000000803f00000000",
            "0000a04100000000000000000000803f0000f0410000000000000000000000000000803f0000803f0000000000000000",
            "0000e0c00000000000000000000080bf00005041000000000000803f0000000000004040000000000000000000000000",
            "0000803f0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
            "000000000000000000000000000000000000000000000000000000000000000000000000",
        ),
        concat!(
            "0000803f000040400000404000002040cdcc4c3ecdcccc3e9a99193fcdcccc3dcdcc4c3e9a99993e0000003f9a99193f",
            "3333333f0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
            "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
            "000000000000000000000000000000000000000000000000000000000000000000000000801f00007856341200000000",
            "ffff00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
            "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
            "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
            "00000000",
        ),
    ),
];

#[test]
fn two_refreshes_share_the_length_cell_and_preserve_the_source_error() {
    const ONE: u32 = 0x3f80_0000;
    let mut host = Host {
        clock: 0,
        clock_after_flags: None,
        clock_read_after: None,
        flags: 1,
        mode: 0x200,
        phase: [0x3f00_0000; 2],
        points: [17, 24].map(|node| CameraPoint {
            node,
            position: [0; 3],
            direction: [ONE, 0, 0],
        }),
        scale: [ONE; 3],
        matrices: [[0; 16]; 2],
        refresh: Some(|node, cell| match node {
            17 => {
                assert_eq!(*cell, 0x8000_0000);
                *cell = 0x3e80_0000;
                Ok(())
            }
            24 => {
                assert_eq!(*cell, 0x3e80_0000);
                *cell = 0x3f00_0000;
                Err(0x8b30)
            }
            _ => panic!("unexpected camera node {node}"),
        }),
        events: Vec::new(),
        published: [0xaaaa_aaaa; 16],
    };
    let mut state = motion(&[0; 14]);
    state.power = ONE;
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut cell = 0x8000_0000;
    let result = evaluate_camera_234c0(
        &mut state,
        Some(&mut host),
        PointArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
        },
        &mut cell,
    );
    assert_eq!(result, Err(CameraEvaluationError::Mesh(0x8b30)));
    assert_eq!(cell, 0x3f00_0000);
    assert_eq!(
        host.events.iter().map(|event| event[0]).collect::<Vec<_>>(),
        [1, 2, 3, 3]
    );
    assert_eq!(host.published, [0xaaaa_aaaa; 16]);
}

// Control.dll RVA 0x234c0 reads owner+0xe4 after the receiver flag getter.
// Its callback changes 5000 ms to 2000 ms while the camera is active.
#[test]
fn clock_is_read_after_the_receiver_gate() {
    use crate::control::camera_motion::camera_motion_update_23ab0;
    const ONE: u32 = 0x3f80_0000;
    const HALF: u32 = 0x3f00_0000;
    const POINTS: [CameraPoint; 2] = [
        CameraPoint {
            node: 11,
            position: [HALF, 0, 0],
            direction: [ONE, 0, 0],
        },
        CameraPoint {
            node: 8,
            position: [0; 3],
            direction: [ONE, ONE, 0],
        },
    ];
    const MESH: [[u32; 16]; 2] = [
        [
            ONE,
            0,
            0,
            0x4120_0000,
            0,
            ONE,
            0,
            0x41a0_0000,
            0,
            0,
            ONE,
            0x41f0_0000,
            0,
            0,
            0,
            ONE,
        ],
        [
            ONE,
            0,
            0,
            0xc0e0_0000,
            0,
            0,
            0xbf80_0000,
            0x4150_0000,
            0,
            ONE,
            0,
            0x4040_0000,
            0,
            0,
            0,
            ONE,
        ],
    ];
    const LATE_MATRIX: [u32; 16] = [
        ONE,
        0,
        0x3f7f_f800,
        0x4128_20c5,
        0,
        0xbf7f_f800,
        0,
        0x41a0_20c5,
        ONE,
        0,
        0xbf7f_f800,
        0x41f0_0000,
        0,
        0,
        0,
        ONE,
    ];
    for (flags, receiver, clock_after_flags) in [
        (1, true, None),
        (1, true, Some(0x44fa_0000)),
        (0x8000_0020, true, Some(0x44fa_0000)),
        (1, false, Some(0x44fa_0000)),
    ] {
        let mut host = Host {
            clock: 0x459c_4000,
            clock_after_flags,
            clock_read_after: None,
            flags,
            mode: 0x200,
            phase: [HALF; 2],
            points: POINTS,
            scale: [ONE; 3],
            matrices: MESH,
            refresh: None,
            events: Vec::new(),
            published: [0; 16],
        };
        let mut motion = CameraMotion {
            time_origin: 0,
            power: 0x4040_0000,
            frequency: 0x4040_0000,
            transition_seconds: 0x4020_0000,
            target: [0; 3],
            offset: [0; 3],
            previous: [0; 3],
            transitioning: 1,
        };
        let mut stack = X87Stack::EMPTY;
        let mut mxcsr = 0x1f80;
        let mut cell = 0x3e80_0000;
        camera_motion_update_23ab0(&mut motion, &mut stack, 0, [ONE, 0x4000_0000, 0]);
        evaluate_camera_234c0(
            &mut motion,
            if receiver { Some(&mut host) } else { None },
            PointArithmetic {
                stack: &mut stack,
                mxcsr: &mut mxcsr,
            },
            &mut cell,
        )
        .unwrap();
        let events: Vec<_> = host.events.iter().map(|event| event[0]).collect();
        if !receiver {
            assert!(events.is_empty() && host.clock_read_after.is_none());
            assert_eq!(motion.offset, [0; 3]);
        } else if flags & 1 == 0 {
            assert_eq!(events, [1, 2]);
            assert!(host.clock_read_after.is_none());
            assert_eq!(motion.offset, [0; 3]);
            assert_eq!(cell, 0x3e80_0000);
        } else {
            assert_eq!(events, [1, 2, 3, 3, 4]);
            assert_eq!(host.clock_read_after, Some(2));
            if clock_after_flags.is_some() {
                assert_eq!(motion.offset, [0x3ecc_cccd, 0x3f4c_cccd, 0]);
                assert_eq!(host.published, LATE_MATRIX);
            } else {
                assert_eq!(motion.offset, [ONE, 0x4000_0000, 0]);
                assert_eq!(host.published[3], 0x4128_24a3);
            }
            assert_eq!((stack.status, mxcsr, cell), (0x20, 0x1f80, 0x3f7f_f800));
        }
    }
}
