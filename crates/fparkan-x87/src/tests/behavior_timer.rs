use crate::{
    behavior::{embedded_timer_due, Timer, TimerOwner},
    oracle::compare_abi,
};

// GOG Behavior.dll SHA-256 ddfbdbde07832358fe6e35e01c8dba9b58e7313789498b6049ed51d4ed9baf99.
const CONFIGURE: u32 = 0x4c4c0;
const START: u32 = 0x4c500;
const RESET: u32 = 0x4c540;
const DUE: u32 = 0x4c550;
const EMBEDDED: u32 = 0x2ccb0;
const METHODS: [u32; 5] = [CONFIGURE, START, RESET, DUE, EMBEDDED];
const SCRATCH_RVA: u32 = 0x5d0e0;

const INCOMING_EAX: u32 = 0xdeca_fbad;
const SCRATCH: [u32; 2] = [0x5555_5555, 0x6666_6666];
const STATUS_MARKER: u32 = 0xa5a5_5a5a;
const STATUS_OFFSET: usize = 32;

type Packet = [u8; 36];

// Arguments, then captured intervals, scratch words, status, and EAX.
#[rustfmt::skip]
const CONFIGURE_VECTORS: [[u32; 7]; 14] = [
    [0, 0, 0, 0, 0, 0, 0],
    [0x3e4c_cccd, 0x3dcc_cccd, 0x0001_0003, 0x0064, 0, 0x0020, 1],
    [0x41a0_0000, 0x4120_0000, 0x009c_0138, 0x2710, 0, 0, 0x009c],
    [0x4270_0000, 0x42f0_0000, 0x0753_03a9, 0x0001_d4c0, 0, 0, 0x0753],
    [0x4080_0000, 0x4040_0000, 0x002e_003e, 0x0bb8, 0, 0, 0x002e],
    [0xbd83_126f, 0xbd85_1eb8, 0xfffe_ffff, 0xffff_ffbf, 0xffff_ffff, 0x0020, 0x03ff_fffe],
    [0x3d82_0c4a, 0x3d80_0000, 1, 0x003e, 0, 0x0020, 0],
    [0x4583_126f, 0x4a83_1270, 0x0008_0000, 0x0200, 1, 0x0020, 0x0008],
    [0x3e02_8f5c, 0x3e02_8cbd, 0x0001_0002, 0x007f, 0, 0x0020, 1],
    [0x3f00_0000, 0xba03_126f, 0x0007, 0, 0, 0x0020, 0],
    [1, 0x8000_0001, 0, 0, 0, 0x0022, 0],
    [0x7f80_0001, 0x7f80_0000, 0, 0, 0x8000_0000, 1, 0],
    [0x7f7f_ffff, 0xff7f_ffff, 0, 0, 0x8000_0000, 0x0021, 0],
    [0x3d82_0c49, 0x3d82_0c4a, 0x0001_0000, 0x0040, 0, 0x0220, 1],
];

