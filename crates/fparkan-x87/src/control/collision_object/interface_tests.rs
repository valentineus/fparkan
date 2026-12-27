use super::{query::query_collision_1f4e0, target::set_collision_target_1fe20};
use crate::{
    control::damage_message::dispatcher::{
        damage_message_e980, DamageMessageImage, DamageMessageServices, DamageOwnerParts,
    },
    oracle, property, X87Stack,
};
use proptest::prelude::*;
use std::{num::NonZeroU32, path::PathBuf, process::Command};

const OBJECT: u32 = 0x1000_0000;
const OWNER: u32 = 0x2000_0000;
const EXTERNAL: u32 = 0x3000_0000;
const REQUEST: usize = 7 * 4;
const OBJECT_WORDS: usize = 0x68 / 4;
const OWNER_WORDS: usize = 0x668 / 4;
const RESPONSE: usize = (4 + OBJECT_WORDS + OWNER_WORDS) * 4;

fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

struct Services {
    object: [u32; OBJECT_WORDS],
    external: u32,
}

impl DamageMessageServices for Services {
    type Error = ();

    fn read_byte(&mut self, _: u32) -> Result<u8, ()> {
        Err(())
    }
    fn read_word(&mut self, address: u32) -> Result<u32, ()> {
        match address {
            EXTERNAL => Ok(self.external),
            a if a == OBJECT + 0x28 => Ok(self.object[0x28 / 4]),
            _ => Err(()),
        }
    }
    fn write_word(&mut self, _: u32, _: u32) -> Result<(), ()> {
        Err(())
    }
    fn notify_multiplier(
        &mut self,
        _: &mut DamageOwnerParts<'_>,
        _: u32,
        _: u32,
        _: &mut u32,
        _: &mut X87Stack,
    ) -> Result<(), ()> {
        Err(())
    }
    fn notify_target(
        &mut self,
        _: &mut DamageOwnerParts<'_>,
        receiver: u32,
        edx: u32,
        _: &mut X87Stack,
    ) -> Result<(), ()> {
        if receiver != OBJECT {
            return Err(());
        }
        set_collision_target_1fe20(&mut self.object[0x28 / 4], edx);
        Ok(())
    }
    fn maximum(
        &mut self,
        _: &mut DamageOwnerParts<'_>,
        _: u32,
        _: &mut X87Stack,
        _: &mut u32,
    ) -> Result<u32, ()> {
        Err(())
    }
    fn apply_delta(
        &mut self,
        _: &mut DamageOwnerParts<'_>,
        _: u32,
        _: u32,
        _: u32,
        _: &mut X87Stack,
        _: &mut u32,
    ) -> Result<(), ()> {
        Err(())
    }
    fn cascade(
        &mut self,
        _: &mut DamageOwnerParts<'_>,
        _: u32,
        _: u32,
        _: &mut X87Stack,
        _: &mut u32,
    ) -> Result<(), ()> {
        Err(())
    }
}

fn packet(
    mode: u32,
    iid: u32,
    value: u32,
    initial: u32,
    alias: u32,
    notify: bool,
    seed: u32,
) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    for (i, value) in [mode, iid, value, initial, alias, u32::from(notify), seed]
        .into_iter()
        .enumerate()
    {
        put(&mut bytes, i * 4, value);
    }
    bytes
}

