use super::*;
use crate::control::damage_message::dispatcher::{
    damage_message_e980, DamageMessageImage, DamageMessageServices, DamageOwnerParts,
};
use std::num::NonZeroU32;

const BASE: u32 = 0x1000_0000;
const EXTERNAL: u32 = 0x2000_0000;
const ROW_BASE: u32 = 0x3000_0000;

struct Services {
    external: u32,
    rows: [[u32; ROW_WORDS]; ROWS],
    event: [u32; 6],
    touch: bool,
    calls: Vec<(u32, u32)>,
}

fn owner_word(owner: &DamageOwnerParts<'_>, offset: usize) -> u32 {
    let index = offset / 4;
    if index < owner.head.len() {
        owner.head[index]
    } else {
        owner.tail[index - owner.head.len()]
    }
}

impl DamageMessageServices for Services {
    type Error = ();

    fn read_byte(&mut self, address: u32) -> Result<u8, ()> {
        if address == EXTERNAL {
            return Ok(self.external as u8);
        }
        let offset = address.checked_sub(ROW_BASE).ok_or(())? as usize;
        if offset >= ROWS * ROW_WORDS * 4 {
            return Err(());
        }
        Ok(
            (self.rows[offset / (ROW_WORDS * 4)][(offset / 4) % ROW_WORDS] >> ((offset & 3) * 8))
                as u8,
        )
    }

    fn read_word(&mut self, address: u32) -> Result<u32, ()> {
        if address == EXTERNAL {
            return Ok(self.external);
        }
        let offset = address.checked_sub(ROW_BASE).ok_or(())? as usize;
        if offset % 4 != 0 || offset >= ROWS * ROW_WORDS * 4 {
            return Err(());
        }
        Ok(self.rows[offset / (ROW_WORDS * 4)][(offset / 4) % ROW_WORDS])
    }

    fn write_word(&mut self, address: u32, value: u32) -> Result<(), ()> {
        let offset = address.checked_sub(ROW_BASE).ok_or(())? as usize;
        if offset % 4 != 0 || offset >= ROWS * ROW_WORDS * 4 {
            return Err(());
        }
        self.rows[offset / (ROW_WORDS * 4)][(offset / 4) % ROW_WORDS] = value;
        Ok(())
    }

    fn notify_multiplier(
        &mut self,
        owner: &mut DamageOwnerParts<'_>,
        receiver: u32,
        selector: u32,
        value: &mut u32,
        stack: &mut X87Stack,
    ) -> Result<(), ()> {
        assert_ne!(receiver, 0);
        self.calls.push((0xb4, selector));
        self.event[0] += 1;
        self.event[1] = selector;
        self.event[2] = *value;
        self.event[3] = owner_word(owner, 0x660);
        self.event[4] = owner.head[0x590 / 4];
        if self.touch {
            stack.fld_m32(*value);
            self.event[5] = stack.fstp_m32();
        }
        *value ^= 0xa5a5_a5a5;
        Ok(())
    }

    fn notify_target(
        &mut self,
        owner: &mut DamageOwnerParts<'_>,
        receiver: u32,
        edx: u32,
        stack: &mut X87Stack,
    ) -> Result<(), ()> {
        self.calls.push((0x7f, receiver));
        self.event[0] += 1;
        self.event[1] = edx;
        self.event[2] = owner.head[0x54c / 4];
        self.event[3] = u32::from(self.touch);
        if self.touch {
            stack.fld_m32(edx);
            self.event[4] = stack.fstp_m32();
        }
        owner.head[0x54c / 4] ^= 0xa5a5_a5a5;
        Ok(())
    }

    fn maximum(
        &mut self,
        _: &mut DamageOwnerParts<'_>,
        ordinal: u32,
        _: &mut X87Stack,
        _: &mut u32,
    ) -> Result<u32, ()> {
        self.calls.push((0xc, ordinal));
        Ok(0x4080_0000)
    }

    fn apply_delta(
        &mut self,
        _: &mut DamageOwnerParts<'_>,
        ordinal: u32,
        delta: u32,
        accumulate: u32,
        _: &mut X87Stack,
        _: &mut u32,
    ) -> Result<(), ()> {
        assert_eq!(ordinal, 0);
        self.calls.push((0x10f30, delta));
        assert_eq!(accumulate, 1);
        Ok(())
    }

    fn cascade(
        &mut self,
        _: &mut DamageOwnerParts<'_>,
        ordinal: u32,
        effects: u32,
        _: &mut X87Stack,
        _: &mut u32,
    ) -> Result<(), ()> {
        self.calls.push((0x11130, ordinal));
        assert_eq!(effects, 1);
        Ok(())
    }
}

