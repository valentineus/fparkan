use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::path::PathBuf;
use std::process::Command;

const ROOT: u32 = 0x100000;
const SCENE: u32 = 0x200000;
const PHYSICS: u32 = 0x300000;
const OWNER: u32 = 0x400000;
const SOURCE: u32 = 0x500000;
const SCENE_MATRIX: u32 = 0x600000;
const MATRIX11: u32 = 0x610000;
const MATRIX12: u32 = 0x620000;
const VELOCITY: u32 = 0x630000;
const TIME: u32 = 0x640000;
const LINK: u32 = 0x700000;
const POSE: u32 = 0x710000;
const STATUS: u32 = 0x720000;
const TARGET: u32 = 0x730000;
const STATE: std::ops::Range<usize> = 6..85;
const ROOT_WORDS: std::ops::Range<usize> = 85..480;
const SOURCE_WORDS: std::ops::Range<usize> = 480..486;
const SCENE_WORDS: std::ops::Range<usize> = 486..498;
const MATRIX11_WORDS: std::ops::Range<usize> = 498..510;
const MATRIX12_WORDS: std::ops::Range<usize> = 510..522;
const VELOCITY_WORDS: std::ops::Range<usize> = 522..525;
const TIME_WORD: usize = 525;
const POSITION: std::ops::Range<usize> = 526..529;
const STACK: std::ops::Range<usize> = 529..551;
const MXCSR: usize = 551;
const CELL: usize = 552;
const ERRNO: usize = 553;
const COUNT: usize = 554;
const EVENTS: usize = 555;
const WORDS: usize = 811;

struct Host<'a> {
    packet: &'a mut [u32; WORDS],
}

impl Host<'_> {
    fn record(&mut self, kind: u32, args: &[u32]) {
        let n = self.packet[COUNT] as usize;
        assert!(n < 32 && args.len() <= 7);
        let event = &mut self.packet[EVENTS + n * 8..EVENTS + (n + 1) * 8];
        event[0] = kind;
        event[1..1 + args.len()].copy_from_slice(args);
        self.packet[COUNT] += 1;
    }
    fn index(&self, address: u32, offset: u32) -> Option<usize> {
        let address = address.wrapping_add(offset);
        if address & 3 != 0 {
            return None;
        }
        for (base, range) in [
            (ROOT, ROOT_WORDS),
            (SOURCE, SOURCE_WORDS),
            (SCENE_MATRIX, SCENE_WORDS),
            (MATRIX11, MATRIX11_WORDS),
            (MATRIX12, MATRIX12_WORDS),
            (VELOCITY, VELOCITY_WORDS),
        ] {
            let delta = address.wrapping_sub(base) as usize;
            if delta / 4 < range.len() {
                return Some(range.start + delta / 4);
            }
        }
        (address == TIME).then_some(TIME_WORD)
    }
}

