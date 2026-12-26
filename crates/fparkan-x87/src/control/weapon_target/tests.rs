use super::*;

const STEPS: usize = 4;
const STEP_WORDS: usize = 34;
const EVENT_WORDS: usize = 10;
const RESULT_WORDS: usize = 7 + 3 * EVENT_WORDS + 22;
const REQUEST: usize = (7 + STEPS * STEP_WORDS) * 4;
const RESPONSE: usize = STEPS * RESULT_WORDS * 4;
const SCENE: u32 = 0x1001;
const IFACE: u32 = 0x2002;

#[derive(Clone, Copy, Debug)]
struct Scenario {
    pair: [u32; 2],
    output: [u32; 3],
    seed: Option<u32>,
    steps: [[u32; STEP_WORDS]; STEPS],
}

impl Scenario {
    fn packet(self) -> Vec<u8> {
        let mut words = Vec::with_capacity(REQUEST / 4);
        words.extend(self.pair);
        words.extend(self.output);
        words.extend([u32::from(self.seed.is_some()), self.seed.unwrap_or(0)]);
        for step in self.steps {
            words.extend(step);
        }
        let mut packet: Vec<u8> = words.into_iter().flat_map(u32::to_le_bytes).collect();
        assert_eq!(packet.len(), REQUEST);
        packet.resize(REQUEST + RESPONSE, 0);
        packet
    }

    fn read(packet: &[u8]) -> Self {
        let word = |i: usize| u32::from_le_bytes(packet[i * 4..i * 4 + 4].try_into().unwrap());
        assert!(word(5) <= 1);
        Self {
            pair: [word(0), word(1)],
            output: [word(2), word(3), word(4)],
            seed: (word(5) != 0).then(|| word(6)),
            steps: std::array::from_fn(|i| std::array::from_fn(|j| word(7 + i * STEP_WORDS + j))),
        }
    }
}

struct Host {
    step: [u32; STEP_WORDS],
    events: [[u32; EVENT_WORDS]; 3],
    count: usize,
}

impl Host {
    fn event(
        &mut self,
        kind: u32,
        receiver: u32,
        arg: u32,
        extra: u32,
        identity: u32,
    ) -> &mut [u32; 10] {
        let event = &mut self.events[self.count];
        self.count += 1;
        *event = [kind, receiver, arg, extra, identity, 0, 0, 0, 0, 0];
        event
    }

    fn change(&self, enabled: usize, pair: usize, source: &mut WeaponTargetSource) {
        if self.step[enabled] != 0 {
            source.pair = [self.step[pair], self.step[pair + 1]];
        }
    }
}

impl WeaponTargetHost for Host {
    type Scene = u32;
    type Interface = u32;

    fn lookup(
        &mut self,
        id: u32,
        source: &mut WeaponTargetSource,
        _: &mut X87Stack,
    ) -> Option<Self::Scene> {
        self.event(1, 1, id, 0, 0);
        self.change(3, 4, source);
        (self.step[0] != 0).then_some(SCENE)
    }

    fn query(
        &mut self,
        scene: Self::Scene,
        selector: u32,
        output: &mut Option<Self::Interface>,
        source: &mut WeaponTargetSource,
        _: &mut X87Stack,
    ) -> u32 {
        assert_eq!(scene, SCENE);
        self.event(2, 2, selector, u32::from(output.is_some()), 0);
        if self.step[2] != 0 {
            *output = Some(IFACE);
        }
        self.change(6, 7, source);
        self.step[1]
    }

    fn interface_target(
        &mut self,
        interface: Self::Interface,
        pair: TargetPair<'_>,
        selector: u32,
        output: &mut [u32; 3],
        context: TargetContext,
        _: &mut X87Stack,
    ) -> u32 {
        assert_eq!(interface, IFACE);
        let (identity, pair) = match pair {
            TargetPair::Weapon(pair) => (1, pair),
            TargetPair::Temporary(pair) => (0, pair),
        };
        let record = self.event(3, 3, selector, context.rva(), identity);
        record[5..7].copy_from_slice(pair);
        record[7..10].copy_from_slice(output);
        for (i, value) in pair.iter_mut().enumerate() {
            if self.step[14] & (1 << i) != 0 {
                *value = self.step[15 + i];
            }
        }
        for (i, value) in output.iter_mut().enumerate() {
            if self.step[9] & (1 << i) != 0 {
                *value = self.step[10 + i];
            }
        }
        self.step[13]
    }

    fn scene_transform(
        &mut self,
        scene: Self::Scene,
        selector: u32,
        _: &mut WeaponTargetSource,
        _: &mut X87Stack,
    ) -> TargetTransform<'_> {
        assert_eq!(scene, SCENE);
        self.event(4, 2, selector, 0, 0);
        TargetTransform {
            status: self.step[17],
            matrix: Some((&self.step[18..34]).try_into().unwrap()),
        }
    }
}

