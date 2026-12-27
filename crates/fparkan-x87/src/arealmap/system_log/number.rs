//! The ArealMap diagnostic stream's integer insertion.

use super::{read_dword, SystemStringFormatter};
use crate::arealmap::arrays::player_rows::{throw, PlayerRowCall};
use crate::ngi32::driver::Heap;
use crate::X87Stack;

/// ArealMap.dll RVA 0x2da30. The argument points to a caller's integer.
pub fn write_number_2da30(
    heap: &mut Heap,
    stack: &mut X87Stack,
    stream: u32,
    value_address: u32,
    call: PlayerRowCall,
    host: &mut impl SystemStringFormatter,
) -> Result<u32, [u32; 6]> {
    let value = read_dword(heap, value_address, 0x2da3d);
    let file = read_dword(heap, stream.wrapping_add(4), 0x2da3f);
    let result = host.format_2ec3f(
        heap,
        stack,
        file,
        call.image.wrapping_add(0x3ff20),
        value,
        0x2da49,
    );
    if result < 0 && read_dword(heap, stream.wrapping_add(8), 0x2da55) != 0 {
        return Err(throw(heap, call, 7, 0x3ff30));
    }
    Ok(stream)
}

#[cfg(test)]
mod tests;
