//! Terrain landscape child-list query.

use crate::{crt::floor::floor_583b3, ngi32::driver::Heap, X87Stack};

/// Calls made by the landscape's child-list query. Receivers are native
/// addresses in the same heap as the landscape and its row table.
pub trait LandscapeChildrenHost {
    type Error;

    /// Query the child's IID 0x18. The same output slot is reused for each row.
    fn query(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        errno: &mut u32,
        child: u32,
        iid: u32,
        output: &mut Option<u32>,
    ) -> Result<u32, Self::Error>;
    /// Call the returned interface's slot +0x24. The sphere starts at zero.
    fn sphere(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        errno: &mut u32,
        secondary: u32,
        mode: u32,
        output: &mut [u32; 4],
    ) -> Result<u32, Self::Error>;
    /// Native allocation at Terrain.dll +0x57f14.
    fn allocate(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        errno: &mut u32,
        bytes: u32,
    ) -> Result<u32, Self::Error>;
    /// Native release at Terrain.dll +0x579c0.
    fn release(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        errno: &mut u32,
        address: u32,
    ) -> Result<(), Self::Error>;
    /// The original scene's slot +0x18 for a non-point query.
    fn scene_children(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        errno: &mut u32,
        scene: u32,
        output_slot: u32,
    ) -> Result<u32, Self::Error>;
    /// Call the child's slot +0x20 with selector zero. The output slot starts
    /// as the upper-Y floor's low word and persists across rows.
    fn scene_matrix(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        errno: &mut u32,
        child: u32,
        selector: u32,
        output: &mut u32,
    ) -> Result<u32, Self::Error>;
}

/// Callback failures and invalid interface pointers in the child query.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LandscapeChildrenError<E> {
    Host(E),
    /// A successful query left the native interface pointer uninitialized or null.
    UninitializedInterface {
        rva: u32,
    },
}

fn read(heap: &Heap, address: u32, rva: u32) -> u32 {
    assert!(address != 0, "Terrain.dll RVA {rva:#x}: null read");
    u32::from_le_bytes(std::array::from_fn(|i| {
        let at = address.wrapping_add(i as u32);
        assert!(
            heap.mapped(at),
            "Terrain.dll RVA {rva:#x}: unmapped read {at:#x}"
        );
        heap.byte(at, rva)
    }))
}

fn write(heap: &mut Heap, address: u32, value: u32, rva: u32) {
    if let Err(at) = heap.try_store_u32(address, value) {
        panic!("Terrain.dll RVA {rva:#x}: invalid write {at:#x}");
    }
}

// The point path reads the source slot again after allocation. The radius path
// passes a child identity latched before QueryInterface.
#[derive(Clone, Copy)]
enum ChildSource {
    Slot(u32),
    Captured(u32),
}

impl ChildSource {
    fn site(self, point: u32, radius: u32) -> u32 {
        match self {
            Self::Slot(_) => point,
            Self::Captured(_) => radius,
        }
    }

    fn value(self, heap: &Heap, point: u32) -> u32 {
        match self {
            Self::Slot(address) => read(heap, address, point),
            Self::Captured(value) => value,
        }
    }
}

// Terrain.dll RVA 0x16540, also inlined for a point query in 0x12200.
fn find_child_16540(heap: &Heap, count: u32, list: u32, source: ChildSource) -> u32 {
    if list == 0 {
        return u32::MAX;
    }
    let n = read(heap, count, source.site(0x12684, 0x16548)) as i32;
    if n <= 0 {
        return u32::MAX;
    }
    let child = source.value(heap, 0x12690);
    for i in 0..n as u32 {
        if read(
            heap,
            list.wrapping_add(i.wrapping_mul(4)),
            source.site(0x12692, 0x16559),
        ) == child
        {
            return i;
        }
    }
    u32::MAX
}

fn append_child<H: LandscapeChildrenHost>(
    heap: &mut Heap,
    stack: &mut X87Stack,
    errno: &mut u32,
    landscape: u32,
    list: u32,
    source: ChildSource,
    host: &mut H,
) -> Result<u32, LandscapeChildrenError<H::Error>> {
    let found = find_child_16540(heap, landscape.wrapping_add(0x7c10), list, source);
    if found != u32::MAX {
        return Ok(found);
    }
    append_child_16430(heap, stack, errno, landscape, source, host)
}

