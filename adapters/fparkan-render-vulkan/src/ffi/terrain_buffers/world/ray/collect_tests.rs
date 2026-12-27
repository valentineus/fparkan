use super::super::Ngi;
use super::*;
use crate::ffi::dx7_tests::started_textures;
use fparkan_world::registry::registration::register_object_55f0;
use fparkan_x87::terrain::world::collect::{collect_174b0, CollectHost};

struct CollectCalls<'a> {
    dx7: &'a mut Dx7,
    classes: &'a [u32],
    errno: &'a mut u32,
    mesh: mesh_children::Runtime,
}

fn agent_sphere(
    heap: &Heap,
    stack: &mut X87Stack,
    provider: u32,
    selector: u32,
    output: &mut [u32; 4],
) -> Result<u32, WorldRayError> {
    let slot = ANIMESH_RAY + 0x24;
    let method = heap.word(slot, 0x173a0);
    if method != ANIMESH_SPHERE {
        return Err(dispatch(0x173a0, provider, ANIMESH_RAY));
    }
    Ok(mesh_sphere(heap, stack, provider, selector, output))
}

impl CollectHost for CollectCalls<'_> {
    type Error = WorldRayError;

    fn first_landscape_79d0(
        &mut self,
        heap: &mut Heap,
        queue: u32,
        _: &mut X87Stack,
    ) -> Result<u32, Self::Error> {
        let table = heap.word(queue, 0x174b5);
        if table != WORLD_QUEUE {
            return Err(dispatch(0x174b9, queue, table));
        }
        Ok(first_landscape_79d0(
            queue,
            |receiver, kind, count| {
                assert_eq!((receiver, kind), (queue, 1));
                class_objects_7a00(self.classes, kind, count)
            },
            |address| self.classes[((address - 0x1003_a758) / 4) as usize],
        ))
    }

    fn scene_class(
        &mut self,
        heap: &mut Heap,
        scene: u32,
        _: &mut X87Stack,
    ) -> Result<u32, Self::Error> {
        let table = heap.word(scene, 0x17354);
        match table {
            LANDSCAPE_SCENE => Ok(1),
            BUILDING_TABLE => Ok(building_kind()),
            ANIMESH_SCENE => {
                let method = heap.word(table + 0x2c, 0x17354);
                if method != 0x1000_2fd0 {
                    return Err(dispatch(0x17354, scene, table));
                }
                Ok(heap.word(scene + 0x6d8, 0x2fd0))
            }
            _ => Err(dispatch(0x17354, scene, table)),
        }
    }

    fn query_provider(
        &mut self,
        heap: &mut Heap,
        scene: u32,
        iid: u32,
        output: &mut Option<u32>,
        _: &mut X87Stack,
    ) -> Result<u32, Self::Error> {
        let mut pointer = output.unwrap_or(0);
        let result = query_scene(heap, scene, iid, &mut pointer)?;
        if result != 0 || pointer != output.unwrap_or(0) {
            *output = Some(pointer);
        }
        Ok(result)
    }

    fn sphere(
        &mut self,
        heap: &mut Heap,
        provider: u32,
        selector: u32,
        output: &mut [u32; 4],
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error> {
        let table = heap.word(provider, 0x173a0);
        match table {
            LANDSCAPE_RAY => {
                landscape_sphere(output);
            }
            BUILDING_RAY => {
                building_sphere(heap, stack, provider, selector, output)?;
            }
            ANIMESH_RAY => {
                agent_sphere(heap, stack, provider, selector, output)?;
            }
            _ => return Err(dispatch(0x173a0, provider, table)),
        }
        Ok(())
    }

    fn children(
        &mut self,
        heap: &mut Heap,
        scene: u32,
        endpoints: [u32; 2],
        radius: u32,
        output: &mut Option<u32>,
        stack: &mut X87Stack,
    ) -> Result<u32, Self::Error> {
        assert!((0..32).all(|i| !heap.mapped(FRAME + i)));
        let mut words = vec![0; 8];
        words[7] = scene;
        heap.blocks.insert(FRAME, words);
        let query = SceneChildrenQuery {
            scene,
            endpoints,
            radius,
            output_slot: FRAME + 0x1c,
        };
        let mut calls = CollectSceneCalls {
            inner: SceneCalls {
                dx7: self.dx7,
                errno: self.errno,
            },
            mesh: &mut self.mesh,
        };
        let table = heap.word(scene, 0x17478);
        let result = match table {
            LANDSCAPE_SCENE => scene_children_552e0(heap, stack, query, &mut calls),
            BUILDING_TABLE => building_children_33050(heap, stack, query, &mut calls),
            ANIMESH_SCENE => {
                let method = heap.word(table + 0x3c, 0x17478);
                if method != 0x1001_7e00 {
                    heap.blocks.remove(&FRAME);
                    return Err(dispatch(0x17478, scene, table));
                }
                fparkan_x87::terrain::scene::children::scene_children_17e00(
                    heap, stack, query, &mut calls,
                )
            }
            _ => {
                heap.blocks.remove(&FRAME);
                return Err(dispatch(0x17478, scene, table));
            }
        };
        *output = Some(heap.word(FRAME + 0x1c, 0x17488));
        heap.blocks.remove(&FRAME);
        result.map_err(|error| match error {
            SceneChildrenError::Host(error) => error,
            SceneChildrenError::InvalidRead { rva, address } => {
                WorldRayError::Read { rva, address }
            }
        })
    }

    fn allocate(&mut self, heap: &mut Heap, bytes: u32, rva: u32) -> Result<u32, Self::Error> {
        Ok(new_block(heap, self.dx7, bytes, rva))
    }

    fn release(&mut self, heap: &mut Heap, address: u32, rva: u32) -> Result<(), Self::Error> {
        delete_block(heap, self.dx7, address, rva);
        Ok(())
    }
}

