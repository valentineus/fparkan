use super::*;
use crate::animesh::agent::loader::{
    load_scene_2ff0, AgentLoadCall, AgentLoadFrame, AgentLoaderHost,
};
use crate::animesh::agent::name_rows::{AgentNameAllocator, AgentNameRows};
use fparkan_x87::control::owner_init::{initialize_interfaces_7830_4_0, ControlInitHost};
use std::num::NonZeroU32;

const SCENE: u32 = 0x1000_0000;
const CONTROL: u32 = 0x2000_0000;
const MESH: u32 = 0x3000_0000;
const RESOURCE: u32 = 0x4000_0000;
const HEADER: u32 = 0x4100_0000;
const FILE: u32 = 0x5000_0000;
const NAME: u32 = 0x5000_0100;
const NAMES: u32 = 0x6000_0000;
const EXTERNAL: u32 = 0x7000_0000;

struct Loader {
    control: ControlInitImage,
    published_during_queries: Vec<(u32, u32)>,
}

impl AgentNameAllocator for Loader {
    fn allocate_names(&mut self, size: u32) -> Option<Vec<u8>> {
        Some(vec![0xa5; size as usize])
    }
    fn release_names(&mut self, _: Vec<u8>) {}
}

impl AgentLoaderHost for Loader {
    type Error = &'static str;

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
        0x8000_0000 + rva
    }

    fn invoke(
        &mut self,
        scene: &mut AgentLoadImage,
        call: AgentLoadCall,
    ) -> Result<AgentLoadReply, Self::Error> {
        use AgentLoadCall as C;
        let eax = match call {
            C::OpenResource { .. } => RESOURCE,
            C::ResourceIndex { .. } => 0,
            C::ResourceEntry { .. } => HEADER,
            C::ResourceBase { .. } => HEADER,
            C::LoadMesh { .. } => MESH,
            C::Assign { object: MESH, .. } => 0,
            C::LoadMaterial { .. } | C::CreateLight { .. } => 0,
            C::LoadControl { owner, .. } => {
                assert_eq!(owner, SCENE);
                // Control +0x6c2c stores the outer supplied by LoadControlSystem.
                self.control[0x18 / 4] = owner;
                CONTROL + 0x14
            }
            C::Assign {
                object,
                selector,
                destination,
            } if object == CONTROL + 0x14 => {
                self.published_during_queries
                    .push((scene.words[0x168 / 4], scene.words[0x328 / 4]));
                return assign_control_interface_2ff0(
                    scene,
                    &self.control,
                    CONTROL,
                    selector,
                    destination,
                )
                .ok_or("control destination");
            }
            C::Queue => 0x4200_0000,
            C::QueueEnabled { .. } | C::Release { .. } => 0,
            _ => return Err("unexpected loader call"),
        };
        Ok(AgentLoadReply { eax, output: 0 })
    }

    fn read(&mut self, address: u32, size: u32) -> Result<u32, Self::Error> {
        match (address, size) {
            (FILE | NAME, 1) | (HEADER, 4) => Ok(0),
            _ => Err("unexpected read"),
        }
    }
    fn write(&mut self, _: u32, _: u32) -> Result<(), Self::Error> {
        Err("unexpected write")
    }
    fn allocate(&mut self, _: u32) -> Result<u32, Self::Error> {
        Err("unexpected allocation")
    }
    fn release(&mut self, _: u32) -> Result<(), Self::Error> {
        Err("unexpected release")
    }
}

fn load() -> (AgentLoadImage, Loader) {
    let mut scene = AgentLoadImage {
        words: [0; 0x7bc / 4],
        names: AgentNameRows {
            storage: None,
            length: 0,
            capacity: 0,
        },
    };
    let mut host = Loader {
        control: [0; 0x5c4 / 4],
        published_during_queries: Vec::new(),
    };
    let mut frame = AgentLoadFrame([0; 0xa8]);
    assert_eq!(
        load_scene_2ff0(&mut host, &mut scene, FILE, NAME, &mut frame),
        Ok(1)
    );
    (scene, host)
}

