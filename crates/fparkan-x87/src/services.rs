use crate::X87Stack;

/// services.dll RVA 0x13e40. __allmul, EDX:EAX.
pub fn allmul(left: u64, right: u64) -> u64 {
    let a = left as u32;
    let b = right as u32;
    let ah = (left >> 32) as u32;
    let bh = (right >> 32) as u32;
    if ah | bh == 0 {
        return u64::from(a) * u64::from(b);
    }
    let cross = ah.wrapping_mul(b).wrapping_add(a.wrapping_mul(bh));
    let product = u64::from(a) * u64::from(b);
    let high = ((product >> 32) as u32).wrapping_add(cross);
    (u64::from(high) << 32) | u64::from(product as u32)
}

/// services.dll RVA 0x4610 in the usual 0x007f mode.
pub fn set_dimensions<'a>(
    stack: &mut X87Stack,
    record: &'a mut [u32; 6],
    width: i32,
    height: i32,
    flags: u32,
) -> &'a mut [u32; 6] {
    set_dimensions_cw(stack, 0x007f, record, width, height, flags)
}

/// services.dll RVA 0x4610 and the inline sequence in 0x1040 @0x1236..0x127d.
/// The returned pointer aliases the input record.
pub fn set_dimensions_cw<'a>(
    stack: &mut X87Stack,
    mut control: u16,
    record: &'a mut [u32; 6],
    width: i32,
    height: i32,
    flags: u32,
) -> &'a mut [u32; 6] {
    assert!(
        matches!(control, 0x007f | 0x027f),
        "services.dll RVA 0x4610: unsupported x87 control word {control:#06x}"
    );
    stack.fild_m32(width);
    stack.fild_m32(height);
    stack.fld_st(1);
    record[0] = width as u32;
    stack.fdiv_st0_st1_cw(&mut control);
    record[1] = height as u32;
    record[2] = flags;
    record[3] = stack.fstp_m32();
    stack.fxch(1);
    stack.fmul_m32_cw(0x3acc_cccd, &mut control);
    record[4] = stack.fstp_m32();
    stack.fmul_m32_cw(0x3b08_8889, &mut control);
    record[5] = stack.fstp_m32();
    record
}

/// services.dll RVA 0x20f0. Copy the six words in address order.
pub fn copy_dimensions_20f0(
    stack: &mut X87Stack,
    mem: &mut [u32],
    dst: usize,
    src: usize,
) -> usize {
    for i in 0..3 {
        mem[dst + i] = mem[src + i];
    }
    for i in 3..6 {
        stack.fld_m32(mem[src + i]);
        mem[dst + i] = stack.fstp_m32();
    }
    dst
}

/// services.dll RVA 0x4a80. IDisplay slot +0x10.
pub fn scale_x_4a80(stack: &mut X87Stack, mode: &[u32; 6]) {
    stack.fld_m32(mode[4]);
}

/// services.dll RVA 0x4a90. IDisplay slot +0x14.
pub fn scale_y_4a90(stack: &mut X87Stack, mode: &[u32; 6]) {
    stack.fld_m32(mode[5]);
}

/// services.dll RVA 0x4ab0. IDisplay slot +0x1c.
pub fn width_4ab0(mode: &[u32; 6]) -> u32 {
    mode[0]
}

/// services.dll RVA 0x4ac0. IDisplay slot +0x20.
pub fn height_4ac0(mode: &[u32; 6]) -> u32 {
    mode[1]
}

/// services.dll RVA 0x4ad0. IDisplay slot +0x24.
pub fn bpp_4ad0(mode: &[u32; 6]) -> u32 {
    mode[2]
}

