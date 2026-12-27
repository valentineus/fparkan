//! The ArealMap diagnostic stream's string insertion.

use super::read_dword;
use crate::arealmap::arrays::player_rows::{throw, PlayerRowCall};
use crate::ngi32::driver::Heap;
use crate::X87Stack;

/// The CRT formatter owns the FILE and its effects. Its signed result is
/// returned unchanged, including errors. The format belongs to the image.
pub trait SystemStringFormatter {
    fn format_2ec3f(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        file: u32,
        format: u32,
        text: u32,
        site: u32,
    ) -> i32;
}

/// ArealMap.dll RVA 0x2db60. On a negative formatter result, the stream's
/// exception flag is read after the call. A nonzero flag throws MException 7.
pub fn write_string_2db60(
    heap: &mut Heap,
    stack: &mut X87Stack,
    stream: u32,
    text: u32,
    call: PlayerRowCall,
    host: &mut impl SystemStringFormatter,
) -> Result<u32, [u32; 6]> {
    let file = read_dword(heap, stream.wrapping_add(4), 0x2db6e);
    let result = host.format_2ec3f(
        heap,
        stack,
        file,
        call.image.wrapping_add(0x3ff2c),
        text,
        0x2db77,
    );
    if result < 0 && read_dword(heap, stream.wrapping_add(8), 0x2db83) != 0 {
        return Err(throw(heap, call, 7, 0x3ff68));
    }
    Ok(stream)
}

#[cfg(test)]
mod tests;
