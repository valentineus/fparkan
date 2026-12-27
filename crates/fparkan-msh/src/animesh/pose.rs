//! AniMesh node pose fields and their setters.

pub mod assembly;
pub mod cache;
pub mod evaluate;
pub mod lookup;
pub mod matrix;
mod node_endpoints;
mod phase;
pub mod pivot;
pub mod sample;
pub mod vector;

pub use fparkan_x87::animesh::pose::{PoseInterpolation, PoseNodeCache};
pub use node_endpoints::set_node_endpoints_56c0;
pub use phase::{set_node_metric_56a0, set_node_sample_5630, NodePosePhase};

#[cfg(test)]
mod replay;
