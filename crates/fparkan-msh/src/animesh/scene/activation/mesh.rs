//! AniMesh's mesh activation row storage.

use super::super::{
    collision_ray::{scan_mesh_7e90, MeshScanHost, MeshScanVisitor},
    setter::SceneArithmetic,
};
use crate::MshError;

pub mod event;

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

/// AniMesh.dll RVA 0xbe00. Append one row and return its previous logical
/// length. Allocation failure still publishes the incremented length before
/// attempting the write through the old backing.
///
/// # Errors
/// Reports the first invalid native read or write. Prior writes and length
/// changes remain visible.
pub fn append_mesh_activation_row_be00(
    rows: &mut MeshActivationRows,
    row: MeshActivationRow,
    allocator: &mut impl MeshActivationAllocator,
) -> Result<u32, MeshActivationRowsError> {
    let index = rows.length;
    let length = index.wrapping_add(1);
    let capacity = (length & !1).wrapping_add(2);
    if capacity > rows.capacity {
        let bytes = capacity.wrapping_shl(4);
        if let Some(mut new) = allocator.allocate(bytes) {
            new.truncate((bytes >> 4) as usize);
            if (capacity.wrapping_sub(1) as i32) >= 0 {
                for i in 0..capacity {
                    *new.get_mut(i as usize)
                        .ok_or(MeshActivationRowsError::Write {
                            rva: 0xbe4f,
                            row: i,
                        })? = [0, u32::MAX, 0, 0];
                }
            }
            // REP MOVSD copies the wrapped byte length of the old prefix.
            for i in 0..(index.wrapping_shl(4) >> 4) {
                let source = rows
                    .backing
                    .as_ref()
                    .and_then(|old| old.get(i as usize))
                    .ok_or(MeshActivationRowsError::Read {
                        rva: 0xbe78,
                        row: i,
                    })?;
                *new.get_mut(i as usize)
                    .ok_or(MeshActivationRowsError::Write {
                        rva: 0xbe78,
                        row: i,
                    })? = *source;
            }
            if let Some(old) = rows.backing.take() {
                allocator.release(old);
            }
            rows.capacity = capacity;
            rows.backing = Some(new);
        }
    }
    rows.length = length;
    let target = index & 0x0fff_ffff;
    *rows
        .backing
        .as_mut()
        .and_then(|backing| backing.get_mut(target as usize))
        .ok_or(MeshActivationRowsError::Write {
            rva: 0xbeb9,
            row: target,
        })? = row;
    Ok(index)
}

/// AniMesh.dll RVA 0xbee0. Compare only the last two words of each row,
/// returning the first matching index or `u32::MAX`.
///
/// # Errors
/// Reports a missing row at the first native comparison that reads it.
pub fn find_mesh_activation_row_bee0(
    rows: &MeshActivationRows,
    key: &MeshActivationRow,
) -> Result<u32, MeshActivationRowsError> {
    let mut index = 0;
    while index < rows.length {
        let target = index & 0x0fff_ffff;
        let row = rows
            .backing
            .as_ref()
            .and_then(|backing| backing.get(target as usize))
            .ok_or(MeshActivationRowsError::Read {
                rva: 0xbefa,
                row: target,
            })?;
        if row[2] == key[2] && row[3] == key[3] {
            return Ok(index);
        }
        index = index.wrapping_add(1);
    }
    Ok(u32::MAX)
}

/// The live mesh used by 0xaf10. The scanner's visitor receives this same
/// owner, so its writes to the activation rows remain visible to the loop.
pub trait MeshActivationHost: MeshScanHost {
    fn activation_rows(&self) -> &MeshActivationRows;
    fn activation_rows_mut(&mut self) -> &mut MeshActivationRows;

    /// AniMesh.dll RVA 0x8b30, on this mesh and the shared arithmetic state.
    fn refresh_pose_8b30(&mut self, arithmetic: &mut SceneArithmetic<'_>) -> Result<(), MshError>;

    /// Read the current mask word used to initialize the scanner.
    fn activation_mask(&self) -> u32;

    /// Scene virtual slot +0x24. The GOG scene's 0x17d60 returns its raw +0x120
    /// word without changing the mesh or floating-point state.
    fn scene_word_24(&self, arithmetic: &mut SceneArithmetic<'_>) -> Result<u32, MshError>;
}

/// AniMesh.dll RVA 0xaf10. Clear the logical rows, refresh the pose, scan the
/// mesh, and publish the scene's current word into the first word of each row.
/// The scan's return value is ignored. The remaining three words are retained.
/// Returns the final logical row count in EAX.
///
/// # Errors
/// Propagates failures from the pose, scanner, scene and row storage after
/// preserving earlier effects.
pub fn refresh_mesh_activation_af10<H: MeshActivationHost>(
    host: &mut H,
    visitor: &mut impl MeshScanVisitor<H>,
    allocator: &mut impl MeshActivationAllocator,
    arithmetic: &mut SceneArithmetic<'_>,
) -> Result<u32, MshError> {
    let row_error = |error| MshError::InvalidGeometry(format!("AniMesh.dll RVA 0xaf10: {error:?}"));
    resize_mesh_activation_rows_bd50(host.activation_rows_mut(), 0, allocator)
        .map_err(row_error)?;
    host.refresh_pose_8b30(arithmetic)?;
    let masks = [host.activation_mask(), 4, 0, 0, 8, 0, 0, 0];
    scan_mesh_7e90(host, visitor, &masks, arithmetic)?;
    let mut index = 0u32;
    while index < host.activation_rows().length {
        let value = host.scene_word_24(arithmetic)?;
        let target = index & 0x0fff_ffff;
        let row = host
            .activation_rows_mut()
            .backing
            .as_mut()
            .and_then(|backing| backing.get_mut(target as usize))
            .ok_or(MeshActivationRowsError::Write {
                rva: 0xb01e,
                row: target,
            })
            .map_err(row_error)?;
        row[0] = value;
        index = index.wrapping_add(1);
    }
    Ok(host.activation_rows().length)
}

#[cfg(test)]
mod tests;
