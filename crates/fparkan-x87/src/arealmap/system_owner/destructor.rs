use crate::arealmap::arrays::player_rows::{PlayerRowCall, PlayerRowMemory};
use crate::arealmap::arrays::system_area_groups::{
    delete_primary_system_area_group_25630, delete_secondary_system_area_group_25680,
};
use crate::arealmap::arrays::system_areas::SystemAreaMemory;
use crate::arealmap::arrays::system_rows::destroy_system_rows_2b1d0;
use crate::arealmap::system_resource::SystemResourceHost;
use crate::ngi32::driver::Heap;

use super::{clear_system_resources, DESTRUCTOR_SITES};

fn clear_array_words(heap: &mut Heap, group: u32, sites: [u32; 3]) {
    for (offset, site) in [0xc, 8, 4].into_iter().zip(sites) {
        heap.set_word(group.wrapping_add(offset), 0, site);
    }
}

pub(super) fn delete_raw_array(
    heap: &mut Heap,
    group: u32,
    sites: [u32; 5],
    host: &mut impl PlayerRowMemory,
) {
    let address = heap.word(group.wrapping_add(0xc), sites[0]);
    if address != 0 {
        host.delete(heap, address, sites[1]);
    }
    clear_array_words(heap, group, [sites[2], sites[3], sites[4]]);
}

pub(super) fn delete_virtual_array(
    heap: &mut Heap,
    group: u32,
    sites: [u32; 6],
    host: &mut impl SystemAreaMemory,
) {
    let address = heap.word(group.wrapping_add(0xc), sites[0]);
    if address != 0 {
        let table = heap.word(address, sites[1]);
        host.release_aux(heap, address, table, 3, sites[2]);
    }
    clear_array_words(heap, group, [sites[3], sites[4], sites[5]]);
}

/// ArealMap.dll RVA 0x1c5a0. Delete a single allocation and clear its slot.
fn delete_allocation_1c5a0(heap: &mut Heap, slot: u32, host: &mut impl PlayerRowMemory) {
    let address = heap.word(slot, 0x1c5a5);
    if address != 0 {
        host.delete(heap, address, 0x1c5aa);
    }
    heap.set_word(slot, 0, 0x1c5b2);
}

/// ArealMap.dll RVA 0x61d0. Destroy one inline string.
pub(super) fn destroy_string_061d0(
    heap: &mut Heap,
    string: u32,
    image: u32,
    host: &mut impl PlayerRowMemory,
) {
    let data = heap.word(string.wrapping_add(8), 0x61d6);
    heap.set_word(string, image.wrapping_add(0x39be8), 0x61d9);
    if data != 0 {
        host.delete(heap, data, 0x61e4);
    }
    heap.set_word(string.wrapping_add(8), 0, 0x61ec);
    heap.set_word(string.wrapping_add(4), 0, 0x61ef);
}

/// ArealMap.dll RVA 0x29420. Destroy the 16-byte string rows and their cookie.
pub(super) fn delete_string_rows_29420(
    heap: &mut Heap,
    slot: u32,
    image: u32,
    host: &mut impl PlayerRowMemory,
) {
    let rows = heap.word(slot, 0x29423);
    if rows != 0 {
        let base = rows.wrapping_sub(4);
        let count = heap.word(base, 0x29429);
        for index in (0..count).rev() {
            let string = rows.wrapping_add(index.wrapping_mul(0x10));
            destroy_string_061d0(heap, string, image, host);
        }
        host.delete(heap, base, 0x2943f);
    }
    heap.set_word(slot, 0, 0x29448);
}

/// ArealMap.dll RVA 0x6190. Destroy a 0x28-byte row's embedded array.
fn destroy_inline_array_06190(
    heap: &mut Heap,
    row: u32,
    image: u32,
    host: &mut impl PlayerRowMemory,
) {
    let group = row.wrapping_add(4);
    heap.set_word(group, image.wrapping_add(0x39260), 0x6193);
    delete_raw_array(heap, group, [0x619a, 0x61a2, 0x61aa, 0x61b1, 0x61b8], host);
}