fn evaluate(scenario: Scenario) -> Vec<u32> {
    let mut source = WeaponTargetSource {
        pair: scenario.pair,
    };
    let mut output = scenario.output;
    let mut stack = X87Stack::EMPTY;
    if let Some(seed) = scenario.seed {
        stack.fld_m32(seed);
    }
    let mut result = Vec::with_capacity(STEPS * RESULT_WORDS);
    for step in scenario.steps {
        let mut host = Host {
            step,
            events: [[0; EVENT_WORDS]; 3],
            count: 0,
        };
        let scene = weapon_target_2a8c0(&mut source, &mut output, &mut host, &mut stack).unwrap();
        result.push(u32::from(scene.is_some()));
        result.extend(source.pair);
        result.extend(output);
        result.push(host.count as u32);
        result.extend(host.events.into_iter().flatten());
        result.extend([0x007f_0000 | u32::from(stack.status), u32::from(stack.tags)]);
        let bytes: Vec<_> = stack.st.into_iter().flatten().collect();
        for word in bytes.chunks_exact(4) {
            result.push(u32::from_le_bytes(word.try_into().unwrap()));
        }
    }
    result
}

fn run_packet(packet: &mut [u8]) -> u32 {
    assert_eq!(packet.len(), REQUEST + RESPONSE);
    let scenario = Scenario::read(packet);
    let result = evaluate(scenario);
    assert_eq!(result.len() * 4, RESPONSE);
    for (bytes, value) in packet[REQUEST..].chunks_exact_mut(4).zip(result) {
        bytes.copy_from_slice(&value.to_le_bytes());
    }
    0
}

fn oracle_command() -> std::process::Command {
    use std::{path::PathBuf, process::Command};
    let executable = std::env::var_os("FPARKAN_CONTROL_WEAPON_TARGET_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control_weapon_target.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(executable);
    command.arg(root.join("Control.dll"));
    command
}

fn native(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    crate::oracle::standalone_results(oracle_command(), REQUEST, RESPONSE, inputs)
}

fn fixed() -> Vec<Scenario> {
    let mut miss = [0; STEP_WORDS];
    miss[3] = 1;
    miss[4] = 0x8000_0000;
    miss[5] = 0xffff_ffff;
    let mut query = [0; STEP_WORDS];
    query[0] = 1;
    query[1] = 0x8000_0000;
    query[2] = 1;
    query[9] = 5;
    query[10..13].copy_from_slice(&[0x7f80_1234, 0x8000_0000, 0x0000_0001]);
    query[13] = 0;
    query[14] = 3;
    query[15..17].copy_from_slice(&[42, 0xffff_ffff]);
    let mut fallback = [0; STEP_WORDS];
    fallback[0] = 1;
    fallback[2] = 1;
    fallback[17] = 0;
    fallback[21] = 0x7f80_1234;
    fallback[25] = 0x8000_0000;
    fallback[29] = 0x0000_0001;
    let mut change = query;
    change[6] = 1;
    change[7..9].copy_from_slice(&[7, 0x8000_0000]);
    let mut zero = query;
    zero[6] = 1;
    zero[7..9].copy_from_slice(&[0, 42]);
    let mut lookup_change = query;
    lookup_change[3] = 1;
    lookup_change[4..6].copy_from_slice(&[1, 0xffff_fffe]);
    let mut no_interface = fallback;
    no_interface[2] = 0;
    no_interface[21] = 0xff80_0001;
    no_interface[25] = 1;
    no_interface[29] = 0x8000_0000;
    vec![
        Scenario {
            pair: [0, 0],
            output: [1, 2, 3],
            seed: None,
            steps: [miss, query, fallback, change],
        },
        Scenario {
            pair: [99, 0xffff_ffff],
            output: [4, 5, 6],
            seed: Some(0xbf00_0000),
            steps: [query, change, miss, fallback],
        },
        Scenario {
            pair: [0x8000_0000, 0xffff_fffe],
            output: [0; 3],
            seed: Some(0x7fc0_1234),
            steps: [query, query, change, fallback],
        },
        Scenario {
            pair: [0xffff_ffff, 5],
            output: [9, 8, 7],
            seed: Some(0x7f80_0001),
            steps: [zero, change, lookup_change, no_interface],
        },
    ]
}

#[test]
fn recorded_branches_and_raw_values() {
    let cases = fixed();
    // FNV-1a of the complete native responses, including callback records,
    // x87 status, tags and all eight register payloads.
    let native_hashes = [
        0xc3ad_10c0_6a11_9d57,
        0x1dc7_1013_33d6_4da7,
        0x7bea_c208_f668_b8b6,
        0x2268_766e_79be_904f,
    ];
    assert_eq!(cases.len(), native_hashes.len());
    for (case, expected) in cases.into_iter().zip(native_hashes) {
        let result = evaluate(case);
        assert_eq!(result.len(), STEPS * RESULT_WORDS);
        let hash = result
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
                (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
            });
        assert_eq!(hash, expected);
    }
    let first = evaluate(fixed()[0]);
    let at = |step: usize| &first[step * RESULT_WORDS..(step + 1) * RESULT_WORDS];
    assert_eq!(&at(0)[..7], &[0, 0x8000_0000, 0xffff_ffff, 1, 2, 3, 1]);
    assert_eq!(
        &at(1)[..7],
        &[1, 0x8000_0000, 0xffff_ffff, 0x7f80_1234, 0, 1, 3]
    );
    assert_eq!(at(1)[7 + EVENT_WORDS + 3], 0);
    assert_eq!(at(1)[7 + 2 * EVENT_WORDS + 3], 0x48238);
    assert_eq!(&at(2)[3..6], &[0x7fc0_1234, 0x8000_0000, 1]);
    assert_eq!(at(2)[7 + 2 * EVENT_WORDS], 4);
    assert_eq!(at(3)[7 + 2 * EVENT_WORDS + 3], 0x48348);
    assert_eq!(at(3)[7 + 2 * EVENT_WORDS + 4], 1);
}

