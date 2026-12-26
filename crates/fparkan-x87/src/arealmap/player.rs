use super::arrays::exception_2c950;
use super::arrays::player_rows::{
    delete_player_rows_5860, grow_player_row_5900, replace_player_rows_2bec0, PlayerRowCall,
    PlayerRowMemory,
};
use crate::ngi32::driver::Heap;
use fparkan_binary::arealmap::cxx_throw_exception;

pub mod event;
pub mod event_arrays;

/// Calls whose typed element implementation belongs to the event-array owner.
pub trait PlayerOwnerMemory: PlayerRowMemory + Sized {
    fn delete_typed_rows(
        &mut self,
        heap: &mut Heap,
        rows: u32,
        vtable: u32,
        flags: u32,
        call: PlayerRowCall,
        rva: u32,
    ) -> u32 {
        assert_eq!(
            vtable,
            call.image.wrapping_add(0x391ec),
            "ArealMap.dll RVA {rva:#x}: unsupported event row vtable"
        );
        event_arrays::delete_event_rows_6c20(heap, rows, flags, call, self)
    }
}

fn throw(heap: &mut Heap, call: PlayerRowCall, code: u32, message: u32) -> [u32; 6] {
    exception_2c950(heap, call.exception, code, call.image.wrapping_add(message));
    let mut record = [0; 6];
    cxx_throw_exception(
        call.exception,
        call.image.wrapping_add(0x3a53c),
        |code, flags, count, info| {
            record = [code, flags, count, info[0], info[1], info[2]];
        },
    );
    record
}

fn init_group(heap: &mut Heap, group: u32, vtable: u32, step: u32, sites: [u32; 5]) {
    for ((offset, value), site) in [(4, 0), (8, 0), (12, 0), (16, step), (0, vtable)]
        .into_iter()
        .zip(sites)
    {
        heap.set_word(group.wrapping_add(offset), value, site);
    }
}

fn delete_row_group(
    heap: &mut Heap,
    group: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerOwnerMemory,
    sites: [u32; 6],
) -> Option<u32> {
    heap.set_word(group, call.image.wrapping_add(0x39bc4), sites[0]);
    let rows = heap.word(group.wrapping_add(12), sites[1]);
    let result = if rows != 0 {
        assert_eq!(heap.word(rows, sites[2]), call.image.wrapping_add(0x392f4));
        Some(delete_player_rows_5860(heap, rows, 3, call, memory))
    } else {
        None
    };
    heap.set_word(group.wrapping_add(12), 0, sites[3]);
    heap.set_word(group.wrapping_add(8), 0, sites[4]);
    heap.set_word(group.wrapping_add(4), 0, sites[5]);
    result
}

/// ArealMap.dll RVA 0x2b820. Release the second row group, then the first.
pub fn destroy_player_rows_owner_2b820(
    heap: &mut Heap,
    this: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerOwnerMemory,
) -> u32 {
    let mut eax = call.seh;
    heap.set_word(this, call.image.wrapping_add(0x39bc0), 0x2b83e);
    if let Some(result) = delete_row_group(
        heap,
        this.wrapping_add(0x18),
        call,
        memory,
        [0x2b844, 0x2b84b, 0x2b858, 0x2b85e, 0x2b861, 0x2b864],
    ) {
        eax = result;
    }
    heap.set_word(
        this.wrapping_add(4),
        call.image.wrapping_add(0x39bc4),
        0x2b867,
    );
    let group = this.wrapping_add(4);
    let rows = heap.word(this.wrapping_add(0x10), 0x2b86e);
    if rows != 0 {
        assert_eq!(heap.word(rows, 0x2b87d), call.image.wrapping_add(0x392f4));
        eax = delete_player_rows_5860(heap, rows, 3, call, memory);
    }
    heap.set_word(this.wrapping_add(0x10), 0, 0x2b887);
    heap.set_word(group.wrapping_add(8), 0, 0x2b88a);
    heap.set_word(group.wrapping_add(4), 0, 0x2b88d);
    eax
}

