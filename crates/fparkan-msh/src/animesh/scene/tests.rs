use super::*;

mod eax;
mod live;
mod native;

const ONE: u32 = 0x3f80_0000;
const LOCAL: [u32; 16] = [
    ONE,
    0,
    0,
    0x4108_0000,
    0,
    0,
    ONE,
    0xc0a8_0000,
    0,
    0xbf80_0000,
    0,
    0x4010_0000,
    0,
    0,
    0,
    ONE,
];
const RELATIVE: [u32; 16] = [
    0,
    ONE,
    0,
    0x40c0_0000,
    0xbf80_0000,
    0,
    0,
    0x4080_0000,
    0,
    0,
    ONE,
    0x3f40_0000,
    0,
    0,
    0,
    ONE,
];
const WORLD: [u32; 16] = [
    ONE,
    0,
    0,
    0x4180_0000,
    0,
    ONE,
    0,
    0x4120_0000,
    0,
    0,
    ONE,
    0x3fa0_0000,
    0,
    0,
    0,
    ONE,
];
const PARENT: [u32; 16] = [
    0,
    0,
    ONE,
    0xc100_0000,
    0,
    ONE,
    0,
    ONE,
    0xbf80_0000,
    0,
    0,
    0x4020_0000,
    0,
    0,
    0,
    ONE,
];

fn fixture(joint: i32, ready: u32, parent: bool) -> SceneTransform {
    SceneTransform {
        parent: parent.then_some(1),
        joint,
        provider: Some(2),
        local: LOCAL,
        relative: RELATIVE,
        world: WORLD,
        local_ready: ready as u8,
        relative_ready: (ready >> 8) as u8,
        world_ready: (ready >> 16) as u8,
    }
}

fn ready(scene: &SceneTransform) -> u32 {
    0x4100_0000
        | u32::from(scene.local_ready)
        | (u32::from(scene.relative_ready) << 8)
        | (u32::from(scene.world_ready) << 16)
}

fn offset(slot: Option<SceneMatrixSlot>) -> u32 {
    slot.map_or(u32::MAX, |slot| slot as u32)
}

#[test]
fn selectors_publish_before_query_and_preserve_unselected_fields() {
    let mut scene = fixture(9, 0x4100_0000, true);
    let mut output = Some(SceneMatrixSlot::World);
    let mut stack = X87Stack::EMPTY;
    let mut csr = 0x1f80;
    scene_matrix_2470(
        &mut scene,
        3,
        &mut output,
        &mut csr,
        &mut stack,
        |_, _, _, _, _| panic!("invalid selector cannot query"),
    )
    .unwrap();
    assert_eq!(output, Some(SceneMatrixSlot::World));
    scene_matrix_2470(
        &mut scene,
        1,
        &mut output,
        &mut csr,
        &mut stack,
        |_, _, _, _, _| panic!("local selector cannot query"),
    )
    .unwrap();
    assert_eq!(output, Some(SceneMatrixSlot::Local));
    let mut calls = 0;
    for _ in 0..2 {
        scene_matrix_2470(
            &mut scene,
            0,
            &mut output,
            &mut csr,
            &mut stack,
            |scene, published, request, _, _| {
                calls += 1;
                assert_eq!(published, Some(SceneMatrixSlot::Relative));
                assert_eq!(
                    request,
                    SceneMatrixRequest::Joint {
                        provider: 2,
                        joint: 9,
                        selector: 0
                    }
                );
                scene.local[3] = 0xc110_0000;
                Ok(SceneMatrixSource::Words(PARENT))
            },
        )
        .unwrap();
    }
    assert_eq!(calls, 1);
    assert_eq!(
        (scene.local_ready, scene.relative_ready, scene.world_ready),
        (0, 1, 0)
    );
    assert_eq!(scene.world, WORLD);
    assert_ne!(scene.relative, RELATIVE);
}

#[test]
fn world_remains_cold_and_missing_provider_fails_after_publication() {
    let mut scene = fixture(9, 0x4100_0000, true);
    scene.provider = None;
    let mut output = None;
    let mut stack = X87Stack::EMPTY;
    let mut csr = 0x1f80;
    let error = scene_matrix_2470(
        &mut scene,
        2,
        &mut output,
        &mut csr,
        &mut stack,
        |_, _, _, _, _| panic!("null provider cannot query"),
    )
    .unwrap_err();
    assert!(error.to_string().contains("0x24f8"));
    assert_eq!(output, Some(SceneMatrixSlot::World));
    scene.parent = None;
    scene_matrix_2470(
        &mut scene,
        2,
        &mut output,
        &mut csr,
        &mut stack,
        |_, _, _, _, _| panic!("root world cannot query"),
    )
    .unwrap();
    assert_eq!((scene.world, scene.world_ready), (WORLD, 0));
}

