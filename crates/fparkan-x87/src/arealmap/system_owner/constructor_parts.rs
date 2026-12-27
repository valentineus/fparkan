use super::destructor::destroy_string_061d0;
use super::unwind::unwind_tree;
use crate::arealmap::arrays::player_rows::{throw, PlayerRowCall, PlayerRowMemory};
use crate::arealmap::player::grow_player_words_42d0;
use crate::ngi32::driver::Heap;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Group {
    Records,
    Words,
    Packed,
    Strings,
}

impl Group {
    fn table(self) -> u32 {
        match self {
            Self::Records => 0x39224,
            Self::Words => 0x39360,
            Self::Packed => 0x39704,
            Self::Strings => 0x39ac8,
        }
    }
}

fn initialize_group(heap: &mut Heap, group: u32, table: u32, sites: [u32; 5], image: u32) {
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
        heap.set_word(group.wrapping_add(offset), value, site);
    }
}

fn grow_group(
    heap: &mut Heap,
    group: u32,
    size: u32,
    kind: Group,
    call: PlayerRowCall,
    memory: &mut impl PlayerRowMemory,
) -> Result<u32, [u32; 6]> {
    if kind == Group::Words {
        return grow_player_words_42d0(heap, group, size, call, memory);
    }
    if kind == Group::Strings {
        let old = heap.word(group.wrapping_add(12), 0x26fe5);
        if old != 0 {
            let base = old.wrapping_sub(4);
            let count = heap.word(base, 0x26fef);
            for index in (0..count).rev() {
                destroy_string_061d0(
                    heap,
                    old.wrapping_add(index.wrapping_mul(16)),
                    call.image,
                    memory,
                );
            }
            memory.delete(heap, base, 0x27004);
        }
        let capacity = heap
            .word(group.wrapping_add(16), 0x27016)
            .wrapping_add(size);
        heap.set_word(group.wrapping_add(12), 0, 0x27010);
        heap.set_word(group.wrapping_add(8), 0, 0x2701f);
        heap.set_word(group.wrapping_add(4), 0, 0x27026);
        if (capacity as i32) > 0 {
            let base = memory.allocate(heap, capacity.wrapping_mul(16).wrapping_add(4), 0x294a8);
            let data = if base == 0 { 0 } else { base.wrapping_add(4) };
            if base != 0 {
                heap.set_word(base, capacity, 0x294d4);
                for index in 0..capacity {
                    let row = data.wrapping_add(index.wrapping_mul(16));
                    heap.set_word(row.wrapping_add(4), 0, 0x2dbe4);
                    heap.set_word(row.wrapping_add(8), 0, 0x2dbe7);
                    heap.set_word(row, call.image.wrapping_add(0x39be8), 0x2dbea);
                    heap.set_word(row.wrapping_add(12), u32::MAX, 0x29568);
                }
            }
            heap.set_word(group.wrapping_add(12), data, 0x2702d);
            if data == 0 {
                return Err(throw(heap, call, 8, 0x3d264));
            }
        }
        let capacity = heap
            .word(group.wrapping_add(16), 0x27032)
            .wrapping_add(size);
        heap.set_word(group.wrapping_add(4), size, 0x27035);
        heap.set_word(group.wrapping_add(8), capacity, 0x2703b);
        return Ok(capacity);
    }
    let (
        old_site,
        delete_site,
        pointer_site,
        cap_site,
        len_site,
        alloc_site,
        store_site,
        end_len,
        end_cap,
    ) = if kind == Group::Records {
        (
            0x3797, 0x37a2, 0x37aa, 0x37ac, 0x37b2, 0x3b61, 0x3b97, 0x37c6, 0x37cc,
        )
    } else {
        (
            0x1bc87, 0x1bc92, 0x1bc9a, 0x1bc9c, 0x1bca2, 0x1c1ae, 0x1c1e0, 0x1bcb6, 0x1bcbc,
        )
    };
    let old = heap.word(group.wrapping_add(12), old_site);
    if old != 0 {
        memory.delete(heap, old, delete_site);
    }
    heap.set_word(group.wrapping_add(12), 0, pointer_site);
    let capacity = heap
        .word(group.wrapping_add(16), cap_site)
        .wrapping_add(size);
    heap.set_word(group.wrapping_add(8), 0, cap_site + 3);
    heap.set_word(group.wrapping_add(4), 0, len_site);
    if heap.word(
        group.wrapping_add(12),
        if kind == Group::Records {
            0x3b2e
        } else {
            0x1c17b
        },
    ) != 0
    {
        return Err(throw(heap, call, 9, 0x3d27c));
    }
    if (capacity as i32) > 0 {
        let stride = if kind == Group::Records { 16 } else { 4 };
        let data = memory.allocate(heap, capacity.wrapping_mul(stride), alloc_site);
        if data != 0 {
            for index in 0..capacity {
                let row = data.wrapping_add(index.wrapping_mul(stride));
                if kind == Group::Records {
                    for (offset, value, site) in [
                        (0, 1, 0x3b80),
                        (4, u32::MAX, 0x3b83),
                        (8, u32::MAX, 0x3b86),
                        (12, u32::MAX, 0x3b88),
                    ] {
                        heap.set_word(row.wrapping_add(offset), value, site);
                    }
                } else {
                    let old = heap.word(row, 0x1c1c4);
                    heap.set_word(row, (old & 0xffff_fffc) | 0x03ff_fffc, 0x1c1d3);
                }
            }
        }
        heap.set_word(group.wrapping_add(12), data, store_site);
        if data == 0 {
            return Err(throw(heap, call, 8, 0x3d264));
        }
    }
    let capacity = heap
        .word(group.wrapping_add(16), end_len)
        .wrapping_add(size);
    heap.set_word(group.wrapping_add(4), size, end_len);
    heap.set_word(group.wrapping_add(8), capacity, end_cap);
    Ok(capacity)
}

