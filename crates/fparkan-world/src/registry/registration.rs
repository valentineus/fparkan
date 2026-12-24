//! World3D.dll registration and removal from the queue.

use super::{FLAGS_WORD, GROUP_WORDS, LIMIT_WORD, PLAYER_BYTE};

/// World3D.dll RVA 0x55f0, register an object in a player's slots and its class list.
#[allow(clippy::too_many_arguments)]
pub fn register_object_55f0<C>(
    groups: &mut [u32],
    classes: &mut [u32],
    count: &mut u32,
    clock_ms: u64,
    camera_flag: u8,
    reserved: &[u8],
    scene: u32,
    player: u32,
    name1: Option<&[u8]>,
    name2: Option<&[u8]>,
    flags: u32,
    ctx: &mut C,
    mut object_id: impl FnMut(&mut C, u32) -> u32,
    mut kind: impl FnMut(&mut C, u32) -> u32,
    mut set_id: impl FnMut(&mut C, u32, u32) -> u32,
    mut query: impl FnMut(&mut C, u32, u32, &mut u32) -> u32,
    mut property: impl FnMut(&mut C, u32, u32, &mut u32) -> u32,
    mut read_word: impl FnMut(&mut C, u32) -> u32,
    mut format: impl FnMut(&mut C, u32, u32, &[u32]) -> u32,
    mut error: impl FnMut(&mut C, u32, u32) -> u32,
    mut delete: impl FnMut(&mut C, &mut [u32], &mut [u32], &mut u32, u32, u32) -> u32,
) -> u32 {
    if player >= 8 {
        error(ctx, 0x100237ac, 0);
        return 0;
    }

    let read = |words: &[u32], offset: u32, rva| {
        *words.get((offset / 4) as usize).unwrap_or_else(|| {
            panic!("World3D.dll RVA {rva:#x}: unmapped table read at byte offset {offset:#x}")
        })
    };
    let write = |words: &mut [u32], offset: u32, value, rva| {
        *words.get_mut((offset / 4) as usize).unwrap_or_else(|| {
            panic!("World3D.dll RVA {rva:#x}: unmapped table write at byte offset {offset:#x}")
        }) = value;
    };
    let write_byte = |words: &mut [u32], offset: u32, byte: u8, rva| {
        let word = words.get_mut((offset / 4) as usize).unwrap_or_else(|| {
            panic!("World3D.dll RVA {rva:#x}: unmapped table byte write at offset {offset:#x}")
        });
        let mut bytes = word.to_le_bytes();
        bytes[(offset % 4) as usize] = byte;
        *word = u32::from_le_bytes(bytes);
    };

    let group = player.wrapping_mul(GROUP_WORDS as u32 * 4);
    let limit = group.wrapping_add(LIMIT_WORD as u32 * 4);
    let explicit = object_id(ctx, scene) != 0;
    let (index, object_kind, prefix) = if explicit {
        let index = object_id(ctx, scene) & 0xffff;
        let object_kind = kind(ctx, scene);
        let prefix = (((object_kind & 0xf) | 0x10) << 24) | ((player & 0xff) << 16);
        let slot = group.wrapping_add(index.wrapping_mul(4));
        let old = read(groups, slot, 0x5668);
        if old != 0 {
            let old_kind = kind(ctx, old);
            let current = read(groups, slot, 0x5683);
            format(
                ctx,
                0x1013d520,
                0x1002382c,
                &[player, old_kind, index, current],
            );
            if old_kind == 4 {
                let mut out = old_kind;
                query(ctx, read(groups, slot, 0x56b6), 0x16, &mut out);
                let mut ptr = 0;
                property(ctx, out, 0x31, &mut ptr);
                assert_ne!(ptr, 0, "World3D.dll RVA 0x56d8: null property address");
                let word = f32::from_bits(read_word(ctx, ptr));
                let bits = fparkan_x87::fst64(fparkan_x87::fld32(word)).to_bits();
                format(
                    ctx,
                    0x1013d520,
                    0x10023818,
                    &[bits as u32, (bits >> 32) as u32],
                );
            }
            format(
                ctx,
                0x1013d520,
                0x100237ec,
                &[player, object_kind, index, scene],
            );
            let current = read(groups, slot, 0x570d);
            delete(ctx, groups, classes, count, current, 1);
        }
        if index >= read(groups, limit, 0x5738) {
            write(groups, limit, index.wrapping_add(1), 0x5743);
        }
        (index, object_kind, prefix)
    } else {
        let object_kind = kind(ctx, scene);
        let prefix = (((object_kind & 0xf) | 0x10) << 24) | ((player & 0xff) << 16);
        let low = clock_ms as u32;
        let high = (clock_ms >> 32) as i32;
        let available = (0..3000u32).find(|&index| {
            let slot = group.wrapping_add(index.wrapping_mul(4));
            if read(groups, slot, 0x587c) != 0 {
                return false;
            }
            let old = read(groups, slot.wrapping_add(0x158388 - 0x1554a8), 0x5886);
            let (diff_low, borrow) = low.overflowing_sub(old);
            let (diff_high, overflow) = high.overflowing_sub(i32::from(borrow));
            // JS uses the high subtraction's sign flag. JG also checks OF and ZF.
            if diff_high < 0 || ((diff_high == 0 || overflow) && diff_low <= 30000) {
                return false;
            }
            camera_flag == 0
                || object_kind != 5
                || *reserved.get(index as usize).unwrap_or_else(|| {
                    panic!("World3D.dll RVA 0x58b8: unmapped reserved camera byte {index:#x}")
                }) == 0
        });
        let Some(index) = available else {
            error(ctx, 0x100237d0, 0);
            return 0;
        };
        if (index as i32) >= (read(groups, limit, 0x5903) as i32) {
            write(groups, limit, index.wrapping_add(1), 0x590e);
        }
        (index, object_kind, prefix)
    };

    let (
        [store_flags, store_scene, store_id, store_player],
        [name1_store, name1_null, name2_store, name2_null],
        [read_class, store_object, reread_class, store_class],
        [store_interface, clear_interface],
    ) = if explicit {
        (
            [0x574f, 0x5755, 0x575b, 0x5765],
            [0x577f, 0x5789, 0x57a2, 0x57ac],
            [0x57d3, 0x57ea, 0x57f1, 0x57f9],
            [0x5817, 0x5826],
        )
    } else {
        (
            [0x5937, 0x5941, 0x5947, 0x594d],
            [0x5967, 0x5971, 0x598a, 0x5994],
            [0x59c1, 0x59d2, 0x59d9, 0x59e1],
            [0x59fb, 0x5a03],
        )
    };
    let id = prefix | index;
    let slot = group.wrapping_add(index.wrapping_mul(4));
    let flags_slot = slot.wrapping_add(FLAGS_WORD as u32 * 4);
    let flags = read(groups, flags_slot, store_flags) | flags;
    write(groups, flags_slot, flags, store_flags);
    write(groups, slot, scene, store_scene);
    write(groups, slot.wrapping_add(0x158388 - 0x1554a8), id, store_id);
    write_byte(
        groups,
        group.wrapping_add(PLAYER_BYTE as u32).wrapping_add(index),
        player as u8,
        store_player,
    );

    for (name, offset, store, absent) in [
        (name1, 0x161bec - 0x1554a8, name1_store, name1_null),
        (name2, 0x1bf7ec - 0x1554a8, name2_store, name2_null),
    ] {
        let mut address = group
            .wrapping_add(index.wrapping_mul(128))
            .wrapping_add(offset);
        if let Some(bytes) = name {
            for byte in bytes.iter().copied().chain(core::iter::once(0)) {
                write_byte(groups, address, byte, store);
                if byte == 0 {
                    break;
                }
                address = address.wrapping_add(1);
            }
        } else {
            write_byte(groups, address, 0, absent);
        }
    }
    set_id(ctx, scene, id);

    let class = object_kind.wrapping_mul(3001 * 4);
    let class_count = read(classes, class, read_class);
    let entry = class
        .wrapping_add(class_count.wrapping_mul(4))
        .wrapping_add(4);
    write(classes, entry, scene, store_object);
    let class_count = read(classes, class, reread_class);
    write(classes, class, class_count.wrapping_add(1), store_class);

    let interface = slot.wrapping_add(0x15e148 - 0x1554a8);
    let mut out = scene;
    if query(ctx, scene, 0x18, &mut out) != 0 {
        write(groups, interface, out, store_interface);
    } else {
        write(groups, interface, 0, clear_interface);
    }
    *count = count.wrapping_add(1);
    1
}