// Inputs are deadline, packed intervals, RNG state, and now. Both captured
// results record EAX, the new deadline, and the new RNG state.
type ClockVector = ([u32; 4], [u32; 3], [u32; 3]);
const CLOCK_VECTORS: [ClockVector; 15] = [
    (
        [0, 0x0001_0003, 1, 0x05a7_2bf0],
        [0x000a, 0x05a7_2cba, 0x0029_e2c0],
        [1, 0x05a7_2cba, 0x0029_e2c0],
    ),
    (
        [0, 0x0001_0003, 0x0029_e2c0, 0x05a7_2bf0],
        [0x0008, 0x05a7_2cb8, 0xc823_f683],
        [1, 0x05a7_2cb8, 0xc823_f683],
    ),
    (
        [0, 0x0001_0001, 1, 0],
        [0x000a, 0x004a, 0x0029_e2c0],
        [1, 0x004a, 0x0029_e2c0],
    ),
    (
        [0x00ae, 0x0001_0001, 0x0029_e2c0, 0x00ad],
        [0x0008, 0x00f5, 0xc823_f683],
        [0, 0x00ae, 0x0029_e2c0],
    ),
    (
        [0x00ae, 0x0001_0001, 0x0029_e2c0, 0x00ae],
        [0x0008, 0x00f6, 0xc823_f683],
        [0, 0x00ae, 0x0029_e2c0],
    ),
    (
        [0x00ae, 0x0001_0001, 0x0029_e2c0, 0x00af],
        [0x0008, 0x00f7, 0xc823_f683],
        [1, 0x00f7, 0xc823_f683],
    ),
    (
        [0xffff_ffff, 0xffff_ffff, 0x017c, 0],
        [0x003f_bfc0, 0x007f_bf80, 0x04ff_8a4f],
        [0, 0xffff_ffff, 0x017c],
    ),
    (
        [0xffff_fffe, 0xffff_ffff, 0x017c, 0xffff_ffff],
        [0x003f_bfc0, 0x007f_bf7f, 0x04ff_8a4f],
        [1, 0x007f_bf7f, 0x04ff_8a4f],
    ),
    (
        [0x7fff_ffff, 0x8000_8000, 0xf342_ecd1, 0x8000_0000],
        [0x0017_0000, 0x8037_0000, 0xb3b8_5c50],
        [1, 0x8037_0000, 0xb3b8_5c50],
    ),
    (
        [0x8000_0000, 0, 0xc5f4_cb51, 0x7fff_ffff],
        [0, 0x7fff_ffff, 0x163c_c0d0],
        [0, 0x8000_0000, 0xc5f4_cb51],
    ),
    (
        [0, 0, 1, 0x002a],
        [0, 0x002a, 0x0029_e2c0],
        [1, 0x002a, 0x0029_e2c0],
    ),
    (
        [0x1234, 0x0001_0003, 1, 0xffff_ff36],
        [0x000a, 0, 0x0029_e2c0],
        [1, 0, 0x0029_e2c0],
    ),
    (
        [1, 0x0753_03a9, 0xdead_beef, 0x7fff_ffff],
        [0x0001_26cc, 0x8002_110b, 0xc7a1_ddf6],
        [1, 0x8002_110b, 0xc7a1_ddf6],
    ),
    // Both distributor starts at Behavior.dll 0x1add7 before AutoDemo tick 1.
    (
        [0, 0x0001_0003, 0x4678_a270, 0x0666_659b],
        [12, 0x0666_6667, 0x1f32_7773],
        [1, 0x0666_6667, 0x1f32_7773],
    ),
    (
        [0, 0x0001_0003, 0x1f32_7773, 0x0666_659b],
        [40, 0x0666_6683, 0x70a2_c46a],
        [1, 0x0666_6683, 0x70a2_c46a],
    ),
];

// The reset call used these same clock inputs.
const RESET_VECTORS: [usize; 3] = [0, 1, 6];

struct Case {
    input: Packet,
    eax: u32,
    output: Packet,
}

impl Case {
    fn new(input: [u32; 9], state: [u32; 5], status: u32, eax: u32) -> Self {
        let mut output = input;
        output[..5].copy_from_slice(&state);
        output[8] = (input[8] & 0xffff_0000) | status;
        Self {
            input: encode(input),
            eax,
            output: encode(output),
        }
    }
}

fn encode(words: [u32; 9]) -> Packet {
    let mut packet = [0; 36];
    for (bytes, word) in packet.chunks_exact_mut(4).zip(words) {
        bytes.copy_from_slice(&word.to_le_bytes());
    }
    packet
}

fn cases(rva: u32) -> Vec<Case> {
    let [scratch_low, scratch_high] = SCRATCH;
    if rva == CONFIGURE {
        return CONFIGURE_VECTORS
            .map(|[arg0, arg1, intervals, low, high, status, eax]| {
                let rng = 0x1357_2468;
                let input = [
                    0x789a_bcde,
                    0xfedc_ba98,
                    rng,
                    scratch_low,
                    scratch_high,
                    arg0,
                    arg1,
                    INCOMING_EAX,
                    STATUS_MARKER,
                ];
                Case::new(input, [0, intervals, rng, low, high], status, eax)
            })
            .into();
    }

    let clock_case = |index: usize| {
        let ([deadline, intervals, rng, now], start, due) = CLOCK_VECTORS[index];
        let input = [
            deadline,
            intervals,
            rng,
            scratch_low,
            scratch_high,
            now,
            0x1122_3344,
            INCOMING_EAX,
            STATUS_MARKER,
        ];
        let [eax, deadline, rng] = match rva {
            START => start,
            RESET => [0xdeca_fbad, 0, rng],
            DUE | EMBEDDED => due,
            _ => unreachable!("unexpected timer RVA {rva:#x}"),
        };
        Case::new(
            input,
            [deadline, intervals, rng, scratch_low, scratch_high],
            0,
            eax,
        )
    };
    if rva == RESET {
        RESET_VECTORS.into_iter().map(clock_case).collect()
    } else {
        (0..CLOCK_VECTORS.len()).map(clock_case).collect()
    }
}