impl MotionHost for Host<'_> {
    type Error = &'static str;
    fn read_word(&mut self, address: u32, offset: u32) -> Result<u32, Self::Error> {
        self.index(address, offset)
            .map(|i| self.packet[i])
            .ok_or("invalid read")
    }
    fn write_word(&mut self, address: u32, offset: u32, value: u32) -> Result<(), Self::Error> {
        let i = self.index(address, offset).ok_or("invalid write")?;
        if !ROOT_WORDS.contains(&i) {
            return Err("write outside root");
        }
        self.packet[i] = value;
        Ok(())
    }
    fn query(
        &mut self,
        object: u32,
        iid: u32,
        _: &mut MotionFp<'_>,
    ) -> Result<Option<u32>, Self::Error> {
        self.record(1, &[object, iid]);
        let flags = self.packet[0];
        Ok(match (object, iid) {
            (SCENE, 0x0a) if flags & 1 != 0 => Some(POSE),
            (LINK, 0x10) if flags & 4 != 0 => Some(STATUS),
            (LINK, 0x303) if flags & 16 != 0 => Some(TARGET),
            (SCENE, 0x0a) | (LINK, 0x10) | (LINK, 0x303) => None,
            _ => return Err("unexpected query"),
        })
    }
    fn matrix(&mut self, object: u32, kind: u32, _: &mut MotionFp<'_>) -> Result<u32, Self::Error> {
        if object != POSE {
            return Err("invalid pose");
        }
        self.record(2, &[kind]);
        match kind {
            0x11 => Ok(MATRIX11),
            0x12 => Ok(MATRIX12),
            _ => Err("invalid matrix kind"),
        }
    }
    fn scene_sample(
        &mut self,
        scene: u32,
        kind: u32,
        _: &mut MotionFp<'_>,
    ) -> Result<u32, Self::Error> {
        if scene != SCENE || kind != 2 {
            return Err("invalid scene sample");
        }
        self.record(3, &[kind]);
        Ok(SCENE_MATRIX)
    }
    fn fast_transform(
        &mut self,
        vector: &mut [u32; 3],
        _: &mut MotionFp<'_>,
    ) -> Result<(), Self::Error> {
        self.record(4, vector);
        if self.packet[0] & 128 != 0 {
            vector[0] ^= 0x8000_0000;
        }
        Ok(())
    }
    fn physics_sample(
        &mut self,
        physics: u32,
        kind: u32,
        _: &mut MotionFp<'_>,
    ) -> Result<u32, Self::Error> {
        if physics != PHYSICS {
            return Err("invalid physics");
        }
        self.record(5, &[kind]);
        match kind {
            0x27 => Ok(VELOCITY),
            0x65 => Ok(TIME),
            _ => Err("invalid physics kind"),
        }
    }
    fn owner_value(&mut self, owner: u32, _: &mut MotionFp<'_>) -> Result<u32, Self::Error> {
        if owner != OWNER {
            return Err("invalid owner");
        }
        self.record(6, &[]);
        Ok(self.packet[2])
    }
    fn scene_link(&mut self, scene: u32, _: &mut MotionFp<'_>) -> Result<Option<u32>, Self::Error> {
        if scene != SCENE {
            return Err("invalid scene");
        }
        self.record(7, &[]);
        Ok((self.packet[0] & 2 != 0).then_some(LINK))
    }
    fn scene_target(&mut self, scene: u32, _: &mut MotionFp<'_>) -> Result<u32, Self::Error> {
        if scene != SCENE {
            return Err("invalid scene");
        }
        self.record(9, &[]);
        Ok(self.packet[4])
    }
    fn interface_status(
        &mut self,
        interface: u32,
        _: &mut MotionFp<'_>,
    ) -> Result<u32, Self::Error> {
        if interface != STATUS {
            return Err("invalid status interface");
        }
        self.record(8, &[]);
        Ok(self.packet[3])
    }
    fn interface_value(
        &mut self,
        interface: u32,
        position: &mut [u32; 3],
        target: u32,
        _: &mut MotionFp<'_>,
    ) -> Result<u32, Self::Error> {
        if interface != TARGET {
            return Err("invalid target interface");
        }
        self.record(10, &[target, position[0], position[1], position[2]]);
        if self.packet[0] & 32 != 0 {
            position.copy_from_slice(&self.packet[POSITION]);
        }
        Ok(self.packet[5])
    }
    fn transition(
        &mut self,
        state: &mut [u32; 79],
        _: &mut MotionFp<'_>,
    ) -> Result<(), Self::Error> {
        self.record(11, &[0, 1]);
        if self.packet[0] & 64 != 0 {
            state[0x30 / 4] = 0;
        }
        Ok(())
    }
    fn command(
        &mut self,
        physics: u32,
        slot: u32,
        command: &mut [u32; 3],
        _: &mut MotionFp<'_>,
    ) -> Result<(), Self::Error> {
        if physics != PHYSICS || !matches!(slot, 0x10 | 0x14) {
            return Err("invalid command");
        }
        self.record(12, &[slot, command[0], command[1], command[2]]);
        Ok(())
    }
}