fn run(bytes: &mut [u8]) -> u32 {
    let (mode, iid, value, initial, alias, notify, seed) = (
        word(bytes, 0),
        word(bytes, 4),
        word(bytes, 8),
        word(bytes, 12),
        word(bytes, 16),
        word(bytes, 20),
        word(bytes, 24),
    );
    let mut owner: DamageMessageImage =
        std::array::from_fn(|i| seed.wrapping_add((i as u32).wrapping_mul(0x9e37_79b9)));
    if notify != 0 {
        if mode == 2 {
            assert_eq!(
                query_collision_1f4e0(OBJECT + 4, 0x28, |receiver| {
                    owner[0x34 / 4] = receiver;
                    Ok::<_, ()>(())
                }),
                Ok(1)
            );
        } else {
            owner[0x34 / 4] = OBJECT;
        }
    } else {
        owner[0x34 / 4] = 0;
    }
    let mut services = Services {
        object: std::array::from_fn(|i| seed.rotate_left(i as u32)),
        external: value,
    };
    services.object[0x28 / 4] = initial;
    let input = match alias {
        0 => EXTERNAL,
        1 => {
            owner[0x54c / 4] = value;
            OWNER + 0x54c
        }
        2 => {
            services.object[0x28 / 4] = value;
            OBJECT + 0x28
        }
        3 => {
            owner[0x5b0 / 4] = value;
            OWNER + 0x5b0
        }
        _ => panic!("invalid alias"),
    };
    let before_owner = owner;
    let before_object = services.object;
    let mut out = seed;
    let result = match mode {
        0 => query_collision_1f4e0(OBJECT + 4, iid, |value| {
            out = value;
            Ok::<_, ()>(())
        })
        .unwrap(),
        1 => {
            set_collision_target_1fe20(&mut services.object[0x28 / 4], value);
            seed
        }
        2 => {
            let mut stack = X87Stack::EMPTY;
            let mut errno = 0;
            let result = damage_message_e980(
                &mut owner,
                NonZeroU32::new(OWNER).unwrap(),
                0x7f,
                input,
                &mut services,
                &mut stack,
                &mut errno,
            )
            .unwrap();
            assert_eq!(stack.status, X87Stack::EMPTY.status);
            assert_eq!(stack.tags, X87Stack::EMPTY.tags);
            assert_eq!(stack.st, X87Stack::EMPTY.st);
            assert_eq!(errno, 0);
            result
        }
        _ => panic!("invalid mode"),
    };
    put(bytes, REQUEST, result);
    put(bytes, REQUEST + 4, out);
    put(bytes, REQUEST + 8, services.object[0x28 / 4]);
    put(bytes, REQUEST + 12, 1);
    for (i, (before, after)) in before_object
        .into_iter()
        .zip(services.object)
        .chain(before_owner.into_iter().zip(owner))
        .enumerate()
    {
        put(bytes, REQUEST + 16 + i * 4, before ^ after);
    }
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_COLLISION_INTERFACE_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-collision-interface.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("AniMesh.dll"));
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
#[ignore = "requires SHA-checked x86 Control.dll oracle"]
fn query_and_target_match_original() {
    let mut inputs = Vec::new();
    for mode in 0..=2 {
        for iid in [0, 0x28, 1, u32::MAX] {
            for value in [0, 0x8000_0000, 0x7f80_0001, u32::MAX] {
                for alias in 0..=3 {
                    for notify in [false, true] {
                        inputs.push(packet(mode, iid, value, !value, alias, notify, 0x1234_5678));
                    }
                }
            }
        }
    }
    for batch in inputs.chunks(64) {
        for (input, (_, expected)) in batch.iter().zip(original(batch)) {
            let mut actual = input.clone();
            run(&mut actual);
            assert_eq!(actual, expected, "input {}", oracle::hex(input));
        }
    }
}

#[test]
#[ignore = "requires SHA-checked x86 Control.dll oracle"]
fn query_and_target_property() {
    property::compare(
        "Control.dll +1f4e0 / +1fe20 / +e980 selector 0x7f",
        property::seed(0x1f4e0),
        1024,
        (
            0u32..=2,
            prop_oneof![Just(0), Just(0x28), Just(1), Just(u32::MAX), any::<u32>()],
            any::<u32>(),
            any::<u32>(),
            0u32..=3,
            any::<bool>(),
            any::<u32>(),
        ),
        |(mode, iid, value, initial, alias, notify, seed)| {
            packet(mode, iid, value, initial, alias, notify, seed)
        },
        original,
        run,
    );
}
