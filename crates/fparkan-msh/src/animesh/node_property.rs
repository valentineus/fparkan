use super::slot_address;
use crate::{read_u16, MshError, Slot};
use fparkan_x87::X87Stack;

/// The two shared words returned by AniMesh.dll RVA 0x51f0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodePropertyAddress {
    /// Float word at RVA 0x25e84.
    Geometry,
    /// Integer word at RVA 0x25e88.
    Metadata,
}

/// Shared AniMesh property storage. Addresses returned by successive queries
/// continue to refer to these same words.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct NodePropertyScratch {
    geometry: u32,
    metadata: u32,
}

impl NodePropertyScratch {
    /// Constructs the two words of the shared storage.
    pub fn new(geometry: u32, metadata: u32) -> Self {
        Self { geometry, metadata }
    }

    /// Reads the current word at a previously returned address.
    pub fn read(&self, address: NodePropertyAddress) -> u32 {
        match address {
            NodePropertyAddress::Geometry => self.geometry,
            NodePropertyAddress::Metadata => self.metadata,
        }
    }
}

/// Fields read by AniMesh.dll RVA 0x51f0 for one node.
#[derive(Clone, Copy, Debug)]
pub struct NodePropertySource<'a> {
    /// Node flags at +0x14.
    pub flags_14: u32,
    /// Node link at +0x18.
    pub link_18: u32,
    /// Index into the model's Node38 table.
    pub model_node: u32,
    /// Current node stage, used by the slot query.
    pub current_stage: i32,
    /// Raw binary32 mesh scale, in X, Y, Z order.
    pub scale: [u32; 3],
    /// Raw Res1 table. `None` represents a null Res1 pointer in a valid descriptor.
    pub model_nodes: Option<&'a [u8]>,
    /// Model slot table.
    pub model_slots: &'a [Slot],
}

/// AniMesh.dll RVA 0x51f0. Supported queries write a shared word and replace
/// `out` with its address. Unsupported selectors leave both unchanged.
///
/// # Errors
/// Returns an error for a native pointer read outside the supplied model data.
pub fn node_property_51f0(
    stack: &mut X87Stack,
    scratch: &mut NodePropertyScratch,
    source: NodePropertySource<'_>,
    selector: u32,
    out: &mut Option<NodePropertyAddress>,
) -> Result<bool, MshError> {
    match selector {
        0x0a => {
            scratch.metadata = source.flags_14;
            *out = Some(NodePropertyAddress::Metadata);
        }
        0x0d => {
            scratch.metadata = source.link_18;
            *out = Some(NodePropertyAddress::Metadata);
        }
        0x0e => {
            let offset = source.model_node.wrapping_mul(38) as usize;
            let word = source
                .model_nodes
                .and_then(|nodes| read_u16(nodes, offset))
                .ok_or_else(|| {
                    MshError::InvalidGeometry(format!(
                        "AniMesh.dll RVA 0x51f0: Res1 word at {offset:#x}"
                    ))
                })?;
            scratch.metadata = u32::from(word);
            *out = Some(NodePropertyAddress::Metadata);
        }
        0x0f | 0x10 => {
            let address = slot_address(
                source.model_nodes,
                0x8c,
                source.model_node,
                source.current_stage,
                0,
                -1,
            )?;
            scratch.geometry = 0;
            let slot = if address == 0 {
                None
            } else {
                let index = (address - 0x8c) / 68;
                Some(source.model_slots.get(index as usize).ok_or_else(|| {
                    MshError::InvalidGeometry(format!("AniMesh.dll RVA 0x51f0: slot {index}"))
                })?)
            };
            if let Some(slot) = slot {
                if selector == 0x0f {
                    stack.fld_m32(source.scale[1]);
                    stack.fmul_m32(source.scale[0]);
                    stack.fmul_m32(slot.opaque[0]);
                } else {
                    stack.fld_m32(source.scale[2]);
                    stack.fmul_m32(source.scale[1]);
                    stack.fmul_m32(source.scale[0]);
                    stack.fmul_m32(slot.opaque[1]);
                }
                scratch.geometry = stack.fstp_m32();
            }
            *out = Some(NodePropertyAddress::Geometry);
        }
        _ => return Ok(false),
    }
    Ok(true)
}

#[cfg(test)]
mod tests;
