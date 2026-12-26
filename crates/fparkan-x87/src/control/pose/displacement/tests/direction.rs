use super::*;

const REQUEST: usize = 216;
const RESPONSE: usize = 116;

pub(super) fn evaluate_direction(request: &[u8]) -> [u8; RESPONSE] {
    assert_eq!(request.len(), REQUEST);
    let mut velocity = words(request, 16);
    let caps = words(request, 28);
    let lower = words(request, 40);
    let upper = words(request, 52);
    let matrix = words(request, 64);
    let mut stack = X87Stack {
        status: short(request, 132),
        tags: short(request, 134),
        st: std::array::from_fn(|i| request[136 + 10 * i..146 + 10 * i].try_into().unwrap()),
    };
    let direction = match word(request, 0) {
        0 => limit_direction_1160(lower, upper, velocity, &mut stack),
        1 => prepare_body_direction_14610(
            &mut velocity,
            caps,
            lower,
            upper,
            &matrix,
            word(request, 4) as u8,
            word(request, 8) as u8,
            word(request, 12) as u8,
            &mut stack,
        ),
        leaf => panic!("unknown direction leaf {leaf}"),
    };
    let mut result = Vec::with_capacity(RESPONSE);
    put_words(&mut result, &direction);
    put_words(&mut result, &velocity);
    put_words(&mut result, &[word(request, 128)]);
    for value in [0x007f, stack.status, stack.tags, 0] {
        result.extend_from_slice(&value.to_le_bytes());
    }
    result.extend_from_slice(stack.st.as_flattened());
    result.try_into().unwrap()
}

fn run_direction(packet: &mut [u8]) -> u32 {
    assert_eq!(packet.len(), REQUEST + RESPONSE);
    let response = evaluate_direction(&packet[..REQUEST]);
    packet[REQUEST..].copy_from_slice(&response);
    0
}