#[test]
#[ignore = "requires GOG Control.dll and the standalone x86 target oracle"]
fn fixed_matches_original() {
    let inputs: Vec<_> = fixed().into_iter().map(Scenario::packet).collect();
    for (input, (code, expected)) in inputs.iter().zip(native(&inputs)) {
        let mut actual = input.clone();
        assert_eq!(run_packet(&mut actual), code);
        assert_eq!(actual, expected, "input {input:02x?}");
    }
}

#[test]
fn success_with_null_interface_is_a_fault() {
    let mut step = [0; STEP_WORDS];
    step[0] = 1;
    step[1] = 1;
    for (pair, rva) in [
        ([7, 8], 0x2a953),
        ([0, 5], 0x2a976),
        ([7, u32::MAX], 0x2a976),
    ] {
        let mut source = WeaponTargetSource { pair };
        let mut output = [1, 2, 3];
        let mut stack = X87Stack::EMPTY;
        let mut host = Host {
            step,
            events: [[0; EVENT_WORDS]; 3],
            count: 0,
        };
        assert_eq!(
            weapon_target_2a8c0(&mut source, &mut output, &mut host, &mut stack)
                .unwrap_err()
                .rva(),
            rva
        );
        assert_eq!(source.pair, pair);
        assert_eq!(output, [1, 2, 3]);
        assert_eq!(host.count, 2);
        assert_eq!(stack, X87Stack::EMPTY);
    }
}

#[test]
#[ignore = "requires GOG Control.dll and the standalone x86 target oracle"]
fn null_interface_fault_matches_original() {
    let output = oracle_command().arg("--null-interface").output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("world=1 temporary=1"));
}

#[test]
#[ignore = "requires GOG Control.dll and the standalone x86 target oracle"]
fn generated_matches_original() {
    use crate::property;
    use proptest::{
        array::{uniform16, uniform3, uniform4},
        prelude::*,
    };
    let word = || {
        prop_oneof![
        2 => any::<u32>(),
        5 => proptest::sample::select(vec![0, 1, 2, 0x7fff_ffff, 0x8000_0000, 0xffff_fffe, 0xffff_ffff]),
    ].boxed()
    };
    let float = || {
        prop_oneof![
            2 => any::<u32>(),
            4 => proptest::sample::select(vec![0, 0x8000_0000, 1, 0x8000_0001, 0x007f_ffff,
                0x0080_0000, 0x3f00_0000, 0xbf80_0000, 0x7f80_0000, 0xff80_0000,
                0x7fc0_1234, 0xffc0_4321, 0x7f80_1234, 0xff80_4321]),
        ]
        .boxed()
    };
    let pair = || (word(), word()).prop_map(|(a, b)| [a, b]);
    let step = (
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
        proptest::option::of(pair()),
        proptest::option::of(pair()),
        0u32..8,
        uniform3(float()),
        word(),
        0u32..4,
        pair(),
        word(),
        uniform16(float()),
    )
        .prop_map(
            |(
                hit,
                query,
                write,
                lookup_pair,
                query_pair,
                mask,
                values,
                status,
                pair_mask,
                pair_values,
                transform_status,
                matrix,
            )| {
                let mut words = [0; STEP_WORDS];
                words[0] = u32::from(hit);
                words[1] = if query { 0x8000_0000 } else { 0 };
                words[2] = u32::from(write || query);
                words[3] = u32::from(lookup_pair.is_some());
                words[4..6].copy_from_slice(&lookup_pair.unwrap_or([0; 2]));
                words[6] = u32::from(query_pair.is_some());
                words[7..9].copy_from_slice(&query_pair.unwrap_or([0; 2]));
                words[9] = mask;
                words[10..13].copy_from_slice(&values);
                words[13] = status;
                words[14] = pair_mask;
                words[15..17].copy_from_slice(&pair_values);
                words[17] = transform_status;
                words[18..34].copy_from_slice(&matrix);
                words
            },
        );
    let strategy = (
        pair(),
        uniform3(float()),
        proptest::option::of(float()),
        uniform4(step),
    )
        .prop_map(|(pair, output, seed, steps)| Scenario {
            pair,
            output,
            seed,
            steps,
        });
    for seed in [property::seed(0x2a8c0), 0, u64::MAX] {
        property::compare(
            "Control.dll RVA 0x2a8c0",
            seed,
            1024,
            strategy.clone(),
            Scenario::packet,
            native,
            run_packet,
        );
    }
}
