//! World3D class 5 with constructed Terrain scene interfaces.

use super::{buffering_camera, camera, CameraPair, X87Stack};
use fparkan_x87::{
    ngi32::driver::Heap,
    terrain::{
        camera::MatrixEvent,
        scene::links::attach_child_54a60,
        scene::{parent_54a50, set_object_id_55250, set_parent_549f0},
    },
    world3d::camera_creation::{create_camera_07cb0, CameraCreationHost, CameraObjectCreation},
};

const PARENT_OWNER: u32 = 0x7100_0000;
const PARENT_COMPONENT: u32 = 0x7100_1000;
const PARENT_LIST: u32 = 0x7100_2000;
const CHILD_OWNER: u32 = 0x7200_0000;
const CHILD_COMPONENT: u32 = 0x7200_1000;
const CHILD_LIST: u32 = 0x7200_2000;
const PARENT: u32 = PARENT_OWNER + 4;
const CHILD: u32 = CHILD_OWNER + 4;

fn construct_pair(
    owner: u32,
    component: u32,
    list: u32,
    args: [u32; 4],
    stack: &mut X87Stack,
    heap: &mut Heap,
) -> CameraPair {
    CameraPair::construct_fields_4ec60(
        owner,
        component,
        false,
        args,
        &TerrainGlobals::get(),
        stack,
        heap,
        |heap, size| {
            assert_eq!(size, 0x28);
            assert!(heap.blocks.insert(list, vec![0; 10]).is_none());
            list
        },
    )
}

struct TerrainGlobals;

impl TerrainGlobals {
    fn get() -> [u32; 28] {
        let mut globals = [0; 28];
        buffering_camera::init_4e560(&mut globals, |_| 0);
        buffering_camera::init_4e6c0(&mut globals);
        globals
    }
}

fn query_parent(heap: &Heap, iid: u32, out: &mut u32) -> u32 {
    let owner: &camera::Camera = heap.blocks[&PARENT_OWNER].as_slice().try_into().unwrap();
    assert_eq!(owner[1], 0x1006_6558);
    camera::query_object_4fe40(owner, PARENT, iid, out, |component, id, out| {
        assert_eq!(component, PARENT_COMPONENT + 8);
        buffering_camera::query_inner_4d180(component, id, out)
    })
}

struct Attachment<'a> {
    child: &'a mut CameraPair,
    calls: &'a mut Vec<u32>,
}

fn attach_terrain_camera(heap: &mut Heap, attachment: &mut Attachment<'_>) {
    attach_child_54a60(
        heap,
        PARENT,
        CHILD,
        u32::MAX,
        0x1006_6558,
        attachment,
        |a, _, child| {
            assert_eq!(child, CHILD);
            a.calls.push(0x54a50);
            parent_54a50(a.child.owner[1..0x134 / 4].try_into().unwrap())
        },
        |_, _, _, site| panic!("unexpected allocation {site:#x}"),
        |_, _, _, site| panic!("unexpected free {site:#x}"),
        |a, heap, parent, iid, out| {
            assert_eq!((parent, iid), (PARENT, 6));
            a.calls.push(6);
            query_parent(heap, iid, out)
        },
        |a, heap, child, parent, joint| {
            assert_eq!((child, parent, joint), (CHILD, PARENT, u32::MAX));
            a.calls.push(0x549f0);
            set_parent_549f0(
                (&mut a.child.owner[1..0x134 / 4]).try_into().unwrap(),
                joint,
                parent,
                joint,
                |address, id, out| {
                    assert_eq!((address, id), (PARENT, 0xb));
                    a.calls.push(0xb);
                    query_parent(heap, id, out)
                },
                |site| panic!("unexpected parent report {site:#x}"),
            )
        },
        |a, heap, receiver, source, event| {
            a.calls.push(0x100 + event);
            let entry_eax = if receiver == PARENT {
                assert_eq!(source, CHILD);
                assert_eq!(heap.word(PARENT, 0), 0x1006_6558);
                PARENT
            } else {
                assert_eq!((receiver, source), (CHILD, PARENT));
                a.child.owner[1]
            };
            camera::notify_55370(entry_eax, receiver, source, event)
        },
        |_, _, site| panic!("unexpected attach report {site:#x}"),
    );
}

