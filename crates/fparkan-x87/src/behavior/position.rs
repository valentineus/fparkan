//! Behavior's position query through the owner's scene provider.

use super::log::{log_stream_45590, log_text_45100, LogError, LogHost};
use crate::{ngi32::driver::Heap, X87Stack};

fn read_dword(heap: &Heap, address: u32, site: u32) -> u32 {
    u32::from_le_bytes(std::array::from_fn(|i| {
        heap.byte(address.wrapping_add(i as u32), site)
    }))
}

fn write_dword(heap: &mut Heap, address: u32, value: u32, site: u32) {
    if let Err(address) = heap.try_store_u32(address, value) {
        panic!("Behavior.dll RVA {site:#x}: write to unmapped address {address:#x}");
    }
}

/// Behavior.dll RVA 0x14f90. The provider writes the scene pointer into the
/// original stack word, initially containing `owner`. The output may alias
/// the scene, so each float is loaded and stored before the next is read.
pub fn position_14f90<H: LogHost>(
    heap: &mut Heap,
    stack: &mut X87Stack,
    owner: u32,
    output: u32,
    image: u32,
    host: &mut H,
    query: impl FnOnce(
        &mut Heap,
        &mut X87Stack,
        &mut H,
        u32,
        u32,
        u32,
        &mut u32,
    ) -> Result<(), LogError>,
) -> Result<u32, LogError> {
    let scene_owner = read_dword(heap, owner.wrapping_add(0x20), 0x14f91);
    let provider = read_dword(heap, scene_owner.wrapping_add(0x5c), 0x14f9b);
    let table = read_dword(heap, provider, 0x14f9f);
    let method = read_dword(heap, table.wrapping_add(0x20), 0x14fa1);
    let mut scene = owner;
    query(heap, stack, host, provider, method, 2, &mut scene)?;

    if scene == 0 {
        let logger = log_stream_45590(heap, stack, image.wrapping_add(0x67010), 0, image, host)?;
        log_text_45100(
            heap,
            stack,
            logger,
            image.wrapping_add(0x5f178),
            image,
            host,
        )?;
        write_dword(heap, output, 0, 0x14fc7);
        write_dword(heap, output.wrapping_add(4), 0, 0x14fcd);
        write_dword(heap, output.wrapping_add(8), 0, 0x14fd4);
    } else {
        stack.fld_m32(read_dword(heap, scene.wrapping_add(0xc), 0x14fdf));
        let value = stack.fstp_m32();
        write_dword(heap, output, value, 0x14fe6);
        stack.fld_m32(read_dword(heap, scene.wrapping_add(0x1c), 0x14fe8));
        let value = stack.fstp_m32();
        write_dword(heap, output.wrapping_add(4), value, 0x14feb);
        stack.fld_m32(read_dword(heap, scene.wrapping_add(0x2c), 0x14fee));
        let value = stack.fstp_m32();
        write_dword(heap, output.wrapping_add(8), value, 0x14ff1);
    }
    Ok(output)
}

#[cfg(test)]
mod tests;