fn original_direction(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_POSE_DIRECTION_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-pose-direction.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Control.dll"));
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

fn fixed_direction(case: usize) -> Vec<u8> {
    let minus = 0xbf80_0000;
    let half = 0x3f00_0000;
    let quarter = 0x3e80_0000;
    let lower = [0xc040_0000; 3];
    let upper = [0x4040_0000; 3];
    let ordinary = [0x4080_0000, 0xc080_0000, ONE];
    let turn = [
        0,
        minus,
        0,
        ONE,
        ONE,
        0,
        0,
        0xc2c8_0000,
        0,
        0,
        ONE,
        ONE,
        0,
        0,
        0,
        ONE,
    ];
    let (leaf, bypass, owner, scene, velocity, lower, upper, occupied) = match case {
        0 => (0, 0, 0, 0, ordinary, lower, upper, false),
        1 => (
            0,
            0,
            0,
            0,
            [0x8000_0000, 0, 0x8000_0000],
            [0; 3],
            [0, 0x8000_0000, 0],
            false,
        ),
        2 => (
            0,
            0,
            0,
            0,
            [0x7f81_2345, 0x7fc4_4444, 0x7f80_0000],
            lower,
            upper,
            true,
        ),
        3 => (1, 0, 0, 0, ordinary, lower, upper, false),
        4 => (1, 1, 0, 0, ordinary, lower, upper, false),
        5 => (1, 0, 1, 1, ordinary, lower, upper, false),
        6 => (1, 0, 1, 0, ordinary, lower, upper, false),
        7 => (1, 0, 0, 1, ordinary, lower, upper, false),
        _ => panic!("unknown direction case"),
    };
    let mut packet = Vec::with_capacity(REQUEST + RESPONSE);
    put_words(&mut packet, &[leaf, bypass, owner, scene]);
    put_words(&mut packet, &velocity);
    put_words(&mut packet, &[quarter, half, ONE]);
    put_words(&mut packet, &lower);
    put_words(&mut packet, &upper);
    put_words(&mut packet, &turn);
    put_words(&mut packet, &[0x1f80]);
    let mut stack = X87Stack::EMPTY;
    if occupied {
        stack.status = 0x3820;
        stack.tags = 0x3fff;
        stack.st[0][7..].copy_from_slice(&[0x80, 0xff, 0x3f]);
    }
    packet.extend_from_slice(&stack.status.to_le_bytes());
    packet.extend_from_slice(&stack.tags.to_le_bytes());
    packet.extend_from_slice(stack.st.as_flattened());
    assert_eq!(packet.len(), REQUEST);
    packet.resize(REQUEST + RESPONSE, 0);
    packet
}

#[test]
fn direction_matches_native_vectors() {
    for (case, expected) in FIXED_RESPONSES.iter().enumerate() {
        let packet = fixed_direction(case);
        assert_eq!(
            evaluate_direction(&packet[..REQUEST]).as_slice(),
            unhex(expected),
            "case {case}"
        );
    }
}

#[test]
#[ignore = "requires the 32-bit control-pose-direction.exe and GOG DLLs"]
fn direction_generated_matches_original() {
    let flag = || prop_oneof![3 => Just(0_u8), 2 => Just(1_u8), 1 => any::<u8>()];
    let strategy = (
        (flag(), flag(), flag()),
        uniform3(word_strategy()),
        uniform3(word_strategy()),
        uniform3(word_strategy()),
        uniform3(word_strategy()),
        uniform16(word_strategy()),
        (any::<u16>(), any::<bool>(), any::<u16>(), any::<bool>()),
    );
    for (leaf, seed) in [(0, property::seed(0x1160)), (1, property::seed(0x14610))] {
        property::compare(
            if leaf == 0 {
                "Control.dll RVA 0x1160"
            } else {
                "Control.dll RVA 0x14610"
            },
            seed,
            1024,
            strategy.clone(),
            |(
                (bypass, owner, scene),
                velocity,
                caps,
                lower,
                upper,
                matrix,
                (status, occupied, csr, flush),
            )| {
                let mut packet = Vec::with_capacity(REQUEST + RESPONSE);
                put_words(
                    &mut packet,
                    &[leaf, u32::from(bypass), u32::from(owner), u32::from(scene)],
                );
                for vector in [velocity, caps, lower, upper] {
                    put_words(&mut packet, &vector);
                }
                put_words(&mut packet, &matrix);
                put_words(
                    &mut packet,
                    &[0x1f80 | u32::from(csr & 0x3f) | if flush { 0x8000 } else { 0 }],
                );
                let mut stack = X87Stack::EMPTY;
                if occupied {
                    stack.tags = 0x3fff;
                    stack.st[0][7..].copy_from_slice(&[0x80, 0xff, 0x3f]);
                }
                stack.status = (if occupied { 0x3800 } else { 0 }) | (status & 0x473f);
                packet.extend_from_slice(&stack.status.to_le_bytes());
                packet.extend_from_slice(&stack.tags.to_le_bytes());
                packet.extend_from_slice(stack.st.as_flattened());
                assert_eq!(packet.len(), REQUEST);
                packet.resize(REQUEST + RESPONSE, 0);
                packet
            },
            original_direction,
            run_direction,
        );
    }
}

// Full native responses for the fixed vectors above.
const FIXED_RESPONSES: [&str; 8] = [
    // leaf-minmax
    concat!(
        "00004040000040c00000803f00008040000080c00000803f801f00007f000001",
        "ffff000000000000000000000000000000000000000000000000000000000000",
        "0000000000000000000000000000000000000000000000000000000000c00040",
        "00000000000000c000c00000000000000080ff3f",
    ),
    // leaf-signed-zero
    concat!(
        "000000800000000000000080000000800000000000000080801f00007f000040",
        "ffff000000000000000000000000000000000000000000000000000000000000",
        "0000000000000000000000000000000000000000000000000000000000000080",
        "0000000000000000000000000000000000000080",
    ),
    // leaf-unordered
    concat!(
        "0000404000004040000040404523817f4444c47f0000807f801f00007f00217d",
        "ff3f00000000000000000080ff3f000000000000000000000000000000000000",
        "0000000000000000000000000000000000000000000000000000000000c00040",
        "00000000000000c0004000000000000000c00040",
    ),
    // profile-symmetric
    concat!(
        "0000003f0000803e0000803f0000803e000000bf0000803f801f00007f000000",
        "ffff0000000000000000000000000000000000000080fe3f0000000000000000",
        "00800000000000000080fd3f0000000000000080ff3f0000000000000080fd3f",
        "000000000000000000800000000000000080ff3f",
    ),
    // profile-bypass
    concat!(
        "00004040000040400000803f00008040000080c00000803f801f00007f000001",
        "ffff00000000000000000000000000000000000000c000400000000000000000",
        "008000000000000000c000400000000000000080ff3f00000000000000c00040",
        "000000000000000000800000000000000080ff3f",
    ),
    // driver-bypass
    concat!(
        "00008040000080400000803f00008040000080c00000803f801f00007f000000",
        "ffff000000000000000000000000000000000000008001400000000000000000",
        "0080000000000000008001400000000000000080ff3f00000000000000800140",
        "000000000000000000800000000000000080ff3f",
    ),
    // driver-owner-only
    concat!(
        "0000003f0000803e0000803f0000803e000000bf0000803f801f00007f000000",
        "ffff0000000000000000000000000000000000000080fe3f0000000000000000",
        "00800000000000000080fd3f0000000000000080ff3f0000000000000080fd3f",
        "000000000000000000800000000000000080ff3f",
    ),
    // driver-scene-only
    concat!(
        "0000003f0000803e0000803f0000803e000000bf0000803f801f00007f000000",
        "ffff0000000000000000000000000000000000000080fe3f0000000000000000",
        "00800000000000000080fd3f0000000000000080ff3f0000000000000080fd3f",
        "000000000000000000800000000000000080ff3f",
    ),
];