fn run(packet: &mut [u32; WORDS]) {
    let mut state: [u32; 79] = packet[STATE].try_into().unwrap();
    let mut stack = X87Stack::EMPTY;
    stack.status = packet[STACK.start] as u16;
    stack.tags = packet[STACK.start + 1] as u16;
    for (byte, word) in stack.st.iter_mut().flatten().zip(
        packet[STACK.start + 2..STACK.end]
            .iter()
            .flat_map(|v| v.to_le_bytes()),
    ) {
        *byte = word;
    }
    let mut mxcsr = packet[MXCSR];
    let mut cell = packet[CELL];
    let mut errno = packet[ERRNO];
    packet[COUNT] = 0;
    packet[EVENTS..].fill(0);
    let argument = packet[1];
    move_1fc00(
        &mut state,
        argument,
        &mut Host { packet },
        &mut MotionFp {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
            normalize_cell: &mut cell,
            errno: &mut errno,
        },
    )
    .unwrap();
    packet[STATE].copy_from_slice(&state);
    packet[STACK.start] = u32::from(stack.status);
    packet[STACK.start + 1] = u32::from(stack.tags);
    for (word, bytes) in packet[STACK.start + 2..STACK.end]
        .iter_mut()
        .zip(stack.st.as_flattened().chunks_exact(4))
    {
        *word = u32::from_le_bytes(bytes.try_into().unwrap());
    }
    packet[MXCSR] = mxcsr;
    packet[CELL] = cell;
    packet[ERRNO] = errno;
}

fn run_bytes(input: &mut [u8]) -> u32 {
    let mut packet = [0; WORDS];
    for (word, bytes) in packet.iter_mut().zip(input.chunks_exact(4)) {
        *word = u32::from_le_bytes(bytes.try_into().unwrap());
    }
    run(&mut packet);
    for (bytes, word) in input.chunks_exact_mut(4).zip(packet) {
        bytes.copy_from_slice(&word.to_le_bytes());
    }
    0
}

fn float_word() -> impl Strategy<Value = u32> {
    prop_oneof![
        6 => (-800_i16..=800).prop_map(|v| (f32::from(v) / 8.0).to_bits()),
        2 => prop::sample::select(vec![0, 0x8000_0000, 1, 0x0080_0000, 0x3f80_0000, 0xbf80_0000, 0x7f80_0000, 0xff80_0000, 0x7fc0_1234, 0xff80_1234]),
        1 => any::<u32>(),
    ]
}

fn generated(flags: u32, mode: u32, count: u32, seed: u32, floats: [u32; 32]) -> Vec<u8> {
    let mut p = [0; WORDS];
    p[0] = flags;
    p[1] = seed;
    p[2] = seed.rotate_left(7);
    p[3] = (seed & 0x7fff_ffff) | if flags & 8 != 0 { 0x8000_0000 } else { 0 };
    p[4] = seed.rotate_left(13);
    p[5] = !seed;
    let mut random = seed;
    for v in &mut p[STATE.start..POSITION.end] {
        random ^= random << 13;
        random ^= random >> 17;
        random ^= random << 5;
        *v = random;
    }
    p[STATE.start + 0x24 / 4] = ROOT;
    p[STATE.start + 0x38 / 4] = SOURCE;
    p[STATE.start + 0x28 / 4] = mode;
    p[STATE.start + 0x30 / 4] = count;
    p[ROOT_WORDS.start + 0x5c / 4] = SCENE;
    p[ROOT_WORDS.start + 0x64 / 4] = PHYSICS;
    p[ROOT_WORDS.start + 0x34 / 4] = OWNER;
    p[SOURCE_WORDS].copy_from_slice(&floats[0..6]);
    p[SCENE_WORDS].copy_from_slice(&floats[6..18]);
    p[MATRIX11_WORDS].copy_from_slice(&floats[18..30]);
    for (i, w) in p[MATRIX12_WORDS].iter_mut().enumerate() {
        *w = floats[(i + 4) % 32];
    }
    p[VELOCITY_WORDS].copy_from_slice(&floats[25..28]);
    p[TIME_WORD] = floats[28];
    p[POSITION].copy_from_slice(&floats[29..32]);
    p[STACK.start] = if flags & 256 != 0 { 0x3820 } else { 0 };
    p[STACK.start + 1] = if flags & 256 != 0 { 0x3fff } else { 0xffff };
    if flags & 256 != 0 {
        p[STACK.start + 3] = 0x8000_0000;
        p[STACK.start + 4] = 0x3fff;
    }
    p[MXCSR] = if flags & 512 != 0 { 0x9f80 } else { 0x1f80 };
    p[CELL] = seed ^ 0x7654_3210;
    p[ERRNO] = 0x1234_5678;
    p.into_iter().flat_map(u32::to_le_bytes).collect()
}

