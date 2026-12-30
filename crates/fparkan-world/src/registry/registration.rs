//! World3D.dll registration and removal from the queue.

use super::dispatch::{
    Registration, RegistrationHost, RegistryCalls, RegistryStorage, UnregistrationHost,
};
use super::{FLAGS_WORD, GROUP_WORDS, LIMIT_WORD, PLAYER_BYTE};

fn read(words: &[u32], offset: u32, rva: u32) -> u32 {
    *words.get((offset / 4) as usize).unwrap_or_else(|| {
        panic!("World3D.dll RVA {rva:#x}: unmapped table read at byte offset {offset:#x}")
    })
}

fn write(words: &mut [u32], offset: u32, value: u32, rva: u32) {
    *words.get_mut((offset / 4) as usize).unwrap_or_else(|| {
        panic!("World3D.dll RVA {rva:#x}: unmapped table write at byte offset {offset:#x}")
    }) = value;
}

fn write_byte(words: &mut [u32], offset: u32, byte: u8, rva: u32) {
    let word = words.get_mut((offset / 4) as usize).unwrap_or_else(|| {
        panic!("World3D.dll RVA {rva:#x}: unmapped table byte write at offset {offset:#x}")
    });
    let mut bytes = word.to_le_bytes();
    bytes[(offset % 4) as usize] = byte;
    *word = u32::from_le_bytes(bytes);
}

/// World3D.dll RVA 0x55f0. All table reads and writes use the live owner.
pub fn register_object_live_55f0(ctx: &mut impl RegistrationHost, args: Registration<'_>) -> u32 {
    let Registration {
        scene,
        player,
        name1,
        name2,
        flags,
    } = args;
    if player >= 8 {
        ctx.error(0x100237ac, 0);
        return 0;
    }

    let group = player.wrapping_mul(GROUP_WORDS as u32 * 4);
    let limit = group.wrapping_add(LIMIT_WORD as u32 * 4);
    let explicit = ctx.object_id(scene) != 0;
    let (index, object_kind, prefix) = if explicit {
        let index = ctx.object_id(scene) & 0xffff;
        let object_kind = ctx.kind(scene);
        let prefix = (((object_kind & 0xf) | 0x10) << 24) | ((player & 0xff) << 16);
        let slot = group.wrapping_add(index.wrapping_mul(4));
        let old = read(ctx.groups(), slot, 0x5668);
        if old != 0 {
            let old_kind = ctx.kind(old);
            let current = read(ctx.groups(), slot, 0x5683);
            ctx.format(0x1013d520, 0x1002382c, &[player, old_kind, index, current]);
            if old_kind == 4 {
                let mut out = old_kind;
                let current = read(ctx.groups(), slot, 0x56b6);
                ctx.query(current, 0x16, &mut out);
                let mut ptr = 0;
                ctx.property(out, 0x31, &mut ptr);
                assert_ne!(ptr, 0, "World3D.dll RVA 0x56d8: null property address");
                let word = f32::from_bits(ctx.read_word(ptr));
                let bits = fparkan_x87::fst64(fparkan_x87::fld32(word)).to_bits();
                ctx.format(0x1013d520, 0x10023818, &[bits as u32, (bits >> 32) as u32]);
            }
            ctx.format(0x1013d520, 0x100237ec, &[player, object_kind, index, scene]);
            let current = read(ctx.groups(), slot, 0x570d);
            ctx.delete(current, 1);
        }
        if index >= read(ctx.groups(), limit, 0x5738) {
            write(ctx.groups_mut(), limit, index.wrapping_add(1), 0x5743);
        }
        (index, object_kind, prefix)
    } else {
        let object_kind = ctx.kind(scene);
        let prefix = (((object_kind & 0xf) | 0x10) << 24) | ((player & 0xff) << 16);
        let clock_ms = ctx.clock_ms();
        let low = clock_ms as u32;
        let high = (clock_ms >> 32) as i32;
        let available = (0..3000u32).find(|&index| {
            let slot = group.wrapping_add(index.wrapping_mul(4));
            if read(ctx.groups(), slot, 0x587c) != 0 {
                return false;
            }
            let old = read(ctx.groups(), slot.wrapping_add(0x158388 - 0x1554a8), 0x5886);
            let (diff_low, borrow) = low.overflowing_sub(old);
            let (diff_high, overflow) = high.overflowing_sub(i32::from(borrow));
            // JS uses the high subtraction's sign flag. JG also checks OF and ZF.
            if diff_high < 0 || ((diff_high == 0 || overflow) && diff_low <= 30000) {
                return false;
            }
            ctx.camera_flag() == 0 || object_kind != 5 || ctx.reserved_byte(index) == 0
        });
        let Some(index) = available else {
            ctx.error(0x100237d0, 0);
            return 0;
        };
        if (index as i32) >= (read(ctx.groups(), limit, 0x5903) as i32) {
            write(ctx.groups_mut(), limit, index.wrapping_add(1), 0x590e);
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
    let flags = read(ctx.groups(), flags_slot, store_flags) | flags;
    write(ctx.groups_mut(), flags_slot, flags, store_flags);
    write(ctx.groups_mut(), slot, scene, store_scene);
    write(
        ctx.groups_mut(),
        slot.wrapping_add(0x158388 - 0x1554a8),
        id,
        store_id,
    );
    write_byte(
        ctx.groups_mut(),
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
                write_byte(ctx.groups_mut(), address, byte, store);
                if byte == 0 {
                    break;
                }
                address = address.wrapping_add(1);
            }
        } else {
            write_byte(ctx.groups_mut(), address, 0, absent);
        }
    }
    ctx.set_id(scene, id);

    let class = object_kind.wrapping_mul(3001 * 4);
    let class_count = read(ctx.classes(), class, read_class);
    let entry = class
        .wrapping_add(class_count.wrapping_mul(4))
        .wrapping_add(4);
    write(ctx.classes_mut(), entry, scene, store_object);
    let class_count = read(ctx.classes(), class, reread_class);
    write(
        ctx.classes_mut(),
        class,
        class_count.wrapping_add(1),
        store_class,
    );

    let interface = slot.wrapping_add(0x15e148 - 0x1554a8);
    let mut out = scene;
    if ctx.query(scene, 0x18, &mut out) != 0 {
        write(ctx.groups_mut(), interface, out, store_interface);
    } else {
        write(ctx.groups_mut(), interface, 0, clear_interface);
    }
    let count = ctx.object_count();
    ctx.set_object_count(count.wrapping_add(1));
    1
}

