//! Control.dll's automatic drive-state selection and timer update.

use super::{
    drive_state_matches_1000,
    queue::{build_drive_queue_4f50, DriveQueueError},
    routes::{solve_drive_route_19d0, DriveRouteError, DriveRouteGraph},
    DriveSelectionError,
};
use crate::control::pose::{
    activation::{ActivationAllocator, ActivationHistory},
    supports::{ActiveSupportContacts, SupportGroup, SupportState},
};
use crate::X87Stack;

const SENTINEL: u32 = 0x4974_2400;
const C0: u16 = 0x0100;

/// The physical record whose timer was addressed by Control.dll RVA 0x51c0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriveRecordSelection {
    Physical(u32),
    Fallback,
}

#[derive(Debug, PartialEq, Eq)]
pub enum DriveSelectorError<E> {
    Predicate(DriveSelectionError),
    MissingGroup(u32),
    Route(DriveRouteError),
    Queue(DriveQueueError<E>),
}

fn group(state: &SupportState, index: u32) -> Result<&SupportGroup, u32> {
    if index < state.physical_group_count {
        state.groups.get(index as usize).ok_or(index)
    } else {
        Ok(&state.fallback)
    }
}

fn decrease_timer<E>(
    state: &mut SupportState,
    index: u32,
) -> Result<DriveRecordSelection, DriveSelectorError<E>> {
    let (record, selection) = if index < state.physical_group_count {
        (
            state
                .groups
                .get_mut(index as usize)
                .ok_or(DriveSelectorError::MissingGroup(index))?,
            DriveRecordSelection::Physical(index),
        )
    } else {
        (&mut state.fallback, DriveRecordSelection::Fallback)
    };
    let timer = &mut record.words[0x94 / 4];
    if *timer != 0 && *timer != u32::MAX {
        *timer = timer.wrapping_sub(1);
    }
    Ok(selection)
}

/// Control.dll RVA 0x51c0. Check the active copy first, then scan eligible
/// physical records in index order and compare their live route costs. The
/// queue is rebuilt before the selected physical record's timer is decremented.
/// `graph.count` and `support.physical_group_count` represent the same owner
/// word at +0x394. `action` is the independent word at +0x1ac.
///
/// # Errors
/// Stops at the first inaccessible predicate, graph, queue or physical record.
/// Earlier queue, graph, allocator and x87 effects remain visible.
#[allow(clippy::too_many_arguments)]
pub fn select_drive_state_51c0<A: ActivationAllocator>(
    history: &mut ActivationHistory<ActiveSupportContacts>,
    support: &mut SupportState,
    graph: &mut DriveRouteGraph<'_>,
    linear: [u32; 3],
    angular: [u32; 3],
    action: u32,
    stack: &mut X87Stack,
    allocator: &mut A,
) -> Result<Option<DriveRecordSelection>, DriveSelectorError<A::Error>> {
    if history.current.words[1] & 1 == 0 {
        return Ok(None);
    }

    let contacts = history.current.contacts.rows(support).unwrap_or(&[]);
    let matches_current = drive_state_matches_1000(
        &history.current.words,
        linear,
        angular,
        contacts,
        &support.references,
        support.reference_count,
        action,
        stack,
    )
    .map_err(DriveSelectorError::Predicate)?;
    let mut destination = history.state_index;
    if !matches_current && support.group_count != 0 {
        let mut best = SENTINEL;
        let mut selected = 0;
        for index in 0..support.group_count {
            if index == history.state_index {
                continue;
            }
            let candidate = group(support, index).map_err(DriveSelectorError::MissingGroup)?;
            if candidate.words[1] & 1 == 0 {
                continue;
            }
            if !drive_state_matches_1000(
                &candidate.words,
                linear,
                angular,
                &candidate.members,
                &support.references,
                support.reference_count,
                action,
                stack,
            )
            .map_err(DriveSelectorError::Predicate)?
            {
                continue;
            }
            solve_drive_route_19d0(graph, history.state_index, index, stack)
                .map_err(DriveSelectorError::Route)?;
            if stack.fcom_m32(best) & C0 != 0 {
                best = stack.fstp_m32();
                selected = index;
            } else {
                stack.fstp_st0();
            }
        }
        stack.fld_m32(best);
        if stack.fcomp_m32(SENTINEL) & C0 != 0 {
            destination = selected;
        }
    }

    build_drive_queue_4f50(
        history,
        support.group_count,
        destination,
        1,
        graph,
        stack,
        allocator,
    )
    .map_err(DriveSelectorError::Queue)?;
    decrease_timer(support, destination).map(Some)
}

#[cfg(test)]
mod tests;
