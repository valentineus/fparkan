//! Control.dll tag 2 device update.

use super::{Tag2FinishHost, C0, C3, ZERO};
use crate::{
    control::{
        camera::points::{
            try_evaluate_point_1b4f0, CameraPoint, PointArithmetic, PointError, PointOutputs,
        },
        effect_basis::placement::length_squared_3650,
        timeline::{weapon_fire::WeaponFireEax, TimelineError},
        vector::dot_15fe0,
    },
    ngi32::normal::normalize_1d7b0,
    X87Stack,
};

/// Additional physical device fields used by 0x29ca0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tag2UpdateState {
    pub deadline_ms: u32, // +0x10
    pub duration_ms: u32, // +0x4c
    pub mode_50: u32,     // +0x50
    pub ready: u8,        // +0x118
    pub threshold: u32,   // +0x120
    pub enabled: i32,     // +0x124
    pub row_count: u32,   // +0x20
    pub row_cursor: u32,  // +0x128
}

/// The fields read from the effective 0x14-byte binding record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tag2Binding {
    pub cpt: u32,   // +0x0c
    pub flags: u32, // +0x10
}

/// Live device and owner calls. The two named calls delegate to the existing
/// 0x2a190 and 0x2a8c0 ports on this same physical device.
pub trait Tag2UpdateHost: Tag2FinishHost {
    fn update_state(&mut self) -> &mut Tag2UpdateState;
    fn row_states(&self) -> &[u32];
    fn row_bindings(&self) -> &[u32]; // +0x1c
    fn bindings(&self) -> &[Tag2Binding]; // [+0x28] + 4
    fn device_kind_08(&mut self, stack: &mut X87Stack) -> Result<u32, Self::Error>;
    fn authored_flags(&self) -> u32; // [+0x48] + 8
    fn advance_2a190(
        &mut self,
        row: u32,
        stack: &mut X87Stack,
        mxcsr: &mut u32,
        normalize_cell: &mut u32,
    ) -> Result<WeaponFireEax, Self::Error>;
    fn target_2a8c0(
        &mut self,
        output: &mut [u32; 3],
        stack: &mut X87Stack,
    ) -> Result<bool, Self::Error>;
    /// Owner +0x1c, slot +0x24.
    fn owner_identity_24(&mut self, stack: &mut X87Stack) -> Result<u32, Self::Error>;
    /// Owner +0x28, slot +0x0c, selector 2 and temporary context 0x48238.
    fn owner_position_0c(
        &mut self,
        identity: u32,
        stack: &mut X87Stack,
    ) -> Result<[u32; 3], Self::Error>;
    /// CPT data for the owner's point evaluator.
    fn point(&self, cpt: u32) -> Result<(CameraPoint, [u32; 3]), Self::Error>;
    fn point_matrix(
        &mut self,
        node: u32,
        mode: u32,
        stack: &mut X87Stack,
        mxcsr: &mut u32,
    ) -> Result<Option<[u32; 16]>, Self::Error>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tag2UpdateError<E> {
    Host(E),
    Timeline(TimelineError),
    Point(PointError),
    MissingRowState { row: u32 },
    ZeroRowCount,
}

impl<E> From<PointError> for Tag2UpdateError<E> {
    fn from(error: PointError) -> Self {
        Self::Point(error)
    }
}

/// Control.dll RVA 0x29490. The result identifies the effective binding
/// indexed by the physical row's binding word.
pub fn binding_29490<'a>(
    row_bindings: &[u32],
    bindings: &'a [Tag2Binding],
    row: u32,
) -> Result<&'a Tag2Binding, TimelineError> {
    let index = *row_bindings
        .get(row as usize)
        .ok_or(TimelineError::MissingRow { row_position: row })?;
    bindings
        .get(index as usize)
        .ok_or(TimelineError::MissingBinding {
            row: row as usize,
            binding: index,
        })
}

fn binding<H: Tag2UpdateHost>(
    host: &H,
    row: u32,
) -> Result<Tag2Binding, Tag2UpdateError<H::Error>> {
    binding_29490(host.row_bindings(), host.bindings(), row)
        .copied()
        .map_err(Tag2UpdateError::Timeline)
}

