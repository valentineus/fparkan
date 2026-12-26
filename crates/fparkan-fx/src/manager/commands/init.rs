//! Effect.dll's shared command initializer for the Op3 and Op9 commands.

use crate::manager::{
    resources::material::{get_material_6400, MaterialHost},
    transforms::{read_word, store_stack, write_word, EffectArithmetic, TransformError},
};
use fparkan_x87::{ngi32::driver::Heap, vector::subtract_vector_m32, X87Stack};

// Each copy writes the second group before the first group. The descriptor
// and command can overlap, so every source is read at its original point.
struct Track {
    start: u32,
    base: u32,
    reload: u32,
    first_read: [u32; 3],
    first_write: [u32; 3],
    second_read: [u32; 3],
    second_write: [u32; 3],
    subtract_write: [u32; 3],
}

const TRACKS: [Track; 3] = [
    Track {
        start: 0x28,
        base: 0x90,
        reload: 0x103de,
        first_read: [0x103ea, 0x103ee, 0x103f4],
        first_write: [0x103ec, 0x103f1, 0x103f7],
        second_read: [0x103fe, 0x10402, 0x10408],
        second_write: [0x10400, 0x10405, 0x1040b],
        subtract_write: [0x10417, 0x10421, 0x10427],
    },
    Track {
        start: 0x4c,
        base: 0xb4,
        reload: 0x1042a,
        first_read: [0x1043f, 0x10443, 0x10449],
        first_write: [0x10441, 0x10446, 0x1044c],
        second_read: [0x10453, 0x10457, 0x1045d],
        second_write: [0x10455, 0x1045a, 0x10460],
        subtract_write: [0x1046c, 0x10476, 0x1047c],
    },
    Track {
        start: 0x64,
        base: 0xd8,
        reload: 0x1047f,
        first_read: [0x10493, 0x10498, 0x1049e],
        first_write: [0x10496, 0x1049b, 0x104a1],
        second_read: [0x104a8, 0x104ac, 0x104b2],
        second_write: [0x104aa, 0x104af, 0x104b5],
        subtract_write: [0x104c1, 0x104cb, 0x104d1],
    },
];

// Effect.dll +0x1ed0. A failed read leaves the already executed x87 prefix
// live. The successful path uses the shared implementation of this function.
fn subtract_track(
    heap: &Heap,
    end: u32,
    start: u32,
    stack: &mut X87Stack,
) -> Result<[u32; 3], TransformError> {
    let mut left = [0; 3];
    let mut right = [0; 3];
    for i in (0..3).rev() {
        let read = |at, rva| read_word(heap, at, rva);
        let lhs = read(end.wrapping_add(i as u32 * 4), [0x1ee2, 0x1edc, 0x1ed0][i]);
        let rhs = match lhs {
            Ok(value) => {
                left[i] = value;
                read(
                    start.wrapping_add(i as u32 * 4),
                    [0x1ee4, 0x1edf, 0x1ed9][i],
                )
            }
            Err(error) => {
                for j in (i + 1..3).rev() {
                    stack.fld_m32(left[j]);
                    stack.fsub_m32(right[j]);
                }
                return Err(error);
            }
        };
        match rhs {
            Ok(value) => right[i] = value,
            Err(error) => {
                for j in (i + 1..3).rev() {
                    stack.fld_m32(left[j]);
                    stack.fsub_m32(right[j]);
                }
                stack.fld_m32(left[i]);
                return Err(error);
            }
        }
    }
    Ok(subtract_vector_m32(left, right, stack))
}

fn initialize_track(
    heap: &mut Heap,
    command: u32,
    descriptor: u32,
    track: &Track,
    stack: &mut X87Stack,
) -> Result<(), TransformError> {
    for i in 0..3 {
        let word = read_word(
            heap,
            descriptor.wrapping_add(track.start + i as u32 * 4),
            track.first_read[i],
        )?;
        write_word(
            heap,
            command.wrapping_add(track.base + 0x18 + i as u32 * 4),
            word,
            track.first_write[i],
        )?;
    }
    for i in 0..3 {
        let word = read_word(
            heap,
            descriptor.wrapping_add(track.start + i as u32 * 4),
            track.second_read[i],
        )?;
        write_word(
            heap,
            command.wrapping_add(track.base + i as u32 * 4),
            word,
            track.second_write[i],
        )?;
    }
    let start = descriptor.wrapping_add(track.start);
    let difference = subtract_track(heap, start.wrapping_add(0x0c), start, stack)?;
    for (i, word) in difference.into_iter().enumerate() {
        write_word(
            heap,
            command.wrapping_add(track.base + 0x0c + i as u32 * 4),
            word,
            track.subtract_write[i],
        )?;
    }
    Ok(())
}

fn length(
    heap: &Heap,
    descriptor: u32,
    start: u32,
    loads: [u32; 3],
    stack: &mut X87Stack,
) -> Result<u32, TransformError> {
    for (i, rva) in [2, 1, 0].into_iter().zip(loads) {
        stack.fld_m32(read_word(
            heap,
            descriptor.wrapping_add(start + i * 4),
            rva,
        )?);
    }
    stack.fld_st(0);
    stack.fmul_st0_st1();
    stack.fld_st(2);
    stack.fmul_st0_st3();
    stack.faddp_st1();
    stack.fld_st(3);
    stack.fmul_st0_st4();
    stack.faddp_st1();
    stack.fsqrt();
    stack.fstp_st3();
    stack.fstp_st0();
    stack.fstp_st0();
    Ok(stack.fstp_m32())
}

