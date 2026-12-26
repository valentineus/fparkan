use super::*;
use crate::animesh::scene::{
    mesh_scene_changed_72bd, scene_matrix_2470, scene_notify_1ba0, SceneNotifications,
    SceneSubscriberSlot,
};
use std::path::{Path, PathBuf};
use std::process::Command;

mod live;

const ONE: u32 = 0x3f80_0000;
const LOCAL: [u32; 16] = [
    ONE,
    0,
    0,
    0x3fc0_0000,
    0,
    ONE,
    0,
    0xc000_0000,
    0,
    0,
    ONE,
    0x4040_0000,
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
const INPUT: [u32; 16] = [
    0x4000_0000,
    0,
    0,
    0x40e0_0000,
    0,
    0x4040_0000,
    0,
    0xc0a0_0000,
    0,
    0,
    0x4080_0000,
    0x3f00_0000,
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
const JOINT: [u32; 16] = [
    0x4000_0000,
    0,
    0,
    0x3f00_0000,
    0,
    0x4040_0000,
    0,
    0xbf80_0000,
    0,
    0,
    0x4080_0000,
    0x4000_0000,
    0,
    0,
    0,
    ONE,
];

#[derive(Clone, Copy)]
struct Case {
    selector: u32,
    joint: u32,
    parent: u32,
    ready: u32,
    input_slot: u32,
    mutations: u32,
    count: u32,
}

const CASES: [Case; 19] = [
    Case {
        selector: 1,
        joint: u32::MAX,
        parent: 2,
        ready: 0x4101_0101,
        input_slot: 1,
        mutations: 0,
        count: 2,
    },
    Case {
        selector: 1,
        joint: u32::MAX,
        parent: 2,
        ready: 0x4101_0101,
        input_slot: 0,
        mutations: 0,
        count: 2,
    },
    Case {
        selector: 1,
        joint: u32::MAX,
        parent: 2,
        ready: 0x4101_0000,
        input_slot: 1,
        mutations: 0,
        count: 2,
    },
    Case {
        selector: 2,
        joint: u32::MAX,
        parent: 0,
        ready: 0x4101_0101,
        input_slot: 0,
        mutations: 0,
        count: 2,
    },
    Case {
        selector: 2,
        joint: u32::MAX,
        parent: 2,
        ready: 0x4101_0001,
        input_slot: 0,
        mutations: 0,
        count: 2,
    },
    Case {
        selector: 2,
        joint: 9,
        parent: 2,
        ready: 0x4101_0101,
        input_slot: 0,
        mutations: 0,
        count: 2,
    },
    Case {
        selector: 0,
        joint: u32::MAX,
        parent: 2,
        ready: 0x4101_0101,
        input_slot: 0,
        mutations: 0,
        count: 2,
    },
    Case {
        selector: 0,
        joint: 9,
        parent: 2,
        ready: 0x4101_0001,
        input_slot: 0,
        mutations: 0,
        count: 2,
    },
    Case {
        selector: 1,
        joint: 9,
        parent: 2,
        ready: 0x4101_0101,
        input_slot: 0,
        mutations: 0,
        count: 2,
    },
    Case {
        selector: 7,
        joint: 9,
        parent: 2,
        ready: 0x4101_0101,
        input_slot: 4,
        mutations: 0,
        count: 2,
    },
    Case {
        selector: 7,
        joint: 9,
        parent: 0,
        ready: 0x4101_0101,
        input_slot: 0,
        mutations: 0,
        count: 2,
    },
    Case {
        selector: 2,
        joint: u32::MAX,
        parent: 2,
        ready: 0x4101_0101,
        input_slot: 0,
        mutations: 1 | 4 | 8,
        count: 2,
    },
    Case {
        selector: 2,
        joint: u32::MAX,
        parent: 2,
        ready: 0x4101_0101,
        input_slot: 0,
        mutations: 2 | 4,
        count: 2,
    },
    Case {
        selector: 0,
        joint: 9,
        parent: 2,
        ready: 0x4101_0101,
        input_slot: 0,
        mutations: 4 | 8 | 16,
        count: 2,
    },
    Case {
        selector: 2,
        joint: 9,
        parent: 2,
        ready: 0x4101_0101,
        input_slot: 0,
        mutations: 8 | 16,
        count: 2,
    },
    Case {
        selector: 2,
        joint: u32::MAX,
        parent: 2,
        ready: 0x4101_0101,
        input_slot: 0,
        mutations: 8,
        count: 2,
    },
    Case {
        selector: 1,
        joint: 9,
        parent: 2,
        ready: 0x4101_0000,
        input_slot: 0,
        mutations: 4,
        count: 2,
    },
    Case {
        selector: 2,
        joint: u32::MAX,
        parent: 2,
        ready: 0x4100_0000,
        input_slot: 3,
        mutations: 0,
        count: u32::MAX,
    },
    Case {
        selector: 1,
        joint: 9,
        parent: 2,
        ready: 0x4100_0101,
        input_slot: 0,
        mutations: 0,
        count: 2,
    },
];

fn ready(scene: &SceneTransform) -> u32 {
    0x4100_0000
        | u32::from(scene.local_ready)
        | (u32::from(scene.relative_ready) << 8)
        | (u32::from(scene.world_ready) << 16)
}

fn put(bytes: &mut Vec<u8>, value: u32) {
    bytes.extend_from_slice(&value.to_le_bytes());
}

fn put_matrix(bytes: &mut Vec<u8>, matrix: &[u32; 16]) {
    for &word in matrix {
        put(bytes, word);
    }
}

#[derive(Clone)]
struct Trace {
    fields: [u32; 8],
    local: [u32; 16],
    relative: [u32; 16],
    world: [u32; 16],
}

struct Host {
    source: u32,
    count: i32,
    children: [u32; 4],
    external: [u32; 16],
    mesh: [u32; 16],
    dirty: u8,
    mutations: u32,
    changed_query: bool,
    traces: Vec<Trace>,
}

impl Host {
    fn record(
        &mut self,
        scene: &SceneTransform,
        op: u32,
        receiver: u32,
        source: u32,
        argument: u32,
        selector: u32,
    ) {
        self.traces.push(Trace {
            fields: [
                op,
                receiver,
                source,
                argument,
                selector,
                ready(scene),
                scene.joint as u32,
                scene.parent.unwrap_or(0),
            ],
            local: scene.local,
            relative: scene.relative,
            world: scene.world,
        });
    }

    fn replace_children(&mut self) {
        self.children = [3, 5, 8, 0];
        self.count = 3;
    }
}

fn callback_arithmetic(arithmetic: &mut SceneArithmetic<'_>) {
    arithmetic.stack.fld_m32(0x3f81_2345);
    arithmetic.stack.fstp_st0();
    *arithmetic.mxcsr |= 2;
    *arithmetic.cell = arithmetic.cell.wrapping_add(0x0101_0101);
}

impl SceneSetHost for Host {
    fn input_matrix(&self, id: u32) -> Option<&[u32; 16]> {
        (id == 12).then_some(&self.external)
    }
    fn source_138(&self) -> Option<u32> {
        Some(self.source)
    }
    fn child_count_14(&self) -> i32 {
        self.count
    }
    fn child_at_10(&self, index: usize) -> Option<u32> {
        self.children.get(index).copied()
    }

    fn notify(
        &mut self,
        receiver: u32,
        source: u32,
        kind: u32,
        scene: &mut SceneTransform,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        self.record(scene, 1, receiver, source, kind, 0);
        callback_arithmetic(arithmetic);
        if kind == 8 && self.mutations & 3 != 0 {
            scene.parent = if self.mutations & 2 != 0 {
                None
            } else {
                Some(7)
            };
            self.source = 6;
            self.external[3] = 0x4110_0000;
        }
        if kind == 4 && receiver == 3 && self.mutations & 4 != 0 {
            self.replace_children();
        }
        if (receiver == 1 || receiver == 6) && (kind == 8 || kind == 9) {
            let mut broker = Broker {
                host: self,
                scene,
                arithmetic,
            };
            scene_notify_1ba0(11, source, kind, &mut broker)?;
        }
        Ok(())
    }

    fn invalidate_child(
        &mut self,
        child: u32,
        scene: &mut SceneTransform,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        self.record(scene, 2, child, 0, 0, 0);
        callback_arithmetic(arithmetic);
        if child == 3 && self.mutations & 4 != 0 {
            self.replace_children();
        }
        Ok(())
    }

    fn query(
        &mut self,
        request: SceneMatrixRequest,
        scene: &mut SceneTransform,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<SceneMatrixSource, MshError> {
        let (receiver, joint, selector) = match request {
            SceneMatrixRequest::Parent { parent, selector } => (parent, u32::MAX, selector),
            SceneMatrixRequest::Joint {
                provider,
                joint,
                selector,
            } => (provider, joint as u32, selector),
        };
        self.record(scene, 3, receiver, 0, joint, selector);
        callback_arithmetic(arithmetic);
        if self.mutations & 8 != 0 && !self.changed_query {
            self.changed_query = true;
            scene.joint = if joint == u32::MAX { 9 } else { -1 };
            if selector == 0 {
                scene.relative[3] = 0x4100_0000;
            } else {
                scene.world[3] = 0x4100_0000;
            }
        }
        Ok(if self.mutations & 16 != 0 {
            SceneMatrixSource::SceneSlot(if selector == 0 {
                SceneMatrixSlot::Relative
            } else {
                SceneMatrixSlot::World
            })
        } else if joint == u32::MAX {
            SceneMatrixSource::Words(PARENT)
        } else {
            SceneMatrixSource::Words(JOINT)
        })
    }
}

struct Broker<'a, 'b> {
    host: &'a mut Host,
    scene: &'a mut SceneTransform,
    arithmetic: &'a mut SceneArithmetic<'b>,
}

impl SceneNotifications for Broker<'_, '_> {
    fn invalidate(&mut self, _: u32) -> Result<(), MshError> {
        unreachable!("the fixture brokers only kinds 8 and 9")
    }
    fn subscriber(&self, _: u32, slot: SceneSubscriberSlot) -> Option<u32> {
        (slot == SceneSubscriberSlot::First).then_some(10)
    }
    fn notify(
        &mut self,
        subscriber: u32,
        code: u32,
        packet: &mut [u32; 2],
    ) -> Result<(), MshError> {
        assert_eq!((subscriber, code), (10, 0x15));
        let mut root = self.host.mesh;
        let mut dirty = self.host.dirty;
        let scene = &mut *self.scene;
        let host = &mut *self.host;
        let arithmetic = &mut *self.arithmetic;
        mesh_scene_changed_72bd(
            packet[0],
            Some(11),
            &mut root,
            &mut dirty,
            |id, selector| {
                assert_eq!(id, 11);
                let mut output = None;
                let cell = &mut *arithmetic.cell;
                scene_matrix_2470(
                    scene,
                    selector,
                    &mut output,
                    arithmetic.mxcsr,
                    arithmetic.stack,
                    |scene, _, request, mxcsr, stack| {
                        let mut nested = SceneArithmetic {
                            stack,
                            mxcsr,
                            cell: &mut *cell,
                        };
                        host.query(request, scene, &mut nested)
                    },
                )?;
                Ok(*scene.matrix(output.unwrap()))
            },
        )?;
        host.mesh = root;
        host.dirty = dirty;
        Ok(())
    }
}

fn execute(index: usize) -> Result<(SceneTransform, Host, X87Stack, u32, u32), MshError> {
    let case = CASES[index];
    let mut scene = SceneTransform {
        parent: (case.parent != 0).then_some(case.parent),
        joint: case.joint as i32,
        provider: Some(9),
        local: LOCAL,
        relative: RELATIVE,
        world: WORLD,
        local_ready: case.ready as u8,
        relative_ready: (case.ready >> 8) as u8,
        world_ready: (case.ready >> 16) as u8,
    };
    let mut host = Host {
        source: 1,
        count: case.count as i32,
        children: [3, 4, 0, 0],
        external: if index == 1 {
            let mut m = LOCAL;
            m[2] = 0x8000_0000;
            m
        } else {
            INPUT
        },
        mesh: RELATIVE,
        dirty: 0x43,
        mutations: case.mutations,
        changed_query: false,
        traces: Vec::new(),
    };
    let input = match case.input_slot {
        0 => SceneSetInput::External(12),
        1 => SceneSetInput::SceneSlot(SceneMatrixSlot::Local),
        2 => SceneSetInput::SceneSlot(SceneMatrixSlot::Relative),
        3 => SceneSetInput::SceneSlot(SceneMatrixSlot::World),
        _ => SceneSetInput::External(0),
    };
    let mut stack = X87Stack {
        status: 0x0120,
        ..X87Stack::EMPTY
    };
    let mut mxcsr = 0x1fa2;
    let mut cell = 0x1234_5678;
    set_scene_matrix_1fb0(
        &mut scene,
        case.selector,
        input,
        &mut SceneArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
            cell: &mut cell,
        },
        &mut host,
    )?;
    Ok((scene, host, stack, mxcsr, cell))
}

fn response(index: usize) -> Vec<u8> {
    let (scene, host, stack, mxcsr, cell) = execute(index).unwrap();
    let mut bytes = Vec::new();
    for value in [
        index as u32,
        scene.parent.unwrap_or(0),
        scene.joint as u32,
        scene.provider.unwrap_or(0),
        host.source,
        host.count as u32,
    ] {
        put(&mut bytes, value);
    }
    for value in host.children {
        put(&mut bytes, value);
    }
    for value in [ready(&scene), u32::from(host.dirty), cell] {
        put(&mut bytes, value);
    }
    for matrix in [
        &scene.local,
        &scene.relative,
        &scene.world,
        &host.external,
        &host.mesh,
    ] {
        put_matrix(&mut bytes, matrix);
    }
    put(&mut bytes, host.traces.len() as u32);
    assert!(host.traces.len() <= 32);
    for trace in &host.traces {
        for &field in &trace.fields {
            put(&mut bytes, field);
        }
        for matrix in [&trace.local, &trace.relative, &trace.world] {
            put_matrix(&mut bytes, matrix);
        }
    }
    bytes.resize(bytes.len() + (32 - host.traces.len()) * 224, 0);
    for value in [
        0x007f,
        u32::from(stack.status),
        u32::from(stack.tags),
        mxcsr,
    ] {
        put(&mut bytes, value);
    }
    for reg in stack.st {
        bytes.extend_from_slice(&reg);
    }
    assert_eq!(bytes.len(), 7640);
    bytes
}

#[test]
fn latch_and_reentrant_branches_preserve_native_order() {
    let (_, equal, _, _, _) = execute(0).unwrap();
    assert!(equal.traces.is_empty());
    let (scene, cold, _, _, _) = execute(2).unwrap();
    assert_eq!((scene.local_ready, scene.relative_ready), (1, 1));
    assert_eq!(
        cold.traces
            .iter()
            .map(|t| (t.fields[0], t.fields[1]))
            .collect::<Vec<_>>(),
        [(2, 3), (2, 4)]
    );
    let (scene, unknown, _, _, _) = execute(9).unwrap();
    assert_eq!(scene.local, LOCAL);
    assert_eq!(
        unknown
            .traces
            .iter()
            .map(|t| t.fields[3])
            .collect::<Vec<_>>(),
        [8, 0, 4, 4]
    );
    let (scene, rebound, _, _, _) = execute(11).unwrap();
    assert_eq!(
        (scene.parent, rebound.source, rebound.count),
        (Some(7), 6, 3)
    );
    let (scene, _, _, _, _) = execute(14).unwrap();
    assert_eq!(scene.joint, -1);
    assert_eq!(scene.relative, RELATIVE);
    let (scene, _, _, _, _) = execute(15).unwrap();
    assert_eq!(scene.joint, 9);
    assert_eq!(scene.relative, scene.local);
}

#[test]
fn missing_provider_retains_relative_write_and_ready_byte() {
    let mut scene = SceneTransform {
        parent: Some(2),
        joint: 9,
        provider: None,
        local: LOCAL,
        relative: RELATIVE,
        world: WORLD,
        local_ready: 1,
        relative_ready: 0,
        world_ready: 1,
    };
    let mut host = Host {
        source: 1,
        count: 0,
        children: [0; 4],
        external: INPUT,
        mesh: RELATIVE,
        dirty: 0x43,
        mutations: 0,
        changed_query: false,
        traces: Vec::new(),
    };
    let (mut stack, mut mxcsr, mut cell) = (X87Stack::EMPTY, 0x1fa2, 0);
    let error = set_scene_matrix_1fb0(
        &mut scene,
        0,
        SceneSetInput::External(12),
        &mut SceneArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
            cell: &mut cell,
        },
        &mut host,
    )
    .unwrap_err();
    assert!(error.to_string().contains("0x2341"));
    assert_eq!(
        (scene.relative, scene.relative_ready, scene.local),
        (INPUT, 1, LOCAL)
    );
    assert!(host.traces.is_empty());
}

#[test]
#[ignore = "requires GOG AniMesh.dll and the standalone x86 setter fixture"]
fn setter_matches_original_full() {
    let exe = std::env::var_os("FPARKAN_ANIMESH_SCENE_SET_ORACLE").unwrap_or_else(|| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp/animesh-scene-set.exe")
            .into_os_string()
    });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy").into_os_string());
    let output = Command::new(exe)
        .arg(Path::new(&root).join("AniMesh.dll"))
        .arg("--cases")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "oracle {:?}: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.stdout.len(), CASES.len() * 7640);
    for (index, expected) in output.stdout.chunks_exact(7640).enumerate() {
        let actual = response(index);
        for (offset, (&a, &e)) in actual.iter().zip(expected).enumerate() {
            assert_eq!(a, e, "case {index}, response byte {offset:#x}");
        }
    }
}
