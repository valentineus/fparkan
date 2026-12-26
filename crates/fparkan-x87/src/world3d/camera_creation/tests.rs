use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const REQUEST: usize = 10 * 4;
const RESPONSE: usize = (3 + 16 + 16 + 16 * 5) * 4;
const SCENE: u32 = 0x2000;
const PARENT: u32 = 0x3000;
const INTERFACE: u32 = 0x4000;
const OWNER: u32 = 0x5000;

struct Host {
    q: [u32; 10],
    events: [[u32; 5]; 16],
    count: usize,
    matrix: [u32; 16],
    matrix_seen: [u32; 16],
    matrix_address: *const [u32; 16],
    clock: u32,
    clock_reads: u32,
    load_mode: u32,
    fail_kind: Option<u32>,
    owner_global: u32,
}

impl Host {
    fn new(q: [u32; 10]) -> Self {
        let matrix =
            std::array::from_fn(|i| q[9].wrapping_add((i as u32).wrapping_mul(0x9e37_79b9)));
        Self {
            q,
            events: [[0; 5]; 16],
            count: 0,
            matrix,
            matrix_seen: [0xa5a5_a5a5; 16],
            matrix_address: std::ptr::null(),
            clock: q[6],
            clock_reads: 0,
            load_mode: 2,
            fail_kind: None,
            owner_global: 0,
        }
    }

    fn record(&mut self, kind: u32, a: u32, b: u32, c: u32, d: u32) -> Result<(), &'static str> {
        self.events[self.count] = [kind, a, b, c, d];
        self.count += 1;
        if self.fail_kind == Some(kind) {
            Err("host")
        } else {
            Ok(())
        }
    }

    fn create(&mut self) -> Result<Option<u32>, &'static str> {
        let matrix = self.matrix;
        self.matrix_address = std::ptr::from_ref(&matrix);
        let args = CameraObjectCreation {
            name: self.q[4],
            metadata: self.q[5],
            parent: (self.q[0] != 0).then_some((PARENT, self.q[1])),
            matrix: (self.q[2] != 0).then_some(&matrix),
        };
        create_camera_07cb0(self, args)
    }
}

impl CameraCreationHost for Host {
    type Scene = u32;
    type Interface0a = u32;
    type Error = &'static str;

    fn load_camera_7a50(&mut self, args: [u32; 4]) -> Result<Option<u32>, Self::Error> {
        self.record(1, args[0], args[1], args[2], args[3])?;
        if self.load_mode == 0 {
            return Ok(None);
        }
        self.owner_global = OWNER;
        self.record(2, OWNER, 6, 0, 0)?;
        Ok((self.load_mode == 2).then_some(SCENE))
    }
    fn format_load_failure_1708e(&mut self, name: u32, metadata: u32) -> Result<(), Self::Error> {
        self.record(11, name, metadata, 0, 0)
    }
    fn report_load_failure_028e0(&mut self) -> Result<(), Self::Error> {
        self.record(12, 0, 0, 0, 0)
    }
    fn set_id(&mut self, scene: u32, id: u32) -> Result<(), Self::Error> {
        self.record(3, scene, id, 0, 0)
    }
    fn set_clock(&mut self, scene: u32, clock: u32) -> Result<(), Self::Error> {
        self.record(4, scene, clock, 0, 0)
    }
    fn set_matrix(
        &mut self,
        scene: u32,
        selector: u32,
        matrix: &[u32; 16],
    ) -> Result<(), Self::Error> {
        self.record(
            5,
            scene,
            selector,
            u32::from(std::ptr::eq(matrix, self.matrix_address)),
            0,
        )?;
        self.matrix_seen = *matrix;
        Ok(())
    }
    fn query_0a(&mut self, scene: u32) -> Result<Option<u32>, Self::Error> {
        self.record(6, scene, 0x0a, 0, 0)?;
        Ok((self.q[3] != 0).then_some(INTERFACE))
    }
    fn add_child(&mut self, parent: u32, child: u32, joint: u32) -> Result<(), Self::Error> {
        self.record(7, parent, child, joint, 0)
    }
    fn parent_id(&mut self, parent: u32) -> Result<u32, Self::Error> {
        self.record(8, parent, 0, 0, 0)?;
        Ok(self.q[8])
    }
    fn bind_controller(
        &mut self,
        interface: u32,
        parent_id: u32,
        zero: u32,
    ) -> Result<(), Self::Error> {
        self.record(9, interface, parent_id, zero, 0)
    }
    fn message(&mut self, scene: u32, [a, b, c]: [u32; 3]) -> Result<(), Self::Error> {
        self.record(10, scene, a, b, c)?;
        if [a, b, c] == [6, 7, 0] {
            self.clock = self.q[7];
        }
        Ok(())
    }
    fn game_ms_32a38(&mut self) -> u32 {
        self.clock_reads += 1;
        self.clock
    }
}

fn word(bytes: &[u8], i: usize) -> u32 {
    u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], i: usize, value: u32) {
    bytes[i * 4..i * 4 + 4].copy_from_slice(&value.to_le_bytes());
}

fn packet(q: [u32; 10]) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    for (i, value) in q.into_iter().enumerate() {
        put(&mut bytes, i, value);
    }
    bytes
}

