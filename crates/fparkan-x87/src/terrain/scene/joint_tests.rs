use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const TABLES: [u32; 3] = [0x1006_5a08, 0x1006_6558, 0x1006_6834];
const WORDS: usize = 0x130 / 4;
const REQUEST: usize = (WORDS + 3) * 4;
const REPLY: usize = REQUEST;

fn word(bytes: &[u8], index: usize) -> u32 {
    u32::from_le_bytes(bytes[index * 4..index * 4 + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], index: usize, value: u32) {
    bytes[index * 4..index * 4 + 4].copy_from_slice(&value.to_le_bytes());
}

fn packet(table: usize, before: u32, mut node: SceneNode, after: u32) -> Vec<u8> {
    node[0] = TABLES[table];
    let mut bytes = vec![0; REQUEST + REPLY];
    put(&mut bytes, 0, table as u32);
    put(&mut bytes, 1, before);
    for (i, value) in node.into_iter().enumerate() {
        put(&mut bytes, i + 2, value);
    }
    put(&mut bytes, WORDS + 2, after);
    bytes
}

fn run(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + REPLY);
    let table = word(bytes, 0) as usize;
    let node: SceneNode = std::array::from_fn(|i| word(bytes, i + 2));
    assert_eq!(node[0], TABLES[table]);
    let result = joint_55380(&node);
    let input = bytes[..REQUEST].to_vec();
    let reply = &mut bytes[REQUEST..];
    put(reply, 0, result);
    reply[4..].copy_from_slice(&input[4..]);
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_TERRAIN_SCENE_JOINT_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/terrain_scene_joint.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Terrain.dll")).arg("--stdio");
    oracle::standalone_results(command, REQUEST, REPLY, inputs)
}

fn fixed_inputs() -> Vec<Vec<u8>> {
    let mut child = [0; WORDS];
    child[0xc / 4] = u32::MAX;
    let mut inputs = vec![packet(1, 0x1234_5678, child, 0x8765_4321)];
    for table in 0..TABLES.len() {
        for joint in [0, 1, 0x7fff_ffff, 0x8000_0000, 0xffff_fffe, u32::MAX] {
            let mut node = std::array::from_fn(|i| 0xdef0_0000 ^ (i as u32 * 0x101));
            node[0xc / 4] = joint;
            inputs.push(packet(table, 0xaabb_ccdd, node, 0x5566_7788));
        }
    }
    inputs
}

#[test]
fn child_default_and_joint_boundaries_preserve_scene() {
    for mut bytes in fixed_inputs() {
        let input = bytes[..REQUEST].to_vec();
        let expected = word(&input, 2 + 0xc / 4);
        assert_eq!(run(&mut bytes), 0);
        assert_eq!(&bytes[..REQUEST], &input);
        let reply = &bytes[REQUEST..];
        assert_eq!(word(reply, 0), expected);
        assert_eq!(&reply[4..], &input[4..]);
    }
}

#[test]
#[ignore = "requires GOG Terrain.dll and the standalone x86 fixture"]
fn fixed_vectors_match_original() {
    let inputs = fixed_inputs();
    for (index, (mut actual, (status, expected))) in
        inputs.iter().cloned().zip(original(&inputs)).enumerate()
    {
        assert_eq!(run(&mut actual), status, "case {index}");
        assert_eq!(actual, expected, "case {index}");
    }
}

#[test]
#[ignore = "requires GOG Terrain.dll and the standalone x86 fixture"]
fn generated_vectors_match_original() {
    let joint = prop_oneof![
        3 => Just(u32::MAX),
        2 => Just(0),
        2 => Just(0x8000_0000),
        3 => any::<u32>(),
    ];
    property::compare(
        "Terrain.dll RVA 0x55380",
        property::seed(0x55380),
        1024,
        (
            0_usize..3,
            any::<u32>(),
            prop::collection::vec(any::<u32>(), WORDS),
            joint,
            any::<u32>(),
        ),
        |(table, before, words, joint, after)| {
            let mut node: SceneNode = words.try_into().unwrap();
            node[0xc / 4] = joint;
            packet(table, before, node, after)
        },
        original,
        run,
    );
}
