//! Calls made by Terrain's World ray through the live scene registry.

use fparkan_msh::animesh_scene::{query::query_interface_1320, sphere::mesh_sphere_14580};
use fparkan_terrain::building_children::children_33080;
use fparkan_terrain::building_kind;
use fparkan_terrain::building_query::{query_33ab0, BUILDING_TABLE, SCENE_TABLE};
use fparkan_terrain::building_sphere::sphere_330a0;
use fparkan_terrain::landscape::query_scene_10680;
use fparkan_world::registry::{class_objects_7a00, first_landscape_79d0};
use fparkan_x87::{
    ngi32::driver::{delete_block, new_block, Heap},
    terrain::{
        landscape::{
            children::{landscape_children_12200, LandscapeChildrenError, LandscapeChildrenHost},
            ray::{
                face::{face_10910, FaceScales},
                landscape_ray_14b20, FaceView, LandscapeRayError, LandscapeRayHost, RayGrid,
            },
        },
        scene::{
            children::{
                building_children_33050, scene_children_17e00, scene_children_552e0,
                SceneChildrenDispatch, SceneChildrenError, SceneChildrenHost, SceneChildrenQuery,
            },
            children_17760, children_54c40,
        },
        world::ray::{cast_ray_171d0, RayChildren, RayError, RayHit, RayHost},
    },
    X87Stack,
};

use super::{Dx7, TERRAIN, WORLD_TABLE};

#[cfg(test)]
mod mesh_children;

// Landscape objects retain the Terrain image's original interface addresses.
const LANDSCAPE_SCENE: u32 = 0x1006_4474;
const LANDSCAPE_RAY: u32 = 0x1006_4404;
const WORLD_QUEUE: u32 = 0x1002_0a18;
const ANIMESH_SCENE: u32 = 0x1002_01d4;
const ANIMESH_RAY: u32 = 0x1002_053c;
const BUILDING_RAY: u32 = 0x1006_546c;
const ANIMESH_SPHERE: u32 = 0x1001_4580;
// Temporary caller storage for the five arguments to scene slot +0x3c.
const FRAME: u32 = 0x5ffb_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorldRayError {
    Dispatch { rva: u32, receiver: u32, table: u32 },
    AniMeshDispatch { rva: u32, receiver: u32, table: u32 },
    Axis { rva: u32, axis: u32 },
    Distance { rva: u32 },
    Read { rva: u32, address: u32 },
}

fn dispatch(rva: u32, receiver: u32, table: u32) -> WorldRayError {
    WorldRayError::Dispatch {
        rva,
        receiver,
        table,
    }
}

fn query_scene(
    heap: &mut Heap,
    scene: u32,
    iid: u32,
    output: &mut u32,
) -> Result<u32, WorldRayError> {
    let table = heap.word(scene, 0x17274);
    let mut error = None;
    let result = match table {
        LANDSCAPE_SCENE => query_scene_10680(heap, scene, iid, output, |outer, _, _| {
            error = Some(dispatch(0x10694, outer, heap.word(outer, 0x1068f)));
            0
        }),
        BUILDING_TABLE => {
            // The building's local query reads the embedded scene's slot zero.
            if heap.word(scene.wrapping_add(0x14), 0x33ab0) == 0 {
                let embedded = heap.word(scene.wrapping_add(8), 0x33acb);
                if embedded != SCENE_TABLE {
                    return Err(dispatch(0x33ad2, scene.wrapping_add(8), embedded));
                }
            }
            let installed = !heap.mapped(SCENE_TABLE);
            if installed {
                heap.map_module(SCENE_TABLE, 0x1003_39f0_u32.to_le_bytes().to_vec().into());
            }
            let result = query_33ab0(heap, scene, iid, output, |heap, receiver, _, _, _| {
                error = Some(dispatch(0x33ac1, receiver, heap.word(receiver, 0x33abc)));
                0
            });
            if installed {
                heap.modules.remove(&SCENE_TABLE);
            }
            result
        }
        ANIMESH_SCENE => {
            let outer = heap.word(scene.wrapping_add(4), 0x1320);
            if outer != 0 && iid != 0x15 {
                let table = heap.word(outer, 0x1336);
                if table == BUILDING_TABLE {
                    return query_scene(heap, outer, iid, output);
                }
                return Err(dispatch(0x1336, outer, table));
            }
            return query_interface_1320(
                outer,
                iid,
                output,
                |offset| Ok(heap.word(scene.wrapping_add(offset), 0x1350)),
                |receiver, _, _| Err(dispatch(0x1336, receiver, heap.word(receiver, 0x1336))),
            );
        }
        _ => return Err(dispatch(0x17274, scene, table)),
    };
    if let Some(error) = error {
        return Err(error);
    }
    Ok(result)
}

