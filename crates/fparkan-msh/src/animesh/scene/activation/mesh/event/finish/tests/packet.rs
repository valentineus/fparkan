use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const REQUEST: usize = 168;
const RESPONSE: usize = 616;
const EVENT: usize = 124;

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn put_words(bytes: &mut [u8], at: usize, words: &[u32]) {
    for (i, &value) in words.iter().enumerate() {
        put(bytes, at + i * 4, value);
    }
}

fn put_fp(bytes: &mut [u8], at: usize, stack: &X87Stack, mxcsr: u32) {
    put_words(
        bytes,
        at,
        &[0x007f, stack.status.into(), stack.tags.into(), mxcsr],
    );
    bytes[at + 16..at + 96].copy_from_slice(stack.st.as_flattened());
}

fn get_fp(bytes: &[u8], at: usize) -> (X87Stack, u32) {
    assert_eq!(word(bytes, at), 0x007f);
    let stack = X87Stack {
        status: word(bytes, at + 4).try_into().unwrap(),
        tags: word(bytes, at + 8).try_into().unwrap(),
        st: std::array::from_fn(|i| {
            bytes[at + 16 + 10 * i..at + 26 + 10 * i]
                .try_into()
                .unwrap()
        }),
    };
    (stack, word(bytes, at + 12))
}