/// ArealMap.dll RVA 0x25020. Delete the index tree's two storage arrays.
fn destroy_index_tree_25020(
    heap: &mut Heap,
    tree: u32,
    image: u32,
    host: &mut impl PlayerRowMemory,
) {
    heap.set_word(tree, image.wrapping_add(0x39b0c), 0x2503e);
    let links = tree.wrapping_add(0x18);
    heap.set_word(links, image.wrapping_add(0x39704), 0x25044);
    delete_raw_array(
        heap,
        links,
        [0x2504b, 0x25059, 0x25061, 0x25064, 0x25067],
        host,
    );
    let nodes = tree.wrapping_add(4);
    heap.set_word(nodes, image.wrapping_add(0x39224), 0x2506a);
    delete_raw_array(
        heap,
        nodes,
        [0x25071, 0x25081, 0x2508d, 0x25090, 0x25093],
        host,
    );
}

/// ArealMap.dll RVA 0x25f30. Destroy the path and its embedded arrays.
pub(super) fn destroy_path_25f30(
    heap: &mut Heap,
    path: u32,
    image: u32,
    host: &mut impl SystemAreaMemory,
) {
    heap.set_word(path, image.wrapping_add(0x39b18), 0x25f4e);
    for (offset, table, site, sites) in [
        (
            0x94,
            0x39b1c,
            0x25f54,
            [0x25f5e, 0x25f73, 0x25f7b, 0x25f81, 0x25f87],
        ),
        (
            0x80,
            0x39b34,
            0x25f8d,
            [0x25f97, 0x25fa7, 0x25faf, 0x25fb5, 0x25fbb],
        ),
    ] {
        let array = path.wrapping_add(offset);
        heap.set_word(array, image.wrapping_add(table), site);
        delete_raw_array(heap, array, sites, host);
    }
    let rows_group = path.wrapping_add(0x6c);
    heap.set_word(rows_group, image.wrapping_add(0x39b4c), 0x25fc1);
    let rows = heap.word(rows_group.wrapping_add(0xc), 0x25fc8);
    if rows != 0 {
        let base = rows.wrapping_sub(4);
        let count = heap.word(base, 0x25fd4);
        for index in (0..count).rev() {
            destroy_inline_array_06190(
                heap,
                rows.wrapping_add(index.wrapping_mul(0x28)),
                image,
                host,
            );
        }
        host.delete(heap, base, 0x25fea);
    }
    clear_array_words(heap, rows_group, [0x25ff3, 0x25ff6, 0x25ff9]);

    let dynamic = path.wrapping_add(0x58);
    heap.set_word(dynamic, image.wrapping_add(0x39b64), 0x25ffc);
    delete_virtual_array(
        heap,
        dynamic,
        [0x26003, 0x2600e, 0x26012, 0x26014, 0x26017, 0x2601a],
        host,
    );

    let base = path.wrapping_add(0x14);
    heap.set_word(base, image.wrapping_add(0x39b7c), 0x26024);
    let array = base.wrapping_add(0x30);
    heap.set_word(array, image.wrapping_add(0x39260), 0x2602a);
    delete_raw_array(
        heap,
        array,
        [0x26031, 0x26041, 0x26049, 0x2604c, 0x2604f],
        host,
    );
    heap.set_word(base, image.wrapping_add(0x39b88), 0x26052);
    let array = base.wrapping_add(0x20);
    heap.set_word(array, image.wrapping_add(0x39b80), 0x26058);
    let address = heap.word(array.wrapping_add(0xc), 0x2605f);
    if address != 0 {
        host.delete(heap, address, 0x2606f);
    }
    heap.set_word(array.wrapping_add(0xc), 0, 0x2607b);
    heap.set_word(array.wrapping_add(4), 0, 0x2607e);
    heap.set_word(array.wrapping_add(8), 0, 0x26081);
}