struct WorldRayHost<'a> {
    heap: &'a mut Heap,
    dx7: &'a mut Dx7,
    classes: &'a [u32],
    errno: &'a mut u32,
}

impl RayHost for WorldRayHost<'_> {
    type World = u32;
    type Scene = u32;
    type Provider = u32;
    type Children = u32;
    type Error = WorldRayError;

    fn first_landscape_79d0(
        &mut self,
        world: u32,
        _: &mut X87Stack,
    ) -> Result<Option<u32>, Self::Error> {
        let queue = self.heap.word(world.wrapping_add(8), 0x171d6);
        let table = self.heap.word(queue, 0x171da);
        if table != WORLD_QUEUE {
            return Err(dispatch(0x171dc, queue, table));
        }
        let scene = first_landscape_79d0(
            queue,
            |receiver, kind, count| {
                assert_eq!((receiver, kind), (queue, 1));
                class_objects_7a00(self.classes, kind, count)
            },
            |address| {
                *self
                    .classes
                    .get((address.wrapping_sub(0x1003_a758) / 4) as usize)
                    .expect("World3D.dll RVA 0x79ee: missing class object")
            },
        );
        Ok((scene != 0).then_some(scene))
    }

    fn scene_class(&mut self, scene: u32, _: &mut X87Stack) -> Result<u32, Self::Error> {
        let table = self.heap.word(scene, 0x17248);
        match table {
            LANDSCAPE_SCENE => Ok(1),
            BUILDING_TABLE => Ok(building_kind()),
            _ => Err(dispatch(0x17248, scene, table)),
        }
    }

    fn query_provider(
        &mut self,
        scene: u32,
        iid: u32,
        output: &mut Option<u32>,
        _: &mut X87Stack,
    ) -> Result<u32, Self::Error> {
        let mut pointer = output.unwrap_or(0);
        let result = query_scene(self.heap, scene, iid, &mut pointer)?;
        if result != 0 || pointer != output.unwrap_or(0) {
            *output = Some(pointer);
        }
        Ok(result)
    }

    fn trace_provider(
        &mut self,
        provider: u32,
        mode: u32,
        origin: &[u32; 3],
        filter: &[u32; 8],
        hit: &mut RayHit<'_>,
        stack: &mut X87Stack,
    ) -> Result<u32, Self::Error> {
        let table = self.heap.word(provider, 0x1728b);
        if table != LANDSCAPE_RAY {
            return Err(dispatch(0x1728b, provider, table));
        }
        let mut land = LandscapeRay {
            heap: self.heap,
            provider,
        };
        landscape_ray_14b20(&mut land, stack, self.errno, mode, origin, filter, hit).map_err(
            |error| match error {
                LandscapeRayError::Host(error) => error,
                LandscapeRayError::InvalidAxis { rva, axis } => WorldRayError::Axis { rva, axis },
                LandscapeRayError::UninitializedDistance { rva } => WorldRayError::Distance { rva },
            },
        )
    }

    fn children(
        &mut self,
        scene: u32,
        from: &[u32; 3],
        to: &[u32; 3],
        zero: u32,
        output: &mut RayChildren<u32, u32>,
        stack: &mut X87Stack,
    ) -> Result<u32, Self::Error> {
        // Keep the caller's endpoint alias and its initialized output slot.
        assert!((0..32).all(|i| !self.heap.mapped(FRAME + i)));
        let mut words = Vec::from(*from);
        words.extend_from_slice(to);
        words.extend([zero, scene]);
        self.heap.blocks.insert(FRAME, words);
        let query = SceneChildrenQuery {
            scene,
            endpoints: [
                FRAME,
                if std::ptr::eq(from, to) {
                    FRAME
                } else {
                    FRAME + 0xc
                },
            ],
            radius: zero,
            output_slot: FRAME + 0x1c,
        };
        let mut calls = SceneCalls {
            dx7: self.dx7,
            errno: self.errno,
        };
        let table = self.heap.word(scene, 0x172f5);
        let result = match table {
            LANDSCAPE_SCENE => scene_children_552e0(self.heap, stack, query, &mut calls),
            BUILDING_TABLE => building_children_33050(self.heap, stack, query, &mut calls),
            _ => {
                self.heap.blocks.remove(&FRAME);
                return Err(dispatch(0x172f5, scene, table));
            }
        };
        let list = self.heap.word(FRAME + 0x1c, 0x55345);
        self.heap.blocks.remove(&FRAME);
        *output = if list == scene {
            RayChildren::Scene(scene)
        } else if list == 0 {
            RayChildren::Null
        } else {
            RayChildren::List(list)
        };
        result.map_err(|error| match error {
            SceneChildrenError::Host(error) => error,
            SceneChildrenError::InvalidRead { rva, address } => {
                WorldRayError::Read { rva, address }
            }
        })
    }

    fn child_at(
        &mut self,
        children: RayChildren<u32, u32>,
        offset: u32,
    ) -> Result<u32, Self::Error> {
        let base = match children {
            RayChildren::Scene(scene) | RayChildren::List(scene) => scene,
            RayChildren::Null => return Err(dispatch(0x1730e, 0, 0)),
        };
        Ok(self.heap.word(base.wrapping_add(offset), 0x1730e))
    }
}

