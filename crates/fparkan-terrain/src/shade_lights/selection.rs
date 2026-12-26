//! CShade's three selected-light arrays and the 0x2abb0 selection operation.

use super::{append, AppendSites, ShadeLightHost, HEADERS, LIGHT_TABLE};
use crate::light::{self, LightAllocator, LightError};
use fparkan_x87::ngi32::driver::Heap;

pub const SELECTED_HEADERS: [u32; 3] = [0x18d4, 0x18e0, 0x18ec];

/// Virtual calls made while selecting lights. Unknown tables fail at the call
/// site. A host can bind another actual interface and may change the heap.
pub trait SelectionHost: ShadeLightHost {
    fn query_selection(
        &mut self,
        heap: &mut Heap,
        receiver: u32,
        table: u32,
        iid: u32,
        out: &mut u32,
        rva: u32,
    ) -> Result<u32, LightError> {
        if table != LIGHT_TABLE {
            return Err(LightError::MissingBinding {
                rva,
                receiver: table,
                slot: 0,
            });
        }
        light::lifecycle::query_4c070(self, heap, receiver, iid, out)
    }

    fn active_count(
        &mut self,
        heap: &mut Heap,
        receiver: u32,
        table: u32,
        rva: u32,
    ) -> Result<u32, LightError> {
        if table != LIGHT_TABLE {
            return Err(LightError::MissingBinding {
                rva,
                receiver: table,
                slot: 0x4c,
            });
        }
        light::active_count_4c8e0(heap, receiver)
    }

    fn local_count(
        &mut self,
        heap: &mut Heap,
        receiver: u32,
        table: u32,
        rva: u32,
    ) -> Result<u32, LightError> {
        if table != LIGHT_TABLE {
            return Err(LightError::MissingBinding {
                rva,
                receiver: table,
                slot: 0x50,
            });
        }
        light::local_count_4c8f0(heap, receiver)
    }

    fn filter_class(
        &mut self,
        _heap: &mut Heap,
        _receiver: u32,
        table: u32,
    ) -> Result<u32, LightError> {
        Err(LightError::MissingBinding {
            rva: 0x2aec6,
            receiver: table,
            slot: 0x2c,
        })
    }
}

/// Terrain.dll RVA 0x27c59..0x27caf, construct the selected array headers.
pub fn construct_27c59(host: &mut impl LightAllocator, heap: &mut Heap, shade: u32) {
    for (offset, new, pointer, capacity, count) in [
        (0x18d4, 0x27c59, 0x27c5e, 0x27c64, 0x27c6a),
        (0x18e0, 0x27c7a, 0x27c7f, 0x27c85, 0x27c8b),
        (0x18ec, 0x27c9b, 0x27ca3, 0x27ca9, 0x27caf),
    ] {
        let data = host.light_new(heap, 0x190, new);
        heap.set_word(shade.wrapping_add(offset), data, pointer);
        heap.set_word(shade.wrapping_add(offset + 8), 100, capacity);
        heap.set_word(shade.wrapping_add(offset + 4), 0, count);
    }
}

/// Terrain.dll RVA 0x284c0..0x284e6, release the selected arrays in reverse.
pub fn destroy_284c0(host: &mut impl LightAllocator, heap: &mut Heap, shade: u32) {
    for (offset, load, delete) in [
        (0x18ec, 0x284b5, 0x284c0),
        (0x18e0, 0x284c8, 0x284d3),
        (0x18d4, 0x284db, 0x284e6),
    ] {
        let data = heap.word(shade.wrapping_add(offset), load);
        if data != 0 {
            host.light_delete(heap, data, delete);
        }
    }
}

