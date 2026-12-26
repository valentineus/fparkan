use crate::ngi32::driver::Heap;

const POOL_TOTAL_BYTES: usize = 16;
const POOL_CURSOR: usize = 17;
const POOL_END: usize = 18;
const FREE_LIST_VA: u32 = 0x1010_9028;
const SECOND_RELEASE_SITES: [u32; 5] = [0x60c69, 0x60c6d, 0x60c84, 0x60c8d, 0x60c9b];
const FIRST_RELEASE_SITES: [u32; 5] = [0x60c9f, 0x60ca3, 0x60cba, 0x60cc3, 0x60cd1];

fn check_write(heap: &Heap, address: u32, rva: u32) {
    assert!(
        address != 0 && heap.is_writable(address),
        "iron3d.dll RVA {rva:#x}: access to unmapped write address {address:#x}"
    );
}

fn write_word(heap: &mut Heap, address: u32, value: u32, rva: u32) {
    check_write(heap, address, rva);
    heap.set_word(address, value, rva);
}

/// iron3d.dll RVA 0x2890, carve a chunk from the pool or replenish it.
pub fn chunk_alloc_2890(
    heap: &mut Heap,
    p: &mut [u32; 19],
    size: u32,
    count: &mut u32,
    new: &mut impl FnMut(&mut Heap, &mut [u32; 19], u32, u32) -> u32,
) -> u32 {
    let mut eax = p[POOL_CURSOR];
    loop {
        let remaining = p[POOL_END].wrapping_sub(eax);
        let need = count.wrapping_mul(size);
        if remaining >= need {
            p[POOL_CURSOR] = eax.wrapping_add(need);
            return eax;
        }
        if remaining >= size {
            *count = remaining / size;
            let buf = p[POOL_CURSOR];
            p[POOL_CURSOR] = buf.wrapping_add(count.wrapping_mul(size));
            return buf;
        }

        let bytes = need
            .wrapping_mul(2)
            .wrapping_add((p[POOL_TOTAL_BYTES] >> 4).wrapping_add(7) & !7);
        if remaining != 0 {
            let index = (remaining.wrapping_sub(1) >> 3) as usize;
            let head = *p.get(index).unwrap_or_else(|| {
                panic!("iron3d.dll RVA 0x28e3: unmapped free-list read at index {index:#x}")
            });
            write_word(heap, eax, head, 0x28e5);
            p[index] = p[POOL_CURSOR];
        }

        eax = new(heap, p, 0x28f4, bytes);
        p[POOL_CURSOR] = eax;
        if eax == 0 {
            let mut size_class = size;
            let mut scavenged = false;
            while size_class <= 0x80 {
                let index = (size_class.wrapping_sub(1) >> 3) as usize;
                let head = *p.get(index).unwrap_or_else(|| {
                    panic!("iron3d.dll RVA 0x2916: unmapped free-list read at index {index:#x}")
                });
                if head != 0 {
                    assert!(
                        heap.mapped(head),
                        "iron3d.dll RVA 0x2982: access to unmapped read address {head:#x}"
                    );
                    p[index] = heap.word(head, 0x2982);
                    p[POOL_CURSOR] = head;
                    p[POOL_END] = head.wrapping_add(size_class);
                    eax = head;
                    scavenged = true;
                    break;
                }
                size_class = size_class.wrapping_add(8);
            }
            if scavenged {
                continue;
            }
            p[POOL_END] = 0;
            eax = new(heap, p, 0x2943, bytes);
            p[POOL_CURSOR] = eax;
        }
        p[POOL_TOTAL_BYTES] = p[POOL_TOTAL_BYTES].wrapping_add(bytes);
        p[POOL_END] = eax.wrapping_add(bytes);
    }
}