// Resolve the virtual slots used by Terrain.dll +0x552e0 on the live scene.
struct SceneCalls<'a> {
    dx7: &'a mut Dx7,
    errno: &'a mut u32,
}

impl SceneChildrenHost for SceneCalls<'_> {
    type Error = WorldRayError;

    fn dispatch(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        call: SceneChildrenDispatch<'_>,
    ) -> Result<u32, Self::Error> {
        match call {
            SceneChildrenDispatch::Query { scene, iid, output } => {
                let result = query_scene(heap, scene, iid, output)?;
                Ok(result)
            }
            SceneChildrenDispatch::BaseList { scene, output_slot } => {
                let table = heap.word(scene, 0x55345);
                if table == ANIMESH_SCENE {
                    return Ok(children_17760(heap, scene, output_slot, |rva| {
                        panic!("AniMesh.dll RVA {rva:#x}: null child output")
                    }));
                }
                if table != LANDSCAPE_SCENE {
                    return Err(dispatch(0x55345, scene, table));
                }
                Ok(children_54c40(heap, scene, output_slot, |rva| {
                    panic!("Terrain.dll RVA {rva:#x}: null child output")
                }))
            }
            SceneChildrenDispatch::Search {
                receiver,
                query,
                output_slot,
            } => {
                let table = heap.word(receiver, 0x55345);
                if table == BUILDING_RAY {
                    const SLOT: u32 = ANIMESH_RAY + 0x20;
                    const METHOD: u32 = 0x1001_42d0;
                    return children_33080(
                        heap,
                        receiver,
                        FRAME + 0x40,
                        output_slot,
                        |heap, mesh, slot| {
                            let method = if heap.mapped(slot) {
                                Ok(heap.word(slot, 0x33094))
                            } else if slot == SLOT {
                                Ok(METHOD)
                            } else {
                                Err(dispatch(0x33094, mesh, slot.wrapping_sub(0x20)))
                            }?;
                            if method != METHOD {
                                return Err(dispatch(0x33094, mesh, slot.wrapping_sub(0x20)));
                            }
                            Ok(method)
                        },
                        |_, mesh, method, _, _| {
                            debug_assert_eq!(method, METHOD);
                            Err(WorldRayError::AniMeshDispatch {
                                rva: 0x142d0,
                                receiver: mesh,
                                table: ANIMESH_RAY,
                            })
                        },
                    );
                }
                if table == ANIMESH_RAY {
                    return Err(dispatch(0x17e65, receiver, table));
                }
                if table != LANDSCAPE_RAY {
                    return Err(dispatch(0x55345, receiver, table));
                }
                const PACKET: u32 = FRAME + 0x40;
                assert!((0..28).all(|i| !heap.mapped(PACKET + i)));
                heap.blocks.insert(PACKET, query.to_vec());
                let mut calls = ChildrenCalls { dx7: self.dx7 };
                let result = landscape_children_12200(
                    heap,
                    stack,
                    self.errno,
                    receiver.wrapping_sub(0x138),
                    PACKET,
                    output_slot,
                    &mut calls,
                );
                heap.blocks.remove(&PACKET);
                result.map_err(|error| match error {
                    LandscapeChildrenError::Host(error) => error,
                    LandscapeChildrenError::UninitializedInterface { rva } => {
                        WorldRayError::Distance { rva }
                    }
                })
            }
            SceneChildrenDispatch::Forward { query } => {
                let table = heap.word(query.scene, 0x33065);
                if table != ANIMESH_SCENE {
                    return Err(dispatch(0x33065, query.scene, table));
                }
                scene_children_17e00(heap, stack, query, self).map_err(|error| match error {
                    SceneChildrenError::Host(error) => error,
                    SceneChildrenError::InvalidRead { rva, address } => {
                        WorldRayError::Read { rva, address }
                    }
                })
            }
        }
    }
}