fn packet(rva: u32, payload: Packet) -> Vec<u8> {
    let mut bytes = Vec::new();
    if rva == EMBEDDED {
        for index in 0..22 {
            bytes.extend((0xa500_0000u32 + index).to_le_bytes());
        }
    }
    bytes.extend(payload);
    bytes
}

fn apply(rva: u32, bytes: &mut [u8]) -> u32 {
    let (prefix, bytes) = bytes.split_at_mut(if rva == EMBEDDED { 0x58 } else { 0 });
    let [deadline_ms, intervals, mut rng, _, _, arg0, arg1, incoming_eax, _] =
        std::array::from_fn(|i| u32::from_le_bytes(bytes[i * 4..][..4].try_into().unwrap()));
    let mut timer = Timer {
        deadline_ms,
        base: intervals as u16,
        jitter: (intervals >> 16) as u16,
    };
    let mut scratch = i64::from_le_bytes(bytes[12..20].try_into().unwrap());
    let (eax, status) = match rva {
        CONFIGURE => timer.configure([arg0, arg1], &mut scratch),
        START => (timer.start(arg0, &mut rng), 0),
        RESET => (timer.reset(incoming_eax), 0),
        DUE => (u32::from(timer.due(arg0, &mut rng)), 0),
        EMBEDDED => {
            assert_eq!(std::mem::offset_of!(TimerOwner, timer), 0x58);
            let mut owner = TimerOwner {
                prefix: prefix[..].try_into().unwrap(),
                timer,
            };
            let result = embedded_timer_due(&mut owner, arg0, &mut rng);
            prefix.copy_from_slice(&owner.prefix);
            timer = owner.timer;
            (u32::from(result), 0)
        }
        _ => unreachable!("unexpected timer RVA {rva:#x}"),
    };
    bytes[..4].copy_from_slice(&timer.deadline_ms.to_le_bytes());
    bytes[4..6].copy_from_slice(&timer.base.to_le_bytes());
    bytes[6..8].copy_from_slice(&timer.jitter.to_le_bytes());
    bytes[8..12].copy_from_slice(&rng.to_le_bytes());
    bytes[12..20].copy_from_slice(&scratch.to_le_bytes());
    bytes[STATUS_OFFSET..STATUS_OFFSET + 2].copy_from_slice(&status.to_le_bytes());
    eax
}

#[test]
fn timer_calls_match_captured_results() {
    for rva in METHODS {
        for (index, case) in cases(rva).into_iter().enumerate() {
            let mut actual = packet(rva, case.input);
            let expected = packet(rva, case.output);
            let eax = apply(rva, &mut actual);
            let context = || format!("Behavior.dll RVA {rva:#x}, vector {index}");
            assert_eq!(eax, case.eax, "{}, EAX", context());
            if let Some(offset) = actual.iter().zip(&expected).position(|(a, b)| a != b) {
                assert_eq!(
                    actual[offset],
                    expected[offset],
                    "{}, packet byte {offset:#x}",
                    context(),
                );
            }
        }
    }
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn timer_calls_match_original() {
    for rva in METHODS {
        let inputs: Vec<_> = cases(rva)
            .into_iter()
            .map(|case| packet(rva, case.input))
            .collect();
        compare_abi(
            "Behavior.dll",
            rva,
            SCRATCH_RVA,
            "btimer",
            &inputs,
            |bytes| apply(rva, bytes),
        );
    }
}