/// ArealMap.dll RVA 0x26390. Destroy the path's tree before its base members.
pub(super) fn destroy_path_26390(
    heap: &mut Heap,
    path: u32,
    image: u32,
    host: &mut impl SystemAreaMemory,
) {
    heap.set_word(path, image.wrapping_add(0x39930), 0x263b1);
    let tree = path.wrapping_add(0xb4);
    heap.set_word(tree, image.wrapping_add(0x39b0c), 0x263c7);
    heap.set_word(
        tree.wrapping_add(0x18),
        image.wrapping_add(0x39704),
        0x263cd,
    );
    delete_raw_array(
        heap,
        tree.wrapping_add(0x18),
        [0x263d4, 0x263e1, 0x263e9, 0x263ec, 0x263ef],
        host,
    );
    heap.set_word(tree.wrapping_add(4), image.wrapping_add(0x39224), 0x263f2);
    delete_raw_array(
        heap,
        tree.wrapping_add(4),
        [0x263f9, 0x26405, 0x2640d, 0x26410, 0x26413],
        host,
    );

    heap.set_word(path, image.wrapping_add(0x39b18), 0x26416);
    for (offset, table, site, sites) in [
        (
            0x94,
            0x39b1c,
            0x2641c,
            [0x26426, 0x26439, 0x26441, 0x26447, 0x2644d],
        ),
        (
            0x80,
            0x39b34,
            0x26453,
            [0x2645d, 0x2646d, 0x26475, 0x2647b, 0x26481],
        ),
    ] {
        let group = path.wrapping_add(offset);
        heap.set_word(group, image.wrapping_add(table), site);
        delete_raw_array(heap, group, sites, host);
    }
    let rows_group = path.wrapping_add(0x6c);
    heap.set_word(rows_group, image.wrapping_add(0x39b4c), 0x26487);
    let rows = heap.word(rows_group.wrapping_add(0xc), 0x2648e);
    if rows != 0 {
        let base = rows.wrapping_sub(4);
        let count = heap.word(base, 0x2649a);
        for index in (0..count).rev() {
            destroy_inline_array_06190(
                heap,
                rows.wrapping_add(index.wrapping_mul(0x28)),
                image,
                host,
            );
        }
        host.delete(heap, base, 0x264af);
    }
    clear_array_words(heap, rows_group, [0x264b7, 0x264ba, 0x264bd]);
    let dynamic = path.wrapping_add(0x58);
    heap.set_word(dynamic, image.wrapping_add(0x39b64), 0x264c0);
    delete_virtual_array(
        heap,
        dynamic,
        [0x264c7, 0x264d3, 0x264d7, 0x264d9, 0x264dc, 0x264df],
        host,
    );

    let base = path.wrapping_add(0x14);
    heap.set_word(base, image.wrapping_add(0x39b7c), 0x264e9);
    let array = base.wrapping_add(0x30);
    heap.set_word(array, image.wrapping_add(0x39260), 0x264ef);
    delete_raw_array(
        heap,
        array,
        [0x264f6, 0x26506, 0x2650e, 0x26511, 0x26514],
        host,
    );
    heap.set_word(base, image.wrapping_add(0x39b88), 0x26517);
    let array = base.wrapping_add(0x20);
    heap.set_word(array, image.wrapping_add(0x39b80), 0x2651d);
    let data = heap.word(array.wrapping_add(0xc), 0x26524);
    if data != 0 {
        host.delete(heap, data, 0x26534);
    }
    for (offset, site) in [(0xc, 0x26540), (4, 0x26543), (8, 0x26546)] {
        heap.set_word(array.wrapping_add(offset), 0, site);
    }
}

