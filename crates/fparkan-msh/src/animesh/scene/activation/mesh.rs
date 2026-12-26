//! AniMesh's mesh activation row storage.

pub type MeshActivationRow = [u32; 4];

/// The three mutable fields of the container at mesh +0x1d4. The native
/// vtable word at +0 is outside this representation and is never accessed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MeshActivationRows {
    /// All accessible rows, including the unused capacity.
    pub backing: Option<Vec<MeshActivationRow>>,
    /// Native logical row count at +8.
    pub length: u32,
    /// Native capacity at +0xc.
    pub capacity: u32,
}

/// The native allocator supplies the initial bytes of each allocation.
/// Returning None models a null allocation. Release receives the old backing
/// after copying and before the container publishes its new pointer.
pub trait MeshActivationAllocator {
    fn allocate(&mut self, bytes: u32) -> Option<Vec<MeshActivationRow>>;
    fn release(&mut self, rows: Vec<MeshActivationRow>);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeshActivationRowsError {
    /// The initialization store at the indicated native RVA has no backing.
    Write { rva: u32, row: u32 },
    /// The old logical prefix has no readable row at the copy instruction.
    Read { rva: u32, row: u32 },
}

/// AniMesh.dll RVA 0xbd50. Resize the logical row count, growing the backing
/// only when the rounded capacity exceeds the stored unsigned capacity.
/// A null allocation still publishes the requested logical count.
///
/// # Errors
/// An invalid backing is reported at the first native read or write that
/// would access it. The old container remains unchanged on that fault.
pub fn resize_mesh_activation_rows_bd50(
    rows: &mut MeshActivationRows,
    requested: u32,
    allocator: &mut impl MeshActivationAllocator,
) -> Result<(), MeshActivationRowsError> {
    let capacity = (requested & !1).wrapping_add(2);
    if capacity > rows.capacity {
        let bytes = capacity.wrapping_shl(4);
        if let Some(mut new) = allocator.allocate(bytes) {
            // SHL can wrap. Only the requested byte range belongs to this
            // allocation, even if the provider supplied a longer vector.
            new.truncate((bytes >> 4) as usize);
            if (capacity.wrapping_sub(1) as i32) >= 0 {
                for index in 0..capacity {
                    let row =
                        new.get_mut(index as usize)
                            .ok_or(MeshActivationRowsError::Write {
                                rva: 0xbd96,
                                row: index,
                            })?;
                    *row = [0, u32::MAX, 0, 0];
                }
            }
            // REP MOVSD uses the low 28 bits of the logical count after SHL.
            let copy_rows = rows.length.wrapping_shl(4) >> 4;
            for index in 0..copy_rows {
                let source = rows
                    .backing
                    .as_ref()
                    .and_then(|old| old.get(index as usize))
                    .ok_or(MeshActivationRowsError::Read {
                        rva: 0xbdbf,
                        row: index,
                    })?;
                let destination =
                    new.get_mut(index as usize)
                        .ok_or(MeshActivationRowsError::Write {
                            rva: 0xbdbf,
                            row: index,
                        })?;
                *destination = *source;
            }
            if let Some(old) = rows.backing.take() {
                allocator.release(old);
            }
            rows.capacity = capacity;
            rows.backing = Some(new);
        }
    }
    rows.length = requested;
    Ok(())
}

#[cfg(test)]
mod tests;