struct Host {
    heap: Heap,
    stack: X87Stack,
    guard: u32,
    child: Option<CameraPair>,
    drivers: Option<fparkan_x87::ngi32::driver::Drivers>,
    calls: Vec<u32>,
}

impl Host {
    fn new() -> Self {
        Self::with_heap(Heap::default())
    }

    fn with_heap(mut heap: Heap) -> Self {
        let mut stack = X87Stack::EMPTY;
        let parent = construct_pair(
            PARENT_OWNER,
            PARENT_COMPONENT,
            PARENT_LIST,
            [0, 0, 0, u32::MAX],
            &mut stack,
            &mut heap,
        );
        assert!(heap
            .blocks
            .insert(PARENT_OWNER, parent.owner.to_vec())
            .is_none());
        Self {
            heap,
            stack,
            guard: 0,
            child: None,
            drivers: None,
            calls: Vec::new(),
        }
    }

    fn child(&mut self) -> &mut CameraPair {
        self.child.as_mut().unwrap()
    }
}

impl CameraCreationHost for Host {
    type Scene = u32;
    type Interface0a = u32;
    type Error = &'static str;

    fn load_camera_7a50(&mut self, args: [u32; 4]) -> Result<Option<u32>, Self::Error> {
        assert_eq!(args, [0, 0, 0, u32::MAX]);
        self.calls.push(0x7a50);
        let mut created = None;
        let handle = camera::load_4ebe0(
            args,
            |size| {
                assert_eq!(size, 0x1a4);
                CHILD_OWNER
            },
            |owner, args| {
                created = Some(construct_pair(
                    owner,
                    CHILD_COMPONENT,
                    CHILD_LIST,
                    args,
                    &mut self.stack,
                    &mut self.heap,
                ));
                owner
            },
        );
        let mut child = created.unwrap();
        if let Some(drivers) = self.drivers.as_mut() {
            let renderer = ngi_startup::get_3d_render(&mut self.heap, drivers);
            assert_ne!(renderer, 0);
            child.owner[0x184 / 4] = renderer;
        }
        assert_eq!(handle, CHILD_OWNER + 0x134);
        assert_eq!(
            buffering_camera::query_inner_4d180(CHILD_COMPONENT + 8, 0xa, &mut 0),
            0
        );
        let eax =
            camera::query_inner_4fca0(&child.owner, handle, 6, &mut child.wrapper[2], |_, _, _| {
                panic!("unexpected load query")
            });
        assert_eq!((eax, child.wrapper[2]), (1, CHILD));
        self.child = Some(child);
        Ok(Some(CHILD))
    }