/// World3D.dll RVA 0x5ea0. Callbacks may change the current tables and count.
pub fn unregister_object_live_5ea0(
    ctx: &mut impl UnregistrationHost,
    queue: u32,
    scene: u32,
) -> u32 {
    let id = ctx.object_id(scene);
    if id == 0 {
        return 0;
    }
    let kind = (id >> 24) & 15;
    let player = (id >> 16) & 255;
    let index = id & 0xffff;
    if player >= 8 {
        ctx.error(0x100238ec, 0);
        return 0;
    }

    let group = player.wrapping_mul(GROUP_WORDS as u32 * 4);
    let limit_slot = group.wrapping_add(LIMIT_WORD as u32 * 4);
    let limit = read(ctx.groups(), limit_slot, 0x5f08);
    if (index as i32) >= (limit as i32) {
        ctx.format(0x1013d520, 0x100238b8, &[id, player, limit]);
        ctx.error(0x1013d520, 0);
        return 0;
    }
    let slot = group.wrapping_add(index.wrapping_mul(4));
    if read(ctx.groups(), slot, 0x5f5e) == 0 {
        ctx.error(0x10023894, 0);
        return 0;
    }
    write(ctx.groups_mut(), slot, 0, 0x5f6a);
    write(
        ctx.groups_mut(),
        slot.wrapping_add(0x15e148 - 0x1554a8),
        0,
        0x5f70,
    );
    let game_ms = ctx.game_ms();
    write(
        ctx.groups_mut(),
        slot.wrapping_add(0x158388 - 0x1554a8),
        game_ms,
        0x5f7f,
    );

    if matches!(kind, 3 | 4) {
        let object = ctx.landscape(queue);
        let mut out = 0;
        if object != 0 && ctx.query(object, 0x302, &mut out) != 0 {
            ctx.remove(out, scene);
        }
    }

    let mut limit = read(ctx.groups(), limit_slot, 0x5fc5);
    if index == limit.wrapping_sub(1) {
        let mut last = group.wrapping_add(limit.wrapping_mul(4)).wrapping_sub(4);
        let mut pointer = read(ctx.groups(), last, 0x5fd6);
        while pointer == 0 {
            limit = limit.wrapping_sub(1);
            last = last.wrapping_sub(4);
            if limit == 0 {
                break;
            }
            pointer = read(ctx.groups(), last, 0x5ff0);
        }
        write(ctx.groups_mut(), limit_slot, limit, 0x5ff5);
    }

    let class = kind.wrapping_mul(3001 * 4);
    let mut class_count = read(ctx.classes(), class, 0x6010);
    let mut index = 0u32;
    let mut entry = class.wrapping_add(4);
    while (index as i32) < (class_count as i32) {
        if read(ctx.classes(), entry, 0x6024) == scene {
            let mut shifted = index;
            let mut address = entry;
            let mut end = class_count.wrapping_sub(1);
            while (shifted as i32) < (end as i32) {
                let value = read(ctx.classes(), address.wrapping_add(4), 0x6033);
                shifted = shifted.wrapping_add(1);
                write(ctx.classes_mut(), address, value, 0x6037);
                end = read(ctx.classes(), class, 0x6039).wrapping_sub(1);
                address = address.wrapping_add(4);
            }
            let class_count = read(ctx.classes(), class, 0x6047);
            write(
                ctx.classes_mut(),
                class,
                class_count.wrapping_sub(1),
                0x6047,
            );
        }
        class_count = read(ctx.classes(), class, 0x604d);
        index = index.wrapping_add(1);
        entry = entry.wrapping_add(4);
    }

    let count = ctx.object_count();
    ctx.set_object_count(count.wrapping_sub(1));
    1
}

