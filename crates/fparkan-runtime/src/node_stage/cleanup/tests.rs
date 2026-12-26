use super::*;
use proptest::prelude::*;
use std::convert::Infallible;
use std::path::Path;
use std::process::Command;

const REQUEST: usize = 124;
const RESPONSE: usize = 168;
const NONE: u32 = u32::MAX;

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn packet(input: [u32; 31]) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    for (i, value) in input.into_iter().enumerate() {
        put(&mut bytes, i * 4, value);
    }
    bytes
}

fn initial_stack() -> X87Stack {
    // The native fixture loads eight values, leaving TOP at zero.
    let one = [0, 0, 0, 0, 0, 0, 0, 0x80, 0xff, 0x3f];
    let pi = [0x35, 0xc2, 0x68, 0x21, 0xa2, 0xda, 0x0f, 0xc9, 0, 0x40];
    let zero = [0; 10];
    X87Stack {
        status: 0,
        tags: 0x0410,
        st: [pi, one, zero, pi, one, zero, pi, one],
    }
}

struct Fixture {
    input: [u32; 31],
    lists: [[u32; 4]; 2],
    depth: u32,
    rebound: bool,
    reentered: bool,
    shrink_outer_on_return: bool,
    events: Vec<u32>,
}

impl Fixture {
    fn new(input: [u32; 31]) -> Self {
        Self {
            lists: [
                input[7..11].try_into().unwrap(),
                input[11..15].try_into().unwrap(),
            ],
            input,
            depth: 0,
            rebound: false,
            reentered: false,
            shrink_outer_on_return: false,
            events: Vec::new(),
        }
    }
}

impl NodeCleanupHost for Fixture {
    type List = u32;
    type Listener = u32;
    type Interface = u32;
    type Error = Infallible;

    fn scene_listener_list(&mut self, _: &mut X87Stack) -> Result<(u32, u32), Infallible> {
        self.events.push(0x11af_0000 | self.depth);
        Ok((self.depth, self.input[1 + self.depth as usize]))
    }

    fn load_listener(
        &mut self,
        list: u32,
        index: u32,
        _: &mut X87Stack,
    ) -> Result<u32, Infallible> {
        Ok(self.lists[list as usize][index as usize])
    }

    fn listener_ordinal(&mut self, listener: u32, _: &mut X87Stack) -> Result<u32, Infallible> {
        self.events.push(0x4000_0000 | listener);
        if self.depth == 0 && !self.rebound && listener == self.input[3] {
            self.rebound = true;
            self.lists[0][self.input[4] as usize] = self.input[5];
        }
        Ok(self.input[15 + 2 * listener as usize])
    }

    fn query_interface(
        &mut self,
        listener: u32,
        iid: u32,
        _: &mut X87Stack,
    ) -> Result<Option<u32>, Infallible> {
        assert_eq!(iid, 0x16);
        self.events.push(0x1600_0000 | listener);
        let interface = self.input[16 + 2 * listener as usize];
        Ok((interface != NONE).then_some(interface))
    }

    fn release(&mut self, interface: u32, stack: &mut X87Stack) -> Result<(), Infallible> {
        self.events.push(0x1c00_0000 | interface);
        if self.depth == 0 && !self.reentered && interface == self.input[6] {
            self.reentered = true;
            self.depth = 1;
            let ordinal = self.input[0];
            let result = cleanup_11af0(self, stack, ordinal);
            self.depth = 0;
            if self.shrink_outer_on_return {
                self.input[1] = 0;
            }
            result?;
        }
        Ok(())
    }
}

fn run(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESPONSE);
    let input = std::array::from_fn(|i| word(bytes, 4 * i));
    let mut fixture = Fixture::new(input);
    let mut stack = initial_stack();
    let before = stack;
    cleanup_11af0(&mut fixture, &mut stack, input[0]).unwrap();
    assert_eq!(stack, before);
    assert!(fixture.events.len() <= 32);
    let reply = &mut bytes[REQUEST..];
    reply.fill(0);
    put(reply, 0, fixture.events.len() as u32);
    put(reply, 4, u32::from(stack.status));
    for (i, value) in fixture.lists.into_iter().flatten().enumerate() {
        put(reply, (2 + i) * 4, value);
    }
    for (i, value) in fixture.events.into_iter().enumerate() {
        put(reply, (10 + i) * 4, value);
    }
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_NODE_CLEANUP_ORACLE")
        .expect("set FPARKAN_CONTROL_NODE_CLEANUP_ORACLE");
    let dll = std::env::var_os("FPARKAN_CONTROL_DLL").expect("set FPARKAN_CONTROL_DLL");
    let mut command = Command::new(exe);
    command.arg(Path::new(&dll)).arg("--vectors");
    crate::oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