    fn format_load_failure_1708e(&mut self, _: u32, _: u32) -> Result<(), Self::Error> {
        panic!("unexpected load failure")
    }
    fn report_load_failure_028e0(&mut self) -> Result<(), Self::Error> {
        panic!("unexpected load failure")
    }
    fn set_id(&mut self, scene: u32, id: u32) -> Result<(), Self::Error> {
        assert_eq!((scene, id), (CHILD, 0));
        self.calls.push(0x28);
        set_object_id_55250(
            (&mut self.child().owner[1..0x134 / 4]).try_into().unwrap(),
            scene,
            id,
        );
        Ok(())
    }
    fn set_clock(&mut self, scene: u32, clock: u32) -> Result<(), Self::Error> {
        assert_eq!((scene, clock), (CHILD, 0));
        self.calls.push(0x38);
        let child = self.child.as_mut().unwrap();
        child.notify_4fb60(
            0,
            clock,
            0,
            [0; 4],
            &mut self.stack,
            |_, _, _| panic!("unexpected listener"),
            |_, _| panic!("unexpected renderer"),
        );
        Ok(())
    }
    fn set_matrix(
        &mut self,
        scene: u32,
        selector: u32,
        matrix: &[u32; 16],
    ) -> Result<(), Self::Error> {
        assert_eq!((scene, selector), (CHILD, 0));
        self.calls.push(0x1c);
        let child = self.child.as_mut().unwrap();
        camera::set_matrix_54c70(
            &mut child.owner,
            scene,
            selector,
            matrix,
            &mut self.guard,
            |owner, _, event| {
                Ok(match event {
                    MatrixEvent::QueryIid6 { receiver } => {
                        let mut out = 0;
                        assert_eq!(
                            camera::query_object_4fe40(
                                owner,
                                receiver,
                                6,
                                &mut out,
                                |_, _, _| panic!("unexpected query")
                            ),
                            1
                        );
                        out
                    }
                    MatrixEvent::Notify {
                        receiver,
                        source,
                        event,
                    } => camera::notify_55370(receiver, receiver, source, event),
                    MatrixEvent::RegisterExit { callback } => {
                        assert_eq!(callback, 0x1005_5100);
                        0
                    }
                    MatrixEvent::InvalidateSelf { receiver } => {
                        assert_eq!(receiver, CHILD);
                        camera::mark_dirty_55280(owner, |_, _| panic!("unexpected child"))
                    }
                    MatrixEvent::ReadChild { .. } => panic!("unexpected child"),
                })
            },
        )
        .unwrap();
        Ok(())
    }
    fn query_0a(&mut self, scene: u32) -> Result<Option<u32>, Self::Error> {
        assert_eq!(scene, CHILD);
        self.calls.push(0xa);
        let mut out = 0xaaaa_aaaa;
        let eax = camera::query_object_4fe40(
            &self.child().owner,
            scene,
            0xa,
            &mut out,
            |component, id, out| {
                assert_eq!(component, CHILD_COMPONENT + 8);
                buffering_camera::query_inner_4d180(component, id, out)
            },
        );
        assert_eq!((eax, out), (0, 0xaaaa_aaaa));
        Ok((eax != 0).then_some(out))
    }
    fn add_child(&mut self, parent: u32, child: u32, joint: u32) -> Result<(), Self::Error> {
        if parent == scene_parent::AGENT {
            assert_eq!((child, joint), (CHILD, u32::MAX));
            self.calls.push(0x10);
            scene_parent::attach(self);
            return Ok(());
        }
        assert_eq!((parent, child, joint), (PARENT, CHILD, u32::MAX));
        self.calls.push(0x10);
        attach_terrain_camera(
            &mut self.heap,
            &mut Attachment {
                child: self.child.as_mut().unwrap(),
                calls: &mut self.calls,
            },
        );
        Ok(())
    }
    fn parent_id(&mut self, _: u32) -> Result<u32, Self::Error> {
        panic!("unexpected parent ID")
    }
    fn bind_controller(&mut self, _: u32, _: u32, _: u32) -> Result<(), Self::Error> {
        panic!("unexpected controller binding")
    }
    fn message(&mut self, scene: u32, args: [u32; 3]) -> Result<(), Self::Error> {
        assert_eq!(scene, CHILD);
        self.calls.push(args[1]);
        camera::message_4fb20(&self.child().owner, scene, scene, args, |_, _, _| {
            panic!("unexpected listener")
        });
        Ok(())
    }
    fn game_ms_32a38(&mut self) -> u32 {
        self.calls.push(0x32a38);
        0
    }
}

#[test]
fn class_five_attaches_the_constructed_camera_to_a_terrain_scene() {
    let mut host = Host::new();
    let mut matrix = [0; 16];
    for i in [0, 5, 10, 15] {
        matrix[i] = 0x3f80_0000;
    }
    matrix[3] = 0x41a0_0000;
    let result = create_camera_07cb0(
        &mut host,
        CameraObjectCreation {
            name: 0,
            metadata: 0,
            parent: Some((PARENT, u32::MAX)),
            matrix: Some(&matrix),
        },
    )
    .unwrap();
    assert_eq!(result, Some(CHILD));
    assert_eq!(
        host.calls,
        [
            0x7a50, 0x28, 0x38, 0x1c, 0xa, 0x10, 0x54a50, 6, 0x549f0, 0xb, 6, 0x102, 0x106, 7,
            0x32a38, 0x38, 12
        ]
    );
    let child = &host.child.as_ref().unwrap().owner;
    assert_eq!(
        (child[0xc / 4], child[0x10 / 4], child[0x128 / 4]),
        (PARENT, u32::MAX, 0)
    );
    assert_eq!(&child[0x20 / 4..0x60 / 4], &matrix);
    assert_eq!(host.heap.word(PARENT + 0x14, 0), 1);
    assert_eq!(host.heap.word(PARENT_LIST, 0), CHILD);
}

