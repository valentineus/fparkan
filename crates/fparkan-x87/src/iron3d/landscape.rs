use crate::iron3d::get_i_game_5ba60;
use crate::ngi32::driver::Heap;

fn read_word(heap: &Heap, address: u32, rva: u32) -> u32 {
    assert!(
        address != 0 && heap.mapped(address),
        "iron3d.dll RVA {rva:#x}: access to unmapped read address {address:#x}"
    );
    heap.word(address, rva)
}

fn write_word(heap: &mut Heap, address: u32, value: u32, rva: u32) {
    assert!(
        address != 0 && heap.is_writable(address),
        "iron3d.dll RVA {rva:#x}: access to unmapped write address {address:#x}"
    );
    heap.set_word(address, value, rva);
}

/// iron3d.dll RVA 0x81ae0. Bind the scene's landscape interface to the area.
/// `query` receives the virtual target, scene, interface ID and the address of
/// the area's output field. `method` receives the virtual target, provider and
/// the two image addresses. Both callbacks may change the heap.
#[allow(clippy::too_many_arguments)]
pub fn bind_landscape_81ae0<C>(
    heap: &mut Heap,
    global_10a5f8: &u32,
    this: u32,
    resolved_302: u32,
    module_base: u32,
    ctx: &mut C,
    query: impl FnOnce(&mut C, &mut Heap, u32, u32, u32, u32) -> u32,
    method: impl FnOnce(&mut C, &mut Heap, u32, u32, u32, u32) -> u32,
) -> u32 {
    let game = get_i_game_5ba60(global_10a5f8);
    let state = read_word(heap, game.wrapping_add(0x1c), 0x81ae9);
    let scene = read_word(heap, state.wrapping_add(0xae0), 0x81aec);
    write_word(heap, this.wrapping_add(4), resolved_302, 0x81af6);
    let table = read_word(heap, scene, 0x81af9);
    let target = read_word(heap, table, 0x81b04);
    assert_ne!(target, 0, "iron3d.dll RVA 0x81b04: null virtual call");
    let eax = query(ctx, heap, target, scene, 0x13, this.wrapping_add(8));

    let provider = read_word(heap, this.wrapping_add(8), 0x81b06);
    if provider == 0 {
        return eax;
    }
    let table = read_word(heap, provider, 0x81b0c);
    let target = read_word(heap, table.wrapping_add(0x10), 0x81b19);
    assert_ne!(target, 0, "iron3d.dll RVA 0x81b19: null virtual call");
    let eax = method(
        ctx,
        heap,
        target,
        provider,
        module_base.wrapping_add(0x104208),
        module_base.wrapping_add(0x104214),
    );
    write_word(heap, this.wrapping_add(0xc), eax, 0x81b1c);
    eax
}

#[cfg(test)]
mod tests;
