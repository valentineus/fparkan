//! Terrain.dll +0x11737, query the live scene children and branch on the count.

use super::{LightError, Memory};
use fparkan_x87::{
    ngi32::driver::Heap,
    terrain::scene::{try_children_54c40, SceneChildrenMemory},
};

impl SceneChildrenMemory for Memory<'_> {
    type Error = LightError;

    fn read_word(&self, address: u32, rva: u32) -> Result<u32, Self::Error> {
        self.word(address, rva)
    }

    fn write_word(
        &mut self,
        address: u32,
        value: u32,
        _: &str,
        rva: u32,
    ) -> Result<(), Self::Error> {
        self.store_word(address, value, rva)
    }
}

/// Registers at the signed count branch. A positive count leaves the first
/// child's virtual call at +0x1175d for the next stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChildrenPrepared {
    Skip {
        count: u32,
    },
    FirstCall {
        count: u32,
        list: u32,
        child: u32,
        table: u32,
        method: u32,
    },
}

/// Continue the same caller frame after +0x158e0. `primary` is the landscape
/// in EBP-0x138 and `saved_esi` is the ESI preserved by the preceding calls.
#[allow(clippy::too_many_arguments)]
pub fn children_11737(
    heap: &mut Heap,
    base: u32,
    frame: &mut [u32; 0x6a4 / 4],
    arguments: &mut [u32; 4],
    image: u32,
    primary: u32,
    saved_esi: u32,
) -> Result<ChildrenPrepared, LightError> {
    let (prefix, scratch) = arguments.split_at_mut(2);
    let mut memory = Memory {
        base,
        frame,
        prefix: Some(prefix.try_into().unwrap()),
        scratch: scratch.try_into().unwrap(),
        heap,
    };
    let scene = primary.wrapping_add(4);
    let table = memory.word(scene, 0x11737)?;
    let out = base.wrapping_add(0x58);
    memory.scratch[1] = out;
    memory.scratch[0] = scene;
    let method = memory.word(table.wrapping_add(0x18), 0x11749)?;
    memory.prefix.as_deref_mut().unwrap()[1] = image.wrapping_add(0x1174c);
    if method != image.wrapping_add(0x54c40) {
        return Err(LightError::MissingBinding {
            rva: 0x11749,
            receiver: scene,
            slot: method,
        });
    }
    memory.prefix.as_deref_mut().unwrap()[0] = saved_esi;
    let count = try_children_54c40(&mut memory, scene, out, |message| {
        Err(LightError::MissingBinding {
            rva: 0x54c4e,
            receiver: image.wrapping_add(message),
            slot: 0x54830,
        })
    })?;
    if (count as i32) <= 0 {
        return Ok(ChildrenPrepared::Skip { count });
    }
    let list = memory.word(out, 0x11754)?;
    let child = memory.word(list, 0x11758)?;
    let table = memory.word(child, 0x1175b)?;
    let method = memory.word(table.wrapping_add(0x2c), 0x1175d)?;
    Ok(ChildrenPrepared::FirstCall {
        count,
        list,
        child,
        table,
        method,
    })
}

#[cfg(test)]
mod tests;
