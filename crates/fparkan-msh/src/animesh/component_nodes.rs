//! Component queries over the mesh's node records in their original order.

/// AniMesh.dll RVA 0x5780. Returns the first global node ordinal for a component.
/// `component_ids` contains the first DWORD of each 0x130-byte runtime node.
#[must_use]
pub fn first_component_node_5780(component_ids: &[u32], component: u32) -> Option<usize> {
    for (ordinal, &node_component) in component_ids.iter().enumerate() {
        if node_component == component {
            return Some(ordinal);
        }
    }
    None
}

/// AniMesh.dll RVA 0x57c0. Counts all matching nodes, including separated matches.
#[must_use]
pub fn count_component_nodes_57c0(component_ids: &[u32], component: u32) -> usize {
    let mut count = 0;
    for &node_component in component_ids {
        if node_component == component {
            count += 1;
        }
    }
    count
}

#[cfg(test)]
mod tests;
