use crate::{ngi32::driver::Heap, X87Stack};

pub mod children;
pub mod events;
pub mod ray;

// Terrain.dll RVA 0xfe80.
pub fn height_fe80(stack: &mut X87Stack, heap: &Heap, this: u32) {
    let height = heap.word(this.wrapping_add(0x7ba8), 0xfe80);
    x87!(@stack stack; "fld dword ptr [{height}]";
        height = in(reg) &raw const height
    );
}

// Terrain.dll RVA 0x4eff0 @0x4f038; iron3d.dll RVA 0xa1d00 @0xa1e66.
pub fn store_height_4f038(stack: &mut X87Stack) -> u32 {
    let mut stored = 0_u32;
    x87!(@stack stack; "fstp dword ptr [{stored}]";
        stored = in(reg) &raw mut stored
    );
    stored
}

// Terrain.dll RVA 0x4eff0 @0x4f051..0x4f05b.
pub fn compare_height_4f051(stack: &mut X87Stack, stored: u32) -> u16 {
    let negative_one = 0xbf800000_u32; // Terrain.dll RVA 0x666e4.
    x87!(@stack stack;
        "fld dword ptr [{stored}]",
        "fcomp dword ptr [{negative_one}]";
        stored = in(reg) &raw const stored,
        negative_one = in(reg) &raw const negative_one
    );
    stack.status
}

#[cfg(test)]
mod live_events;
