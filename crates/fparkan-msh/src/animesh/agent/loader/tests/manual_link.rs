//! LoadAgent's CreateManManager and the published scene event share one MAN.

use super::*;
use crate::animesh::scene::manual_event::{
    dispatch_manual_scene_event_1370, ManualScenePacket, ManualSceneResult,
};
use fparkan_world::{
    manual_flags::ManualFlagState,
    manual_keyboard::owner::{
        manual_owner_event_ec80, query::query_manual_b1f0, ManualOwnerContext, ManualOwnerState,
        ManualOwnerTickHost, ManualOwnerWorld,
    },
    manual_profile::ManualProfileCache,
    InputSnapshot,
};

const MAN: u32 = 0x7400_0000;
const UNPUBLISHED: u32 = 0xdead_beef;

struct ManualOwner {
    address: u32,
    state: ManualOwnerState,
}

struct Loader {
    base: Host,
    man: Option<ManualOwner>,
    released: bool,
}

impl AgentNameAllocator for Loader {
    fn allocate_names(&mut self, size: u32) -> Option<Vec<u8>> {
        self.base.allocate_names(size)
    }

    fn release_names(&mut self, storage: Vec<u8>) {
        self.base.release_names(storage)
    }
}

impl AgentLoaderHost for Loader {
    type Error = &'static str;

    fn owner_address(&self, agent: &AgentLoadImage) -> u32 {
        self.base.owner_address(agent)
    }

    fn names_address(&self, names: &AgentNameRows) -> u32 {
        self.base.names_address(names)
    }

    fn image_address(&self, rva: u32) -> u32 {
        self.base.image_address(rva)
    }

    fn invoke(
        &mut self,
        agent: &mut AgentLoadImage,
        call: AgentLoadCall,
    ) -> Result<AgentLoadReply, Self::Error> {
        match call {
            AgentLoadCall::CreateMen {
                first,
                second,
                owner,
            } => {
                assert_eq!(
                    (first, second, owner),
                    (
                        self.image_address(0x256e4),
                        self.image_address(0x256e4),
                        OWNER
                    )
                );
                assert!(self.man.is_none());
                let flags = ManualFlagState {
                    rows: [[0; 4]; 0x46],
                    owner_pose_words: [0; 2],
                    owner_pose_bytes: [0; 2],
                    owner_pose_reference: 0,
                    device_pose_pending: 0,
                };
                let mut state = ManualOwnerState::from_b270(flags);
                state.owner_time = 0x1234_5678;
                self.man = Some(ManualOwner {
                    address: MAN,
                    state,
                });
                // CreateManManager returns the secondary interface at owner +4.
                self.base.event(24, &[first, second, owner], MAN + 4, 0);
                Ok(AgentLoadReply {
                    eax: MAN + 4,
                    output: 0,
                })
            }
            AgentLoadCall::Assign {
                object,
                selector,
                destination,
            } if object == MAN + 4 => {
                assert_eq!((selector, destination), (0x19, 0x184));
                let man = self.man.as_ref().ok_or("missing MAN")?;
                assert_eq!(object, man.address + 4);
                assert_eq!(agent.words[0x184 / 4], 0);
                assert_eq!(agent.words[0x1fc / 4], UNPUBLISHED);
                let regs = query_manual_b1f0(
                    object,
                    selector,
                    OWNER + destination,
                    &mut agent.words[destination as usize / 4],
                );
                self.base.event(
                    8,
                    &[object, selector, destination],
                    regs.eax,
                    agent.words[destination as usize / 4],
                );
                Ok(AgentLoadReply {
                    eax: regs.eax,
                    output: agent.words[destination as usize / 4],
                })
            }
            AgentLoadCall::Release { .. } => {
                assert_eq!(agent.words[0x184 / 4], MAN);
                assert_eq!(agent.words[0x1fc / 4], UNPUBLISHED);
                self.released = true;
                self.base.invoke(agent, call)
            }
            _ => self.base.invoke(agent, call),
        }
    }

    fn read(&mut self, address: u32, size: u32) -> Result<u32, Self::Error> {
        self.base.read(address, size)
    }

    fn write(&mut self, address: u32, value: u32) -> Result<(), Self::Error> {
        self.base.write(address, value)
    }

    fn allocate(&mut self, size: u32) -> Result<u32, Self::Error> {
        self.base.allocate(size)
    }

    fn release(&mut self, address: u32) -> Result<(), Self::Error> {
        self.base.release(address)
    }
}

struct NoManualCalls;

impl ManualOwnerTickHost<ManualProfileCache> for NoManualCalls {
    type Error = &'static str;

    fn clear_keyboard_11830(
        &mut self,
        _: &mut ManualOwnerContext<'_, ManualProfileCache>,
    ) -> Result<(), Self::Error> {
        Err("unexpected clear")
    }

    fn dispatch_f100(
        &mut self,
        _: &mut ManualOwnerContext<'_, ManualProfileCache>,
    ) -> Result<(), Self::Error> {
        Err("unexpected profile dispatch")
    }

    fn event_b300(
        &mut self,
        _: &mut ManualOwnerContext<'_, ManualProfileCache>,
        _: u32,
    ) -> Result<(), Self::Error> {
        Err("unexpected event")
    }
}

#[test]
fn loader_publishes_the_created_man_before_scene_notification() {
    let mut input = [0; 18];
    input[5] = 1; // enabled queue
    input[17] = u32::MAX; // preserve the scene kind during effects assignment
    let mut host = Loader {
        base: Host::new(input),
        man: None,
        released: false,
    };
    let mut scene = AgentLoadImage {
        words: [0; 0x7bc / 4],
        names: AgentNameRows {
            storage: None,
            length: 0,
            capacity: 0,
        },
    };
    scene.words[0x6d8 / 4] = 3;
    scene.words[0x1fc / 4] = UNPUBLISHED;
    let mut frame = AgentLoadFrame([0; 0xa8]);
    assert_eq!(
        load_scene_2ff0(&mut host, &mut scene, FILE, NAME, &mut frame),
        Ok(1)
    );
    assert!(host.released);
    assert_eq!(scene.words[0x184 / 4], MAN);
    assert_eq!(scene.words[0x1fc / 4], MAN);
    let man = host.man.as_mut().unwrap();
    assert_eq!(scene.words[0x184 / 4], man.address);
    let mut world = ManualOwnerWorld {
        input_serial: 0,
        shared_input_words: [0; 3],
    };
    let mut input = InputSnapshot::default();
    let mut profiles = ManualProfileCache::default();
    let packet = ManualScenePacket {
        event: 0x19,
        selector: 0x10,
        argument: 0x1100_0001,
    };
    let result = dispatch_manual_scene_event_1370(packet, Some(man), |man, selector, argument| {
        let mut context = ManualOwnerContext {
            owner: &mut man.state,
            world: &mut world,
            input: &mut input,
            rows: &mut profiles,
        };
        manual_owner_event_ec80(&mut context, selector, argument, &mut NoManualCalls)
    });
    assert_eq!(result, Ok(ManualSceneResult::Handled));
    assert_eq!(host.man.as_ref().unwrap().state.owner_time, 0x1234_5678);
}
