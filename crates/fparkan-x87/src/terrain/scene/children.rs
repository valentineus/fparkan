//! Scene child-query dispatch shared by Terrain and AniMesh.

use crate::{ngi32::driver::Heap, X87Stack};

/// The five raw stdcall arguments to the scene child-query slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SceneChildrenQuery {
    pub scene: u32,
    pub endpoints: [u32; 2],
    pub radius: u32,
    pub output_slot: u32,
}

/// A virtual call. The host resolves the receiver's current table at dispatch
/// time, including the +0x3c forwarding slot of the building.
pub enum SceneChildrenDispatch<'a> {
    Query {
        scene: u32,
        iid: u32,
        output: &'a mut u32,
    },
    Search {
        receiver: u32,
        query: &'a [u32; 7],
        output_slot: u32,
    },
    BaseList {
        scene: u32,
        output_slot: u32,
    },
    Forward {
        query: SceneChildrenQuery,
    },
}

/// Calls through the live scene interfaces. The heap and x87 state remain
/// shared across callbacks, including callbacks that reenter the caller.
pub trait SceneChildrenHost {
    type Error;

    fn dispatch(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        call: SceneChildrenDispatch<'_>,
    ) -> Result<u32, Self::Error>;
}

/// An external call failed or a native DWORD read had no mapped address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneChildrenError<E> {
    Host(E),
    InvalidRead { rva: u32, address: u32 },
}

// x86 DWORD reads permit unaligned addresses and may cross mapped blocks.
fn read<E>(heap: &Heap, address: u32, rva: u32) -> Result<u32, SceneChildrenError<E>> {
    if address == 0 {
        return Err(SceneChildrenError::InvalidRead { rva, address });
    }
    let mut bytes = [0; 4];
    for (i, byte) in bytes.iter_mut().enumerate() {
        let at = address.wrapping_add(i as u32);
        if !heap.mapped(at) {
            return Err(SceneChildrenError::InvalidRead { rva, address: at });
        }
        *byte = heap.byte(at, rva);
    }
    Ok(u32::from_le_bytes(bytes))
}

// Terrain.dll 0x552e0 and AniMesh.dll 0x17e00 have identical 129-byte bodies.
fn scene_children<H: SceneChildrenHost>(
    heap: &mut Heap,
    stack: &mut X87Stack,
    request: SceneChildrenQuery,
    base: u32,
    host: &mut H,
) -> Result<u32, SceneChildrenError<H::Error>> {
    let site = |offset| base + offset;
    if request.scene == 0 {
        return Err(SceneChildrenError::InvalidRead {
            rva: site(0x14),
            address: 0,
        });
    }
    // QueryInterface writes into the original scene argument's stack slot.
    // ESI retains the original receiver for the failure path.
    let mut receiver = request.scene;
    let queried = host
        .dispatch(
            heap,
            stack,
            SceneChildrenDispatch::Query {
                scene: request.scene,
                iid: 0x18,
                output: &mut receiver,
            },
        )
        .map_err(SceneChildrenError::Host)?;
    if queried == 0 {
        return host
            .dispatch(
                heap,
                stack,
                SceneChildrenDispatch::BaseList {
                    scene: request.scene,
                    output_slot: request.output_slot,
                },
            )
            .map_err(SceneChildrenError::Host);
    }

    // The native loads interleave the two live endpoints. The outgoing
    // seven-word packet is a distinct stack temporary.
    let [from, to] = request.endpoints;
    let from_x = read(heap, from, site(0x20))?;
    let from_y = read(heap, from.wrapping_add(4), site(0x2a))?;
    let to_x = read(heap, to, site(0x31))?;
    let from_z = read(heap, from.wrapping_add(8), site(0x33))?;
    let radius = request.radius;
    let to_y = read(heap, to.wrapping_add(4), site(0x42))?;
    let to_z = read(heap, to.wrapping_add(8), site(0x51))?;
    let query = [from_x, from_y, from_z, to_x, to_y, to_z, radius];
    if receiver == 0 {
        return Err(SceneChildrenError::InvalidRead {
            rva: site(0x61),
            address: 0,
        });
    }
    host.dispatch(
        heap,
        stack,
        SceneChildrenDispatch::Search {
            receiver,
            query: &query,
            output_slot: request.output_slot,
        },
    )
    .map_err(SceneChildrenError::Host)
}

/// Terrain.dll 0x552e0, scene slot +0x3c.
pub fn scene_children_552e0<H: SceneChildrenHost>(
    heap: &mut Heap,
    stack: &mut X87Stack,
    query: SceneChildrenQuery,
    host: &mut H,
) -> Result<u32, SceneChildrenError<H::Error>> {
    scene_children(heap, stack, query, 0x552e0, host)
}

/// AniMesh.dll 0x17e00, scene slot +0x3c.
pub fn scene_children_17e00<H: SceneChildrenHost>(
    heap: &mut Heap,
    stack: &mut X87Stack,
    query: SceneChildrenQuery,
    host: &mut H,
) -> Result<u32, SceneChildrenError<H::Error>> {
    scene_children(heap, stack, query, 0x17e00, host)
}

/// Terrain.dll 0x33050, building scene slot +0x3c.
pub fn building_children_33050<H: SceneChildrenHost>(
    heap: &mut Heap,
    stack: &mut X87Stack,
    query: SceneChildrenQuery,
    host: &mut H,
) -> Result<u32, SceneChildrenError<H::Error>> {
    let receiver = read(heap, query.scene.wrapping_add(0x30), 0x3305d)?;
    if receiver == 0 {
        return Err(SceneChildrenError::InvalidRead {
            rva: 0x33065,
            address: 0,
        });
    }
    host.dispatch(
        heap,
        stack,
        SceneChildrenDispatch::Forward {
            query: SceneChildrenQuery {
                scene: receiver,
                ..query
            },
        },
    )
    .map_err(SceneChildrenError::Host)
}

#[cfg(test)]
mod tests;