struct ChildrenCalls<'a> {
    dx7: &'a mut Dx7,
}

impl LandscapeChildrenHost for ChildrenCalls<'_> {
    type Error = WorldRayError;

    fn query(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        _: &mut u32,
        child: u32,
        iid: u32,
        output: &mut Option<u32>,
    ) -> Result<u32, Self::Error> {
        let mut pointer = output.unwrap_or(0);
        let result = query_scene(heap, child, iid, &mut pointer)?;
        if result != 0 || pointer != output.unwrap_or(0) {
            *output = Some(pointer);
        }
        Ok(result)
    }

    fn sphere(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        _: &mut u32,
        receiver: u32,
        mode: u32,
        output: &mut [u32; 4],
    ) -> Result<u32, Self::Error> {
        let table = heap.word(receiver, 0x12608);
        if table == BUILDING_RAY {
            return building_sphere(heap, stack, receiver, mode, output);
        }
        if table != LANDSCAPE_RAY {
            return Err(dispatch(0x12608, receiver, table));
        }
        // Terrain.dll +0x11260 writes this sphere to the output.
        Ok(landscape_sphere(output))
    }

    fn allocate(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        _: &mut u32,
        bytes: u32,
    ) -> Result<u32, Self::Error> {
        Ok(new_block(heap, self.dx7, bytes, 0x12726))
    }

    fn release(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        _: &mut u32,
        address: u32,
    ) -> Result<(), Self::Error> {
        delete_block(heap, self.dx7, address, 0x1270c);
        Ok(())
    }

    fn scene_children(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        _: &mut u32,
        scene: u32,
        output: u32,
    ) -> Result<u32, Self::Error> {
        Ok(children_54c40(heap, scene, output, |rva| {
            panic!("Terrain.dll RVA {rva:#x}: null child output")
        }))
    }

    fn scene_matrix(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        _: &mut u32,
        child: u32,
        _: u32,
        _: &mut u32,
    ) -> Result<u32, Self::Error> {
        Err(dispatch(0x12608, child, heap.word(child, 0x12608)))
    }
}

// Terrain.dll +0x11260 returns the radius bits in EAX.
fn landscape_sphere(output: &mut [u32; 4]) -> u32 {
    *output = [0, 0, 0, 0x461c_4000];
    output[3]
}