fn run(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESPONSE);
    let q = std::array::from_fn(|i| word(bytes, i));
    assert!(q[0] <= 1 && q[2] <= 1 && q[3] <= 1);
    let mut host = Host::new(q);
    let scene = host.create().unwrap().unwrap();
    assert_eq!(host.clock_reads, 1);
    let reply = &mut bytes[REQUEST..];
    for (i, value) in [scene, host.owner_global, host.count as u32]
        .into_iter()
        .chain(host.matrix_seen)
        .chain(host.matrix)
        .chain(host.events.into_iter().flatten())
        .enumerate()
    {
        put(reply, i, value);
    }
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_WORLD_CAMERA_CREATION_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/world_camera_creation.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("World3D.dll")).arg("--stdio");
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
fn failure_reports_in_order_without_scene_calls() {
    let q = [1, 17, 1, 1, 0x6000, 0x1234, 9, 10, 11, 12];
    for mode in 0..=1 {
        let mut host = Host::new(q);
        host.load_mode = mode;
        assert_eq!(host.create(), Ok(None));
        let mut expected = vec![[1, q[4], q[5], 0, u32::MAX]];
        if mode == 1 {
            expected.push([2, OWNER, 6, 0, 0]);
        }
        expected.push([11, q[4], q[5], 0, 0]);
        expected.push([12, 0, 0, 0, 0]);
        assert_eq!(&host.events[..host.count], expected);
        assert_eq!(host.clock_reads, 0);
    }
    for kind in [1, 2, 11, 12] {
        let mut host = Host::new(q);
        host.load_mode = 1;
        host.fail_kind = Some(kind);
        assert_eq!(host.create(), Err("host"));
        assert_eq!(host.events[host.count - 1][0], kind);
    }
}

#[test]
fn parent_binding_and_live_clock_order() {
    let q = [1, u32::MAX, 1, 1, 0x6000, 0x1234, 9, 10, 0x8765, 12];
    let mut host = Host::new(q);
    assert_eq!(host.create(), Ok(Some(SCENE)));
    assert_eq!(
        &host.events[..host.count],
        &[
            [1, 0x6000, 0x1234, 0, u32::MAX],
            [2, OWNER, 6, 0, 0],
            [3, SCENE, 0, 0, 0],
            [4, SCENE, 0, 0, 0],
            [5, SCENE, 0, 1, 0],
            [6, SCENE, 10, 0, 0],
            [7, PARENT, SCENE, u32::MAX, 0],
            [8, PARENT, 0, 0, 0],
            [9, INTERFACE, 0x8765, 0, 0],
            [10, SCENE, 6, 7, 0],
            [4, SCENE, 10, 0, 0],
            [10, SCENE, 6, 12, 0],
        ]
    );
    assert_eq!(host.matrix_seen, host.matrix);
    assert_eq!(host.clock_reads, 1);
    for (parent, joint, selector) in [(0, 0, 2), (1, 7, 1), (1, u32::MAX, 0)] {
        let mut input = q;
        input[0] = parent;
        input[1] = joint;
        input[3] = 0;
        let mut host = Host::new(input);
        assert_eq!(host.create(), Ok(Some(SCENE)));
        assert_eq!(host.events[4], [5, SCENE, selector, 1, 0]);
        assert!(!host.events[..host.count]
            .iter()
            .any(|event| event[0] == 8 || event[0] == 9));
    }
}

#[test]
#[ignore = "requires GOG World3D.dll and the standalone x86 fixture"]
fn fixed_vectors_match_original() {
    let mut inputs = Vec::new();
    for parent in 0..=1 {
        for joint in [0, 7, u32::MAX] {
            for matrix in 0..=1 {
                for query in 0..=1 {
                    inputs.push(packet([
                        parent,
                        joint,
                        matrix,
                        query,
                        0x6000,
                        0x1122_3344,
                        123,
                        456,
                        0x6677,
                        0x8abc_1234,
                    ]));
                }
            }
        }
    }
    for (input, (eax, expected)) in inputs.iter().zip(original(&inputs)) {
        let mut actual = input.clone();
        assert_eq!(run(&mut actual), eax);
        assert_eq!(
            actual,
            expected,
            "request {:08x?}",
            (0..10).map(|i| word(input, i)).collect::<Vec<_>>()
        );
    }
}

#[test]
#[ignore = "requires GOG World3D.dll and the standalone x86 fixture"]
fn generated_vectors_match_original() {
    let joint = prop_oneof![Just(u32::MAX), Just(0_u32), any::<u32>()];
    let strategy = (
        any::<bool>(),
        joint,
        any::<bool>(),
        any::<bool>(),
        any::<u32>(),
        any::<u32>(),
        any::<u32>(),
        any::<u32>(),
        any::<u32>(),
        any::<u32>(),
    );
    for seed in [property::seed(0x7cb0), property::seed(0x7cb1)] {
        property::compare(
            "World3D.dll RVA 0x7cb0 class 5",
            seed,
            1024,
            strategy.clone(),
            |(parent, joint, matrix, query, name, metadata, clock, changed, id, pattern)| {
                packet([
                    u32::from(parent),
                    joint,
                    u32::from(matrix),
                    u32::from(query),
                    0x6000 | (name & 0xfff),
                    metadata,
                    clock,
                    changed,
                    id,
                    pattern,
                ])
            },
            original,
            run,
        );
    }
}
