//! Control.dll 0x102a0, prepare a detached part's motion record.

use super::impulse::DetachedArithmetic;
use super::queue::{append_11b50, DetachedQueue, QueueError};
use crate::control::detachment::matrix_column_d500;
use crate::ngi32::fast::normalize_length_1df50;
use crate::X87Stack;

const C0: u16 = 0x0100;
const C3: u16 = 0x4000;
const ONE: u32 = 0x3f80_0000;
const HALF: u32 = 0x3f00_0000;

/// Calls and live owner storage used by 0x102a0 and its 0x10760 recursion.
/// Provider addresses are 32-bit tokens in the owner's address space. They
/// remain valid across callbacks only while the underlying allocation lives.
pub trait ImpactHost {
    type Error;

    fn enabled(&mut self) -> u8;
    fn owner_class(&mut self) -> u32;
    fn clock(&mut self) -> Result<u32, Self::Error>;
    fn duration(&mut self) -> u32;
    fn provider_base(&mut self) -> u32;
    fn provider_count(&mut self) -> u32;
    fn provider_read(&mut self, address: u32) -> Result<u32, Self::Error>;
    fn provider_write(&mut self, address: u32, value: u32) -> Result<(), Self::Error>;
    fn scene(&mut self, fp: &mut DetachedArithmetic<'_>) -> Result<u32, Self::Error>;
    /// The receiver at owner +0x28, read after the scene callback.
    fn bounds_receiver(&mut self) -> u32;
    /// Receiver +0x10 writes the eight corners with [scene, ordinal] and mode 2.
    fn bounds(
        &mut self,
        receiver: u32,
        scene: u32,
        ordinal: u32,
        fp: &mut DetachedArithmetic<'_>,
    ) -> Result<[u32; 24], Self::Error>;
    /// The mesh receiver at owner +0x20.
    fn mesh(&mut self) -> u32;
    /// Mesh +0x10 returns the node's mode-2 matrix.
    fn node_pose(
        &mut self,
        mesh: u32,
        ordinal: u32,
        fp: &mut DetachedArithmetic<'_>,
    ) -> Result<[u32; 16], Self::Error>;
    /// Read the live 0x48-byte damage record by byte offset.
    fn damage_word(&mut self, damage: u32, offset: u32) -> Result<u32, Self::Error>;
    /// Dereference the descriptor currently stored at damage +0.
    fn damage_kind(&mut self, damage: u32) -> Result<u32, Self::Error>;
    fn motion_queue(&mut self) -> &mut DetachedQueue<0x88>;
    /// Mesh +0x20, after the provider flags have been updated.
    fn change_flags(
        &mut self,
        mesh: u32,
        ordinal: u32,
        mode: u32,
        mask: u32,
        fp: &mut DetachedArithmetic<'_>,
    ) -> Result<(), Self::Error>;
}

#[derive(Debug, PartialEq, Eq)]
pub enum ImpactError<E> {
    Host(E),
    Queue(QueueError),
}

fn provider<H: ImpactHost>(
    host: &mut H,
    ordinal: u32,
    field: u32,
) -> Result<u32, ImpactError<H::Error>> {
    let address = host
        .provider_base()
        .wrapping_add(ordinal.wrapping_mul(0x2c))
        .wrapping_add(field);
    host.provider_read(address).map_err(ImpactError::Host)
}

fn compare(stack: &mut X87Stack, a: u32, b: u32) -> u16 {
    stack.fld_m32(a);
    stack.fcomp_m32(b)
}

// Control.dll 0x121a0. Corners are emitted in the native order.
fn corners_121a0(low: [u32; 3], high: [u32; 3], stack: &mut X87Stack) -> [u32; 24] {
    const AXES: [[usize; 3]; 8] = [
        [0, 0, 0],
        [1, 0, 0],
        [1, 1, 0],
        [0, 1, 0],
        [0, 1, 1],
        [0, 0, 1],
        [1, 0, 1],
        [1, 1, 1],
    ];
    let mut result = [0; 24];
    for (corner, axes) in AXES.into_iter().enumerate() {
        for axis in 0..3 {
            stack.fld_m32(if axes[axis] == 0 {
                low[axis]
            } else {
                high[axis]
            });
            result[3 * corner + axis] = stack.fstp_m32();
        }
    }
    result
}

// Control.dll 0x12310. Unordered comparisons take the same branches as FCOMP.
fn expand_12310(bounds: &mut [u32; 24], point: [u32; 3], stack: &mut X87Stack) {
    let mut low = [bounds[0], bounds[1], bounds[2]];
    let mut high = [bounds[21], bounds[22], bounds[23]];
    for axis in 0..3 {
        if compare(stack, point[axis], low[axis]) & C0 != 0 {
            low[axis] = point[axis];
        }
    }
    for axis in 0..3 {
        if compare(stack, point[axis], high[axis]) & (C0 | C3) == 0 {
            high[axis] = point[axis];
        }
    }
    *bounds = corners_121a0(low, high, stack);
}

// Control.dll 0x10760. Each recursive call obtains its own scene and bounds.
fn subtree_10760<H: ImpactHost>(
    host: &mut H,
    ordinal: u32,
    fp: &mut DetachedArithmetic<'_>,
) -> Result<([u32; 24], u32), ImpactError<H::Error>> {
    let scene = host.scene(fp).map_err(ImpactError::Host)?;
    let receiver = host.bounds_receiver();
    let mut bounds = host
        .bounds(receiver, scene, ordinal, fp)
        .map_err(ImpactError::Host)?;
    let mut mass = provider(host, ordinal, 0x20)?;
    let mut child = ordinal.wrapping_add(1);
    while child < host.provider_count() {
        if provider(host, child, 4)? == ordinal && provider(host, child, 0x28)? & 0x10 == 0 {
            let (child_bounds, child_mass) = subtree_10760(host, child, fp)?;
            // The first three corners use 0x121a0 after updating the extremes.
            // The remaining five use 0x12310 in this order.
            for index in [0, 1, 2, 7, 4, 5, 3, 6] {
                let point = std::array::from_fn(|axis| child_bounds[3 * index + axis]);
                expand_12310(&mut bounds, point, fp.stack);
            }
            fp.stack.fld_m32(child_mass);
            fp.stack.fadd_m32(mass);
            mass = fp.stack.fstp_m32();
        }
        child = child.wrapping_add(1);
    }
    Ok((bounds, mass))
}

fn normalize(vector: [u32; 3], fp: &mut DetachedArithmetic<'_>) -> [u32; 3] {
    let mut memory = [0_u8; 12];
    for (bytes, value) in memory.chunks_exact_mut(4).zip(vector) {
        bytes.copy_from_slice(&value.to_le_bytes());
    }
    normalize_length_1df50(&mut memory, 0, fp.length_cell, fp.mxcsr, fp.stack);
    std::array::from_fn(|i| u32::from_le_bytes(memory[4 * i..4 * i + 4].try_into().unwrap()))
}

fn subtract(a: [u32; 3], b: [u32; 3], stack: &mut X87Stack) -> [u32; 3] {
    std::array::from_fn(|i| {
        stack.fld_m32(a[i]);
        stack.fsub_m32(b[i]);
        stack.fstp_m32()
    })
}

fn cross(a: [u32; 3], b: [u32; 3], stack: &mut X87Stack) -> [u32; 3] {
    std::array::from_fn(|i| {
        let j = (i + 1) % 3;
        let k = (i + 2) % 3;
        stack.fld_m32(a[j]);
        stack.fmul_m32(b[k]);
        stack.fld_m32(a[k]);
        stack.fmul_m32(b[j]);
        stack.fsubp_st1();
        stack.fstp_m32()
    })
}

fn put(row: &mut [u8; 0x88], offset: usize, value: u32) {
    row[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

// Control.dll 0x129d0. The remaining motion record bytes retain their values.
const fn initialize_motion_129d0(row: &mut [u8; 0x88]) -> &mut [u8; 0x88] {
    let offsets = [0x00, 0x04, 0x08, 0x14, 0x10, 0x0c, 0x20, 0x1c, 0x18];
    let mut word = 0;
    while word < offsets.len() {
        let mut byte = 0;
        while byte < 4 {
            row[offsets[word] + byte] = 0;
            byte += 1;
        }
        word += 1;
    }
    row
}

// Materialize the initialized row once. Its remaining bytes are the initial
// padding and zero fields used by the caller.
const EMPTY_MOTION_ROW: [u8; 0x88] = {
    let mut row = [0; 0x88];
    initialize_motion_129d0(&mut row);
    row
};

/// Control.dll 0x102a0. `damage` identifies the live 0x48-byte record.
/// Only its first 0x38 bytes are read, with the kind dereferenced after pose.
pub fn detach_102a0<H: ImpactHost>(
    host: &mut H,
    ordinal: u32,
    damage: u32,
    fp: &mut DetachedArithmetic<'_>,
) -> Result<bool, ImpactError<H::Error>> {
    if host.enabled() == 0 || host.owner_class() == 3 {
        return Ok(false);
    }
    let row_address = host
        .provider_base()
        .wrapping_add(ordinal.wrapping_mul(0x2c));
    let flags = host
        .provider_read(row_address.wrapping_add(0x28))
        .map_err(ImpactError::Host)?;
    if flags & 0x1ce != 0
        || host
            .provider_read(row_address.wrapping_add(4))
            .map_err(ImpactError::Host)?
            == u32::MAX
    {
        return Ok(false);
    }

    let (bounds, mass) = subtree_10760(host, ordinal, fp)?;
    let mut center = [0; 3];
    for i in (0..3).rev() {
        fp.stack.fld_m32(bounds[i]);
        fp.stack.fadd_m32(bounds[21 + i]);
        center[i] = fp.stack.fstp_m32();
    }
    for i in (0..3).rev() {
        fp.stack.fld_m32(center[i]);
        fp.stack.fmul_m32(HALF);
        center[i] = fp.stack.fstp_m32();
    }
    let divisor = if compare(fp.stack, mass, ONE) & (C0 | C3) == 0 {
        mass
    } else {
        ONE
    };
    let mut difference = [0; 3];
    for i in (0..3).rev() {
        fp.stack.fld_m32(center[i]);
        fp.stack.fsub_m32(
            host.damage_word(damage, 0x1c + 4 * i as u32)
                .map_err(ImpactError::Host)?,
        );
        difference[i] = fp.stack.fstp_m32();
    }
    let direction = normalize(difference, fp);
    fp.stack.fstp_st0();
    fp.stack
        .fld_m32(host.damage_word(damage, 0x34).map_err(ImpactError::Host)?);
    fp.stack.fmul_m32(0x3da3_d70a);
    fp.stack.fdiv_m32(divisor);
    let force = fp.stack.fstp_m32();

    let mesh = host.mesh();
    let matrix = host
        .node_pose(mesh, ordinal, fp)
        .map_err(ImpactError::Host)?;
    let position = matrix_column_d500(fp.stack, &matrix, 3);
    let pivot = subtract(center, position, fp.stack);
    let force_direction = if host.damage_kind(damage).map_err(ImpactError::Host)? == 2 {
        let mut values = [0; 3];
        for (i, value) in values.iter_mut().enumerate() {
            *value = host
                .damage_word(damage, 0x28 + 4 * i as u32)
                .map_err(ImpactError::Host)?;
        }
        values
    } else {
        let position = matrix_column_d500(fp.stack, &matrix, 3);
        let mut difference = [0; 3];
        for i in 0..3 {
            fp.stack.fld_m32(position[i]);
            fp.stack.fsub_m32(
                host.damage_word(damage, 0x1c + 4 * i as u32)
                    .map_err(ImpactError::Host)?,
            );
            difference[i] = fp.stack.fstp_m32();
        }
        let direction = normalize(difference, fp);
        fp.stack.fstp_st0();
        direction
    };
    let scaled_direction = std::array::from_fn(|i| {
        fp.stack.fld_m32(force_direction[i]);
        fp.stack.fmul_m32(force);
        fp.stack.fstp_m32()
    });
    let angular = cross(scaled_direction, direction, fp.stack);
    let axis = normalize(angular, fp);
    let length = fp.stack.fstp_m32();
    let force = if compare(fp.stack, force, 0x3cf5_c28f) & C0 != 0 {
        force
    } else {
        0x3cf5_c28f
    };
    fp.stack.fld_m32(force);
    let force = fp.stack.fst_m32();
    let length = if compare(fp.stack, length, 0x3c23_d70a) & C0 != 0 {
        length
    } else {
        0x3c23_d70a
    };
    // The first comparison consumes the still-live clamped force in ST(0).
    if fp.stack.fcomp_m32(0x3727_c5ac) & C0 != 0 && compare(fp.stack, length, 0x3727_c5ac) & C0 != 0
    {
        return Ok(false);
    }
    let rotate = compare(fp.stack, length, 0x38d1_b717) & (C0 | C3) == 0;
    let now = host.clock().map_err(ImpactError::Host)?;
    fp.stack.fld_m32(now);
    fp.stack.fst_m32();
    fp.stack.fld_m32(host.duration());
    fp.stack.fadd_st0_st(1);
    let deadline = fp.stack.fstp_m32();
    fp.stack.fstp_st0();
    let mut row = EMPTY_MOTION_ROW;
    put(&mut row, 0, now);
    for i in 0..3 {
        put(&mut row, 0x0c + 4 * i, axis[i]);
        put(&mut row, 0x18 + 4 * i, pivot[i]);
        fp.stack.fld_m32(direction[i]);
        fp.stack.fmul_m32(force);
        put(&mut row, 0x7c + 4 * i, fp.stack.fstp_m32());
    }
    fp.stack.fld_m32(length);
    put(&mut row, 8, fp.stack.fstp_m32());
    for (i, value) in matrix.into_iter().enumerate() {
        put(&mut row, 0x24 + 4 * i, value);
    }
    put(&mut row, 0x64, ordinal);
    row[0x68] = u8::from(rotate);
    put(&mut row, 0x6c, deadline);
    append_11b50(host.motion_queue(), &row).map_err(ImpactError::Queue)?;
    let flag_address = row_address.wrapping_add(0x28);
    let flags = host
        .provider_read(flag_address)
        .map_err(ImpactError::Host)?;
    host.provider_write(flag_address, flags | 0x40)
        .map_err(ImpactError::Host)?;
    let mesh = host.mesh();
    host.change_flags(mesh, ordinal, 0x100, 4, fp)
        .map_err(ImpactError::Host)?;
    Ok(true)
}

#[cfg(test)]
#[path = "impact/tests.rs"]
mod tests;