/// ArealMap.dll RVA 0x2b720. Construct both row groups and their active rows.
pub fn construct_player_rows_owner_2b720(
    heap: &mut Heap,
    this: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerOwnerMemory,
) -> Result<u32, [u32; 6]> {
    let first = this.wrapping_add(4);
    let second = this.wrapping_add(0x18);
    init_group(
        heap,
        first,
        call.image.wrapping_add(0x39bc4),
        16,
        [0x2b74c, 0x2b74f, 0x2b752, 0x2b755, 0x2b758],
    );
    init_group(
        heap,
        second,
        call.image.wrapping_add(0x39bc4),
        16,
        [0x2b765, 0x2b768, 0x2b76b, 0x2b76e, 0x2b771],
    );
    heap.set_word(this, call.image.wrapping_add(0x39bc0), 0x2b780);
    heap.set_word(first.wrapping_add(0x10), 1, 0x2b786);

    let result = (|| {
        for (group, count, build_site, step_site, read_site, row_step, vtable_site, clear_site) in [
            (first, 32, 0x2b78d, 0, 0x2b790, 0x2b79b, 0x2b7a2, 0x2b7b0),
            (
                second, 128, 0x2b7cd, 0x2b7c6, 0x2b7d0, 0x2b7d8, 0x2b7df, 0x2b7e8,
            ),
        ] {
            if step_site != 0 {
                heap.set_word(group.wrapping_add(0x10), 1, step_site);
            }
            assert_eq!(
                heap.word(group, build_site),
                call.image.wrapping_add(0x39bc4),
                "ArealMap.dll RVA {build_site:#x}: unsupported row-group vtable"
            );
            replace_player_rows_2bec0(heap, group, count, call, memory)?;
            let mut row = heap.word(group.wrapping_add(12), read_site);
            for _ in 0..count {
                heap.set_word(row.wrapping_add(0x10), 4, row_step);
                assert_eq!(
                    heap.word(row, vtable_site),
                    call.image.wrapping_add(0x392f4)
                );
                grow_player_row_5900(heap, row, 4, call, memory)?;
                heap.set_word(row.wrapping_add(4), 0, clear_site);
                row = row.wrapping_add(0x14);
            }
        }
        Ok(())
    })();
    if let Err(error) = result {
        delete_row_group(
            heap,
            second,
            call,
            memory,
            [0x2bb43, 0x2bb49, 0x2bb50, 0x2bb56, 0x2bb5d, 0x2bb64],
        );
        delete_row_group(
            heap,
            first,
            call,
            memory,
            [0x2bb43, 0x2bb49, 0x2bb50, 0x2bb56, 0x2bb5d, 0x2bb64],
        );
        return Err(error);
    }
    heap.set_word(this.wrapping_add(0x2c), 31, 0x2b7f5);
    heap.set_word(this.wrapping_add(0x30), 127, 0x2b7fc);
    heap.set_word(this.wrapping_add(0x34), 0, 0x2b803);
    heap.set_word(this.wrapping_add(0x38), 0, 0x2b806);
    Ok(this)
}

/// ArealMap.dll RVA 0x42d0. Resize the owner's four-byte storage.
pub fn grow_player_words_42d0(
    heap: &mut Heap,
    this: u32,
    size: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerRowMemory,
) -> Result<u32, [u32; 6]> {
    let old = heap.word(this.wrapping_add(12), 0x42da);
    if old != 0 {
        memory.delete(heap, old, 0x42e2);
    }
    heap.set_word(this.wrapping_add(12), 0, 0x42f1);
    let capacity = heap.word(this.wrapping_add(16), 0x42f8).wrapping_add(size);
    heap.set_word(this.wrapping_add(8), 0, 0x42fb);
    heap.set_word(this.wrapping_add(4), 0, 0x4302);
    if heap.word(this.wrapping_add(12), 0x4309) != 0 {
        return Err(throw(heap, call, 9, 0x3d27c));
    }
    if (capacity as i32) > 0 {
        let data = memory.allocate(heap, capacity.wrapping_mul(4), 0x433d);
        heap.set_word(this.wrapping_add(12), data, 0x4345);
        if data == 0 {
            return Err(throw(heap, call, 8, 0x3d264));
        }
    }
    let capacity = heap.word(this.wrapping_add(16), 0x436b).wrapping_add(size);
    heap.set_word(this.wrapping_add(4), size, 0x436e);
    heap.set_word(this.wrapping_add(8), capacity, 0x4373);
    Ok(capacity)
}

fn destroy_raw_group(
    heap: &mut Heap,
    group: u32,
    vtable: u32,
    memory: &mut impl PlayerRowMemory,
    sites: [u32; 6],
) {
    heap.set_word(group, vtable, sites[0]);
    let data = heap.word(group.wrapping_add(12), sites[1]);
    if data != 0 {
        memory.delete(heap, data, sites[2]);
    }
    heap.set_word(group.wrapping_add(12), 0, sites[3]);
    heap.set_word(group.wrapping_add(8), 0, sites[4]);
    heap.set_word(group.wrapping_add(4), 0, sites[5]);
}