/// iron3d.dll RVA 0x2c10, allocate a block by size class.
pub fn allocate_2c10(
    heap: &mut Heap,
    p: &mut [u32; 19],
    size: u32,
    new: &mut impl FnMut(&mut Heap, &mut [u32; 19], u32, u32) -> u32,
) -> u32 {
    if size > 0x80 {
        return new(heap, p, 0x2c22, size);
    }

    let index = size.wrapping_sub(1) >> 3;
    let head = *p.get(index as usize).unwrap_or_else(|| {
        let address = FREE_LIST_VA.wrapping_add(index.wrapping_mul(4));
        panic!("iron3d.dll RVA 0x2c37: access to unmapped read address {address:#x}")
    });
    if head != 0 {
        assert!(
            heap.mapped(head),
            "iron3d.dll RVA 0x2c3d: access to unmapped read address {head:#x}"
        );
        p[index as usize] = heap.word(head, 0x2c3d);
        return head;
    }

    let width = size.wrapping_add(7) & !7;
    let mut count = 20u32;
    let need = count.wrapping_mul(width);
    let start = p[POOL_CURSOR];
    let remaining = p[POOL_END].wrapping_sub(start);
    let buf = if remaining >= need {
        p[POOL_CURSOR] = start.wrapping_add(need);
        start
    } else if remaining >= width {
        count = remaining / width;
        p[POOL_CURSOR] = start.wrapping_add(count.wrapping_mul(width));
        start
    } else {
        let bytes = need
            .wrapping_mul(2)
            .wrapping_add((p[POOL_TOTAL_BYTES] >> 4).wrapping_add(7) & !7);
        if remaining != 0 {
            let index = (remaining.wrapping_sub(1) >> 3) as usize;
            let head = *p.get(index).unwrap_or_else(|| {
                panic!("iron3d.dll RVA 0x2cb7: unmapped free-list read at index {index:#x}")
            });
            write_word(heap, start, head, 0x2cc5);
            p[index] = p[POOL_CURSOR];
        }

        let mut eax = new(heap, p, 0x2cd5, bytes);
        p[POOL_CURSOR] = eax;
        let mut scavenged = false;
        if eax == 0 {
            let mut size_class = width;
            while size_class <= 0x80 {
                let index = (size_class.wrapping_sub(1) >> 3) as usize;
                let head = *p.get(index).unwrap_or_else(|| {
                    panic!("iron3d.dll RVA 0x2cfd: unmapped free-list read at index {index:#x}")
                });
                if head != 0 {
                    assert!(
                        heap.mapped(head),
                        "iron3d.dll RVA 0x2d80: access to unmapped read address {head:#x}"
                    );
                    let next = heap.word(head, 0x2d80);
                    p[POOL_CURSOR] = head;
                    p[index] = next;
                    p[POOL_END] = head.wrapping_add(size_class);
                    scavenged = true;
                    break;
                }
                size_class = size_class.wrapping_add(8);
            }
            if !scavenged {
                p[POOL_END] = 0;
                eax = new(heap, p, 0x2d1e, bytes);
                p[POOL_CURSOR] = eax;
            }
        }
        if !scavenged {
            p[POOL_TOTAL_BYTES] = p[POOL_TOTAL_BYTES].wrapping_add(bytes);
            p[POOL_END] = eax.wrapping_add(bytes);
        }
        chunk_alloc_2890(heap, p, width, &mut count, new)
    };

    if count == 1 {
        return buf;
    }
    let mut current = buf.wrapping_add(width);
    p[(width.wrapping_sub(1) >> 3) as usize] = current;
    let mut i = 1u32;
    while i != count.wrapping_sub(1) {
        let next = current.wrapping_add(width);
        write_word(heap, current, next, 0x2d65);
        current = next;
        i = i.wrapping_add(1);
    }
    write_word(heap, current, 0, 0x2d75);
    buf
}

/// iron3d.dll RVA 0x11020, construct an empty string with one eight-byte block.
pub fn construct_string_11020(
    heap: &mut Heap,
    p: &mut [u32; 19],
    this: u32,
    new: &mut impl FnMut(&mut Heap, &mut [u32; 19], u32, u32) -> u32,
) -> u32 {
    write_word(heap, this, 0, 0x11043);
    write_word(heap, this.wrapping_add(4), 0, 0x11049);
    let end = this.wrapping_add(8);
    // In the aligned Heap model, the next dword overwrites the byte at 0x11050
    // before it can be observed. Check the writable block without inventing AL.
    check_write(heap, end, 0x11050);
    write_word(heap, end, 0, 0x1105b);

    let base = allocate_2c10(heap, p, 8, new);
    write_word(heap, this, base, 0x11074);
    write_word(heap, this.wrapping_add(4), base, 0x11076);
    write_word(heap, this.wrapping_add(8), base.wrapping_add(8), 0x11079);
    check_write(heap, base, 0x11080);
    heap.set_byte(base, 0, 0x11080);
    this
}

fn event_string_word(heap: &Heap, address: u32, rva: u32) -> u32 {
    assert!(
        heap.mapped(address),
        "iron3d.dll RVA {rva:#x}: access to unmapped read address {address:#x}"
    );
    heap.word(address, rva)
}

// One of the two releases in 0x60c69..0x60cd5. The descriptor's middle
// word is not read. The CRT may change the pool and heap before the next
// descriptor is read.
fn release_event_string(
    heap: &mut Heap,
    pool: &mut [u32; 19],
    descriptor: u32,
    sites: [u32; 5],
    delete: &mut impl FnMut(&mut Heap, &mut [u32; 19], u32, u32),
) {
    let [base_read, end_read, delete_return, head_read, link_write] = sites;
    let base = event_string_word(heap, descriptor, base_read);
    let end = event_string_word(heap, descriptor.wrapping_add(8), end_read);
    let size = end.wrapping_sub(base);
    if base == 0 {
        return;
    }
    if size > 0x80 {
        delete(heap, pool, delete_return, base);
        return;
    }
    let index = size.wrapping_sub(1) >> 3;
    let head = *pool.get(index as usize).unwrap_or_else(|| {
        let address = FREE_LIST_VA.wrapping_add(index.wrapping_mul(4));
        panic!(
            "iron3d.dll RVA {:#x}: access to unmapped read address {address:#x}",
            head_read
        );
    });
    write_word(heap, base, head, link_write);
    pool[index as usize] = base;
}

/// iron3d.dll 0x60c69..0x60cd5, release the two event strings in reverse
/// construction order. `this` points to the first of the 12-byte descriptors.
/// The caller owns the live pool. `delete` is the CRT call at 0x60c7f/0x60cb5.
/// The epilogue beginning at 0x60cd5 is outside this helper.
pub fn cleanup_event_strings_60c69(
    heap: &mut Heap,
    pool: &mut [u32; 19],
    this: u32,
    delete: &mut impl FnMut(&mut Heap, &mut [u32; 19], u32, u32),
) {
    release_event_string(
        heap,
        pool,
        this.wrapping_add(12),
        SECOND_RELEASE_SITES,
        delete,
    );
    release_event_string(heap, pool, this, FIRST_RELEASE_SITES, delete);
}

#[cfg(test)]
mod tests;