use crate::ffi::{
    dx7_tests::started_textures,
    ngi_startup,
    terrain_view::{Dx7, Ngi},
};

mod scene_parent;
use fparkan_msh::ModelCameras;
use fparkan_world::registry::deletion::{delete_game_object_87e0, DeletionContext};
use fparkan_x87::{
    control::camera::receiver::{
        initialize_camera_matrix_24110, register_camera_238b0, CameraCreation, CameraInterface,
        CameraQuery, CameraReceiver, CameraReceiverContext, CameraReceiverHost, CameraScene,
        CameraWrapper,
    },
    terrain::scene::links::detach_child_54b60,
};

const MESH: u32 = 0x7300_0000;

struct RegistrationHost {
    camera: Host,
    ngi: Ngi,
    dx7: Dx7,
    models: ModelCameras,
    suspended: bool,
    calls: Vec<&'static str>,
}

impl RegistrationHost {
    fn new() -> Self {
        let (dx7, mut ngi) = started_textures();
        let camera = Host::with_heap(std::mem::take(&mut ngi.heap));
        Self {
            camera,
            ngi,
            dx7,
            models: ModelCameras::default(),
            suspended: false,
            calls: Vec::new(),
        }
    }

    fn child(&mut self) -> &mut CameraPair {
        self.camera.child.as_mut().unwrap()
    }
}

impl CameraReceiverHost for RegistrationHost {
    fn scene(&mut self) -> Option<CameraScene> {
        Some(CameraScene(PARENT))
    }

    fn distribution_suspended(&mut self) -> u8 {
        u8::from(self.suspended)
    }

    fn scene_kind(&mut self, scene: CameraScene, _: &mut CameraReceiverContext<'_>) -> u32 {
        assert_eq!(scene, CameraScene(PARENT));
        assert_eq!(self.camera.heap.word(PARENT, 0), 0x1006_6558);
        // Terrain scene slot +0x2c is Terrain.dll RVA 0x4fb10.
        self.calls.push("kind");
        5
    }

    fn create(
        &mut self,
        args: CameraCreation,
        context: &mut CameraReceiverContext<'_>,
    ) -> Option<CameraWrapper> {
        self.calls.push("create");
        assert_eq!(
            (
                args.object_type,
                args.argument_a,
                args.argument_b,
                args.index,
                args.flags
            ),
            (5, 0, 0, u32::MAX, 0)
        );
        std::mem::swap(&mut self.camera.stack, context.stack);
        self.camera.drivers = Some(std::mem::take(&mut self.ngi.drivers));
        let child = create_camera_07cb0(
            &mut self.camera,
            CameraObjectCreation {
                name: args.argument_a,
                metadata: args.argument_b,
                parent: Some((args.scene.0, args.index)),
                matrix: Some(&args.matrix),
            },
        )
        .unwrap();
        self.ngi.drivers = self.camera.drivers.take().unwrap();
        std::mem::swap(&mut self.camera.stack, context.stack);
        child.map(CameraWrapper)
    }

    fn delete(
        &mut self,
        wrapper: Option<CameraWrapper>,
        flags: u32,
        _: &mut CameraReceiverContext<'_>,
    ) -> u32 {
        self.calls.push("delete");
        delete_game_object_87e0(self, wrapper.unwrap().0, flags)
    }

    fn query(
        &mut self,
        wrapper: CameraWrapper,
        iid: u32,
        context: &mut CameraReceiverContext<'_>,
    ) -> CameraQuery {
        self.calls.push("query");
        assert_eq!((wrapper.0, iid), (CHILD, 8));
        let mut out = context.receiver.interface.map_or(0, |c| c.0);
        let eax =
            camera::query_object_4fe40(&self.child().owner, wrapper.0, iid, &mut out, |_, _, _| {
                panic!("unexpected camera query")
            });
        CameraQuery {
            eax,
            output: (eax != 0).then_some(Some(CameraInterface(out))),
        }
    }

    fn scalar(
        &mut self,
        camera: CameraInterface,
        value: u32,
        context: &mut CameraReceiverContext<'_>,
    ) {
        self.calls.push("scalar");
        assert_eq!(camera.0, CHILD_OWNER);
        camera::set_scalar_4fae0(&mut self.child().owner, value, context.stack);
    }

