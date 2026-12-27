//! AniMesh scene and mesh interface queries.

mod mesh_interface;
pub use mesh_interface::query_mesh_6e50;

/// AniMesh.dll RVA 0x12d0. The secondary scene interface reads its own
/// interface table directly, including when the scene has an outer owner.
/// `read_slot` receives the byte offset relative to the secondary interface.
///
/// # Errors
/// A failed read leaves the output unchanged.
pub fn query_secondary_12d0<E>(
    iid: u32,
    out: &mut u32,
    read_slot: impl FnOnce(u32) -> Result<u32, E>,
) -> Result<u32, E> {
    let index = (iid >> 8).wrapping_mul(48).wrapping_add(iid & 0xff);
    let value = read_slot(0x68_u32.wrapping_add(index.wrapping_mul(4)))?;
    *out = value;
    Ok(u32::from(value != 0))
}

/// AniMesh.dll RVA 0x1320. Resolve a scene interface or delegate to its outer.
/// `read_slot` receives the wrapping byte offset relative to the scene.
///
/// # Errors
/// Propagates a failed slot read or delegated call. The direct path leaves
/// `out` unchanged if the slot read fails.
pub fn query_interface_1320<E>(
    outer: u32,
    iid: u32,
    out: &mut u32,
    read_slot: impl FnOnce(u32) -> Result<u32, E>,
    delegate: impl FnOnce(u32, u32, &mut u32) -> Result<u32, E>,
) -> Result<u32, E> {
    if outer != 0 && iid != 0x15 {
        return delegate(outer, iid, out);
    }
    let index = (iid >> 8).wrapping_mul(48).wrapping_add(iid & 0xff);
    let offset = 0x198_u32.wrapping_add(index.wrapping_mul(4));
    let value = read_slot(offset)?;
    *out = value;
    Ok(u32::from(value != 0))
}

/// AniMesh.dll RVA 0x6f70. Query the scene, or the mesh's embedded subobject.
/// The delegated return value is passed through unchanged.
///
/// # Errors
/// Propagates the delegated call's error and any writes it made to `out`.
pub fn query_mesh_6f70<E>(
    mesh: u32,
    scene: u32,
    iid: u32,
    out: &mut u32,
    delegate: impl FnOnce(u32, u32, &mut u32) -> Result<u32, E>,
) -> Result<u32, E> {
    let receiver = if scene != 0 {
        scene
    } else {
        mesh.wrapping_add(0x14)
    };
    delegate(receiver, iid, out)
}

#[cfg(test)]
mod tests;