fn building_sphere(
    heap: &mut Heap,
    stack: &mut X87Stack,
    receiver: u32,
    mode: u32,
    output: &mut [u32; 4],
) -> Result<u32, WorldRayError> {
    const OUTPUT: u32 = FRAME + 0x80;
    const SLOT: u32 = ANIMESH_RAY + 0x24;
    sphere_330a0(
        heap,
        receiver,
        mode,
        OUTPUT,
        |heap, mesh, slot| {
            let method = if heap.mapped(slot) {
                heap.word(slot, 0x330b4)
            } else if slot == SLOT {
                ANIMESH_SPHERE
            } else {
                return Err(dispatch(0x330b4, mesh, slot.wrapping_sub(0x24)));
            };
            if method != ANIMESH_SPHERE {
                return Err(dispatch(0x330b4, mesh, slot.wrapping_sub(0x24)));
            }
            Ok(method)
        },
        |heap, mesh, method, mode, out| {
            debug_assert_eq!((method, out), (ANIMESH_SPHERE, OUTPUT));
            Ok(mesh_sphere(heap, stack, mesh, mode, output))
        },
    )
}

// AniMesh.dll +0x14580 reads the sphere and the root transform of this interface.
fn mesh_sphere(
    heap: &Heap,
    stack: &mut X87Stack,
    mesh: u32,
    mode: u32,
    output: &mut [u32; 4],
) -> u32 {
    let mut sphere = [0; 4];
    if mode == 2 {
        sphere[3] = heap.word(mesh.wrapping_add(0x11c), 0x145b5);
        for (i, (word, rva)) in sphere[..3]
            .iter_mut()
            .zip([0x145bb, 0x145c5, 0x145cf])
            .enumerate()
        {
            *word = heap.word(mesh.wrapping_add(0x110 + 4 * i as u32), rva);
        }
    } else {
        for (i, (word, rva)) in sphere
            .iter_mut()
            .zip([0x14599, 0x1459d, 0x145a3, 0x145a9])
            .enumerate()
        {
            *word = heap.word(mesh.wrapping_add(0x110 + 4 * i as u32), rva);
        }
    }
    let mut root = [0; 16];
    if mode == 2 {
        for (i, word) in root[..12].iter_mut().enumerate() {
            *word = heap.word(mesh.wrapping_add(0x160 + 4 * i as u32), 0x145ec);
        }
    }
    mesh_sphere_14580(&sphere, &root, mode, output, stack)
}

struct LandscapeRay<'a> {
    heap: &'a mut Heap,
    provider: u32,
}

fn half(heap: &Heap, address: u32, rva: u32) -> u16 {
    u16::from_le_bytes([
        heap.byte(address, rva),
        heap.byte(address.wrapping_add(1), rva),
    ])
}

