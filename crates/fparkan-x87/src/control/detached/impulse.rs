//! Control.dll 0x13180, advance the detached-node motion queue.

use super::resize::resize_11dd0;
use super::{DetachedQueue, QueueError};
use crate::control::{
    camera::axis_angle_141c0,
    camera_motion::scale_vector_13a60,
    effect_basis::placement::{length_squared_3650, set_column_3780},
    support::SupportReply,
    vector::{add_13a10, negate_13a40},
};
use crate::ngi32::fast::{matrix_product_1c540, quaternion_matrix_1d830};
use crate::X87Stack;

const C0: u16 = 0x0100;
const C3: u16 = 0x4000;
const MILLISECONDS: u32 = 0x3a83_126f;
const PIVOT_THRESHOLD: u32 = 0x3586_37bd;
const IDENTITY: [u32; 16] = [
    0x3f80_0000,
    0,
    0,
    0,
    0,
    0x3f80_0000,
    0,
    0,
    0,
    0,
    0x3f80_0000,
    0,
    0,
    0,
    0,
    0x3f80_0000,
];

/// Floating-point state shared with the native calls.
pub struct DetachedArithmetic<'a> {
    pub stack: &'a mut X87Stack,
    pub mxcsr: &'a mut u32,
    pub length_cell: &'a mut u32,
}

/// Native interface calls and owner fields used by 0x13180. Tokens identify
/// the native objects and scalar cells without converting them to floats.
pub trait DetachedTickHost {
    type Error;

