use super::*;
use std::convert::Infallible;

struct Host {
    mutation: u32,
    replacement_now: u32,
    replacement_rng: u32,
    calls: Vec<u32>,
}

impl PhysicalScheduleHost for Host {
    type Error = Infallible;

    fn update_devices_12a40(
        &mut self,
        seconds: u32,
        clock: &mut BodyClock,
        rng: &mut [u32; 3],
        _: &mut X87Stack,
    ) -> Result<(), Infallible> {
        assert!(self.calls.is_empty());
        self.calls.push(seconds);
        if self.mutation & 1 != 0 {
            clock.now = self.replacement_now;
            rng[0] = self.replacement_rng;
        }
        Ok(())
    }

    fn update_contacts_2d340(
        &mut self,
        seconds: u32,
        clock: &mut BodyClock,
        _: &mut [u32; 3],
        _: &mut X87Stack,
    ) -> Result<(), Infallible> {
        assert_eq!(self.calls, [seconds]);
        self.calls.push(seconds);
        if self.mutation & 2 != 0 {
            clock.now = self.replacement_now;
        }
        Ok(())
    }
}

const REQUEST: usize = 152;
const RESPONSE: usize = 144;

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn put_stack(bytes: &mut [u8], stack: &X87Stack) {
    put(bytes, 0, 0x007f);
    put(bytes, 4, u32::from(stack.status));
    put(bytes, 8, u32::from(stack.tags));
    bytes[28..108].copy_from_slice(stack.st.as_flattened());
}

fn read_stack(bytes: &[u8]) -> X87Stack {
    X87Stack {
        status: word(bytes, 4) as u16,
        tags: word(bytes, 8) as u16,
        st: std::array::from_fn(|i| bytes[28 + i * 10..38 + i * 10].try_into().unwrap()),
    }
}

fn packet(fields: [u32; 11]) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    for (i, field) in fields.into_iter().enumerate() {
        put(&mut bytes, i * 4, field);
    }
    put_stack(&mut bytes[44..REQUEST], &X87Stack::EMPTY);
    bytes
}

fn run_packet(bytes: &mut [u8]) -> u32 {
    let mut clock = BodyClock {
        enabled: 1,
        now: word(bytes, 0),
        elapsed: 0,
        baseline: word(bytes, 8),
    };
    let now = word(bytes, 4);
    let mut rng = [word(bytes, 20), word(bytes, 24), word(bytes, 28)];
    let mut host = Host {
        mutation: word(bytes, 32),
        replacement_now: word(bytes, 36),
        replacement_rng: word(bytes, 40),
        calls: Vec::new(),
    };
    let mut stack = read_stack(&bytes[44..REQUEST]);
    // The fixture enters +0xbcf0 with a valid positive clock delta. Execute
    // its initial floating-point instructions before the isolated tail.
    stack.fld_m32(now);
    stack.fsub_m32(clock.now);
    clock.elapsed = stack.fst_m32();
    assert_eq!(stack.fcomp_m32(0x3f80_0000) & C0, 0);
    clock.now = now;
    let outstanding = word(bytes, 12);
    let interval = word(bytes, 16);
    schedule_physical_tick_c74a(
        &mut clock,
        outstanding,
        interval,
        &mut rng,
        &mut stack,
        &mut host,
    )
    .unwrap();
    let output = &mut bytes[REQUEST..];
    for (i, value) in [
        clock.now,
        clock.elapsed,
        clock.baseline,
        rng[0],
        rng[1],
        rng[2],
        host.calls.len() as u32,
        host.calls.first().copied().unwrap_or(0),
        host.calls.get(1).copied().unwrap_or(0),
    ]
    .into_iter()
    .enumerate()
    {
        put(output, i * 4, value);
    }
    put_stack(&mut output[36..], &stack);
    0
}

fn oracle_command() -> std::process::Command {
    let exe = std::env::var_os("FPARKAN_CONTROL_PHYSICAL_TICK_ORACLE").expect("oracle executable");
    let dll = std::env::var_os("FPARKAN_CONTROL_DLL").expect("Control.dll path");
    let mut command = std::process::Command::new(exe);
    command.arg(dll);
    command
}