#[cfg(test)]
mod mode_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_copy_dimensions_vectors() {
        // Destination word index, status word, then all 20 words after copy.
        let vectors = r"0 0003 ff812345 7f800001 80000000 ffc12345 80000001 7fc00001 ff812345 7f800001 80000000 ff812345 80000001 7f800001 4120000c 4120000d 4120000e 4120000f 41200010 41200011 41200012 41200013
1 0003 41200000 ff812345 7f800001 80000000 ffc12345 80000001 7fc00001 7f800001 80000000 ff812345 80000001 7f800001 4120000c 4120000d 4120000e 4120000f 41200010 41200011 41200012 41200013
2 0003 41200000 41200001 ff812345 7f800001 80000000 ffc12345 80000001 7fc00001 80000000 ff812345 80000001 7f800001 4120000c 4120000d 4120000e 4120000f 41200010 41200011 41200012 41200013
3 0003 41200000 41200001 41200002 ff812345 7f800001 80000000 ffc12345 80000001 7fc00001 ff812345 80000001 7f800001 4120000c 4120000d 4120000e 4120000f 41200010 41200011 41200012 41200013
4 0003 41200000 41200001 41200002 41200003 ff812345 7f800001 80000000 ffc12345 80000001 7fc00001 80000001 7f800001 4120000c 4120000d 4120000e 4120000f 41200010 41200011 41200012 41200013
5 0003 41200000 41200001 41200002 41200003 41200004 ff812345 7f800001 80000000 ffc12345 80000001 7fc00001 7f800001 4120000c 4120000d 4120000e 4120000f 41200010 41200011 41200012 41200013
6 0003 41200000 41200001 41200002 41200003 41200004 41200005 ff812345 7f800001 80000000 ffc12345 80000001 7fc00001 4120000c 4120000d 4120000e 4120000f 41200010 41200011 41200012 41200013
7 0001 41200000 41200001 41200002 41200003 41200004 41200005 ff812345 ff812345 ff812345 ff812345 ffc12345 ffc12345 ffc12345 4120000d 4120000e 4120000f 41200010 41200011 41200012 41200013
8 0001 41200000 41200001 41200002 41200003 41200004 41200005 ff812345 7f800001 ff812345 7f800001 ff812345 7fc00001 ffc12345 7fc00001 4120000e 4120000f 41200010 41200011 41200012 41200013
9 0001 41200000 41200001 41200002 41200003 41200004 41200005 ff812345 7f800001 80000000 ff812345 7f800001 80000000 ffc12345 7fc00001 80000000 4120000f 41200010 41200011 41200012 41200013
a 0001 41200000 41200001 41200002 41200003 41200004 41200005 ff812345 7f800001 80000000 ff812345 ff812345 7f800001 80000000 ffc12345 ffc12345 7fc00001 41200010 41200011 41200012 41200013
b 0003 41200000 41200001 41200002 41200003 41200004 41200005 ff812345 7f800001 80000000 ff812345 80000001 ff812345 7f800001 80000000 ffc12345 80000001 ffc12345 41200011 41200012 41200013
c 0003 41200000 41200001 41200002 41200003 41200004 41200005 ff812345 7f800001 80000000 ff812345 80000001 7f800001 ff812345 7f800001 80000000 ffc12345 80000001 7fc00001 41200012 41200013";
        for row in vectors.lines() {
            let words: Vec<u32> = row
                .split_whitespace()
                .map(|word| u32::from_str_radix(word, 16).unwrap())
                .collect();
            let mut mem: [u32; 20] = std::array::from_fn(|i| 0x41200000 + i as u32);
            mem[6..12].copy_from_slice(&[
                0xff812345, 0x7f800001, 0x80000000, 0xff812345, 0x80000001, 0x7f800001,
            ]);
            let mut stack = X87Stack::EMPTY;
            let dst = words[0] as usize;
            assert_eq!(
                copy_dimensions_20f0(&mut stack, &mut mem, dst, 6),
                dst,
                "{row}"
            );
            assert_eq!(mem, words[2..], "{row}");
            assert_eq!(u32::from(stack.status), words[1], "{row}");
            assert_eq!(stack.tags, 0xffff, "{row}");
        }
    }

    #[test]
    fn copy_dimensions_writes_selected_mode() {
        let mut stack = X87Stack::EMPTY;
        let mut mode = [0; 6];
        set_dimensions(&mut stack, &mut mode, 800, 600, 32);
        let mut mem = [0x55555555; 12];
        mem[6..].copy_from_slice(&mode);
        stack = X87Stack::EMPTY;
        assert_eq!(copy_dimensions_20f0(&mut stack, &mut mem, 0, 6), 0);
        assert_eq!(mem[..6], mode);
        assert_eq!(mem[6..], mode);
        assert_eq!(stack.status, 0);
        assert_eq!(stack.tags, 0xffff);
    }
}