#[test]
fn step_stop_preserves_state_and_call_order() {
    let bytes = generated(0, 0, 0, 123, [0; 32]);
    let mut packet: [u32; WORDS] =
        std::array::from_fn(|i| u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap()));
    run(&mut packet);
    let n = packet[COUNT] as usize;
    let kinds: Vec<_> = (0..n)
        .map(|i| (packet[EVENTS + 8 * i], packet[EVENTS + 8 * i + 1]))
        .collect();
    assert_eq!(
        kinds,
        [
            (1, SCENE),
            (1, SCENE),
            (3, 2),
            (4, 0),
            (5, 0x27),
            (6, 0),
            (7, 0),
            (5, 0x65),
            (12, 0x14),
            (12, 0x10)
        ]
    );
    assert_eq!(packet[STATE.start + 0x28 / 4], 0);
}

#[test]
#[ignore = "requires the SHA-checked GOG Behavior/Ngi32 DLLs and the x86 motion-step fixture"]
fn original_step() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let exe = std::env::var_os("FPARKAN_BEHAVIOR_STEP_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("target/oracle/behavior-motion/step.exe"));
    let behavior = std::env::var_os("FPARKAN_BEHAVIOR_DLL")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("target/shadow-probe/Parkan - Iron Strategy/Behavior.dll"));
    let ngi = std::env::var_os("FPARKAN_NGI32_DLL")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("target/shadow-probe/Parkan - Iron Strategy/Ngi32.dll"));
    let strategy = (
        0u32..1024,
        0u32..4,
        prop::sample::select(vec![0, 1, 2, u32::MAX]),
        any::<u32>(),
        prop::array::uniform32(float_word()),
    );
    property::compare(
        "Behavior.dll RVA 0x1fc00",
        property::seed(0x1fc00),
        1024,
        strategy,
        |(flags, mode, count, seed, floats)| generated(flags, mode, count, seed, floats),
        |inputs| {
            let mut command = Command::new(&exe);
            command.arg(&behavior).arg(&ngi);
            oracle::standalone_results(command, WORDS * 4, WORDS * 4, inputs)
        },
        run_bytes,
    );
}

