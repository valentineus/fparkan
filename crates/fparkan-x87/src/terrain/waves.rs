use crate::ngi32::{
    construct::FormatTable,
    driver::{Heap, SurfaceDesc},
    render::Globals,
    rows, texture,
    texture_object::{load_texture, LOCKABLE_VTABLE},
};
use crate::X87Stack;

// Ngi32.dll RVA 0x10b80, clean lockable texture page selection.
pub fn select_page(heap: &mut Heap, stack: &mut X87Stack, texture: u32, index: u32) -> u32 {
    let mut surface: rows::Surface = heap.blocks[&texture]
        .as_slice()
        .try_into()
        .expect("Ngi32.dll RVA 0x10b80: invalid lockable texture block");
    assert_eq!(
        surface[0], LOCKABLE_VTABLE,
        "Ngi32.dll RVA 0x10b80: unexpected texture vtable"
    );
    assert_eq!(surface[33] & 255, 0, "Ngi32.dll RVA 0x10b80: pending spans");
    let base = surface[9];
    let records = heap.blocks[&base].as_chunks::<8>().0;
    let eax = rows::select(
        &mut surface,
        &mut [],
        &mut [],
        stack,
        records,
        base,
        index,
        0,
    );
    heap.blocks
        .get_mut(&texture)
        .unwrap()
        .copy_from_slice(&surface);
    eax
}

// Terrain.dll RVA 0x320a0, lock the texture through Ngi32.dll 0x107b0.
fn lock_320a0<C>(
    heap: &mut Heap,
    globals: &mut Globals,
    stack: &mut X87Stack,
    this: u32,
    com: &mut C,
    lock: impl FnOnce(&mut C, &mut Heap, u32, u32, &mut SurfaceDesc, u32, u32) -> u32,
) -> u32 {
    let texture = heap.word(this.wrapping_add(4), 0x320a0);
    let mut surface: rows::Surface = heap.blocks[&texture]
        .as_slice()
        .try_into()
        .expect("Terrain.dll RVA 0x320a9: invalid lockable texture block");
    assert_eq!(
        surface[0], LOCKABLE_VTABLE,
        "Terrain.dll RVA 0x320a9: unexpected texture vtable"
    );
    assert_eq!(surface[33] & 255, 0, "Ngi32.dll RVA 0x107b0: pending spans");
    let base = surface[9];
    let records = heap.blocks[&base].as_chunks::<8>().0.to_vec();
    let eax = rows::lock(
        &mut surface,
        texture,
        &mut [],
        &mut [],
        stack,
        &records,
        base,
        &mut globals.hresult,
        |surface, rect, desc, flags, event| lock(com, heap, surface, rect, desc, flags, event),
    );
    heap.blocks
        .get_mut(&texture)
        .unwrap()
        .copy_from_slice(&surface);
    heap.set_word(this.wrapping_add(8), eax, 0x320a0);
    eax
}

// Terrain.dll RVA 0x2bf40, unlock the texture through Ngi32.dll 0x10b30.
fn unlock_2bf40<C>(
    heap: &mut Heap,
    globals: &mut Globals,
    stack: &mut X87Stack,
    this: u32,
    com: &mut C,
    unlock: impl FnOnce(&mut C, &mut Heap, u32, u32) -> u32,
) -> u32 {
    let texture = heap.word(this.wrapping_add(4), 0x2bf40);
    let mut surface: rows::Surface = heap.blocks[&texture]
        .as_slice()
        .try_into()
        .expect("Terrain.dll RVA 0x2bf40: invalid lockable texture block");
    assert_eq!(
        surface[0], LOCKABLE_VTABLE,
        "Terrain.dll RVA 0x2bf40: unexpected texture vtable"
    );
    assert_eq!(surface[33] & 255, 0, "Ngi32.dll RVA 0x10b30: pending spans");
    let eax = rows::unlock(
        &mut surface,
        &mut [],
        &mut [],
        stack,
        &mut globals.hresult,
        |surface, rect, _| unlock(com, heap, surface, rect),
    );
    heap.blocks
        .get_mut(&texture)
        .unwrap()
        .copy_from_slice(&surface);
    eax
}