pub(super) fn grow_system_group(
    heap: &mut Heap,
    group: u32,
    size: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerRowMemory,
    site: u32,
) -> Result<u32, [u32; 6]> {
    let table = heap.word(group, site);
    let kind = [Group::Records, Group::Words, Group::Packed, Group::Strings]
        .into_iter()
        .find(|kind| table == call.image.wrapping_add(kind.table()))
        .unwrap_or_else(|| {
            panic!("ArealMap.dll RVA {site:#x}: unsupported group vtable {table:#x}")
        });
    grow_group(heap, group, size, kind, call, memory)
}

/// ArealMap.dll RVA 0x24da0. Initialize the word-array group.
pub(super) fn construct_group_24da0(heap: &mut Heap, this: u32, image: u32) {
    initialize_group(
        heap,
        this,
        0x39360,
        [0x24da4, 0x24da7, 0x24daa, 0x24dad, 0x24db4],
        image,
    );
}

/// ArealMap.dll RVA 0x25900. Initialize the string-array group.
pub(super) fn construct_group_25900(heap: &mut Heap, this: u32, image: u32) {
    initialize_group(
        heap,
        this,
        0x39ac8,
        [0x25904, 0x25907, 0x2590a, 0x2590d, 0x25914],
        image,
    );
}

/// ArealMap.dll RVA 0x25ba0. Construct the embedded path.
pub(super) fn construct_path_25ba0(heap: &mut Heap, this: u32, image: u32) {
    for (offset, site) in [
        (4, 0x25ba6),
        (8, 0x25ba9),
        (12, 0x25bac),
        (16, 0x25baf),
        (0x18, 0x25bb5),
        (0x1c, 0x25bb8),
        (0x20, 0x25bbb),
        (0x24, 0x25bbe),
        (0x28, 0x25bc1),
    ] {
        heap.set_word(this.wrapping_add(offset), 0, site);
    }
    // 0x25c60 initializes the embedded index tree.
    let tree = this.wrapping_add(0x34);
    for (offset, site) in [(4, 0x25c64), (8, 0x25c67), (12, 0x25c6a)] {
        heap.set_word(tree.wrapping_add(offset), 0, site);
    }
    heap.set_word(tree, image.wrapping_add(0x39b80), 0x25c6d);
    for (offset, table, sites) in [
        (0x44, 0x39260, [0x25bce, 0x25bd1, 0x25bd4, 0x25bd7, 0x25bda]),
        (0x58, 0x39b64, [0x25beb, 0x25bee, 0x25bf1, 0x25bf4, 0x25bf8]),
        (0x6c, 0x39b4c, [0x25bfb, 0x25bfe, 0x25c01, 0x25c04, 0x25c07]),
        (0x80, 0x39b34, [0x25c0e, 0x25c14, 0x25c1a, 0x25c20, 0x25c26]),
        (0x94, 0x39b1c, [0x25c30, 0x25c36, 0x25c3c, 0x25c42, 0x25c48]),
    ] {
        initialize_group(heap, this.wrapping_add(offset), table, sites, image);
    }
    heap.set_word(
        this.wrapping_add(0x14),
        image.wrapping_add(0x39b7c),
        0x25be1,
    );
    heap.set_word(this, image.wrapping_add(0x39b18), 0x25c52);
}

