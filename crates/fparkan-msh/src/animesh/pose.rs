//! AniMesh node pose fields and their setters.

pub mod cache;
pub mod evaluate;
pub mod matrix;
mod phase;
pub mod pivot;
pub mod sample;
pub mod vector;

pub use fparkan_x87::animesh::pose::{PoseInterpolation, PoseNodeCache};
pub use phase::{set_node_metric_56a0, set_node_sample_5630, NodePosePhase};

#[cfg(test)]
mod replay;
