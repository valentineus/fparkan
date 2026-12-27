/// AniMesh.dll RVA 0x6e50. Query the mesh's embedded interface.
///
/// `mesh_sub` is the address of the interface at owner +0x14. A recognized
/// interface writes its address to `out` and returns 1, even when the owner is
/// null. An unrecognized interface returns 0 and leaves `out` unchanged.
pub fn query_mesh_6e50(mesh_sub: u32, iid: u32, out: &mut u32) -> u32 {
    if iid > 0x26 {
        return 0;
    }
    let offset = match iid {
        0 | 1 | 0x18 => 0x10,
        0x0b => 0x14,
        0x20 => 0x0c,
        0x25 => 0x08,
        0x26 => 0x04,
        _ => return 0,
    };
    // The native branches other than 0x0b check the owner address first.
    if iid != 0x0b && mesh_sub.wrapping_sub(0x14) == 0 {
        *out = 0;
    } else {
        *out = mesh_sub.wrapping_sub(offset);
    }
    1
}

#[cfg(test)]
mod tests;