fn construct_pair(
    heap: &mut Heap,
    this: u32,
    size: u32,
    step: u32,
    kinds: [Group; 2],
    final_table: Option<(u32, u32)>,
    sites: [u32; 11],
    call: PlayerRowCall,
    memory: &mut impl PlayerRowMemory,
) -> Result<(), [u32; 6]> {
    for (index, kind) in kinds.into_iter().enumerate() {
        let group = this.wrapping_add(if index == 0 { 4 } else { 0x18 });
        assert_eq!(
            heap.word(group, sites[index * 4]),
            call.image.wrapping_add(kind.table())
        );
        grow_group(heap, group, size, kind, call, memory)?;
        heap.set_word(group.wrapping_add(4), 0, sites[index * 4 + 1]);
        heap.set_word(
            group.wrapping_add(16),
            (step as i32).max(1) as u32,
            sites[index * 4 + 2],
        );
        grow_group(heap, group, 1, kind, call, memory)?;
    }
    if let Some((table, site)) = final_table {
        heap.set_word(this.wrapping_add(0x2c), 0, 0x2621a);
        heap.set_word(this, call.image.wrapping_add(table), site);
    }
    let row = heap.word(this.wrapping_add(16), sites[8]);
    for (offset, value, site) in [
        (0, 1, sites[9]),
        (4, u32::MAX, sites[9] + 6),
        (8, u32::MAX, sites[9] + 9),
        (12, u32::MAX, sites[10]),
    ] {
        heap.set_word(row.wrapping_add(offset), value, site);
    }
    Ok(())
}

/// ArealMap.dll RVA 0x24dc0. Initialize the two arrays and their first record.
pub(super) fn construct_pair_24dc0(
    heap: &mut Heap,
    this: u32,
    size: u32,
    strings: bool,
    call: PlayerRowCall,
    memory: &mut impl PlayerRowMemory,
) -> Result<(), [u32; 6]> {
    let kinds = [
        Group::Records,
        if strings {
            Group::Strings
        } else {
            Group::Words
        },
    ];
    for ((offset, site), kind) in [(4, 0x17299), (0x18, 0x172a3)].into_iter().zip(kinds) {
        let group = this.wrapping_add(offset);
        assert_eq!(
            heap.word(group, site),
            call.image.wrapping_add(kind.table())
        );
        heap.set_word(group.wrapping_add(4), 0, 0x2b30);
    }
    construct_pair(
        heap,
        this,
        size,
        size,
        kinds,
        None,
        [
            0x24dc6, 0x24ddf, 0x24df1, 0x24dfa, 0x24dfd, 0x24e0b, 0x24e19, 0x24e22, 0x24e25,
            0x24e2c, 0x24e38,
        ],
        call,
        memory,
    )
}

/// ArealMap.dll RVA 0x26170. Construct the two index arrays and their root.
pub(super) fn construct_tree_26170(
    heap: &mut Heap,
    this: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerRowMemory,
) -> Result<(), [u32; 6]> {
    initialize_group(
        heap,
        this.wrapping_add(4),
        0x39224,
        [0x2619a, 0x2619d, 0x261a0, 0x261a3, 0x261a6],
        call.image,
    );
    initialize_group(
        heap,
        this.wrapping_add(0x18),
        0x39704,
        [0x261b3, 0x261b6, 0x261b9, 0x261bc, 0x261bf],
        call.image,
    );
    heap.set_word(this, call.image.wrapping_add(0x39b0c), 0x261ca);
    for offset in [4, 0x18] {
        heap.set_word(this.wrapping_add(offset + 4), 0, 0x2b30);
    }
    let result = construct_pair(
        heap,
        this,
        128,
        64,
        [Group::Records, Group::Packed],
        Some((0x39abc, 0x2621d)),
        [
            0x261d6, 0x261e2, 0x261eb, 0x261f2, 0x261f5, 0x26201, 0x2620a, 0x26211, 0x26214,
            0x26223, 0x2622f,
        ],
        call,
        memory,
    );
    if result.is_err() {
        unwind_tree(heap, this, call.image, memory);
    }
    result
}