fn positive(stack: &mut X87Stack, value: u32) -> bool {
    stack.fld_m32(value);
    stack.fcomp_m32(ZERO) & (C0 | C3) == 0
}

fn resource<H: Tag2UpdateHost>(
    host: &mut H,
    selector: u32,
    stack: &mut X87Stack,
) -> Result<(), Tag2UpdateError<H::Error>> {
    host.resource_value(selector, stack)
        .map_err(Tag2UpdateError::Host)
}

fn direction_at<H: Tag2UpdateHost>(
    host: &mut H,
    cpt: u32,
    stack: &mut X87Stack,
    mxcsr: &mut u32,
) -> Result<[u32; 3], Tag2UpdateError<H::Error>> {
    let (point, scale) = host.point(cpt).map_err(Tag2UpdateError::Host)?;
    let mut memory = [0_u8; 76];
    try_evaluate_point_1b4f0(
        point,
        scale,
        2,
        PointOutputs {
            position: None,
            direction: Some(64),
        },
        &mut memory,
        PointArithmetic { stack, mxcsr },
        |node, mode, memory, stack, mxcsr| {
            let matrix = host
                .point_matrix(node, mode, stack, mxcsr)
                .map_err(Tag2UpdateError::Host)?;
            if let Some(matrix) = matrix {
                for (dst, word) in memory[..64].chunks_exact_mut(4).zip(matrix) {
                    dst.copy_from_slice(&word.to_le_bytes());
                }
            }
            Ok::<_, Tag2UpdateError<H::Error>>(matrix.map(|_| 0))
        },
    )?;
    Ok(std::array::from_fn(|i| {
        u32::from_le_bytes(memory[64 + 4 * i..68 + 4 * i].try_into().unwrap())
    }))
}