fn base() -> [u32; 31] {
    let mut input = [0; 31];
    input[0] = 42;
    input[3] = NONE;
    input[6] = NONE;
    for id in 0..8 {
        input[16 + 2 * id] = NONE;
    }
    input
}

fn bind(input: &mut [u32; 31], id: usize, ordinal: u32, interface: u32) {
    input[15 + 2 * id] = ordinal;
    input[16 + 2 * id] = interface;
}

fn fixed_cases() -> Vec<([u32; 31], [u32; 4], Vec<u32>)> {
    let mut cases = Vec::new();
    let input = base();
    cases.push((input, [0; 4], vec![0x11af_0000]));

    let mut input = base();
    input[1] = 2;
    input[7..9].copy_from_slice(&[0, 1]);
    cases.push((
        input,
        [0, 1, 0, 0],
        vec![0x11af_0000, 0x4000_0000, 0x4000_0001],
    ));

    let mut input = base();
    input[1] = 4;
    input[7..11].copy_from_slice(&[0, 1, 2, 3]);
    for (id, ordinal, interface) in [(0, 42, 5), (1, 42, NONE), (2, 42, 6), (3, 41, 7)] {
        bind(&mut input, id, ordinal, interface);
    }
    cases.push((
        input,
        [0, 1, 2, 3],
        vec![
            0x11af_0000,
            0x4000_0000,
            0x1600_0000,
            0x1c00_0005,
            0x4000_0001,
            0x1600_0001,
            0x4000_0002,
            0x1600_0002,
            0x1c00_0006,
            0x4000_0003,
        ],
    ));

    let mut input = base();
    input[1] = 2;
    input[3..6].copy_from_slice(&[0, 0, 1]);
    input[7..9].copy_from_slice(&[0, 1]);
    bind(&mut input, 0, 42, 0);
    bind(&mut input, 1, 99, 5);
    cases.push((
        input,
        [1, 1, 0, 0],
        vec![
            0x11af_0000,
            0x4000_0000,
            0x1600_0001,
            0x1c00_0005,
            0x4000_0001,
        ],
    ));

    let mut input = base();
    input[1] = 2;
    input[2] = 2;
    input[6] = 4;
    input[7..9].copy_from_slice(&[0, 1]);
    input[11..13].copy_from_slice(&[2, 3]);
    for (id, interface) in [(0, 4), (1, 5), (2, 6), (3, NONE)] {
        bind(&mut input, id, 42, interface);
    }
    cases.push((
        input,
        [0, 1, 0, 0],
        vec![
            0x11af_0000,
            0x4000_0000,
            0x1600_0000,
            0x1c00_0004,
            0x11af_0001,
            0x4000_0002,
            0x1600_0002,
            0x1c00_0006,
            0x4000_0003,
            0x1600_0003,
            0x4000_0001,
            0x1600_0001,
            0x1c00_0005,
        ],
    ));
    cases
}

#[test]
fn fixed_listener_sequences() {
    for (input, outer, events) in fixed_cases() {
        let mut bytes = packet(input);
        assert_eq!(run(&mut bytes), 0);
        let reply = &bytes[REQUEST..];
        assert_eq!(word(reply, 0), events.len() as u32);
        assert_eq!(word(reply, 4), 0);
        for (i, value) in outer.into_iter().enumerate() {
            assert_eq!(word(reply, (2 + i) * 4), value);
        }
        for i in 0..4 {
            assert_eq!(word(reply, (6 + i) * 4), input[11 + i]);
        }
        for i in 0..32 {
            assert_eq!(
                word(reply, (10 + i) * 4),
                events.get(i).copied().unwrap_or(0)
            );
        }
    }
}

#[test]
fn outer_count_and_list_remain_captured_across_reentry() {
    let (input, _, expected) = fixed_cases().pop().unwrap();
    let mut fixture = Fixture::new(input);
    fixture.shrink_outer_on_return = true;
    let mut stack = initial_stack();
    cleanup_11af0(&mut fixture, &mut stack, input[0]).unwrap();
    assert_eq!(fixture.input[1], 0);
    assert_eq!(fixture.events, expected);
}

