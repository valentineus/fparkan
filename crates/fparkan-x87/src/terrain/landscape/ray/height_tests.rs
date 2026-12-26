use super::{landscape_ray_14b20, FaceView, LandscapeRayHost, RayGrid};
use crate::{terrain::world::ray::RayHit, X87Stack};
use std::convert::Infallible;

const REPLY_SIZE: usize = 324;
const DYNAMIC: u32 = 0x6000_0004;
const ID: u32 = 0x1900_0000;

fn bit(scenario: u32, n: u32) -> bool {
    scenario & (1 << n) != 0
}

struct Host {
    scenario: u32,
    mode: u32,
    events: Vec<[u32; 3]>,
}

impl Host {
    fn new(scenario: u32) -> Self {
        let axis = if bit(scenario, 18) {
            (scenario >> 16) & 3
        } else {
            2
        };
        Self {
            scenario,
            mode: axis | (((scenario >> 10) & 3) << 2),
            events: Vec::new(),
        }
    }
}

impl LandscapeRayHost for Host {
    type Face = u32;
    type StaticCell = u32;
    type Error = Infallible;

    fn flags(&self) -> u32 {
        1
    }
    fn grid(&self) -> RayGrid {
        RayGrid {
            origin: [0; 2],
            step: [0x4000_0000; 2],
            inverse: [0x3f00_0000; 2],
            counts: [1; 2],
        }
    }
    fn static_cell(&mut self, cell: u32) -> Result<Option<u32>, Infallible> {
        assert_eq!(cell, 0);
        Ok(Some(cell))
    }
    fn static_bounds(&mut self, _: u32) -> Result<(u16, u16), Infallible> {
        Ok((
            0,
            if bit(self.scenario, 0) {
                1 + bit(self.scenario, 19) as u16
            } else {
                0
            },
        ))
    }
    fn dynamic_count(&mut self, cell: u32) -> Result<i32, Infallible> {
        assert_eq!(cell, 0);
        Ok(if !bit(self.scenario, 1) {
            0
        } else if bit(self.scenario, 20) {
            -1
        } else {
            1 + bit(self.scenario, 19) as i32
        })
    }
    fn dynamic_ordinal(&mut self, cell: u32, index: u32) -> Result<u32, Infallible> {
        assert_eq!(cell, 0);
        assert!(index == 0 || (index == 1 && bit(self.scenario, 19)));
        Ok(if index == 0 { DYNAMIC } else { 0x6000_0000 })
    }
    fn face_lookup(
        &mut self,
        ordinal: u32,
        selector: u32,
        _: &mut X87Stack,
    ) -> Result<Option<u32>, Infallible> {
        self.events.push([1, ordinal, selector]);
        match (selector, ordinal) {
            (0x13, 0) => Ok((!bit(self.scenario, 14)).then_some(0)),
            (0x13, 1) if bit(self.scenario, 19) => Ok((!bit(self.scenario, 14)).then_some(1)),
            (3, DYNAMIC) => Ok((!bit(self.scenario, 15)).then_some(1)),
            (3, 0x6000_0000) if bit(self.scenario, 19) => {
                Ok((!bit(self.scenario, 15)).then_some(0))
            }
            _ => panic!("unexpected face {ordinal:#x}, selector {selector:#x}"),
        }
    }
    fn face_view(&mut self, face: u32) -> Result<FaceView, Infallible> {
        let xy = [[0, 0], [0x4000_0000, 0], [0, 0x4000_0000]];
        let reverse = bit(self.scenario, if face == 0 { 4 } else { 8 });
        let tilted = bit(self.scenario, 18);
        let vertices = std::array::from_fn(|i| {
            let j = if reverse && i != 0 { 3 - i } else { i };
            let z = match (face != 0, tilted && j != 0) {
                (false, false) => 0,
                (true, true) => 0x4000_0000,
                _ => 0x3f80_0000,
            };
            [xy[j][0], xy[j][1], z]
        });
        Ok(FaceView {
            flags: if face != 0 {
                0x20000
            } else if bit(self.scenario, 2) {
                0x2000
            } else {
                0x100
            },
            normal: [
                if tilted { 0xbf80_0000 } else { 0 },
                if tilted { 0xbf80_0000 } else { 0 },
                if face != 0 || !bit(self.scenario, 3) {
                    if tilted {
                        0x4000_0000
                    } else {
                        0x3f80_0000
                    }
                } else {
                    0
                },
            ],
            offset: if face == 0 {
                0
            } else if tilted {
                0xc000_0000
            } else {
                0xbf80_0000
            },
            vertices,
        })
    }
    fn face_id(&mut self, _: u32, _: &mut X87Stack) -> Result<u32, Infallible> {
        self.events.push([2, ID, 0]);
        Ok(ID)
    }
    fn axis_error(&mut self, axis: u32, _: &mut X87Stack) -> Result<(), Infallible> {
        self.events.push([3, axis, 0]);
        Ok(())
    }
}

