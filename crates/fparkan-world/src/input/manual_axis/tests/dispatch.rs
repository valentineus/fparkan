use super::super::*;
use fparkan_x87::control::manual_phase::{write_phase_2eb70, ManualPhaseTarget, TurretAimReset};
use std::convert::Infallible;

mod vectors;

const REQUEST: usize = 90 * 4;
const RESPONSE: usize = 118 * 4;
const DEVICES: usize = 6;

struct Host {
    dispatch: u8,
    axis: u8,
    count: usize,
    tags: [u32; DEVICES],
    gates: [u32; DEVICES],
    phase: [[u32; 3]; DEVICES],
    ready_words: [u32; DEVICES],
    ready: [u8; DEVICES],
    aim: [TurretAimReset; DEVICES],
    accumulator: u32,
    errno: u32,
    events: Vec<[u32; 7]>,
}

impl ManualAxisHost for Host {
    type Error = Infallible;

    fn dispatch_enabled(&self) -> u8 {
        self.dispatch
    }

    fn slot_enabled(&self, physical: u32) -> Result<u8, Self::Error> {
        Ok(u8::from(self.gates[physical as usize] != 0))
    }

    fn axis_enabled(&self) -> u8 {
        self.axis
    }

    fn find(&mut self, start: u32, tag: u32) -> Result<i32, Self::Error> {
        let found = (start as usize..self.count)
            .find(|&index| self.tags[index] == tag)
            .map_or(-1, |index| index as i32);
        self.events.push([1, start, tag, found as u32, 0, 0, 0]);
        Ok(found)
    }

    fn read_phase(
        &mut self,
        physical: u32,
        _: &mut X87Stack,
    ) -> Result<Option<[u32; 3]>, Self::Error> {
        let index = physical as usize;
        let phase =
            (index < self.count && matches!(self.tags[index], 1 | 4)).then(|| self.phase[index]);
        let [x, y, z] = phase.unwrap_or([0; 3]);
        self.events
            .push([2, physical, 1, u32::from(phase.is_some()), x, y, z]);
        Ok(phase)
    }