// The test adds the Agent dispatches absent from the renderer's scene boundary.
struct CollectSceneCalls<'a> {
    inner: SceneCalls<'a>,
    mesh: &'a mut mesh_children::Runtime,
}

impl SceneChildrenHost for CollectSceneCalls<'_> {
    type Error = WorldRayError;

    fn dispatch(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        call: SceneChildrenDispatch<'_>,
    ) -> Result<u32, Self::Error> {
        if let SceneChildrenDispatch::Search {
            receiver,
            query,
            output_slot,
        } = call
        {
            let table = heap.word(receiver, 0x55345);
            if table == ANIMESH_RAY {
                let slot = table + 0x20;
                let method = heap.word(slot, 0x55345);
                if method != 0x1001_42d0 {
                    return Err(dispatch(0x55345, receiver, table));
                }
                return mesh_children::with_packet(heap, query, |heap, point| {
                    mesh_children::search(
                        heap,
                        stack,
                        self.inner.dx7,
                        self.mesh,
                        receiver,
                        point,
                        output_slot,
                    )
                });
            }
            if table == LANDSCAPE_RAY {
                return mesh_children::with_packet(heap, query, |heap, point| {
                    let mut calls = CollectLandscapeCalls {
                        inner: ChildrenCalls {
                            dx7: self.inner.dx7,
                        },
                    };
                    landscape_children_12200(
                        heap,
                        stack,
                        self.inner.errno,
                        receiver.wrapping_sub(0x138),
                        point,
                        output_slot,
                        &mut calls,
                    )
                    .map_err(|error| match error {
                        LandscapeChildrenError::Host(error) => error,
                        LandscapeChildrenError::UninitializedInterface { rva } => {
                            WorldRayError::Distance { rva }
                        }
                    })
                });
            }
            return self.inner.dispatch(
                heap,
                stack,
                SceneChildrenDispatch::Search {
                    receiver,
                    query,
                    output_slot,
                },
            );
        }
        self.inner.dispatch(heap, stack, call)
    }
}

struct CollectLandscapeCalls<'a> {
    inner: ChildrenCalls<'a>,
}

impl LandscapeChildrenHost for CollectLandscapeCalls<'_> {
    type Error = WorldRayError;

    fn query(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        errno: &mut u32,
        child: u32,
        iid: u32,
        output: &mut Option<u32>,
    ) -> Result<u32, Self::Error> {
        self.inner.query(heap, stack, errno, child, iid, output)
    }

    fn sphere(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        errno: &mut u32,
        provider: u32,
        mode: u32,
        output: &mut [u32; 4],
    ) -> Result<u32, Self::Error> {
        if heap.word(provider, 0x12608) == ANIMESH_RAY {
            return agent_sphere(heap, stack, provider, mode, output);
        }
        self.inner
            .sphere(heap, stack, errno, provider, mode, output)
    }

    fn allocate(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        errno: &mut u32,
        bytes: u32,
    ) -> Result<u32, Self::Error> {
        self.inner.allocate(heap, stack, errno, bytes)
    }

    fn release(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        errno: &mut u32,
        address: u32,
    ) -> Result<(), Self::Error> {
        self.inner.release(heap, stack, errno, address)
    }

    fn scene_children(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        errno: &mut u32,
        scene: u32,
        output: u32,
    ) -> Result<u32, Self::Error> {
        self.inner.scene_children(heap, stack, errno, scene, output)
    }

    fn scene_matrix(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        errno: &mut u32,
        child: u32,
        selector: u32,
        output: &mut u32,
    ) -> Result<u32, Self::Error> {
        self.inner
            .scene_matrix(heap, stack, errno, child, selector, output)
    }
}

pub(in super::super) fn collect_world(
    ngi: &mut Ngi,
    dx7: &mut Dx7,
    world: u32,
    sphere: u32,
    mask: u32,
    output: u32,
    stack: &mut X87Stack,
    errno: &mut u32,
) -> Result<u32, fparkan_x87::terrain::world::collect::CollectError<WorldRayError>> {
    let table = ngi.heap.word(world, 0x174b0);
    assert_eq!(ngi.heap.word(table + 0xc, 0x174b0), TERRAIN + 0x174b0);
    let mut calls = CollectCalls {
        dx7,
        classes: &ngi.classes_3a758,
        errno,
        mesh: mesh_children::Runtime::default(),
    };
    let result = collect_174b0(
        &mut calls,
        &mut ngi.heap,
        world,
        sphere,
        mask,
        output,
        stack,
    );
    calls.mesh.run_callbacks(&mut ngi.heap, calls.dx7);
    calls.mesh.unload(&mut ngi.heap);
    result
}

