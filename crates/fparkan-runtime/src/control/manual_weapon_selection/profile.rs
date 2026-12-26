//! The AniMesh primary MAN event and the loaded manual profile.

use super::LoadedManualWeaponHost;
use crate::{ControlResourceAccessError, Engine, ObjectHandle};
use fparkan_world::{
    manual_keyboard::{
        modifiers::ManualModifierLink,
        owner::{
            manual_owner_event_ec80, ManualOwnerContext, ManualOwnerState, ManualOwnerTickError,
            ManualOwnerTickHost, ManualOwnerWorld, MissingManualOwnerProfile,
        },
    },
    manual_profile::{
        manual_profile_frame_f100, ManualProfileCache, ManualProfileCommandHost,
        ManualProfileDispatchContext, ManualProfileFrame, ManualProfileFrameError,
    },
    manual_weapon::{apply_manual_weapon_action, ManualWeaponAction, ManualWeaponError},
    InputSnapshot,
};

pub mod attachment;

/// The three raw words of the primary AniMesh scene event at RVA 0x1370.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ManualScenePacket {
    pub event: u32,
    pub selector: u32,
    pub argument: u32,
}

/// The explicitly supplied MAN interface at the actor's native +0x184.
pub struct ManualSceneOwner<'a> {
    pub state: &'a mut ManualOwnerState,
    pub object: ObjectHandle,
    /// Stable identity of this MAN owner in the shared profile cache.
    pub token: u32,
}

/// Shared state used by all MAN owners that bind the same profile.
pub struct ManualSceneShared<'a, 'frame> {
    pub world: &'a mut ManualOwnerWorld,
    pub input: &'a mut InputSnapshot,
    pub profiles: &'a mut ManualProfileCache,
    pub frame: &'a mut ManualProfileFrame<'frame>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ManualSceneResult {
    Handled,
    /// This event belongs to another AniMesh scene-event branch.
    Unhandled,
}

/// Effects outside the class-2 weapon path. Implementations must perform the
/// native calls, including any changes to the live context.
pub trait ManualSceneEffects {
    type Error;

    fn clear_keyboard_11830(
        &mut self,
        engine: &mut Engine,
        object: ObjectHandle,
        context: &mut ManualOwnerContext<'_, ManualProfileCache>,
    ) -> Result<(), Self::Error>;

    fn event_b300(
        &mut self,
        engine: &mut Engine,
        object: ObjectHandle,
        context: &mut ManualOwnerContext<'_, ManualProfileCache>,
        argument: u32,
    ) -> Result<(), Self::Error>;

    /// Enter the remaining 0xfb40 classes and commands on this physical row.
    fn other_fb40(
        &mut self,
        engine: &mut Engine,
        object: ObjectHandle,
        host: &mut ManualProfileCommandHost<'_>,
        context: &mut ManualProfileDispatchContext<'_>,
        row: ManualModifierLink,
    ) -> Result<(), Self::Error>;
}

#[derive(Debug, Eq, PartialEq)]
pub enum LoadedManualSceneError<E> {
    Effect(E),
    Control(ControlResourceAccessError),
    Weapon(ManualWeaponError<ControlResourceAccessError>),
}

#[derive(Debug, Eq, PartialEq)]
pub enum ManualSceneError<E> {
    Effect(E),
    Frame(ManualProfileFrameError<E>),
    Profile(MissingManualOwnerProfile),
}

trait SceneBackend {
    type Id: Copy;
    type Error;

    fn clear_keyboard(
        &mut self,
        object: Self::Id,
        context: &mut ManualOwnerContext<'_, ManualProfileCache>,
    ) -> Result<(), Self::Error>;
    fn event(
        &mut self,
        object: Self::Id,
        context: &mut ManualOwnerContext<'_, ManualProfileCache>,
        argument: u32,
    ) -> Result<(), Self::Error>;
    fn weapon(
        &mut self,
        object: Self::Id,
        host: &mut ManualProfileCommandHost<'_>,
        active: &mut u32,
        repeat: u32,
        ordinal: i32,
        action: ManualWeaponAction,
    ) -> Result<(), Self::Error>;
    fn other(
        &mut self,
        object: Self::Id,
        host: &mut ManualProfileCommandHost<'_>,
        context: &mut ManualProfileDispatchContext<'_>,
        row: ManualModifierLink,
    ) -> Result<(), Self::Error>;
}

struct LoadedSceneBackend<'a, E> {
    engine: &'a mut Engine,
    effects: &'a mut E,
}

impl<E: ManualSceneEffects> SceneBackend for LoadedSceneBackend<'_, E> {
    type Id = ObjectHandle;
    type Error = LoadedManualSceneError<E::Error>;

    fn clear_keyboard(
        &mut self,
        object: ObjectHandle,
        context: &mut ManualOwnerContext<'_, ManualProfileCache>,
    ) -> Result<(), Self::Error> {
        self.effects
            .clear_keyboard_11830(self.engine, object, context)
            .map_err(LoadedManualSceneError::Effect)
    }

    fn event(
        &mut self,
        object: ObjectHandle,
        context: &mut ManualOwnerContext<'_, ManualProfileCache>,
        argument: u32,
    ) -> Result<(), Self::Error> {
        self.effects
            .event_b300(self.engine, object, context, argument)
            .map_err(LoadedManualSceneError::Effect)
    }

    fn weapon(
        &mut self,
        object: ObjectHandle,
        host: &mut ManualProfileCommandHost<'_>,
        active: &mut u32,
        repeat: u32,
        ordinal: i32,
        action: ManualWeaponAction,
    ) -> Result<(), Self::Error> {
        let permit = host.owner.permit;
        let mut control = LoadedManualWeaponHost::new(
            self.engine,
            object,
            &mut host.owner.flags.rows,
            permit,
            host.stack,
        )
        .map_err(LoadedManualSceneError::Control)?;
        apply_manual_weapon_action(active, repeat, ordinal, action, &mut control)
            .map_err(LoadedManualSceneError::Weapon)
    }

    fn other(
        &mut self,
        object: ObjectHandle,
        host: &mut ManualProfileCommandHost<'_>,
        context: &mut ManualProfileDispatchContext<'_>,
        row: ManualModifierLink,
    ) -> Result<(), Self::Error> {
        self.effects
            .other_fb40(self.engine, object, host, context, row)
            .map_err(LoadedManualSceneError::Effect)
    }
}

