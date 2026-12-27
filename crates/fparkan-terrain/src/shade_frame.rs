use fparkan_x87::{ngi32::driver::Heap, X87Stack};

pub mod end_mesh;
pub mod globals;
pub mod lod;
pub mod start_mesh;

// Terrain.dll RVA 0x28270. Previous frame's water visibility in AL.
pub fn water_visible_28270(heap: &Heap, this: u32, eax: u32) -> u32 {
    (eax & 0xffff_ff00) | u32::from(heap.byte(this.wrapping_add(0x1670), 0x28270))
}

// Terrain.dll RVA 0x281f0. Shadow page constructor.
pub fn construct_page_281f0(heap: &mut Heap, this: u32) -> u32 {
    heap.set_word(this, 0, 0x281f4);
    heap.set_word(this.wrapping_add(4), 0, 0x281f6);
    heap.set_word(this.wrapping_add(0x48), 0, 0x281f9);
    this
}

// Terrain.dll RVA 0x31ea0. Increment the age of every shadow page.
pub fn age_pages_31ea0(heap: &mut Heap, this: u32, edx: u32) -> (u32, u32, u32) {
    if heap.word(this.wrapping_add(0x15f8), 0x31ea0) == 0
        && heap.word(this.wrapping_add(0x15fc), 0x31eaa) == 0
    {
        return (0, this, edx);
    }

    heap.set_word(this.wrapping_add(0xd38), 0, 0x31eb4);
    let mut eax = this.wrapping_add(0xd40);
    let mut ecx = 28;
    let mut edx;
    loop {
        edx = heap.word(eax, 0x31ec9);
        eax = eax.wrapping_add(0x4c);
        edx = edx.wrapping_add(1);
        ecx -= 1;
        heap.set_word(eax.wrapping_sub(0x4c), edx, 0x31ed0);
        if ecx == 0 {
            return (eax, ecx, edx);
        }
    }
}

// Terrain.dll RVA 0x2a6f0. Apply the shader descriptor and CShade settings.
pub fn apply_settings_2a6f0(
    stack: &mut X87Stack,
    heap: &mut Heap,
    this: u32,
    globals: &[u32; 36],
    desc: &mut [u32; 12],
    temp: &mut [u32; 12],
) -> (u32, u32) {
    desc[0] = 0x100647e4;
    if globals[2] != 0 {
        desc[2] |= 4;
    } else {
        desc[2] &= !4;
    }
    if globals[1] != 0 {
        desc[2] |= 8;
    } else {
        desc[2] &= !8;
    }
    let shader = heap.word(this.wrapping_add(0xbd0), 0x2a745);
    desc[1] = 0x180;
    let vtable = heap.word(shader, 0x2a75d);
    assert_eq!(
        vtable, 0x1006527c,
        "Terrain.dll RVA 0x2a75d: shader vtable {vtable:#010x}"
    );
    crate::shader::apply_2f490(stack, heap, shader, desc, temp);

    for (offset, index, rva) in [
        (0xcc0, 4, 0x2a766),
        (0xcc4, 3, 0x2a772),
        (0xcc8, 25, 0x2a77d),
        (0x15f8, 9, 0x2a789),
        (0x15fc, 15, 0x2a795),
        (0x1644, 8, 0x2a7a0),
        (0x1648, 7, 0x2a7ac),
        (0x1650, 11, 0x2a7b8),
        (0x1654, 10, 0x2a7c3),
        (0x164c, 14, 0x2a7cf),
        (0x1658, 17, 0x2a7db),
        (0x165c, 16, 0x2a7e6),
        (0x1660, 27, 0x2a7f2),
        (0x1664, 28, 0x2a7fe),
        (0x1668, 26, 0x2a809),
        (0x166c, 30, 0x2a815),
    ] {
        heap.set_word(this.wrapping_add(offset), globals[index], rva);
    }
    (globals[26], globals[28])
}

// Terrain.dll RVA 0x2a6b0..0x2a6dc. Finish page processing using the old settings.
pub fn finish_pages_2a6b0(heap: &mut Heap, this: u32, edx: u32) -> (u32, u32, u32) {
    let counter = heap.word(this.wrapping_add(0xbd4), 0x2a6b7);
    heap.set_word(this.wrapping_add(0xbd4), counter.wrapping_add(1), 0x2a6be);
    let visible = heap.byte(this.wrapping_add(0x1671), 0x2a6c4);
    heap.set_byte(this.wrapping_add(0x1670), visible, 0x2a6ca);
    heap.set_byte(this.wrapping_add(0x1671), 0, 0x2a6d0);
    age_pages_31ea0(heap, this, edx)
}

// Terrain.dll RVA 0x2a6b0. Finish the frame, age pages using the old settings,
// then apply the current global settings.
pub fn finish_2a6b0(
    stack: &mut X87Stack,
    heap: &mut Heap,
    this: u32,
    globals: &[u32; 36],
    desc: &mut [u32; 12],
    temp: &mut [u32; 12],
    edx: u32,
) -> (u32, u32) {
    finish_pages_2a6b0(heap, this, edx);
    apply_settings_2a6f0(stack, heap, this, globals, desc, temp)
}

#[cfg(test)]
mod tests;