// Fixed native responses for the two reduced 0x1f950 branch failures.
// Behavior.dll SHA-256 ddfbdbde07832358fe6e35e01c8dba9b58e7313789498b6049ed51d4ed9baf99.
#[test]
fn native_step_regressions() {
    let cases: &[(u32, u32, u32, u32, [u32; 32], &[(usize, u32)])] = &[
        (
            384,
            0,
            1,
            1074614187,
            [
                0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
                0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x3e000000, 0x00000000, 0x3e000000,
                0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000001, 0x42258000,
                0x7fc01234, 0x42b64000, 0x42318000, 0x42944000, 0xc1340000, 0x42c7c000, 0x41b40000,
                0x6f48824d, 0xc2b88000, 0x42498000, 0x00000000,
            ],
            &[
                (16, 0x00000001),
                (22, 0x00000000),
                (23, 0x00000000),
                (24, 0x00000000),
                (25, 0x00000000),
                (26, 0x00000000),
                (27, 0x00000000),
                (28, 0x00000000),
                (29, 0x00000000),
                (30, 0x00000000),
                (31, 0x00000000),
                (32, 0x00000000),
                (33, 0x00000000),
                (34, 0x00000000),
                (35, 0x00000000),
                (36, 0x00000000),
                (37, 0x40200000),
                (38, 0x3f800000),
                (39, 0xf3db813f),
                (40, 0xfc7838e1),
                (41, 0x72ab8176),
                (42, 0x522d46b4),
                (44, 0x00000000),
                (45, 0x3fc90ff1),
                (46, 0x7189345f),
                (47, 0x72ab8176),
                (49, 0x724dce8e),
                (50, 0x72ab8176),
                (51, 0x00000000),
                (52, 0xf3db813f),
                (54, 0x3f20d98e),
                (55, 0x3fc90ff1),
                (56, 0x00000000),
                (57, 0xf3db813f),
                (59, 0x00000000),
                (60, 0xf35b813f),
                (61, 0x00000000),
                (62, 0x522d46b4),
                (63, 0xf3db813f),
                (64, 0x157ab07e),
                (65, 0x400d4fab),
                (66, 0x00000000),
                (67, 0x3e000000),
                (68, 0x00000000),
                (69, 0xc1340000),
                (70, 0x42c7c000),
                (71, 0x41b40000),
                (72, 0x80000000),
                (73, 0x3e000000),
                (74, 0x00000000),
                (75, 0x06a7d5a0),
                (76, 0xffffffff),
                (77, 0xffffffff),
                (78, 0xffffffff),
                (79, 0xffffffff),
                (80, 0x00000000),
                (81, 0x00000000),
                (82, 0x00000000),
                (83, 0xab280000),
                (84, 0x6a4d523b),
                (529, 0x00003935),
                (542, 0xfff00000),
                (543, 0x00003ffe),
                (545, 0x80000000),
                (547, 0xf838e100),
                (548, 0x0000c078),
                (549, 0xe5000000),
                (550, 0x3f44bb18),
                (552, 0x40fff800),
                (554, 0x0000000b),
                (555, 0x00000001),
                (556, 0x00200000),
                (557, 0x0000000a),
                (563, 0x00000001),
                (564, 0x00200000),
                (565, 0x0000000a),
                (571, 0x00000003),
                (572, 0x00000002),
                (579, 0x00000004),
                (581, 0x3e000000),
                (587, 0x00000005),
                (588, 0x00000027),
                (595, 0x00000006),
                (603, 0x00000007),
                (611, 0x00000005),
                (612, 0x00000065),
                (619, 0x0000000b),
                (621, 0x00000001),
                (627, 0x0000000c),
                (628, 0x00000014),
                (630, 0xf3db813f),
                (635, 0x0000000c),
                (636, 0x00000010),
            ],
        ),
        (
            428,
            0,
            1,
            649374376,
            [
                0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x3e000000, 0x00000000,
                0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
                0xc16c0000, 0x427b8000, 0xc2c44000, 0x00000001, 0xff800000, 0xc21d8000, 0x41e50000,
                0xc28e0000, 0x3fe00000, 0x00000001, 0xc26e0000, 0x4296c000, 0xc21e0000, 0xc2170000,
                0x2bee7ba6, 0x41d70000, 0x2cc4deda, 0x42930000,
            ],
            &[
                (16, 0x00000001),
                (22, 0x00000000),
                (23, 0x00000000),
                (24, 0x00000000),
                (25, 0x00000000),
                (26, 0x00000000),
                (27, 0x00000000),
                (28, 0x3e000000),
                (29, 0x00000000),
                (30, 0x00000000),
                (31, 0x00000000),
                (32, 0x00000000),
                (33, 0x00000000),
                (34, 0x00000000),
                (35, 0x00000000),
                (36, 0x00000000),
                (37, 0x40200000),
                (38, 0x3f800000),
                (39, 0x1e976e3f),
                (40, 0x994e0577),
                (41, 0xae03f70e),
                (42, 0xcca9b09f),
                (44, 0x00000000),
                (45, 0x3fc90ff1),
                (46, 0xacd324e3),
                (47, 0xae03f70e),
                (49, 0xad9e5bab),
                (50, 0xae03f70e),
                (51, 0x00000000),
                (52, 0x1e976e3f),
                (54, 0x3f20d98e),
                (55, 0x3fc90ff1),
                (56, 0x00000000),
                (57, 0x1e976e3f),
                (59, 0x00000000),
                (60, 0x1e176e3f),
                (61, 0x00000000),
                (62, 0xcca9b09f),
                (63, 0x00000000),
                (64, 0x00000000),
                (65, 0x26b4aaa8),
                (66, 0x00000000),
                (67, 0x00000000),
                (68, 0x00000001),
                (69, 0x4296c000),
                (70, 0xc21e0000),
                (71, 0xc2170000),
                (72, 0x80000000),
                (73, 0x00000000),
                (74, 0x427b8000),
                (75, 0x5a555413),
                (76, 0xffffffff),
                (77, 0xffffffff),
                (78, 0xffffffff),
                (79, 0xffffffff),
                (80, 0x00000000),
                (81, 0x00000000),
                (82, 0x00000000),
                (83, 0xa0620000),
                (84, 0x26f434e4),
                (529, 0x00003927),
                (545, 0x80000000),
                (547, 0xce057700),
                (548, 0x0000bfb2),
                (550, 0x80000000),
                (554, 0x0000000b),
                (555, 0x00000001),
                (556, 0x00200000),
                (557, 0x0000000a),
                (563, 0x00000001),
                (564, 0x00200000),
                (565, 0x0000000a),
                (571, 0x00000003),
                (572, 0x00000002),
                (579, 0x00000004),
                (582, 0x427b8000),
                (587, 0x00000005),
                (588, 0x00000027),
                (595, 0x00000006),
                (603, 0x00000007),
                (611, 0x00000005),
                (612, 0x00000065),
                (619, 0x0000000b),
                (621, 0x00000001),
                (627, 0x0000000c),
                (628, 0x00000014),
                (635, 0x0000000c),
                (636, 0x00000010),
                (639, 0x80000000),
            ],
        ),
    ];
    for &(flags, mode, count, seed, floats, changes) in cases {
        let input = generated(flags, mode, count, seed, floats);
        let mut expected = input.clone();
        for &(index, value) in changes {
            expected[index * 4..index * 4 + 4].copy_from_slice(&value.to_le_bytes());
        }
        let mut actual = input;
        assert_eq!(run_bytes(&mut actual), 0);
        assert_eq!(actual, expected, "native packet seed {seed}");
    }
}

