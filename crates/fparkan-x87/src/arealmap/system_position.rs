//! System-area lookup for a position. Coordinates are the original m32 bits.

use super::{
    in_tactical_polygon_bytes, player::event::system_area_count_20300, system_grid::SystemGridView,
};
use crate::ngi32::driver::Heap;
use crate::X87Stack;

const BOUNDS_EPSILON: u32 = 0x3dcc_cccd;
const GRID_BIAS: u32 = 0x3f00_0000;
const FALLBACK_EPSILON: u32 = 0x3c23_d70a;

/// Logging and clock calls made by the original position lookup.
pub trait SystemPositionHost {
    fn position_log(
        &mut self,
        heap: &mut Heap,
        rva: u32,
        receiver: u32,
        arg: u32,
        site: u32,
    ) -> u32;
    fn position_timestamp(&mut self, heap: &mut Heap, site: u32) -> u64;
}

fn enter_profile(heap: &mut Heap, image: u32, host: &mut impl SystemPositionHost) {
    let slot = image.wrapping_add(0x42fc8);
    let profile = heap.word(slot, 0x20389);
    if profile == 0 {
        return;
    }
    let calls = heap.word(profile.wrapping_add(8), 0x203a0).wrapping_add(1);
    heap.set_word(profile.wrapping_add(8), calls, 0x203a0);
    let time = host.position_timestamp(heap, 0x203a3);
    let profile = heap.word(slot, 0x203a5);
    let stack = heap.word(profile.wrapping_add(0xc), 0x203ab);
    let depth = heap.word(stack, 0x203ae);
    let entry = stack.wrapping_add(depth.wrapping_mul(8)).wrapping_add(8);
    heap.set_word(entry, time as u32, 0x203b0);
    heap.set_word(entry.wrapping_add(4), (time >> 32) as u32, 0x203b4);
    let depth = depth.wrapping_add(1);
    heap.set_word(stack, depth, 0x203be);
    let next = stack.wrapping_add(depth.wrapping_mul(8)).wrapping_add(8);
    heap.set_word(next, 0, 0x203c0);
    heap.set_word(next.wrapping_add(4), 0, 0x203c4);
}

fn leave_profile(heap: &mut Heap, image: u32, site: u32, host: &mut impl SystemPositionHost) {
    let slot = image.wrapping_add(0x42fc8);
    let profile = heap.word(slot, site);
    if profile == 0 {
        return;
    }
    let stack = heap.word(profile.wrapping_add(0xc), site);
    let depth = heap.word(stack, site).wrapping_sub(1);
    heap.set_word(stack, depth, site);
    let time = host.position_timestamp(heap, site);
    let profile = heap.word(slot, site);
    let stack = heap.word(profile.wrapping_add(0xc), site);
    let depth = heap.word(stack, site);
    let entry = stack.wrapping_add(depth.wrapping_mul(8)).wrapping_add(8);
    let start = u64::from(heap.word(entry, site))
        | (u64::from(heap.word(entry.wrapping_add(4), site)) << 32);
    let elapsed = time.wrapping_sub(start);
    heap.set_word(entry, elapsed as u32, site);
    heap.set_word(entry.wrapping_add(4), (elapsed >> 32) as u32, site);
    let nested = u64::from(heap.word(entry.wrapping_add(8), site))
        | (u64::from(heap.word(entry.wrapping_add(12), site)) << 32);
    let exclusive = elapsed.wrapping_sub(nested);
    let total = u64::from(heap.word(profile, site))
        | (u64::from(heap.word(profile.wrapping_add(4), site)) << 32);
    let total = total.wrapping_add(exclusive);
    heap.set_word(profile, total as u32, site);
    heap.set_word(profile.wrapping_add(4), (total >> 32) as u32, site);
}

// A log operation is (callee RVA, argument, call site). The returned stream
// is passed to the following call, just as in the original formatter chain.
fn log_line(
    heap: &mut Heap,
    image: u32,
    host: &mut impl SystemPositionHost,
    open: u32,
    ops: &[(u32, u32, u32)],
) {
    let mut stream = host.position_log(heap, 0x2d360, image.wrapping_add(0x43420), 0, open);
    for &(rva, arg, site) in ops {
        let arg = if rva == 0x2ced0 {
            image.wrapping_add(arg)
        } else {
            arg
        };
        stream = host.position_log(heap, rva, stream, arg, site);
    }
}

fn less(status: u16) -> bool {
    (status & 0x0500).count_ones() == 1
}

