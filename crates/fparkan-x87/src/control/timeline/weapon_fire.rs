//! Control.dll factory 2 and 30 weapon track advancement.

use super::{TimelineBinding, TimelineClock, TimelineError, TimelineTrack, C0, C3, HALF, ONE};
use crate::control::camera::points::{CameraPoint, PointError};
use crate::X87Stack;

mod convergence;
mod geometry;
mod launch;
mod prepare;

pub use convergence::{convergence_2a610, WeaponSightAxis, WeaponSightHost};
pub use prepare::prepare_effect_221e0;

/// Borrow fields of the physical device. Logical rows are indexed independently
/// of the owner's physical device table and the authored binding table.
pub struct WeaponFireView<'a> {
    pub clock: &'a mut TimelineClock,
    pub tracks: &'a mut [TimelineTrack],
    pub bindings: &'a [TimelineBinding],
    pub row_states: &'a mut [u32], // +0x12c
    pub rounds: &'a mut i32,       // +0x124
    pub muzzle_speed: u32,         // +0x94
    pub convergence_gate: u32,     // +0x98
    pub sight_cpts: [u32; 2],      // +0x110, +0x114
    pub effect_group: i32,         // [+0x48] +0x0c
    pub asset: ProjectileAsset<'a>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProjectileAsset<'a> {
    pub name: &'a [u8; 32],    // +0x130
    pub archive: &'a [u8; 32], // +0x150
}

/// The operand limited to the documented C boundary object is represented by
/// its handle. In particular the target transfer uses the device's live pair.
pub enum ProjectileCommand<'a, Device> {
    Source28(u32),
    ShooterProperty18 {
        selector: u32,
        value: &'a mut u32,
    },
    DeviceProperty18 {
        selector: u32,
        source: Device,
    }, // source +0x180
    Velocity18([u32; 3]),
    Direction0c([u32; 3]),
    Target40 {
        source: Device,
    }, // source +0x108, +0x10c
    Scene44 {
        pair: &'a [u8; 8],
        flags: u32,
        mode: u32,
        position: [u32; 3],
    },
}

pub struct WeaponFireArithmetic<'a> {
    pub stack: &'a mut X87Stack,
    pub mxcsr: &'a mut u32,
    /// Ngi32.dll +0x3722c, shared by both length-normalization calls.
    pub normalize_cell: &'a mut u32,
}

/// Live owner, mesh, and World3D boundaries. A native miss is represented by
/// `Ok(None)`. An unavailable provider or invalid returned pointer is an error.
pub trait WeaponFireHost {
    type Device: Copy;
    type Owner: Copy;
    type Queue: Copy;
    type Object: Copy;
    type Interface: Copy;
    type Error;

    fn weapon(&mut self, device: Self::Device) -> Option<WeaponFireView<'_>>;
    fn owner(&self, device: Self::Device) -> Result<Self::Owner, Self::Error>;
    /// The component identifier at device +0x08, written by 0x2d4b0.
    fn effect_group_key(&self, device: Self::Device) -> Result<u32, Self::Error>;
    fn effect_keys(&self, owner: Self::Owner) -> Result<&[u32], Self::Error>;
    fn effect_2800(
        &mut self,
        owner: Self::Owner,
        index: u32,
        arithmetic: &mut WeaponFireArithmetic<'_>,
    ) -> Result<(), Self::Error>;

    /// Binding +0x0c in the owner's effective table; read before the name gate.
    fn muzzle_cpt(&self, device: Self::Device, binding: u32) -> Result<u32, Self::Error>;
    fn point(&self, owner: Self::Owner, cpt: u32) -> Result<(CameraPoint, [u32; 3]), Self::Error>;
    fn point_matrix(
        &mut self,
        owner: Self::Owner,
        node: u32,
        mode: u32,
        stack: &mut X87Stack,
        mxcsr: &mut u32,
    ) -> Result<Option<[u32; 16]>, Self::Error>;
    /// The live Control.dll globals at +0x48260 and +0x424b4.
    fn sight_ray_filter(&self) -> Result<u32, Self::Error>;
    fn sight_minimum_range(&self) -> Result<u32, Self::Error>;
    /// World ray at owner +0x44, vtable +0x1c. An actual miss returns EAX zero.
    fn sight_ray(
        &mut self,
        owner: Self::Owner,
        start: &[u32; 3],
        end: &[u32; 3],
        rect: &[u32; 4],
        hit: &mut [u32; 8],
        stack: &mut X87Stack,
        mxcsr: &mut u32,
    ) -> Result<i32, Self::Error>;
    fn get_queue(
        &mut self,
        arithmetic: &mut WeaponFireArithmetic<'_>,
    ) -> Result<Self::Queue, Self::Error>;
    fn queue_30(
        &mut self,
        queue: Self::Queue,
        parent: u32,
        matrix: &[u32; 16],
        flags: u32,
        arithmetic: &mut WeaponFireArithmetic<'_>,
    ) -> Result<u32, Self::Error>;
    fn create_object(
        &mut self,
        object_type: u32,
        name: &[u8; 32],
        archive: &[u8; 32],
        token: u32,
        arithmetic: &mut WeaponFireArithmetic<'_>,
    ) -> Result<Option<Self::Object>, Self::Error>;

