//! Terrain.dll world sphere enumeration, through the live scene interfaces.

use crate::{ngi32::driver::Heap, X87Stack};

/// Calls through the World3D queue and scene vtables. Handles address the same
/// heap as the world and its result array. Callbacks may mutate that heap.
pub trait CollectHost {
    type Error;

    fn first_landscape_79d0(
        &mut self,
        heap: &mut Heap,
        queue: u32,
        stack: &mut X87Stack,
    ) -> Result<u32, Self::Error>;
    fn scene_class(
        &mut self,
        heap: &mut Heap,
        scene: u32,
        stack: &mut X87Stack,
    ) -> Result<u32, Self::Error>;
    fn query_provider(
        &mut self,
        heap: &mut Heap,
        scene: u32,
        iid: u32,
        output: &mut Option<u32>,
        stack: &mut X87Stack,
    ) -> Result<u32, Self::Error>;
    fn sphere(
        &mut self,
        heap: &mut Heap,
        provider: u32,
        selector: u32,
        output: &mut [u32; 4],
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error>;
    /// Both endpoints are the same sphere address. The list slot is only read
    /// when the signed count is positive.
    fn children(
        &mut self,
        heap: &mut Heap,
        scene: u32,
        endpoints: [u32; 2],
        radius: u32,
        output: &mut Option<u32>,
        stack: &mut X87Stack,
    ) -> Result<u32, Self::Error>;
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, rva: u32) -> Result<u32, Self::Error>;
    fn release(&mut self, heap: &mut Heap, address: u32, rva: u32) -> Result<(), Self::Error>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CollectError<E> {
    Host(E),
    Memory { rva: u32, address: u32 },
    ClassOutsideTable { rva: u32, class: u32 },
    MissingProvider { rva: u32 },
    MissingChildren { rva: u32 },
}

fn read<E>(heap: &Heap, address: u32, rva: u32) -> Result<u32, CollectError<E>> {
    let mut bytes = [0; 4];
    for (i, byte) in bytes.iter_mut().enumerate() {
        let at = address
            .checked_add(i as u32)
            .ok_or(CollectError::Memory { rva, address: 0 })?;
        if at == 0 || !heap.mapped(at) {
            return Err(CollectError::Memory { rva, address: at });
        }
        *byte = heap.byte(at, rva);
    }
    Ok(u32::from_le_bytes(bytes))
}

fn write<E>(heap: &mut Heap, address: u32, value: u32, rva: u32) -> Result<(), CollectError<E>> {
    heap.try_store_u32(address, value)
        .map_err(|address| CollectError::Memory { rva, address })
}

/// Terrain.dll 0x174b0. An absent landscape leaves both the output and world
/// array unchanged. A present one resets only the count before traversing.
pub fn collect_174b0<H: CollectHost>(
    host: &mut H,
    heap: &mut Heap,
    world: u32,
    sphere: u32,
    mask: u32,
    output: u32,
    stack: &mut X87Stack,
) -> Result<u32, CollectError<H::Error>> {
    let queue = read(heap, world.wrapping_add(8), 0x174b5)?;
    let scene = host
        .first_landscape_79d0(heap, queue, stack)
        .map_err(CollectError::Host)?;
    if scene == 0 {
        return Ok(0);
    }
    let vector = world.wrapping_add(0x88);
    write(heap, world.wrapping_add(0x8c), 0, 0x174db)?;
    collect_17340(host, heap, world, scene, sphere, mask, vector, stack)?;
    let data = read(heap, vector, 0x174ea)?;
    write(heap, output, data, 0x174f1)?;
    read(heap, vector.wrapping_add(4), 0x174f3)
}

/// Terrain.dll 0x17340. `vector` points to the data/count/capacity triple.
/// Children are traversed even when the current scene fails the mask or QI.
#[allow(clippy::too_many_arguments)]
pub fn collect_17340<H: CollectHost>(
    host: &mut H,
    heap: &mut Heap,
    world: u32,
    scene: u32,
    sphere: u32,
    mask: u32,
    vector: u32,
    stack: &mut X87Stack,
) -> Result<(), CollectError<H::Error>> {
    let class = host
        .scene_class(heap, scene, stack)
        .map_err(CollectError::Host)?;
    // Terrain.dll .rdata 0x645e8 contains the sixteen successive mask bits.
    if class >= 16 {
        return Err(CollectError::ClassOutsideTable {
            rva: 0x1735a,
            class,
        });
    }
    if read(heap, mask, 0x17369)? & (1 << class) != 0 {
        let mut provider = None;
        let queried = host
            .query_provider(heap, scene, 0x18, &mut provider, stack)
            .map_err(CollectError::Host)?;
        if queried != 0 {
            let provider = provider.ok_or(CollectError::MissingProvider { rva: 0x17389 })?;
            let mut bounds = [0; 4];
            host.sphere(heap, provider, 2, &mut bounds, stack)
                .map_err(CollectError::Host)?;

            // Preserve the four x87 values and the order of all four FSTPs.
            stack.fld_m32(bounds[3]);
            stack.fadd_m32(read(heap, sphere.wrapping_add(0xc), 0x173be)?);
            stack.fld_m32(bounds[0]);
            stack.fsub_m32(read(heap, sphere, 0x173c5)?);
            stack.fld_m32(bounds[1]);
            stack.fsub_m32(read(heap, sphere.wrapping_add(4), 0x173cc)?);
            stack.fld_m32(bounds[2]);
            stack.fsub_m32(read(heap, sphere.wrapping_add(8), 0x173d3)?);
            stack.fld_st(0);
            stack.fmul_st0_st1();
            stack.fld_st(3);
            stack.fmul_st0_st4();
            stack.faddp_st1();
            stack.fld_st(2);
            stack.fmul_st0_st3();
            stack.faddp_st1();
            stack.fld_st(4);
            stack.fmul_st0_st5();
            stack.fcompp();
            for _ in 0..2 {
                stack.fstp_st0();
            }
            let status = stack.status;
            for _ in 0..2 {
                stack.fstp_st0();
            }
            if status & 0x0100 == 0 {
                if read(heap, vector, 0x173fb)? == 0 {
                    let data = host
                        .allocate(heap, 0xc8, 0x17405)
                        .map_err(CollectError::Host)?;
                    write(heap, vector, data, 0x1740d)?;
                }
                let count = read(heap, vector.wrapping_add(4), 0x1740f)?;
                let capacity = read(heap, vector.wrapping_add(8), 0x17412)?;
                if count == capacity {
                    let bytes = capacity.wrapping_mul(4).wrapping_add(0xc8);
                    let data = host
                        .allocate(heap, bytes, 0x17421)
                        .map_err(CollectError::Host)?;
                    let capacity = read(heap, vector.wrapping_add(8), 0x17426)?;
                    let old = read(heap, vector, 0x17429)?;
                    // SHL ECX,2 then SHR ECX,2 discards the high two bits.
                    for i in 0..(capacity.wrapping_mul(4) >> 2) {
                        let offset = i.wrapping_mul(4);
                        let word = read(heap, old.wrapping_add(offset), 0x17439)?;
                        write(heap, data.wrapping_add(offset), word, 0x17439)?;
                    }
                    let old = read(heap, vector, 0x17442)?;
                    host.release(heap, old, 0x17445)
                        .map_err(CollectError::Host)?;
                    let capacity = read(heap, vector.wrapping_add(8), 0x1744a)?;
                    write(heap, vector, data, 0x1745b)?;
                    write(
                        heap,
                        vector.wrapping_add(8),
                        capacity.wrapping_add(0x32),
                        0x1745d,
                    )?;
                }
                let count = read(heap, vector.wrapping_add(4), 0x17460)?;
                let data = read(heap, vector, 0x17463)?;
                write(
                    heap,
                    data.wrapping_add(count.wrapping_mul(4)),
                    scene,
                    0x17465,
                )?;
                let count = read(heap, vector.wrapping_add(4), 0x17468)?;
                write(heap, vector.wrapping_add(4), count.wrapping_add(1), 0x1746c)?;
            }
        }
    }
    let radius = read(heap, sphere.wrapping_add(0xc), 0x1746f)?;
    let mut children = None;
    let count = host
        .children(heap, scene, [sphere; 2], radius, &mut children, stack)
        .map_err(CollectError::Host)? as i32;
    if count > 0 {
        let children = children.ok_or(CollectError::MissingChildren { rva: 0x17488 })?;
        for i in 0..count as u32 {
            let child = read(heap, children.wrapping_add(i.wrapping_mul(4)), 0x17492)?;
            collect_17340(host, heap, world, child, sphere, mask, vector, stack)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