// Terrain.dll RVA 0x2bf50, fill the signed Du/Dv texture.
#[allow(clippy::too_many_arguments)]
pub fn generate_2bf50<C>(
    heap: &mut Heap,
    globals: &mut Globals,
    formats: &FormatTable,
    stack: &mut X87Stack,
    this: u32,
    amplitude: u32,
    com: &mut C,
    lock: impl FnOnce(&mut C, &mut Heap, u32, u32, &mut SurfaceDesc, u32, u32) -> u32,
    unlock: impl FnOnce(&mut C, &mut Heap, u32, u32) -> u32,
) -> u32 {
    let tex = heap.word(this.wrapping_add(4), 0x2bf50);
    let obj = load_texture(heap, tex, 0x2bf50);
    assert_eq!(
        obj[0], LOCKABLE_VTABLE,
        "Terrain.dll RVA 0x2bf50: unexpected texture vtable"
    );
    let caps = if obj[0x3c / 4] != obj[0x40 / 4] {
        heap.word(globals.driver_ptr.wrapping_add(0x474), 0x10090)
    } else {
        0
    };
    let mut desc = [0; 6];
    texture::describe(&obj, caps, formats, &mut desc);
    assert!(
        matches!(
            heap.word(this, 0x2bf50),
            0x100650b0 | 0x100650bc | 0x10065408
        ),
        "Terrain.dll RVA 0x2bf50: unexpected lock vtable"
    );
    lock_320a0(heap, globals, stack, this, com, lock);
    let block = heap.word(this.wrapping_add(8), 0x2bf50);
    let mut edi = heap
        .word(block, 0x2bf50)
        .wrapping_add(heap.word(block.wrapping_add(4), 0x2bf50));
    let width = desc[0];
    let height = u64::from(desc[1]);
    let amplitude = u64::from(amplitude);
    let half = 0x3f000000_u32;
    let phase_factor = 0x402921fa00000000_u64; // Terrain.dll RVA 0x65268.
    for y in 0..desc[1] {
        if width != 0 {
            let y = u64::from(y);
            x87!(@stack stack; "fild qword ptr [{y}]"; y = in(reg) &raw const y);
            for x in 0..width {
                let address = edi.wrapping_add(x.wrapping_mul(2));
                let x = u64::from(x);
                let inputs = [
                    x,
                    u64::from(width),
                    u64::from(half),
                    height,
                    phase_factor,
                    amplitude,
                ];
                let mut u = 0_i64;
                x87!(@stack stack;
                    "fild qword ptr [{inputs}]",
                    "fidiv dword ptr [{inputs} + 8]",
                    "fsub dword ptr [{inputs} + 16]",
                    "fild qword ptr [{inputs} + 24]",
                    "fdivr st(0), st(2)",
                    "fsub dword ptr [{inputs} + 16]",
                    "faddp st(1), st(0)",
                    "fmul qword ptr [{inputs} + 32]",
                    "fild qword ptr [{inputs} + 40]",
                    "fld st(1)",
                    "fcos",
                    "fmul st(0), st(1)",
                    "fistp qword ptr [{u}]";
                    inputs = in(reg) inputs.as_ptr(),
                    u = in(reg) &raw mut u
                );
                heap.set_byte(address, u as u8, 0x2c005);
                let mut v = 0_i64;
                x87!(@stack stack;
                    "fxch st(1)",
                    "fsin",
                    "fmul st(0), st(1)",
                    "fistp qword ptr [{v}]";
                    v = in(reg) &raw mut v
                );
                heap.set_byte(address.wrapping_add(1), v as u8, 0x2c016);
                x87!(@stack stack; "fstp st(0)";);
            }
            x87!(@stack stack; "fstp st(0)";);
        }
        let block = heap.word(this.wrapping_add(8), 0x2bf50);
        edi = edi.wrapping_add(heap.word(block.wrapping_add(8), 0x2bf50));
    }
    assert!(
        matches!(
            heap.word(this, 0x2bf50),
            0x100650b0 | 0x100650bc | 0x10065408
        ),
        "Terrain.dll RVA 0x2bf50: unexpected unlock vtable"
    );
    unlock_2bf40(heap, globals, stack, this, com, unlock)
}

#[cfg(test)]
mod tests;
