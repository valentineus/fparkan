//! The MSVC unwind map for ArealMap.dll RVA 0x1cfb0 and 0x26170.

use crate::arealmap::arrays::player_rows::{PlayerRowCall, PlayerRowMemory};
use crate::arealmap::arrays::system_areas::SystemAreaMemory;
use crate::arealmap::arrays::system_rows::destroy_system_rows_2b1d0;
use crate::ngi32::driver::Heap;

use super::destructor::{
    delete_raw_array, delete_virtual_array, destroy_path_25f30, destroy_path_26390,
    destroy_string_061d0,
};

fn raw_group(
    heap: &mut Heap,
    group: u32,
    table: u32,
    entry: u32,
    image: u32,
    host: &mut impl PlayerRowMemory,
) {
    heap.set_word(group, image.wrapping_add(table), entry + 3);
    delete_raw_array(
        heap,
        group,
        [
            entry + 9,
            entry + 0x11,
            entry + 0x19,
            entry + 0x20,
            entry + 0x27,
        ],
        host,
    );
}

fn virtual_group(
    heap: &mut Heap,
    group: u32,
    table: u32,
    entry: u32,
    image: u32,
    host: &mut impl SystemAreaMemory,
) {
    heap.set_word(group, image.wrapping_add(table), entry + 3);
    delete_virtual_array(
        heap,
        group,
        [
            entry + 9,
            entry + 0x10,
            entry + 0x14,
            entry + 0x16,
            entry + 0x1d,
            entry + 0x24,
        ],
        host,
    );
}

fn destroy_group_25420(heap: &mut Heap, group: u32, image: u32, host: &mut impl SystemAreaMemory) {
    heap.set_word(group, image.wrapping_add(0x39928), 0x25423);
    let data = heap.word(group.wrapping_add(0xc), 0x25429);
    if data != 0 {
        host.delete(heap, data, 0x25431);
    }
    for (offset, site) in [(0xc, 0x25439), (4, 0x25447), (8, 0x25440)] {
        heap.set_word(group.wrapping_add(offset), 0, site);
    }
}

fn string_group(
    heap: &mut Heap,
    group: u32,
    image: u32,
    full: bool,
    host: &mut impl SystemAreaMemory,
) {
    let (table, load, free, clear) = if full {
        (0x26a24, 0x26a2b, 0x26a4e, [0x26a57, 0x26a5a, 0x26a5d])
    } else {
        (0x252e3, 0x252e9, 0x25306, [0x2530f, 0x25316, 0x2531d])
    };
    heap.set_word(group, image.wrapping_add(0x39ac8), table);
    let rows = heap.word(group.wrapping_add(0xc), load);
    if rows != 0 {
        let base = rows.wrapping_sub(4);
        let count = heap.word(base, load + 0xf);
        for index in (0..count).rev() {
            destroy_string_061d0(heap, rows.wrapping_add(index.wrapping_mul(16)), image, host);
        }
        host.delete(heap, base, free);
    }
    for (offset, site) in [0xc, 8, 4].into_iter().zip(clear) {
        heap.set_word(group.wrapping_add(offset), 0, site);
    }
}

fn pair(heap: &mut Heap, owner: u32, strings: bool, image: u32, host: &mut impl SystemAreaMemory) {
    if strings {
        heap.set_word(owner, image.wrapping_add(0x3991c), 0x26a1e);
        string_group(heap, owner.wrapping_add(0x18), image, true, host);
    } else {
        heap.set_word(owner, image.wrapping_add(0x393dc), 0x7980);
        heap.set_word(
            owner.wrapping_add(0x18),
            image.wrapping_add(0x39360),
            0x7984,
        );
        let slot = owner.wrapping_add(0x24);
        let data = heap.word(slot, 0x798b);
        if data != 0 {
            host.delete(heap, data, 0x7999);
        }
        for (offset, site) in [(0x24, 0x79a1), (0x20, 0x79a4), (0x1c, 0x79a7)] {
            heap.set_word(owner.wrapping_add(offset), 0, site);
        }
    }
    heap.set_word(
        owner.wrapping_add(4),
        image.wrapping_add(0x39224),
        if strings { 0x26a60 } else { 0x79aa },
    );
    let data = heap.word(
        owner.wrapping_add(0x10),
        if strings { 0x26a67 } else { 0x79b1 },
    );
    if data != 0 {
        host.delete(heap, data, if strings { 0x26a77 } else { 0x79c1 });
    }
    for (offset, site) in [(0x10, 0x79c9), (0xc, 0x79d0), (8, 0x79d3)] {
        heap.set_word(owner.wrapping_add(offset), 0, site);
    }
}

