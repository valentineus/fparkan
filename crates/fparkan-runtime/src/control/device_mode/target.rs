//! Physical Control target caches and borrowed publication views.

use super::turret::children::TurretChildren;
use std::sync::Arc;

mod binding;
mod host;

pub use binding::bind_table_turret_27170;
pub use host::{send_loaded_target, LoadedTargetError};

#[cfg(test)]
mod tests;

const INITIAL_PAIR: [u32; 2] = [0, u32::MAX - 1];

/// Factory-1 target pairs and the result of its physical post-binding call.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TurretTargetFields {
    pub current: [u32; 2],   // +0x94, +0x98
    pub published: [u32; 2], // +0xb0, +0xb4
    /// Shared storage for the two physical lists. Only a completed post-binding
    /// call makes the current list available to target publication.
    children: Option<Arc<TurretChildren>>,
}

impl TurretTargetFields {
    pub fn children(&self) -> Option<&TurretChildren> {
        self.children.as_deref()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AuxiliaryTargetFields {
    pub pair: [u32; 2], // +0x108, +0x10c
    pub cpt_b: u32,     // +0x110
    pub cpt_a: u32,     // +0x114
}

/// Target state belongs to the original factory instance across INTO writes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TargetDeviceState {
    Turret(TurretTargetFields),
    Auxiliary(AuxiliaryTargetFields),
    Secondary { pair: [u32; 2] }, // +0x98, +0x9c
}

impl TargetDeviceState {
    /// Defaults from Control.dll RVAs 0x27050, 0x294c0 and 0x24760.
    pub fn for_factory(factory_tag: u32) -> Option<Self> {
        match factory_tag {
            1 => Some(Self::Turret(TurretTargetFields {
                current: INITIAL_PAIR,
                published: INITIAL_PAIR,
                children: None,
            })),
            2 | 30 => Some(Self::Auxiliary(AuxiliaryTargetFields {
                pair: INITIAL_PAIR,
                cpt_b: u32::MAX,
                cpt_a: u32::MAX,
            })),
            17 => Some(Self::Secondary { pair: INITIAL_PAIR }),
            _ => None,
        }
    }
}