/// ArealMap.dll RVA 0x1010. Initialize the per-player owner and its counters.
pub fn construct_player_owner_1010(
    heap: &mut Heap,
    this: u32,
    player: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerOwnerMemory,
) -> Result<u32, [u32; 6]> {
    let image = call.image;
    heap.set_word(this, image.wrapping_add(0x391b0), 0x1037);
    heap.set_word(this.wrapping_add(4), player, 0x103d);
    heap.set_word(this.wrapping_add(8), 0, 0x1040);
    heap.set_word(this.wrapping_add(12), 0, 0x1043);
    init_group(
        heap,
        this.wrapping_add(0x10),
        image.wrapping_add(0x39198),
        16,
        [0x104a, 0x104d, 0x1050, 0x1053, 0x1056],
    );
    init_group(
        heap,
        this.wrapping_add(0x24),
        image.wrapping_add(0x39180),
        16,
        [0x1061, 0x1064, 0x1067, 0x106a, 0x106d],
    );
    if let Err(error) =
        construct_player_rows_owner_2b720(heap, this.wrapping_add(0x38), call, memory)
    {
        destroy_raw_group(
            heap,
            this.wrapping_add(0x24),
            image.wrapping_add(0x39180),
            memory,
            [0x20b3, 0x20b9, 0x20c1, 0x20c9, 0x20d0, 0x20d7],
        );
        destroy_typed_group(heap, this.wrapping_add(0x10), call, memory);
        return Err(error);
    }
    init_group(
        heap,
        this.wrapping_add(0x74),
        image.wrapping_add(0x39168),
        16,
        [0x1084, 0x1087, 0x108a, 0x108d, 0x1090],
    );
    init_group(
        heap,
        this.wrapping_add(0x88),
        image.wrapping_add(0x39168),
        16,
        [0x109c, 0x109f, 0x10a2, 0x10a5, 0x10ac],
    );
    let maximum = image.wrapping_add(0x42d84);
    let max = heap.word(maximum, 0x10b8);
    heap.bytes_mut(this.wrapping_add(0xa0), 0x10be)[..2].copy_from_slice(&0x2eu16.to_le_bytes());
    heap.bytes_mut(this.wrapping_add(0xa2), 0x10c5)[..2].copy_from_slice(&0x2eu16.to_le_bytes());
    let total = image.wrapping_add(0x42d7c);
    let total_count = heap.word(total, 0x10cc).wrapping_add(1);
    heap.set_word(this.wrapping_add(0x9c), 0, 0x10d1);
    heap.set_word(total, total_count, 0x10dd);
    let live = image.wrapping_add(0x42d80);
    let live_count = heap.word(live, 0x10e2).wrapping_add(1);
    heap.set_word(this, image.wrapping_add(0x39130), 0x10e8);
    heap.set_word(live, live_count, 0x10f0);
    if max < live_count {
        heap.set_word(maximum, live_count, 0x10f7);
    }
    let result = (|| {
        for (group, grow_site, clear_site, step_site) in [
            (this.wrapping_add(0x74), 0x1102, 0x1105, 0x110d),
            (this.wrapping_add(0x88), 0x1119, 0x1120, 0x1123),
        ] {
            assert_eq!(heap.word(group, grow_site), image.wrapping_add(0x39168));
            grow_player_words_42d0(heap, group, 8, call, memory)?;
            heap.set_word(group.wrapping_add(4), 0, clear_site);
            heap.set_word(group.wrapping_add(0x10), 8, step_site);
        }
        Ok(())
    })();
    if let Err(error) = result {
        destroy_raw_group(
            heap,
            this.wrapping_add(0x88),
            image.wrapping_add(0x39168),
            memory,
            [0x20e3, 0x20e9, 0x20f1, 0x20f9, 0x2100, 0x2107],
        );
        destroy_raw_group(
            heap,
            this.wrapping_add(0x74),
            image.wrapping_add(0x39168),
            memory,
            [0x20e3, 0x20e9, 0x20f1, 0x20f9, 0x2100, 0x2107],
        );
        destroy_player_rows_owner_2b820(heap, this.wrapping_add(0x38), call, memory);
        destroy_raw_group(
            heap,
            this.wrapping_add(0x24),
            image.wrapping_add(0x39180),
            memory,
            [0x20b3, 0x20b9, 0x20c1, 0x20c9, 0x20d0, 0x20d7],
        );
        destroy_typed_group(heap, this.wrapping_add(0x10), call, memory);
        return Err(error);
    }
    Ok(this)
}