// Each entry below corresponds to a distinct native destructor. Their array
// layouts share the same operations, with different tables and instruction RVAs.
fn destroy_group_25330(heap: &mut Heap, group: u32, image: u32, host: &mut impl SystemAreaMemory) {
    virtual_group(heap, group, 0x39994, 0x25330, image, host);
}
fn destroy_group_25360(heap: &mut Heap, group: u32, image: u32, host: &mut impl SystemAreaMemory) {
    virtual_group(heap, group, 0x3997c, 0x25360, image, host);
}
fn destroy_group_25390(heap: &mut Heap, group: u32, image: u32, host: &mut impl PlayerRowMemory) {
    raw_group(heap, group, 0x39964, 0x25390, image, host);
}
fn destroy_group_04130(heap: &mut Heap, group: u32, image: u32, host: &mut impl PlayerRowMemory) {
    raw_group(heap, group, 0x39278, 0x4130, image, host);
}
fn destroy_group_04ce0(heap: &mut Heap, group: u32, image: u32, host: &mut impl PlayerRowMemory) {
    raw_group(heap, group, 0x39260, 0x4ce0, image, host);
}
fn destroy_group_253c0(heap: &mut Heap, group: u32, image: u32, host: &mut impl SystemAreaMemory) {
    virtual_group(heap, group, 0x3994c, 0x253c0, image, host);
}
fn destroy_group_253f0(heap: &mut Heap, group: u32, image: u32, host: &mut impl SystemAreaMemory) {
    virtual_group(heap, group, 0x39934, 0x253f0, image, host);
}
fn destroy_group_06660(heap: &mut Heap, group: u32, image: u32, host: &mut impl PlayerRowMemory) {
    raw_group(heap, group, 0x39360, 0x6660, image, host);
}
fn destroy_group_03610(heap: &mut Heap, group: u32, image: u32, host: &mut impl PlayerRowMemory) {
    raw_group(heap, group, 0x39224, 0x3610, image, host);
}
fn destroy_group_26250(heap: &mut Heap, group: u32, image: u32, host: &mut impl PlayerRowMemory) {
    raw_group(heap, group, 0x39704, 0x26250, image, host);
}
fn destroy_group_252e0(heap: &mut Heap, group: u32, image: u32, host: &mut impl SystemAreaMemory) {
    string_group(heap, group, image, false, host);
}
fn destroy_pair_07960(heap: &mut Heap, owner: u32, image: u32, host: &mut impl SystemAreaMemory) {
    pair(heap, owner, false, image, host);
}
fn destroy_pair_26a00(heap: &mut Heap, owner: u32, image: u32, host: &mut impl SystemAreaMemory) {
    pair(heap, owner, true, image, host);
}

/// The 0x26170 constructor owns both groups once its first virtual grow starts.
pub(super) fn unwind_tree(heap: &mut Heap, tree: u32, image: u32, host: &mut impl PlayerRowMemory) {
    destroy_group_26250(heap, tree.wrapping_add(0x18), image, host);
    destroy_group_03610(heap, tree.wrapping_add(4), image, host);
}

/// Execute the constructor's unwind actions in the order of its native state map.
pub(super) fn unwind_system(
    heap: &mut Heap,
    system: u32,
    mut state: u8,
    call: PlayerRowCall,
    host: &mut impl SystemAreaMemory,
) {
    let image = call.image;
    loop {
        state = match state {
            0 => {
                destroy_group_25330(heap, system.wrapping_add(0x24), image, host);
                return;
            }
            1 => {
                destroy_group_25360(heap, system.wrapping_add(0x38), image, host);
                0
            }
            2 => {
                destroy_group_25390(heap, system.wrapping_add(0x4c), image, host);
                1
            }
            3 => {
                destroy_group_04130(heap, system.wrapping_add(0x60), image, host);
                2
            }
            4 => {
                destroy_group_04ce0(heap, system.wrapping_add(0x78), image, host);
                3
            }
            5 => {
                destroy_group_253c0(heap, system.wrapping_add(0x8c), image, host);
                4
            }
            6 => {
                destroy_group_253f0(heap, system.wrapping_add(0xa0), image, host);
                5
            }
            7 => {
                destroy_path_25f30(heap, system.wrapping_add(0xb4), image, host);
                6
            }
            8 => {
                destroy_path_26390(heap, system.wrapping_add(0xb4), image, host);
                6
            }
            9 => {
                destroy_group_25420(heap, system.wrapping_add(0x1b8), image, host);
                8
            }
            10 => {
                destroy_system_rows_2b1d0(heap, system.wrapping_add(0x1cc), call, host);
                9
            }
            11 => {
                destroy_group_06660(heap, system.wrapping_add(0x20c), image, host);
                10
            }
            12 => {
                destroy_group_04ce0(heap, system.wrapping_add(0x220), image, host);
                11
            }
            13 => {
                destroy_group_03610(heap, system.wrapping_add(0x258), image, host);
                12
            }
            14 => {
                destroy_group_06660(heap, system.wrapping_add(0x26c), image, host);
                13
            }
            15 => {
                destroy_pair_07960(heap, system.wrapping_add(0x254), image, host);
                12
            }
            16 => {
                destroy_group_03610(heap, system.wrapping_add(0x284), image, host);
                15
            }
            17 => {
                destroy_group_252e0(heap, system.wrapping_add(0x298), image, host);
                16
            }
            18 => {
                destroy_pair_26a00(heap, system.wrapping_add(0x280), image, host);
                15
            }
            _ => panic!("ArealMap.dll RVA 0x1cfb0: unsupported unwind state {state}"),
        };
    }
}