struct Init<'a> {
    link: ControlSceneLink<'a>,
    calls: Vec<(u32, u32)>,
}

impl ControlInitHost for Init<'_> {
    type Error = ControlLinkError<&'static str>;

    fn query(
        &mut self,
        owner: &mut ControlInitImage,
        selector: u32,
        offset: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error> {
        let outer = owner[0x18 / 4];
        let field = owner[0x4c / 4];
        let output = &mut owner[offset as usize / 4];
        let status =
            self.link
                .query_77f0(outer, field, selector, output, stack, |_, _, _, _| {
                    Err("external scene")
                })?;
        self.calls.push((selector, status));
        Ok(())
    }
    fn get_queue(
        &mut self,
        _: &mut ControlInitImage,
        _: &mut X87Stack,
    ) -> Result<u32, Self::Error> {
        Ok(0)
    }
    fn get_world(
        &mut self,
        _: &mut ControlInitImage,
        _: &mut X87Stack,
    ) -> Result<u32, Self::Error> {
        Ok(0)
    }
    fn device(&mut self, _: u32, _: u32) -> Result<&mut [u32; 18], Self::Error> {
        Err(ControlLinkError::External("unexpected device"))
    }
}

#[test]
fn loaded_scene_publishes_control_before_initialization_queries_it() {
    let (scene, mut loader) = load();
    assert_eq!(scene.words[1], 0);
    assert_eq!(loader.control[0x18 / 4], SCENE);
    assert_eq!(loader.control[0x38 / 4], 0);
    assert_eq!(loader.published_during_queries.len(), 5);
    assert!(loader
        .published_during_queries
        .iter()
        .all(|&(_, published)| published == 0));
    assert_eq!(loader.published_during_queries[4].0, CONTROL + 0xc);
    assert_eq!(scene.words[0x168 / 4], CONTROL + 0xc);
    assert_eq!(scene.words[0x328 / 4], scene.words[0x168 / 4]);

    let mut init = Init {
        link: ControlSceneLink {
            scene: &scene,
            scene_address: SCENE,
            control_address: CONTROL,
        },
        calls: Vec::new(),
    };
    let mut stack = X87Stack::EMPTY;
    initialize_interfaces_7830_4_0(
        &mut loader.control,
        NonZeroU32::new(CONTROL).unwrap(),
        &mut init,
        &mut stack,
    )
    .unwrap();
    assert_eq!(loader.control[0x38 / 4], scene.words[0x328 / 4]);
    assert!(init.calls.contains(&(0x204, 1)));
}

#[test]
fn scene_outer_delegates_and_preserves_external_effects() {
    let (mut scene, loader) = load();
    // Supply only the external-query boundary. This does not load an aggregated scene.
    scene.words[1] = EXTERNAL;
    let link = ControlSceneLink {
        scene: &scene,
        scene_address: SCENE,
        control_address: CONTROL,
    };
    let mut output = 0x1234;
    let mut stack = X87Stack::EMPTY;
    let result = link.query_77f0(
        loader.control[0x18 / 4],
        loader.control[0x4c / 4],
        0x204,
        &mut output,
        &mut stack,
        |receiver, selector, out, stack| {
            assert_eq!((receiver, selector, *out), (EXTERNAL, 0x204, 0x1234));
            *out = 0x5678;
            stack.fld_m32(0x3f80_0000);
            Ok::<_, &'static str>(0x89ab_cdef)
        },
    );
    assert_eq!(result, Ok(0x89ab_cdef));
    assert_eq!(output, 0x5678);
    assert_eq!(stack.fstp_m32(), 0x3f80_0000);
    assert_eq!(
        link.query_77f0(
            loader.control[0x18 / 4],
            loader.control[0x4c / 4],
            0x204,
            &mut output,
            &mut stack,
            |_, _, _, _| Err("external scene")
        ),
        Err(ControlLinkError::External("external scene"))
    );
    assert_eq!(output, 0x5678);
}
