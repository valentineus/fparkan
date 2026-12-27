use crate::arealmap::arrays::player_rows::PlayerRowMemory;
use crate::ngi32::driver::Heap;
use fparkan_binary::crt::eh_vector_destructor_iterator;

use super::destructor::destroy_string_061d0;

/// ArealMap.dll RVA 0x3510. Destroy one string or a cookie-prefixed vector.
/// Bit 1 selects the vector and bit 0 releases the corresponding allocation.
pub fn delete_strings_03510(
    heap: &mut Heap,
    this: u32,
    flags: u32,
    image: u32,
    host: &mut impl PlayerRowMemory,
) -> u32 {
    if flags & 2 != 0 {
        let count = heap.word(this.wrapping_sub(4), 0x351e);
        let base = this.wrapping_sub(4);
        let mut state = (heap, host);
        eh_vector_destructor_iterator(this, 12, count, &mut state, |(heap, host), row| {
            destroy_string_061d0(heap, row, image, *host);
        });
        if flags & 1 != 0 {
            state.1.delete(state.0, base, 0x3538);
        }
        base
    } else {
        let data = heap.word(this.wrapping_add(8), 0x3548);
        heap.set_word(this, image.wrapping_add(0x39be8), 0x354f);
        if data != 0 {
            host.delete(heap, data, 0x3558);
        }
        heap.set_word(this.wrapping_add(8), 0, 0x3563);
        heap.set_word(this.wrapping_add(4), 0, 0x3566);
        if flags & 1 != 0 {
            host.delete(heap, this, 0x356c);
        }
        this
    }
}

#[cfg(test)]
mod tests;