fn maximum(
    heap: &Heap,
    descriptor: u32,
    start: u32,
    loads: [u32; 3],
    compares: [u32; 2],
    stack: &mut X87Stack,
) -> Result<u32, TransformError> {
    stack.fld_m32(read_word(heap, descriptor.wrapping_add(start), loads[0])?);
    for i in 1..3 {
        let candidate = read_word(
            heap,
            descriptor.wrapping_add(start + i as u32 * 4),
            compares[i - 1],
        )?;
        if stack.fcom_m32(candidate) & 0x100 != 0 {
            stack.fstp_st0();
            stack.fld_m32(read_word(
                heap,
                descriptor.wrapping_add(start + i as u32 * 4),
                loads[i],
            )?);
        }
    }
    Ok(stack.fst_m32())
}

/// Effect.dll RVA 0x103b0. Initialize the shared Op3/Op9 command in place.
/// The instance argument is unused by this entry. The caller publishes the
/// initialized command to the instance after this function returns.
///
/// # Errors
/// Returns the first inaccessible operand or material callback error. Earlier
/// writes and arithmetic effects remain visible.
pub fn initialize_command_103b0(
    heap: &mut Heap,
    image: u32,
    command: u32,
    manager: u32,
    _instance: u32,
    arithmetic: &mut EffectArithmetic<'_>,
    host: &mut impl MaterialHost,
) -> Result<(), TransformError> {
    let descriptor = read_word(heap, command.wrapping_add(0x18), 0x103bb)?;
    let material = get_material_6400(
        heap,
        image,
        manager,
        descriptor.wrapping_add(0x88),
        arithmetic,
        host,
    )?;
    let descriptor = read_word(heap, command.wrapping_add(0x18), 0x103c9)?;
    let mode = read_word(heap, descriptor.wrapping_add(4), 0x103d2)?;
    write_word(heap, command.wrapping_add(0x3c), mode, 0x103d8)?;
    write_word(heap, command.wrapping_add(0x40), material, 0x103db)?;
    for track in &TRACKS {
        let descriptor = read_word(heap, command.wrapping_add(0x18), track.reload)?;
        initialize_track(heap, command, descriptor, track, arithmetic.stack)?;
    }
    let descriptor = read_word(heap, command.wrapping_add(0x18), 0x104d4)?;
    let start = read_word(heap, descriptor.wrapping_add(8), 0x104d7)?;
    arithmetic.stack.fld_m32(start);
    let status = arithmetic.stack.fcomp_m32(0);
    let start = if status & 0x100 != 0 {
        0
    } else {
        read_word(heap, descriptor.wrapping_add(8), 0x104ef)?
    };
    arithmetic.stack.fld_m32(start);
    arithmetic
        .stack
        .fld_m32(read_word(heap, descriptor.wrapping_add(0x0c), 0x104f2)?);
    let scalar = read_word(heap, descriptor.wrapping_add(0x10), 0x104f5)?;
    arithmetic.stack.fld_st(1);
    store_stack(heap, arithmetic.stack, command.wrapping_add(0x20), 0x10500)?;
    arithmetic.stack.fld_st(1);
    write_word(heap, command.wrapping_add(0x2c), scalar, 0x10505)?;
    store_stack(heap, arithmetic.stack, command.wrapping_add(0x28), 0x10508)?;
    arithmetic.stack.fsub_st0_st(1);
    store_stack(heap, arithmetic.stack, command.wrapping_add(0x24), 0x1050d)?;
    let descriptor = read_word(heap, command.wrapping_add(0x18), 0x10510)?;
    arithmetic.stack.fstp_st0();
    let end_length = length(
        heap,
        descriptor,
        0x70,
        [0x1051b, 0x10518, 0x10515],
        arithmetic.stack,
    )?;
    let start_length = length(
        heap,
        descriptor,
        0x64,
        [0x10540, 0x1053d, 0x1053a],
        arithmetic.stack,
    )?;
    let end_scale = maximum(
        heap,
        descriptor,
        0x34,
        [0x1055f, 0x1056e, 0x1057d],
        [0x10562, 0x10571],
        arithmetic.stack,
    )?;
    let start_scale = maximum(
        heap,
        descriptor,
        0x28,
        [0x10584, 0x10593, 0x105a2],
        [0x10587, 0x10596],
        arithmetic.stack,
    )?;
    arithmetic.stack.fld_m32(start_length);
    let length_status = arithmetic.stack.fcomp_m32(end_length);
    let chosen_length = if length_status & 0x4100 != 0 {
        end_length
    } else {
        start_length
    };
    let scale_status = arithmetic.stack.fcomp_st1();
    arithmetic.stack.fstp_st0();
    let chosen_scale = if scale_status & 0x4100 != 0 {
        end_scale
    } else {
        start_scale
    };
    arithmetic.stack.fld_m32(chosen_scale);
    arithmetic.stack.fadd_m32(chosen_length);
    store_stack(heap, arithmetic.stack, command.wrapping_add(0x14), 0x105d8)
}

#[cfg(test)]
mod tests;