    fn write_phase(
        &mut self,
        physical: u32,
        phase: [u32; 3],
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error> {
        self.events
            .push([3, physical, 0, 0, phase[0], phase[1], phase[2]]);
        let index = physical as usize;
        let target = match self.tags[index] {
            1 => ManualPhaseTarget::Turret {
                phase: &mut self.phase[index],
                ready: &mut self.ready[index],
                accumulator: &mut self.accumulator,
                aim: &mut self.aim[index],
            },
            4 => ManualPhaseTarget::View {
                phase: &mut self.phase[index],
                ready: &mut self.ready[index],
            },
            _ => ManualPhaseTarget::Unsupported,
        };
        write_phase_2eb70(target, phase, stack, &mut self.errno);
        Ok(())
    }
}

fn evaluate(input: [u32; 90]) -> [u32; 118] {
    evaluate_checked(input).unwrap()
}

fn evaluate_checked(input: [u32; 90]) -> Result<[u32; 118], ManualAxisDispatchError<Infallible>> {
    assert!(input[23] <= 255 && input[27] <= 255 && input[31] <= 1 && input[39] <= 6);
    let mut action = ManualAxisAction {
        source: input[33],
        tag: input[34],
        ordinal: input[35] as i32,
        clamp: input[36],
        row: ManualAxisRow {
            scan: input[0],
            transition_kind: input[1],
            command: input[2],
            value: input[3],
            baseline: input[4],
            duration: input[5],
            active: input[6],
            started: input[7],
        },
    };
    let manager = ManualAxisManager {
        command_19_20: ManualAxisOverride {
            enabled: input[23] as u8,
            baseline: input[24],
            magnitude: input[25],
            duration: input[26],
        },
        command_4: ManualAxisOverride {
            enabled: input[27] as u8,
            baseline: input[28],
            magnitude: input[29],
            duration: input[30],
        },
    };
    let sources = ManualAxisSources {
        now_ms: input[9],
        filtered: [input[10], input[11]],
        mouse_sign: [input[12], input[13]],
        joystick: std::array::from_fn(|i| input[14 + i] as i32),
        joystick_sign: [input[20], input[21]],
        joystick_sensitivity: input[22],
    };
    let mut host = Host {
        dispatch: u8::from(input[37] != 0),
        axis: u8::from(input[38] != 0),
        count: input[39] as usize,
        tags: std::array::from_fn(|i| input[40 + i]),
        gates: std::array::from_fn(|i| input[46 + i]),
        phase: std::array::from_fn(|i| std::array::from_fn(|j| input[52 + 3 * i + j])),
        ready_words: std::array::from_fn(|i| input[70 + i]),
        ready: std::array::from_fn(|i| input[70 + i] as u8),
        aim: std::array::from_fn(|i| TurretAimReset {
            ec: input[77 + 2 * i],
            f0: input[78 + 2 * i],
        }),
        accumulator: input[76],
        errno: input[89],
        events: Vec::new(),
    };
    let mut stack = X87Stack::EMPTY;
    if input[31] != 0 {
        stack.fld_m32(input[32]);
    }
    manual_axis_dispatch_fb40(&mut action, &manager, &sources, &mut host, &mut stack)?;
    let mut out = [0; 118];
    out[0] = action.row.active;
    out[1] = 0x007f_0000 | u32::from(stack.status);
    out[2] = u32::from(stack.tags);
    let registers: Vec<u8> = stack.st.into_iter().flatten().collect();
    for (word, bytes) in out[3..23].iter_mut().zip(registers.chunks_exact(4)) {
        *word = u32::from_le_bytes(bytes.try_into().unwrap());
    }
    for i in 0..DEVICES {
        out[23 + 3 * i..26 + 3 * i].copy_from_slice(&host.phase[i]);
        out[41 + i] = (host.ready_words[i] & 0xffff_ff00) | u32::from(host.ready[i]);
        out[47 + 2 * i] = host.aim[i].ec;
        out[48 + 2 * i] = host.aim[i].f0;
    }
    out[59] = host.accumulator;
    out[60] = host.errno;
    assert!(host.events.len() <= 8);
    out[61] = host.events.len() as u32;
    for (chunk, event) in out[62..].chunks_exact_mut(7).zip(host.events) {
        chunk.copy_from_slice(&event);
    }
    Ok(out)
}

fn packet(input: [u32; 90]) -> Vec<u8> {
    let mut bytes: Vec<_> = input.into_iter().flat_map(u32::to_le_bytes).collect();
    bytes.resize(REQUEST + RESPONSE, 0);
    bytes
}

fn run_packet(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESPONSE);
    let input =
        std::array::from_fn(|i| u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap()));
    for (chunk, value) in bytes[REQUEST..].chunks_exact_mut(4).zip(evaluate(input)) {
        chunk.copy_from_slice(&value.to_le_bytes());
    }
    0
}

