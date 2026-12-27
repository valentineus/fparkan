//! Control's physical step after the drive queue and its effect group.

use super::body_attachment::BodyAttachmentState;
use crate::{
    control::body_phase::{BodyPhaseHost, PhaseAdapter},
    MissionControlOwnerProfile,
};
use fparkan_msh::MshError;
use fparkan_x87::{
    animesh::pose::set_pose_endpoints_58f0,
    control::pose::{
        body_step::{update_body_step_5370, BodyStepHost},
        transition::{PhaseDevice, PosePhaseHost},
        velocity::{BodyVelocityHost, BodyVelocityState},
    },
    X87Stack,
};

/// The scene and device receivers shared with +59a0, and the scalar provider
/// at owner +0x44 used by +15887 when the profile's mode is 3.
pub(crate) trait BodyPhysicalHost: BodyPhaseHost {
    fn body_scalar_15887(
        &mut self,
        state: &BodyVelocityState,
        stack: &mut X87Stack,
        mxcsr: &mut u32,
    ) -> Result<u32, MshError>;
}

struct PhysicalStepAdapter<'a, H>(&'a mut H);

impl<H: BodyPhysicalHost> PosePhaseHost for PhysicalStepAdapter<'_, H> {
    type Error = MshError;

    fn update_mesh_sample(
        &mut self,
        alpha: u32,
        weight: u32,
        stack: &mut X87Stack,
        mxcsr: &mut u32,
        cell: &mut u32,
    ) -> Result<(), MshError> {
        PhaseAdapter(&mut *self.0).update_mesh_sample(alpha, weight, stack, mxcsr, cell)
    }

    fn query_pivot(
        &mut self,
        pivot: &mut [u32; 3],
        stack: &mut X87Stack,
        mxcsr: &mut u32,
        cell: &mut u32,
    ) -> Result<(), MshError> {
        PhaseAdapter(&mut *self.0).query_pivot(pivot, stack, mxcsr, cell)
    }

    fn submit_scene(
        &mut self,
        selector: u32,
        matrix: &[u32; 16],
        stack: &mut X87Stack,
        mxcsr: &mut u32,
        cell: &mut u32,
    ) -> Result<(), MshError> {
        PhaseAdapter(&mut *self.0).submit_scene(selector, matrix, stack, mxcsr, cell)
    }

    fn device_after_publish(&mut self) -> Result<Option<PhaseDevice<'_>>, MshError> {
        self.0.device_after_publish()
    }
}

impl<H: BodyPhysicalHost> BodyVelocityHost for PhysicalStepAdapter<'_, H> {
    type Error = MshError;

    fn scalar(
        &mut self,
        state: &BodyVelocityState,
        stack: &mut X87Stack,
        mxcsr: &mut u32,
    ) -> Result<u32, MshError> {
        self.0.body_scalar_15887(state, stack, mxcsr)
    }
}

impl<H: BodyPhysicalHost> BodyStepHost for PhysicalStepAdapter<'_, H> {
    fn body_mesh_rotation(
        &mut self,
        previous: [u32; 2],
        current: [u32; 2],
        stack: &mut X87Stack,
        _mxcsr: &mut u32,
        _cell: &mut u32,
        _errno: &mut u32,
    ) -> Result<(), MshError> {
        let mesh = self.0.sample_mesh()?.view();
        set_pose_endpoints_58f0(mesh.interpolation, mesh.caches, stack, [previous, current]);
        Ok(())
    }

    fn body_mesh_blend(
        &mut self,
        alpha: u32,
        weight: u32,
        stack: &mut X87Stack,
        mxcsr: &mut u32,
        cell: &mut u32,
        _errno: &mut u32,
    ) -> Result<(), MshError> {
        self.update_mesh_sample(alpha, weight, stack, mxcsr, cell)
    }
}

impl BodyAttachmentState<'_> {
    /// Control.dll +0xc38c calls +0x5370 after +0x2800. The +0xdc clock is
    /// already in the body and the +0xe4 tick remains in `BodyClock`.
    /// The +0x360/+0x364 profile pointers address the resource cache and its
    /// mutable owner copy, respectively, independently of the active queue.
    ///
    /// # Errors
    /// A missing scene, mesh, or scalar receiver preserves earlier changes.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn physical_step_c38c(
        &mut self,
        profile: &MissionControlOwnerProfile,
        rng: &mut [u32; 3],
        stack: &mut X87Stack,
        mxcsr: &mut u32,
        cell: &mut u32,
        errno: &mut u32,
        host: &mut impl BodyPhysicalHost,
    ) -> Result<(), MshError> {
        update_body_step_5370(
            self.body,
            &profile.original_words,
            &profile.current_words,
            rng,
            stack,
            mxcsr,
            cell,
            errno,
            &mut PhysicalStepAdapter(host),
        )
    }
}

#[cfg(test)]
mod tests;
