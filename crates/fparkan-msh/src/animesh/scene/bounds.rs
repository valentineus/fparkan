//! Res2 bounds metadata and scene bounds.

mod header;
mod prepass;
pub use header::Res2BoundsHeader;
pub use prepass::{
    mesh_bounds_9510, BoundsCall, MeshBounds, MeshBoundsHost, NodeBounds, PartBounds,
};
