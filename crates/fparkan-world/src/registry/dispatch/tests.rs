use std::collections::BTreeMap;

use super::super::deletion::{drain::DrainContext, DeletionContext};
use super::super::{registration::unregister_object_live_5ea0, GROUP_WORDS, LIMIT_WORD};
use super::{
    Registration, RegistrationHost, RegistryCalls, RegistryStorage, SceneDispatch,
    UnregistrationHost,
};

#[derive(Clone, Copy)]
struct Scene {
    id: u32,
    kind: u32,
    parent: u32,
    live: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum Event {
    Message(u32, u32),
    Callback(u32, u32),
    Detach(u32, u32),
    Unregister(u32),
    Release(u32),
}

// This is a Rust contract fixture. Its handles, callbacks and clock are
// synthetic and do not establish a production caller.
struct Owner {
    groups: Vec<u32>,
    classes: Vec<u32>,
    count: u32,
    pending: [u32; 48],
    pending_count: u32,
    delay: u32,
    scenes: BTreeMap<u32, Scene>,
    events: Vec<Event>,
    delete_on_query: Option<(u32, u32)>,
}

impl Owner {
    fn new() -> Self {
        Self {
            groups: vec![0; 8 * GROUP_WORDS],
            classes: vec![0; 18 * 3001],
            count: 0,
            pending: [0; 48],
            pending_count: 0,
            delay: 0,
            scenes: [1, 2]
                .into_iter()
                .map(|scene| {
                    (
                        scene,
                        Scene {
                            id: 0,
                            kind: 9,
                            parent: 77,
                            live: true,
                        },
                    )
                })
                .collect(),
            events: Vec::new(),
            delete_on_query: None,
        }
    }

    fn register(&mut self, scene: u32) {
        assert_eq!(
            self.register_scene(Registration {
                scene,
                player: 0,
                name1: None,
                name2: None,
                flags: 0,
            }),
            1
        );
    }

    fn message(&mut self, scene: u32, message: u32) {
        assert!(self.scenes[&scene].live);
        self.events.push(Event::Message(scene, message));
    }