// Terrain.dll RVA 0x16430, also inlined for a point query in 0x12200.
fn append_child_16430<H: LandscapeChildrenHost>(
    heap: &mut Heap,
    stack: &mut X87Stack,
    errno: &mut u32,
    landscape: u32,
    source: ChildSource,
    host: &mut H,
) -> Result<u32, LandscapeChildrenError<H::Error>> {
    let scratch = landscape.wrapping_add(0x7c0c);
    let count = landscape.wrapping_add(0x7c10);
    let capacity = landscape.wrapping_add(0x7c14);
    if read(heap, scratch, source.site(0x126a9, 0x16433)) == 0 {
        let data = host
            .allocate(heap, stack, errno, 0x190)
            .map_err(LandscapeChildrenError::Host)?;
        write(heap, scratch, data, source.site(0x126c0, 0x16445));
    }
    let cap = read(heap, capacity, source.site(0x126c6, 0x16447));
    if read(heap, count, source.site(0x126cc, 0x1644a)) == cap {
        let new = host
            .allocate(heap, stack, errno, cap.wrapping_mul(4).wrapping_add(0x28))
            .map_err(LandscapeChildrenError::Host)?;
        let words = read(heap, capacity, source.site(0x126e3, 0x16461)).wrapping_mul(4) >> 2;
        let old = read(heap, scratch, source.site(0x126e9, 0x16464));
        for i in 0..words {
            let delta = i.wrapping_mul(4);
            let value = read(heap, old.wrapping_add(delta), source.site(0x126f9, 0x16472));
            write(
                heap,
                new.wrapping_add(delta),
                value,
                source.site(0x126f9, 0x16472),
            );
        }
        let old = read(heap, scratch, source.site(0x12706, 0x1647b));
        host.release(heap, stack, errno, old)
            .map_err(LandscapeChildrenError::Host)?;
        let cap = read(heap, capacity, source.site(0x12712, 0x16483)).wrapping_add(10);
        write(heap, scratch, new, source.site(0x12726, 0x1648c));
        write(heap, capacity, cap, source.site(0x1272c, 0x16490));
    }
    let n = read(heap, count, source.site(0x12732, 0x16498));
    let list = read(heap, scratch, source.site(0x12738, 0x1649b));
    let child = source.value(heap, 0x1273e);
    write(
        heap,
        list.wrapping_add(n.wrapping_mul(4)),
        child,
        source.site(0x12740, 0x1649f),
    );
    let inserted = read(heap, count, source.site(0x12743, 0x164a2));
    write(
        heap,
        count,
        inserted.wrapping_add(1),
        source.site(0x1274a, 0x164a8),
    );
    Ok(inserted)
}

fn same_endpoints(heap: &Heap, stack: &mut X87Stack, point: u32, rva: u32) -> bool {
    let loads = if rva == 0x1220b {
        [0x1220b, 0x1221c, 0x1222d]
    } else {
        [0x124ec, 0x124fd, 0x1250e]
    };
    for i in 0..3 {
        stack.fld_m32(read(heap, point.wrapping_add(4 * i), loads[i as usize]));
        let status = stack.fcomp_m32(read(
            heap,
            point.wrapping_add(12 + 4 * i),
            loads[i as usize] + 3,
        ));
        if status & 0x4000 == 0 {
            return false;
        }
    }
    true
}

fn zero_radius(heap: &Heap, stack: &mut X87Stack, point: u32, rva: u32) -> bool {
    stack.fld_m32(read(heap, point.wrapping_add(0x18), rva));
    stack.fcomp_m32(0) & 0x4000 != 0
}

fn grid_index(
    heap: &Heap,
    stack: &mut X87Stack,
    errno: &mut u32,
    landscape: u32,
    point: u32,
    axis: u32,
) -> (u32, u32) {
    let grid = read(heap, landscape.wrapping_add(0x7b60), 0x12542 + 0x28 * axis);
    stack.fld_m32(read(
        heap,
        point.wrapping_add(4 * axis),
        0x12548 + 0x35 * axis,
    ));
    stack.fsub_m32(read(
        heap,
        grid.wrapping_add(4 + 4 * axis),
        0x1254b + 0x32 * axis,
    ));
    stack.fmul_m32(read(
        heap,
        grid.wrapping_add(0x14 + 4 * axis),
        0x1254e + 0x35 * axis,
    ));
    let bits = stack.fstp_m64();
    floor_583b3(stack, errno, bits);
    let mut index = stack.fistp_m64() as u32;
    if (index as i32) < 0 {
        index = 0;
    }
    let grid = read(heap, landscape.wrapping_add(0x7b60), 0x1256a + 0x35 * axis);
    let count = read(
        heap,
        grid.wrapping_add(0x1c + 4 * axis),
        0x12570 + 0x35 * axis,
    );
    if (index as i32) >= (count as i32) {
        index = count.wrapping_sub(1);
    }
    (index, count)
}

