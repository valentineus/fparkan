//! HallWay position and item description queries.

use crate::ngi32::{driver::Heap, point::transform_23fc0};
use crate::X87Stack;

/// Loaded image bases and the incoming ECX register at the call boundary.
#[derive(Clone, Copy)]
pub struct PositionCall {
    pub areal_image: u32,
    pub ngi_image: u32,
    pub ecx: u32,
}

/// Indirect calls made by the two HallWay position methods.
pub trait PositionHost {
    fn query(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        receiver: u32,
        method: u32,
        iid: u32,
        out: &mut u32,
    ) -> u32;
    fn matrix(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        receiver: u32,
        method: u32,
        joint: u32,
        selector: u32,
        out: &mut u32,
    ) -> u32;
    fn position(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        receiver: u32,
        method: u32,
        index: u32,
        out: u32,
        ecx: u32,
    ) -> u32;
    fn identity(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        receiver: u32,
        method: u32,
    ) -> u32;
    fn lookup(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        receiver: u32,
        method: u32,
        pair: [u32; 2],
        mode: u32,
    ) -> u32;
    fn transform(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        method: u32,
        matrix: u32,
        point: u32,
    );
}

fn slot(heap: &Heap, receiver: u32, offset: u32, site: u32) -> u32 {
    let table = heap.word(receiver, site);
    heap.word(table.wrapping_add(offset), site)
}

// Ngi32.dll 0x23fc0 uses a contiguous matrix and an in-place point. The
// matrix returned by AniMesh 0x5320 is a 16-word node matrix or the image's
// identity matrix. The game passes an 11-word caller buffer to 0xa6c0, whose
// first three words are the point. Preserve overlap with the matrix.
fn transform_point(heap: &mut Heap, stack: &mut X87Stack, matrix: u32, point: u32) {
    let matrix_end = u64::from(matrix) + 48;
    let point_end = u64::from(point) + 12;
    let overlap = u64::from(matrix) < point_end && u64::from(point) < matrix_end;
    let (m, p) = if overlap && matrix <= point {
        (0, (point - matrix) as usize)
    } else if overlap {
        ((matrix - point) as usize, 0)
    } else {
        (0, 48)
    };
    let mut memory = [0; 60];
    memory[m..m + 48].copy_from_slice(&heap.bytes(matrix, 0x23fc0)[..48]);
    memory[p..p + 12].copy_from_slice(&heap.bytes(point, 0x23fc0)[..12]);
    transform_23fc0(&mut memory, m as u32, p as u32, stack);
    heap.bytes_mut(point, 0x23ff6)[..12].copy_from_slice(&memory[p..p + 12]);
}

/// ArealMap.dll 0xa760. Query the scene matrix and transform the item's XYZ.
pub fn position_a760(
    heap: &mut Heap,
    stack: &mut X87Stack,
    this: u32,
    index: u32,
    out: u32,
    call: PositionCall,
    host: &mut impl PositionHost,
) -> u32 {
    let scene = heap.word(this.wrapping_add(8), 0xa76a);
    let query = slot(heap, scene, 0, 0xa775);
    // The QI output aliases the saved stack argument, initially this.
    let mut provider = this;
    if host.query(heap, stack, scene, query, 0xb, &mut provider) == 0 {
        return 0;
    }

    let row = heap
        .word(this.wrapping_add(0x28), 0xa77f)
        .wrapping_add(index.wrapping_mul(0x5c));
    let matrix_method = slot(heap, provider, 0x10, 0xa79f);
    let joint = heap.word(row.wrapping_add(0x14), 0xa798);
    // PUSH ECX reserves the matrix output slot before the QI call.
    let mut matrix = call.ecx;
    let _ = host.matrix(heap, stack, provider, matrix_method, joint, 2, &mut matrix);
    for (offset, read, write) in [
        (4, 0xa7a9, 0xa7ad),
        (8, 0xa7af, 0xa7b2),
        (12, 0xa7b5, 0xa7b8),
    ] {
        let value = heap.word(row.wrapping_add(offset), read);
        heap.set_word(out.wrapping_add(offset - 4), value, write);
    }
    let fast = heap.word(call.areal_image.wrapping_add(0x390e8), 0xa7bb);
    let transform = heap.word(fast.wrapping_add(0x18), 0xa7c4);
    if transform == call.ngi_image.wrapping_add(0x23fc0) {
        transform_point(heap, stack, matrix, out);
    } else {
        host.transform(heap, stack, transform, matrix, out);
    }
    1
}

/// ArealMap.dll 0xa6c0. Write eleven DWORDs, including the lookup flag.
pub fn describe_a6c0(
    heap: &mut Heap,
    stack: &mut X87Stack,
    this: u32,
    index: u32,
    out: u32,
    call: PositionCall,
    host: &mut impl PositionHost,
) -> u32 {
    let position = slot(heap, this, 0x14, 0xa6d7);
    if position == call.areal_image.wrapping_add(0xa760) {
        let _ = position_a760(heap, stack, this, index, out, call, host);
    } else {
        let _ = host.position(heap, stack, this, position, index, out, call.ecx);
    }

    let row = heap
        .word(this.wrapping_add(0x28), 0xa6da)
        .wrapping_add(index.wrapping_mul(0x5c));
    let value = heap.word(row.wrapping_add(0x10), 0xa6e5);
    heap.set_word(out.wrapping_add(0xc), value, 0xa6ec);
    let count = heap.word(row.wrapping_add(0x1c), 0xa6ef);
    let joint = heap.word(row.wrapping_add(0x14), 0xa6f2);
    heap.set_word(out.wrapping_add(0x10), joint, 0xa6f7);
    heap.set_word(out.wrapping_add(0x14), count, 0xa6fc);
    let links = if (count as i32) > 0 {
        heap.word(row.wrapping_add(0x24), 0xa705)
    } else {
        0
    };
    let field_50 = heap.word(row.wrapping_add(0x50), 0xa708);
    let field_4c = heap.word(row.wrapping_add(0x4c), 0xa70b);
    heap.set_word(out.wrapping_add(0x18), links, 0xa70e);
    let field_58 = heap.word(row.wrapping_add(0x58), 0xa711);
    heap.set_word(out.wrapping_add(0x20), field_50, 0xa714);
    let identity = heap.word(this.wrapping_add(0x10), 0xa717);
    heap.set_word(out.wrapping_add(0x1c), field_58, 0xa71a);
    heap.set_word(out.wrapping_add(0x24), field_4c, 0xa71d);

    let id_method = slot(heap, identity, 0x24, 0xa722);
    let id = host.identity(heap, stack, identity, id_method);
    let joint = heap.word(row.wrapping_add(0x14), 0xa725);
    let lookup = heap.word(this.wrapping_add(0x14), 0xa728);
    let method = slot(heap, lookup, 0x74, 0xa73b);
    let result = host.lookup(heap, stack, lookup, method, [id, joint], 0);
    assert_ne!(result, 0, "ArealMap.dll RVA 0xa73e: null lookup result");
    let found = heap.word(result.wrapping_add(8), 0xa73e) != 0;
    heap.set_word(out.wrapping_add(0x28), u32::from(found), 0xa748);
    1
}

#[cfg(test)]
mod tests;