fn native(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    use std::{path::PathBuf, process::Command};
    let exe = std::env::var_os("FPARKAN_WORLD3D_MANUAL_AXIS_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/ai-manual-axis/world3d_manual_axis.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg("phase").arg(root.join("Control.dll"));
    crate::oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

const fn input(changes: &[(usize, u32)]) -> [u32; 90] {
    let mut p = [0; 90];
    p[0] = 0x1fe;
    p[2] = 5;
    p[3] = 0x3e19_999a;
    p[4] = 0x3f00_0000;
    p[6] = 2;
    p[7] = 100;
    p[9] = 125;
    p[10] = 0x42be_0000;
    p[11] = 0xc2e4_0001;
    p[12] = 0x3f80_0000;
    p[13] = 0xbf80_0000;
    p[14] = 100;
    p[15] = (-100i32) as u32;
    p[16] = 1;
    p[17] = 65535;
    p[18] = 42;
    p[19] = (-42i32) as u32;
    p[20] = 0x3f80_0000;
    p[21] = 0xbf80_0000;
    p[22] = 0x3f80_0000;
    p[24] = 0x3e00_0000;
    p[25] = 0x3f40_0000;
    p[26] = 100;
    p[28] = 0x3e80_0000;
    p[29] = 0x3f00_0000;
    p[30] = 100;
    p[33] = 1;
    p[34] = 1;
    p[35] = 1;
    p[37] = 1;
    p[38] = 1;
    p[39] = 6;
    let tags = [1, 7, 4, 1, 4, 7];
    let mut i = 0;
    while i < DEVICES {
        p[40 + i] = tags[i];
        p[46 + i] = 1;
        p[52 + 3 * i] = 0x3f00_0000 + (i as u32) * 0x10000;
        p[53 + 3 * i] = 0x3f20_0000 + (i as u32) * 0x10000;
        p[54 + 3 * i] = 0x3e80_0000 + (i as u32) * 0x10000;
        p[70 + i] = 0x1122_3385;
        p[77 + 2 * i] = 0x1234_5678 + i as u32;
        p[78 + 2 * i] = 0x8765_4321 + i as u32;
        i += 1;
    }
    p[76] = 0x3f00_0000;
    p[89] = 0x1234_5678;
    i = 0;
    while i < changes.len() {
        p[changes[i].0] = changes[i].1;
        i += 1;
    }
    p
}

const CASES: &[(&str, &[(usize, u32)])] = &[
    ("turret-mouse-x", &[]),
    ("turret-mouse-y", &[(0, 0x1ff), (2, 6)]),
    ("view-mouse-x", &[(34, 4)]),
    ("view-mouse-y", &[(34, 4), (0, 0x1ff), (2, 6), (36, 1)]),
    ("turret-second", &[(35, 2)]),
    ("view-second", &[(34, 4), (35, 2)]),
    ("miss", &[(35, 3)]),
    ("large-miss", &[(35, 0x7fff_ffff)]),
    ("minus-one", &[(35, u32::MAX), (6, 1)]),
    ("zero-ordinal", &[(35, 0), (6, 1)]),
    ("negative-ordinal", &[(35, 0xffff_fffe), (6, 2)]),
    ("minimum-ordinal", &[(35, 0x8000_0000)]),
    ("dispatch-disabled", &[(37, 0)]),
    ("inactive", &[(6, 0)]),
    ("axis-disabled", &[(38, 0), (6, 1)]),
    ("slot-disabled", &[(46, 0), (6, 1)]),
    ("slot-disabled-second", &[(35, 2), (49, 0), (6, 1)]),
    ("unsupported-property", &[(34, 7)]),
    ("unsupported-property-second", &[(34, 7), (35, 2), (2, 6)]),
    ("absolute-button", &[(0, 0x201), (33, 0), (6, 1)]),
    (
        "absolute-shift-release",
        &[(0, 0x2a), (33, 0), (2, 6), (6, 1)],
    ),
    ("absolute-axis", &[(33, 0)]),
    ("relative-nonaxis", &[(0, 0x201)]),
    ("timed-start", &[(0, 0x200), (5, 100), (9, 100), (6, 1)]),
    ("timed-middle", &[(0, 0x200), (5, 100), (9, 150), (6, 1)]),
    ("timed-complete", &[(0, 0x200), (5, 100), (9, 200), (6, 1)]),
    (
        "timed-held-complete",
        &[(0, 0x200), (5, 100), (9, 200), (6, 2)],
    ),
    (
        "timed-kind-one",
        &[(0, 0x200), (1, 1), (5, 100), (9, 200), (6, 3)],
    ),
    ("held-absolute", &[(0, 0x200), (6, 2)]),
    ("other-active-duration", &[(0, 0x200), (5, 100), (6, 3)]),
    ("wrap-one", &[(0, 0x200), (33, 0), (3, 0x3f80_0000)]),
    ("wrap-zero", &[(0, 0x200), (33, 0), (3, 0)]),
    (
        "wrap-negative-zero",
        &[(0, 0x200), (33, 0), (3, 0x8000_0000)],
    ),
    ("wrap-negative", &[(0, 0x200), (33, 0), (3, 0xbe80_0000)]),
    ("wrap-above", &[(0, 0x200), (33, 0), (3, 0x3fa0_0000)]),
    (
        "clamp-one",
        &[(0, 0x200), (33, 0), (3, 0x3f80_0000), (36, 1)],
    ),
    ("clamp-zero", &[(0, 0x200), (33, 0), (3, 0), (36, 1)]),
    (
        "clamp-negative-zero",
        &[(0, 0x200), (33, 0), (3, 0x8000_0000), (36, 1)],
    ),
    (
        "clamp-negative",
        &[(0, 0x200), (33, 0), (3, 0xbe80_0000), (36, 1)],
    ),
    (
        "clamp-above",
        &[(0, 0x200), (33, 0), (3, 0x3fa0_0000), (36, 1)],
    ),
    ("wrap-nan", &[(0, 0x200), (33, 0), (3, 0x7fc1_2345)]),
    (
        "clamp-nan",
        &[(0, 0x200), (33, 0), (3, 0x7f81_2345), (36, 1)],
    ),
    ("old-nan", &[(52, 0x7fc1_2345)]),
    ("seeded", &[(31, 1), (32, 0xbf40_0000)]),
    ("override", &[(0, 0x200), (1, 1), (2, 6), (5, 100), (27, 1)]),
    ("mouse-nan", &[(10, 0x7f81_2345)]),
    ("joystick-0", &[(0, 0x24e)]),
    ("joystick-1", &[(0, 0x24f), (2, 6)]),
    ("joystick-2", &[(0, 0x250)]),
    ("joystick-3", &[(0, 0x251), (34, 4)]),
    ("joystick-4", &[(0, 0x252), (2, 6)]),
    ("joystick-5", &[(0, 0x253), (2, 6), (34, 4)]),
    ("unchanged-turret", &[(0, 0x1fe), (10, 0)]),
    ("unchanged-view", &[(0, 0x1ff), (11, 0), (34, 4), (2, 6)]),
    (
        "relative-signed-zero",
        &[(10, 0x8000_0000), (52, 0x8000_0000), (36, 1)],
    ),
    ("relative-wrap-exact-one", &[(10, 0), (52, 0x3f80_0000)]),
    ("relative-clamp-exact-zero", &[(10, 0), (52, 0), (36, 1)]),
    ("no-devices", &[(39, 0), (6, 2)]),
    ("sentinel-read-disabled", &[(35, 0), (38, 0), (6, 2)]),
    (
        "timed-clears-held",
        &[(0, 0x200), (5, 100), (9, 200), (6, 2)],
    ),
];

#[test]
fn root_actor_dispatch_requires_its_own_route() {
    assert_eq!(
        evaluate_checked(input(&[(34, 0)])),
        Err(ManualAxisDispatchError::UnsupportedRootTag)
    );
}

#[test]
fn native_vectors() {
    assert_eq!(CASES.len(), vectors::DELTAS.len());
    for ((name, changes), delta) in CASES.iter().zip(vectors::DELTAS) {
        let mut expected = vectors::BASE;
        for &(index, word) in *delta {
            expected[index] = word;
        }
        assert_eq!(evaluate(input(changes)), expected, "{name}");
    }
}

#[test]
#[ignore = "requires the GOG World3D.dll and standalone x86 manual-axis oracle"]
fn fixed_matches_original() {
    let inputs: Vec<_> = CASES
        .iter()
        .map(|(_, changes)| packet(input(changes)))
        .collect();
    for ((name, _), (input, (code, expected))) in
        CASES.iter().zip(inputs.iter().zip(native(&inputs)))
    {
        let mut actual = input.clone();
        assert_eq!(run_packet(&mut actual), code, "{name}");
        if actual != expected {
            let a: Vec<_> = actual[REQUEST..]
                .chunks_exact(4)
                .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
                .collect();
            let b: Vec<_> = expected[REQUEST..]
                .chunks_exact(4)
                .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
                .collect();
            let differences: Vec<_> = a
                .iter()
                .zip(&b)
                .enumerate()
                .filter(|(_, (a, b))| a != b)
                .collect();
            panic!("{name}: differing output words {differences:08x?}");
        }
    }
}

#[test]
#[ignore = "requires the GOG World3D.dll and standalone x86 manual-axis oracle"]
fn generated_matches_original() {
    use proptest::{
        array::{uniform2, uniform6},
        prelude::*,
    };

    let scalar = || {
        prop_oneof![
            2 => any::<u32>(),
            5 => any::<u32>().prop_map(|v| (v & 0x807f_ffff) | 0x3f00_0000),
            4 => proptest::sample::select(vec![0, 0x8000_0000, 1, 0x8000_0001,
                0x3f80_0000, 0xbf80_0000, 0x3f7f_be77, 0xbf7f_be77,
                0x7f80_0000, 0xff80_0000, 0x7fc1_2345, 0x7f81_2345]),
        ]
        .boxed()
    };
    let scan = proptest::sample::select(vec![
        0x1fe, 0x1ff, 0x24e, 0x24f, 0x250, 0x251, 0x252, 0x253, 0x201, 0x2a, 0x200,
    ]);
    let ordinal = proptest::sample::select(vec![
        u32::MAX,
        0xffff_fffe,
        0x8000_0000,
        0,
        1,
        1,
        1,
        2,
        2,
        3,
        6,
        0x7fff_ffff,
    ]);
    let active = proptest::sample::select(vec![0, 1, 1, 2, 2, 2, 3, u32::MAX]);
    let gate = proptest::sample::select(vec![0u32, 1, 1, 1, 1, 255]);
    let timing = prop_oneof![3 => any::<u32>(), 4 => 0u32..201,
        3 => proptest::sample::select(vec![0, 1, 99, 100, 101, 0x8000_0000, u32::MAX])];
    let sample = prop_oneof![2 => any::<u32>(), 5 => (-200i32..201).prop_map(|v| v as u32),
        3 => proptest::sample::select(vec![0, 1, 65535, 0xffff_0001, 0x8000_0000, u32::MAX])];
    let strategy = (
        (scan, 5u32..7, 0u32..3, active, ordinal),
        (
            proptest::sample::select(vec![1u32, 4, 7]),
            any::<bool>(),
            any::<bool>(),
        ),
        (gate.clone(), gate.clone(), 0u32..7, uniform6(gate)),
        (
            uniform6(proptest::sample::select(vec![1u32, 4, 7])),
            proptest::collection::vec(scalar(), 18),
        ),
        (scalar(), scalar(), scalar(), scalar(), scalar()),
        (timing.clone(), timing.clone(), timing, any::<u32>()),
        (
            any::<bool>(),
            scalar(),
            any::<u32>(),
            scalar(),
            any::<u32>(),
        ),
        (
            uniform6(any::<u32>()),
            proptest::collection::vec(any::<u32>(), 12),
        ),
        (uniform2(scalar()), uniform2(scalar()), uniform6(sample)),
    );
    for seed in [super::property::seed(0xfb40), 0, u64::MAX] {
        super::property::compare(
            "World3D.dll RVA 0xfb40, commands 5/6, Control tags 1/4",
            seed,
            1024,
            strategy.clone(),
            |(
                (scan, command, kind, active, ordinal),
                (tag, relative, clamp),
                (dispatch, axis, count, gates),
                (tags, phases),
                (value, baseline, filtered_x, filtered_y, sensitivity),
                (duration, started, elapsed, accumulator),
                (seeded, seed_word, override_flags, override_value, errno),
                (ready, aim),
                (mouse_sign, joystick_sign, joystick),
            )| {
                let mut p = input(&[]);
                p[0] = scan;
                p[1] = kind;
                p[2] = command;
                p[3] = value;
                p[4] = baseline;
                p[5] = duration;
                p[6] = active;
                p[7] = started;
                p[9] = started.wrapping_add(elapsed);
                p[10] = filtered_x;
                p[11] = filtered_y;
                p[22] = sensitivity;
                p[12..14].copy_from_slice(&mouse_sign);
                p[14..20].copy_from_slice(&joystick);
                p[20..22].copy_from_slice(&joystick_sign);
                p[23] = override_flags as u8 as u32;
                p[25] = override_value;
                p[27] = (override_flags >> 8) as u8 as u32;
                p[31] = u32::from(seeded);
                p[32] = seed_word;
                p[33] = u32::from(relative);
                p[34] = tag;
                p[35] = ordinal;
                p[36] = u32::from(clamp);
                p[37] = dispatch;
                p[38] = axis;
                p[39] = count;
                p[40..46].copy_from_slice(&tags);
                p[46..52].copy_from_slice(&gates);
                p[52..70].copy_from_slice(&phases);
                p[70..76].copy_from_slice(&ready);
                p[76] = accumulator;
                p[77..89].copy_from_slice(&aim);
                p[89] = errno;
                packet(p)
            },
            native,
            run_packet,
        );
    }
}
