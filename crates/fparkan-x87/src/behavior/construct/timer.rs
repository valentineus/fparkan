//! Behavior's two timer fields in 64 ms units.

use super::copy::{read, write};
use crate::{ngi32::driver::Heap, X87Stack};

fn check_write(heap: &Heap, address: u32, length: u32, site: u32) {
    for offset in 0..length {
        let at = address.checked_add(offset).unwrap_or(0);
        if at == 0 || !heap.is_writable(at) {
            panic!("Behavior.dll RVA {site:#x}: write to unmapped address {at:#x}");
        }
    }
}

fn convert_top(heap: &mut Heap, stack: &mut X87Stack, scratch: u32) -> u32 {
    // +0x1000 performs FISTP qword into the shared scratch, then loads EAX.
    // A memory fault leaves the x87 stack and the entire destination intact.
    check_write(heap, scratch, 8, 0x1000);
    let value = stack.fistp_m64() as u64;
    write(heap, scratch, value as u32, 0x1000);
    write(heap, scratch.wrapping_add(4), (value >> 32) as u32, 0x1000);
    read(heap, scratch, 0x1006)
}

pub(super) fn write_word(heap: &mut Heap, address: u32, value: u16, site: u32) {
    check_write(heap, address, 2, site);
    for (i, byte) in value.to_le_bytes().into_iter().enumerate() {
        if let Err(address) = heap.try_store_u8(address.wrapping_add(i as u32), byte) {
            panic!("Behavior.dll RVA {site:#x}: write to unmapped address {address:#x}");
        }
    }
}

/// Behavior.dll +0xdf60. The shared conversion scratch and x87 state remain
/// visible after both FISTP operations.
pub fn configure_df60(
    heap: &mut Heap,
    stack: &mut X87Stack,
    destination: u32,
    first: u32,
    second: u32,
    image: u32,
) -> u32 {
    configure_arguments(
        heap,
        stack,
        destination,
        Argument::Value(first),
        Argument::Value(second),
        image,
    )
}

enum Argument {
    Value(u32),
    Slot(u32),
}

impl Argument {
    fn read(self, heap: &Heap, site: u32) -> u32 {
        match self {
            Self::Value(value) => value,
            Self::Slot(address) => read(heap, address, site),
        }
    }
}

/// The same +0xdf60 with live argument slots, read at their native loads.
pub(crate) fn configure_df60_from_slots(
    heap: &mut Heap,
    stack: &mut X87Stack,
    destination: u32,
    first: u32,
    second: u32,
    image: u32,
) -> u32 {
    configure_arguments(
        heap,
        stack,
        destination,
        Argument::Slot(first),
        Argument::Slot(second),
        image,
    )
}

fn configure_arguments(
    heap: &mut Heap,
    stack: &mut X87Stack,
    destination: u32,
    first: Argument,
    second: Argument,
    image: u32,
) -> u32 {
    stack.fld_m32(first.read(heap, 0xdf60));
    let scale = read(heap, image.wrapping_add(0x59670), 0xdf64);
    stack.fmul_m32(scale);
    write(heap, destination, 0, 0xdf6d);
    let scratch = image.wrapping_add(0x5d0e0);
    let first = convert_top(heap, stack, scratch);
    stack.fld_m32(second.read(heap, 0xdf78));
    let scale = read(heap, image.wrapping_add(0x59670), 0xdf7c);
    stack.fmul_m32(scale);
    write_word(
        heap,
        destination.wrapping_add(4),
        (first >> 6) as u16,
        0xdf85,
    );
    let second = convert_top(heap, stack, scratch);
    write_word(
        heap,
        destination.wrapping_add(6),
        (second >> 6) as u16,
        0xdf91,
    );
    destination
}

#[cfg(test)]
mod tests;
