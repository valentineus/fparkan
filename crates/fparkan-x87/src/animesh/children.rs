//! AniMesh child-sphere selection and its module-global pointer array.

use crate::{
    animesh::bounds::length_squared_0aef0,
    ngi32::driver::Heap,
    vector::{dot_m32, scale_vector_m32, subtract_vector_m32},
    X87Stack,
};

/// Native calls made by the child query and the shared array resize.
pub trait MeshChildrenHost {
    type Error;

    /// Register the callback at AniMesh.dll +0x14560. Its return value is ignored.
    fn register_cleanup(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        callback: u32,
    ) -> Result<u32, Self::Error>;
    /// Native allocation at AniMesh.dll +0x19466.
    fn allocate(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        bytes: u32,
    ) -> Result<u32, Self::Error>;
    /// Native release at AniMesh.dll +0x1935d.
    fn release(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        address: u32,
    ) -> Result<(), Self::Error>;
    /// Provider virtual slot +0x24. The output starts as four zero DWORDs.
    fn sphere(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        provider: u32,
        mode: u32,
        output: &mut [u32; 4],
    ) -> Result<u32, Self::Error>;
}

pub(super) fn read(heap: &Heap, address: u32, rva: u32) -> u32 {
    assert!(address != 0, "AniMesh.dll RVA {rva:#x}: null read");
    u32::from_le_bytes(std::array::from_fn(|i| {
        let at = address.wrapping_add(i as u32);
        assert!(
            heap.mapped(at),
            "AniMesh.dll RVA {rva:#x}: unmapped read {at:#x}"
        );
        heap.byte(at, rva)
    }))
}

pub(super) fn write(heap: &mut Heap, address: u32, value: u32, rva: u32) {
    if let Err(at) = heap.try_store_u32(address, value) {
        panic!("AniMesh.dll RVA {rva:#x}: invalid write {at:#x}");
    }
}

fn vector_at(heap: &Heap, address: u32, rva: u32) -> [u32; 3] {
    std::array::from_fn(|i| read(heap, address.wrapping_add(4 * i as u32), rva))
}

/// AniMesh.dll RVA 0xbcf0. Ensure room for `count + 1` words and store count.
/// Allocation failure still publishes the requested count and returns zero.
///
/// # Errors
/// Propagates errors from the allocation and release callbacks.
pub fn resize_0bcf0<H: MeshChildrenHost>(
    heap: &mut Heap,
    stack: &mut X87Stack,
    descriptor: u32,
    count: u32,
    host: &mut H,
) -> Result<u32, H::Error> {
    let desired = count.wrapping_add(1);
    let capacity = read(heap, descriptor.wrapping_add(12), 0x0bcfc);
    let mut result = desired;
    if desired > capacity {
        let new = host.allocate(heap, stack, desired.wrapping_mul(4))?;
        if new == 0 {
            result = 0;
        } else {
            // Allocation may have changed the descriptor. The forward copy
            // can itself overlap its fields, so reload the old pointer below.
            let old_count = read(heap, descriptor.wrapping_add(8), 0x0bd13);
            if old_count != 0 {
                let old = read(heap, descriptor.wrapping_add(4), 0x0bd1a);
                for i in 0..old_count {
                    let offset = i.wrapping_mul(4);
                    let value = read(heap, old.wrapping_add(offset), 0x0bd20);
                    write(heap, new.wrapping_add(offset), value, 0x0bd20);
                }
            }
            let old = read(heap, descriptor.wrapping_add(4), 0x0bd27);
            if old != 0 {
                host.release(heap, stack, old)?;
            }
            write(heap, descriptor.wrapping_add(4), new, 0x0bd3a);
            write(heap, descriptor.wrapping_add(12), desired, 0x0bd3d);
        }
    }
    write(heap, descriptor.wrapping_add(8), count, 0x0bd40);
    Ok(result)
}

fn same_endpoints(heap: &Heap, stack: &mut X87Stack, point: u32) -> bool {
    for (i, rva) in [(0, 0x1439f), (1, 0x143aa), (2, 0x143b7)] {
        stack.fld_m32(read(heap, point.wrapping_add(4 * i), rva));
        if stack.fcomp_m32(read(heap, point.wrapping_add(12 + 4 * i), rva + 2)) & 0x4000 == 0 {
            return false;
        }
    }
    true
}

// The point path inlines the length calculation and compares before
// discarding its three residual operands.
fn point_contains(stack: &mut X87Stack, delta: [u32; 3], radius_squared: u32) -> bool {
    stack.fld_m32(delta[2]);
    stack.fld_m32(delta[1]);
    stack.fld_m32(delta[0]);
    stack.fld_st(0);
    stack.fmul_st0_st1();
    stack.fld_st(2);
    stack.fmul_st0_st3();
    stack.faddp_st1();
    stack.fld_st(3);
    stack.fmul_st0_st4();
    stack.faddp_st1();
    stack.fcomp_m32(radius_squared);
    stack.fstp_st0();
    let status = stack.status;
    stack.fstp_st0();
    stack.fstp_st0();
    status & 0x4100 != 0
}

