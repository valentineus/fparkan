//! Control.dll's live incoming-edge route solver.

use crate::X87Stack;

const SENTINEL: u32 = 0x4974_2400;
const C0: u16 = 0x0100;
const C3: u16 = 0x4000;

/// The graph and its mutable workspace, as addressed by Control.dll RVA 0x19d0.
pub struct DriveRouteGraph<'a> {
    pub count: u32,
    /// Row-major incoming costs, indexed by destination and then source.
    pub incoming: &'a [u32],
    pub predecessors: &'a mut [u32],
    pub distances: &'a mut [u32],
    pub visited: &'a mut [u8],
}

/// The first inaccessible native graph read or write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DriveRouteError {
    pub rva: u32,
    pub kind: DriveRouteErrorKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriveRouteErrorKind {
    InvalidDestination { destination: u32, count: u32 },
    MissingIncoming { index: u32 },
    MissingPredecessor { index: u32 },
    MissingDistance { index: u32 },
    MissingVisited { index: u32 },
}

impl DriveRouteGraph<'_> {
    fn incoming_word(&self, index: u32, rva: u32) -> Result<u32, DriveRouteError> {
        self.incoming
            .get(index as usize)
            .copied()
            .ok_or(DriveRouteError {
                rva,
                kind: DriveRouteErrorKind::MissingIncoming { index },
            })
    }

    fn distance(&self, index: u32, rva: u32) -> Result<u32, DriveRouteError> {
        self.distances
            .get(index as usize)
            .copied()
            .ok_or(DriveRouteError {
                rva,
                kind: DriveRouteErrorKind::MissingDistance { index },
            })
    }

    fn set_distance(&mut self, index: u32, value: u32, rva: u32) -> Result<(), DriveRouteError> {
        let slot = self
            .distances
            .get_mut(index as usize)
            .ok_or(DriveRouteError {
                rva,
                kind: DriveRouteErrorKind::MissingDistance { index },
            })?;
        *slot = value;
        Ok(())
    }

    fn set_predecessor(&mut self, index: u32, value: u32, rva: u32) -> Result<(), DriveRouteError> {
        let slot = self
            .predecessors
            .get_mut(index as usize)
            .ok_or(DriveRouteError {
                rva,
                kind: DriveRouteErrorKind::MissingPredecessor { index },
            })?;
        *slot = value;
        Ok(())
    }

    fn is_visited(&self, index: u32) -> Result<bool, DriveRouteError> {
        self.visited
            .get(index as usize)
            .map(|&v| v != 0)
            .ok_or(DriveRouteError {
                rva: 0x1a7d,
                kind: DriveRouteErrorKind::MissingVisited { index },
            })
    }

    fn mark_visited(&mut self, index: u32, value: u8, rva: u32) -> Result<(), DriveRouteError> {
        let slot = self
            .visited
            .get_mut(index as usize)
            .ok_or(DriveRouteError {
                rva,
                kind: DriveRouteErrorKind::MissingVisited { index },
            })?;
        *slot = value;
        Ok(())
    }
}

// x86 IMUL and the subsequent scaled addressing use the low 32 bits.
fn matrix_index(row: u32, count: u32, column: u32) -> u32 {
    row.wrapping_mul(count).wrapping_add(column) & 0x3fff_ffff
}

/// Control.dll RVA 0x19d0. Leaves the selected cost in ST(0), including when
/// no reachable source exists. The caller owns that stack entry.
///
/// # Errors
/// Stops at the first inaccessible graph element. Earlier workspace writes
/// and x87 changes remain visible. With zero states no graph element is read.
pub fn solve_drive_route_19d0(
    graph: &mut DriveRouteGraph<'_>,
    source: u32,
    destination: u32,
    stack: &mut X87Stack,
) -> Result<(), DriveRouteError> {
    let count = graph.count;
    if count != 0 {
        if destination >= count {
            return Err(DriveRouteError {
                rva: 0x19ef,
                kind: DriveRouteErrorKind::InvalidDestination { destination, count },
            });
        }
        for index in 0..count {
            let cost = graph.incoming_word(matrix_index(destination, count, index), 0x19ef)?;
            graph.set_distance(index, cost, 0x19f2)?;
            graph.mark_visited(index, 0, 0x19f8)?;
            graph.set_predecessor(index, destination, 0x19fe)?;
        }
    }

    let mut selected = 0;
    stack.fld_m32(SENTINEL);
    if count == 0 {
        return Ok(());
    }
    for index in 0..count {
        let cost = graph.distance(index, 0x1a21)?;
        if stack.fcom_m32(cost) & (C0 | C3) == 0 {
            stack.fstp_st0();
            stack.fld_m32(cost);
            selected = index;
        }
    }

    let mut first_selection = true;
    loop {
        if stack.fcom_m32(SENTINEL) & C3 != 0 {
            return Ok(());
        }
        let mark_rva = if first_selection { 0x1a4e } else { 0x1ad9 };
        first_selection = false;
        graph.mark_visited(selected, 1, mark_rva)?;
        if selected == source {
            return Ok(());
        }
        let row = selected;
        stack.fstp_st0();
        stack.fld_m32(SENTINEL);
        for index in 0..count {
            if graph.is_visited(index)? {
                continue;
            }
            let cost = graph.distance(row, 0x1a86)?;
            stack.fld_m32(cost);
            let edge = graph.incoming_word(matrix_index(row, count, index), 0x1a89)?;
            stack.fadd_m32(edge);
            let previous = graph.distance(index, 0x1a8d)?;
            if stack.fcom_m32(previous) & C0 != 0 {
                // FSTP writes the rounded value before updating the predecessor.
                let candidate = stack.fstp_m32();
                graph.set_distance(index, candidate, 0x1a97)?;
                graph.set_predecessor(index, row, 0x1a9c)?;
            } else {
                stack.fstp_st0();
            }
            let cost = graph.distance(index, 0x1aa6)?;
            if stack.fcom_m32(cost) & (C0 | C3) == 0 {
                stack.fstp_st0();
                stack.fld_m32(cost);
                selected = index;
            }
        }
        // The native tail compares and marks the new best before the next
        // relaxation, without rescanning the distance array.
    }
}

#[cfg(test)]
mod tests;
