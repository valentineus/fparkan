use fparkan_x87::ngi32::driver::Heap;

pub mod frame_prepare;
pub mod frame_reset;

/// Terrain.dll RVA 0x106b0, release the landscape through its scene interface.
pub fn release_landscape_106b0(scene: u32, delete: impl FnOnce(u32, u32) -> u32) -> u32 {
    let base = scene.wrapping_sub(4);
    if base != 0 {
        delete(base.wrapping_add(4), 1);
    }
    0
}

/// Terrain.dll RVA 0xffc0, scalar deleting destructor of the landscape.
pub fn delete_landscape_ffc0<C>(
    ctx: &mut C,
    scene: u32,
    flags: u32,
    destroy: impl FnOnce(&mut C, u32),
    delete: impl FnOnce(&mut C, u32),
) -> u32 {
    destroy(ctx, scene);
    let base = scene.wrapping_sub(4);
    if flags & 1 != 0 {
        delete(ctx, base);
    }
    base
}

// Terrain.dll RVA 0x106d0, landscape vtable 0x644d0 slot 0.
pub fn query_landscape_106d0(heap: &Heap, this: u32, id: u32, out: &mut u32) -> u32 {
    let interface = |offset| {
        if this == 0 {
            0
        } else {
            this.wrapping_add(offset)
        }
    };
    let value = if id < 0x13 {
        if id > 0xe {
            return 0;
        }
        match id {
            0 | 6 => interface(4),
            1 => interface(0x13c),
            5 => interface(0x134),
            0xa => interface(0x140),
            0xd => heap.word(this.wrapping_add(0x7be0), 0x1074c),
            0xe => heap.word(this.wrapping_add(0x7bfc), 0x10778),
            _ => return 0,
        }
    } else if id == 0x13 {
        heap.word(this.wrapping_add(0x7be8), 0x1078c)
    } else if id < 0x109 {
        match id {
            0x18 => interface(0x138),
            0x22 => interface(0x144),
            _ => return 0,
        }
    } else if id == 0x109 {
        heap.word(this.wrapping_add(0x7bf4), 0x10800)
    } else {
        match id {
            0x203 => heap.word(this.wrapping_add(0x7bf0), 0x10841),
            0x302 => heap.word(this.wrapping_add(0x7bec), 0x1082d),
            _ => return 0,
        }
    };
    *out = value;
    1
}

// Terrain.dll RVA 0x10680, scene vtable 0x64474 slot 0.
pub fn query_scene_10680(
    heap: &Heap,
    this: u32,
    id: u32,
    out: &mut u32,
    outer: impl FnOnce(u32, u32, &mut u32) -> u32,
) -> u32 {
    let p = heap.word(this.wrapping_add(0x270), 0x10680);
    if p != 0 {
        return outer(p, id, out);
    }
    let base = this.wrapping_sub(4);
    assert_eq!(
        heap.word(base, 0x1069e),
        0x100644d0,
        "Terrain.dll RVA 0x106a5: unknown landscape vtable"
    );
    query_landscape_106d0(heap, base, id, out)
}

#[cfg(test)]
mod delete_tests;
#[cfg(test)]
mod tests;