    fn shooter_scene_24(
        &mut self,
        owner: Self::Owner,
        arithmetic: &mut WeaponFireArithmetic<'_>,
    ) -> Result<u32, Self::Error>;
    fn shooter_word_550(&self, owner: Self::Owner) -> Result<u32, Self::Error>;
    fn shooter_velocity_200(&self, owner: Self::Owner) -> Result<[u32; 3], Self::Error>;
    fn query_projectile(
        &mut self,
        object: Self::Object,
        iid: u32,
        arithmetic: &mut WeaponFireArithmetic<'_>,
    ) -> Result<Option<Self::Interface>, Self::Error>;
    fn projectile_command(
        &mut self,
        interface: Self::Interface,
        command: ProjectileCommand<'_, Self::Device>,
        arithmetic: &mut WeaponFireArithmetic<'_>,
    ) -> Result<(), Self::Error>;
    fn projectile_vector_14(
        &mut self,
        interface: Self::Interface,
        selector: u32,
        arithmetic: &mut WeaponFireArithmetic<'_>,
    ) -> Result<[u32; 3], Self::Error>;
    fn get_net_player_num(
        &mut self,
        name: &[u8; 32],
        archive: &[u8; 32],
        arguments: [u32; 5],
        arithmetic: &mut WeaponFireArithmetic<'_>,
    ) -> Result<u32, Self::Error>;
    fn add_object_to_game(
        &mut self,
        object: Self::Object,
        player: u32,
        arithmetic: &mut WeaponFireArithmetic<'_>,
    ) -> Result<(), Self::Error>;

    /// The device's live vtable +0x10. The selector result is on ST(0).
    fn resource_value(
        &mut self,
        device: Self::Device,
        selector: u32,
        arithmetic: &mut WeaponFireArithmetic<'_>,
    ) -> Result<(), Self::Error>;
}

#[derive(Debug, Eq, PartialEq)]
pub enum WeaponFireError<E> {
    Host(E),
    MissingWeapon,
    MissingState { row: u32 },
    Timeline(TimelineError),
    Point(PointError),
}

impl<E> From<PointError> for WeaponFireError<E> {
    fn from(error: PointError) -> Self {
        Self::Point(error)
    }
}

/// Native EAX when its high word is derived from a pointer carries the
/// authored binding's identity. `FNSTSW AX` supplies the status byte.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WeaponFireEax {
    Word(u32),
    AuthoredBinding { binding: u32, status_high: u8 },
}

impl WeaponFireEax {
    pub fn al(self) -> u8 {
        match self {
            Self::Word(eax) => eax as u8,
            Self::AuthoredBinding { .. } => 0,
        }
    }
}

fn weapon<H: WeaponFireHost>(
    host: &mut H,
    device: H::Device,
) -> Result<WeaponFireView<'_>, WeaponFireError<H::Error>> {
    host.weapon(device).ok_or(WeaponFireError::MissingWeapon)
}

fn track<E>(
    tracks: &mut [TimelineTrack],
    row: u32,
) -> Result<&mut TimelineTrack, WeaponFireError<E>> {
    tracks
        .get_mut(row as usize)
        .ok_or(WeaponFireError::Timeline(TimelineError::MissingRow {
            row_position: row,
        }))
}

fn half_track(row: &mut TimelineTrack, stack: &mut X87Stack) {
    if row.wrap == 0 {
        row.set_target_2b370(HALF, stack);
    } else {
        row.previous = row.current;
        row.target = HALF;
    }
}

/// Control.dll RVA 0x2a190. The map state is written before dispatch, and
/// each callback observes the mutations preceding its native call site.
pub fn advance_weapon_2a190<H: WeaponFireHost>(
    host: &mut H,
    device: H::Device,
    row: u32,
    arithmetic: &mut WeaponFireArithmetic<'_>,
) -> Result<WeaponFireEax, WeaponFireError<H::Error>> {
    let view = weapon(host, device)?;
    let state = view
        .row_states
        .get_mut(row as usize)
        .ok_or(WeaponFireError::MissingState { row })?;
    if *state == 0 {
        *state = 4;
    }
    *state = state.wrapping_sub(1);

    match *state {
        0 => {
            let track = track(view.tracks, row)?;
            track.current = 0;
            track.previous = 0;
            track.target = 0;
            if !matches!(*view.rounds, 0 | -1) {
                *view.rounds = view.rounds.wrapping_sub(1);
            }
            return Ok(WeaponFireEax::Word((*view.rounds as u32 & !0xff) | 1));
        }
        1 => track(view.tracks, row)?.set_target_2b370(ONE, arithmetic.stack),
        2 => {
            let track = track(view.tracks, row)?;
            half_track(track, arithmetic.stack);
            let binding = track.binding;
            let has_name = view.asset.name[0] != 0;
            let cpt = host
                .muzzle_cpt(device, binding)
                .map_err(WeaponFireError::Host)?;
            if has_name && weapon(host, device)?.asset.archive[0] != 0 {
                launch::create_projectile(host, device, cpt, arithmetic)?;
            }
            host.resource_value(device, 4, arithmetic)
                .map_err(WeaponFireError::Host)?;
            let clock = weapon(host, device)?.clock;
            arithmetic.stack.fadd_m32(clock.start_ms);
            clock.end_ms = arithmetic.stack.fstp_m32();
        }
        3 => {
            half_track(track(view.tracks, row)?, arithmetic.stack);
            let group = view.effect_group;
            prepare_effect_221e0(host, device, group, arithmetic)?;
        }
        raw => return Ok(WeaponFireEax::Word(raw & !0xff)),
    }

    let view = weapon(host, device)?;
    view.clock
        .extend_end_22120(view.bindings, view.tracks, row, ONE, arithmetic.stack)
        .map_err(WeaponFireError::Timeline)?;
    let status = arithmetic.stack.status;
    if status & (C0 | C3) != 0 {
        Ok(WeaponFireEax::Word(view.clock.end_ms & !0xff))
    } else {
        Ok(WeaponFireEax::AuthoredBinding {
            binding: view.tracks[row as usize].binding,
            status_high: (status >> 8) as u8,
        })
    }
}

#[cfg(test)]
mod tests;