fn outside_bounds(
    heap: &Heap,
    stack: &mut X87Stack,
    system: u32,
    point: [u32; 2],
    epsilon: u32,
) -> bool {
    for (axis, min, max) in [(0, 0x198, 0x1a4), (1, 0x19c, 0x1a8)] {
        stack.fld_m32(point[axis]);
        stack.fsub_m32(epsilon);
        if less(stack.fcomp_m32(heap.word(system.wrapping_add(min), 0x203ec))) {
            return true;
        }
        stack.fld_m32(point[axis]);
        stack.fadd_m32(epsilon);
        if stack.fcomp_m32(heap.word(system.wrapping_add(max), 0x20407)) & 0x4100 == 0 {
            return true;
        }
    }
    false
}

fn outside_fallback_bounds(
    heap: &Heap,
    stack: &mut X87Stack,
    system: u32,
    point: [u32; 2],
) -> bool {
    for (axis, min) in [(0, 0x198), (1, 0x19c)] {
        stack.fld_m32(heap.word(system.wrapping_add(min), 0x2061d));
        stack.fadd_m32(FALLBACK_EPSILON);
        if !less(stack.fcomp_m32(point[axis])) {
            return true;
        }
    }
    for (axis, max) in [(0, 0x1a4), (1, 0x1a8)] {
        stack.fld_m32(heap.word(system.wrapping_add(max), 0x20651));
        stack.fsub_m32(FALLBACK_EPSILON);
        if stack.fcomp_m32(point[axis]) & 0x4100 != 0 {
            return true;
        }
    }
    false
}

fn rounded_grid_axis(
    heap: &mut Heap,
    stack: &mut X87Stack,
    image: u32,
    point: u32,
    origin: u32,
    scale: u32,
) -> u32 {
    stack.fld_m32(point);
    stack.fsub_m32(origin);
    stack.fmul_m32(scale);
    stack.fsub_m32(GRID_BIAS);
    // 0x1000 stores a signed 64-bit integer in a DLL global and returns EAX.
    let value = stack.fistp_m64() as u64;
    let slot = image.wrapping_add(0x3d0c0);
    heap.set_word(slot, value as u32, 0x1000);
    heap.set_word(slot.wrapping_add(4), (value >> 32) as u32, 0x1000);
    value as u32
}

fn half(heap: &Heap, address: u32, site: u32) -> u16 {
    u16::from_le_bytes([
        heap.byte(address, site),
        heap.byte(address.wrapping_add(1), site),
    ])
}

fn polygon(
    heap: &Heap,
    stack: &mut X87Stack,
    vertices: u32,
    count: u32,
    point: [u32; 2],
    site: u32,
) -> bool {
    if count == 0 {
        return false;
    }
    in_tactical_polygon_bytes(stack, heap.bytes(vertices, site), count, point[0], point[1]) != 0
}

// ArealMap.dll RVA 0x75d0. The primary row stores count and vertex pointer.
fn primary_polygon(heap: &Heap, stack: &mut X87Stack, row: u32, point: [u32; 2]) -> bool {
    let count = heap.word(row.wrapping_add(8), 0x75d3);
    let vertices = heap.word(row.wrapping_add(0xc), 0x75d6);
    polygon(heap, stack, vertices, count, point, 0x75ef)
}

