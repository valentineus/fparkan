//! Control.dll +0x32600 and +0x1f290, through collision object construction.

use crate::ngi32::driver::Heap;

/// An access that would fault at the indicated native instruction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CollisionCreationFault {
    pub rva: u32,
    pub address: u32,
    /// True for a write access, false for a read access.
    pub write: bool,
}

fn store(
    heap: &mut Heap,
    base: u32,
    offset: u32,
    value: u32,
    rva: u32,
) -> Result<(), CollisionCreationFault> {
    heap.try_store_u32(base.wrapping_add(offset), value)
        .map_err(|address| CollisionCreationFault {
            rva,
            address,
            write: true,
        })
}

fn load(heap: &Heap, address: u32, rva: u32) -> Result<u32, CollisionCreationFault> {
    let mut bytes = [0; 4];
    for (i, byte) in bytes.iter_mut().enumerate() {
        let at = address
            .checked_add(i as u32)
            .ok_or(CollisionCreationFault {
                rva,
                address: 0,
                write: false,
            })?;
        if !heap.mapped(at) {
            return Err(CollisionCreationFault {
                rva,
                address: at,
                write: false,
            });
        }
        *byte = heap.byte(at, rva);
    }
    Ok(u32::from_le_bytes(bytes))
}

/// Control.dll RVA 0x1f290. The allocator receives each size and call RVA.
/// Pointer words and child blocks stay in the same heap as the object.
///
/// # Errors
/// Returns the first native access fault, retaining all earlier writes.
pub fn construct_collision_1f290(
    heap: &mut Heap,
    this: u32,
    scene: u32,
    kind: u32,
    image: u32,
    allocate: &mut impl FnMut(&mut Heap, u32, u32) -> u32,
) -> Result<u32, CollisionCreationFault> {
    let table = |rva| image.wrapping_add(rva);
    // The untouched word at +0x2c retains its allocation contents.
    for (offset, value, rva) in [
        (0x04, table(0x3b678), 0x1f29e),
        (0x08, scene, 0x1f2a5),
        (0x0c, 0, 0x1f2a8),
        (0x10, 0, 0x1f2ab),
        (0x14, 0, 0x1f2ae),
        (0x18, 0, 0x1f2b1),
        (0x1c, 0, 0x1f2b4),
        (0x20, kind, 0x1f2b7),
        (0x24, 0, 0x1f2ba),
        (0x28, 0, 0x1f2bd),
        (0x30, 0, 0x1f2c0),
        (0x34, 0, 0x1f2c3),
        (0x40, 0, 0x1f2c6),
        (0x3c, 0, 0x1f2c9),
        (0x38, 0, 0x1f2cc),
        (0x4c, 0, 0x1f2cf),
        (0x48, 0, 0x1f2d2),
        (0x44, 0, 0x1f2d5),
        (0x50, 0xbf80_0000, 0x1f2d8),
        (0x54, 0, 0x1f2df),
        (0x58, 0, 0x1f2e2),
        (0x5c, 0, 0x1f2e5),
        (0x60, 0, 0x1f2e8),
    ] {
        store(heap, this, offset, value, rva)?;
    }
    let initial_kind = load(heap, this.wrapping_add(0x20), 0x1f2eb)?;
    for (offset, value, rva) in [
        (0x64, 0, 0x1f2f1),
        (0x00, table(0x3c2fc), 0x1f2f4),
        (0x04, table(0x3c2f4), 0x1f2fa),
    ] {
        store(heap, this, offset, value, rva)?;
    }
    if matches!(initial_kind, 3 | 4) {
        let child = allocate(heap, 0x1c, 0x1f30a);
        if child != 0 {
            for (offset, value, rva) in [
                (8, 0, 0x1f316),
                (4, 0, 0x1f319),
                (0, 0, 0x1f31c),
                (0x14, 0, 0x1f31e),
                (0x10, 0, 0x1f321),
                (0x0c, 0, 0x1f324),
                (0x18, 0xbf80_0000, 0x1f327),
            ] {
                store(heap, child, offset, value, rva)?;
            }
        }
        store(heap, this, 0x54, child, 0x1f332)?;
    }
    if !matches!(load(heap, this.wrapping_add(0x20), 0x1f335)?, 4 | 9) {
        return Ok(this);
    }
    let holder = allocate(heap, 0x10, 0x1f348);
    if holder != 0 {
        for (offset, rva) in [(0, 0x1f354), (4, 0x1f356), (8, 0x1f359), (12, 0x1f35c)] {
            store(heap, holder, offset, 0, rva)?;
        }
    }
    store(heap, this, 0x64, holder, 0x1f363)?;
    if load(heap, this.wrapping_add(0x20), 0x1f366)? == 4 {
        let child = allocate(heap, 0x0c, 0x1f370);
        if child != 0 {
            for (offset, rva) in [(8, 0x1f37c), (4, 0x1f37f), (0, 0x1f382)] {
                store(heap, child, offset, 0, rva)?;
            }
        }
        let holder = load(
            heap,
            this.wrapping_add(0x64),
            if child == 0 { 0x1f391 } else { 0x1f384 },
        )?;
        store(
            heap,
            holder,
            4,
            child,
            if child == 0 { 0x1f397 } else { 0x1f388 },
        )?;
        return Ok(this);
    }
    let child = allocate(heap, 0x30, 0x1f3a2);
    if child != 0 {
        for (offset, source, read_rva, write_rva) in [
            (0, 0x46c18, 0x1f3ae, 0x1f3b4),
            (4, 0x46c1c, 0x1f3b6, 0x1f3bc),
            (8, 0x46c20, 0x1f3bf, 0x1f3c5),
            (12, 0x46c24, 0x1f3c8, 0x1f3ce),
            (16, 0x46c28, 0x1f3d1, 0x1f3d7),
        ] {
            let value = load(heap, image.wrapping_add(source), read_rva)?;
            store(heap, child, offset, value, write_rva)?;
        }
        for (offset, value, rva) in [
            (0x14, 0x7f7f_ffff, 0x1f3da),
            (0x20, 0, 0x1f3e1),
            (0x1c, 0, 0x1f3e4),
            (0x18, 0, 0x1f3e7),
        ] {
            store(heap, child, offset, value, rva)?;
        }
        for (offset, source, read_rva, write_rva) in [
            (0x24, 0x46d08, 0x1f3ea, 0x1f3f3),
            (0x28, 0x46d0c, 0x1f3f6, 0x1f3fc),
            (0x2c, 0x46d10, 0x1f3ff, 0x1f405),
        ] {
            let value = load(heap, image.wrapping_add(source), read_rva)?;
            store(heap, child, offset, value, write_rva)?;
        }
    }
    let holder = load(heap, this.wrapping_add(0x64), 0x1f40c)?;
    store(heap, holder, 8, child, 0x1f411)?;
    let child = allocate(heap, 0x10, 0x1f414);
    if child != 0 {
        for (offset, value, rva) in [
            (4, 0, 0x1f420),
            (8, 0, 0x1f423),
            (12, 0, 0x1f426),
            (0, table(0x3c2f0), 0x1f429),
        ] {
            store(heap, child, offset, value, rva)?;
        }
    }
    let holder = load(
        heap,
        this.wrapping_add(0x64),
        if child == 0 { 0x1f43c } else { 0x1f42f },
    )?;
    store(
        heap,
        holder,
        12,
        child,
        if child == 0 { 0x1f441 } else { 0x1f433 },
    )?;
    Ok(this)
}

/// Control.dll RVA 0x32600, CreateCollObject. Returns the secondary interface.
///
/// # Errors
/// Propagates a constructor access fault after the allocation and earlier writes.
pub fn create_coll_object_32600(
    heap: &mut Heap,
    scene: u32,
    kind: u32,
    image: u32,
    allocate: &mut impl FnMut(&mut Heap, u32, u32) -> u32,
) -> Result<u32, CollisionCreationFault> {
    let object = allocate(heap, 0x68, 0x32602);
    if object == 0 {
        return Ok(0);
    }
    let result = construct_collision_1f290(heap, object, scene, kind, image, allocate)?;
    Ok(if result == 0 {
        0
    } else {
        result.wrapping_add(4)
    })
}

#[cfg(test)]
mod tests;
