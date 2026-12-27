use super::query_owner_77f0;
use crate::{
    control::{
        owner_init::{initialize_interfaces_7830_4_0, ControlInitHost, ControlInitImage},
        owner_query::query_owner_76f0,
    },
    oracle, X87Stack,
};
use std::{num::NonZeroU32, path::PathBuf, process::Command};

const OWNER: u32 = 0x1000_0000;
const OUTER: u32 = 0x2000_0000;
const REQUEST: usize = 8 * 4;
const RESPONSE: usize = 108;

fn packet(words: [u32; 8]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(REQUEST + RESPONSE);
    for word in words {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.resize(REQUEST + RESPONSE, 0);
    bytes
}

fn run(bytes: &mut [u8]) -> u32 {
    let words: Vec<_> = bytes[..REQUEST]
        .chunks_exact(4)
        .map(|word| u32::from_le_bytes(word.try_into().unwrap()))
        .collect();
    let [selector, field, initial, outer, status, write, value, fp]: [u32; 8] =
        words.try_into().unwrap();
    let mut output = initial;
    let mut stack = X87Stack::EMPTY;
    stack.st = std::array::from_fn(|i| std::array::from_fn(|j| (i * 10 + j + 1) as u8));
    stack.fld_m32(0x3f80_0000);
    let mut seen = 0;
    let mut seen_selector = 0;
    let mut seen_initial = 0;
    let result = query_owner_77f0(
        OWNER,
        if outer == 0 { 0 } else { OUTER },
        selector,
        &mut output,
        &mut stack,
        |receiver, selector, output, stack| {
            if outer == 0 {
                assert_eq!(receiver, OWNER + 0x14);
                Ok::<_, ()>(query_owner_76f0(receiver, selector, field, output))
            } else {
                assert_eq!(receiver, OUTER);
                seen += 1;
                seen_selector = selector;
                seen_initial = *output;
                if write != 0 {
                    *output = value;
                }
                stack.fld_m32(fp);
                Ok(status)
            }
        },
    )
    .unwrap();
    for (dst, word) in bytes[REQUEST..REQUEST + 20].chunks_exact_mut(4).zip([
        result,
        output,
        seen,
        seen_selector,
        seen_initial,
    ]) {
        dst.copy_from_slice(&word.to_le_bytes());
    }
    let fp = &mut bytes[REQUEST + 20..];
    fp[..2].copy_from_slice(&0x007f_u16.to_le_bytes());
    fp[2..4].copy_from_slice(&stack.status.to_le_bytes());
    fp[4..6].copy_from_slice(&stack.tags.to_le_bytes());
    for (dst, register) in fp[6..86].chunks_exact_mut(10).zip(stack.st) {
        dst.copy_from_slice(&register);
    }
    fp[86..].fill(0);
    0
}

fn cases() -> Vec<Vec<u8>> {
    let mut cases = Vec::new();
    for selector in (0..=0x205).chain([0x206, 0x7fff_ffff, 0x8000_0000, u32::MAX]) {
        for field in [0, 0x2468_ace0] {
            cases.push(packet([selector, field, 0x8765_4321, 0, 0, 0, 0, 0]));
        }
    }
    for selector in [0, 7, 0x16, 0x204, u32::MAX] {
        for write in [0, 1] {
            for fp in [0, 0x8000_0000, 0x3fc0_0000, 0xc000_0000] {
                for status in [0, 1, 0x89ab_cdef] {
                    cases.push(packet([
                        selector,
                        0x2468_ace0,
                        0x8765_4321,
                        1,
                        status,
                        write,
                        0x1357_9bdf,
                        fp,
                    ]));
                }
            }
        }
    }
    cases
}

#[test]
fn dispatch_propagates_the_selected_call_and_its_effects() {
    for (outer, receiver) in [(0, 0x12), (OUTER, OUTER)] {
        let mut output = 0x1234;
        let mut stack = X87Stack::EMPTY;
        let result = query_owner_77f0(
            0xffff_fffe,
            outer,
            u32::MAX,
            &mut output,
            &mut stack,
            |actual_receiver, selector, output, stack| {
                assert_eq!(
                    (actual_receiver, selector, *output),
                    (receiver, u32::MAX, 0x1234)
                );
                *output = 0x5678;
                stack.fld_m32(0x3f80_0000);
                Ok::<_, ()>(0x89ab_cdef)
            },
        );
        assert_eq!(result, Ok(0x89ab_cdef));
        assert_eq!(output, 0x5678);
        assert_eq!(stack.fstp_m32(), 0x3f80_0000);
    }
    let mut output = 7;
    let mut stack = X87Stack::EMPTY;
    let result = query_owner_77f0(OWNER, 0, 6, &mut output, &mut stack, |_, _, out, _| {
        *out = 9;
        Err("query")
    });
    assert_eq!(result, Err("query"));
    assert_eq!(output, 9);
}

struct LocalInit {
    calls: Vec<u32>,
}

impl ControlInitHost for LocalInit {
    type Error = ();

    fn query(
        &mut self,
        owner: &mut ControlInitImage,
        selector: u32,
        offset: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error> {
        let outer = owner[0x18 / 4];
        let field = owner[0x4c / 4];
        let mut output = owner[offset as usize / 4];
        query_owner_77f0(
            OWNER,
            outer,
            selector,
            &mut output,
            stack,
            |receiver, selector, out, _| {
                self.calls.push(selector);
                assert_eq!(receiver, OWNER + 0x14);
                Ok(query_owner_76f0(receiver, selector, field, out))
            },
        )?;
        owner[offset as usize / 4] = output;
        Ok(())
    }

    fn get_queue(
        &mut self,
        _: &mut ControlInitImage,
        _: &mut X87Stack,
    ) -> Result<u32, Self::Error> {
        Ok(0)
    }

    fn get_world(
        &mut self,
        _: &mut ControlInitImage,
        _: &mut X87Stack,
    ) -> Result<u32, Self::Error> {
        Ok(0)
    }

    fn device(&mut self, _: u32, _: u32) -> Result<&mut [u32; 18], Self::Error> {
        Err(())
    }
}

#[test]
fn local_query_resolves_initialization_owner_slot() {
    let mut owner = [0; 0x5c4 / 4];
    let mut host = LocalInit { calls: Vec::new() };
    let mut stack = X87Stack::EMPTY;
    initialize_interfaces_7830_4_0(
        &mut owner,
        NonZeroU32::new(OWNER).unwrap(),
        &mut host,
        &mut stack,
    )
    .unwrap();
    assert_eq!(
        host.calls,
        [6, 0xb, 0x18, 0x20, 0x201, 0x10, 0x28, 0x204, 0x13, 0x29]
    );
    assert_eq!(owner[0x38 / 4], OWNER + 0xc);
    assert_eq!(owner[0x1b8 / 4], OWNER);
}

#[test]
#[ignore = "requires the x86 Control.dll oracle built by build-control-owner-dispatch.ps1"]
fn native_local_and_outer_dispatch() {
    let exe = std::env::var_os("FPARKAN_CONTROL_OWNER_DISPATCH_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-owner-route.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Control.dll"));
    let inputs = cases();
    let expected = oracle::standalone_results(command, REQUEST, RESPONSE, &inputs);
    for (i, (input, (eax, native))) in inputs.iter().zip(expected).enumerate() {
        let mut actual = input.clone();
        assert_eq!(run(&mut actual), eax, "case {i}");
        assert_eq!(actual, native, "Control.dll +0x77f0 case {i}: {input:02x?}");
    }
}
