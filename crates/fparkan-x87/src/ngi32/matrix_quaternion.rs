//! Ngi32.dll matrix-to-quaternion conversion.

use super::normal::rsqrt_24660_stack;
use crate::X87Stack;

const ONE: u32 = 0x3f80_0000;
const HALF: u32 = 0x3f00_0000;
const RVA: u32 = 0x14330;

fn read(memory: &[u8], address: u32) -> u32 {
    let start = address as usize;
    let bytes = memory
        .get(start..)
        .and_then(|tail| tail.get(..4))
        .unwrap_or_else(|| panic!("Ngi32.dll RVA {RVA:#x}: read outside memory at {address:#x}"));
    u32::from_le_bytes(bytes.try_into().unwrap())
}

fn write(memory: &mut [u8], address: u32, value: u32) {
    let start = address as usize;
    let bytes = memory
        .get_mut(start..)
        .and_then(|tail| tail.get_mut(..4))
        .unwrap_or_else(|| panic!("Ngi32.dll RVA {RVA:#x}: write outside memory at {address:#x}"));
    bytes.copy_from_slice(&value.to_le_bytes());
}

/// Ngi32.dll RVA 0x14330, ECX destination and EDX matrix source.
///
/// Both addresses refer to the same byte-addressed memory. Stores can overlap
/// the source. `scratch` is Ngi32 +0x3722c and `table` is +0x39df8.
pub fn matrix_quaternion_14330(
    memory: &mut [u8],
    ecx: u32,
    edx: u32,
    stack: &mut X87Stack,
    scratch: &mut u32,
    table: &[u32; 128],
) {
    let src = |index: u32| edx.wrapping_add(index.wrapping_mul(4));
    let dst = |index: u32| ecx.wrapping_add(index.wrapping_mul(4));

    stack.fld_m32(read(memory, src(5)));
    stack.fadd_m32(read(memory, src(0)));
    stack.fadd_m32(read(memory, src(10)));
    stack.fadd_m32(ONE);
    let trace = stack.fst_m32();
    if stack.fcomp_m32(ONE) & 0x4100 == 0 {
        rsqrt_24660_stack(stack, trace, scratch, table);
        stack.fmul_m32(HALF);
        stack.fld_m32(trace);
        stack.fmul_st0_st1();
        write(memory, dst(0), stack.fstp_m32());
        for (out, a, b) in [(1, 6, 9), (2, 8, 2), (3, 1, 4)] {
            stack.fld_m32(read(memory, src(a)));
            stack.fsub_m32(read(memory, src(b)));
            stack.fmul_st0_st1();
            write(memory, dst(out), stack.fstp_m32());
        }
        stack.fstp_st0();
        return;
    }

    stack.fld_m32(read(memory, src(5)));
    let mut i = u32::from(stack.fcomp_m32(read(memory, src(0))) & 0x4100 == 0);
    stack.fld_m32(read(memory, src(10)));
    if stack.fcomp_m32(read(memory, src(i * 5))) & 0x4100 == 0 {
        i = 2;
        let (j, k) = (0, 1);
        matrix_quaternion_diagonal(memory, ecx, edx, i, j, k, stack);
        return;
    }
    let j = i + 1;
    let k = if j < 2 { j + 1 } else { 0 };
    matrix_quaternion_diagonal(memory, ecx, edx, i, j, k, stack);
}

// Shared tail at Ngi32.dll RVA 0x143d7.
fn matrix_quaternion_diagonal(
    memory: &mut [u8],
    ecx: u32,
    edx: u32,
    i: u32,
    j: u32,
    k: u32,
    stack: &mut X87Stack,
) {
    let src = |index: u32| edx.wrapping_add(index.wrapping_mul(4));
    let dst = |index: u32| ecx.wrapping_add(index.wrapping_mul(4));
    stack.fld_m32(read(memory, src(i * 5)));
    stack.fsub_m32(read(memory, src(j * 5)));
    stack.fsub_m32(read(memory, src(k * 5)));
    stack.fadd_m32(ONE);
    stack.fsqrt();
    stack.fld_m32(HALF);
    stack.fmul_st0_st1();
    write(memory, dst(i + 1), stack.fstp_m32());
    stack.fdivr_m32(HALF);
    stack.fld_m32(read(memory, src(k + j * 4)));
    stack.fsub_m32(read(memory, src(j + k * 4)));
    stack.fmul_st0_st1();
    write(memory, dst(0), stack.fstp_m32());
    stack.fld_m32(read(memory, src(j + i * 4)));
    stack.fadd_m32(read(memory, src(i + j * 4)));
    stack.fmul_st0_st1();
    write(memory, dst(j + 1), stack.fstp_m32());
    stack.fld_m32(read(memory, src(k + i * 4)));
    stack.fadd_m32(read(memory, src(i + k * 4)));
    stack.fmul_st0_st1();
    write(memory, dst(k + 1), stack.fstp_m32());
    stack.fstp_st0();
}

/// Convert a disjoint matrix and quaternion while sharing the x87 and Ngi cells.
pub fn matrix_quaternion_words_14330(
    output: &mut [u32; 4],
    matrix: &[u32; 16],
    stack: &mut X87Stack,
    scratch: &mut u32,
    table: &[u32; 128],
) {
    let mut memory = [0u8; 80];
    for (word, bytes) in matrix.iter().zip(memory[16..].chunks_exact_mut(4)) {
        bytes.copy_from_slice(&word.to_le_bytes());
    }
    matrix_quaternion_14330(&mut memory, 0, 16, stack, scratch, table);
    for (word, bytes) in output.iter_mut().zip(memory[..16].chunks_exact(4)) {
        *word = u32::from_le_bytes(bytes.try_into().unwrap());
    }
}
