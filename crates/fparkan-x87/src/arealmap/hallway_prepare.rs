//! Preparation of the materialized HallWay rows.

use super::player::event_arrays::clear_array_2b30;
use crate::ngi32::driver::Heap;

pub mod record_lifetime;
pub mod records;

/// Entry registers and the address of the caller's return address.
#[derive(Clone, Copy, Debug)]
pub struct HallwayPrepareFrame {
    pub image: u32,
    pub esp: u32,
    pub ebx: u32,
    pub esi: u32,
    pub edi: u32,
    pub ebp: u32,
}

/// Callee-saved registers and the return address after the native epilogue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HallwayPrepareReturn {
    pub eax: u32,
    pub ebx: u32,
    pub esi: u32,
    pub edi: u32,
    pub ebp: u32,
    pub esp: u32,
    pub eip: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub enum HallwayPrepareError<E> {
    /// The target has no implementation at this boundary.
    Unported { site: u32, target: u32 },
    /// A native exception from a modeled call.
    Exception(E),
    /// An exception occurred while unwinding another exception.
    Unwind {
        cause: Box<Self>,
        cleanup: Box<Self>,
    },
}

/// The live array insertion and CRT deallocation boundaries.
pub trait HallwayPrepareHost {
    type Exception;

    fn insert_c8c0(
        &mut self,
        heap: &mut Heap,
        fs: &mut u32,
        receiver: u32,
        method: u32,
        record: u32,
        count: u32,
        index: u32,
    ) -> Result<u32, HallwayPrepareError<Self::Exception>>;

    fn delete_2e1ce(
        &mut self,
        heap: &mut Heap,
        fs: &mut u32,
        allocation: u32,
        site: u32,
    ) -> Result<(), HallwayPrepareError<Self::Exception>>;
}

// A native word store can cross adjacent writable mappings.
fn store_half(heap: &mut Heap, address: u32, value: u16, site: u32) {
    for offset in 0..2 {
        let at = address.checked_add(offset).unwrap_or(0);
        assert!(
            at != 0 && heap.is_writable(at),
            "ArealMap.dll RVA {site:#x}: write to unmapped or read-only address {at:#x}"
        );
    }
    for (offset, byte) in value.to_le_bytes().into_iter().enumerate() {
        heap.set_byte(address + offset as u32, byte, site);
    }
}

/// ArealMap.dll RVA 0xc080. The remaining bytes of the record are untouched.
pub fn construct_record_header_c080(heap: &mut Heap, this: u32) -> u32 {
    store_half(heap, this, 0xfff0, 0xc082);
    store_half(heap, this.wrapping_add(2), 0xffff, 0xc087);
    if let Err(address) = heap.try_store_u32(this.wrapping_add(4), u32::MAX) {
        panic!("ArealMap.dll RVA 0xc08d: write to unmapped or read-only address {address:#x}");
    }
    this
}

/// ArealMap.dll RVA 0x6d20. Used by the unwind handler for the temporary record.
pub fn destroy_record_6d20<H: HallwayPrepareHost>(
    heap: &mut Heap,
    fs: &mut u32,
    record: u32,
    image: u32,
    host: &mut H,
) -> Result<(), HallwayPrepareError<H::Exception>> {
    let descriptor = record.wrapping_add(0x24);
    heap.set_word(descriptor, image.wrapping_add(0x392a8), 0x6d23);
    let allocation = heap.word(descriptor.wrapping_add(0xc), 0x6d2a);
    if allocation != 0 {
        host.delete_2e1ce(heap, fs, allocation, 0x6d32)?;
    }
    for (offset, site) in [(0xc, 0x6d3a), (8, 0x6d41), (4, 0x6d48)] {
        heap.set_word(descriptor.wrapping_add(offset), 0, site);
    }
    Ok(())
}