fn run(scenario: u32) -> Vec<u8> {
    let mut host = Host::new(scenario);
    let points = [
        [0x3f00_0000, 0x3f00_0000],
        [0, 0],
        [0x3f80_0000, 0x3f80_0000],
        [0x4000_0000, 0x4000_0000],
        [0xbf80_0000, 0x3f00_0000],
        [0x4000_0000, 0],
        [0x3f00_0000, 0x3fc0_0000],
        [0x4080_0000, 0],
    ];
    let p = points[((scenario >> 5) & 7) as usize];
    let origin = [
        p[0],
        p[1],
        if bit(scenario, 9) {
            0xbf80_0000
        } else if bit(scenario, 18) {
            0x3f00_0000
        } else {
            0x4000_0000
        },
    ];
    let mut filter = [0; 8];
    filter[0] = 0xa;
    if bit(scenario, 21) {
        filter[1] = 2;
    }
    if bit(scenario, 22) {
        filter[2] = 1;
    }
    if bit(scenario, 12) {
        filter[6] = 1;
    }
    if bit(scenario, 13) {
        filter[5] = 0x600;
    }
    let mut words: [u32; 9] = std::array::from_fn(|i| 0xa000_0000 | i as u32);
    let mut prefix: [u32; 5] = words[..5].try_into().unwrap();
    let mut tail: [Option<u32>; 4] = std::array::from_fn(|i| Some(words[i + 5]));
    let mut stack = X87Stack {
        status: 0x0120,
        ..X87Stack::EMPTY
    };
    let mut errno = 0;
    let mode = host.mode;
    let eax = landscape_ray_14b20(
        &mut host,
        &mut stack,
        &mut errno,
        mode,
        &origin,
        &filter,
        &mut RayHit::new(&mut prefix, &mut tail),
    )
    .unwrap();
    words[..5].copy_from_slice(&prefix);
    for (i, value) in tail.into_iter().enumerate() {
        words[i + 5] = value.unwrap();
    }
    let mut reply = Vec::with_capacity(REPLY_SIZE);
    for word in [eax]
        .into_iter()
        .chain(words)
        .chain([u32::from(stack.status), u32::from(stack.tags)])
    {
        reply.extend(word.to_le_bytes());
    }
    reply.extend_from_slice(stack.st.as_flattened());
    reply.extend((host.events.len() as u32).to_le_bytes());
    assert!(host.events.len() <= 16);
    for event in host
        .events
        .iter()
        .copied()
        .chain(std::iter::repeat([0; 3]))
        .take(16)
    {
        for word in event {
            reply.extend(word.to_le_bytes());
        }
    }
    assert_eq!(reply.len(), REPLY_SIZE);
    reply
}

#[test]
fn static_dynamic_split_and_direction_paths() {
    for scene in [0, 1, 2, 3] {
        for direction in 0..4 {
            for position in 0..8 {
                for flags in 0..4 {
                    run(scene | (direction << 10) | (position << 5) | (flags << 12));
                }
            }
        }
    }
}

// GOG Terrain.dll AF87D1B2E728A0BE73C52BE3B44CC196AB46DA7799F25A15D40F8C9B0B425EAD.
#[test]
#[ignore = "requires the x86 Terrain.dll landscape height fixture and GOG installation"]
fn native_height_exhaustive() {
    use crate::oracle;
    use std::{path::PathBuf, process::Command};
    let exe = std::env::var_os("FPARKAN_TERRAIN_HEIGHT_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/terrain_landscape_height.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Terrain.dll")).arg("--stdio");
    let mut scenarios: Vec<_> = (0..1u32 << 16).collect();
    scenarios.extend((0..1u32 << 16).map(|s| (1 << 19) | s));
    for gate in 1..8 {
        for scenario in 0..256 {
            scenarios.push((gate << 20) | (1 << 19) | scenario);
        }
    }
    for axis in 0..3 {
        for direction in 0..4 {
            for position in 0..8 {
                for flags in 0..8 {
                    for scene in 0..32 {
                        scenarios.push(
                            (1 << 18)
                                | (axis << 16)
                                | (direction << 10)
                                | (position << 5)
                                | ((flags & 3) << 12)
                                | ((flags & 4) << 13)
                                | scene,
                        );
                    }
                }
            }
        }
    }
    let inputs: Vec<_> = scenarios
        .iter()
        .copied()
        .map(|scenario| {
            let mut packet = Vec::with_capacity(4 + REPLY_SIZE);
            packet.extend(scenario.to_le_bytes());
            packet.resize(4 + REPLY_SIZE, 0);
            packet
        })
        .collect();
    let original = oracle::standalone_results(command, 4, REPLY_SIZE, &inputs);
    for (scenario, (_, packet)) in scenarios.into_iter().zip(original.iter()) {
        let actual = run(scenario);
        let expected = &packet[4..];
        if let Some(i) = actual.iter().zip(expected).position(|(a, b)| a != b) {
            panic!(
                "Terrain landscape scenario {scenario:#06x}, reply byte {i}: Rust {:02x}, native {:02x}",
                actual[i], expected[i]
            );
        }
    }
}