    fn queue(&mut self) -> &mut DetachedQueue<0x88>;
    fn extent(
        &mut self,
        mode: u32,
        out: &mut [u32; 4],
        fp: &mut DetachedArithmetic<'_>,
    ) -> Result<(), Self::Error>;
    fn gravity_ptr(&mut self, fp: &mut DetachedArithmetic<'_>) -> Result<u32, Self::Error>;
    fn read_scalar(&mut self, address: u32) -> Result<u32, Self::Error>;
    fn publish(
        &mut self,
        node: u32,
        mode: u32,
        matrix: &[u32; 16],
        fp: &mut DetachedArithmetic<'_>,
    ) -> Result<(), Self::Error>;
    fn scene(&mut self, fp: &mut DetachedArithmetic<'_>) -> Result<u32, Self::Error>;
    fn collider(
        &mut self,
        scene: u32,
        node: u32,
        mode: u32,
        out: &mut [u32; 4],
        options: &[u32; 4],
        fp: &mut DetachedArithmetic<'_>,
    ) -> Result<(), Self::Error>;
    fn query(
        &mut self,
        selector: u32,
        point: &[u32; 4],
        request: &[u32; 8],
        reply: &mut SupportReply,
        fp: &mut DetachedArithmetic<'_>,
    ) -> Result<u32, Self::Error>;
    fn provider_flags(&mut self, node: u32) -> Result<u32, Self::Error>;
    fn set_provider_flags(&mut self, node: u32, flags: u32) -> Result<(), Self::Error>;
    fn cascade(
        &mut self,
        first: u32,
        second: u32,
        fp: &mut DetachedArithmetic<'_>,
    ) -> Result<(), Self::Error>;
    fn owner_deadline(&mut self) -> u32;
    fn set_owner_deadline(&mut self, value: u32);
    fn extension(&mut self) -> u32;
}

#[derive(Debug, PartialEq, Eq)]
pub enum DetachedTickError<E> {
    Callback(E),
    Queue(QueueError),
    /// A callback moved the backing allocation while native code retained a
    /// pointer into the old allocation.
    Reallocated {
        rva: u32,
        index: u32,
    },
    /// A successful query did not initialize the hit height it returned.
    UninitializedHit {
        rva: u32,
    },
}

fn word(row: &[u8; 0x88], offset: usize) -> u32 {
    u32::from_le_bytes(row[offset..offset + 4].try_into().unwrap())
}

fn put(row: &mut [u8; 0x88], offset: usize, value: u32) {
    row[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn triple(row: &[u8; 0x88], offset: usize) -> [u32; 3] {
    std::array::from_fn(|i| word(row, offset + 4 * i))
}

fn matrix(row: &[u8; 0x88]) -> [u32; 16] {
    std::array::from_fn(|i| word(row, 0x24 + 4 * i))
}

fn backing(queue: &DetachedQueue<0x88>) -> usize {
    queue.rows.as_ptr() as usize
}

fn row_at<E>(
    queue: &mut DetachedQueue<0x88>,
    address: usize,
    index: u32,
    rva: u32,
) -> Result<&mut [u8; 0x88], DetachedTickError<E>> {
    if backing(queue) != address {
        return Err(DetachedTickError::Reallocated { rva, index });
    }
    let row = queue
        .rows
        .get_mut(index as usize)
        .ok_or(DetachedTickError::Queue(QueueError::UnbackedDestination {
            rva,
            index,
        }))?;
    if !row.fully_initialized {
        return Err(DetachedTickError::Queue(QueueError::IncompleteRow {
            rva,
            index,
        }));
    }
    Ok(&mut row.bytes)
}

// Ngi32.dll 0x1c540. Intermediate products may use aligned temporaries.
// The final product always has different destination and source residues.
fn product<const OUTPUT: u32>(
    left: [u32; 16],
    right: [u32; 16],
    fp: &mut DetachedArithmetic<'_>,
) -> [u32; 16] {
    let mut memory = [0_u8; 196];
    for (slot, value) in memory[..64].chunks_exact_mut(4).zip(left) {
        slot.copy_from_slice(&value.to_le_bytes());
    }
    for (slot, value) in memory[64..128].chunks_exact_mut(4).zip(right) {
        slot.copy_from_slice(&value.to_le_bytes());
    }
    matrix_product_1c540(&mut memory, OUTPUT, 0, 64, fp.mxcsr, fp.stack);
    let start = OUTPUT as usize;
    std::array::from_fn(|i| {
        u32::from_le_bytes(memory[start + 4 * i..start + 4 + 4 * i].try_into().unwrap())
    })
}

fn rotated_matrix(row: &[u8; 0x88], angle: u32, fp: &mut DetachedArithmetic<'_>) -> [u32; 16] {
    let quaternion = axis_angle_141c0(angle, triple(row, 0x0c), fp.stack);
    let mut memory = [0_u8; 80];
    for (slot, value) in memory[..16].chunks_exact_mut(4).zip(quaternion) {
        slot.copy_from_slice(&value.to_le_bytes());
    }
    quaternion_matrix_1d830(&mut memory, 0, 16, fp.mxcsr, fp.stack);
    let rotation = std::array::from_fn(|i| {
        u32::from_le_bytes(memory[16 + 4 * i..20 + 4 * i].try_into().unwrap())
    });

    let pivot = triple(row, 0x18);
    length_squared_3650(fp.stack, pivot);
    if fp.stack.fcomp_m32(PIVOT_THRESHOLD) & C0 != 0 {
        return product::<132>(matrix(row), rotation, fp);
    }
    let negative = negate_13a40(pivot, fp.stack);
    let mut minus = IDENTITY;
    let mut plus = IDENTITY;
    set_column_3780(&mut minus, 3, negative);
    set_column_3780(&mut plus, 3, pivot);
    let rotated_minus = product::<128>(rotation, minus, fp);
    let pivoted = product::<128>(plus, rotated_minus, fp);
    product::<132>(matrix(row), pivoted, fp)
}

// 0x13214..0x133f5. The time and displacement stores precede publication.
fn advance_row(
    row: &mut [u8; 0x88],
    now: u32,
    gravity: u32,
    fp: &mut DetachedArithmetic<'_>,
) -> [u32; 16] {
    fp.stack.fld_m32(now);
    fp.stack.fsub_m32(word(row, 0));
    let dt = fp.stack.fstp_m32();
    put(row, 0, now);
    let mut result = if row[0x68] != 0 {
        fp.stack.fld_m32(dt);
        fp.stack.fmul_m32(word(row, 8));
        fp.stack.fadd_m32(word(row, 4));
        let angle = fp.stack.fst_m32();
        let stored = fp.stack.fstp_m32();
        put(row, 4, stored);
        rotated_matrix(row, angle, fp)
    } else {
        matrix(row)
    };
    fp.stack.fld_m32(dt);
    fp.stack.fmul_m32(MILLISECONDS);
    fp.stack.fmul_m32(MILLISECONDS);
    fp.stack.fmul_m32(gravity);
    fp.stack.fsubr_m32(word(row, 0x84));
    let vertical = fp.stack.fstp_m32();
    put(row, 0x84, vertical);
    let step = scale_vector_13a60(fp.stack, triple(row, 0x7c), dt);
    let mut displacement = triple(row, 0x70);
    add_13a10(&mut displacement, step, fp.stack);
    for (i, value) in displacement.into_iter().enumerate() {
        put(row, 0x70 + 4 * i, value);
    }
    for i in 0..3 {
        fp.stack.fld_m32(result[4 * i + 3]);
        fp.stack.fadd_m32(displacement[i]);
        result[4 * i + 3] = fp.stack.fstp_m32();
    }
    result
}

// Control.dll RVA 0x13f60. Only the first six words belong to this constructor.
fn initialize_query_13f60(request: &mut [u32; 8], fields: [u32; 6]) {
    request[..6].copy_from_slice(&fields);
}

/// Control.dll RVA 0x13180. Interface calls may change the queue or the
/// deadline, so the native retained row address is checked at each reread.
pub fn advance_detached_13180<H: DetachedTickHost>(
    host: &mut H,
    now: u32,
    fp: &mut DetachedArithmetic<'_>,
) -> Result<(), DetachedTickError<H::Error>> {
    let mut extent = [0; 4];
    host.extent(2, &mut extent, fp)
        .map_err(DetachedTickError::Callback)?;
    let gravity_ptr = host.gravity_ptr(fp).map_err(DetachedTickError::Callback)?;
    let gravity = host
        .read_scalar(gravity_ptr)
        .map_err(DetachedTickError::Callback)?;
    let mut position = host.queue().count;
    let mut maximum = 0;
    let mut removed = false;
    let mut reply = SupportReply {
        key: [0; 5],
        hit: [None; 3],
        distance: None,
    };
    while position != 0 {
        let index = position - 1;
        let address = backing(host.queue());
        let row = row_at(host.queue(), address, index, 0x13222)?;
        let node = word(row, 0x64);
        let result = advance_row(row, now, gravity, fp);
        host.publish(node, 2, &result, fp)
            .map_err(DetachedTickError::Callback)?;
        let scene = host.scene(fp).map_err(DetachedTickError::Callback)?;
        let mut point = [0; 4];
        let options = [0xfff, 0, 0, 1];
        host.collider(scene, node, 2, &mut point, &options, fp)
            .map_err(DetachedTickError::Callback)?;
        let mut request = [0; 8];
        reply.key = [0, 0xffff_fffe, u32::MAX, u32::MAX, u32::MAX];
        initialize_query_13f60(&mut request, [0xa, 0, 0, 0, 0, 8]);
        let deadline = word(row_at(host.queue(), address, index, 0x13494)?, 0x6c);
        fp.stack.fld_m32(deadline);
        let mut expires = fp.stack.fcomp_m32(now) & (C0 | C3) != 0;
        if !expires {
            if host
                .query(2, &point, &request, &mut reply, fp)
                .map_err(DetachedTickError::Callback)?
                != 0
            {
                fp.stack.fld_m32(point[2]);
                fp.stack.fsub_m32(point[3]);
                expires = fp.stack.fcomp_m32(
                    reply.hit[2].ok_or(DetachedTickError::UninitializedHit { rva: 0x134d0 })?,
                ) & C0
                    != 0;
            }
        }
        if expires {
            let queue = host.queue();
            let count = queue.count;
            if index.wrapping_add(1) < count {
                if count as usize > queue.rows.len() {
                    return Err(DetachedTickError::Queue(QueueError::UnbackedPrefix {
                        rva: 0x13180,
                        count,
                    }));
                }
                queue
                    .rows
                    .copy_within(index as usize + 1..count as usize, index as usize);
            }
            resize_11dd0(queue, count.wrapping_sub(1)).map_err(DetachedTickError::Queue)?;
            removed = true;
            let flags = host
                .provider_flags(node)
                .map_err(DetachedTickError::Callback)?;
            host.set_provider_flags(node, flags & !0x40)
                .map_err(DetachedTickError::Callback)?;
            let flags = host
                .provider_flags(node)
                .map_err(DetachedTickError::Callback)?;
            host.set_provider_flags(node, flags | 0x100)
                .map_err(DetachedTickError::Callback)?;
        } else {
            // The deadline is loaded again after the world query.
            let deadline = word(row_at(host.queue(), address, index, 0x134db)?, 0x6c);
            fp.stack.fld_m32(deadline);
            let deadline = fp.stack.fstp_m32();
            fp.stack.fld_m32(maximum);
            if fp.stack.fcomp_m32(deadline) & (C0 | C3) != 0 {
                maximum = deadline;
            }
        }
        position -= 1;
    }
    if removed {
        host.cascade(0, 1, fp)
            .map_err(DetachedTickError::Callback)?;
    }
    let deadline = host.owner_deadline();
    fp.stack.fld_m32(deadline);
    if fp.stack.fcomp_m32(0) & (C0 | C3) == 0 {
        fp.stack.fild_m64(i64::from(host.extension()));
        fp.stack.fadd_m32(maximum);
        let extended = fp.stack.fstp_m32();
        let current = host.owner_deadline();
        fp.stack.fld_m32(current);
        let selected = if fp.stack.fcomp_m32(extended) & (C0 | C3) != 0 {
            extended
        } else {
            host.owner_deadline()
        };
        host.set_owner_deadline(selected);
    }
    Ok(())
}

#[cfg(test)]
#[path = "impulse/tests.rs"]
mod tests;
