//! Query the object returned by World3D through the AniMesh scene interface.

use super::*;
use fparkan_msh::animesh_scene::query::{query_interface_1320, query_mesh_6f70};

const SCENE: u32 = 0x5ffe_0000;
const POSITION: u32 = 0x5ffe_1000;
const POINT: [u32; 3] = [0x3f80_0000, 0xc020_0000, 0x8000_0000];
const TRANSLATION: [u32; 3] = [0x3f00_0000, 0x8000_0000, 0x4040_0000];
const CASES: [[u32; 3]; 6] = [
    [0, 7, 1],
    [TARGET_ID, 7, 1],
    [TARGET_ID, 0xffff_fffe, 1],
    [TARGET_ID, 0xffff_ffff, 1],
    [TARGET_ID, 7, 0],
    [TARGET_ID, 0xffff_fffe, 0],
];

struct PositionBoundary<'a> {
    ngi: &'a mut Ngi,
    reply: [u32; 16],
}

impl TrackingTargetHost for PositionBoundary<'_> {
    type Object = u32;
    type Position = u32;
    type Parts = ();
    type Motion = ();
    type Error = &'static str;

    fn owner_identity(&mut self, _: &mut X87Stack) -> Result<u32, Self::Error> {
        unreachable!()
    }

    fn lookup(&mut self, id: u32, _: &mut X87Stack) -> Result<Option<u32>, Self::Error> {
        Ok(lookup_registered_from_owner(self.ngi, id))
    }

    fn query_position(
        &mut self,
        object: u32,
        _: &mut X87Stack,
    ) -> Result<InterfaceReply<u32>, Self::Error> {
        assert_eq!(object, OBJECT);
        let heap = &self.ngi.heap;
        let scene = heap.word(object + 0x18, 0x6f70);
        let mut out = 0;
        let status = query_mesh_6f70(object, scene, 0x20, &mut out, |receiver, iid, out| {
            assert_eq!(receiver, SCENE);
            query_interface_1320(
                heap.word(receiver + 4, 0x1320),
                iid,
                out,
                |offset| Ok(heap.word(receiver + offset, 0x1351)),
                |_, _, _| Err("unexpected outer scene"),
            )
        })?;
        self.reply[4] = 1;
        self.reply[5] = status;
        self.reply[6] = u32::from(out == POSITION);
        assert!(out == 0 || out == POSITION);
        Ok(InterfaceReply {
            reported: status != 0,
            pointer: (out != 0).then_some(out),
        })
    }

    fn read_position(
        &mut self,
        position: u32,
        key: [u32; 2],
        descriptor: PositionDescriptor,
        _: &mut X87Stack,
    ) -> Result<[u32; 3], Self::Error> {
        assert_eq!(position, POSITION);
        self.reply[8] = 1;
        self.reply[9..11].copy_from_slice(&key);
        self.reply[11] = u32::from(descriptor == PositionDescriptor::Part);
        Ok(POINT)
    }

    fn world_translation(
        &mut self,
        object: u32,
        selector: u32,
        _: &mut X87Stack,
    ) -> Result<[u32; 3], Self::Error> {
        assert_eq!((object, selector), (OBJECT, 2));
        self.reply[7] = 1;
        Ok(TRANSLATION)
    }

    fn query_parts(&mut self, _: u32, _: &mut X87Stack) -> Result<InterfaceReply<()>, Self::Error> {
        unreachable!()
    }
    fn part_kind(&mut self, _: (), _: &mut X87Stack) -> Result<u32, Self::Error> {
        unreachable!()
    }
    fn part_sample(&mut self, _: (), _: u32, _: u32, _: &mut X87Stack) -> Result<u32, Self::Error> {
        unreachable!()
    }
    fn query_motion(
        &mut self,
        _: u32,
        _: &mut X87Stack,
    ) -> Result<InterfaceReply<()>, Self::Error> {
        unreachable!()
    }
    fn velocity(&mut self, _: (), _: u32, _: &mut X87Stack) -> Result<[u32; 3], Self::Error> {
        unreachable!()
    }
    fn cpt_origin(&mut self, _: u32, _: u32, _: &mut X87Stack) -> Result<[u32; 3], Self::Error> {
        unreachable!()
    }
}