/// ArealMap.dll RVA 0x20370. Find the primary area containing an XY point.
/// A one-candidate grid cell returns its entry without a polygon test.
pub fn system_area_at_20370(
    heap: &mut Heap,
    stack: &mut X87Stack,
    system: u32,
    point: [u32; 2],
    image: u32,
    host: &mut impl SystemPositionHost,
) -> u32 {
    enter_profile(heap, image, host);
    if outside_bounds(heap, stack, system, point, BOUNDS_EPSILON) {
        log_line(
            heap,
            image,
            host,
            0x2053b,
            &[
                (0x2ced0, 0x3f0e4, 0x20542),
                (0x2d250, point[0], 0x20549),
                (0x2ced0, 0x3f0f8, 0x20550),
                (0x2d250, point[1], 0x20557),
                (0x2ced0, 0x3f0fc, 0x2055e),
            ],
        );
        leave_profile(heap, image, 0x20575, host);
        return u32::MAX;
    }
    let x = rounded_grid_axis(
        heap,
        stack,
        image,
        point[0],
        heap.word(system.wrapping_add(0x198), 0x20456),
        heap.word(system.wrapping_add(0x1b0), 0x2045c),
    );
    let y = rounded_grid_axis(
        heap,
        stack,
        image,
        point[1],
        heap.word(system.wrapping_add(0x19c), 0x20471),
        heap.word(system.wrapping_add(0x1b4), 0x2047d),
    );
    let grid = SystemGridView { system };
    let width = grid.width(heap);
    let descriptors = grid.descriptors(heap);
    let descriptor = heap.word(
        descriptors.wrapping_add(y.wrapping_mul(width).wrapping_add(x).wrapping_mul(4)),
        0x204a3,
    );
    let count = descriptor >> 22;
    let offset = descriptor & 0x003f_ffff;
    if count == 1 {
        let list = grid.candidates(heap, descriptor);
        let index = u32::from(half(heap, list, 0x204c7));
        leave_profile(heap, image, 0x204d2, host);
        return index;
    }
    let list = if count != 0 {
        grid.candidates(heap, descriptor)
    } else {
        0
    };
    for i in 0..count {
        let index = u32::from(half(heap, list.wrapping_add(i.wrapping_mul(2)), 0x205a1));
        let rows = heap.word(system.wrapping_add(0x30), 0x205ac);
        if primary_polygon(
            heap,
            stack,
            rows.wrapping_add(index.wrapping_mul(0x78)),
            point,
        ) {
            leave_profile(heap, image, 0x2084b, host);
            return index;
        }
    }

    log_line(
        heap,
        image,
        host,
        0x205f5,
        &[
            (0x2ced0, 0x3f114, 0x205fc),
            (0x2d250, point[0], 0x20603),
            (0x2ced0, 0x3f128, 0x2060a),
            (0x2d250, point[1], 0x20611),
            (0x2ced0, 0x3f12c, 0x20618),
        ],
    );
    // The diagnostic fallback uses a smaller tolerance and scans every row.
    if outside_fallback_bounds(heap, stack, system, point) {
        log_line(heap, image, host, 0x20923, &[(0x2ced0, 0x3f258, 0x2092a)]);
        leave_profile(heap, image, 0x2093d, host);
        return u32::MAX;
    }
    log_line(heap, image, host, 0x20695, &[(0x2ced0, 0x3f150, 0x2069c)]);
    log_line(heap, image, host, 0x206ad, &[(0x2ced0, 0x3f174, 0x206b4)]);
    log_line(
        heap,
        image,
        host,
        0x206d7,
        &[
            (0x2ced0, 0x3f190, 0x206de),
            (0x2d250, point[0], 0x206e5),
            (0x2ced0, 0x3f1a0, 0x206ec),
            (0x2d250, point[1], 0x206f3),
            (0x2ced0, 0x3f1a4, 0x206fa),
        ],
    );
    log_line(
        heap,
        image,
        host,
        0x2071f,
        &[
            (0x2ced0, 0x3f1a8, 0x20726),
            (0x2cfe0, offset, 0x2072d),
            (0x2ced0, 0x3f1b8, 0x20734),
            (0x2cfe0, x, 0x2073b),
            (0x2ced0, 0x3f1bc, 0x20742),
        ],
    );
    log_line(
        heap,
        image,
        host,
        0x20754,
        &[(0x2ced0, 0x3f1c0, 0x2075b), (0x2cfe0, count, 0x20762)],
    );
    log_line(
        heap,
        image,
        host,
        0x20778,
        &[(0x2ced0, 0x3f1d4, 0x2077f), (0x2cfe0, offset, 0x20786)],
    );
    let list = if count != 0 {
        grid.candidates(heap, descriptor)
    } else {
        0
    };
    for i in 0..count {
        let id = u32::from(half(heap, list.wrapping_add(i.wrapping_mul(2)), 0x2079f));
        log_line(
            heap,
            image,
            host,
            0x207aa,
            &[(0x2ced0, 0x3f1e8, 0x207b1), (0x2cfe0, id, 0x207b8)],
        );
    }
    assert_eq!(
        heap.word(system, 0x207d0),
        image.wrapping_add(0x39810),
        "ArealMap.dll RVA 0x207d2: unsupported system count slot"
    );
    let mut hits = 0u32;
    let mut last = u32::MAX;
    let mut index = 0u32;
    while (index as i32) < (system_area_count_20300(heap, system) as i32) {
        let rows = heap.word(system.wrapping_add(0x30), 0x207e3);
        let row = rows.wrapping_add(index.wrapping_mul(0x78));
        if primary_polygon(heap, stack, row, point) {
            log_line(
                heap,
                image,
                host,
                0x20804,
                &[(0x2ced0, 0x3f1f0, 0x2080b), (0x2cfe0, index, 0x20812)],
            );
            hits = hits.wrapping_add(1);
            last = index;
        }
        index = index.wrapping_add(1);
    }
    let text = match hits {
        0 => 0x3f20c,
        1 => 0x3f224,
        _ => 0x3f23c,
    };
    log_line(heap, image, host, 0x208af, &[(0x2ced0, text, 0x208b6)]);
    leave_profile(heap, image, 0x208c9, host);
    last
}