/// Control.dll RVA 0x29ca0. Callback order and the fields reread after each
/// call follow the device's physical update path.
pub fn update_29ca0<H: Tag2UpdateHost>(
    host: &mut H,
    elapsed_ms: u32,
    stack: &mut X87Stack,
    mxcsr: &mut u32,
    normalize_cell: &mut u32,
) -> Result<(), Tag2UpdateError<H::Error>> {
    let cursor = host.update_state().row_cursor;
    let row_state = *host
        .row_states()
        .get(cursor as usize)
        .ok_or(Tag2UpdateError::MissingRowState { row: cursor })?;
    if row_state == 0 {
        if host.device_kind_08(stack).map_err(Tag2UpdateError::Host)? == 1
            || host.update_state().enabled == 0
        {
            host.finish_state().mode = 5;
            return Ok(());
        }
        resource(host, 1, stack)?;
        let moving = stack.fcomp_m32(ZERO) & (C0 | C3) == 0;
        if moving {
            resource(host, 2, stack)?;
            if stack.fcomp_m32(host.update_state().threshold) & (C0 | C3) == 0 {
                host.finish_state().mode = 6;
                return Ok(());
            }
        }
        if host.update_state().ready == 0 {
            host.finish_state().mode = 7;
            return Ok(());
        }
        resource(host, 8, stack)?;
        let range = stack.fstp_m32();
        resource(host, 9, stack)?;
        let sample = stack.fstp_m32();
        if positive(stack, range) {
            let mut target = [0; 3];
            if host
                .target_2a8c0(&mut target, stack)
                .map_err(Tag2UpdateError::Host)?
            {
                let identity = host
                    .owner_identity_24(stack)
                    .map_err(Tag2UpdateError::Host)?;
                let origin = host
                    .owner_position_0c(identity, stack)
                    .map_err(Tag2UpdateError::Host)?;
                let mut difference = [0; 3];
                for i in (0..3).rev() {
                    stack.fld_m32(target[i]);
                    stack.fsub_m32(origin[i]);
                    difference[i] = stack.fstp_m32();
                }
                stack.fld_m32(range);
                let limit = if stack.fcomp_m32(0x7f7f_ffff) & C0 != 0 {
                    stack.fld_m32(range);
                    stack.fmul_m32(range);
                    stack.fstp_m32()
                } else {
                    0x7f7f_ffff
                };
                length_squared_3650(stack, difference);
                if stack.fcomp_m32(limit) & (C0 | C3) == 0 {
                    host.finish_state().mode = 7;
                    host.finish_state().charge = sample;
                    return Ok(());
                }
                resource(host, 10, stack)?;
                let angle_limit = stack.fst_m32();
                if stack.fcomp_m32(ZERO) & (C0 | C3) == 0 {
                    let row = host.update_state().row_cursor;
                    let cpt = binding(host, row)?.cpt;
                    let mut direction = direction_at(host, cpt, stack, mxcsr)?;
                    normalize_1d7b0(&mut difference, normalize_cell, &[0; 128], mxcsr);
                    normalize_1d7b0(&mut direction, normalize_cell, &[0; 128], mxcsr);
                    dot_15fe0(difference, direction, stack);
                    if stack.fcomp_m32(angle_limit) & (C0 | C3) != 0 {
                        host.finish_state().mode = 8;
                        host.finish_state().charge = sample;
                        return Ok(());
                    }
                    host.finish_state().mode = 1;
                }
                if positive(stack, sample) && positive(stack, host.finish_state().charge) {
                    if host.finish_state().mode == 1 {
                        stack.fld_m32(0x3a83_126f);
                        stack.fmul_m32(elapsed_ms);
                        stack.fsubr_m32(host.finish_state().charge);
                        host.finish_state().charge = stack.fstp_m32();
                    }
                    return Ok(());
                }
            } else if positive(stack, sample) {
                host.finish_state().mode = 2;
                host.finish_state().charge = sample;
                return Ok(());
            }
        }
        if host.update_state().mode_50 == 0 {
            host.finish_state().mode = 0;
            return Ok(());
        }
    }

    host.finish_state().mode = 3;
    resource(host, 9, stack)?;
    host.finish_state().charge = stack.fstp_m32();
    if host.authored_flags() & 0x0200_0000 == 0 {
        let cursor = host.update_state().row_cursor;
        if host
            .advance_2a190(cursor, stack, mxcsr, normalize_cell)
            .map_err(Tag2UpdateError::Host)?
            .al()
            == 0
        {
            return Ok(());
        }
        loop {
            let state = host.update_state();
            if state.row_count == 0 {
                return Err(Tag2UpdateError::ZeroRowCount);
            }
            state.row_cursor = state.row_cursor.wrapping_add(1) % state.row_count;
            let cursor = host.update_state().row_cursor;
            if binding(host, cursor)?.flags & 0x40 == 0 {
                break;
            }
        }
    } else {
        if host.update_state().row_count == 0 {
            return Ok(());
        }
        let mut row = 0_u32;
        let mut advanced = 0_u8;
        loop {
            if binding(host, row)?.flags & 0x40 == 0 {
                advanced |= host
                    .advance_2a190(row, stack, mxcsr, normalize_cell)
                    .map_err(Tag2UpdateError::Host)?
                    .al();
            }
            row = row.wrapping_add(1);
            if row >= host.update_state().row_count {
                break;
            }
        }
        if advanced == 0 {
            return Ok(());
        }
    }

    resource(host, 1, stack)?;
    if stack.fcomp_m32(ZERO) & (C0 | C3) == 0 {
        resource(host, 2, stack)?;
        if stack.fcomp_m32(host.update_state().threshold) & (C0 | C3) != 0 {
            resource(host, 2, stack)?;
            stack.fsubr_m32(host.update_state().threshold);
            host.update_state().threshold = stack.fstp_m32();
            resource(host, 1, stack)?;
            stack.fdivr_m32(host.update_state().threshold);
            host.update_state().duration_ms = stack.fstp_m32();
        }
    }
    resource(host, 3, stack)?;
    stack.fadd_m32(host.finish_state().start_ms);
    host.finish_state().mode = 4;
    host.update_state().deadline_ms = stack.fstp_m32();
    if host.update_state().mode_50 == 0x200 {
        host.update_state().mode_50 = 0;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
