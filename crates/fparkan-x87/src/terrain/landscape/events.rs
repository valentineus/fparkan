use crate::{crt::floor::floor_583b3, ngi32::driver::Heap, X87Stack};

/// Terrain.dll RVA 0x13530, dispatch a landscape event and update the affected lists.
#[allow(clippy::too_many_arguments)]
pub fn landscape_event_13530<C>(
    heap: &mut Heap,
    stack: &mut X87Stack,
    errno: &mut u32,
    parent: u32,
    child: u32,
    event: u32,
    ctx: &mut C,
    mut areal: impl FnMut(&mut C, &mut Heap, &mut X87Stack, u32, u32, u32) -> u32,
    mut class: impl FnMut(&mut C, &mut Heap, &mut X87Stack, u32) -> u32,
    mut query: impl FnMut(&mut C, &mut Heap, &mut X87Stack, u32, u32) -> (u32, u32),
    mut matrix: impl FnMut(&mut C, &mut Heap, &mut X87Stack, u32, u32) -> [u32; 16],
    mut sphere: impl FnMut(&mut C, &mut Heap, &mut X87Stack, u32, u32, &mut [u32; 4]),
    mut allocate: impl FnMut(&mut C, &mut Heap, u32, u32) -> u32,
    mut delete: impl FnMut(&mut C, &mut Heap, u32, u32),
) -> u32 {
    let read = |heap: &Heap, address, rva| {
        assert!(
            address != 0 && heap.mapped(address),
            "Terrain.dll RVA {rva:#x}: access to unmapped read address {address:#x}"
        );
        heap.word(address, rva)
    };
    let write = |heap: &mut Heap, address, value, rva| {
        assert!(
            address != 0 && heap.mapped(address),
            "Terrain.dll RVA {rva:#x}: access to unmapped write address {address:#x}"
        );
        heap.set_word(address, value, rva);
    };

    let area = read(heap, parent.wrapping_add(0x7be8), 0x1353f);
    areal(ctx, heap, stack, area, child, event);
    let mut bounds = [0; 4];
    let kind = class(ctx, heap, stack, child);
    let common = matches!(kind, 6 | 7);
    if common && !matches!(event, 2 | 3) {
        return event.wrapping_sub(3);
    }

    let grid_slot = parent.wrapping_add(0x7b5c);
    let floor = |stack: &mut X87Stack, errno: &mut u32| {
        let bits = stack.fstp_m64();
        floor_583b3(stack, errno, bits);
    };
    let (xmin, xmax, ymin, ymax, width, mut height) = if common {
        (0, 0, 0, 0, 0, 0)
    } else {
        let (eax, secondary) = query(ctx, heap, stack, child, 0x18);
        let (xmin, mut xmax, ymin, mut ymax) = if eax == 0 {
            let m = matrix(ctx, heap, stack, child, 0);
            let grid = read(heap, grid_slot, 0x135ab);
            stack.fld_m32(m[3]);
            stack.fsub_m32(read(heap, grid.wrapping_add(4), 0x135bb));
            stack.fmul_m32(read(heap, grid.wrapping_add(0x14), 0x135be));
            floor(stack, errno);
            let grid = read(heap, grid_slot, 0x135cd);
            let x = stack.fistp_m64() as u32;
            stack.fld_m32(m[7]);
            stack.fsub_m32(read(heap, grid.wrapping_add(8), 0x135e2));
            stack.fmul_m32(read(heap, grid.wrapping_add(0x18), 0x135e5));
            floor(stack, errno);
            let y = stack.fistp_m64() as u32;
            (x, x, y, y)
        } else {
            sphere(ctx, heap, stack, secondary, 2, &mut bounds);
            let [x, y, _, radius] = bounds;
            stack.fld_m32(x);
            stack.fsub_m32(radius);
            let grid = read(heap, grid_slot, 0x13621);
            stack.fsub_m32(read(heap, grid.wrapping_add(4), 0x1362a));
            stack.fmul_m32(read(heap, grid.wrapping_add(0x14), 0x1362d));
            floor(stack, errno);
            let grid = read(heap, grid_slot, 0x13638);
            let xmin = stack.fistp_m64() as u32;

            stack.fld_m32(radius);
            stack.fadd_m32(x);
            stack.fsub_m32(read(heap, grid.wrapping_add(4), 0x1364e));
            stack.fmul_m32(read(heap, grid.wrapping_add(0x14), 0x13651));
            floor(stack, errno);
            let xmax = stack.fistp_m64() as u32;

            let grid = read(heap, grid_slot, 0x13668);
            stack.fld_m32(y);
            stack.fsub_m32(radius);
            stack.fsub_m32(read(heap, grid.wrapping_add(8), 0x13676));
            stack.fmul_m32(read(heap, grid.wrapping_add(0x18), 0x13679));
            floor(stack, errno);
            let grid = read(heap, grid_slot, 0x13684);
            let ymin = stack.fistp_m64() as u32;

            stack.fld_m32(y);
            stack.fadd_m32(radius);
            stack.fsub_m32(read(heap, grid.wrapping_add(8), 0x1369e));
            stack.fmul_m32(read(heap, grid.wrapping_add(0x18), 0x136a1));
            floor(stack, errno);
            let ymax = stack.fistp_m64() as u32;
            (xmin, xmax, ymin, ymax)
        };

        let xmin = (xmin as i32).max(0) as u32;
        let ymin = (ymin as i32).max(0) as u32;
        let grid = read(heap, grid_slot, 0x136d1);
        let width = read(heap, grid.wrapping_add(0x1c), 0x136db);
        if (xmax as i32) >= (width as i32) {
            xmax = width.wrapping_sub(1);
        }
        let height = read(heap, grid.wrapping_add(0x20), 0x136e9);
        if (ymax as i32) >= (height as i32) {
            ymax = height.wrapping_sub(1);
        }
        if event > 3 {
            return height;
        }
        (xmin, xmax, ymin, ymax, width, height)
    };

    let row_address = |heap: &Heap, x: u32, y: u32, [grid_rva, rows_rva, height_rva]: [u32; 3]| {
        if common {
            return parent.wrapping_add(0x7b70);
        }
        let grid = read(heap, grid_slot, grid_rva);
        let rows_slot = parent.wrapping_add(0x7b6c);
        // Event 1 and 2 read the row pointer before the height.
        let (rows, height) = if matches!(event, 1 | 2) {
            let rows = read(heap, rows_slot, rows_rva);
            (rows, read(heap, grid.wrapping_add(0x20), height_rva))
        } else {
            let height = read(heap, grid.wrapping_add(0x20), height_rva);
            (read(heap, rows_slot, rows_rva), height)
        };
        rows.wrapping_add(x.wrapping_mul(height).wrapping_add(y).wrapping_mul(12))
    };

    // RVAs for locating the row, initializing data, searching, shifting the
    // tail, and decrementing the count at jump-table targets @0x13cdc.
    let removal = match (common, event) {
        (true, 2) => None,
        (true, _) => Some((
            [0; 3],
            [0x13baf, 0x13bbe, 0x13bc6],
            [0x13bcc, 0x13bdc, 0x13be4],
            [0x13c12, 0x13c17, 0x13c22],
        )),
        (false, 0) => Some((
            [0x138a0, 0x138b7, 0x138a6],
            [0x138c0, 0x138cc, 0x138d4],
            [0x138d6, 0x138df, 0x138e3],
            [0x1393b, 0x13940, 0x1394b],
        )),
        (false, 1) => Some((
            [0x1372f, 0x13739, 0x1373f],
            [0x1374c, 0x1375b, 0x13763],
            [0x13765, 0x1376e, 0x13772],
            [0x13868, 0x1386d, 0x13878],
        )),
        (false, 2) => Some((
            [0x13977, 0x13981, 0x13987],
            [0x13994, 0x139a3, 0x139ab],
            [0x139ad, 0x139b6, 0x139ba],
            [0x13ab0, 0x13ab5, 0x13ac0],
        )),
        (false, _) => Some((
            [0x13ae4, 0x13afb, 0x13aea],
            [0x13b04, 0x13b10, 0x13b18],
            [0x13b1a, 0x13b23, 0x13b27],
            [0x13b85, 0x13b8a, 0x13b95],
        )),
    };

    // Appending rereads the row and initializes data even after a failed
    // initialization in the preceding removal pass.
    let addition = match (common, event) {
        (true, 2) => Some((
            [0; 3],
            [0x13c31, 0x13c40, 0x13c48],
            [0x13c4e, 0x13c54, 0x13c66],
            [0x13c6b, 0x13c71, 0x13c83, 0x13c8c, 0x13c93],
            [0x13c98, 0x13ca8, 0x13cae],
            [0x13cb4, 0x13cba, 0x13cc0, 0x13cc3, 0x13cca],
        )),
        (false, 1) => Some((
            [0x13782, 0x1378c, 0x13792],
            [0x1379f, 0x137ae, 0x137b6],
            [0x137b8, 0x137bb, 0x137ca],
            [0x137cf, 0x137d2, 0x137de, 0x137eb, 0x137ee],
            [0x137f3, 0x13804, 0x13806],
            [0x13809, 0x1380c, 0x13812, 0x13815, 0x1381e],
        )),
        (false, 2) => Some((
            [0x139ca, 0x139d4, 0x139da],
            [0x139e7, 0x139f6, 0x139fe],
            [0x13a00, 0x13a03, 0x13a12],
            [0x13a17, 0x13a1a, 0x13a26, 0x13a33, 0x13a36],
            [0x13a3b, 0x13a4c, 0x13a4e],
            [0x13a51, 0x13a54, 0x13a5a, 0x13a5d, 0x13a66],
        )),
        _ => None,
    };

    let mut update = |heap: &mut Heap, x, y| {
        if let Some((
            locate,
            [read_data, init, store_data],
            [load_count, reload_data, search],
            [shift, recount, decrement],
        )) = removal
        {
            loop {
                let row = row_address(heap, x, y, locate);
                let count_slot = row.wrapping_add(4);
                if read(heap, row, read_data) == 0 {
                    let ptr = allocate(ctx, heap, 0x190, init);
                    write(heap, row, ptr, store_data);
                }
                let count = read(heap, count_slot, load_count);
                let searched = (count as i32).max(0) as u32;
                let found = if searched > 0 {
                    let list = read(heap, row, reload_data);
                    (0..searched)
                        .find(|index| {
                            read(heap, list.wrapping_add(index.wrapping_mul(4)), search) == child
                        })
                        .map(|index| (list, index))
                } else {
                    None
                };
                let Some((list, index)) = found else {
                    if common {
                        return searched;
                    }
                    break;
                };

                let words = count.wrapping_sub(index).wrapping_sub(1).wrapping_mul(4) >> 2;
                let destination = list.wrapping_add(index.wrapping_mul(4));
                for pos in 0..words {
                    let address = destination.wrapping_add(pos.wrapping_mul(4));
                    let value = read(heap, address.wrapping_add(4), shift);
                    write(heap, address, value, shift);
                }
                let count = read(heap, count_slot, recount).wrapping_sub(1);
                write(heap, count_slot, count, decrement);
                if common {
                    return count;
                }
            }
        }
        if let Some((
            locate,
            [read_data, init, store_data],
            [read_cap, read_count, grow],
            [reload_cap, copy_src, copy, read_old, release],
            [recap, store_new, store_cap],
            [append_count, append_data, append, recount, increment],
        )) = addition
        {
            let row = row_address(heap, x, y, locate);
            let count_slot = row.wrapping_add(4);
            let cap_slot = row.wrapping_add(8);
            if read(heap, row, read_data) == 0 {
                let ptr = allocate(ctx, heap, 0x190, init);
                write(heap, row, ptr, store_data);
            }
            let cap = read(heap, cap_slot, read_cap);
            if read(heap, count_slot, read_count) == cap {
                let new_data = allocate(ctx, heap, cap.wrapping_mul(4).wrapping_add(0x28), grow);
                let words = read(heap, cap_slot, reload_cap).wrapping_mul(4) >> 2;
                let old_data = read(heap, row, copy_src);
                for index in 0..words {
                    let offset = index.wrapping_mul(4);
                    let value = read(heap, old_data.wrapping_add(offset), copy);
                    write(heap, new_data.wrapping_add(offset), value, copy);
                }
                let old_data = read(heap, row, read_old);
                delete(ctx, heap, old_data, release);
                let cap = read(heap, cap_slot, recap).wrapping_add(10);
                write(heap, row, new_data, store_new);
                write(heap, cap_slot, cap, store_cap);
            }
            let count = read(heap, count_slot, append_count);
            let data = read(heap, row, append_data);
            write(
                heap,
                data.wrapping_add(count.wrapping_mul(4)),
                child,
                append,
            );
            let count = read(heap, count_slot, recount).wrapping_add(1);
            write(heap, count_slot, count, increment);
            return count;
        }
        0
    };

    if common {
        return update(heap, 0, 0);
    }
    if event == 3 {
        let mut x = 0u32;
        if (width as i32) > 0 {
            loop {
                let mut y = 0u32;
                while (y as i32) < (height as i32) {
                    update(heap, x, y);
                    let grid = read(heap, grid_slot, 0x13b33);
                    y = y.wrapping_add(1);
                    height = read(heap, grid.wrapping_add(0x20), 0x13b3e);
                }
                let grid = read(heap, grid_slot, 0x13b49);
                x = x.wrapping_add(1);
                let width = read(heap, grid.wrapping_add(0x1c), 0x13b54);
                if (x as i32) >= (width as i32) {
                    break;
                }
            }
        }
        return height;
    }
    if (xmin as i32) > (xmax as i32) {
        return xmax;
    }
    let mut x = xmin;
    while (x as i32) <= (xmax as i32) {
        let mut y = ymin;
        while (y as i32) <= (ymax as i32) {
            update(heap, x, y);
            y = y.wrapping_add(1);
        }
        x = x.wrapping_add(1);
    }
    ymin
}

#[cfg(test)]
mod tests;
