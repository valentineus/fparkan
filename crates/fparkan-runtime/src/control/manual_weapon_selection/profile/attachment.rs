//! World3D's MAN attachment event at 0xb300.

use std::cell::RefCell;

use fparkan_msh::animesh_scene::query::query_interface_1320;
use fparkan_world::manual_keyboard::owner::{gates::ManualOwnerProfileTokens, ManualOwnerState};

/// The fields at MAN +8, +0x0c and +0x10. The token is the opaque IID 0x0a
/// result. The control interface retains its typed identity.
pub struct ManualOwnerAttachment<A, C> {
    pub actor: A,
    pub control: Option<C>,
    pub token: u32,
}

/// Access to the scene interfaces queried by B300. Delegates may write their
/// output even when returning zero, and may replace the MAN's actor.
pub trait ManualAttachmentScene<A: Copy, C> {
    type Error;

    /// The scene's outer pointer, or zero when there is no outer.
    fn outer(&mut self, actor: A) -> Result<u32, Self::Error>;
    fn token_slot(&mut self, actor: A, offset: u32) -> Result<u32, Self::Error>;
    fn control_slot(&mut self, actor: A, offset: u32) -> Result<Option<C>, Self::Error>;
    fn delegate_token(
        &mut self,
        outer: u32,
        iid: u32,
        actor: &mut A,
        out: &mut u32,
    ) -> Result<u32, Self::Error>;
    fn delegate_control(
        &mut self,
        outer: u32,
        iid: u32,
        actor: &mut A,
        out: &mut Option<C>,
    ) -> Result<u32, Self::Error>;
}

#[derive(Debug, Eq, PartialEq)]
pub enum ManualAttachmentError<E> {
    Scene(E),
    MissingProfile { profile: i32 },
}

fn query_token_0a<A: Copy, C, S: ManualAttachmentScene<A, C>>(
    attachment: &mut ManualOwnerAttachment<A, C>,
    scene: &mut S,
) -> Result<u32, S::Error> {
    let actor = attachment.actor;
    let outer = scene.outer(actor)?;
    let shared = RefCell::new((scene, &mut attachment.actor));
    query_interface_1320(
        outer,
        0x0a,
        &mut attachment.token,
        |offset| shared.borrow_mut().0.token_slot(actor, offset),
        |outer, iid, out| {
            let mut shared = shared.borrow_mut();
            let (scene, actor) = &mut *shared;
            scene.delegate_token(outer, iid, actor, out)
        },
    )
}

fn query_control_202<A: Copy, C, S: ManualAttachmentScene<A, C>>(
    attachment: &mut ManualOwnerAttachment<A, C>,
    scene: &mut S,
) -> Result<u32, S::Error> {
    let actor = attachment.actor;
    let outer = scene.outer(actor)?;
    let shared = RefCell::new((scene, &mut attachment.actor, &mut attachment.control));
    // Only the direct query's null test needs a word. The interface itself
    // remains typed, including when the delegate leaves its output untouched.
    let mut present = 0;
    query_interface_1320(
        outer,
        0x202,
        &mut present,
        |offset| {
            let mut shared = shared.borrow_mut();
            let (scene, _, out) = &mut *shared;
            **out = scene.control_slot(actor, offset)?;
            Ok(u32::from(out.is_some()))
        },
        |outer, iid, _| {
            let mut shared = shared.borrow_mut();
            let (scene, actor, out) = &mut *shared;
            scene.delegate_control(outer, iid, actor, out)
        },
    )
}

/// World3D.dll RVA 0xb300. A zero argument queries the current actor twice.
/// A nonzero argument sets all MAN rows and publishes the token to the profile.
/// The return word is the second query's EAX or the raw profile ID.
pub fn manual_owner_attachment_b300<A, C, R, S>(
    owner: &mut ManualOwnerState,
    attachment: &mut ManualOwnerAttachment<A, C>,
    profiles: &mut R,
    argument: u32,
    scene: &mut S,
) -> Result<u32, ManualAttachmentError<S::Error>>
where
    A: Copy,
    R: ManualOwnerProfileTokens + ?Sized,
    S: ManualAttachmentScene<A, C>,
{
    if argument == 0 {
        query_token_0a(attachment, scene).map_err(ManualAttachmentError::Scene)?;
        return query_control_202(attachment, scene).map_err(ManualAttachmentError::Scene);
    }

    for row in &mut owner.flags.rows {
        *row = [1, 1, 1, 0];
    }
    let profile = owner.profile_id;
    if profile >= 0 && !profiles.store_owner_token(profile, attachment.token) {
        return Err(ManualAttachmentError::MissingProfile { profile });
    }
    Ok(profile as u32)
}

#[cfg(test)]
mod tests;
