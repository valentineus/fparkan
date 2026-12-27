//! Construction of a HallWay record in the cold array growth path.

use super::store_half;
use crate::ngi32::driver::Heap;

/// ArealMap.dll RVA 0xd710. Initialize the owned descriptor in a 0x38-byte record.
pub fn construct_record_d710(heap: &mut Heap, this: u32, image: u32) -> u32 {
    store_half(heap, this.wrapping_add(0x14), 0xfff0, 0xd714);
    store_half(heap, this.wrapping_add(0x16), 0xffff, 0xd71a);
    for (offset, value, site) in [
        (0x18, u32::MAX, 0xd720),
        (0x1c, 0, 0xd727),
        (0x20, 0, 0xd72a),
        (0x28, 0, 0xd72d),
        (0x2c, 0, 0xd730),
        (0x30, 0, 0xd733),
        (0x34, 0x10, 0xd736),
        (0x24, image.wrapping_add(0x392a8), 0xd73d),
    ] {
        if let Err(address) = heap.try_store_u32(this.wrapping_add(offset), value) {
            panic!(
                "ArealMap.dll RVA {site:#x}: write to unmapped or read-only address {address:#x}"
            );
        }
    }
    this
}

#[cfg(test)]
mod tests;
