//! Cached AniMesh mesh ray query.

use super::{
    node_sphere_15b60, scan_mesh_7e90, sphere_scale_active_0e3e0, MeshScanBatchEvent, MeshScanHost,
    MeshScanNodeEvent, MeshScanTriangleEvent, MeshScanVisitor, NodeSphereQuery,
};
use crate::{animesh::scene::setter::SceneArithmetic, MshError};
use fparkan_x87::terrain::world::ray::RayHit;

#[path = "triangle.rs"]
mod triangle;

/// The 20 words following the mode at the native mesh's +0x268 cache.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MeshRayRecord {
    /// Query coordinates at +0x26c.
    pub origin: [u32; 3],
    /// The eight raw mask words at +0x278.
    pub masks: [u32; 8],
    /// The internal hit at +0x298. Its first word remains zero.
    pub hit: [u32; 9],
}

/// The native mode starts at -1. The remaining words may be unknown until a hit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MeshRayCache {
    /// Raw mode at +0x268.
    pub mode: u32,
    /// The captured or previously written cache words.
    pub record: Option<MeshRayRecord>,
}

impl Default for MeshRayCache {
    fn default() -> Self {
        Self {
            mode: u32::MAX,
            record: None,
        }
    }
}

/// Live mesh fields and calls used by 0x13fe0.
pub trait MeshRayHost: MeshScanHost {
    /// Execute the mesh's 0x8b30 before examining its cache.
    fn refresh_8b30(&mut self, arithmetic: &mut SceneArithmetic<'_>) -> Result<(), MshError>;
    /// Read the cache after the refresh.
    fn ray_cache(&self) -> &MeshRayCache;
    /// Write the cache after a successful cold scan.
    fn ray_cache_mut(&mut self) -> &mut MeshRayCache;
    /// Current three scale words at mesh base +0x158.
    fn ray_scale(&self) -> [u32; 3];
    /// Current packed-normal scale at AniMesh.dll +0x26418.
    fn normal_scale(&self) -> u32;
    /// Selected Ngi32 RVAs for FastProc +0x78 and +0x1c.
    fn ray_dispatch(&self) -> [u32; 2];
    /// Call the owning scene's virtual slot +0x24.
    fn scene_id_24(&mut self, arithmetic: &mut SceneArithmetic<'_>) -> Result<u32, MshError>;
}

fn error(rva: u32, field: &'static str) -> MshError {
    MshError::InvalidGeometry(format!("AniMesh.dll RVA {rva:#x}: {field}"))
}

fn write_output(output: Option<&mut RayHit<'_>>, hit: [u32; 9]) {
    if let Some(output) = output {
        output.prefix.copy_from_slice(&hit[..5]);
        for (dst, value) in output.tail.iter_mut().zip(&hit[5..]) {
            *dst = Some(*value);
        }
    }
}

struct RayVisitor {
    query: NodeSphereQuery,
    mode: u32,
    hit: [u32; 9],
}

impl<H: MeshRayHost> MeshScanVisitor<H> for RayVisitor {
    fn node(
        &mut self,
        host: &mut H,
        event: MeshScanNodeEvent,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<u32, MshError> {
        node_sphere_15b60(host, event, &self.query, arithmetic.stack).map(u32::from)
    }

    fn batch(
        &mut self,
        _: &mut H,
        _: MeshScanBatchEvent,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<u32, MshError> {
        Ok(1)
    }

    fn triangle(
        &mut self,
        host: &mut H,
        event: MeshScanTriangleEvent,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<u32, MshError> {
        triangle::triangle_15ca0(
            host,
            event,
            self.query.origin,
            self.mode,
            &mut self.hit,
            arithmetic,
        )
        .map(u32::from)
    }
}

/// AniMesh.dll RVA 0x13fe0. Refresh, reuse or populate the native ray cache.
///
/// # Errors
/// Propagates the pose, scan and scene callback errors. Earlier writes remain
/// visible if a later callback fails.
pub fn mesh_ray_13fe0<H: MeshRayHost>(
    host: &mut H,
    mode: u32,
    origin: &[u32; 3],
    masks: &[u32; 8],
    output: Option<&mut RayHit<'_>>,
    arithmetic: &mut SceneArithmetic<'_>,
) -> Result<u32, MshError> {
    host.refresh_8b30(arithmetic)?;
    let cache = host.ray_cache();
    if cache.mode == mode {
        let record = cache
            .record
            .as_ref()
            .ok_or_else(|| error(0x1400b, "unavailable native ray cache words"))?;
        let mut equal = true;
        for (&cached, &input) in record.origin.iter().zip(origin) {
            arithmetic.stack.fld_m32(cached);
            if arithmetic.stack.fcomp_m32(input) & 0x4000 == 0 {
                equal = false;
                break;
            }
        }
        if equal && record.masks == *masks {
            // The native cache-hit branch copies the stored record and returns
            // directly. The owner ID callback occurs only on a cold success.
            write_output(output, record.hit);
            return Ok(1);
        }
    }
    let scale = host.ray_scale();
    let scale_active = sphere_scale_active_0e3e0(scale, arithmetic.stack);
    let mut visitor = RayVisitor {
        query: NodeSphereQuery {
            scale,
            scale_active,
            origin: *origin,
            axis: mode & !0xc,
        },
        mode,
        hit: [
            0,
            u32::MAX - 1,
            u32::MAX,
            u32::MAX,
            u32::MAX,
            0,
            0,
            0,
            0x7f7f_ffff,
        ],
    };
    let result = scan_mesh_7e90(host, &mut visitor, masks, arithmetic)?;
    if result != 0 {
        *host.ray_cache_mut() = MeshRayCache {
            mode,
            record: Some(MeshRayRecord {
                origin: *origin,
                masks: *masks,
                hit: visitor.hit,
            }),
        };
        if let Some(output) = output {
            write_output(Some(&mut *output), visitor.hit);
            output.prefix[0] = host.scene_id_24(arithmetic)?;
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests;
