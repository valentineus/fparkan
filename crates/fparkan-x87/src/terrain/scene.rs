use crate::ngi32::driver::Heap;
use crate::X87Stack;

pub mod children;
pub mod links;

pub type SceneNode = [u32; 0x130 / 4];

/// Terrain.dll RVA 0x54a50, scene slot +0xc.
pub fn parent_54a50(node: &SceneNode) -> u32 {
    node[0x8 / 4]
}

/// Terrain.dll RVA 0x549f0, scene slot +0x8.
pub fn set_parent_549f0(
    node: &mut SceneNode,
    mut eax: u32,
    parent: u32,
    joint: u32,
    query: impl FnOnce(u32, u32, &mut u32) -> u32,
    report: impl FnOnce(u32) -> u32,
) -> u32 {
    node[0x8 / 4] = parent;
    if parent != 0 {
        eax = query(parent, 0xb, &mut node[0x12c / 4]);
        node[0x128 / 4] = eax;
    } else {
        node[0x128 / 4] = 0;
    }
    if joint != u32::MAX {
        eax = node[0x128 / 4];
        if eax == 0 {
            eax = report(0x6e770);
        }
    }
    node[0xc / 4] = joint;
    eax
}

/// Address-space access for the scene child-list query.
pub trait SceneChildrenMemory {
    type Error;

    fn read_word(&self, address: u32, rva: u32) -> Result<u32, Self::Error>;
    fn write_word(
        &mut self,
        address: u32,
        value: u32,
        module: &str,
        rva: u32,
    ) -> Result<(), Self::Error>;
}

impl SceneChildrenMemory for Heap {
    type Error = std::convert::Infallible;

    fn read_word(&self, address: u32, rva: u32) -> Result<u32, Self::Error> {
        Ok(self.word(address, rva))
    }

    fn write_word(
        &mut self,
        out: u32,
        list: u32,
        module: &str,
        rva: u32,
    ) -> Result<(), Self::Error> {
        let writable = self
            .blocks
            .range(..=out)
            .next_back()
            .is_some_and(|(&base, block)| {
                let offset = out.wrapping_sub(base) as usize;
                !block.is_empty() && offset <= (block.len() - 1) * 4
            });
        assert!(
            writable,
            "{module} RVA {rva:#x}: access to unavailable write address {out:#x}"
        );
        self.bytes_mut(out, rva)[..4].copy_from_slice(&list.to_le_bytes());
        Ok(())
    }
}

fn scene_children_base<M: SceneChildrenMemory>(
    memory: &mut M,
    scene: u32,
    out: u32,
    module: &str,
    base: u32,
    error: u32,
    report: impl FnOnce(u32) -> Result<(), M::Error>,
) -> Result<u32, M::Error> {
    if out == 0 {
        report(error)?;
    }
    let list = memory.read_word(scene.wrapping_add(0x10), base + 0x17)?;
    memory.write_word(out, list, module, base + 0x1a)?;
    memory.read_word(scene.wrapping_add(0x14), base + 0x1c)
}

/// Terrain.dll RVA 0x54c40 using the caller's live address space.
pub fn try_children_54c40<M: SceneChildrenMemory>(
    memory: &mut M,
    scene: u32,
    out: u32,
    report: impl FnOnce(u32) -> Result<(), M::Error>,
) -> Result<u32, M::Error> {
    scene_children_base(memory, scene, out, "Terrain.dll", 0x54c40, 0x6e8ec, report)
}

/// Terrain.dll RVA 0x54c40, scene slot +0x18.
pub fn children_54c40(
    heap: &mut Heap,
    scene: u32,
    out: u32,
    report: impl FnOnce(u32) -> u32,
) -> u32 {
    match try_children_54c40(heap, scene, out, |rva| {
        report(rva);
        Ok(())
    }) {
        Ok(count) => count,
        Err(never) => match never {},
    }
}

/// AniMesh.dll RVA 0x17760, scene slot +0x18.
pub fn children_17760(
    heap: &mut Heap,
    scene: u32,
    out: u32,
    report: impl FnOnce(u32) -> u32,
) -> u32 {
    match scene_children_base(heap, scene, out, "AniMesh.dll", 0x17760, 0x22774, |rva| {
        report(rva);
        Ok(())
    }) {
        Ok(count) => count,
        Err(never) => match never {},
    }
}

/// Terrain.dll RVA 0x55240, scene slot +0x24.
pub fn object_id_55240(node: &SceneNode) -> u32 {
    node[0x120 / 4]
}

/// Terrain.dll RVA 0x55250, scene slot +0x28.
pub fn set_object_id_55250(node: &mut SceneNode, scene: u32, id: u32) -> u32 {
    node[0x120 / 4] = id;
    scene
}

/// Terrain.dll RVA 0x55380, scene slot +0x40.
pub fn joint_55380(node: &SceneNode) -> u32 {
    node[0xc / 4]
}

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
mod children_base_tests;
#[cfg(test)]
mod children_tests;
#[cfg(test)]
mod joint_tests;
#[cfg(test)]
mod parent_tests;
#[cfg(test)]
mod tests;
