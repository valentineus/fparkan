use super::Sound;
use crate::ngi32::{driver::Heap, render::Globals};

pub const LISTENER_VTABLE: u32 = 0x10031728;

/// Ngi32.dll RVA 0xd0e0, construct a listener in the supplied block.
pub fn construct_d0e0(heap: &mut Heap, this: u32, a: u32, b: u32) -> u32 {
    heap.set_word(this.wrapping_add(0xc), b, 0xd0ed);
    heap.set_word(this.wrapping_add(0x10), a, 0xd0fa);
    heap.set_word(this.wrapping_add(0x8), 0, 0xd0ff);
    heap.set_word(this.wrapping_add(0x54), 0, 0xd102);
    heap.set_word(this.wrapping_add(0x74), 0, 0xd105);
    heap.set_word(this.wrapping_add(0x4), 1, 0xd10d);
    heap.set_word(this, LISTENER_VTABLE, 0xd114);
    for offset in (0x14..0x54).step_by(4) {
        heap.set_word(this.wrapping_add(offset), 0, 0xd11a);
    }
    heap.set_word(this.wrapping_add(0x4c), 0x3f800000, 0xd123);
    heap.set_word(this.wrapping_add(0x50), 0x3f800000, 0xd126);
    heap.set_word(this.wrapping_add(0x48), 0x3f800000, 0xd129);
    for (offset, rva) in [
        (0x18, 0xd12f),
        (0x1c, 0xd131),
        (0x20, 0xd134),
        (0x24, 0xd13a),
        (0x28, 0xd13c),
        (0x2c, 0xd13f),
        (0x30, 0xd145),
        (0x34, 0xd147),
        (0x38, 0xd14a),
        (0x3c, 0xd150),
        (0x40, 0xd152),
        (0x44, 0xd155),
        (0x68, 0xd15b),
        (0x6c, 0xd15d),
        (0x70, 0xd178),
    ] {
        heap.set_word(this.wrapping_add(offset), 0, rva);
    }
    heap.set_word(this.wrapping_add(0x14), 0x40, 0xd18d);
    heap.set_word(this.wrapping_add(0x58), 0, 0xd1ac);
    heap.set_word(this.wrapping_add(0x5c), 0x3f000000, 0xd1af);
    heap.set_word(this.wrapping_add(0x64), 0x3f000000, 0xd1b2);
    heap.set_word(this.wrapping_add(0x60), 0x3fbf1aa0, 0xd1b5);
    this
}

/// Ngi32.dll RVA 0xc8c0, allocate and prepend a listener.
pub fn create_listener_c8c0(
    heap: &mut Heap,
    this: u32,
    a: u32,
    b: u32,
    allocate: impl FnOnce(&mut Heap, u32, u32) -> u32,
) -> u32 {
    let allocation = allocate(heap, 0x78, 0xc8c2);
    let head_address = this.wrapping_add(0x6c);
    if allocation != 0 {
        let listener = construct_d0e0(heap, allocation, a, b);
        let head = heap.word(head_address, 0xc8e3);
        heap.set_word(listener.wrapping_add(0x74), head, 0xc8e6);
        heap.set_word(head_address, listener, 0xc8e9);
        listener
    } else {
        let head = heap.word(head_address, 0xc8f3);
        heap.set_word(0x74, head, 0xc8f8);
        heap.set_word(head_address, 0, 0xc8fb);
        0
    }
}

/// Ngi32.dll RVA 0xd220, release a listener and unlink it when its count expires.
pub fn release_d220(
    heap: &mut Heap,
    sound: &mut Sound,
    this: u32,
    select: impl FnOnce(&mut Heap, &mut Sound, u32, u32) -> u32,
    delete: impl FnOnce(&mut Heap, u32, u32),
) -> u32 {
    let refs_address = this.wrapping_add(0x4);
    let refs = heap.word(refs_address, 0xd223).wrapping_sub(1);
    heap.set_word(refs_address, refs, 0xd22c);
    if (refs as i32) > 0 {
        return refs;
    }
    let active = heap.byte(this.wrapping_add(0x8), 0xd231) & 1 != 0;
    heap.set_word(this, LISTENER_VTABLE, 0xd235);
    if active {
        select(heap, sound, sound.singleton_3a580, 0);
    }
    let head_address = sound.singleton_3a580.wrapping_add(0x6c);
    let head = heap.word(head_address, 0xd24f);
    if head == this {
        let next = heap.word(head.wrapping_add(0x74), 0xd256);
        heap.set_word(head_address, next, 0xd25a);
        delete(heap, this, 0xd25d);
    } else {
        let mut previous = head;
        let mut current = heap.word(previous.wrapping_add(0x74), 0xd26a);
        while current != this {
            previous = current;
            current = heap.word(previous.wrapping_add(0x74), 0xd273);
        }
        let next = heap.word(this.wrapping_add(0x74), 0xd27a);
        heap.set_word(previous.wrapping_add(0x74), next, 0xd27e);
        delete(heap, this, 0xd281);
    }
    refs
}