#[test]
fn scheduling_updates_the_clock_after_both_callbacks() {
    let mut bytes = packet([
        0,
        0x447a_0000,
        0,
        1,
        0x437a_0000,
        123,
        0,
        0,
        3,
        0x44fa_0000,
        55,
    ]);
    run_packet(&mut bytes);
    let output = &bytes[REQUEST..];
    assert_eq!(word(output, 0), 0x44fa_0000);
    assert_eq!(word(output, 8), 0x44fa_0000);
    assert_eq!(word(output, 12), 55);
    assert_eq!(word(output, 24), 2);
    assert_eq!(word(output, 28), 0x3f80_0000);
    assert_eq!(word(output, 32), 0x3f80_0000);
}

#[test]
fn callbacks_share_the_stack_and_failure_preserves_the_old_baseline() {
    struct StackHost {
        fail: bool,
        observed: bool,
    }
    impl PhysicalScheduleHost for StackHost {
        type Error = ();

        fn update_devices_12a40(
            &mut self,
            _: u32,
            _: &mut BodyClock,
            _: &mut [u32; 3],
            stack: &mut X87Stack,
        ) -> Result<(), ()> {
            stack.fld_m32(0x3f80_0000);
            if self.fail {
                Err(())
            } else {
                Ok(())
            }
        }

        fn update_contacts_2d340(
            &mut self,
            _: u32,
            _: &mut BodyClock,
            _: &mut [u32; 3],
            stack: &mut X87Stack,
        ) -> Result<(), ()> {
            assert_eq!(stack.fstp_m32(), 0x3f80_0000);
            self.observed = true;
            Ok(())
        }
    }

    for fail in [false, true] {
        let mut clock = BodyClock {
            enabled: 1,
            now: 0x447a_0000,
            elapsed: 0,
            baseline: 0,
        };
        let mut rng = [123, 0, 0];
        let mut stack = X87Stack::EMPTY;
        let mut host = StackHost {
            fail,
            observed: false,
        };
        let result = schedule_physical_tick_c74a(
            &mut clock,
            1,
            0x437a_0000,
            &mut rng,
            &mut stack,
            &mut host,
        );
        assert_eq!(result.is_err(), fail);
        assert_eq!(host.observed, !fail);
        assert_ne!(rng[0], 123);
        assert_eq!(clock.baseline, if fail { 0 } else { clock.now });
        if fail {
            assert_eq!(stack.fstp_m32(), 0x3f80_0000);
        }
    }
}

#[test]
#[ignore = "requires the SHA-checked x86 control_physical_tick oracle and GOG Control.dll"]
fn fixed_physical_schedule_matches_native() {
    let inputs = vec![
        packet([0, 0x447a_0000, 0, 0, 0x437a_0000, 123, 0, 0, 0, 0, 0]),
        packet([
            0,
            0x447a_0000,
            0x447a_0000,
            0,
            0x437a_0000,
            123,
            0,
            0,
            0,
            0,
            0,
        ]),
        packet([
            0,
            0x447a_0000,
            0x447a_0000,
            1,
            0x437a_0000,
            123,
            0,
            0,
            3,
            0x44fa_0000,
            55,
        ]),
        packet([
            0,
            0x447a_0000,
            0,
            0,
            0x7f80_1234,
            0xffff_ffff,
            0,
            1,
            0,
            0,
            0,
        ]),
    ];
    let results = crate::oracle::standalone_results(oracle_command(), REQUEST, RESPONSE, &inputs);
    for (mut input, (_, expected)) in inputs.into_iter().zip(results) {
        run_packet(&mut input);
        assert_eq!(input, expected);
    }
}

#[test]
#[ignore = "requires the SHA-checked x86 control_physical_tick oracle and GOG Control.dll"]
fn physical_schedule_matches_native_properties() {
    use proptest::prelude::*;
    let cases = (
        2_u32..=100_000,
        prop::sample::select(vec![0_u32, 1, 2, 3]),
        prop::sample::select(vec![0, 0x8000_0000, 0x437a_0000, 0x7f80_0000, 0x7f80_1234]),
        any::<u32>(),
        any::<u32>(),
        any::<u32>(),
        any::<bool>(),
    );
    crate::property::compare(
        "Control.dll RVA 0xbcf0, scheduling +0xc74a",
        crate::property::seed(0xc74a),
        1024,
        cases,
        |(now, mutation, interval, rng, replacement, baseline_bits, due)| {
            let now = (now as f32).to_bits();
            let baseline = if due { 0 } else { baseline_bits };
            packet([
                0,
                now,
                baseline,
                u32::from(due),
                interval,
                rng,
                !rng,
                rng.rotate_left(3),
                mutation,
                replacement,
                !replacement,
            ])
        },
        |inputs| crate::oracle::standalone_results(oracle_command(), REQUEST, RESPONSE, inputs),
        run_packet,
    );
}