// The slice-based entry points retain the existing callers. Their adapters
// cannot reenter the tables. A live owner implements the host traits directly.
struct LegacyStorage<'a> {
    groups: &'a mut [u32],
    classes: &'a mut [u32],
    count: &'a mut u32,
}

type Unary<'a, C> = &'a mut dyn FnMut(&mut C, u32) -> u32;
type Binary<'a, C> = &'a mut dyn FnMut(&mut C, u32, u32) -> u32;
type Query<'a, C> = &'a mut dyn FnMut(&mut C, u32, u32, &mut u32) -> u32;
type Format<'a, C> = &'a mut dyn FnMut(&mut C, u32, u32, &[u32]) -> u32;
type Delete<'a, C> = &'a mut dyn FnMut(&mut C, &mut [u32], &mut [u32], &mut u32, u32, u32) -> u32;
type Remove<'a, C> = &'a mut dyn FnMut(&mut C, &mut [u32], u32, u32) -> u32;

struct LegacyRegistration<'a, C> {
    storage: LegacyStorage<'a>,
    ctx: &'a mut C,
    clock_ms: u64,
    camera_flag: u8,
    reserved: &'a [u8],
    object_id: Unary<'a, C>,
    kind: Unary<'a, C>,
    set_id: Binary<'a, C>,
    query: Query<'a, C>,
    property: Query<'a, C>,
    read_word: Unary<'a, C>,
    format: Format<'a, C>,
    error: Binary<'a, C>,
    delete: Delete<'a, C>,
}

struct LegacyUnregistration<'a, C> {
    storage: LegacyStorage<'a>,
    ctx: &'a mut C,
    game_ms: u32,
    object_id: Unary<'a, C>,
    landscape: Unary<'a, C>,
    query: Query<'a, C>,
    remove: Remove<'a, C>,
    format: Format<'a, C>,
    error: Binary<'a, C>,
}