struct FailingHost {
    fail: usize,
    calls: Vec<&'static str>,
}

impl FailingHost {
    fn step(&mut self, name: &'static str, stack: &mut X87Stack) -> Result<(), usize> {
        let index = self.calls.len();
        self.calls.push(name);
        stack.status += 1;
        if index == self.fail {
            Err(index)
        } else {
            Ok(())
        }
    }
}

impl NodeCleanupHost for FailingHost {
    type List = u32;
    type Listener = u32;
    type Interface = u32;
    type Error = usize;

    fn scene_listener_list(&mut self, stack: &mut X87Stack) -> Result<(u32, u32), usize> {
        self.step("list", stack)?;
        Ok((0, 1))
    }

    fn load_listener(&mut self, _: u32, _: u32, stack: &mut X87Stack) -> Result<u32, usize> {
        self.step("load", stack)?;
        Ok(1)
    }

    fn listener_ordinal(&mut self, _: u32, stack: &mut X87Stack) -> Result<u32, usize> {
        self.step("ordinal", stack)?;
        Ok(42)
    }

    fn query_interface(
        &mut self,
        _: u32,
        iid: u32,
        stack: &mut X87Stack,
    ) -> Result<Option<u32>, usize> {
        assert_eq!(iid, 0x16);
        self.step("query", stack)?;
        Ok(Some(2))
    }

    fn release(&mut self, _: u32, stack: &mut X87Stack) -> Result<(), usize> {
        self.step("release", stack)
    }
}

#[test]
fn errors_stop_at_the_callback_and_keep_its_effects() {
    let calls = ["list", "load", "ordinal", "load", "query", "release"];
    for fail in 0..calls.len() {
        let mut host = FailingHost {
            fail,
            calls: Vec::new(),
        };
        let mut stack = X87Stack::EMPTY;
        assert_eq!(cleanup_11af0(&mut host, &mut stack, 42), Err(fail));
        assert_eq!(host.calls, calls[..=fail]);
        assert_eq!(stack.status, (fail + 1) as u16);
    }
}

#[test]
#[ignore = "requires SHA-checked Control.dll and the x86 cleanup oracle"]
fn fixed_cleanup_matches_original() {
    let inputs: Vec<_> = fixed_cases()
        .into_iter()
        .map(|(input, _, _)| packet(input))
        .collect();
    for (i, (mut actual, (eax, expected))) in
        inputs.iter().cloned().zip(original(&inputs)).enumerate()
    {
        assert_eq!(run(&mut actual), eax, "case {i} EAX");
        assert_eq!(actual, expected, "case {i} state");
    }
}

#[test]
#[ignore = "requires SHA-checked Control.dll and the x86 cleanup oracle"]
fn generated_cleanup_matches_original() {
    let strategy = (
        any::<u32>(),
        0_u32..=4,
        0_u32..=4,
        0_u32..=8,
        0_u32..4,
        0_u32..8,
        0_u32..=8,
        any::<[u32; 8]>(),
        any::<[u32; 8]>(),
        any::<u8>(),
        any::<[u32; 8]>(),
    );
    crate::property::compare(
        "Control.dll RVA 0x11af0",
        crate::property::seed(0x11af0),
        1024,
        strategy,
        |(
            ordinal,
            outer,
            nested,
            rebind,
            slot,
            replacement,
            reenter,
            ids,
            ids2,
            matches,
            interfaces,
        )| {
            let mut input = base();
            input[0..7].copy_from_slice(&[
                ordinal,
                outer,
                nested,
                if rebind == 8 { NONE } else { rebind },
                slot,
                replacement,
                if reenter == 8 { NONE } else { reenter },
            ]);
            for i in 0..8 {
                input[7 + i] = ids[i] % 8;
                bind(
                    &mut input,
                    i,
                    if matches & (1 << i) != 0 {
                        ordinal
                    } else {
                        ordinal ^ 0x8000_0000
                    },
                    match interfaces[i] % 9 {
                        8 => NONE,
                        id => id,
                    },
                );
            }
            // Both arrays use the same ID domain, with independent contents.
            for i in 0..4 {
                input[11 + i] = ids2[i] % 8;
            }
            packet(input)
        },
        original,
        run,
    );
}