fn segment_contains(
    stack: &mut X87Stack,
    from: [u32; 3],
    to: [u32; 3],
    center: [u32; 3],
    radius_squared: u32,
) -> bool {
    let start_delta = subtract_vector_m32(from, center, stack);
    length_squared_0aef0(stack, start_delta);
    if stack.fcomp_m32(radius_squared) & 0x4100 != 0 {
        return true;
    }
    let end_delta = subtract_vector_m32(to, center, stack);
    length_squared_0aef0(stack, end_delta);
    if stack.fcomp_m32(radius_squared) & 0x4100 != 0 {
        return true;
    }
    let segment = subtract_vector_m32(to, from, stack);
    let relative = subtract_vector_m32(center, from, stack);
    dot_m32(stack, relative, segment);
    let numerator = stack.fst_m32();
    if stack.fcomp_m32(0) & 0x4100 != 0 {
        return false;
    }
    length_squared_0aef0(stack, segment);
    let segment_squared = stack.fstp_m32();
    stack.fld_m32(numerator);
    stack.fdiv_m32(segment_squared);
    let factor = stack.fstp_m32();
    let projected = scale_vector_m32(stack, segment, factor);
    length_squared_0aef0(stack, projected);
    if stack.fcomp_m32(segment_squared) & 0x0100 == 0 {
        return false;
    }
    let remainder = subtract_vector_m32(relative, projected, stack);
    length_squared_0aef0(stack, remainder);
    stack.fcomp_m32(radius_squared) & 0x4100 != 0
}

/// AniMesh.dll RVA 0x142d0. Select the scene identities of intersecting child
/// spheres. `mesh` is the enclosing object base and `image` the module base.
/// The point holds two XYZ triples and a radius in seven DWORDs.
///
/// # Errors
/// Propagates callback errors. Invalid native memory accesses report the RVA.
#[allow(clippy::too_many_arguments)]
pub fn scene_children_142d0<H: MeshChildrenHost>(
    heap: &mut Heap,
    stack: &mut X87Stack,
    mesh: u32,
    image: u32,
    point: u32,
    output_slot: u32,
    host: &mut H,
) -> Result<u32, H::Error> {
    let flags = image.wrapping_add(0x27078);
    let descriptor = image.wrapping_add(0x27178);
    assert!(
        flags != 0 && heap.mapped(flags),
        "AniMesh.dll RVA 0x142d0: invalid flags"
    );
    let old_flags = heap.byte(flags, 0x142d0);
    if old_flags & 1 == 0 {
        if let Err(at) = heap.try_store_u8(flags, old_flags | 1) {
            panic!("AniMesh.dll RVA 0x142ea: invalid write {at:#x}");
        }
        write(heap, descriptor.wrapping_add(4), 0, 0x142f0);
        write(heap, descriptor.wrapping_add(8), 0, 0x142f5);
        write(heap, descriptor.wrapping_add(12), 0, 0x142fa);
        write(heap, descriptor, image.wrapping_add(0x2061c), 0x142ff);
        host.register_cleanup(heap, stack, image.wrapping_add(0x14560))?;
    }
    resize_0bcf0(heap, stack, descriptor, 0, host)?;
    let mut index = 0u32;
    if read(heap, mesh.wrapping_add(0x2d8), 0x14328) != 0 {
        loop {
            let offset = index.wrapping_mul(4);
            let providers = read(heap, mesh.wrapping_add(0x2d4), 0x14347);
            let provider = read(heap, providers.wrapping_add(offset), 0x1434f);
            if provider != 0 {
                let mut sphere = [0; 4];
                host.sphere(heap, stack, provider, 2, &mut sphere)?;
                stack.fld_m32(sphere[3]);
                stack.fadd_m32(read(heap, point.wrapping_add(24), 0x1438c));
                stack.fld_st(0);
                stack.fmul_st0_st1();
                let radius_squared = stack.fstp_m32();
                stack.fstp_st0();
                let center = [sphere[0], sphere[1], sphere[2]];
                let intersects = if same_endpoints(heap, stack, point) {
                    let from = vector_at(heap, point, 0x143c4);
                    let delta = subtract_vector_m32(from, center, stack);
                    point_contains(stack, delta, radius_squared)
                } else {
                    let from = vector_at(heap, point, 0x14409);
                    let to = vector_at(heap, point.wrapping_add(12), 0x14432);
                    segment_contains(stack, from, to, center, radius_squared)
                };
                if intersects {
                    let scenes = read(heap, mesh.wrapping_add(0x2c4), 0x144fe);
                    let scene_slot = scenes.wrapping_add(offset);
                    let old_count = read(heap, descriptor.wrapping_add(8), 0x14504);
                    resize_0bcf0(heap, stack, descriptor, old_count.wrapping_add(1), host)?;
                    let data = read(heap, descriptor.wrapping_add(4), 0x14519);
                    let scene = read(heap, scene_slot, 0x1451f);
                    write(
                        heap,
                        data.wrapping_add(old_count.wrapping_mul(4)),
                        scene,
                        0x14521,
                    );
                }
            }
            index = index.wrapping_add(1);
            if index >= read(heap, mesh.wrapping_add(0x2d8), 0x14528) {
                break;
            }
        }
    }
    let count = read(heap, descriptor.wrapping_add(8), 0x1453e);
    if count != 0 {
        let data = read(heap, descriptor.wrapping_add(4), 0x1454c);
        write(heap, output_slot, data, 0x14552);
        return Ok(read(heap, descriptor.wrapping_add(8), 0x14554));
    }
    Ok(count)
}

#[cfg(test)]
mod tests;