macro_rules! legacy_storage_and_calls {
    ($adapter:ident) => {
        impl<C> RegistryStorage for $adapter<'_, C> {
            fn groups(&self) -> &[u32] {
                self.storage.groups
            }
            fn groups_mut(&mut self) -> &mut [u32] {
                self.storage.groups
            }
            fn classes(&self) -> &[u32] {
                self.storage.classes
            }
            fn classes_mut(&mut self) -> &mut [u32] {
                self.storage.classes
            }
            fn object_count(&mut self) -> u32 {
                *self.storage.count
            }
            fn set_object_count(&mut self, count: u32) {
                *self.storage.count = count;
            }
        }
        impl<C> RegistryCalls for $adapter<'_, C> {
            fn object_id(&mut self, scene: u32) -> u32 {
                (self.object_id)(self.ctx, scene)
            }
            fn query(&mut self, scene: u32, iid: u32, output: &mut u32) -> u32 {
                (self.query)(self.ctx, scene, iid, output)
            }
            fn format(&mut self, destination: u32, format: u32, args: &[u32]) -> u32 {
                (self.format)(self.ctx, destination, format, args)
            }
            fn error(&mut self, message: u32, argument: u32) -> u32 {
                (self.error)(self.ctx, message, argument)
            }
        }
    };
}

legacy_storage_and_calls!(LegacyRegistration);
legacy_storage_and_calls!(LegacyUnregistration);

impl<C> RegistrationHost for LegacyRegistration<'_, C> {
    fn clock_ms(&mut self) -> u64 {
        self.clock_ms
    }
    fn camera_flag(&mut self) -> u8 {
        self.camera_flag
    }
    fn reserved_byte(&mut self, index: u32) -> u8 {
        *self.reserved.get(index as usize).unwrap_or_else(|| {
            panic!("World3D.dll RVA 0x58b8: unmapped reserved camera byte {index:#x}")
        })
    }
    fn kind(&mut self, scene: u32) -> u32 {
        (self.kind)(self.ctx, scene)
    }
    fn set_id(&mut self, scene: u32, id: u32) -> u32 {
        (self.set_id)(self.ctx, scene, id)
    }
    fn property(&mut self, scene: u32, key: u32, output: &mut u32) -> u32 {
        (self.property)(self.ctx, scene, key, output)
    }
    fn read_word(&mut self, address: u32) -> u32 {
        (self.read_word)(self.ctx, address)
    }
    fn delete(&mut self, scene: u32, flag: u32) -> u32 {
        (self.delete)(
            self.ctx,
            self.storage.groups,
            self.storage.classes,
            self.storage.count,
            scene,
            flag,
        )
    }
}

impl<C> UnregistrationHost for LegacyUnregistration<'_, C> {
    fn game_ms(&mut self) -> u32 {
        self.game_ms
    }
    fn landscape(&mut self, queue: u32) -> u32 {
        (self.landscape)(self.ctx, queue)
    }
    fn remove(&mut self, interface: u32, scene: u32) -> u32 {
        (self.remove)(self.ctx, self.storage.groups, interface, scene)
    }
}

/// World3D.dll RVA 0x55f0, slice-based entry point.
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
    register_object_live_55f0(
        &mut LegacyRegistration {
            storage: LegacyStorage {
                groups,
                classes,
                count,
            },
            ctx,
            clock_ms,
            camera_flag,
            reserved,
            object_id: &mut object_id,
            kind: &mut kind,
            set_id: &mut set_id,
            query: &mut query,
            property: &mut property,
            read_word: &mut read_word,
            format: &mut format,
            error: &mut error,
            delete: &mut delete,
        },
        Registration {
            scene,
            player,
            name1,
            name2,
            flags,
        },
    )
}

/// World3D.dll RVA 0x5ea0, slice-based entry point.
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
    unregister_object_live_5ea0(
        &mut LegacyUnregistration {
            storage: LegacyStorage {
                groups,
                classes,
                count,
            },
            ctx,
            game_ms,
            object_id: &mut object_id,
            landscape: &mut landscape,
            query: &mut query,
            remove: &mut remove,
            format: &mut format,
            error: &mut error,
        },
        queue,
        scene,
    )
}

#[cfg(test)]
mod tests;
