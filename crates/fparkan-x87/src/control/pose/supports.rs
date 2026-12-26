//! Control.dll support contact initialization and phase limits.

use super::activation::{fallback_activation_words_01220, ActivationRecord};
use crate::control::camera::points::{
    try_evaluate_point_1b4f0, CameraPoint, PointArithmetic, PointError, PointOutputs,
};
use crate::X87Stack;

const ZERO: u32 = 0;
const ONE: u32 = 0x3f80_0000;
const HEIGHT_LIMIT: u32 = 0x3dcc_cccd;
const DIRECTION_LIMIT: u32 = 0x3d4c_cccd;
const DEFAULT_KEY: [u32; 5] = [0, 0xffff_fffe, u32::MAX, u32::MAX, u32::MAX];
const C0: u16 = 0x0100;

/// Owner fields used by Control.dll RVA 0x19df0.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SupportState {
    pub default_key: [u32; 5],     // +0xa4
    pub contact_count: u32,        // +0x38c
    pub group_count: u32,          // +0x388
    pub physical_group_count: u32, // +0x394
    pub groups: Vec<SupportGroup>, // +0x39c
    pub fallback: SupportGroup,    // +0x3ac
    /// All allocated slots, including those beyond reference_count.
    pub references: Vec<SupportReference>, // +0xc4
    pub reference_count: u32,      // +0xc8
    pub reference_capacity: u32,   // +0xcc
    pub scale: [u32; 3],           // +0x53c
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SupportGroup {
    /// The physical record at +0x00..+0x98, including the remaining time at +0x94.
    pub words: [u32; 39],
    /// The last word can retain authored bits when the contact count is zero.
    pub raw_contact_word: Option<u32>, // +0x9c
    pub members: Vec<SupportMember>, // +0x9c
}

impl SupportGroup {
    /// The inline fallback initialized by Control.dll RVA 0x1220.
    pub fn fallback_01220() -> Self {
        Self {
            words: fallback_activation_words_01220(),
            raw_contact_word: Some(0),
            members: Vec::new(),
        }
    }

    pub fn endpoints(&self) -> [[u32; 2]; 2] {
        let words = &self.words;
        [[words[3], words[4]], [words[5], words[6]]]
    }

    /// Delta, length and base for both samples at +0x58..+0x8c.
    pub fn result(&self) -> &[u32; 14] {
        self.words[0x58 / 4..0x90 / 4].try_into().unwrap()
    }
}

/// The actual final word copied from a state record into owner +0x19c.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActiveSupportContacts {
    Group(u32),
    Raw(u32),
}

impl ActiveSupportContacts {
    pub fn rows(self, support: &SupportState) -> Option<&[SupportMember]> {
        match self {
            Self::Group(index) => support
                .groups
                .get(index as usize)
                .map(|group| group.members.as_slice()),
            Self::Raw(_) => None,
        }
    }
}