/// World3D.dll RVA 0xfb40, with the class-2 operations borrowed from the row.
fn dispatch_row<B: SceneBackend>(
    backend: &mut B,
    object: B::Id,
    host: &mut ManualProfileCommandHost<'_>,
    context: &mut ManualProfileDispatchContext<'_>,
    link: ManualModifierLink,
) -> Result<(), B::Error> {
    let row = context.row_mut(link).expect("F100 supplied a physical row");
    if host.owner.dispatch == 0 || row[0x80 / 4] == 0 {
        return Ok(());
    }
    let action = match (row[0x64 / 4], row[0x68 / 4]) {
        (2, 13) => Some(ManualWeaponAction::Select),
        (2, 1) => Some(ManualWeaponAction::Mode(row[0x74 / 4])),
        _ => None,
    };
    let Some(action) = action else {
        return backend.other(object, host, context, link);
    };
    let ordinal = row[0x70 / 4] as i32;
    let repeat = row[0x7c / 4];
    backend.weapon(object, host, &mut row[0x80 / 4], repeat, ordinal, action)
}

struct SceneTick<'a, 'frame, B: SceneBackend> {
    backend: &'a mut B,
    object: B::Id,
    token: u32,
    frame: &'a mut ManualProfileFrame<'frame>,
    time_get_time: &'a mut dyn FnMut() -> u32,
}

impl<B: SceneBackend> ManualOwnerTickHost<ManualProfileCache> for SceneTick<'_, '_, B> {
    type Error = ManualSceneError<B::Error>;

    fn clear_keyboard_11830(
        &mut self,
        context: &mut ManualOwnerContext<'_, ManualProfileCache>,
    ) -> Result<(), Self::Error> {
        self.backend
            .clear_keyboard(self.object, context)
            .map_err(ManualSceneError::Effect)
    }

    fn dispatch_f100(
        &mut self,
        context: &mut ManualOwnerContext<'_, ManualProfileCache>,
    ) -> Result<(), Self::Error> {
        let backend = &mut *self.backend;
        let object = self.object;
        let time = &mut *self.time_get_time;
        manual_profile_frame_f100(
            context,
            self.token,
            self.frame,
            || time(),
            |host, context, row| dispatch_row(backend, object, host, context, row),
        )
        .map_err(ManualSceneError::Frame)
    }

    fn event_b300(
        &mut self,
        context: &mut ManualOwnerContext<'_, ManualProfileCache>,
        argument: u32,
    ) -> Result<(), Self::Error> {
        self.backend
            .event(self.object, context, argument)
            .map_err(ManualSceneError::Effect)
    }
}

struct SceneOwner<'a, I> {
    state: &'a mut ManualOwnerState,
    object: I,
    token: u32,
}

fn run_scene_event<B: SceneBackend>(
    packet: ManualScenePacket,
    owner: Option<SceneOwner<'_, B::Id>>,
    shared: &mut ManualSceneShared<'_, '_>,
    time_get_time: &mut dyn FnMut() -> u32,
    backend: &mut B,
) -> Result<ManualSceneResult, ManualSceneError<B::Error>> {
    if packet.event != 0x19 {
        return Ok(ManualSceneResult::Unhandled);
    }
    let Some(owner) = owner else {
        return Ok(ManualSceneResult::Handled);
    };
    let mut context = ManualOwnerContext {
        owner: owner.state,
        world: shared.world,
        input: shared.input,
        rows: shared.profiles,
    };
    let mut tick = SceneTick {
        backend,
        object: owner.object,
        token: owner.token,
        frame: shared.frame,
        time_get_time,
    };
    match manual_owner_event_ec80(&mut context, packet.selector, packet.argument, &mut tick) {
        Ok(()) => Ok(ManualSceneResult::Handled),
        Err(ManualOwnerTickError::Host(error)) => Err(error),
        Err(ManualOwnerTickError::Profile(error)) => Err(ManualSceneError::Profile(error)),
    }
}

/// AniMesh.dll RVA 0x1370, event 0x19. The primary MAN receives the raw
/// selector and argument through World3D.dll RVA 0xec80.
///
/// Other event IDs are returned to the caller for their own scene branches.
pub fn manual_scene_event_1370<E: ManualSceneEffects>(
    packet: ManualScenePacket,
    owner: Option<ManualSceneOwner<'_>>,
    shared: &mut ManualSceneShared<'_, '_>,
    engine: &mut Engine,
    effects: &mut E,
    mut time_get_time: impl FnMut() -> u32,
) -> Result<ManualSceneResult, ManualSceneError<LoadedManualSceneError<E::Error>>> {
    let owner = owner.map(|owner| SceneOwner {
        state: owner.state,
        object: owner.object,
        token: owner.token,
    });
    run_scene_event(
        packet,
        owner,
        shared,
        &mut time_get_time,
        &mut LoadedSceneBackend { engine, effects },
    )
}

#[cfg(test)]
mod tests;
