//! AniMesh node list and shared lookup result.

use crate::animesh::slot_address;
use crate::MshError;
use fparkan_x87::{ngi32::driver::Heap, X87Stack};

fn half(heap: &Heap, address: u32, site: u32) -> u16 {
    u16::from_le_bytes([
        heap.byte(address, site),
        heap.byte(address.wrapping_add(1), site),
    ])
}

fn unaligned_word(heap: &Heap, address: u32, site: u32) -> u32 {
    u32::from_le_bytes(std::array::from_fn(|i| {
        heap.byte(address.wrapping_add(i as u32), site)
    }))
}

/// AniMesh.dll 0x12530. Return the payload after the selected nonempty
/// header, or zero. A nonempty entry has its length plus one bytes of payload.
pub fn node_payload_12530(heap: &Heap, node: u32) -> u32 {
    let owner = heap.word(node.wrapping_add(0x12c), 0x12530);
    let count = heap.word(node.wrapping_add(8), 0x12536);
    let mut entry = heap.word(owner.wrapping_add(0x20), 0x1253b);
    let mut remaining = count;
    while remaining != 0 {
        let header = unaligned_word(heap, entry, 0x12542);
        remaining = remaining.wrapping_sub(1);
        let payload = if header == 0 {
            0
        } else {
            header.wrapping_add(1)
        };
        entry = entry.wrapping_add(4).wrapping_add(payload);
    }
    if unaligned_word(heap, entry, 0x12554) == 0 {
        0
    } else {
        entry.wrapping_add(4)
    }
}

// The existing 0x124d0 implementation returns an offset from its slot base.
fn node_slot_124d0(heap: &Heap, node: u32, state: i32) -> Result<u32, MshError> {
    let owner = heap.word(node.wrapping_add(0x12c), 0x124d2);
    let stream = heap.word(owner, 0x124d8);
    if stream == 0 {
        return Ok(0);
    }
    let current = if state == -1 {
        heap.word(node.wrapping_add(0x1c), 0x124e7) as i32
    } else {
        state
    };
    let index = heap.word(node.wrapping_add(8), 0x124ea);
    // A base of one distinguishes slot zero from the 0xffff sentinel.
    let offset = slot_address(
        Some(heap.bytes(stream, 0x12500)),
        1,
        index,
        current,
        0,
        state,
    )?;
    if offset == 0 {
        return Ok(0);
    }
    let base = heap.word(owner.wrapping_add(8), 0x1250b);
    Ok(base.wrapping_add(offset.wrapping_sub(1)))
}

/// AniMesh.dll 0x5b40. Return the shared result address, or zero for an
/// out-of-range node. The refresh callback implements 0x8b30 for mode bit 3.
///
/// # Errors
/// Propagates an invalid 0x124d0 slot or a failed pose refresh.
pub fn node_lookup_5b40(
    heap: &mut Heap,
    stack: &mut X87Stack,
    mesh: u32,
    pair: u32,
    mode: u32,
    image: u32,
    refresh: impl FnOnce(&mut Heap, &mut X87Stack, u32) -> Result<(), MshError>,
) -> Result<u32, MshError> {
    let index = heap.word(pair.wrapping_add(4), 0x5b40);
    if heap.word(mesh.wrapping_add(0x1ac), 0x5b46) <= index {
        return Ok(0);
    }
    let node = heap
        .word(mesh.wrapping_add(0x1a8), 0x5b5e)
        .wrapping_add(index.wrapping_mul(0x130));
    let sample = node_slot_124d0(heap, node, -1)?;
    let result = image.wrapping_add(0x25bc8);
    for (offset, destination, read, write) in [
        (0x14, 0, 0x5b72, 0x5b75),
        (0x114, 4, 0x5b7b, 0x5b81),
        (0x1c, 8, 0x5b87, 0x5b8a),
    ] {
        let value = heap.word(node.wrapping_add(offset), read);
        heap.set_word(result.wrapping_add(destination), value, write);
    }
    let ordinal = heap.word(node.wrapping_add(8), 0x5b90);
    let owner = heap.word(node.wrapping_add(0x12c), 0x5b93);
    let stream = heap.word(owner, 0x5b9c);
    let word = half(heap, stream.wrapping_add(ordinal.wrapping_mul(38)), 0x5ba3);
    heap.set_word(result.wrapping_add(0xc), u32::from(word), 0x5ba7);
    let value = heap.word(node, 0x5bad);
    heap.set_word(result.wrapping_add(0x10), value, 0x5bb3);
    let value = heap.word(node.wrapping_add(0x18), 0x5bb9);
    heap.set_word(result.wrapping_add(0x14), value, 0x5bbf);

    if mode & 4 != 0 {
        if sample == 0 {
            heap.set_word(result.wrapping_add(0x1c), 0, 0x5bfd);
            heap.set_word(result.wrapping_add(0x20), 0, 0x5c07);
        } else {
            stack.fld_m32(heap.word(sample.wrapping_add(0x30), 0x5bcb));
            stack.fmul_m32(heap.word(mesh.wrapping_add(0x158), 0x5bce));
            stack.fmul_m32(heap.word(mesh.wrapping_add(0x15c), 0x5bd4));
            heap.set_word(result.wrapping_add(0x1c), stack.fstp_m32(), 0x5bda);
            stack.fld_m32(heap.word(mesh.wrapping_add(0x160), 0x5be0));
            stack.fmul_m32(heap.word(sample.wrapping_add(0x34), 0x5be6));
            stack.fmul_m32(heap.word(mesh.wrapping_add(0x158), 0x5be9));
            stack.fmul_m32(heap.word(mesh.wrapping_add(0x15c), 0x5bef));
            heap.set_word(result.wrapping_add(0x20), stack.fstp_m32(), 0x5bf5);
        }
        let counter = result.wrapping_add(0x18);
        heap.set_word(counter, 0, 0x5c13);
        loop {
            let state = heap.word(counter, 0x5c18);
            if node_slot_124d0(heap, node, state as i32)? == 0 {
                break;
            }
            let next = heap.word(counter, 0x5c26).wrapping_add(1);
            heap.set_word(counter, next, 0x5c2f);
            if next >= 3 {
                break;
            }
        }
    }
    if mode & 8 != 0 {
        refresh(heap, stack, mesh)?;
        heap.set_word(result.wrapping_add(0x24), node.wrapping_add(0xa0), 0x5c4e);
        heap.set_word(result.wrapping_add(0x28), node.wrapping_add(0x60), 0x5c53);
        heap.set_word(result.wrapping_add(0x2c), node.wrapping_add(0x20), 0x5c59);
    }
    if mode & 0x10 != 0 {
        let payload = node_payload_12530(heap, node);
        heap.set_word(result.wrapping_add(0x30), payload, 0x5c6b);
    }
    Ok(result)
}

#[cfg(test)]
mod tests;
