//! Control.dll target location, validation and interception.

use crate::X87Stack;

const ZERO: u32 = 0;
const ONE: u32 = 0x3f80_0000;
const C0: u16 = 0x0100;
const C3: u16 = 0x4000;

/// Device +0x94, +0x98, +0x9c, +0xa8 and +0xec.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TrackingTargetState {
    pub target_id: u32,
    pub part: u32,
    pub position: [u32; 3],
    pub speed: u32,
    pub validity: u32,
}

/// The owner velocity at +0x200 and the first binding's CPT index.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TrackingOwnerMotion {
    pub velocity: [u32; 3],
    pub cpt_index: u32,
}

/// The two position descriptors passed to the IID 0x20 interface.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PositionDescriptor {
    Part,
    Whole,
}

/// QueryInterface returns a status and separately writes an output pointer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InterfaceReply<T> {
    pub reported: bool,
    pub pointer: Option<T>,
}

/// Native providers used by 0x28c40 and 0x28640. Handles remain stable during a
/// call. Each query is independent, including both IID 0x16 queries.
pub trait TrackingTargetHost {
    type Object: Copy;
    type Position: Copy;
    type Parts: Copy;
    type Motion: Copy;
    type Error;

    fn owner_identity(&mut self, stack: &mut X87Stack) -> Result<u32, Self::Error>;
    fn lookup(
        &mut self,
        id: u32,
        stack: &mut X87Stack,
    ) -> Result<Option<Self::Object>, Self::Error>;
    fn query_position(
        &mut self,
        object: Self::Object,
        stack: &mut X87Stack,
    ) -> Result<InterfaceReply<Self::Position>, Self::Error>;
    fn read_position(
        &mut self,
        position: Self::Position,
        key: [u32; 2],
        descriptor: PositionDescriptor,
        stack: &mut X87Stack,
    ) -> Result<[u32; 3], Self::Error>;
    /// Object slot +0x20, selector 2. Return the raw translation words.
    fn world_translation(
        &mut self,
        object: Self::Object,
        selector: u32,
        stack: &mut X87Stack,
    ) -> Result<[u32; 3], Self::Error>;
    fn query_parts(
        &mut self,
        object: Self::Object,
        stack: &mut X87Stack,
    ) -> Result<InterfaceReply<Self::Parts>, Self::Error>;
    fn part_kind(&mut self, parts: Self::Parts, stack: &mut X87Stack) -> Result<u32, Self::Error>;
    fn part_sample(
        &mut self,
        parts: Self::Parts,
        part: u32,
        selector: u32,
        stack: &mut X87Stack,
    ) -> Result<u32, Self::Error>;
    fn query_motion(
        &mut self,
        object: Self::Object,
        stack: &mut X87Stack,
    ) -> Result<InterfaceReply<Self::Motion>, Self::Error>;
    fn velocity(
        &mut self,
        motion: Self::Motion,
        selector: u32,
        stack: &mut X87Stack,
    ) -> Result<[u32; 3], Self::Error>;
    /// Control.dll 0x1b4f0, using the first binding's CPT index and mode 2.
    fn cpt_origin(
        &mut self,
        index: u32,
        mode: u32,
        stack: &mut X87Stack,
    ) -> Result<[u32; 3], Self::Error>;
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TrackingTargetError<E> {
    Host(E),
    /// A successful native query requires a nonnull output pointer.
    MissingInterface {
        iid: u32,
    },
}

/// Control.dll RVA 0x28c40. A miss leaves `destination` untouched. A hit is
/// returned independently of the later validity checks in 0x28640.
pub fn locate_28c40<H: TrackingTargetHost>(
    state: &TrackingTargetState,
    destination: &mut [u32; 3],
    host: &mut H,
    stack: &mut X87Stack,
) -> Result<Option<H::Object>, TrackingTargetError<H::Error>> {
    let Some(object) = host
        .lookup(state.target_id, stack)
        .map_err(TrackingTargetError::Host)?
    else {
        return Ok(None);
    };
    let position = host
        .query_position(object, stack)
        .map_err(TrackingTargetError::Host)?;
    if position.reported {
        let provider = position
            .pointer
            .ok_or(TrackingTargetError::MissingInterface { iid: 0x20 })?;
        let (key, descriptor) =
            if state.target_id != 0 && state.part != 0xffff_fffe && state.part != u32::MAX {
                ([state.target_id, state.part], PositionDescriptor::Part)
            } else {
                ([state.target_id, 0], PositionDescriptor::Whole)
            };
        let result = host
            .read_position(provider, key, descriptor, stack)
            .map_err(TrackingTargetError::Host)?;
        destination[0] = result[0];
        destination[1] = result[1];
        destination[2] = result[2];
    } else {
        let translation = host
            .world_translation(object, 2, stack)
            .map_err(TrackingTargetError::Host)?;
        stack.fld_m32(translation[0]);
        let x = stack.fstp_m32();
        stack.fld_m32(translation[1]);
        let y = stack.fstp_m32();
        stack.fld_m32(translation[2]);
        destination[0] = x;
        let z = stack.fstp_m32();
        destination[1] = y;
        destination[2] = z;
    }
    Ok(Some(object))
}

/// Control.dll RVA 0x28640. The validity word is set before target lookup.
/// A failed intercept retains validity 1 and leaves the position untouched.
pub fn track_28640<H: TrackingTargetHost>(
    state: &mut TrackingTargetState,
    owner: &TrackingOwnerMotion,
    host: &mut H,
    stack: &mut X87Stack,
) -> Result<bool, TrackingTargetError<H::Error>> {
    track_28640_with_owner(state, host, stack, |_| Ok(*owner))
}

/// Read the owner's fields at the native access points, after target callbacks.
pub(crate) fn track_28640_with_owner<H: TrackingTargetHost>(
    state: &mut TrackingTargetState,
    host: &mut H,
    stack: &mut X87Stack,
    mut read_owner: impl FnMut(&mut H) -> Result<TrackingOwnerMotion, H::Error>,
) -> Result<bool, TrackingTargetError<H::Error>> {
    state.validity = 2;
    if state.target_id == 0 {
        return Ok(false);
    }
    if state.target_id
        == host
            .owner_identity(stack)
            .map_err(TrackingTargetError::Host)?
    {
        return Ok(false);
    }
    let mut location = [0; 3];
    let Some(object) = locate_28c40(state, &mut location, host, stack)? else {
        state.target_id = 0;
        state.part = 0xffff_fffe;
        return Ok(false);
    };
    let parts = host
        .query_parts(object, stack)
        .map_err(TrackingTargetError::Host)?;
    if parts.reported {
        let provider = parts
            .pointer
            .ok_or(TrackingTargetError::MissingInterface { iid: 0x16 })?;
        if host
            .part_kind(provider, stack)
            .map_err(TrackingTargetError::Host)?
            & 0xffff
            == 0xfffe
        {
            return Ok(false);
        }
    }
    if state.target_id != 0 && state.part != 0xffff_fffe {
        let parts = host
            .query_parts(object, stack)
            .map_err(TrackingTargetError::Host)?;
        if let Some(provider) = parts.pointer {
            let sample = host
                .part_sample(provider, state.part, 1, stack)
                .map_err(TrackingTargetError::Host)?;
            stack.fld_m32(sample);
            if stack.fcomp_m32(ZERO) & (C0 | C3) != 0 {
                return Ok(false);
            }
        }
    }

    stack.fld_m32(state.speed);
    let speed_status = stack.fcomp_m32(ZERO);
    state.validity = 1;
    if speed_status & (C0 | C3) != 0 {
        state.position[0] = location[0];
        state.position[1] = location[1];
        state.position[2] = location[2];
        return Ok(true);
    }
    let motion = host
        .query_motion(object, stack)
        .map_err(TrackingTargetError::Host)?;
    let target_velocity = if motion.reported {
        let provider = motion
            .pointer
            .ok_or(TrackingTargetError::MissingInterface { iid: 0x0a })?;
        host.velocity(provider, 0x27, stack)
            .map_err(TrackingTargetError::Host)?
    } else {
        [0; 3]
    };
    let cpt_index = read_owner(host)
        .map_err(TrackingTargetError::Host)?
        .cpt_index;
    let origin = host
        .cpt_origin(cpt_index, 2, stack)
        .map_err(TrackingTargetError::Host)?;
    let owner = read_owner(host).map_err(TrackingTargetError::Host)?;
    for i in 0..3 {
        stack.fld_m32(location[i]);
        stack.fsub_m32(origin[i]);
    }
    let mut velocity = [0; 3];
    for i in 0..3 {
        stack.fld_m32(target_velocity[i]);
        stack.fsub_m32(owner.velocity[i]);
        velocity[i] = stack.fstp_m32();
    }

    // A = dot(V,V) - speed². Keep R live below the computation.
    stack.fld_m32(state.speed);
    stack.fld_m32(velocity[2]);
    stack.fmul_m32(velocity[2]);
    stack.fld_m32(velocity[1]);
    stack.fmul_m32(velocity[1]);
    stack.faddp_st1();
    stack.fld_m32(velocity[0]);
    stack.fmul_m32(velocity[0]);
    stack.faddp_st1();
    stack.fld_st(1);
    stack.fmul_st0_st2();
    stack.fsubp_st1();
    let a = stack.fstp_m32();
    stack.fstp_st0();

    // B = dot(R,V), and C = dot(R,R) remains live.
    stack.fld_m32(velocity[2]);
    stack.fmul_st0_st1();
    stack.fld_m32(velocity[1]);
    stack.fmul_st0_st3();
    stack.faddp_st1();
    stack.fld_st(3);
    stack.fmul_m32(velocity[0]);
    stack.faddp_st1();
    let b = stack.fstp_m32();
    stack.fld_st(0);
    stack.fmul_st0_st1();
    stack.fld_st(2);
    stack.fmul_st0_st3();
    stack.faddp_st1();
    stack.fld_st(3);
    stack.fmul_st0_st4();
    stack.faddp_st1();
    stack.fstp_st3();
    stack.fstp_st0();
    stack.fstp_st0();

    stack.fld_m32(a);
    let a_status = stack.fcomp_m32(ZERO);
    stack.fld_m32(b);
    if a_status & C3 != 0 {
        if stack.fcomp_m32(ZERO) & C3 != 0 {
            stack.fstp_st0();
            return Ok(false);
        }
        stack.fdiv_m32(b);
        if stack.fcom_m32(ZERO) & C0 != 0 {
            stack.fstp_st0();
            return Ok(false);
        }
    } else {
        stack.fmul_m32(b);
        stack.fxch(1);
        stack.fmul_m32(a);
        stack.fsubp_st1();
        if stack.fcom_m32(ZERO) & C0 != 0 {
            stack.fstp_st0();
            return Ok(false);
        }
        stack.fsqrt();
        let sqrt = stack.fstp_m32();
        stack.fld_m32(ONE);
        stack.fdiv_m32(a);
        let inverse = stack.fstp_m32();
        stack.fld_m32(sqrt);
        stack.fadd_m32(b);
        stack.fmul_m32(inverse);
        stack.fchs();
        if stack.fcom_m32(ZERO) & C0 != 0 {
            stack.fstp_st0();
            stack.fld_m32(b);
            stack.fsub_m32(sqrt);
            stack.fmul_m32(inverse);
            stack.fchs();
            if stack.fcom_m32(ZERO) & C0 != 0 {
                stack.fstp_st0();
                return Ok(false);
            }
        }
    }

    stack.fld_m32(velocity[0]);
    stack.fmul_st0_st1();
    let x = stack.fstp_m32();
    stack.fld_m32(velocity[1]);
    stack.fmul_st0_st1();
    let y = stack.fstp_m32();
    stack.fmul_m32(velocity[2]);
    stack.fld_m32(x);
    stack.fadd_m32(location[0]);
    let x = stack.fstp_m32();
    stack.fld_m32(y);
    stack.fadd_m32(location[1]);
    state.position[0] = x;
    let y = stack.fstp_m32();
    stack.fadd_m32(location[2]);
    state.position[1] = y;
    state.position[2] = stack.fstp_m32();
    Ok(true)
}

#[cfg(test)]
mod tests;