fn oracle_command() -> Command {
    let exe = std::env::var_os("FPARKAN_ANIMESH_MESH_EVENT_FINISH_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/animesh-mesh-event-finish/animesh-mesh-event-finish.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("AniMesh.dll"));
    command
}

fn oracle(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let command = oracle_command();
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

pub(super) fn binding_oracle() -> String {
    let output = oracle_command()
        .arg("--binding")
        .output()
        .expect("binding oracle");
    assert!(
        output.status.success(),
        "binding oracle failed: {:?}",
        output
    );
    String::from_utf8(output.stdout).unwrap()
}

#[derive(Clone, Debug)]
struct Case {
    first: u32,
    second: u32,
    mode: u32,
    factor: u32,
    mask: u32,
    new_first: u32,
    new_second: u32,
    direction: [u32; 3],
    color: [u32; 4],
    eax: [u32; 4],
    stack: X87Stack,
    mxcsr: u32,
}

impl Case {
    fn packet(&self) -> Vec<u8> {
        let mut bytes = vec![0; REQUEST + RESPONSE];
        put_words(
            &mut bytes,
            0,
            &[
                self.first,
                self.second,
                self.mode,
                self.factor,
                self.mask,
                self.new_first,
                self.new_second,
            ],
        );
        put_words(&mut bytes, 28, &self.direction);
        put_words(&mut bytes, 40, &self.color);
        put_words(&mut bytes, 56, &self.eax);
        put_fp(&mut bytes, 72, &self.stack, self.mxcsr);
        bytes
    }
}

struct Receiver {
    first: u32,
    second: u32,
    original_second: u32,
    mask: u32,
    new_first: u32,
    new_second: u32,
    direction: [u32; 3],
    color: [u32; 4],
    eax: [u32; 4],
    events: Vec<([u32; 7], X87Stack, u32)>,
    direction_calls: usize,
}

impl Receiver {
    fn event(
        &mut self,
        operation: u32,
        handle: u32,
        mode: u32,
        words: [u32; 4],
        a: &SceneArithmetic<'_>,
    ) -> u32 {
        let index = self.events.len();
        self.events.push((
            [
                operation, handle, mode, words[0], words[1], words[2], words[3],
            ],
            *a.stack,
            *a.mxcsr,
        ));
        self.eax[index]
    }
}

impl MeshLightHost for Receiver {
    type Manager = ();
    type Direction = ();
    type Color = ();
    fn first_handle(&self) -> u32 {
        self.first
    }
    fn second_handle(&self) -> u32 {
        self.second
    }
    fn light_manager(&self) -> Option<()> {
        Some(())
    }
    fn direction_word(&self, _: (), i: usize) -> Option<u32> {
        self.direction.get(i).copied()
    }
    fn color_word(&self, _: (), i: usize) -> Option<u32> {
        self.color.get(i).copied()
    }
    fn direction_24(
        &mut self,
        _: (),
        handle: u32,
        mode: u32,
        d: [u32; 3],
        a: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        self.event(0x24, handle, mode, [d[0], d[1], d[2], 0], a);
        if self.direction_calls == 0 && self.mask & 1 != 0 {
            self.first = self.new_first;
        }
        self.direction_calls += 1;
        if handle == self.original_second && self.mask & 2 != 0 {
            self.second = self.new_second;
        }
        Ok(())
    }
    fn color_0c(
        &mut self,
        _: (),
        handle: u32,
        c: [u32; 4],
        a: &mut SceneArithmetic<'_>,
    ) -> Result<u32, MshError> {
        Ok(self.event(0x0c, handle, 0, c, a))
    }
}

fn rust_result(bytes: &mut [u8]) -> u32 {
    let (mut stack, mut mxcsr) = get_fp(bytes, 72);
    let mut cell = 0x3f80_0000;
    let mut host = Receiver {
        first: word(bytes, 0),
        second: word(bytes, 4),
        original_second: word(bytes, 4),
        mask: word(bytes, 16),
        new_first: word(bytes, 20),
        new_second: word(bytes, 24),
        direction: std::array::from_fn(|i| word(bytes, 28 + i * 4)),
        color: std::array::from_fn(|i| word(bytes, 40 + i * 4)),
        eax: std::array::from_fn(|i| word(bytes, 56 + i * 4)),
        events: Vec::new(),
        direction_calls: 0,
    };
    let result = light_mesh_5a00(
        &mut host,
        word(bytes, 8),
        (),
        (),
        word(bytes, 12),
        &mut SceneArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
            cell: &mut cell,
        },
    )
    .unwrap();
    put_words(
        bytes,
        REQUEST,
        &[
            result,
            host.first,
            host.second,
            host.events.len() as u32,
            u32::from(cell == 0x3f80_0000),
            1,
        ],
    );
    for (i, (words, fp, csr)) in host.events.iter().enumerate() {
        let at = REQUEST + 24 + i * EVENT;
        put_words(bytes, at, words);
        put_fp(bytes, at + 28, fp, *csr);
    }
    put_fp(bytes, REQUEST + 520, &stack, mxcsr);
    0
}

fn stack_seed(seed: u8) -> X87Stack {
    let mut stack = X87Stack::EMPTY;
    match seed {
        0 => {}
        1 => stack.fld_m32(0x3f80_0000),
        2 => {
            stack.fld_m32(0x8000_0000);
            stack.fld_m32(0x7fc0_1234);
        }
        3 => {
            stack.fld_m32(1);
            stack.fcomp_m32(0);
            stack.fld_m32(0x3f80_0000);
        }
        _ => unreachable!(),
    }
    stack
}

fn fixed() -> Vec<Case> {
    let mut cases = Vec::new();
    for first in [u32::MAX, 0x33] {
        for second in [u32::MAX, 0x44] {
            for mask in [0, 1, 2, 3] {
                cases.push(Case {
                    first,
                    second,
                    mode: 4,
                    factor: 0x3eb3_3333,
                    mask,
                    new_first: 0x66,
                    new_second: 0x55,
                    direction: [0, 0x8000_0000, 0x7f80_0001],
                    color: [0x3e80_0000, 0x8000_0000, 1, 0x3f80_0000],
                    eax: [0x1111, 0x2222, 0x3333, 0x4444],
                    stack: stack_seed(1),
                    mxcsr: 0x1f80,
                });
            }
        }
    }
    cases
}

#[test]
#[ignore = "requires the x86 AniMesh mesh event finish oracle and GOG DLLs"]
fn fixed_cases_match_original() {
    let inputs: Vec<_> = fixed().iter().map(Case::packet).collect();
    for (index, (input, (returned, expected))) in inputs.iter().zip(oracle(&inputs)).enumerate() {
        let mut actual = input.clone();
        assert_eq!(rust_result(&mut actual), returned, "fixed case {index}");
        assert_eq!(actual, expected, "fixed case {index}");
    }
}

fn bits() -> impl Strategy<Value = u32> {
    prop_oneof![
        4 => prop::sample::select(vec![0, 0x8000_0000, 1, 0x8000_0001, 0x007f_ffff,
            0x0080_0000, 0x3f80_0000, 0xbf80_0000, 0x7f80_0000, 0xff80_0000,
            0x7fc0_1234, 0xffc0_1234, 0x7f80_0001, 0xff80_0001]),
        3 => any::<u32>(),
    ]
}

fn handle() -> impl Strategy<Value = u32> {
    prop_oneof![3 => Just(u32::MAX), 3 => 0u32..=0xffff, 1 => any::<u32>()]
}

#[test]
#[ignore = "requires the x86 AniMesh mesh event finish oracle and GOG DLLs"]
fn generated_cases_match_original() {
    let strategy = (
        handle(),
        handle(),
        any::<u32>(),
        bits(),
        0u32..=3,
        (handle(), handle()),
        proptest::array::uniform3(bits()),
        proptest::array::uniform4(bits()),
        proptest::array::uniform4(any::<u32>()),
        0u8..4,
        prop::sample::select(vec![0x1f80u32, 0x1fa2, 0x9f80]),
    );
    property::compare(
        "AniMesh.dll RVA 0x5a00",
        property::seed(0x5a00),
        1024,
        strategy,
        |(
            first,
            second,
            mode,
            factor,
            mask,
            (new_first, new_second),
            direction,
            color,
            eax,
            fp,
            mxcsr,
        )| {
            Case {
                first,
                second,
                mode,
                factor,
                mask,
                new_first,
                new_second,
                direction,
                color,
                eax,
                stack: stack_seed(fp),
                mxcsr,
            }
            .packet()
        },
        oracle,
        rust_result,
    );
}
