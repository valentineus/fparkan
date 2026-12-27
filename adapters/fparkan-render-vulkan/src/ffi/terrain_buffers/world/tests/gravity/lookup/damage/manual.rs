//! The MAN receiver published on the registered scene in the damage fixture.

use super::{Ngi, OBJECT};
use fparkan_msh::animesh_scene::manual_event::{
    dispatch_manual_scene_event_1370, ManualScenePacket, ManualSceneResult,
};
use fparkan_world::{
    manual_flags::ManualFlagState,
    manual_keyboard::owner::{
        manual_owner_event_ec80, query::query_manual_b1f0, ManualOwnerContext, ManualOwnerState,
        ManualOwnerTickError, ManualOwnerTickHost, ManualOwnerWorld,
    },
    manual_profile::ManualProfileCache,
    InputSnapshot,
};

const MAN: u32 = 0x5fe4_0000;
const WORLD_IMAGE: u32 = 0x3000_0000;

struct NoManualCalls;

impl ManualOwnerTickHost<ManualProfileCache> for NoManualCalls {
    type Error = &'static str;

    fn clear_keyboard_11830(
        &mut self,
        _: &mut ManualOwnerContext<'_, ManualProfileCache>,
    ) -> Result<(), Self::Error> {
        Err("unexpected MAN keyboard clear")
    }

    fn dispatch_f100(
        &mut self,
        _: &mut ManualOwnerContext<'_, ManualProfileCache>,
    ) -> Result<(), Self::Error> {
        Err("unexpected MAN profile dispatch")
    }

    fn event_b300(
        &mut self,
        _: &mut ManualOwnerContext<'_, ManualProfileCache>,
        _: u32,
    ) -> Result<(), Self::Error> {
        Err("unexpected MAN event")
    }
}

pub(super) struct ManualFixture {
    owner: ManualOwnerState,
    world: ManualOwnerWorld,
    input: InputSnapshot,
    profiles: ManualProfileCache,
    calls: usize,
}

impl ManualFixture {
    pub(super) fn install(ngi: &mut Ngi) -> Self {
        // World3D.dll SHA-256 17e4a3089b2583a8cf2356c9db0390b1aba138356a09130d79b4e7e4791da61e.
        // The adjacent secondary and primary tables start at +20b0c and +20b14.
        let table: Vec<u8> = [0xb1f0, 0xb220, 0xec40, 0xec70, 0xec80]
            .into_iter()
            .flat_map(|rva| (WORLD_IMAGE + rva).to_le_bytes())
            .collect();
        ngi.heap.map_module(WORLD_IMAGE + 0x20b0c, table.into());
        assert!(ngi.heap.blocks.insert(MAN, vec![0; 0x170 / 4]).is_none());
        ngi.heap.set_word(MAN, WORLD_IMAGE + 0x20b14, 0xb270);
        ngi.heap.set_word(MAN + 4, WORLD_IMAGE + 0x20b0c, 0xb270);
        let secondary = ngi.heap.word(MAN + 4, 0xb1f0);
        assert_eq!(ngi.heap.word(secondary, 0xb1f0), WORLD_IMAGE + 0xb1f0);
        let mut published = 0;
        let result = query_manual_b1f0(MAN + 4, 0x19, 0, &mut published);
        assert_eq!((result.eax, published), (1, MAN));
        ngi.heap.set_word(OBJECT + 0x184, published, 0x2ff0);
        // The loader publishes this alias only after releasing its resource.
        ngi.heap.set_word(OBJECT + 0x1fc, published, 0x2ff0);
        let flags = ManualFlagState {
            rows: [[0; 4]; 0x46],
            owner_pose_words: [0; 2],
            owner_pose_bytes: [0; 2],
            owner_pose_reference: 0,
            device_pose_pending: 0,
        };
        let mut owner = ManualOwnerState::from_b270(flags);
        owner.owner_time = 0x1234_5678;
        Self {
            owner,
            world: ManualOwnerWorld {
                input_serial: 0,
                shared_input_words: [0; 3],
            },
            input: InputSnapshot::default(),
            profiles: ManualProfileCache::default(),
            calls: 0,
        }
    }

    pub(super) fn notify(
        &mut self,
        ngi: &Ngi,
        owner: u32,
        selector: u32,
        event: u32,
        argument: u32,
    ) -> Result<(), &'static str> {
        let packet = ManualScenePacket {
            event,
            selector,
            argument,
        };
        let result = dispatch_manual_scene_event_1370(
            packet,
            (owner != 0).then_some(owner),
            |receiver, selector, argument| {
                assert_eq!(receiver, MAN);
                let table = ngi.heap.word(receiver, 0x1370);
                assert_eq!(table, WORLD_IMAGE + 0x20b14);
                let method = ngi.heap.word(table + 8, 0x1370);
                if method != WORLD_IMAGE + 0xec80 {
                    return Err("unexpected MAN slot +8");
                }
                self.calls += 1;
                let before = self.owner.owner_time;
                let mut context = ManualOwnerContext {
                    owner: &mut self.owner,
                    world: &mut self.world,
                    input: &mut self.input,
                    rows: &mut self.profiles,
                };
                let result =
                    manual_owner_event_ec80(&mut context, selector, argument, &mut NoManualCalls)
                        .map_err(|error| match error {
                            ManualOwnerTickError::Host(error) => error,
                            ManualOwnerTickError::Profile(_) => "unexpected MAN profile",
                        });
                // Selector 0x10 takes the no-write return in +0xec80.
                if selector == 0x10 {
                    assert_eq!(self.owner.owner_time, before);
                }
                result
            },
        )?;
        assert_eq!(result, ManualSceneResult::Handled);
        Ok(())
    }

    pub(super) fn finish(&self, ngi: &mut Ngi) {
        assert_eq!(self.calls, 1);
        ngi.heap.blocks.remove(&MAN).expect("fixture MAN");
        ngi.heap
            .modules
            .remove(&(WORLD_IMAGE + 0x20b0c))
            .expect("MAN tables");
    }
}
