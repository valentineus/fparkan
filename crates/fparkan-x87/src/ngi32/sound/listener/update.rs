use super::super::Sound;
use crate::ngi32::driver::Heap;

/// Ngi32.dll RVA 0xd370, update the listener from a 0x50-byte descriptor.
/// `read` reads a descriptor word by byte offset at the supplied instruction RVA.
/// It can read the heap when the descriptor aliases the listener.
pub fn update_listener_d370(
    heap: &mut Heap,
    sound: &mut Sound,
    listener: u32,
    mask: u32,
    read: impl Fn(&Heap, u32, u32) -> u32,
    mut select: impl FnMut(&mut Heap, &mut Sound, u32, u32) -> u32,
) -> u32 {
    for (bit, source, destination, reads, writes) in [
        (
            2,
            0x08,
            0x18,
            [0xd386, 0xd38d, 0xd390],
            [0xd38b, 0xd393, 0xd396],
        ),
        (
            4,
            0x14,
            0x24,
            [0xd3a0, 0xd3a7, 0xd3aa],
            [0xd3a5, 0xd3ad, 0xd3b0],
        ),
        (
            8,
            0x20,
            0x30,
            [0xd3ba, 0xd3c1, 0xd3c4],
            [0xd3bf, 0xd3c7, 0xd3ca],
        ),
        (
            16,
            0x2c,
            0x3c,
            [0xd3d4, 0xd3db, 0xd3de],
            [0xd3d9, 0xd3e1, 0xd3e4],
        ),
    ] {
        if mask & bit != 0 {
            let first = read(heap, source, reads[0]);
            heap.set_word(listener.wrapping_add(destination), first, writes[0]);
            let second = read(heap, source + 4, reads[1]);
            let third = read(heap, source + 8, reads[2]);
            heap.set_word(listener.wrapping_add(destination + 4), second, writes[1]);
            heap.set_word(listener.wrapping_add(destination + 8), third, writes[2]);
        }
    }
    for (bit, source, destination, load, store) in [
        (0x20, 0x38, 0x4c, 0xd3eb, 0xd3ee),
        (0x40, 0x3c, 0x50, 0xd3f5, 0xd3f8),
    ] {
        if mask & bit != 0 {
            let value = read(heap, source, load);
            heap.set_word(listener.wrapping_add(destination), value, store);
        }
    }

    if mask & 1 != 0 {
        let flags = read(heap, 4, 0xd3ff);
        let active_address = listener.wrapping_add(8);
        let select_arg = if flags & 1 != 0 {
            if heap.word(active_address, 0xd407) & 1 == 0 {
                let mut other = heap.word(sound.singleton_3a580.wrapping_add(0x6c), 0xd417);
                while other != 0 {
                    if other != listener {
                        let address = other.wrapping_add(8);
                        let value = heap.word(address, 0xd424);
                        if value & 1 != 0 {
                            heap.set_word(address, value & !1, 0xd42f);
                        }
                    }
                    other = heap.word(other.wrapping_add(0x74), 0xd432);
                }
                heap.set_word(listener.wrapping_add(0x54), 0, 0xd439);
                Some(listener)
            } else {
                None
            }
        } else if heap.byte(active_address, 0xd443) & 1 != 0 {
            Some(0)
        } else {
            None
        };
        if let Some(arg) = select_arg {
            let device = sound.singleton_3a580;
            select(heap, sound, device, arg);
        }
        heap.set_word(active_address, flags, 0xd45a);
    }

    for (bit, source, destination, load, store) in [
        (0x80, 0x40, 0x58, 0xd461, 0xd464),
        (0x100, 0x44, 0x5c, 0xd46c, 0xd46f),
        (0x200, 0x48, 0x60, 0xd477, 0xd47a),
        (0x400, 0x4c, 0x64, 0xd482, 0xd485),
    ] {
        if mask & bit != 0 {
            let value = read(heap, source, load);
            heap.set_word(listener.wrapping_add(destination), value, store);
            if bit == 0x400 {
                return value;
            }
        }
    }
    mask
}

#[cfg(test)]
mod update_tests;