// Native Behavior.dll +0x1fc00, SHA-256 ddfbdbde07832358fe6e35e01c8dba9b58e7313789498b6049ed51d4ed9baf99.
// The signaling NaN in the scene direction also affects empty x87 registers.
#[test]
fn native_step_seed_max_regression() {
    let input = generated(
        0,
        3,
        0,
        349375621,
        [
            0x45626931, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
            0xff801234, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0xbf900000, 0xc13e0000, 0x7fc01234,
            0x3f800000, 0x98bd9548, 0xc777a11d, 0xc2880000, 0xc1e60000, 0x3ec00000, 0x61d3b782,
            0x55abc0a0, 0xbf800000, 0xa3d037d4, 0x423a0000,
        ],
    );
    let changes: &[(usize, u32)] = &[
        (39, 0x0049f81a),
        (40, 0xd61e505f),
        (41, 0xc0d91086),
        (42, 0xbbfd9da2),
        (44, 0x00000000),
        (45, 0x3fc90ff1),
        (46, 0xbfada6d2),
        (47, 0xc0d91086),
        (49, 0xc0823d1e),
        (50, 0xc0d91086),
        (51, 0x00000000),
        (52, 0x0049f81a),
        (54, 0x3f20d98e),
        (55, 0x3fc90ff1),
        (56, 0x00000000),
        (57, 0x0049f81a),
        (59, 0x00000000),
        (60, 0x0024fc0d),
        (61, 0x00000000),
        (62, 0xbbfd9da2),
        (63, 0x7fc01234),
        (64, 0xffc01234),
        (65, 0x14d30c85),
        (66, 0x00000000),
        (67, 0x00000000),
        (68, 0x00000000),
        (69, 0xc1e60000),
        (70, 0x3ec00000),
        (71, 0x61d3b782),
        (72, 0xff801234),
        (73, 0x00000000),
        (74, 0x00000000),
        (75, 0x6986428a),
        (76, 0xffffffff),
        (77, 0xffffffff),
        (78, 0xffffffff),
        (79, 0xffffffff),
        (80, 0x00000000),
        (81, 0x00000000),
        (82, 0x00000000),
        (83, 0xcf4a0000),
        (84, 0x50afdfe0),
        (529, 0x0000452b),
        (540, 0x7fff8000),
        (545, 0xffffc000),
        (547, 0x9e505f00),
        (548, 0x0000c02c),
        (549, 0x34000000),
        (550, 0xffffc012),
        (552, 0x00000000),
        (553, 0x00000021),
        (554, 0x0000000a),
        (555, 0x00000001),
        (556, 0x00200000),
        (557, 0x0000000a),
        (563, 0x00000001),
        (564, 0x00200000),
        (565, 0x0000000a),
        (571, 0x00000003),
        (572, 0x00000002),
        (579, 0x00000004),
        (580, 0xff801234),
        (587, 0x00000005),
        (588, 0x00000027),
        (595, 0x00000006),
        (603, 0x00000007),
        (611, 0x00000005),
        (612, 0x00000065),
        (619, 0x0000000c),
        (620, 0x00000014),
        (622, 0x7fc01234),
        (627, 0x0000000c),
        (628, 0x00000010),
        (631, 0xffc01234),
    ];
    let mut expected = input.clone();
    for &(index, value) in changes {
        expected[index * 4..index * 4 + 4].copy_from_slice(&value.to_le_bytes());
    }
    let mut actual = input;
    assert_eq!(run_bytes(&mut actual), 0);
    assert_eq!(actual, expected);
}