// Terrain.dll RVA 0x1262e. Compare the XY distance against the returned radius.
fn sphere_contains(heap: &Heap, stack: &mut X87Stack, point: u32, sphere: [u32; 4]) -> bool {
    stack.fld_m32(sphere[0]);
    stack.fsub_m32(read(heap, point, 0x12637));
    stack.fld_m32(sphere[1]);
    stack.fsub_m32(read(heap, point.wrapping_add(4), 0x12644));
    stack.fld_st(0);
    stack.fmul_st0_st1();
    stack.fld_st(2);
    stack.fmul_st0_st3();
    stack.faddp_st1();
    stack.fld_m32(sphere[3]);
    stack.fmul_m32(sphere[3]);
    let status = stack.fcompp();
    stack.fstp_st0();
    stack.fstp_st0();
    status & 0x0100 == 0
}

/// Terrain.dll RVA 0x12200. The landscape address is the enclosing object's
/// base, with the scene interface at +4. The point and output slot are live
/// heap addresses. Equal endpoints and zero radius use the point-query path.
///
/// # Errors
/// Returns callback and invalid interface errors. Unequal endpoints dispatch
/// to the scene's slot +0x18.
#[allow(clippy::too_many_arguments)]
pub fn landscape_children_12200<H: LandscapeChildrenHost>(
    heap: &mut Heap,
    stack: &mut X87Stack,
    errno: &mut u32,
    landscape: u32,
    point: u32,
    output_slot: u32,
    host: &mut H,
) -> Result<u32, LandscapeChildrenError<H::Error>> {
    if same_endpoints(heap, stack, point, 0x1220b) && !zero_radius(heap, stack, point, 0x1223e) {
        return radius::landscape_radius(heap, stack, errno, landscape, point, output_slot, host);
    }
    if !same_endpoints(heap, stack, point, 0x124ec) || !zero_radius(heap, stack, point, 0x1251f) {
        return host
            .scene_children(heap, stack, errno, landscape.wrapping_add(4), output_slot)
            .map_err(LandscapeChildrenError::Host);
    }

    let scratch = landscape.wrapping_add(0x7c0c);
    let count_slot = landscape.wrapping_add(0x7c10);
    write(heap, count_slot, 0, 0x1253c);
    let (x, _) = grid_index(heap, stack, errno, landscape, point, 0);
    let (y, height) = grid_index(heap, stack, errno, landscape, point, 1);
    let offset = x.wrapping_mul(height).wrapping_add(y).wrapping_mul(12);
    let table = landscape.wrapping_add(0x7b70);
    let mut row = read(heap, table, 0x125b4).wrapping_add(offset);
    let mut index = 0u32;
    let mut secondary = None;
    if (read(heap, row.wrapping_add(4), 0x125cb) as i32) > 0 {
        loop {
            let backing = read(heap, row, 0x125db);
            let child = read(heap, backing.wrapping_add(index.wrapping_mul(4)), 0x125ee);
            let queried = host
                .query(heap, stack, errno, child, 0x18, &mut secondary)
                .map_err(LandscapeChildrenError::Host)?;
            if queried != 0 {
                let secondary = match secondary {
                    Some(0) => {
                        return Err(LandscapeChildrenError::UninitializedInterface {
                            rva: 0x12608,
                        });
                    }
                    Some(address) => address,
                    None => {
                        return Err(LandscapeChildrenError::UninitializedInterface {
                            rva: 0x125fd,
                        });
                    }
                };
                let mut sphere = [0; 4];
                host.sphere(heap, stack, errno, secondary, 2, &mut sphere)
                    .map_err(LandscapeChildrenError::Host)?;
                if sphere_contains(heap, stack, point, sphere) {
                    let live_row = read(heap, table, 0x1266b).wrapping_add(offset);
                    let list = read(heap, scratch, 0x12671);
                    let child_slot =
                        read(heap, live_row, 0x12677).wrapping_add(index.wrapping_mul(4));
                    append_child(
                        heap,
                        stack,
                        errno,
                        landscape,
                        list,
                        ChildSource::Slot(child_slot),
                        host,
                    )?;
                }
            }
            index = index.wrapping_add(1);
            row = read(heap, table, 0x12754).wrapping_add(offset);
            if (index as i32) >= (read(heap, row.wrapping_add(4), 0x12766) as i32) {
                break;
            }
        }
    }
    let list = read(heap, scratch, 0x12773);
    write(heap, output_slot, list, 0x1277b);
    Ok(read(heap, count_slot, 0x1277d))
}

mod radius;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod live_tests;