struct ChangingChildren {
    count: i32,
    ids: [u32; 2],
    seen: Vec<(u32, u8, u8, u8)>,
}

impl SceneChildren for ChangingChildren {
    fn child_count(&self) -> i32 {
        self.count
    }

    fn child_at(&self, index: usize) -> Option<u32> {
        self.ids.get(index).copied()
    }

    fn invalidate_child(&mut self, scene: &mut SceneTransform, child: u32) -> Result<(), MshError> {
        self.seen.push((
            child,
            scene.local_ready,
            scene.relative_ready,
            scene.world_ready,
        ));
        if child == 1 {
            self.ids[1] = 6;
            self.count = 2;
        }
        Ok(())
    }
}

#[test]
fn invalidation_reads_live_children_and_signed_count() {
    let mut scene = fixture(9, 0x418f_2d3c, true);
    let mut children = ChangingChildren {
        count: 1,
        ids: [1, 2],
        seen: Vec::new(),
    };
    scene_invalidate_25a0(&mut scene, &mut children).unwrap();
    assert_eq!(children.seen, [(1, 0, 0, 0x8f), (6, 0, 0, 0x8f)]);
    scene.local_ready = 7;
    scene.relative_ready = 8;
    scene.joint = -1;
    children.count = i32::MIN;
    scene_invalidate_25a0(&mut scene, &mut children).unwrap();
    assert_eq!(
        (scene.local_ready, scene.relative_ready, children.seen.len()),
        (7, 8, 2)
    );
    scene.joint = 0;
    children.count = 1;
    children.ids[0] = 0;
    let error = scene_invalidate_25a0(&mut scene, &mut children).unwrap_err();
    assert!(error.to_string().contains("0x25c6"));
    assert_eq!((scene.local_ready, scene.relative_ready), (0, 0));
}

struct ChangingSubscribers {
    third: u32,
    calls: Vec<(u32, u32, [u32; 2])>,
}

impl SceneNotifications for ChangingSubscribers {
    fn invalidate(&mut self, scene: u32) -> Result<(), MshError> {
        self.calls.push((scene, 0x30, [0, 0]));
        Ok(())
    }

    fn subscriber(&self, _: u32, slot: SceneSubscriberSlot) -> Option<u32> {
        match slot {
            SceneSubscriberSlot::First => Some(3),
            SceneSubscriberSlot::Second => None,
            SceneSubscriberSlot::Third => Some(self.third),
        }
    }

    fn notify(&mut self, id: u32, code: u32, packet: &mut [u32; 2]) -> Result<(), MshError> {
        self.calls.push((id, code, *packet));
        if id == 3 {
            self.third = 5;
            *packet = [0x22, 0x1234];
        }
        Ok(())
    }
}

#[test]
fn notification_rereads_subscribers_and_shares_mutable_packet() {
    let mut calls = ChangingSubscribers {
        third: 4,
        calls: Vec::new(),
    };
    scene_notify_1ba0(11, 12, 5, &mut calls).unwrap();
    assert_eq!(
        calls.calls,
        [
            (11, 0x30, [0, 0]),
            (3, 0x15, [5, 12]),
            (5, 0x15, [0x22, 0x1234])
        ]
    );
    calls.calls.clear();
    scene_notify_1ba0(11, 12, 9, &mut calls).unwrap();
    assert_eq!(calls.calls, [(3, 0x15, [9, 12]), (5, 0x15, [0x22, 0x1234])]);
}

#[test]
fn mesh_notification_uses_stored_scene_and_marks_dirty_after_copy() {
    let mut root = RELATIVE;
    let mut dirty = 0x43;
    mesh_scene_changed_72bd(4, None, &mut root, &mut dirty, |_, _| panic!()).unwrap();
    assert_eq!((root, dirty), (RELATIVE, 0x43));
    for kind in [5, 9] {
        mesh_scene_changed_72bd(kind, Some(17), &mut root, &mut dirty, |scene, selector| {
            assert_eq!((scene, selector), (17, 2));
            Ok(WORLD)
        })
        .unwrap();
        assert_eq!((root, dirty), (WORLD, 1));
    }
    let error =
        mesh_scene_changed_72bd(9, None, &mut root, &mut dirty, |_, _| panic!()).unwrap_err();
    assert!(error.to_string().contains("0x72bd"));
}