// ArealMap.dll RVA 0x11cf0. Search the first group of nested polygons.
fn nested_polygon_11cf0(
    heap: &Heap,
    stack: &mut X87Stack,
    owner: u32,
    point: [u32; 2],
    overlap: &mut u32,
) -> u32 {
    *overlap = u32::MAX;
    let count = heap.word(owner.wrapping_add(0x34), 0x11cfb);
    if (count as i32) > 0 {
        let mut row = heap.word(owner.wrapping_add(0x3c), 0x11d06);
        for index in 0..count {
            let n = heap.word(row.wrapping_add(0x10), 0x11d10);
            let vertices = heap.word(row.wrapping_add(0x14), 0x11d13);
            if polygon(heap, stack, vertices, n, point, 0x11d28) {
                let count = heap.word(owner.wrapping_add(0x48), 0x11d5a);
                if (count as i32) > 0 {
                    let mut row = heap.word(owner.wrapping_add(0x50), 0x11d6b);
                    for index in 0..count {
                        let n = heap.word(row.wrapping_add(4), 0x11d71);
                        let vertices = if (n as i32) > 0 {
                            heap.word(row.wrapping_add(0xc), 0x11d7b)
                        } else {
                            0
                        };
                        if polygon(heap, stack, vertices, n, point, 0x11d91) {
                            *overlap = index;
                            return u32::MAX;
                        }
                        row = row.wrapping_add(0x14);
                    }
                }
                return index;
            }
            row = row.wrapping_add(0xa0);
        }
    }
    u32::MAX
}

// ArealMap.dll RVA 0x11de0. Search the second group of nested polygons.
fn nested_polygon_11de0(heap: &Heap, stack: &mut X87Stack, owner: u32, point: [u32; 2]) -> u32 {
    let count = heap.word(owner.wrapping_add(0x5c), 0x11de4);
    if (count as i32) > 0 {
        let mut row = heap.word(owner.wrapping_add(0x64), 0x11df0);
        for index in 0..count {
            let n = heap.word(row.wrapping_add(4), 0x11dfa);
            let vertices = if (n as i32) > 0 {
                heap.word(row.wrapping_add(0xc), 0x11e04)
            } else {
                0
            };
            if polygon(heap, stack, vertices, n, point, 0x11e1b) {
                return index;
            }
            row = row.wrapping_add(0x14);
        }
    }
    u32::MAX
}

/// ArealMap.dll RVA 0x24110. Build the packed reference for a position.
pub fn system_reference_24110(
    heap: &mut Heap,
    stack: &mut X87Stack,
    system: u32,
    point: [u32; 2],
    image: u32,
    host: &mut impl SystemPositionHost,
) -> [u32; 2] {
    assert_eq!(
        heap.word(system, 0x24122),
        image.wrapping_add(0x39810),
        "ArealMap.dll RVA 0x24122: unsupported system position slot"
    );
    let index = system_area_at_20370(heap, stack, system, point, image, host);
    if index == u32::MAX {
        return [0x0000_fff0 | 0xffff_0000, u32::MAX];
    }
    let rows = heap.word(system.wrapping_add(0x30), 0x24141);
    let owner = heap.word(
        rows.wrapping_add(index.wrapping_mul(0x78))
            .wrapping_add(0x4c),
        0x2414e,
    );
    if owner == 0 {
        return [0xffff_fff1, index];
    }
    let mut overlap = u32::MAX;
    let sub = nested_polygon_11cf0(heap, stack, owner, point, &mut overlap);
    if sub != u32::MAX {
        return [0xfff2 | (sub << 16), index];
    }
    if overlap != u32::MAX {
        return [0xfff9 | (overlap << 16), index];
    }
    let sub = nested_polygon_11de0(heap, stack, owner, point);
    let kind = if sub == u32::MAX { 0xfff8 } else { 0xfffa };
    [kind | (sub << 16), index]
}
