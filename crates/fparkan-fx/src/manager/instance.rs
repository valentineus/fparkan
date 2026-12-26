//! Effect's in-place instance constructor.

use super::transforms::{read_word, store_stack, write_word, EffectArithmetic, TransformError};
use fparkan_x87::ngi32::driver::Heap;

/// The constructor's ECX and three stack arguments, plus the Effect image base.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InstanceConstruct {
    pub instance: u32,
    pub start_bits: u32,
    pub id: u32,
    pub manager: u32,
    pub image_base: u32,
}

fn byte(
    heap: &mut Heap,
    instance: u32,
    offset: u32,
    value: u8,
    rva: u32,
) -> Result<(), TransformError> {
    heap.try_store_u8(instance.wrapping_add(offset), value)
        .map_err(|address| TransformError::Write { rva, address })
}

// The image's identity basis at Effect.dll +0x24020 is initialized at startup.
const IDENTITY: [u32; 16] = [
    0x3f80_0000,
    0,
    0,
    0,
    0,
    0x3f80_0000,
    0,
    0,
    0,
    0,
    0x3f80_0000,
    0,
    0,
    0,
    0,
    0x3f80_0000,
];

/// Effect.dll RVA 0x7470. Construct an instance in the caller's storage.
/// The scene's current +0x2c virtual method runs after the owner is stored.
///
/// # Errors
/// Returns the first invalid operand or provider error. Earlier writes and
/// arithmetic effects remain visible to the caller.
pub fn construct_instance_7470(
    heap: &mut Heap,
    arguments: InstanceConstruct,
    arithmetic: &mut EffectArithmetic<'_>,
    scene_kind: impl FnOnce(
        &mut Heap,
        &mut EffectArithmetic<'_>,
        u32,
        u32,
    ) -> Result<u32, TransformError>,
) -> Result<u32, TransformError> {
    let InstanceConstruct {
        instance,
        start_bits,
        id,
        manager,
        image_base,
    } = arguments;
    write_word(heap, instance.wrapping_add(8), manager, 0x7479)?;
    let scene = read_word(heap, manager.wrapping_add(0x0c), 0x747c)?;
    let table = read_word(heap, scene, 0x747f)?;
    let method = read_word(heap, table.wrapping_add(0x2c), 0x7481)?;
    if method == 0 {
        return Err(TransformError::Call {
            rva: 0x7481,
            address: method,
        });
    }
    let kind = scene_kind(heap, arithmetic, scene, method)?;
    for (offset, value, rva) in [
        (0x10, id, 0x748c),
        (0x0c, kind, 0x7491),
        (0x24, start_bits, 0x7494),
        (0x20, start_bits, 0x7499),
        (0x18, 0, 0x74a1),
        (0x1c, 0, 0x74a4),
        (0x28, 0, 0x74a7),
        (0x2c, 0, 0x74aa),
        (0x30, 0, 0x74ad),
        (0x34, 0, 0x74b0),
        (0x40, 0x3f80_0000, 0x74b6),
        (0x3c, 0x3f80_0000, 0x74b9),
        (0x38, 0x3f80_0000, 0x74bc),
        (0x4c, 0, 0x74cb),
        (0x48, 0, 0x74ce),
        (0x44, 0, 0x74d1),
    ] {
        write_word(heap, instance.wrapping_add(offset), value, rva)?;
    }
    for (i, value) in IDENTITY.into_iter().enumerate() {
        write_word(
            heap,
            instance.wrapping_add(0x50 + i as u32 * 4),
            value,
            0x74d4,
        )?;
    }
    for (offset, value, rva) in [
        (0x94, 0, 0x74d6),
        (0x98, 0, 0x74dc),
        (0x9c, 0, 0x74e2),
        (0x90, image_base.wrapping_add(0x1e6fc), 0x74e8),
        (0xa0, 0x40, 0x7502),
    ] {
        write_word(heap, instance.wrapping_add(offset), value, rva)?;
    }
    for (i, value) in IDENTITY.into_iter().enumerate() {
        write_word(
            heap,
            instance.wrapping_add(0xa4 + i as u32 * 4),
            value,
            0x750c,
        )?;
    }
    for (offset, rva) in [
        (0x12c, 0x750e),
        (0x128, 0x7514),
        (0x124, 0x751a),
        (0x130, 0x7520),
        (0x13c, 0x7526),
        (0x138, 0x752c),
        (0x134, 0x7532),
        (0x140, 0x7538),
    ] {
        write_word(heap, instance.wrapping_add(offset), 0, rva)?;
    }
    for (offset, rva) in [
        (0x144, 0x753e),
        (0x145, 0x7544),
        (0x147, 0x754a),
        (0x148, 0x7550),
    ] {
        byte(heap, instance, offset, 0, rva)?;
    }
    byte(heap, instance, 0x146, 1, 0x7565)?;
    write_word(heap, instance, image_base.wrapping_add(0x1e6f8), 0x756c)?;
    let matrix = instance.wrapping_add(0xe4);
    for i in 0..16u32 {
        let value = read_word(heap, instance.wrapping_add(0x50 + i * 4), 0x7572)?;
        write_word(heap, matrix.wrapping_add(i * 4), value, 0x7572)?;
    }
    for (source, dest, read_rva, write_rva) in [
        (0x44, 0x0c, 0x7574, 0x7577),
        (0x48, 0x1c, 0x757a, 0x757d),
        (0x4c, 0x2c, 0x7580, 0x7583),
    ] {
        let value = read_word(heap, instance.wrapping_add(source), read_rva)?;
        write_word(heap, matrix.wrapping_add(dest), value, write_rva)?;
    }
    // The operand order differs from the general transform rebuild.
    for (dest, scale, matrix_first, fld, fmul, fstp) in [
        (0x00, 0x38, true, 0x7586, 0x7588, 0x758b),
        (0x10, 0x38, false, 0x758d, 0x7590, 0x7593),
        (0x20, 0x38, false, 0x7596, 0x7599, 0x759c),
        (0x04, 0x3c, false, 0x759f, 0x75a2, 0x75a5),
        (0x14, 0x3c, false, 0x75a8, 0x75ab, 0x75b0),
        (0x24, 0x3c, false, 0x75b3, 0x75b6, 0x75b9),
        (0x08, 0x40, false, 0x75bc, 0x75bf, 0x75c2),
        (0x18, 0x40, true, 0x75c5, 0x75c8, 0x75cb),
        (0x28, 0x40, true, 0x75ce, 0x75d1, 0x75d4),
    ] {
        let dst = matrix.wrapping_add(dest);
        let factor = instance.wrapping_add(scale);
        let (left, right) = if matrix_first {
            (dst, factor)
        } else {
            (factor, dst)
        };
        arithmetic.stack.fld_m32(read_word(heap, left, fld)?);
        arithmetic.stack.fmul_m32(read_word(heap, right, fmul)?);
        store_stack(heap, arithmetic.stack, dst, fstp)?;
    }
    Ok(instance)
}

#[cfg(test)]
mod tests;