impl LandscapeRayHost for LandscapeRay<'_> {
    type Face = u32;
    type StaticCell = u32;
    type Error = WorldRayError;

    fn flags(&self) -> u32 {
        self.heap.word(self.provider.wrapping_add(0x7aec), 0x14b38)
    }

    fn grid(&self) -> RayGrid {
        let grid = self.heap.word(self.provider.wrapping_add(0x7a28), 0x14d3c);
        let pair = |offset: u32| {
            [
                self.heap.word(grid.wrapping_add(offset), 0x14d3c),
                self.heap.word(grid.wrapping_add(offset + 4), 0x14d3c),
            ]
        };
        RayGrid {
            origin: pair(4),
            step: pair(0xc),
            inverse: pair(0x14),
            counts: pair(0x1c),
        }
    }

    fn static_cell(&mut self, cell: u32) -> Result<Option<u32>, Self::Error> {
        let nodes = self.heap.word(self.provider.wrapping_add(0x10), 0x14df6);
        let slot = half(
            self.heap,
            nodes.wrapping_add(cell.wrapping_mul(38)).wrapping_add(8),
            0x14e03,
        );
        let slots = self.heap.word(self.provider.wrapping_add(0x14), 0x14e08);
        Ok(Some(
            slots
                .wrapping_add(u32::from(slot).wrapping_mul(0x44))
                .wrapping_add(0x8c),
        ))
    }

    fn static_bounds(&mut self, cell: u32) -> Result<(u16, u16), Self::Error> {
        Ok((
            half(self.heap, cell, 0x14e12),
            half(self.heap, cell.wrapping_add(2), 0x14e25),
        ))
    }

    fn dynamic_count(&mut self, cell: u32) -> Result<i32, Self::Error> {
        let rows = self.heap.word(self.provider.wrapping_add(0x7a2c), 0x150d9);
        Ok(self.heap.word(
            rows.wrapping_add(cell.wrapping_mul(12)).wrapping_add(4),
            0x150f5,
        ) as i32)
    }

    fn dynamic_ordinal(&mut self, cell: u32, index: u32) -> Result<u32, Self::Error> {
        let rows = self.heap.word(self.provider.wrapping_add(0x7a2c), 0x150d9);
        let row = rows.wrapping_add(cell.wrapping_mul(12));
        let entries = self.heap.word(row, 0x15101);
        Ok(self
            .heap
            .word(entries.wrapping_add(index.wrapping_mul(8)), 0x1510d))
    }

    fn face_lookup(
        &mut self,
        ordinal: u32,
        selector: u32,
        stack: &mut X87Stack,
    ) -> Result<Option<u32>, Self::Error> {
        // Terrain .data divisors at +6417c/+64294/+6428c/+64290 are
        // 1/1024/127/32767; the x87 stores of their reciprocals give these bits.
        let scales = FaceScales {
            uv: 0x3a80_0000,
            normal_i8: 0x3c01_0204,
            normal_i16: 0x3800_0100,
        };
        let face = face_10910(
            self.heap,
            stack,
            self.provider.wrapping_add(4),
            ordinal,
            selector,
            scales,
        );
        Ok((face != 0).then_some(face))
    }

    fn face_view(&mut self, face: u32) -> Result<FaceView, Self::Error> {
        let mut vertices = [[0; 3]; 3];
        for (i, vertex) in vertices.iter_mut().enumerate() {
            let address = self.heap.word(face.wrapping_add(i as u32 * 4), 0x14eef);
            for (axis, word) in vertex.iter_mut().enumerate() {
                *word = self
                    .heap
                    .word(address.wrapping_add(axis as u32 * 4), 0x14eb9);
            }
        }
        let normal = self.heap.word(face.wrapping_add(0x1c), 0x14e88);
        Ok(FaceView {
            flags: self.heap.word(face.wrapping_add(0x3c), 0x14e64),
            normal: std::array::from_fn(|i| {
                self.heap.word(normal.wrapping_add(i as u32 * 4), 0x14e8b)
            }),
            offset: self.heap.word(face.wrapping_add(0x20), 0x15023),
            vertices,
        })
    }

    fn face_id(&mut self, _: u32, _: &mut X87Stack) -> Result<u32, Self::Error> {
        let scene = self.provider.wrapping_sub(0x134);
        let table = self.heap.word(scene, 0x15079);
        if table != LANDSCAPE_SCENE {
            return Err(dispatch(0x15079, scene, table));
        }
        Ok(self.heap.word(scene.wrapping_add(0x120), 0x55240))
    }

    fn axis_error(&mut self, axis: u32, _: &mut X87Stack) -> Result<(), Self::Error> {
        Err(WorldRayError::Axis { rva: 0x14fc4, axis })
    }
}

/// Dispatch the live World slot +0x20 and its scene and collision calls.
#[allow(clippy::too_many_arguments)]
pub(in crate::ffi) fn cast_world_ray(
    heap: &mut Heap,
    stack: &mut X87Stack,
    dx7: &mut Dx7,
    classes: &[u32],
    errno: &mut u32,
    world: u32,
    method: u32,
    mode: u32,
    origin: &[u32; 3],
    filter: &[u32; 8],
    hit: &mut RayHit<'_>,
) -> Result<u32, RayError<WorldRayError>> {
    let table = heap.word(world, 0x2169f);
    if table != WORLD_TABLE || method != TERRAIN + 0x171d0 {
        return Err(RayError::Host(dispatch(0x216ac, world, table)));
    }
    let mut host = WorldRayHost {
        heap,
        dx7,
        classes,
        errno,
    };
    cast_ray_171d0(&mut host, world, stack, mode, origin, filter, hit)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod class3_tests;

#[cfg(test)]
pub(super) mod collect_tests;
