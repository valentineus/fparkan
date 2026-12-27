//! Controlled +0x2ff0 linkage to the ArealMap factory and primary query.
//! Other scene factories are outside this fixture. The +0xa400 boundary is
//! supplied explicitly, including an unported result.

use super::{load_scene_2ff0, AgentLoadCall, AgentLoadError, AgentLoadFrame, AgentLoadImage};
use super::{AgentLoadReply, AgentLoaderHost, AgentNameAllocator, AgentNameRows};
use crate::animesh::scene::query::query_secondary_12d0;
use fparkan_x87::{
    arealmap::{
        hallway::query_aab0,
        hallway_factory::{
            create_hallway_96a0, HallwayFactoryError, HallwayFactoryFrame, HallwayFactoryHost,
        },
        system_log::{logger_enabled_2cea0, SystemLogHost, SystemTextLogHost},
        system_resource::SystemExceptionFormatHost,
    },
    ngi32::driver::Heap,
    X87Stack,
};

const SCENE: u32 = 0x1100_0000;
const BUILDING: u32 = 0x1200_0000;
const CLASS: u32 = 0x1300_0000;
const FILE: u32 = 0x1400_0000;
const NAME: u32 = 0x1400_0100;
const RESOURCE: u32 = 0x1500_0000;
const ENTRY: u32 = 0x1600_0000;
const HELPER: u32 = 0x1700_0000;
const NAMES: u32 = 0x1800_0000;
const HALL: u32 = 0x1900_0000;
const IMAGE: u32 = 0x2000_0000;
const LOGGER_TABLE: u32 = 0x2100_0000;
const FRAME: u32 = 0x2200_0000;
const PRIMARY_TABLE: u32 = IMAGE + 0x39418;
const SECONDARY_TABLE: u32 = IMAGE + 0x39420;

#[derive(Debug, PartialEq, Eq)]
enum LinkError {
    Factory(HallwayFactoryError),
    QueryTarget(u32),
    UnexpectedCall,
}

struct Factory {
    load_result: Result<u32, HallwayFactoryError>,
    loads: Vec<(u32, u32, u32)>,
    allocations: Vec<(u32, u32)>,
}

impl SystemLogHost for Factory {
    type Error = HallwayFactoryError;

    fn open(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        _: u32,
        _: u32,
        _: u32,
    ) -> Result<u32, Self::Error> {
        panic!("disabled logger opened")
    }

    fn write_2db60(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        _: u32,
        _: u32,
        _: u32,
    ) -> Result<u32, Self::Error> {
        panic!("disabled logger wrote")
    }

    fn close(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        _: u32,
        _: u32,
        _: u32,
        _: u32,
    ) -> Result<u32, Self::Error> {
        panic!("disabled logger closed")
    }
}

impl SystemTextLogHost for Factory {
    fn enabled(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        logger: u32,
        _: u32,
        _: u32,
    ) -> Result<u32, Self::Error> {
        Ok(logger_enabled_2cea0(heap, logger))
    }

    fn prepare(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        _: u32,
        _: u32,
        _: u32,
    ) -> Result<(), Self::Error> {
        panic!("disabled logger prepared")
    }
}

impl SystemExceptionFormatHost for Factory {
    fn format_2e460(&mut self, _: &mut Heap, _: u32, _: u32, _: &[u32], _: u32) {
        panic!("unexpected factory exception")
    }
}

impl HallwayFactoryHost for Factory {
    fn allocate_hallway(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        size: u32,
        site: u32,
    ) -> Result<u32, Self::Error> {
        self.allocations.push((size, site));
        assert!(heap
            .blocks
            .insert(HALL, vec![0xaaaa_aaaa; size as usize / 4])
            .is_none());
        Ok(HALL)
    }

    fn load_hallway_0a400(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        owner: u32,
        first: u32,
        second: u32,
    ) -> Result<u32, Self::Error> {
        assert_eq!(heap.word(owner + 8, 0xa400), BUILDING);
        assert_eq!(heap.word(owner + 4, 0xa400), PRIMARY_TABLE);
        self.loads.push((owner, first, second));
        self.load_result
    }
}

struct Loader {
    heap: Heap,
    stack: X87Stack,
    factory: Factory,
    queue: bool,
    primary: Option<u32>,
    queried: Option<u32>,
}

