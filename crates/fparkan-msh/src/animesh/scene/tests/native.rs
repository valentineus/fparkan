use super::*;

fn hex(word: &str) -> u32 {
    u32::from_str_radix(word, 16).unwrap()
}

fn words(line: &str) -> Vec<u32> {
    line.split_ascii_whitespace().map(hex).collect()
}

fn stack_bytes(stack: &X87Stack) -> String {
    stack
        .st
        .iter()
        .flatten()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[derive(Clone, Copy)]
struct GetterCase {
    label: &'static str,
    selector: u32,
    parent: bool,
    joint: i32,
    ready: u32,
    repeats: usize,
    change_local: bool,
    alias: Option<SceneMatrixSlot>,
}

fn evaluate_getter(
    case: GetterCase,
    mut scene: SceneTransform,
    parent: [u32; 16],
) -> ([u32; 9], SceneTransform, X87Stack) {
    let mut output = None;
    let mut stack = X87Stack::EMPTY;
    let mut csr = 0x1f80;
    let (mut count, mut selector, mut joint, mut published) = (0, 0, 0, 0);
    for _ in 0..case.repeats {
        scene_matrix_2470(
            &mut scene,
            case.selector,
            &mut output,
            &mut csr,
            &mut stack,
            |scene, slot, request, _, _| {
                count += 1;
                published = offset(slot);
                match request {
                    SceneMatrixRequest::Parent { selector: s, .. } => {
                        selector = s;
                        joint = u32::MAX;
                    }
                    SceneMatrixRequest::Joint {
                        selector: s,
                        joint: j,
                        ..
                    } => {
                        selector = s;
                        joint = j as u32;
                    }
                }
                if case.change_local {
                    scene.local[3] = 0xc110_0000;
                }
                Ok(case.alias.map_or(
                    SceneMatrixSource::Words(parent),
                    SceneMatrixSource::SceneSlot,
                ))
            },
        )
        .unwrap();
    }

    let header = [
        offset(output),
        count,
        selector,
        joint,
        published,
        ready(&scene),
        csr,
        u32::from(stack.status),
        u32::from(stack.tags),
    ];
    (header, scene, stack)
}

fn scene_oracle() -> std::process::Command {
    let exe = std::env::var_os("FPARKAN_ANIMESH_SCENE_ORACLE").unwrap();
    let root = std::path::PathBuf::from(std::env::var_os("FPARKAN_GOG_ROOT").unwrap());
    let mut command = std::process::Command::new(exe);
    command.arg(root.join("AniMesh.dll"));
    command
}

#[test]
#[ignore = "set FPARKAN_ANIMESH_SCENE_ORACLE to the x86 oracle executable and FPARKAN_GOG_ROOT"]
fn scene_matches_original_full() {
    let result = scene_oracle().output().unwrap();
    assert!(
        result.status.success(),
        "oracle failed {:?}: {}",
        result.status,
        String::from_utf8_lossy(&result.stderr)
    );
    let output = String::from_utf8(result.stdout).unwrap();
    let mut lines = output.lines();
    let cases = [
        GetterCase {
            label: "other",
            selector: 3,
            parent: false,
            joint: -1,
            ready: 0x4100_0000,
            repeats: 1,
            change_local: false,
            alias: None,
        },
        GetterCase {
            label: "local",
            selector: 1,
            parent: true,
            joint: 9,
            ready: 0x4100_0000,
            repeats: 1,
            change_local: false,
            alias: None,
        },
        GetterCase {
            label: "relative_cached",
            selector: 0,
            parent: true,
            joint: 9,
            ready: 0x4100_8000,
            repeats: 1,
            change_local: false,
            alias: None,
        },
        GetterCase {
            label: "relative_root",
            selector: 0,
            parent: false,
            joint: -1,
            ready: 0x4100_0000,
            repeats: 1,
            change_local: false,
            alias: None,
        },
        GetterCase {
            label: "relative_joint",
            selector: 0,
            parent: true,
            joint: 9,
            ready: 0x4100_0000,
            repeats: 2,
            change_local: true,
            alias: None,
        },
        GetterCase {
            label: "world_cached",
            selector: 2,
            parent: true,
            joint: 9,
            ready: 0x4180_0000,
            repeats: 1,
            change_local: false,
            alias: None,
        },
        GetterCase {
            label: "world_root",
            selector: 2,
            parent: false,
            joint: -1,
            ready: 0x4100_0000,
            repeats: 1,
            change_local: false,
            alias: None,
        },
        GetterCase {
            label: "world_parent",
            selector: 2,
            parent: true,
            joint: -1,
            ready: 0x4100_0000,
            repeats: 2,
            change_local: true,
            alias: None,
        },
        GetterCase {
            label: "world_joint",
            selector: 2,
            parent: true,
            joint: 9,
            ready: 0x4100_0000,
            repeats: 2,
            change_local: false,
            alias: None,
        },
        GetterCase {
            label: "world_alias",
            selector: 2,
            parent: true,
            joint: -1,
            ready: 0x4100_0000,
            repeats: 2,
            change_local: false,
            alias: Some(SceneMatrixSlot::World),
        },
    ];
    for case in cases {
        let mut header = lines.next().unwrap().split_ascii_whitespace();
        assert_eq!(header.next(), Some(case.label));
        let expected: Vec<_> = header.map(hex).collect();
        assert_eq!(expected.len(), 9);
        let (actual, scene, stack) =
            evaluate_getter(case, fixture(case.joint, case.ready, case.parent), PARENT);
        assert_eq!(actual.as_slice(), expected, "{}", case.label);
        let matrices = words(lines.next().unwrap());
        assert_eq!(
            scene
                .local
                .iter()
                .chain(&scene.relative)
                .chain(&scene.world)
                .copied()
                .collect::<Vec<_>>(),
            matrices,
            "{}",
            case.label
        );
        assert_eq!(stack_bytes(&stack), lines.next().unwrap(), "{}", case.label);
    }
    event_cases(&mut lines);
    assert!(lines.next().is_none());
}

const GETTER_INPUT: usize = 284;
const GETTER_OUTPUT: usize = 308;

fn run_getter_packet(packet: &mut [u8]) -> u32 {
    let (input, reply) = packet.split_at_mut(GETTER_INPUT);
    let word = |i: usize| u32::from_le_bytes(input[4 * i..4 * i + 4].try_into().unwrap());
    let matrix = |start: usize| std::array::from_fn(|i| word(start + i));
    let case = GetterCase {
        label: "generated",
        selector: word(0),
        parent: word(1) != 0,
        joint: word(2) as i32,
        ready: word(3),
        repeats: word(4) as usize,
        change_local: word(5) != 0,
        alias: match word(6) {
            0 => None,
            0x6f8 => Some(SceneMatrixSlot::Local),
            0x738 => Some(SceneMatrixSlot::Relative),
            0x778 => Some(SceneMatrixSlot::World),
            _ => panic!("invalid matrix source"),
        },
    };
    let scene = SceneTransform {
        local: matrix(7),
        relative: matrix(23),
        world: matrix(39),
        ..fixture(case.joint, case.ready, case.parent)
    };
    let (header, scene, stack) = evaluate_getter(case, scene, matrix(55));
    for (bytes, bits) in reply[..228].chunks_exact_mut(4).zip(
        header
            .into_iter()
            .chain(scene.local)
            .chain(scene.relative)
            .chain(scene.world),
    ) {
        bytes.copy_from_slice(&bits.to_le_bytes());
    }
    reply[228..].copy_from_slice(stack.st.as_flattened());
    0
}

#[test]
#[ignore = "requires the x86 scene oracle and GOG AniMesh.dll"]
fn generated_getter_matches_original() {
    use proptest::prelude::*;
    let ready = prop_oneof![3 => Just(0u8), 1 => any::<u8>()];
    let element = prop_oneof![
        3 => any::<u32>(),
        2 => (-64.0f32..64.0).prop_map(f32::to_bits),
        4 => proptest::sample::select(vec![
            0, 0x8000_0000, ONE, 0xbf80_0000, 1, 0x807f_ffff,
            0x7f80_0000, 0xff80_0000, 0x7fc0_822c, 0xff80_0001,
        ]),
    ];
    let shape = (
        prop_oneof![4 => Just(2u32), 3 => Just(0), 1 => Just(1), 1 => 3u32..=u32::MAX],
        prop_oneof![3 => Just(true), 1 => Just(false)],
        prop_oneof![2 => Just(-1i32), 1 => Just(0), 2 => 1i32..256],
        proptest::array::uniform3(ready),
        1u32..=3,
        any::<bool>(),
        proptest::sample::select(vec![0u32, 0x6f8, 0x738, 0x778]),
        proptest::collection::vec(element, 64),
    );
    crate::property::compare(
        "AniMesh.dll RVA 0x2470",
        crate::property::seed(0x2470),
        1024,
        shape,
        |(selector, parent, joint, [a, b, c], repeats, change, source, matrices)| {
            let ready = u32::from_le_bytes([a, b, c, 0x41]);
            let mut packet = Vec::with_capacity(GETTER_INPUT + GETTER_OUTPUT);
            for word in [
                selector,
                u32::from(parent),
                joint as u32,
                ready,
                repeats,
                u32::from(change),
                source,
            ]
            .into_iter()
            .chain(matrices)
            {
                packet.extend_from_slice(&word.to_le_bytes());
            }
            packet.resize(GETTER_INPUT + GETTER_OUTPUT, 0);
            packet
        },
        |packets| {
            let mut command = scene_oracle();
            command.arg("--getter");
            crate::oracle::standalone_results(command, GETTER_INPUT, GETTER_OUTPUT, packets)
        },
        run_getter_packet,
    );
}

struct Children {
    count: i32,
    ids: [u32; 2],
    replace: bool,
    stop: bool,
    calls: Vec<[u32; 5]>,
}

impl SceneChildren for Children {
    fn child_count(&self) -> i32 {
        self.count
    }
    fn child_at(&self, index: usize) -> Option<u32> {
        self.ids.get(index).copied()
    }
    fn invalidate_child(&mut self, scene: &mut SceneTransform, child: u32) -> Result<(), MshError> {
        self.calls.push([0x30, child, ready(scene), 0, 0]);
        if self.replace {
            self.ids = [1, 6];
            self.count = 2;
        }
        if self.stop {
            self.count = -1;
        }
        Ok(())
    }
}

struct Events {
    scene: SceneTransform,
    children: Children,
    root: [u32; 16],
    dirty: u8,
    third: u32,
    replace_listener: bool,
    calls: Vec<[u32; 5]>,
    query_count: u32,
    csr: u32,
    stack: X87Stack,
}

impl SceneNotifications for Events {
    fn invalidate(&mut self, _: u32) -> Result<(), MshError> {
        scene_invalidate_25a0(&mut self.scene, &mut self.children)
    }
    fn subscriber(&self, _: u32, slot: SceneSubscriberSlot) -> Option<u32> {
        Some(match slot {
            SceneSubscriberSlot::First => 2,
            SceneSubscriberSlot::Second => 3,
            SceneSubscriberSlot::Third => self.third,
        })
    }
    fn notify(&mut self, id: u32, code: u32, packet: &mut [u32; 2]) -> Result<(), MshError> {
        if id == 2 {
            let scene = &mut self.scene;
            let csr = &mut self.csr;
            let stack = &mut self.stack;
            let count = &mut self.query_count;
            mesh_scene_changed_72bd(
                packet[0],
                Some(1),
                &mut self.root,
                &mut self.dirty,
                |id, selector| {
                    assert_eq!((id, selector), (1, 2));
                    let mut output = None;
                    scene_matrix_2470(
                        scene,
                        selector,
                        &mut output,
                        csr,
                        stack,
                        |_, _, request, _, _| {
                            assert_eq!(
                                request,
                                SceneMatrixRequest::Parent {
                                    parent: 1,
                                    selector: 2
                                }
                            );
                            *count += 1;
                            Ok(SceneMatrixSource::Words(PARENT))
                        },
                    )?;
                    Ok(*scene.matrix(output.unwrap()))
                },
            )?;
        } else {
            self.calls.push([
                code,
                id,
                packet[0],
                packet[1],
                0x5a00_002c | (u32::from(self.dirty) << 8),
            ]);
            if id == 3 && self.replace_listener {
                self.third = 5;
                *packet = [0x22, 0x1234];
            }
        }
        Ok(())
    }
}

fn event_cases(lines: &mut std::str::Lines<'_>) {
    // label, kind, joint, child count, ready, replace child/listener, cold, direct, stop
    let cases = [
        (
            "message4",
            4,
            9,
            1,
            0x418f_2d3c,
            false,
            false,
            false,
            false,
            false,
        ),
        (
            "message5",
            5,
            9,
            1,
            0x418f_2d3c,
            true,
            true,
            false,
            false,
            false,
        ),
        (
            "message9",
            9,
            9,
            1,
            0x418f_2d3c,
            false,
            false,
            false,
            false,
            false,
        ),
        (
            "message9_cold",
            9,
            -1,
            0,
            0x4100_2d3c,
            false,
            false,
            true,
            false,
            false,
        ),
        (
            "message8",
            8,
            9,
            1,
            0x418f_2d3c,
            false,
            false,
            false,
            false,
            false,
        ),
        (
            "dirty_root",
            0,
            -1,
            2,
            0x418f_2d3c,
            false,
            false,
            false,
            true,
            false,
        ),
        (
            "dirty_negative",
            0,
            9,
            i32::MIN,
            0x418f_2d3c,
            false,
            false,
            false,
            true,
            false,
        ),
        (
            "dirty_stop",
            0,
            9,
            2,
            0x418f_2d3c,
            false,
            false,
            false,
            true,
            true,
        ),
    ];
    for (label, kind, joint, count, flags, replace, replace_listener, cold, direct, stop) in cases {
        let mut header = lines.next().unwrap().split_ascii_whitespace();
        assert_eq!(header.next(), Some(label));
        let expected: Vec<_> = header.map(hex).collect();
        assert_eq!(expected.len(), 7);
        let mut event = Events {
            scene: fixture(joint, flags, cold),
            children: Children {
                count,
                ids: [1, 2],
                replace,
                stop,
                calls: Vec::new(),
            },
            root: RELATIVE,
            dirty: 0x43,
            third: 4,
            replace_listener,
            calls: Vec::new(),
            query_count: 0,
            csr: 0x1f80,
            stack: X87Stack::EMPTY,
        };
        if direct {
            scene_invalidate_25a0(&mut event.scene, &mut event.children).unwrap();
        } else {
            scene_notify_1ba0(1, 1, kind, &mut event).unwrap();
        }
        assert_eq!(
            [
                ready(&event.scene),
                event.children.count as u32,
                0x5a00_002c | (u32::from(event.dirty) << 8),
                event.query_count,
                event.csr,
                u32::from(event.stack.status),
                u32::from(event.stack.tags)
            ],
            expected.as_slice(),
            "{label}"
        );
        let matrices = words(lines.next().unwrap());
        let actual: Vec<_> = event
            .scene
            .local
            .iter()
            .chain(&event.scene.relative)
            .chain(&event.scene.world)
            .chain(&event.root)
            .copied()
            .collect();
        assert_eq!(actual, matrices, "{label}");
        let mut calls = lines.next().unwrap().split_ascii_whitespace();
        let call_count: usize = calls.next().unwrap().parse().unwrap();
        let expected_calls: Vec<_> = calls.map(hex).collect();
        let actual_calls: Vec<_> = event
            .children
            .calls
            .iter()
            .chain(&event.calls)
            .flatten()
            .copied()
            .collect();
        assert_eq!(call_count * 5, expected_calls.len());
        assert_eq!(actual_calls, expected_calls, "{label}");
        assert_eq!(stack_bytes(&event.stack), lines.next().unwrap(), "{label}");
    }
}