fn destroy_typed_group(
    heap: &mut Heap,
    group: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerOwnerMemory,
) {
    heap.set_word(group, call.image.wrapping_add(0x39198), 0x2083);
    let data = heap.word(group.wrapping_add(12), 0x2089);
    if data != 0 {
        let vtable = heap.word(data, 0x2090);
        memory.delete_typed_rows(heap, data, vtable, 3, call, 0x2094);
    }
    heap.set_word(group.wrapping_add(12), 0, 0x2096);
    heap.set_word(group.wrapping_add(8), 0, 0x209d);
    heap.set_word(group.wrapping_add(4), 0, 0x20a4);
}

/// ArealMap.dll RVA 0x1140. Destroy the owner in the original order.
pub fn destroy_player_owner_1140(
    heap: &mut Heap,
    this: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerOwnerMemory,
) {
    let image = call.image;
    heap.set_word(this, image.wrapping_add(0x39130), 0x1160);
    let live = image.wrapping_add(0x42d80);
    let count = heap.word(live, 0x1166).wrapping_sub(1);
    let typed = this.wrapping_add(0x10);
    let bytes = this.wrapping_add(0x24);
    let typed_vtable = heap.word(typed, 0x116c);
    heap.set_word(live, count, 0x117d);
    assert_eq!(
        typed_vtable,
        image.wrapping_add(0x39198),
        "ArealMap.dll RVA 0x1183: unsupported typed group"
    );
    heap.set_word(typed.wrapping_add(4), 0, 0x2b30);
    assert_eq!(
        heap.word(bytes, 0x1186),
        image.wrapping_add(0x39180),
        "ArealMap.dll RVA 0x118e: unsupported byte group"
    );
    heap.set_word(bytes.wrapping_add(4), 0, 0x2b30);
    heap.set_word(this.wrapping_add(0xc), 0, 0x1198);
    destroy_raw_group(
        heap,
        this.wrapping_add(0x88),
        image.wrapping_add(0x39168),
        memory,
        [0x119b, 0x11a5, 0x11b0, 0x11b8, 0x11be, 0x11c4],
    );
    destroy_raw_group(
        heap,
        this.wrapping_add(0x74),
        image.wrapping_add(0x39168),
        memory,
        [0x11ca, 0x11d1, 0x11e1, 0x11e9, 0x11f2, 0x11f5],
    );
    destroy_player_rows_owner_2b820(heap, this.wrapping_add(0x38), call, memory);
    destroy_raw_group(
        heap,
        bytes,
        image.wrapping_add(0x39180),
        memory,
        [0x1202, 0x1208, 0x1214, 0x121c, 0x121f, 0x1222],
    );
    heap.set_word(typed, image.wrapping_add(0x39198), 0x1225);
    let rows = heap.word(typed.wrapping_add(12), 0x122c);
    if rows != 0 {
        let vtable = heap.word(rows, 0x123b);
        memory.delete_typed_rows(heap, rows, vtable, 3, call, 0x123f);
    }
    heap.set_word(typed.wrapping_add(12), 0, 0x1245);
    heap.set_word(typed.wrapping_add(8), 0, 0x1249);
    heap.set_word(typed.wrapping_add(4), 0, 0x124c);
}

/// ArealMap.dll RVA 0x2000. Optionally release the owner after destruction.
pub fn delete_player_owner_2000(
    heap: &mut Heap,
    this: u32,
    flags: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerOwnerMemory,
) -> u32 {
    destroy_player_owner_1140(heap, this, call, memory);
    if flags & 1 != 0 {
        memory.delete(heap, this, 0x2010);
    }
    this
}

/// ArealMap.dll RVA 0x145c0. Allocate the owner and construct it.
pub fn create_player_owner_145c0(
    heap: &mut Heap,
    player: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerOwnerMemory,
) -> Result<u32, [u32; 6]> {
    let owner = memory.allocate(heap, 0xa4, 0x145f0);
    if owner == 0 {
        return Ok(0);
    }
    match construct_player_owner_1010(heap, owner, player, call, memory) {
        Ok(owner) => Ok(owner),
        Err(error) => {
            memory.delete(heap, owner, 0x37bb9);
            Err(error)
        }
    }
}

#[cfg(test)]
mod tests;