const FOCUS: [AppendSites; 3] = [
    AppendSites {
        init: [0x2ac33, 0x2ac40, 0x2ac48],
        full: [0x2ac4e, 0x2ac54, 0x2ac66],
        copy: [0x2ac6b, 0x2ac71, 0x2ac83],
        free: [0x2ac8c, 0x2ac93, 0x2ac98],
        publish: [0x2aca4, 0x2acaa],
        item: [0x2acb0, 0x2acb6, 0x2acc0, 0x2acc3, 0x2acca],
    },
    AppendSites {
        init: [0x2acd0, 0x2acdf, 0x2ace7],
        full: [0x2aced, 0x2acf3, 0x2ad05],
        copy: [0x2ad0a, 0x2ad10, 0x2ad22],
        free: [0x2ad2b, 0x2ad32, 0x2ad37],
        publish: [0x2ad43, 0x2ad49],
        item: [0x2ad4f, 0x2ad55, 0x2ad5f, 0x2ad62, 0x2ad69],
    },
    AppendSites {
        init: [0x2ad6f, 0x2ad7e, 0x2ad86],
        full: [0x2ad8c, 0x2ad92, 0x2ada4],
        copy: [0x2ada9, 0x2adaf, 0x2adc1],
        free: [0x2adca, 0x2add1, 0x2add6],
        publish: [0x2ade2, 0x2ade8],
        item: [0x2adee, 0x2adf4, 0x2adfe, 0x2ae01, 0x2ae08],
    },
];

const SCAN: [AppendSites; 2] = [
    AppendSites {
        init: [0x2aed2, 0x2aee1, 0x2aee9],
        full: [0x2aeef, 0x2aef5, 0x2af07],
        copy: [0x2af0c, 0x2af12, 0x2af24],
        free: [0x2af2d, 0x2af34, 0x2af39],
        publish: [0x2af4d, 0x2af53],
        item: [0x2af59, 0x2af5f, 0x2af65, 0x2af68, 0x2af6f],
    },
    AppendSites {
        init: [0x2af75, 0x2af84, 0x2af8c],
        full: [0x2af92, 0x2af98, 0x2afaa],
        copy: [0x2afaf, 0x2afb5, 0x2afc7],
        free: [0x2afd0, 0x2afd7, 0x2afdc],
        publish: [0x2afec, 0x2aff2],
        item: [0x2aff8, 0x2affe, 0x2b008, 0x2b00b, 0x2b012],
    },
];

const APPEND_WORD: AppendSites = AppendSites {
    init: [0x2cca3, 0x2ccad, 0x2ccb5],
    full: [0x2ccb7, 0x2ccba, 0x2cccc],
    copy: [0x2ccd1, 0x2ccd4, 0x2cce2],
    free: [0x2cceb, 0x2ccee, 0x2ccf3],
    publish: [0x2ccfc, 0x2cd00],
    item: [0x2cd08, 0x2cd0b, 0x2cd0f, 0x2cd12, 0x2cd18],
};

/// Terrain.dll RVA 0x2cca0, append the word at the source address. Its read
/// occurs after allocation and after the destination header has been reread.
pub fn append_word_2cca0(
    host: &mut impl LightAllocator,
    heap: &mut Heap,
    header: u32,
    source: u32,
) -> Result<u32, LightError> {
    append(
        host,
        heap,
        header,
        |heap| light::read(heap, source, 0x2cd0d),
        &APPEND_WORD,
    )
    .map(|count| count.wrapping_sub(1))
}

fn read_table(heap: &Heap, receiver: u32, rva: u32) -> Result<u32, LightError> {
    light::read(heap, receiver, rva)
}

fn active(
    host: &mut impl SelectionHost,
    heap: &mut Heap,
    owner: u32,
    load: u32,
    call: u32,
) -> Result<u32, LightError> {
    let table = read_table(heap, owner, load)?;
    host.active_count(heap, owner, table, call)
}

fn query(
    host: &mut impl SelectionHost,
    heap: &mut Heap,
    receiver: u32,
    iid: u32,
    out: &mut u32,
    load: u32,
    call: u32,
) -> Result<u32, LightError> {
    let table = read_table(heap, receiver, load)?;
    host.query_selection(heap, receiver, table, iid, out, call)
}

fn output(heap: &mut Heap, shade: u32, addresses: [u32; 3]) -> Result<u32, LightError> {
    for ((offset, load, store), address) in [
        (0x18d4, 0x2b04c, 0x2b052),
        (0x18e0, 0x2b05c, 0x2b062),
        (0x18ec, 0x2b06c, 0x2b072),
    ]
    .into_iter()
    .zip(addresses)
    {
        if address != 0 {
            let data = light::read(heap, shade.wrapping_add(offset), load)?;
            light::write(heap, address, data, store)?;
        }
    }
    light::read(heap, shade.wrapping_add(0x18d8), 0x2b074)
}