impl Loader {
    fn new(queue: bool, load_result: Result<u32, HallwayFactoryError>) -> Self {
        let mut heap = Heap::default();
        // The primary and secondary tables contain their actual query targets.
        heap.blocks.insert(PRIMARY_TABLE, vec![IMAGE + 0xaab0, 0]);
        heap.blocks.insert(SECONDARY_TABLE, vec![IMAGE + 0xab10]);
        heap.blocks.insert(IMAGE + 0x43420, vec![0; 0x130 / 4]);
        heap.set_word(IMAGE + 0x43420, LOGGER_TABLE, 0);
        heap.blocks.insert(LOGGER_TABLE, vec![0; 0x1c / 4]);
        heap.blocks.insert(FRAME, vec![0; 0x320 / 4]);
        Self {
            heap,
            stack: X87Stack::EMPTY,
            factory: Factory {
                load_result,
                loads: Vec::new(),
                allocations: Vec::new(),
            },
            queue,
            primary: None,
            queried: None,
        }
    }
}

impl AgentNameAllocator for Loader {
    fn allocate_names(&mut self, size: u32) -> Option<Vec<u8>> {
        Some(vec![0xa5; size as usize])
    }

    fn release_names(&mut self, _: Vec<u8>) {}
}

impl AgentLoaderHost for Loader {
    type Error = LinkError;

    fn owner_address(&self, _: &AgentLoadImage) -> u32 {
        SCENE
    }
    fn names_address(&self, names: &AgentNameRows) -> u32 {
        if names.storage.is_some() {
            NAMES
        } else {
            0
        }
    }
    fn image_address(&self, rva: u32) -> u32 {
        0x3000_0000 + rva
    }

    fn invoke(
        &mut self,
        scene: &mut AgentLoadImage,
        call: AgentLoadCall,
    ) -> Result<AgentLoadReply, Self::Error> {
        use AgentLoadCall as C;
        let (eax, output) = match call {
            C::OpenResource { file, mode } => {
                assert_eq!((file, mode), (FILE, 4));
                (RESOURCE, 0)
            }
            C::ResourceIndex { resource, name } => {
                assert_eq!((resource, name), (RESOURCE, NAME));
                (0, 0)
            }
            C::ResourceEntry {
                resource,
                index,
                zero,
            } => {
                assert_eq!((resource, index, zero), (RESOURCE, 0, 0));
                (ENTRY, 0)
            }
            C::ResourceBase { resource } => {
                assert_eq!(resource, RESOURCE);
                (ENTRY, 0)
            }
            C::ParentInterface { parent, selector } => {
                assert_eq!((parent, selector), (BUILDING, 6));
                (1, CLASS)
            }
            C::ClassKind { interface } => {
                assert_eq!(interface, CLASS);
                (3, 0)
            }
            C::LoadMesh { owner, .. } => {
                assert_eq!(owner, BUILDING);
                (0, 0)
            }
            C::QueueEnabled { .. } => (u32::from(self.queue), 0),
            C::CreateHallway {
                first,
                second,
                owner,
            } => {
                assert_eq!((first, second, owner), (ENTRY, ENTRY + 0x20, BUILDING));
                let frame = HallwayFactoryFrame {
                    image: IMAGE,
                    ebp: FRAME + 0x320,
                };
                let primary = create_hallway_96a0(
                    &mut self.heap,
                    &mut self.stack,
                    first,
                    second,
                    owner,
                    frame,
                    &mut self.factory,
                )
                .map_err(LinkError::Factory)?;
                self.primary = Some(primary);
                (primary, 0)
            }
            C::Assign {
                object,
                selector,
                destination,
            } if destination == 0x180 => {
                if self.primary != Some(object) || selector != 0x303 {
                    return Err(LinkError::UnexpectedCall);
                }
                let table = self.heap.word(object, 0x3513);
                let method = self.heap.word(table, 0x3513);
                if method != IMAGE + 0xaab0 {
                    return Err(LinkError::QueryTarget(method));
                }
                let out = &mut scene.words[destination as usize / 4];
                let eax = query_aab0(object, selector, out);
                self.queried = Some(*out);
                (eax, *out)
            }
            // Other factories and their interfaces are isolated from this test.
            C::Assign { destination, .. } => {
                scene.words[destination as usize / 4] = 0;
                (0, 0)
            }
            C::LoadMaterial { .. }
            | C::CreateLight { .. }
            | C::LoadControl { .. }
            | C::CreateCollisionObject { .. }
            | C::Queue
            | C::Sound
            | C::CreateEffects { .. }
            | C::CreateWizard { .. }
            | C::CreateBehaviour { .. }
            | C::BehaviourInterface { .. }
            | C::CreateMen { .. }
            | C::CreateCollisionManager { .. }
            | C::Release { .. } => (0, 0),
            _ => return Err(LinkError::UnexpectedCall),
        };
        Ok(AgentLoadReply { eax, output })
    }