/// ArealMap.dll RVA 0x1d560. Destroy the System's members in native order.
fn destroy_system_1d560(
    heap: &mut Heap,
    system: u32,
    call: PlayerRowCall,
    host: &mut impl SystemResourceHost,
) {
    let image = call.image;
    for (offset, table, site) in [
        (0, 0x39810, 0x1d581),
        (4, 0x39800, 0x1d587),
        (8, 0x397f8, 0x1d58e),
    ] {
        heap.set_word(system.wrapping_add(offset), image.wrapping_add(table), site);
    }
    clear_system_resources(heap, system, image, &DESTRUCTOR_SITES, host);
    let counters = image.wrapping_add(0x42d8c);
    let active = heap.word(counters, 0x1d601);
    heap.set_word(counters, active.wrapping_sub(1), 0x1d60f);

    let strings = system.wrapping_add(0x280);
    heap.set_word(strings, image.wrapping_add(0x3991c), 0x1d619);
    heap.set_word(
        strings.wrapping_add(0x18),
        image.wrapping_add(0x39ac8),
        0x1d627,
    );
    delete_string_rows_29420(heap, strings.wrapping_add(0x24), image, host);
    heap.set_word(strings.wrapping_add(0x20), 0, 0x1d633);
    heap.set_word(strings.wrapping_add(0x1c), 0, 0x1d636);
    heap.set_word(
        strings.wrapping_add(4),
        image.wrapping_add(0x39224),
        0x1d641,
    );
    delete_allocation_1c5a0(heap, strings.wrapping_add(0x10), host);
    heap.set_word(strings.wrapping_add(0xc), 0, 0x1d64d);
    heap.set_word(strings.wrapping_add(8), 0, 0x1d650);

    let array = system.wrapping_add(0x254);
    heap.set_word(array, image.wrapping_add(0x393dc), 0x1d65d);
    heap.set_word(
        array.wrapping_add(0x18),
        image.wrapping_add(0x39360),
        0x1d66b,
    );
    delete_allocation_1c5a0(heap, array.wrapping_add(0x24), host);
    heap.set_word(array.wrapping_add(0x20), 0, 0x1d677);
    heap.set_word(array.wrapping_add(0x1c), 0, 0x1d67a);
    heap.set_word(array.wrapping_add(4), image.wrapping_add(0x39224), 0x1d685);
    delete_allocation_1c5a0(heap, array.wrapping_add(0x10), host);
    heap.set_word(array.wrapping_add(0xc), 0, 0x1d691);
    heap.set_word(array.wrapping_add(8), 0, 0x1d694);

    for (offset, table, site, sites) in [
        (
            0x220,
            0x39260,
            0x1d6a1,
            [0x1d6a7, 0x1d6b2, 0x1d6ba, 0x1d6c0, 0x1d6c6],
        ),
        (
            0x20c,
            0x39360,
            0x1d6cc,
            [0x1d6d6, 0x1d6e6, 0x1d6ee, 0x1d6fa, 0x1d700],
        ),
    ] {
        let group = system.wrapping_add(offset);
        heap.set_word(group, image.wrapping_add(table), site);
        delete_raw_array(heap, group, sites, host);
    }
    destroy_system_rows_2b1d0(heap, system.wrapping_add(0x1cc), call, host);

    let grid = system.wrapping_add(0x1b8);
    heap.set_word(grid, image.wrapping_add(0x39928), 0x1d710);
    let grid_slots = heap.word(grid.wrapping_add(0xc), 0x1d717);
    if grid_slots != 0 {
        host.delete(heap, grid_slots, 0x1d724);
    }
    heap.set_word(grid.wrapping_add(0xc), 0, 0x1d72c);
    heap.set_word(grid.wrapping_add(4), 0, 0x1d72f);
    heap.set_word(grid.wrapping_add(8), 0, 0x1d732);

    let path = system.wrapping_add(0xb4);
    heap.set_word(path, image.wrapping_add(0x39930), 0x1d73f);
    let tree = path.wrapping_add(0xb4);
    heap.set_word(tree, image.wrapping_add(0x39abc), 0x1d751);
    destroy_index_tree_25020(heap, tree, image, host);
    destroy_path_25f30(heap, path, image, host);

    for (offset, table, site, sites) in [
        (
            0xa0,
            0x39934,
            0x1d768,
            [0x1d772, 0x1d781, 0x1d785, 0x1d787, 0x1d78d, 0x1d793],
        ),
        (
            0x8c,
            0x3994c,
            0x1d799,
            [0x1d7a3, 0x1d7b2, 0x1d7b6, 0x1d7b8, 0x1d7be, 0x1d7c4],
        ),
    ] {
        let group = system.wrapping_add(offset);
        heap.set_word(group, image.wrapping_add(table), site);
        delete_virtual_array(heap, group, sites, host);
    }
    for (offset, table, site, sites) in [
        (
            0x78,
            0x39260,
            0x1d7ca,
            [0x1d7cd, 0x1d7de, 0x1d7e6, 0x1d7ec, 0x1d7f2],
        ),
        (
            0x60,
            0x39278,
            0x1d7f5,
            [0x1d7fc, 0x1d809, 0x1d811, 0x1d814, 0x1d817],
        ),
        (
            0x4c,
            0x39964,
            0x1d81a,
            [0x1d821, 0x1d82e, 0x1d836, 0x1d839, 0x1d83c],
        ),
    ] {
        let group = system.wrapping_add(offset);
        heap.set_word(group, image.wrapping_add(table), site);
        delete_raw_array(heap, group, sites, host);
    }

    delete_secondary_system_area_group_25680(heap, system.wrapping_add(0x38), 0, call, host);
    delete_primary_system_area_group_25630(heap, system.wrapping_add(0x24), 0, call, host);
}

/// ArealMap.dll RVA 0x24cd0. Run the destructor and delete the owner for flag 1.
pub fn delete_system_24cd0(
    heap: &mut Heap,
    system: u32,
    flags: u32,
    call: PlayerRowCall,
    host: &mut impl SystemResourceHost,
) -> u32 {
    destroy_system_1d560(heap, system, call, host);
    if flags & 1 != 0 {
        host.delete(heap, system, 0x24ce0);
    }
    system
}