/// World3D.dll RVA 0x5ea0, unregister an object and remove its class entries.
#[allow(clippy::too_many_arguments)]
pub fn unregister_object_5ea0<C>(
    groups: &mut [u32],
    classes: &mut [u32],
    count: &mut u32,
    game_ms: u32,
    queue: u32,
    scene: u32,
    ctx: &mut C,
    mut object_id: impl FnMut(&mut C, u32) -> u32,
    mut landscape: impl FnMut(&mut C, u32) -> u32,
    mut query: impl FnMut(&mut C, u32, u32, &mut u32) -> u32,
    mut remove: impl FnMut(&mut C, &mut [u32], u32, u32) -> u32,
    mut format: impl FnMut(&mut C, u32, u32, &[u32]) -> u32,
    mut error: impl FnMut(&mut C, u32, u32) -> u32,
) -> u32 {
    let id = object_id(ctx, scene);
    if id == 0 {
        return 0;
    }
    let kind = (id >> 24) & 15;
    let player = (id >> 16) & 255;
    let index = id & 0xffff;
    if player >= 8 {
        error(ctx, 0x100238ec, 0);
        return 0;
    }

    let read = |words: &[u32], offset: u32, rva| {
        *words.get((offset / 4) as usize).unwrap_or_else(|| {
            panic!("World3D.dll RVA {rva:#x}: unmapped table read at byte offset {offset:#x}")
        })
    };
    let write = |words: &mut [u32], offset: u32, value, rva| {
        *words.get_mut((offset / 4) as usize).unwrap_or_else(|| {
            panic!("World3D.dll RVA {rva:#x}: unmapped table write at byte offset {offset:#x}")
        }) = value;
    };

    let group = player.wrapping_mul(GROUP_WORDS as u32 * 4);
    let limit_slot = group.wrapping_add(LIMIT_WORD as u32 * 4);
    let limit = read(groups, limit_slot, 0x5f08);
    if (index as i32) >= (limit as i32) {
        format(ctx, 0x1013d520, 0x100238b8, &[id, player, limit]);
        error(ctx, 0x1013d520, 0);
        return 0;
    }
    let slot = group.wrapping_add(index.wrapping_mul(4));
    if read(groups, slot, 0x5f5e) == 0 {
        error(ctx, 0x10023894, 0);
        return 0;
    }
    write(groups, slot, 0, 0x5f6a);
    write(groups, slot.wrapping_add(0x15e148 - 0x1554a8), 0, 0x5f70);
    write(
        groups,
        slot.wrapping_add(0x158388 - 0x1554a8),
        game_ms,
        0x5f7f,
    );

    if matches!(kind, 3 | 4) {
        let object = landscape(ctx, queue);
        let mut out = 0;
        if object != 0 && query(ctx, object, 0x302, &mut out) != 0 {
            remove(ctx, groups, out, scene);
        }
    }

    let mut limit = read(groups, limit_slot, 0x5fc5);
    if index == limit.wrapping_sub(1) {
        let mut last = group.wrapping_add(limit.wrapping_mul(4)).wrapping_sub(4);
        let mut pointer = read(groups, last, 0x5fd6);
        while pointer == 0 {
            limit = limit.wrapping_sub(1);
            last = last.wrapping_sub(4);
            if limit == 0 {
                break;
            }
            pointer = read(groups, last, 0x5ff0);
        }
        write(groups, limit_slot, limit, 0x5ff5);
    }

    let class = kind.wrapping_mul(3001 * 4);
    let mut class_count = read(classes, class, 0x6010);
    let mut index = 0u32;
    let mut entry = class.wrapping_add(4);
    while (index as i32) < (class_count as i32) {
        if read(classes, entry, 0x6024) == scene {
            let mut shifted = index;
            let mut address = entry;
            let mut end = class_count.wrapping_sub(1);
            while (shifted as i32) < (end as i32) {
                let value = read(classes, address.wrapping_add(4), 0x6033);
                shifted = shifted.wrapping_add(1);
                write(classes, address, value, 0x6037);
                end = read(classes, class, 0x6039).wrapping_sub(1);
                address = address.wrapping_add(4);
            }
            let class_count = read(classes, class, 0x6047);
            write(classes, class, class_count.wrapping_sub(1), 0x6047);
        }
        class_count = read(classes, class, 0x604d);
        index = index.wrapping_add(1);
        entry = entry.wrapping_add(4);
    }

    *count = count.wrapping_sub(1);
    1
}

#[cfg(test)]
mod tests;
