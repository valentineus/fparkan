use crate::X87Stack;

pub type SceneNode = [u32; 0x130 / 4];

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
mod tests;