/// ArealMap.dll RVA 0x9ef0. Postprocess materialized HallWay rows.
///
/// The scratch frame, owner, rows, and callback memory share one heap.
/// `fs` is the current exception-chain head. An unported target stops at
/// the call boundary. A modeled exception runs the native temporary cleanup.
pub fn prepare_hallway_9ef0<H: HallwayPrepareHost>(
    heap: &mut Heap,
    fs: &mut u32,
    this: u32,
    frame: HallwayPrepareFrame,
    host: &mut H,
) -> Result<HallwayPrepareReturn, HallwayPrepareError<H::Exception>> {
    let sp = frame.esp;
    heap.set_word(sp.wrapping_sub(4), u32::MAX, 0x9ef0);
    heap.set_word(
        sp.wrapping_sub(8),
        frame.image.wrapping_add(0x3786d),
        0x9ef2,
    );
    heap.set_word(sp.wrapping_sub(0xc), *fs, 0x9efd);
    *fs = sp.wrapping_sub(0xc);
    heap.set_word(sp.wrapping_sub(0x50), frame.esi, 0x9f08);
    heap.set_word(sp.wrapping_sub(0x54), frame.edi, 0x9f09);

    let receiver = this.wrapping_add(0x44);
    let table = heap.word(receiver, 0x9f0c);
    let clear = heap.word(table.wrapping_add(4), 0x9f12);
    if clear != frame.image.wrapping_add(0x2b30) {
        return Err(HallwayPrepareError::Unported {
            site: 0x9f12,
            target: clear,
        });
    }
    heap.set_word(
        sp.wrapping_sub(0x58),
        frame.image.wrapping_add(0x9f15),
        0x9f12,
    );
    clear_array_2b30(heap, receiver);

    let mut count = heap.word(this.wrapping_add(0x20), 0x9f15);
    let temp = sp.wrapping_sub(0x44);
    let locals = sp.wrapping_sub(0x5c);
    heap.set_word(locals.wrapping_add(0x10), 0, 0x9f1c);
    let positive = (count as i32) > 0;
    if positive {
        heap.set_word(sp.wrapping_sub(0x58), frame.ebx, 0x9f28);
        let mut rows = heap.word(this.wrapping_add(0x28), 0x9f29);
        heap.set_word(sp.wrapping_sub(0x5c), frame.ebp, 0x9f2c);
        heap.set_word(locals.wrapping_add(0x14), 0, 0x9f2d);
        let mut offset = 0_u32;
        loop {
            let flags = heap.word(rows.wrapping_add(offset).wrapping_add(0x10), 0x9f31);
            if flags & 0x60005 == 0 {
                heap.set_word(
                    rows.wrapping_add(offset).wrapping_add(0x58),
                    u32::MAX,
                    0x9ff7,
                );
            } else {
                let previous = heap.word(this.wrapping_add(0x48), 0x9f3f);
                heap.set_word(
                    locals.wrapping_sub(4),
                    frame.image.wrapping_add(0x9f4b),
                    0x9f46,
                );
                construct_record_header_c080(heap, locals.wrapping_add(0x2c));
                for (at, value, site) in [
                    (0x44, 0, 0x9f4b),
                    (0x48, 0, 0x9f4f),
                    (0x4c, 0x10, 0x9f53),
                    (0x3c, frame.image.wrapping_add(0x392a8), 0x9f5b),
                ] {
                    heap.set_word(locals.wrapping_add(at), value, site);
                }
                let index = heap.word(locals.wrapping_add(0x10), 0x9f63);
                let table = heap.word(receiver, 0x9f67);
                heap.set_word(locals.wrapping_add(0x18), index, 0x9f6a);
                heap.set_word(locals.wrapping_add(0x30), u32::MAX, 0x9f74);
                heap.set_word(locals.wrapping_add(0x1c), u32::MAX, 0x9f78);
                heap.set_word(locals.wrapping_sub(4), u32::MAX, 0x9f7c);
                heap.set_word(locals.wrapping_sub(8), 1, 0x9f81);
                heap.set_word(locals.wrapping_sub(0xc), temp, 0x9f83);
                heap.set_word(sp.wrapping_sub(4), 0, 0x9f84);
                store_half(heap, locals.wrapping_add(0x2c), 0xfff0, 0x9f88);
                store_half(heap, locals.wrapping_add(0x2e), 0xffff, 0x9f8f);
                for (at, value, site) in [
                    (0x20, 0, 0x9f96),
                    (0x24, 0xbf80_0000, 0x9f9a),
                    (0x28, 0xbf80_0000, 0x9fa2),
                    (0x34, 0, 0x9faa),
                    (0x38, 0, 0x9fae),
                    (0x40, 0, 0x9fb2),
                ] {
                    heap.set_word(locals.wrapping_add(at), value, site);
                }
                let method = heap.word(table.wrapping_add(0x10), 0x9fb6);
                if method != frame.image.wrapping_add(0xc8c0) {
                    return Err(HallwayPrepareError::Unported {
                        site: 0x9fb6,
                        target: method,
                    });
                }
                heap.set_word(
                    locals.wrapping_sub(0x10),
                    frame.image.wrapping_add(0x9fb9),
                    0x9fb6,
                );
                if let Err(cause) = host.insert_c8c0(heap, fs, receiver, method, temp, 1, u32::MAX)
                {
                    if matches!(cause, HallwayPrepareError::Exception(_))
                        && heap.word(sp.wrapping_sub(4), 0x9fb6) == 0
                    {
                        if let Err(cleanup) = destroy_record_6d20(heap, fs, temp, frame.image, host)
                        {
                            return Err(HallwayPrepareError::Unwind {
                                cause: Box::new(cause),
                                cleanup: Box::new(cleanup),
                            });
                        }
                    }
                    return Err(cause);
                }
                rows = heap.word(this.wrapping_add(0x28), 0x9fb9);
                offset = heap.word(locals.wrapping_add(0x14), 0x9fbc);
                heap.set_word(sp.wrapping_sub(4), u32::MAX, 0x9fc0);
                heap.set_word(
                    rows.wrapping_add(offset).wrapping_add(0x58),
                    previous,
                    0x9fc8,
                );
                let allocation = heap.word(locals.wrapping_add(0x48), 0x9fcc);
                heap.set_word(
                    locals.wrapping_add(0x3c),
                    frame.image.wrapping_add(0x392a8),
                    0x9fd2,
                );
                if allocation != 0 {
                    heap.set_word(locals.wrapping_sub(4), allocation, 0x9fdc);
                    heap.set_word(
                        locals.wrapping_sub(8),
                        frame.image.wrapping_add(0x9fe2),
                        0x9fdd,
                    );
                    host.delete_2e1ce(heap, fs, allocation, 0x9fdd)?;
                }
                offset = heap.word(locals.wrapping_add(0x14), 0x9fe5);
                for (at, site) in [(0x48, 0x9fe9), (0x44, 0x9fed), (0x40, 0x9ff1)] {
                    heap.set_word(locals.wrapping_add(at), 0, site);
                }
            }
            let index = heap.word(locals.wrapping_add(0x10), 0x9fff);
            count = heap.word(this.wrapping_add(0x20), 0xa003);
            heap.set_word(locals.wrapping_add(0x10), index.wrapping_add(1), 0xa00c);
            offset = offset.wrapping_add(0x5c);
            heap.set_word(locals.wrapping_add(0x14), offset, 0xa010);
            if (index.wrapping_add(1) as i32) >= (count as i32) {
                break;
            }
        }
    }

    let ebp = if positive {
        heap.word(sp.wrapping_sub(0x5c), 0xa01a)
    } else {
        frame.ebp
    };
    let ebx = if positive {
        heap.word(sp.wrapping_sub(0x58), 0xa01b)
    } else {
        frame.ebx
    };
    let saved_fs = heap.word(sp.wrapping_sub(0xc), 0xa01c);
    let edi = heap.word(sp.wrapping_sub(0x54), 0xa020);
    let esi = heap.word(sp.wrapping_sub(0x50), 0xa026);
    *fs = saved_fs;
    let eip = heap.word(sp, 0xa031);
    Ok(HallwayPrepareReturn {
        eax: 1,
        ebx,
        esi,
        edi,
        ebp,
        esp: sp.wrapping_add(4),
        eip,
    })
}

#[cfg(test)]
mod tests;
