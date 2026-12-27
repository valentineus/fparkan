//! The landscape's frame reset and its Effect interface call.

use fparkan_x87::ngi32::driver::Heap;

/// A failed native operand or Effect dispatch. Earlier writes are retained.
#[derive(Debug, PartialEq, Eq)]
pub enum ResetError<E> {
    Read { rva: u32, address: u32 },
    Write { rva: u32, address: u32 },
    Call { rva: u32, address: u32 },
    Effect(E),
}

fn read_word<E>(heap: &Heap, address: u32, rva: u32) -> Result<u32, ResetError<E>> {
    let mut bytes = [0; 4];
    for (i, byte) in bytes.iter_mut().enumerate() {
        let at = address
            .checked_add(i as u32)
            .ok_or(ResetError::Read { rva, address: 0 })?;
        if at == 0 || !heap.mapped(at) {
            return Err(ResetError::Read { rva, address: at });
        }
        *byte = heap.byte(at, rva);
    }
    Ok(u32::from_le_bytes(bytes))
}

/// Terrain.dll RVA 0x13410. Clear the landscape's frame state and call the
/// current Effect manager's slot +0x48. The dispatcher receives the live
/// receiver and resolved method. A missing method is represented by None.
pub fn reset_13410<E>(
    heap: &mut Heap,
    receiver: u32,
    dispatch: impl FnOnce(&mut Heap, u32, u32) -> Option<Result<u32, E>>,
) -> Result<u32, ResetError<E>> {
    heap.try_store_u32(receiver.wrapping_add(0x7ae8), 0)
        .map_err(|address| ResetError::Write {
            rva: 0x13419,
            address,
        })?;
    let mut count = read_word(heap, receiver.wrapping_add(0x14c), 0x1341f)?;
    let mut index = 0u32;
    while (index as i32) < (count as i32) {
        heap.try_store_u8(receiver.wrapping_add(0x5420).wrapping_add(index), 0)
            .map_err(|address| ResetError::Write {
                rva: 0x13429,
                address,
            })?;
        count = read_word(heap, receiver.wrapping_add(0x14c), 0x13430)?;
        index = index.wrapping_add(1);
    }
    let effect = read_word(heap, receiver.wrapping_add(0x7ab0), 0x1343b)?;
    let table = read_word(heap, effect, 0x13442)?;
    let method = read_word(heap, table.wrapping_add(0x48), 0x13444)?;
    dispatch(heap, effect, method)
        .ok_or(ResetError::Call {
            rva: 0x13444,
            address: method,
        })?
        .map_err(ResetError::Effect)
}

/// Terrain.dll RVA 0x16640. Adjust the secondary interface's stack
/// argument before entering +0x13410.
pub fn reset_16640<E>(
    heap: &mut Heap,
    secondary: u32,
    dispatch: impl FnOnce(&mut Heap, u32, u32) -> Option<Result<u32, E>>,
) -> Result<u32, ResetError<E>> {
    reset_13410(heap, secondary.wrapping_sub(4), dispatch)
}

#[cfg(test)]
mod tests;