    fn read(&mut self, address: u32, size: u32) -> Result<u32, Self::Error> {
        match (address, size) {
            (FILE | NAME, 1) => Ok(0),
            _ if size == 4 && self.heap.mapped(address) => Ok(self.heap.word(address, 0)),
            _ => Err(LinkError::UnexpectedCall),
        }
    }
    fn write(&mut self, address: u32, value: u32) -> Result<(), Self::Error> {
        if !self.heap.mapped(address) {
            return Err(LinkError::UnexpectedCall);
        }
        self.heap.set_word(address, value, 0);
        Ok(())
    }
    fn allocate(&mut self, size: u32) -> Result<u32, Self::Error> {
        if size != 0x24 {
            return Err(LinkError::UnexpectedCall);
        }
        self.heap.blocks.insert(HELPER, vec![0; 0x24 / 4]);
        Ok(HELPER)
    }
    fn release(&mut self, _: u32) -> Result<(), Self::Error> {
        Err(LinkError::UnexpectedCall)
    }
}

fn scene() -> AgentLoadImage {
    let mut words = [0; 0x7bc / 4];
    words[1] = BUILDING;
    AgentLoadImage {
        words,
        names: AgentNameRows {
            storage: None,
            length: 0,
            capacity: 0,
        },
    }
}

#[test]
fn hallway_query_publishes_the_same_owner_to_the_scene() {
    // +0xa400's controlled zero return still leaves a valid factory interface.
    // This is not a successful hallway resource load.
    for queue in [false, true] {
        let mut loader = Loader::new(queue, Ok(0));
        let mut scene = scene();
        let mut frame = AgentLoadFrame([0; 0xa8]);
        assert_eq!(
            load_scene_2ff0(&mut loader, &mut scene, FILE, NAME, &mut frame),
            Ok(1)
        );
        assert_eq!(loader.factory.allocations.len(), usize::from(queue));
        assert_eq!(loader.factory.loads.len(), usize::from(queue));
        assert_eq!(loader.primary, queue.then_some(HALL + 4));
        assert_eq!(loader.queried, queue.then_some(HALL));
        assert_eq!(scene.words[0x180 / 4], if queue { HALL } else { 0 });
        assert_eq!(scene.words[0x3e4 / 4], scene.words[0x180 / 4]);
        if queue {
            assert_eq!(loader.factory.allocations, [(0x58, 0x96e2)]);
            assert_eq!(loader.factory.loads, [(HALL, ENTRY, ENTRY + 0x20)]);
            assert_eq!(loader.heap.word(HALL, 0), SECONDARY_TABLE);
            assert_eq!(loader.heap.word(HALL + 4, 0), PRIMARY_TABLE);
            assert_eq!(loader.heap.word(HALL + 8, 0), BUILDING);
        }
        let mut out = u32::MAX;
        let eax = query_secondary_12d0(0x303, &mut out, |offset| {
            scene
                .words
                .get(((0x130 + offset) / 4) as usize)
                .copied()
                .ok_or(LinkError::UnexpectedCall)
        })
        .unwrap();
        assert_eq!((eax, out), if queue { (1, HALL) } else { (0, 0) });
    }
}

#[test]
fn missing_loader_and_unknown_query_target_are_explicit() {
    let mut loader = Loader::new(true, Err(HallwayFactoryError::Unported(0xa400)));
    let mut scene = scene();
    let mut frame = AgentLoadFrame([0; 0xa8]);
    assert_eq!(
        load_scene_2ff0(&mut loader, &mut scene, FILE, NAME, &mut frame),
        Err(AgentLoadError::Host(LinkError::Factory(
            HallwayFactoryError::Unported(0xa400)
        )))
    );
    assert_eq!(loader.queried, None);

    let mut loader = Loader::new(true, Ok(0));
    loader.heap.set_word(PRIMARY_TABLE, 0xdead_beef, 0);
    let mut scene = self::scene();
    assert_eq!(
        load_scene_2ff0(&mut loader, &mut scene, FILE, NAME, &mut frame),
        Err(AgentLoadError::Host(LinkError::QueryTarget(0xdead_beef)))
    );
    assert_eq!(scene.words[0x180 / 4], 0);
}
