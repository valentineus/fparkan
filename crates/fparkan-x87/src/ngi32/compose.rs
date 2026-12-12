/// Ngi32.dll RVA 0x1d980. ECX is aligned, EDX and the floor may be unaligned.
pub fn add_floor(memory: &mut [u8], dst: u32, left: u32, right: u32, mxcsr: &mut u32) -> u32 {
    assert_eq!(dst & 15, 0, "Ngi32.dll RVA 0x1d980: unaligned destination");
    assert!(matches!(*mxcsr & !0x3f, 0x1f80 | 0x9f80));
    // All three reads precede the store, including for overlapping operands.
    // The backing slice itself need not have the original allocation's alignment.
    #[repr(align(16))]
    struct Aligned([u8; 16]);
    let mut sum = Aligned(memory[dst as usize..][..16].try_into().unwrap());
    let addend = &memory[left as usize..][..16];
    let floor = &memory[right as usize..][..16];
    x87!(
        "ldmxcsr dword ptr [{csr}]",
        "movups xmm0, [{addend}]",
        "addps xmm0, [{sum}]",
        "movups xmm2, [{floor}]",
        "maxps xmm0, xmm2",
        "movaps [{sum}], xmm0",
        "stmxcsr dword ptr [{csr}]";
        sum = in(reg) sum.0.as_mut_ptr(), addend = in(reg) addend.as_ptr(),
        floor = in(reg) floor.as_ptr(), csr = in(reg) mxcsr,
        out("xmm0") _, out("xmm2") _
    );
    memory[dst as usize..][..16].copy_from_slice(&sum.0);
    right
}

// Ngi32.dll RVA 0x1d9a0
pub fn compose(memory: &mut [u8], dst: u32, left: u32, right: u32, mxcsr: &mut u32) -> u32 {
    if (dst | left | right) & 15 == 0 {
        return compose_aligned(memory, dst, left, right, mxcsr);
    }
    compose_rows(memory, dst, left, right, mxcsr, 0x1d9a0)
}

// Ngi32.dll RVA 0x1dac0
pub fn compose_aligned(memory: &mut [u8], dst: u32, left: u32, right: u32, mxcsr: &mut u32) -> u32 {
    assert_eq!(
        (dst | left | right) & 15,
        0,
        "Ngi32.dll RVA 0x1dac0: unaligned matrix address"
    );
    compose_rows(memory, dst, left, right, mxcsr, 0x1dac0)
}

fn compose_rows(
    memory: &mut [u8],
    dst: u32,
    left: u32,
    right: u32,
    mxcsr: &mut u32,
    rva: u32,
) -> u32 {
    // Stores can overlap either input. The right matrix is already in registers
    // when the first row is stored, while subsequent left rows load from memory.
    let right_bytes = memory
        .get(right as usize..)
        .and_then(|matrix| matrix.get(..64))
        .unwrap_or_else(|| panic!("Ngi32.dll RVA {rva:#x}: right matrix read outside memory"));
    let right_words = read_words(right_bytes);
    for offset in [0, 16, 32, 48] {
        let left_row = memory
            .get(left as usize..)
            .and_then(|matrix| matrix.get(offset..offset + 16))
            .unwrap_or_else(|| {
                panic!("Ngi32.dll RVA {rva:#x}: left matrix row read outside memory")
            });
        let row = crate::compose_row(&read_words(left_row), &right_words, mxcsr);
        let dst_row = memory
            .get_mut(dst as usize..)
            .and_then(|matrix| matrix.get_mut(offset..offset + 16))
            .unwrap_or_else(|| panic!("Ngi32.dll RVA {rva:#x}: matrix row write outside memory"));
        write_words(dst_row, &row);
    }
    right
}

// Matrix storage for the call from Ngi32.dll RVA 0x10820.
pub fn product(left: &[f32; 16], right: &[f32; 16], mxcsr: &mut u32) -> [f32; 16] {
    let left_offset = 64 + (left.as_ptr() as usize & 15);
    let right_offset = 144 + (right.as_ptr() as usize & 15);
    let mut memory = [0; 224];
    write_words(
        &mut memory[left_offset..left_offset + 64],
        &left.map(f32::to_bits),
    );
    write_words(
        &mut memory[right_offset..right_offset + 64],
        &right.map(f32::to_bits),
    );
    compose(
        &mut memory,
        0,
        left_offset as u32,
        right_offset as u32,
        mxcsr,
    );
    read_words::<16>(&memory[..64]).map(f32::from_bits)
}

fn read_words<const N: usize>(bytes: &[u8]) -> [u32; N] {
    let (words, _) = bytes.as_chunks::<4>();
    std::array::from_fn(|i| u32::from_le_bytes(words[i]))
}

fn write_words(bytes: &mut [u8], words: &[u32]) {
    let (slots, _) = bytes.as_chunks_mut::<4>();
    for (slot, word) in slots.iter_mut().zip(words) {
        *slot = word.to_le_bytes();
    }
}