fn run_cases() -> [[u32; 16]; 6] {
    let (mut dx7, mut ngi) = started_textures();
    ngi.init_world_queue_13ec8(&mut dx7).unwrap();
    ngi.acquire_terrain_world_14198(&mut dx7);
    let world = ngi.terrain_get_world_166a0(&mut dx7);
    attach_owner_and_register_target(&mut ngi, world);
    assert!(!ngi.heap.mapped(SCENE));
    ngi.heap
        .blocks
        .get_mut(&OBJECT)
        .unwrap()
        .resize(0x40 / 4, 0);
    ngi.heap.set_word(OBJECT + 0x18, SCENE, 0x6f70);
    ngi.heap.blocks.insert(SCENE, vec![0; 0x800 / 4]);

    let replies = CASES.map(|input| {
        ngi.heap.set_word(
            SCENE + 0x218,
            if input[2] == 0 { 0 } else { POSITION },
            0x1320,
        );
        let mut host = PositionBoundary {
            ngi: &mut ngi,
            reply: [0; 16],
        };
        let mut destination = DESTINATION;
        let mut stack = X87Stack::EMPTY;
        let result = locate_28c40(
            &TrackingTargetState {
                part: input[1],
                ..target(input[0])
            },
            &mut destination,
            &mut host,
            &mut stack,
        )
        .unwrap();
        if let Some(object) = result {
            assert_eq!(object, OBJECT);
        }
        assert_eq!(stack.tags, 0xffff);
        assert_eq!(stack.status & 0x3f, 0);
        host.reply[0] = u32::from(result.is_some());
        host.reply[1..4].copy_from_slice(&destination);
        host.reply[12..15].copy_from_slice(&input);
        host.reply
    });
    ngi.close_terrain_world_144fa(&mut dx7);
    ngi.close_world_queue_136b1(&mut dx7);
    replies
}

#[test]
fn registered_object_queries_its_scene() {
    let replies = run_cases();
    assert_eq!(
        &replies[0][0..9],
        &[
            0,
            DESTINATION[0],
            DESTINATION[1],
            DESTINATION[2],
            0,
            0,
            0,
            0,
            0
        ]
    );
    for (index, input) in CASES.into_iter().enumerate().skip(1) {
        let reply = replies[index];
        assert_eq!(reply[0], 1);
        assert_eq!(reply[4], 1);
        if input[2] != 0 {
            assert_eq!(&reply[1..4], &POINT);
            assert_eq!(&reply[5..9], &[1, 1, 0, 1]);
            assert_eq!(reply[9], TARGET_ID);
            assert_eq!(reply[10], if input[1] == 7 { 7 } else { 0 });
            assert_eq!(reply[11], u32::from(input[1] == 7));
        } else {
            assert_eq!(&reply[1..4], &TRANSLATION);
            assert_eq!(&reply[5..12], &[0, 0, 1, 0, 0, 0, 0]);
        }
    }
}

#[test]
#[ignore = "requires GOG DLLs and the x86 registered-position oracle"]
fn registered_object_queries_its_scene_match_native() {
    use std::{path::PathBuf, process::Command};
    let exe = std::env::var_os("FPARKAN_CONTROL_REGISTERED_POSITION_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control_registered_position.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let output = Command::new(exe)
        .arg(root.join("AniMesh.dll"))
        .output()
        .expect("build tools/oracle/build-control-registered-position.ps1");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let actual = run_cases();
    assert_eq!(output.stdout.len(), 6 * 16 * 4);
    for (reply, bytes) in actual.iter().zip(output.stdout.chunks_exact(16 * 4)) {
        let native: Vec<_> = bytes
            .chunks_exact(4)
            .map(|word| u32::from_le_bytes(word.try_into().unwrap()))
            .collect();
        assert_eq!(reply.as_slice(), native, "input {:08x?}", &reply[12..15]);
    }
}