pub(in super::super) fn register_fixture_scene(ngi: &mut Ngi, scene: u32, kind: u32) {
    let queue = ngi.world_queue_79516c;
    assert_eq!(queue, ngi.queue_7951f0);
    let mut count = ngi.heap.word(queue + 4, 0x55f0);
    let registered = register_object_55f0(
        &mut ngi.groups_1554a8,
        &mut ngi.classes_3a758,
        &mut count,
        60_000,
        0,
        &[],
        scene,
        0,
        None,
        None,
        0,
        &mut ngi.heap,
        |heap, scene| heap.word(scene + 0x120, 0x560c),
        |heap, scene| {
            let table = heap.word(scene, 0x2fd0);
            let actual = match table {
                LANDSCAPE_SCENE => 1,
                ANIMESH_SCENE => {
                    assert_eq!(heap.word(table + 0x2c, 0x2fd0), 0x1000_2fd0);
                    heap.word(scene + 0x6d8, 0x2fd0)
                }
                _ => panic!("unknown scene table {table:#x}"),
            };
            assert_eq!(actual, kind);
            actual
        },
        |heap, scene, id| {
            heap.set_word(scene + 0x120, id, 0x599f);
            scene
        },
        |heap, scene, iid, output| query_scene(heap, scene, iid, output).unwrap(),
        |_, _, _, _| unreachable!(),
        |_, _| unreachable!(),
        |_, _, _, _| unreachable!(),
        |_, _, _| unreachable!(),
        |_, _, _, _, _, _| unreachable!(),
    );
    assert_eq!(registered, 1);
    ngi.heap.set_word(queue + 4, count, 0x5a19);
}

#[test]
fn collect_uses_live_queue_landscape_and_scene_children() {
    const LAND: u32 = 0x3502_0000;
    const GRID: u32 = 0x3503_0000;
    const ROW: u32 = 0x3504_0000;
    const SPHERE: u32 = 0x3505_0000;
    const MASK: u32 = 0x3506_0000;
    const OUTPUT: u32 = 0x3507_0000;
    let (mut dx7, mut ngi) = started_textures();
    ngi.init_world_queue_13ec8(&mut dx7).unwrap();
    ngi.acquire_terrain_world_14198(&mut dx7);
    let world = ngi.world_7951a4;
    assert_ne!(world, 0);
    assert_eq!(ngi.terrain_get_world_166a0(&mut dx7), world);
    assert_eq!(ngi.heap.word(world + 8, 0x174b5), ngi.queue_7951f0);
    let heap = &mut ngi.heap;
    for (base, words) in [
        (LAND, 0x7d40 / 4),
        (GRID, 9),
        (ROW, 3),
        (SPHERE, 4),
        (MASK, 1),
        (OUTPUT, 1),
    ] {
        heap.blocks.insert(base, vec![0; words]);
    }
    for (address, value) in [
        (LAND, 0x1006_44d0),
        (LAND + 4, LANDSCAPE_SCENE),
        (LAND + 0x138, LANDSCAPE_RAY),
        (LAND + 0x7b60, GRID),
        (LAND + 0x7b70, ROW),
        (GRID + 0x14, 0x3f80_0000),
        (GRID + 0x18, 0x3f80_0000),
        (GRID + 0x1c, 1),
        (GRID + 0x20, 1),
        (MASK, 2),
        (OUTPUT, 0xdead_beef),
    ] {
        heap.set_word(address, value, 0);
    }
    let mut errno = 17;
    let mut stack = X87Stack::EMPTY;
    let before = heap.clone();
    assert_eq!(
        collect_world(&mut ngi, &mut dx7, world, SPHERE, MASK, OUTPUT, &mut stack, &mut errno),
        Ok(0)
    );
    assert_eq!(ngi.heap, before);
    register_fixture_scene(&mut ngi, LAND + 4, 1);
    assert_eq!(
        collect_world(&mut ngi, &mut dx7, world, SPHERE, MASK, OUTPUT, &mut stack, &mut errno),
        Ok(1)
    );
    let data = ngi.heap.word(OUTPUT, 0);
    assert_eq!(ngi.heap.word(world + 0x88, 0), data);
    assert_eq!(ngi.heap.word(world + 0x8c, 0), 1);
    assert_eq!(ngi.heap.word(world + 0x90, 0), 50);
    assert_eq!(ngi.heap.word(data, 0), LAND + 4);
    assert_eq!(errno, 17);
    ngi.classes_3a758[3001] = 0;
    ngi.classes_3a758[3002] = 0;
    for address in [LAND, GRID, ROW, SPHERE, MASK, OUTPUT] {
        ngi.heap.blocks.remove(&address).unwrap();
    }
    ngi.close_terrain_world_144fa(&mut dx7);
    ngi.close_world_queue_136b1(&mut dx7);
}