fn dispatch_packet(bytes: &mut [u8], selector: u32) -> u32 {
    let row_start = 16 + 4 * OWNER_WORDS;
    let mut owner: DamageMessageImage = std::array::from_fn(|i| word(bytes, 16 + 4 * i));
    let mut services = Services {
        external: word(bytes, 4),
        rows: std::array::from_fn(|i| {
            std::array::from_fn(|j| word(bytes, row_start + 4 * (i * ROW_WORDS + j)))
        }),
        event: [0; 6],
        touch: word(bytes, 12) != 0,
        calls: Vec::new(),
    };
    let mut stack = get_stack(&bytes[REQUEST - 108..REQUEST]);
    let mut errno = 0;
    let result = damage_message_e980(
        &mut owner,
        NonZeroU32::new(BASE).unwrap(),
        selector,
        EXTERNAL,
        &mut services,
        &mut stack,
        &mut errno,
    )
    .unwrap();
    assert_eq!(errno, 0);
    let out = &mut bytes[REQUEST..];
    put(out, 0, result);
    put(out, 4, services.external);
    for (i, value) in services
        .event
        .into_iter()
        .chain(owner)
        .chain(services.rows.into_iter().flatten())
        .enumerate()
    {
        put(out, 8 + 4 * i, value);
    }
    put_stack(&mut out[RESPONSE - 108..], &stack);
    0
}

#[test]
#[ignore = "requires SHA-checked x86 Control.dll oracle"]
fn dispatcher_matches_each_native_selector() {
    for selector in [0x31, 0x7f, 0xa2, 0xb3, 0xb4, 0, u32::MAX] {
        let mut inputs = Vec::new();
        for input in [0, 0x8000_0000, ONE, 0x4000_0000, 0x7f80_0001, 0x7fc1_2345] {
            for notify in [false, true] {
                for touch in [false, true] {
                    let mut bytes = packet(0, input, notify, touch, 2, ONE, input, X87Stack::EMPTY);
                    put(&mut bytes, 16 + 0x34, u32::from(notify));
                    put(&mut bytes, 16 + 0x38, u32::from(notify));
                    put(&mut bytes, 16 + 0x50, 4);
                    put(&mut bytes, 16 + 0x55c, ROW_BASE);
                    put(&mut bytes, 16 + 0x618, 1);
                    if !matches!(selector, 0x31 | 0x7f | 0xb4) {
                        put(&mut bytes, 0, selector);
                        put(&mut bytes, 8, 0);
                    }
                    inputs.push(bytes);
                }
            }
        }
        let mode = match selector {
            0x31 => Some("--amount-31"),
            0x7f => Some("--notify-7f"),
            0xb4 => None,
            _ => Some("--local"),
        };
        for (input, (_, expected)) in inputs.iter().zip(original_impl(&inputs, mode)) {
            let mut actual = input.clone();
            dispatch_packet(&mut actual, selector);
            assert_eq!(
                actual,
                expected,
                "selector {selector:#x}, input {}",
                oracle::hex(input)
            );
        }
    }
}

#[test]
fn selectors_share_owner_and_callbacks() {
    let mut owner: DamageMessageImage = [0; 0x668 / 4];
    owner[0x34 / 4] = 7;
    owner[0x38 / 4] = 8;
    owner[0x50 / 4] = 4;
    owner[0x55c / 4] = ROW_BASE;
    owner[0x560 / 4] = 1;
    owner[0x58c / 4] = 0x4080_0000;
    owner[0x590 / 4] = ONE;
    owner[0x660 / 4] = ONE;
    let mut services = Services {
        external: 0x4000_0000,
        rows: [[0; ROW_WORDS]; ROWS],
        event: [0; 6],
        touch: false,
        calls: Vec::new(),
    };
    services.rows[0][2] = ONE;
    let mut stack = X87Stack::EMPTY;
    let mut errno = 0;
    let base = NonZeroU32::new(BASE).unwrap();
    for selector in [0xa2, 0xb3, 0x7f, 0xb4] {
        assert_eq!(
            damage_message_e980(
                &mut owner,
                base,
                selector,
                EXTERNAL,
                &mut services,
                &mut stack,
                &mut errno
            ),
            Ok(1)
        );
    }
    assert_eq!(owner[0x5b0 / 4] & 0xff, 0);
    assert_eq!(owner[0x65c / 4] & 0xff, 1);
    assert_eq!(owner[0x54c / 4], 0x4000_0000 ^ 0xa5a5_a5a5);
    assert_eq!(owner[0x660 / 4], 0x4000_0000);
    assert_eq!(services.rows[0][2], 0x4000_0000);
    assert_eq!(services.calls, [(0x7f, 7), (0xb4, 0x11)]);
    assert_eq!(
        damage_message_e980(
            &mut owner,
            base,
            0x31,
            EXTERNAL,
            &mut services,
            &mut stack,
            &mut errno
        ),
        Ok(1)
    );
    assert_eq!(
        &services.calls[2..],
        &[(0xc, 0), (0x10f30, 0x4000_0000), (0x11130, 0)]
    );
    assert_eq!(errno, 0);
}