    fn id(&self, scene: u32) -> u32 {
        let scene = &self.scenes[&scene];
        assert!(scene.live);
        scene.id
    }
}

impl RegistryStorage for Owner {
    fn groups(&self) -> &[u32] {
        &self.groups
    }
    fn groups_mut(&mut self) -> &mut [u32] {
        &mut self.groups
    }
    fn classes(&self) -> &[u32] {
        &self.classes
    }
    fn classes_mut(&mut self) -> &mut [u32] {
        &mut self.classes
    }
    fn object_count(&mut self) -> u32 {
        self.count
    }
    fn set_object_count(&mut self, count: u32) {
        self.count = count;
    }
}

impl RegistryCalls for Owner {
    fn object_id(&mut self, scene: u32) -> u32 {
        self.id(scene)
    }
    fn query(&mut self, scene: u32, iid: u32, _: &mut u32) -> u32 {
        assert_eq!(iid, 0x18);
        if let Some((trigger, target)) = self.delete_on_query {
            if scene == trigger {
                self.delete_on_query = None;
                self.delete_scene(target, 1);
            }
        }
        0
    }
    fn format(&mut self, _: u32, _: u32, _: &[u32]) -> u32 {
        panic!("unexpected registry format")
    }
    fn error(&mut self, _: u32, _: u32) -> u32 {
        panic!("unexpected registry error")
    }
}

impl RegistrationHost for Owner {
    fn clock_ms(&mut self) -> u64 {
        30_001
    }
    fn camera_flag(&mut self) -> u8 {
        0
    }
    fn reserved_byte(&mut self, _: u32) -> u8 {
        panic!("unexpected camera reservation")
    }
    fn kind(&mut self, scene: u32) -> u32 {
        self.scenes[&scene].kind
    }
    fn set_id(&mut self, scene: u32, id: u32) -> u32 {
        self.scenes.get_mut(&scene).unwrap().id = id;
        scene
    }
    fn property(&mut self, _: u32, _: u32, _: &mut u32) -> u32 {
        panic!("unexpected property")
    }
    fn read_word(&mut self, _: u32) -> u32 {
        panic!("unexpected word read")
    }
    fn delete(&mut self, scene: u32, flag: u32) -> u32 {
        self.delete_scene(scene, flag)
    }
}

impl UnregistrationHost for Owner {
    fn game_ms(&mut self) -> u32 {
        30_001
    }
    fn landscape(&mut self, _: u32) -> u32 {
        panic!("unexpected landscape query")
    }
    fn remove(&mut self, _: u32, _: u32) -> u32 {
        panic!("unexpected landscape removal")
    }
}

impl DeletionContext for Owner {
    fn pending_count(&mut self) -> u32 {
        self.pending_count
    }
    fn set_pending_count(&mut self, count: u32) {
        self.pending_count = count;
    }
    fn pending(&mut self, index: u32) -> u32 {
        self.pending[index as usize]
    }
    fn set_pending(&mut self, index: u32, scene: u32) {
        self.pending[index as usize] = scene;
    }
    fn delay(&mut self) -> u32 {
        self.delay
    }
    fn handler(&mut self) -> u32 {
        1
    }
    fn queue(&mut self) -> u32 {
        1
    }
    fn get_id(&mut self, scene: u32) -> u32 {
        self.id(scene)
    }
    fn get_parent(&mut self, scene: u32) -> u32 {
        self.scenes[&scene].parent
    }
    fn parent_vtable(&mut self, parent: u32) -> u32 {
        parent + 100
    }
    fn detach(&mut self, parent: u32, scene: u32, _: u32) -> u32 {
        self.events.push(Event::Detach(parent, scene));
        self.scenes.get_mut(&scene).unwrap().parent = 0;
        0
    }
    fn callback(&mut self, _: u32, id: u32, event: u32) -> u32 {
        self.events.push(Event::Callback(id, event));
        0
    }
    fn unregister(&mut self, queue: u32, scene: u32) -> u32 {
        assert_eq!(queue, 1);
        self.events.push(Event::Unregister(scene));
        unregister_object_live_5ea0(self, queue, scene)
    }
    fn release(&mut self, scene: u32) -> u32 {
        let object = self.scenes.get_mut(&scene).unwrap();
        assert!(object.live);
        object.live = false;
        self.events.push(Event::Release(scene));
        0
    }
}

impl DrainContext for Owner {
    fn set_delay(&mut self, delay: u32) {
        self.delay = delay;
    }
    fn detach_pending(&mut self, parent: u32, scene: u32) -> u32 {
        self.detach(parent, scene, 0)
    }
    fn last_sweep_word(&mut self) -> i32 {
        0
    }
    fn clock_lo(&mut self) -> u32 {
        30_001
    }
    fn clock_hi(&mut self) -> u32 {
        0
    }
}

#[test]
fn requested_class_nine_survives_the_next_message() {
    let mut owner = Owner::new();
    owner.register(1);
    let id = owner.id(1);
    assert_eq!(id, 0x19000000);
    owner.delay = 1;
    owner.message(1, 1);
    assert_eq!(owner.delete_scene(1, 0), 1);
    assert_eq!(owner.pending_count, 1);
    assert_eq!(owner.id(1), id);
    owner.message(1, 28);
    assert_eq!(owner.delete_scene(1, 0), 0);
    assert_eq!(owner.pending_count, 1);
    assert_eq!(owner.events, [Event::Message(1, 1), Event::Message(1, 28)]);

    let delta = owner.drain_scenes();
    assert!(delta.due_13b30());
    assert!(!owner.scenes[&1].live);
    assert_eq!((owner.delay, owner.pending_count, owner.count), (0, 0, 0));
    assert_eq!(owner.groups[LIMIT_WORD], 0);
    assert_eq!(
        owner.events,
        [
            Event::Message(1, 1),
            Event::Message(1, 28),
            Event::Callback(id, 2),
            Event::Detach(77, 1),
            Event::Unregister(1),
            Event::Release(1),
        ]
    );
}

#[test]
fn registration_reloads_count_after_reentrant_deletion() {
    let mut owner = Owner::new();
    owner.register(1);
    let id = owner.id(1);
    owner.delete_on_query = Some((2, 1));
    owner.register(2);
    assert_eq!(owner.count, 1);
    assert!(!owner.scenes[&1].live);
    assert_eq!(owner.id(2), 0x19000001);
    assert_eq!(owner.groups[1], 2);
    let class = 9 * 3001;
    assert_eq!(&owner.classes[class..class + 2], &[1, 2]);
    assert_eq!(
        owner.events,
        [
            Event::Callback(id, 2),
            Event::Detach(77, 1),
            Event::Unregister(1),
            Event::Release(1)
        ]
    );
}