/// Ngi32.dll RVA 0xccd0, change the active listener and update existing buffers.
pub fn select_listener_ccd0(
    heap: &mut Heap,
    sound: &mut Sound,
    globals: &mut Globals,
    this: u32,
    arg: u32,
    mut volume: impl FnMut(&mut Heap, &mut Sound, u32, u32) -> u32,
    mut minimum: impl FnMut(&mut Heap, &mut Sound, u32, u32, u32) -> u32,
    commit: impl FnOnce(&mut Heap, &mut Sound, u32) -> u32,
) -> u32 {
    let selected_address = this.wrapping_add(0x58);
    let old = heap.word(selected_address, 0xccda);
    heap.set_word(selected_address, arg, 0xcceb);
    if old == arg {
        return arg;
    }
    let mut group = heap.word(this.wrapping_add(0x70), 0xccf6);
    if (arg != 0 && old != 0) || group == 0 {
        return arg;
    }

    let mut eax = arg;
    let mut deferred = false;
    if arg == 0 {
        while group != 0 {
            eax = heap.word(group.wrapping_add(0xc), 0xcd03);
            let mut group_deferred = false;
            if (eax as i32) > 0 {
                let mut buffer = heap.word(group.wrapping_add(0x14), 0xcd0c);
                for _ in 0..eax {
                    if heap.word(sound.singleton_3a580.wrapping_add(0x7c), 0xcd16) != 0 {
                        eax = heap.word(buffer, 0xcd1d);
                        if eax != 0 {
                            eax = volume(heap, sound, eax, 0xffffd8f0);
                            globals.hresult = eax;
                        }
                    } else {
                        eax = heap.word(buffer.wrapping_add(0x4), 0xcd30);
                        if eax != 0 {
                            eax = minimum(heap, sound, eax, 0x3b23d70a, 1);
                            group_deferred = true;
                            globals.hresult = eax;
                        }
                    }
                    buffer = buffer.wrapping_add(0x88);
                }
            }
            group = heap.word(group.wrapping_add(0x1c), 0xcd58);
            deferred |= group_deferred;
        }
    } else {
        while group != 0 {
            eax = heap.word(group.wrapping_add(0xc), 0xcd77);
            let mut group_deferred = false;
            if (eax as i32) > 0 {
                let mut buffer = heap.word(group.wrapping_add(0x14), 0xcd80);
                for _ in 0..eax {
                    if heap.word(sound.singleton_3a580.wrapping_add(0x7c), 0xcd8a) != 0 {
                        eax = heap.word(buffer, 0xcd91);
                        if eax != 0 {
                            let level = heap.word(buffer.wrapping_add(0x74), 0xcd97);
                            eax = volume(heap, sound, eax, level);
                            globals.hresult = eax;
                        }
                    } else {
                        eax = heap.word(buffer.wrapping_add(0x4), 0xcda3);
                        if eax != 0 {
                            let distance = heap.word(buffer.wrapping_add(0x3c), 0xcdaa);
                            eax = minimum(heap, sound, eax, distance, 1);
                            group_deferred = true;
                            globals.hresult = eax;
                        }
                    }
                    buffer = buffer.wrapping_add(0x88);
                }
            }
            group = heap.word(group.wrapping_add(0x1c), 0xcdca);
            deferred |= group_deferred;
        }
    }

    if !deferred {
        return eax & 0xffffff00;
    }
    eax = heap.word(this.wrapping_add(0xc), 0xcde3);
    if eax != 0 {
        eax = commit(heap, sound, eax);
        globals.hresult = eax;
    }
    eax
}

mod update;
pub use update::update_listener_d370;

#[cfg(test)]
mod switch_tests;
#[cfg(test)]
mod tests;
