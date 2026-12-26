use super::{normalize_rendered_phase, TimelineBinding};
use crate::X87Stack;

/// Live access to the Control owner and its AniMesh provider. A binding key
/// identifies the physical record across callbacks, even if the owner replaces
/// its table. Slot lookups and key lookups must not invoke a provider.
pub trait MeshSetupHost {
    type Binding: Copy;
    type Error;

    fn binding_count(&self) -> u32;
    fn binding_at(&self, position: u32) -> Option<(Self::Binding, &TimelineBinding)>;
    /// The two authored endpoint words at +0x04/+0x08.
    fn endpoints(&self, binding: Self::Binding) -> Option<[u32; 2]>;
    fn binding(&self, binding: Self::Binding) -> Option<&TimelineBinding>;
    fn binding_mut(&mut self, binding: Self::Binding) -> Option<&mut TimelineBinding>;

    fn set_node_flags(
        &mut self,
        node: u32,
        mode: u32,
        mask: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error>;
    fn set_node_endpoints(
        &mut self,
        node: u32,
        endpoints: [[u32; 2]; 2],
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error>;
    fn set_node_sample(
        &mut self,
        node: u32,
        phase: u32,
        weight: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error>;
    fn node_flags(&mut self, node: u32, stack: &mut X87Stack) -> Result<u32, Self::Error>;

    fn device_count(&self) -> u32;
    /// Initialize the current device's tracks through 0x219b0.
    fn initialize_device(&mut self, position: u32, stack: &mut X87Stack)
        -> Result<(), Self::Error>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeshSetupError<E> {
    MissingBindingSlot { rva: u32, position: u32 },
    MissingBinding { rva: u32, position: u32 },
    MissingEndpoints { rva: u32, position: u32 },
    Callback { rva: u32, source: E },
}

/// Control.dll RVA 0x9950. Provider calls can replace the owner's tables or
/// mutate the latched binding. Later reads therefore resolve the same key
/// again, while the next iteration reads the current owner table and count.
/// EAX retains the last device count read at 0x9ab1 or 0x9acb.
pub fn setup_mesh_9950<H: MeshSetupHost>(
    host: &mut H,
    stack: &mut X87Stack,
) -> Result<u32, MeshSetupError<H::Error>> {
    let mut position = 0_u32;
    while position < host.binding_count() {
        let (key, binding) =
            host.binding_at(position)
                .ok_or(MeshSetupError::MissingBindingSlot {
                    rva: 0x9950,
                    position,
                })?;
        let (node, flags) = (binding.node, binding.binding_flags);
        if flags & 4 == 0 {
            host.set_node_flags(node, 0, 8, stack)
                .map_err(|source| MeshSetupError::Callback {
                    rva: 0x9990,
                    source,
                })?;
            let [a, b] = host
                .endpoints(key)
                .ok_or(MeshSetupError::MissingEndpoints {
                    rva: 0x99a3,
                    position,
                })?;
            host.set_node_endpoints(node, [[0xbf800000; 2], [a, b]], stack)
                .map_err(|source| MeshSetupError::Callback {
                    rva: 0x99b5,
                    source,
                })?;
            let binding = host.binding(key).ok_or(MeshSetupError::MissingBinding {
                rva: 0x99b8,
                position,
            })?;
            let (initial, authored_flags) = (binding.initial, binding.authored_flags);
            stack.fld_m32(initial);
            let phase = stack.fstp_m32();
            let phase = normalize_rendered_phase(phase, authored_flags, stack);
            host.set_node_sample(node, phase, 0x3f800000, stack)
                .map_err(|source| MeshSetupError::Callback {
                    rva: 0x9a7b,
                    source,
                })?;
        }
        let flags = host
            .node_flags(node, stack)
            .map_err(|source| MeshSetupError::Callback {
                rva: 0x9a85,
                source,
            })?;
        if flags & 0x1000 != 0 {
            let binding = host
                .binding_mut(key)
                .ok_or(MeshSetupError::MissingBinding {
                    rva: 0x9a8d,
                    position,
                })?;
            binding.binding_flags |= 0x100;
        }
        position = position.wrapping_add(1);
    }
    let mut position = 0_u32;
    let mut count = host.device_count();
    while position < count {
        host.initialize_device(position, stack)
            .map_err(|source| MeshSetupError::Callback {
                rva: 0x219b0,
                source,
            })?;
        count = host.device_count();
        position = position.wrapping_add(1);
    }
    Ok(count)
}

#[cfg(test)]
mod tests;