impl SupportState {
    /// Read the state selected for the 40-word copy at +0x3197e or +0xc37a.
    pub fn active_record(
        &self,
        selection: Option<u32>,
    ) -> Option<ActivationRecord<ActiveSupportContacts>> {
        let (group, contacts) = if let Some(index) = selection {
            let group = self.groups.get(index as usize)?;
            let contacts = if self.contact_count == 0 {
                ActiveSupportContacts::Raw(group.raw_contact_word?)
            } else {
                ActiveSupportContacts::Group(index)
            };
            (group, contacts)
        } else {
            let group = &self.fallback;
            (group, ActiveSupportContacts::Raw(group.raw_contact_word?))
        };
        Some(ActivationRecord {
            words: group.words,
            contacts,
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SupportMember {
    /// CPT index, flags, the unchanged third word, and the Z offset.
    pub words: [u32; 4],
}

/// The global CPT link and the raw authored CPT node can differ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SupportPoint {
    pub point: CameraPoint,
    pub authored_node_08: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SupportReference {
    /// The native 0x5c-byte record. The high byte of the final word is padding.
    pub words: [u32; 23],
}

/// Bytes of the caller's uninitialized local that 0x1b6a0 copies to a
/// reference record. These survive each iteration of 0x19df0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SupportScratch {
    pub retained: [u32; 6], // +0x28..+0x3c
    pub tail: u32,          // +0x54
}

/// Virtual calls and allocation at the native call boundaries.
pub trait SupportsHost {
    type Error;

    fn set_endpoints(
        &mut self,
        first: [u32; 2],
        second: [u32; 2],
        stack: &mut X87Stack,
        mxcsr: &mut u32,
        cell: &mut u32,
    ) -> Result<(), Self::Error>;
    fn set_sample(
        &mut self,
        first: u32,
        second: u32,
        stack: &mut X87Stack,
        mxcsr: &mut u32,
        cell: &mut u32,
    ) -> Result<(), Self::Error>;
    fn query_pivot(
        &mut self,
        out: &mut [u32; 3],
        stack: &mut X87Stack,
        mxcsr: &mut u32,
        cell: &mut u32,
    ) -> Result<(), Self::Error>;
    fn node_flags(&mut self, node: u32, stack: &mut X87Stack) -> Result<u32, Self::Error>;
    fn set_node_flags(
        &mut self,
        node: u32,
        mode: u32,
        mask: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error>;
    fn lookup_point(&mut self, id: u32) -> Result<Option<SupportPoint>, Self::Error>;
    fn node_matrix(
        &mut self,
        node: u32,
        mode: u32,
        stack: &mut X87Stack,
        mxcsr: &mut u32,
        cell: &mut u32,
    ) -> Result<Option<[u32; 16]>, Self::Error>;
    /// Return raw slots from the native allocation, or None on allocation failure.
    fn allocate_references(
        &mut self,
        capacity: u32,
    ) -> Result<Option<Vec<SupportReference>>, Self::Error>;
}

#[derive(Debug, PartialEq, Eq)]
pub enum SupportsError<E> {
    Host(E),
    Point(PointError),
    MissingGroup(u32),
    MissingMember { group: Option<u32>, member: u32 },
    MissingPoint(u32),
    ReferenceStorage { index: u32, capacity: u32 },
    AllocationSize { requested: u32, supplied: usize },
}

impl<E> From<PointError> for SupportsError<E> {
    fn from(error: PointError) -> Self {
        Self::Point(error)
    }
}

fn group_mut<E>(
    state: &mut SupportState,
    index: u32,
) -> Result<&mut SupportGroup, SupportsError<E>> {
    if index < state.physical_group_count {
        state
            .groups
            .get_mut(index as usize)
            .ok_or(SupportsError::MissingGroup(index))
    } else {
        Ok(&mut state.fallback)
    }
}

fn member<E>(
    state: &SupportState,
    group: u32,
    index: u32,
) -> Result<SupportMember, SupportsError<E>> {
    let (selected, group_id) = if group < state.physical_group_count {
        (
            state
                .groups
                .get(group as usize)
                .ok_or(SupportsError::MissingGroup(group))?,
            Some(group),
        )
    } else {
        (&state.fallback, None)
    };
    selected
        .members
        .get(index as usize)
        .copied()
        .ok_or(SupportsError::MissingMember {
            group: group_id,
            member: index,
        })
}

/// Control.dll RVA 0x1b730. A failed allocation leaves the old backing in
/// place and still writes the requested count.
fn resize_references<H: SupportsHost>(
    state: &mut SupportState,
    count: u32,
    host: &mut H,
) -> Result<(), SupportsError<H::Error>> {
    let capacity = count.wrapping_sub(count & 1).wrapping_add(2);
    if capacity > state.reference_capacity {
        if let Some(mut slots) = host
            .allocate_references(capacity)
            .map_err(SupportsError::Host)?
        {
            if slots.len() != capacity as usize {
                return Err(SupportsError::AllocationSize {
                    requested: capacity,
                    supplied: slots.len(),
                });
            }
            for slot in &mut slots {
                slot.words[..9].fill(0);
                slot.words[1] = u32::MAX;
                slot.words[2] = u32::MAX;
                slot.words[16..21].copy_from_slice(&DEFAULT_KEY);
                slot.words[22] = (slot.words[22] & 0xff00_0000) | 0x0000_0100;
            }
            for index in 0..state.reference_count {
                let old = state.references.get(index as usize).copied().ok_or(
                    SupportsError::ReferenceStorage {
                        index,
                        capacity: state.reference_capacity,
                    },
                )?;
                let target = slots
                    .get_mut(index as usize)
                    .ok_or(SupportsError::ReferenceStorage { index, capacity })?;
                *target = old;
            }
            state.references = slots;
            state.reference_capacity = capacity;
        }
    }
    state.reference_count = count;
    Ok(())
}

fn point_position<H: SupportsHost>(
    point: CameraPoint,
    scale: [u32; 3],
    direction: bool,
    stack: &mut X87Stack,
    mxcsr: &mut u32,
    cell: &mut u32,
    host: &mut H,
) -> Result<([u32; 3], [u32; 3]), SupportsError<H::Error>> {
    let mut memory = [0_u8; 88];
    try_evaluate_point_1b4f0(
        point,
        scale,
        0,
        PointOutputs {
            position: Some(64),
            direction: direction.then_some(76),
        },
        &mut memory,
        PointArithmetic { stack, mxcsr },
        |node, mode, memory, stack, mxcsr| {
            let matrix = host
                .node_matrix(node, mode, stack, mxcsr, cell)
                .map_err(SupportsError::Host)?;
            if let Some(matrix) = matrix {
                for (bytes, word) in memory[..64].chunks_exact_mut(4).zip(matrix) {
                    bytes.copy_from_slice(&word.to_le_bytes());
                }
                Ok::<_, SupportsError<H::Error>>(Some(0))
            } else {
                Ok(None)
            }
        },
    )?;
    let read = |offset: usize| {
        std::array::from_fn(|i| {
            u32::from_le_bytes(
                memory[offset + i * 4..offset + i * 4 + 4]
                    .try_into()
                    .unwrap(),
            )
        })
    };
    Ok((read(64), read(76)))
}

/// Control.dll uses an extended sum of X², Y² and Z² before the binary32 store.
fn support_length(delta: [u32; 3], stack: &mut X87Stack) -> u32 {
    stack.fld_m32(delta[2]);
    stack.fld_m32(delta[1]);
    stack.fld_m32(delta[0]);
    stack.fld_st(0);
    stack.fmul_st0_st1();
    stack.fld_st(2);
    stack.fmul_st0_st3();
    stack.faddp_st1();
    stack.fld_st(3);
    stack.fmul_st0_st4();
    stack.faddp_st1();
    stack.fsqrt();
    stack.fstp_st3();
    stack.fstp_st0();
    stack.fstp_st0();
    stack.fstp_m32()
}

fn sample_delta(start: [u32; 3], end: [u32; 3], stack: &mut X87Stack) -> [u32; 7] {
    let mut result = [0; 7];
    for i in 0..3 {
        stack.fld_m32(end[i]);
        stack.fsub_m32(start[i]);
        result[i] = stack.fstp_m32();
    }
    result[3] = support_length([result[0], result[1], result[2]], stack);
    result[4..7].copy_from_slice(&start);
    result
}

/// Control.dll RVA 0x19df0. The first pass captures contact positions. The
/// second pass samples both endpoints and updates the contact flags and offsets.
///
/// # Errors
/// Missing bindings or a failed host call stop at the corresponding native
/// access. Earlier writes and virtual calls remain visible.
pub fn update_supports_19df0<H: SupportsHost>(
    state: &mut SupportState,
    scratch: &SupportScratch,
    stack: &mut X87Stack,
    mxcsr: &mut u32,
    cell: &mut u32,
    host: &mut H,
) -> Result<(), SupportsError<H::Error>> {
    update_supports_with_trace_19df0(state, scratch, stack, mxcsr, cell, host, |_| {})
}

/// State immediately after the contact CPT evaluation at 0x1a2da.
pub struct SupportsCheckpoint<'a> {
    pub group: u32,
    pub contact: u32,
    pub member: &'a SupportMember,
    pub reference: &'a SupportReference,
    pub pivot_z: u32,
    pub position: [u32; 3],
    pub direction: [u32; 3],
    pub stack: &'a X87Stack,
}

/// The trace is observational and runs before the contact flags are changed.
pub fn update_supports_with_trace_19df0<H: SupportsHost>(
    state: &mut SupportState,
    scratch: &SupportScratch,
    stack: &mut X87Stack,
    mxcsr: &mut u32,
    cell: &mut u32,
    host: &mut H,
    mut trace: impl FnMut(SupportsCheckpoint<'_>),
) -> Result<(), SupportsError<H::Error>> {
    host.set_endpoints([ZERO; 2], [ZERO; 2], stack, mxcsr, cell)
        .map_err(SupportsError::Host)?;
    host.set_sample(ZERO, ZERO, stack, mxcsr, cell)
        .map_err(SupportsError::Host)?;
    let mut root = [ZERO; 3];
    host.query_pivot(&mut root, stack, mxcsr, cell)
        .map_err(SupportsError::Host)?;
    state.default_key = DEFAULT_KEY;
    resize_references(state, 0, host)?;

    for index in 0..state.contact_count {
        let source_index = member(state, 0, index)?.words[0];
        let first = host
            .lookup_point(source_index)
            .map_err(SupportsError::Host)?
            .ok_or(SupportsError::MissingPoint(source_index))?;
        let restore = host
            .node_flags(first.point.node, stack)
            .map_err(SupportsError::Host)?
            & 8
            != 0;
        if restore {
            host.set_node_flags(first.point.node, 1, 8, stack)
                .map_err(SupportsError::Host)?;
        }
        let point = host
            .lookup_point(source_index)
            .map_err(SupportsError::Host)?
            .ok_or(SupportsError::MissingPoint(source_index))?;
        let _ = host
            .node_matrix(point.authored_node_08, 0, stack, mxcsr, cell)
            .map_err(SupportsError::Host)?;
        let point = host
            .lookup_point(source_index)
            .map_err(SupportsError::Host)?
            .ok_or(SupportsError::MissingPoint(source_index))?;
        let (position, _) =
            point_position(point.point, state.scale, false, stack, mxcsr, cell, host)?;
        let mut translated = [0; 3];
        for axis in 0..3 {
            stack.fld_m32(position[axis]);
            stack.fadd_m32(root[axis]);
            translated[axis] = stack.fstp_m32();
        }
        resize_references(state, index.wrapping_add(1), host)?;
        let slot =
            state
                .references
                .get_mut(index as usize)
                .ok_or(SupportsError::ReferenceStorage {
                    index,
                    capacity: state.reference_capacity,
                })?;
        let mut record = [0; 23];
        record[1] = first.point.node;
        record[2] = u32::MAX;
        record[3..6].copy_from_slice(&translated);
        record[9] = source_index;
        record[10..16].copy_from_slice(&scratch.retained);
        record[16..21].copy_from_slice(&DEFAULT_KEY);
        record[21] = scratch.tail;
        record[22] = (slot.words[22] & 0xff00_0000) | 0x0000_0100;
        slot.words = record;
        if restore {
            host.set_node_flags(first.point.node, 0, 8, stack)
                .map_err(SupportsError::Host)?;
        }
    }

    for group_index in 0..state.group_count {
        let endpoints = group_mut(state, group_index)?.endpoints();
        host.set_endpoints(endpoints[0], endpoints[1], stack, mxcsr, cell)
            .map_err(SupportsError::Host)?;
        let mut end_z = ZERO;
        for sample in 0..2 {
            let weight = if sample == 0 { ZERO } else { ONE };
            host.set_sample(ZERO, weight, stack, mxcsr, cell)
                .map_err(SupportsError::Host)?;
            let mut start = [ZERO; 3];
            host.query_pivot(&mut start, stack, mxcsr, cell)
                .map_err(SupportsError::Host)?;
            host.set_sample(ONE, weight, stack, mxcsr, cell)
                .map_err(SupportsError::Host)?;
            let mut end = [ZERO; 3];
            host.query_pivot(&mut end, stack, mxcsr, cell)
                .map_err(SupportsError::Host)?;
            end_z = end[2];
            let result = sample_delta(start, end, stack);
            let start = 0x58 / 4 + sample * 7;
            group_mut(state, group_index)?.words[start..start + 7].copy_from_slice(&result);
        }
        for contact in 0..state.contact_count {
            let old = member(state, group_index, contact)?;
            let source_index = old.words[0];
            let reference = state.references.get(contact as usize).copied().ok_or(
                SupportsError::ReferenceStorage {
                    index: contact,
                    capacity: state.reference_capacity,
                },
            )?;
            let point = host
                .lookup_point(source_index)
                .map_err(SupportsError::Host)?
                .ok_or(SupportsError::MissingPoint(source_index))?;
            let (position, direction) =
                point_position(point.point, state.scale, true, stack, mxcsr, cell, host)?;
            trace(SupportsCheckpoint {
                group: group_index,
                contact,
                member: &old,
                reference: &reference,
                pivot_z: end_z,
                position,
                direction,
                stack,
            });

            // FCOM zero, conditional FCHS, FCOMP the native height limit.
            stack.fld_m32(position[2]);
            stack.fadd_m32(end_z);
            stack.fsub_m32(reference.words[5]);
            if stack.fcom_m32(ZERO) & C0 != 0 {
                stack.fchs();
            }
            let near = stack.fcomp_m32(HEIGHT_LIMIT) & C0 != 0;
            let group_id = (group_index < state.physical_group_count).then_some(group_index);
            let group = group_mut(state, group_index)?;
            let row =
                group
                    .members
                    .get_mut(contact as usize)
                    .ok_or(SupportsError::MissingMember {
                        group: group_id,
                        member: contact,
                    })?;
            let flags = &mut row.words[1];
            if *flags & 0x10 != 0 {
                if near {
                    *flags |= 1;
                } else {
                    *flags &= !1;
                }
            }
            if near {
                *flags |= 0x1000;
            }
            if *flags & 0x20 != 0 {
                stack.fld_m32(direction[2]);
                let positive = stack.fcomp_m32(ZERO) & 0x4100 == 0;
                let aligned = if positive {
                    stack.fld_m32(ONE);
                    stack.fsub_m32(direction[2]);
                    stack.fcomp_m32(DIRECTION_LIMIT) & C0 != 0
                } else {
                    false
                };
                if aligned {
                    *flags |= 2;
                } else {
                    *flags &= !2;
                }
            }
            let set_flag = *flags & 2 != 0;
            if *flags & 1 != 0 {
                stack.fld_m32(reference.words[5]);
                stack.fsub_m32(position[2]);
                stack.fsub_m32(end_z);
                row.words[3] = stack.fstp_m32();
            }
            if set_flag {
                let point = host
                    .lookup_point(source_index)
                    .map_err(SupportsError::Host)?
                    .ok_or(SupportsError::MissingPoint(source_index))?;
                host.set_node_flags(point.authored_node_08, 0, 0x10, stack)
                    .map_err(SupportsError::Host)?;
            }
        }
    }

    host.set_endpoints([ZERO; 2], [ZERO; 2], stack, mxcsr, cell)
        .map_err(SupportsError::Host)?;
    host.set_sample(ZERO, ONE, stack, mxcsr, cell)
        .map_err(SupportsError::Host)?;
    Ok(())
}

#[cfg(test)]
mod tests;
