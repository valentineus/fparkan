use crate::arealmap::arrays::player_rows::PlayerRowCall;
use crate::arealmap::arrays::system_areas::SystemAreaMemory;
use crate::arealmap::arrays::system_rows::construct_system_rows_2b0c0;
use crate::ngi32::driver::Heap;

use super::constructor_parts::{
    construct_group_24da0, construct_group_25900, construct_pair_24dc0, construct_path_25ba0,
    construct_tree_26170,
};

#[cfg(test)]
mod tests;

fn initialize_group(heap: &mut Heap, this: u32, image: u32, table: u32, sites: [u32; 5]) {
    for ((offset, value), site) in [
        (4, 0),
        (8, 0),
        (12, 0),
        (16, 16),
        (0, image.wrapping_add(table)),
    ]
    .into_iter()
    .zip(sites)
    {
        heap.set_word(this.wrapping_add(offset), value, site);
    }
}

/// ArealMap.dll RVA 0x1cfb0. Construct the System in the supplied allocation.
pub fn construct_system_1cfb0<M: SystemAreaMemory>(
    heap: &mut Heap,
    this: u32,
    scene: u32,
    call: PlayerRowCall,
    memory: &mut M,
    get_net_player_num: impl FnOnce() -> u32,
    load_build_dat: impl FnOnce(&mut Heap, &mut M) -> Result<(), [u32; 6]>,
) -> Result<u32, [u32; 6]> {
    let mut state = 7;
    let result = (|| {
        let image = call.image;
        for (offset, value, site) in [
            (0, image.wrapping_add(0x399c0), 0x1cfd8),
            (4, image.wrapping_add(0x399ac), 0x1cfde),
            (8, image.wrapping_add(0x394e8), 0x1cfe5),
            (12, scene, 0x1cfec),
            (0x14, 0, 0x1cff4),
            (0x18, 0, 0x1cff7),
        ] {
            heap.set_word(this.wrapping_add(offset), value, site);
        }
        for (offset, table, sites) in [
            (0x24, 0x39994, [0x1d000, 0x1d003, 0x1d006, 0x1d009, 0x1d00c]),
            (0x38, 0x3997c, [0x1d016, 0x1d019, 0x1d01c, 0x1d01f, 0x1d022]),
            (0x4c, 0x39964, [0x1d029, 0x1d02c, 0x1d02f, 0x1d032, 0x1d035]),
            (0x60, 0x39278, [0x1d03c, 0x1d03f, 0x1d042, 0x1d045, 0x1d048]),
            (0x78, 0x39260, [0x1d052, 0x1d055, 0x1d05b, 0x1d061, 0x1d067]),
            (0x8c, 0x3994c, [0x1d06e, 0x1d074, 0x1d07a, 0x1d080, 0x1d086]),
            (0xa0, 0x39934, [0x1d090, 0x1d096, 0x1d09c, 0x1d0a2, 0x1d0a8]),
        ] {
            if offset == 0x78 {
                heap.set_word(this.wrapping_add(0x74), 0, 0x1d04f);
            }
            initialize_group(heap, this.wrapping_add(offset), image, table, sites);
        }
        let path = this.wrapping_add(0xb4);
        construct_path_25ba0(heap, path, image);
        for (offset, site) in [(0xa8, 0x1d0c6), (0xac, 0x1d0df)] {
            let field = path.wrapping_add(offset);
            let value = heap.word(field, site);
            heap.set_word(
                field,
                (value & 0xffff_fffc) | 0x03ff_fffc,
                if offset == 0xa8 { 0x1d0d9 } else { 0x1d0f4 },
            );
        }
        construct_tree_26170(heap, this.wrapping_add(0x168), call, memory)?;
        heap.set_word(path, image.wrapping_add(0x39930), 0x1d0ff);
        for (offset, value, site) in [
            (0x1b0, 0x3f80_0000, 0x1d10a),
            (0x1b4, 0x3f80_0000, 0x1d110),
            (0x1bc, 0, 0x1d116),
            (0x1c0, 0, 0x1d11c),
            (0x1c4, 0, 0x1d122),
            (0x1b8, image.wrapping_add(0x39928), 0x1d128),
        ] {
            heap.set_word(this.wrapping_add(offset), value, site);
        }
        state = 9;
        construct_system_rows_2b0c0(
            heap,
            this.wrapping_add(0x1cc),
            call,
            memory,
            get_net_player_num,
        )?;
        for (offset, table, sites) in [
            (
                0x20c,
                0x39360,
                [0x1d146, 0x1d14c, 0x1d152, 0x1d158, 0x1d15e],
            ),
            (
                0x220,
                0x39260,
                [0x1d168, 0x1d16e, 0x1d174, 0x1d17a, 0x1d180],
            ),
        ] {
            initialize_group(heap, this.wrapping_add(offset), image, table, sites);
        }
        let array = this.wrapping_add(0x254);
        for (offset, site) in [
            (0x234, 0x1d190),
            (0x238, 0x1d198),
            (0x23c, 0x1d19e),
            (0x240, 0x1d1a4),
            (0x244, 0x1d1aa),
            (0x248, 0x1d1b0),
            (0x24c, 0x1d1b6),
            (0x250, 0x1d1bc),
        ] {
            heap.set_word(this.wrapping_add(offset), 0, site);
        }
        initialize_group(
            heap,
            array.wrapping_add(4),
            image,
            0x39224,
            [0x1d1c5, 0x1d1c8, 0x1d1cb, 0x1d1ce, 0x1d1d5],
        );
        construct_group_24da0(heap, array.wrapping_add(0x18), image);
        heap.set_word(array, image.wrapping_add(0x393dc), 0x1d1f2);
        state = 14;
        construct_pair_24dc0(heap, array, 16, false, call, memory)?;
        heap.set_word(array, image.wrapping_add(0x393d0), 0x1d1ff);

        let strings = this.wrapping_add(0x280);
        initialize_group(
            heap,
            strings.wrapping_add(4),
            image,
            0x39224,
            [0x1d20e, 0x1d211, 0x1d214, 0x1d217, 0x1d21e],
        );
        construct_group_25900(heap, strings.wrapping_add(0x18), image);
        heap.set_word(strings, image.wrapping_add(0x3991c), 0x1d23c);
        state = 17;
        construct_pair_24dc0(heap, strings, 16, true, call, memory)?;
        heap.set_word(strings, image.wrapping_add(0x39910), 0x1d24a);

        let count = image.wrapping_add(0x42d88);
        let value = heap.word(count, 0x1d250).wrapping_add(1);
        heap.set_word(this, image.wrapping_add(0x39810), 0x1d25a);
        heap.set_word(count, value, 0x1d260);
        let active = image.wrapping_add(0x42d8c);
        let value = heap.word(active, 0x1d265).wrapping_add(1);
        heap.set_word(this.wrapping_add(4), image.wrapping_add(0x39800), 0x1d26a);
        heap.set_word(this.wrapping_add(8), image.wrapping_add(0x397f8), 0x1d271);
        let peak = image.wrapping_add(0x42d90);
        let previous_peak = heap.word(peak, 0x1d278);
        heap.set_word(active, value, 0x1d281);
        if previous_peak < value {
            heap.set_word(peak, value, 0x1d288);
        }

        state = 18;
        // The final pairs are allocated after publishing the owner's three interfaces.
        for (owner, groups, sites, root_sites) in [
            (
                array,
                [array.wrapping_add(4), array.wrapping_add(0x18)],
                [
                    [0x1d29c, 0x1d2a4, 0x1d2a9, 0x1d2b0],
                    [0x1d2bb, 0x1d2c3, 0x1d2c8, 0x1d2cf],
                ],
                [0x1d2d2, 0x1d2d8, 0x1d2de, 0x1d2e1, 0x1d2e4],
            ),
            (
                strings,
                [strings.wrapping_add(4), strings.wrapping_add(0x18)],
                [
                    [0x1d300, 0x1d308, 0x1d30d, 0x1d314],
                    [0x1d31f, 0x1d327, 0x1d32c, 0x1d333],
                ],
                [0x1d336, 0x1d33f, 0x1d345, 0x1d348, 0x1d34b],
            ),
        ] {
            for group in groups {
                heap.set_word(group.wrapping_add(4), 0, 0x2b30);
            }
            for (group, [size_site, clear_site, step_site, last_site]) in
                groups.into_iter().zip(sites)
            {
                super::constructor_parts::grow_system_group(
                    heap, group, 16, call, memory, size_site,
                )?;
                heap.set_word(group.wrapping_add(4), 0, clear_site);
                heap.set_word(group.wrapping_add(16), 16, step_site);
                super::constructor_parts::grow_system_group(
                    heap, group, 1, call, memory, last_site,
                )?;
            }
            let row = heap.word(owner.wrapping_add(16), root_sites[0]);
            for ((offset, value), site) in [(0, 1), (4, u32::MAX), (8, u32::MAX), (12, u32::MAX)]
                .into_iter()
                .zip(root_sites[1..].iter().copied())
            {
                heap.set_word(row.wrapping_add(offset), value, site);
            }
        }
        load_build_dat(heap, memory)?;
        Ok(this)
    })();
    if result.is_err() {
        super::unwind::unwind_system(heap, this, state, call, memory);
    }
    result
}