    fn projection(
        &mut self,
        camera: CameraInterface,
        context: &mut CameraReceiverContext<'_>,
    ) -> [u32; 8] {
        self.calls.push("get projection");
        assert_eq!(camera.0, CHILD_OWNER);
        let pair = self.child();
        let mut value = [0; 8];
        buffering_camera::camera_get_projection_4f5f0(
            &mut pair.owner,
            pair.component_address,
            &pair.component,
            &mut value,
            context.stack,
            &mut (),
            &mut |_, rva, _| panic!("unexpected camera report {rva:#x}"),
        );
        value
    }

    fn set_projection(
        &mut self,
        camera: CameraInterface,
        value: [u32; 8],
        context: &mut CameraReceiverContext<'_>,
    ) {
        self.calls.push("set projection");
        assert_eq!(camera.0, CHILD_OWNER);
        let pair = self.child();
        buffering_camera::camera_set_projection_4f5a0(
            &mut pair.owner,
            pair.component_address,
            &mut pair.component,
            &value,
            context.stack,
            &mut (),
            &mut |_, rva, _| panic!("unexpected camera report {rva:#x}"),
        );
    }

    fn mesh(&mut self) -> Option<u32> {
        self.calls.push("mesh");
        Some(MESH)
    }

    fn add_camera(
        &mut self,
        mesh: u32,
        camera: CameraInterface,
        _: &mut CameraReceiverContext<'_>,
    ) -> u32 {
        self.calls.push("add");
        assert_eq!((mesh, camera.0), (MESH, CHILD_OWNER));
        self.models.add_camera_5ec0(camera.0).unwrap()
    }

    fn remove_camera(
        &mut self,
        mesh: u32,
        camera: CameraInterface,
        _: &mut CameraReceiverContext<'_>,
    ) -> u32 {
        self.calls.push("remove");
        assert_eq!((mesh, camera.0), (MESH, CHILD_OWNER));
        self.models.remove_camera_5fa0(camera.0).unwrap()
    }

    fn flags(&mut self, _: CameraInterface, _: &mut CameraReceiverContext<'_>) -> u32 {
        panic!("unexpected camera flags")
    }

    fn set_flags(&mut self, _: CameraInterface, _: u32, _: &mut CameraReceiverContext<'_>) -> u32 {
        panic!("unexpected camera flags")
    }
}

impl DeletionContext for RegistrationHost {
    fn pending_count(&mut self) -> u32 {
        0
    }
    fn set_pending_count(&mut self, _: u32) {
        panic!("unexpected deferred deletion")
    }
    fn pending(&mut self, _: u32) -> u32 {
        panic!("unexpected deferred deletion")
    }
    fn set_pending(&mut self, _: u32, _: u32) {
        panic!("unexpected deferred deletion")
    }
    fn delay(&mut self) -> u32 {
        0
    }
    fn handler(&mut self) -> u32 {
        panic!("unregistered camera has no deletion notification")
    }
    fn queue(&mut self) -> u32 {
        panic!("unregistered camera has no queue")
    }
    fn get_id(&mut self, scene: u32) -> u32 {
        assert_eq!(scene, CHILD);
        scene_id(self.child())
    }
    fn get_parent(&mut self, scene: u32) -> u32 {
        assert_eq!(scene, CHILD);
        parent_54a50(self.child().owner[1..0x134 / 4].try_into().unwrap())
    }
    fn parent_vtable(&mut self, parent: u32) -> u32 {
        self.camera.heap.word(parent, 0)
    }
    fn detach(&mut self, parent: u32, scene: u32, entry_ecx: u32) -> u32 {
        assert_eq!((parent, scene, entry_ecx), (PARENT, CHILD, 0x1006_6558));
        let child = self.camera.child.as_mut().unwrap();
        detach_child_54b60(
            &mut self.camera.heap,
            parent,
            scene,
            entry_ecx,
            child,
            |_, _, _, rva| panic!("unexpected detach allocation {rva:#x}"),
            |_, heap, receiver, iid, out| {
                assert_eq!(receiver, PARENT);
                query_parent(heap, iid, out)
            },
            |child, _, receiver, to, joint| {
                assert_eq!((receiver, to, joint), (CHILD, 0, u32::MAX));
                let entry_eax = child.owner[1];
                set_parent_549f0(
                    (&mut child.owner[1..0x134 / 4]).try_into().unwrap(),
                    entry_eax,
                    to,
                    joint,
                    |_, _, _| panic!("unexpected parent query"),
                    |rva| panic!("unexpected parent report {rva:#x}"),
                )
            },
            |_, _, receiver, source, event| {
                assert!(receiver == PARENT || receiver == CHILD);
                let eax = if event == 7 { source } else { receiver };
                camera::notify_55370(eax, receiver, source, event)
            },
            |child, _, receiver| {
                assert_eq!(receiver, CHILD);
                camera::mark_dirty_55280(&mut child.owner, |_, _| panic!("unexpected camera child"))
            },
            |_, _, rva| panic!("unexpected detach report {rva:#x}"),
        )
    }
    fn callback(&mut self, _: u32, _: u32, _: u32) -> u32 {
        panic!("unexpected deletion callback")
    }
    fn unregister(&mut self, _: u32, _: u32) -> u32 {
        panic!("unexpected unregister")
    }
    fn release(&mut self, scene: u32) -> u32 {
        assert_eq!(scene, CHILD);
        let mut child = self.camera.child.take().unwrap();
        std::mem::swap(&mut self.camera.heap, &mut self.ngi.heap);
        let result = camera::release_object_4fe50(scene, |object, flags| {
            camera::delete_4ee80(
                object,
                flags,
                |object| {
                    assert_eq!(object, CHILD);
                    self.ngi
                        .destroy_camera_4eeb0(&mut self.dx7, &mut child, object);
                },
                |address| assert_eq!(address, CHILD_OWNER),
            )
        });
        assert_eq!(child.component_address, 0);
        std::mem::swap(&mut self.camera.heap, &mut self.ngi.heap);
        result
    }
}

