use crate::ngi32::driver::Heap;
use crate::X87Stack;

pub type SceneNode = [u32; 0x130 / 4];

/// Terrain.dll RVA 0x54980, delete scene children from the end of the list.
pub fn delete_children_54980(
    heap: &mut Heap,
    scene: u32,
    mut eax: u32,
    mut delete_game_object: impl FnMut(&mut Heap, u32, u32) -> u32,
) -> u32 {
    let mut index = heap.word(scene.wrapping_add(0x14), 0x54984).wrapping_sub(1);
    while (index as i32) >= 0 {
        let list = heap.word(scene.wrapping_add(0x10), 0x5498a);
        let address = list.wrapping_add(index.wrapping_mul(4));
        assert!(
            heap.mapped(address),
            "Terrain.dll RVA 0x5498f: access to unmapped address {address:#x}"
        );
        let child = heap.word(address, 0x5498f);
        eax = delete_game_object(heap, child, 1);
        index = index.wrapping_sub(1);
    }
    eax
}

/// Terrain.dll RVA 0x548b0, scene node base constructor.
pub fn construct_548b0(
    node: &mut SceneNode,
    this: u32,
    args: [u32; 2],
    stack: &mut X87Stack,
    allocate: impl FnOnce(u32) -> u32,
) -> u32 {
    node[0] = 0x100655dc;
    node[0x10 / 4] = allocate(0x28);
    node[0x18 / 4] = 10;
    node[0x14 / 4] = 0;
    node[0x04 / 4] = args[0];
    node[0] = 0x10066834;
    node[0x08 / 4] = 0;
    node[0x0c / 4] = u32::MAX;
    node[0x128 / 4] = 0;
    node[0x11c / 4] = 0;
    for row in 0..4 {
        for col in 0..4 {
            let i = 4 * row + col;
            stack.fld_m32(if row == col { 0x3f800000 } else { 0 });
            node[0x9c / 4 + i] = stack.fst_m32();
            node[0xdc / 4 + i] = stack.fst_m32();
            node[0x1c / 4 + i] = stack.fst_m32();
            node[0x5c / 4 + i] = stack.fstp_m32();
        }
    }
    this
}

/// Terrain.dll RVA 0x54960, scene node base destructor.
pub fn destroy_54960(node: &mut SceneNode, eax: u32, mut delete: impl FnMut(u32) -> u32) -> u32 {
    node[0] = 0x10066834;
    let list = node[0x10 / 4];
    if list != 0 {
        delete(list)
    } else {
        eax
    }
}

/// Terrain.dll RVA 0x54940, scalar deleting destructor.
pub fn delete_54940(
    node: &mut SceneNode,
    this: u32,
    flags: u32,
    mut delete: impl FnMut(u32) -> u32,
) -> u32 {
    destroy_54960(node, this, &mut delete);
    if flags & 1 != 0 {
        delete(this);
    }
    this
}

#[cfg(test)]
mod children_tests;
#[cfg(test)]
mod tests;