fn focus_one(
    host: &mut impl SelectionHost,
    heap: &mut Heap,
    shade: u32,
    owner: u32,
) -> Result<(), LightError> {
    let mut iid18 = 0;
    let mut iid6 = 0;
    query(host, heap, owner, 0x18, &mut iid18, 0x2ac17, 0x2ac1f)?;
    query(host, heap, owner, 6, &mut iid6, 0x2ac2f, 0x2ac31)?;
    for ((offset, value), sites) in SELECTED_HEADERS
        .into_iter()
        .zip([owner, iid18, iid6])
        .zip(&FOCUS)
    {
        append(host, heap, shade.wrapping_add(offset), |_| Ok(value), sites)?;
    }
    Ok(())
}

fn scan(
    host: &mut impl SelectionHost,
    heap: &mut Heap,
    shade: u32,
    focus: u32,
    flags: u32,
) -> Result<(), LightError> {
    let bases = [
        light::read(heap, shade.wrapping_add(HEADERS[0]), 0x2ae1b)?,
        light::read(heap, shade.wrapping_add(HEADERS[1]), 0x2ae2f)?,
        light::read(heap, shade.wrapping_add(HEADERS[2]), 0x2ae43)?,
    ];
    let count = light::read(heap, shade.wrapping_add(HEADERS[0] + 4), 0x2ae4f)?;
    if (count as i32) <= 0 {
        return Ok(());
    }
    for i in 0..count {
        let offset = i.wrapping_mul(4);
        let owner = light::read(heap, bases[0].wrapping_add(offset), 0x2ae73)?;
        if active(host, heap, owner, 0x2ae76, 0x2ae78)? == 0 {
            continue;
        }
        let owner = light::read(heap, bases[0].wrapping_add(offset), 0x2ae87)?;
        let iid18 = light::read(heap, bases[1].wrapping_add(offset), 0x2ae89)?;
        let iid6 = light::read(heap, bases[2].wrapping_add(offset), 0x2ae8d)?;
        let table = read_table(heap, owner, 0x2ae98)?;
        let local = host.local_count(heap, owner, table, 0x2ae9e)?;
        if local == 0 && iid18 != focus {
            continue;
        }
        if flags & 2 != 0 && iid6 != 0 {
            let table = read_table(heap, iid6, 0x2aec4)?;
            if host.filter_class(heap, iid6, table)? == 7 {
                continue;
            }
        }
        append(
            host,
            heap,
            shade.wrapping_add(SELECTED_HEADERS[0]),
            |_| Ok(owner),
            &SCAN[0],
        )?;
        append(
            host,
            heap,
            shade.wrapping_add(SELECTED_HEADERS[1]),
            |_| Ok(iid18),
            &SCAN[1],
        )?;
        // The original passes the address of this captured stack word to 0x2cca0.
        append(
            host,
            heap,
            shade.wrapping_add(SELECTED_HEADERS[2]),
            |_| Ok(iid6),
            &APPEND_WORD,
        )?;
    }
    Ok(())
}

/// Terrain.dll RVA 0x2abb0, select the current light lists. Output addresses
/// are optional raw pointers and can alias each other or the CShade.
pub fn select_2abb0(
    host: &mut impl SelectionHost,
    heap: &mut Heap,
    shade: u32,
    focus: u32,
    _unused: u32,
    flags: u32,
    addresses: [u32; 3],
) -> Result<u32, LightError> {
    for (offset, rva) in SELECTED_HEADERS
        .into_iter()
        .zip([0x2abc1, 0x2abc7, 0x2abcf])
    {
        light::write(heap, shade.wrapping_add(offset + 4), 0, rva)?;
    }
    let mut scan_all = true;
    if flags & 1 != 0 {
        // The QI output aliases the saved first argument in the native stack frame.
        let mut owner = shade;
        if query(host, heap, focus, 0x0e, &mut owner, 0x2abe9, 0x2abeb)? != 0 {
            scan_all = false;
            if active(host, heap, owner, 0x2abfa, 0x2abfc)? != 0 {
                focus_one(host, heap, shade, owner)?;
            }
        }
    }
    if scan_all {
        scan(host, heap, shade, focus, flags)?;
    }
    output(heap, shade, addresses)
}

#[cfg(test)]
mod tests;