fn scene_id(pair: &CameraPair) -> u32 {
    fparkan_x87::terrain::scene::object_id_55240(pair.owner[1..0x134 / 4].try_into().unwrap())
}

#[test]
fn control_camera_registers_the_constructed_pair_and_removes_it() {
    let mut host = RegistrationHost::new();
    let mut receiver = CameraReceiver::default();
    let mut mode = 0x200;
    let mut dirty = 0;
    let mut coefficients = [0; 16];
    coefficients[..3].copy_from_slice(&[0x3f00_0000, 0x442f_0000, 0x3f40_0000]);
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut matrix = [0; 16];
    initialize_camera_matrix_24110(&mut matrix);
    let mut context = CameraReceiverContext {
        receiver: &mut receiver,
        mode: &mut mode,
        dirty: &mut dirty,
        coefficients: &mut coefficients,
        stack: &mut stack,
        mxcsr: &mut mxcsr,
    };
    register_camera_238b0(&mut context, &matrix, &mut host).unwrap();
    assert_eq!(context.receiver.wrapper, Some(CameraWrapper(CHILD)));
    assert_eq!(
        context.receiver.interface,
        Some(CameraInterface(CHILD_OWNER))
    );
    assert_eq!(
        host.calls,
        [
            "kind",
            "create",
            "query",
            "scalar",
            "get projection",
            "set projection",
            "mesh",
            "add"
        ]
    );
    assert_eq!(host.models.count(), 1);
    assert_eq!(host.models.has_camera_5f60(CHILD_OWNER) as u8, 1);
    let child = host.child();
    assert_eq!(
        &child.owner[0x148 / 4..0x154 / 4],
        &context.coefficients[..3]
    );
    assert_eq!(child.owner[0x180 / 4], context.coefficients[2]);
    assert_eq!(host.camera.heap.word(PARENT_LIST, 0), CHILD);
    host.calls.clear();
    register_camera_238b0(&mut context, &matrix, &mut host).unwrap();
    assert_eq!(host.calls, ["kind"]);
    host.calls.clear();
    host.suspended = true;
    register_camera_238b0(&mut context, &matrix, &mut host).unwrap();
    assert_eq!(host.calls, ["kind", "mesh", "remove", "delete"]);
    assert_eq!(host.models.count(), 0);
    assert_eq!(
        (context.receiver.wrapper, context.receiver.interface),
        (None, None)
    );
    assert!(host.camera.child.is_none());
    assert_eq!(host.camera.heap.word(PARENT + 0x14, 0), 0);
}
