use super::*;
use std::fmt::Write;

mod live;

const ONE: u32 = 0x3f80_0000;
const TWO: u32 = 0x4000_0000;
const THREE: u32 = 0x4040_0000;
const FOUR: u32 = 0x4080_0000;
const CORNERS: [[u32; 3]; 8] = [
    [0xbf80_0000, 0xc000_0000, 0xc040_0000],
    [0x4080_0000, 0xc000_0000, 0xc040_0000],
    [0x4080_0000, 0x40a0_0000, 0xc040_0000],
    [0xbf80_0000, 0x40a0_0000, 0xc040_0000],
    [0xbf80_0000, 0x40a0_0000, 0x40c0_0000],
    [0xbf80_0000, 0xc000_0000, 0x40c0_0000],
    [0x4080_0000, 0xc000_0000, 0x40c0_0000],
    [0x4080_0000, 0x40a0_0000, 0x40c0_0000],
];
const PARENT: [u32; 16] = [
    ONE,
    0,
    0,
    0x4120_0000,
    0,
    ONE,
    0,
    0x41a0_0000,
    0,
    0,
    ONE,
    0x41f0_0000,
    0,
    0,
    0,
    ONE,
];
const CHILD: [u32; 16] = [
    0,
    0xbf80_0000,
    0,
    0x447a_0000,
    ONE,
    0,
    0,
    0x447a_0000,
    0,
    0,
    ONE,
    0x447a_0000,
    0,
    0,
    0,
    ONE,
];

#[derive(Clone, Copy)]
struct Part {
    corners: [[u32; 3]; 8],
    sphere: [u32; 4],
    node: Option<u32>,
}

struct Fixture {
    case: u32,
    bounds: MeshBounds,
    parts: [Part; 2],
    part_count: u32,
    node_count: u32,
    scale: Option<[u32; 3]>,
    events: Vec<[u32; 8]>,
    phase: u32,
}

impl Fixture {
    fn new(case: u32) -> Self {
        let part = Part {
            corners: CORNERS,
            sphere: [ONE, TWO, THREE, FOUR],
            node: None,
        };
        let mut parts = [part; 2];
        parts[1].node = Some(1);
        if (8..=10).contains(&case) {
            let axis = usize::from(case == 9);
            let old_max = CORNERS[7][axis];
            for corner in &mut parts[0].corners {
                corner[axis] = if corner[axis] == old_max {
                    if case == 10 {
                        0x40c0_0000
                    } else {
                        0x4140_0000
                    }
                } else if case == 10 {
                    0xc040_0000
                } else {
                    0xc120_0000
                };
            }
        }
        if case == 13 || case == 14 {
            parts[0].sphere[3] = if case == 13 { 0 } else { 0xc000_0000 };
            parts[1].sphere[3] = if case == 13 { 0 } else { 0xc080_0000 };
        }
        if case == 18 {
            parts[0].corners[0][0] = 0x7f81_2345;
            parts[0].corners[7][0] = 0x8000_0000;
        }
        if case == 19 {
            parts[0].sphere[3] = 0x7fc1_2345;
        }
        if case == 21 {
            parts[0].node = Some(0);
            parts[1].node = None;
        }
        if case == 22 {
            parts[0].sphere[3] = 1;
            parts[1].sphere[3] = 0x8000_0001;
        }
        let two = (3..=6).contains(&case) || (case >= 11 && case != 20);
        let scale = match case {
            2 => Some([TWO, THREE, FOUR]),
            6 => Some([0x8000_0000, 0, 0]),
            11 => Some([0xc000_0000, 0xc040_0000, 0xc080_0000]),
            12 => Some([0x7fc1_2345, THREE, FOUR]),
            23 => Some([0x7f81_2345, THREE, FOUR]),
            _ => None,
        };
        let fill = 0xa5a5_a5a5;
        Self {
            case,
            bounds: MeshBounds {
                corners: [[fill; 3]; 8],
                filtered_corners: [[fill; 3]; 8],
                sphere: [fill; 4],
                filtered_sphere: [fill; 4],
                extents: [fill; 7],
                dirty: u8::from(case != 0),
            },
            parts,
            part_count: if case == 7 || case == 20 {
                0
            } else if two {
                2
            } else {
                1
            },
            node_count: if two { 2 } else { 0 },
            scale,
            events: Vec::new(),
            phase: 0,
        }
    }

    fn record(&mut self, kind: u32, a: u32, b: u32, c: u32, flags: [u32; 4]) {
        self.events
            .push([kind, a, b, c, flags[0], flags[1], flags[2], flags[3]]);
    }
}

impl MeshBoundsHost for Fixture {
    fn bounds(&self) -> &MeshBounds {
        &self.bounds
    }
    fn bounds_mut(&mut self) -> &mut MeshBounds {
        &mut self.bounds
    }
    fn scale(&self) -> Option<[u32; 3]> {
        self.scale
    }
    fn part_count(&self) -> u32 {
        self.part_count
    }
    fn part(&self, index: u32) -> Option<PartBounds<'_>> {
        let p = self.parts.get(index as usize)?;
        Some(PartBounds {
            corners: &p.corners,
            sphere: p.sphere,
            node: p.node,
        })
    }
    fn node_count(&self) -> u32 {
        self.node_count
    }
    fn node(&self, index: u32) -> Option<NodeBounds<'_>> {
        match index {
            0 => Some(NodeBounds {
                model: &PARENT,
                parent: None,
            }),
            1 => Some(NodeBounds {
                model: &CHILD,
                parent: Some(0),
            }),
            _ => None,
        }
    }
    fn node_flag_word(&self, index: u32) -> Option<u16> {
        (index < 2).then_some(u16::from(self.case == 5 && index == 1))
    }
    fn call(
        &mut self,
        call: BoundsCall<'_>,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<Option<u32>, MshError> {
        match call {
            BoundsCall::UpdatePose => {}
            BoundsCall::QueryIid17 => {
                self.record(1, 0x17, 0, 0, [0; 4]);
                if matches!(self.case, 4 | 5 | 6 | 11 | 12 | 17 | 20) {
                    return Ok(Some(42));
                }
            }
            BoundsCall::SupportSphere {
                provider,
                mode,
                output,
            } => {
                assert_eq!((provider, mode, *output), (42, 0, [0; 4]));
                self.record(2, mode, 0, 0, [0; 4]);
                if self.case == 5 {
                    self.bounds.sphere[0] = 0x42c8_0000;
                }
                if self.case == 17 {
                    self.part_count = 0;
                    self.bounds.dirty = 0;
                }
                *output = [0x41a0_0000, 0xc180_0000, 0x4120_0000, ONE];
            }
            BoundsCall::SceneState => {
                let state = 0x1200 + self.phase;
                self.phase += 1;
                self.record(3, state, 0, 0, [0; 4]);
                if self.case == 16 && state == 0x1200 {
                    self.bounds.filtered_sphere[0] = 0x4100_0000;
                    self.bounds.filtered_sphere[3] = THREE;
                }
                return Ok(Some(state));
            }
            BoundsCall::NodeSphere {
                state,
                node,
                selector,
                flags,
                output,
            } => {
                assert_eq!(*output, [0; 4]);
                self.record(4, state, node, selector, flags);
                *output = if node == 1 {
                    [0x40a0_0000, THREE, 0x4100_0000, FOUR]
                } else {
                    [ONE, TWO, THREE, TWO]
                };
                if self.case == 13 {
                    output[3] = 0;
                }
                if self.case == 14 {
                    output[3] = if node == 1 { 0xc080_0000 } else { 0xc000_0000 };
                }
            }
            BoundsCall::NodeCorners {
                state,
                node,
                selector,
                flags,
                output,
            } => {
                self.record(5, state, node, selector, flags);
                let (lo, hi) = if node == 1 {
                    (0xc040_0000, 0x40e0_0000)
                } else {
                    (0xc000_0000, FOUR)
                };
                let mut corners = [[0; 3]; 8];
                for (i, word) in corners.iter_mut().flatten().enumerate() {
                    *word = if i & 1 == 0 { lo } else { hi };
                }
                *output = Some(corners);
                if self.case == 15 && node == 0 {
                    self.node_count = 1;
                    self.bounds.filtered_sphere[0] = 0x4120_0000;
                    self.bounds.filtered_sphere[3] = TWO;
                }
            }
        }
        Ok(None)
    }
}

fn run(case: u32) -> String {
    let scenario = if case < 24 {
        case
    } else {
        [0, 1, 3, 4, 6, 9, 12, 15][(case - 24) as usize]
    };
    let live = if case < 24 { 0 } else { 1 + ((case - 24) % 3) };
    let mut fixture = Fixture::new(scenario);
    let mut stack = X87Stack::EMPTY;
    stack.status = (((8 - live) & 7) << 11) as u16;
    stack.tags = 0xffff >> (2 * live);
    for i in 0..live as usize {
        let significand = 0x8000_0000_0000_0000_u64 | ((i as u64) << 50);
        stack.st[i][..8].copy_from_slice(&significand.to_le_bytes());
        stack.st[i][8..].copy_from_slice(&(0x3fff_u16 + i as u16).to_le_bytes());
    }
    let mut cell = 0;
    let mut mxcsr = 0x1f80;
    let mut arithmetic = SceneArithmetic {
        stack: &mut stack,
        cell: &mut cell,
        mxcsr: &mut mxcsr,
    };
    mesh_bounds_9510(&mut fixture, &mut arithmetic).unwrap();
    let b = fixture.bounds;
    let mut line = format!(
        "{case} 007f {:04x} {:04x} {mxcsr:08x} {:02x} {}",
        stack.status,
        stack.tags,
        b.dirty,
        fixture.events.len()
    );
    for word in b
        .corners
        .iter()
        .flatten()
        .chain(b.filtered_corners.iter().flatten())
        .chain(&b.sphere)
        .chain(&b.filtered_sphere)
        .chain(&b.extents)
        .chain(fixture.events.iter().flatten())
    {
        write!(line, " {word:08x}").unwrap();
    }
    for byte in stack.st.iter().flatten() {
        write!(line, " {byte:02x}").unwrap();
    }
    line
}

#[test]
fn native_case_fingerprints() {
    // FNV-1a of each complete native line, including the callback sequence.
    let expected = [
        0xcb72_fe58_e606_e45f,
        0xab65_839d_65b6_a0a8,
        0x9dd3_c9ca_c3b6_fcf9,
        0xe92a_d44e_23ce_c7b0,
        0x916b_afc0_5e8a_cd7b,
        0xfa2a_0968_d325_bc37,
        0xed50_87ae_906e_90af,
        0x0eb9_e9c5_908a_30a9,
        0x3284_44dc_f79c_5a18,
        0x0c2e_02e2_67c7_5019,
        0x586f_5b28_edad_bf06,
        0x0849_de42_d893_70da,
        0xada7_68dc_6b50_4d21,
        0x4cc6_12d8_a5ad_f900,
        0xac2c_182b_59d5_9df3,
        0x163a_cca2_3b65_3f1a,
        0xb4bf_8d54_1232_1f39,
        0x3507_8834_ca67_0cbe,
        0xa367_f265_623f_56a7,
        0xb4b4_556d_79d4_9b7a,
        0x83f1_cf7f_359f_94db,
        0x79b0_fc8b_1970_528e,
        0xa7b6_c017_2a92_cbb4,
        0x217b_c94a_0600_56fb,
        0x27a1_7fe5_911b_d866,
        0x0811_e105_73ed_16b0,
        0x3619_1902_553b_b45a,
        0x9cdb_61a7_8023_5f3d,
        0x7ed5_62b1_4ebb_8521,
        0xcb7e_cec5_ec22_b124,
        0xc568_b034_7bd1_6da0,
        0x8366_b774_21ad_7ad4,
    ];
    for (case, expected) in expected.into_iter().enumerate() {
        let actual = run(case as u32)
            .bytes()
            .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
                (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
            });
        assert_eq!(actual, expected, "case {case}");
    }
}

#[test]
#[ignore = "requires the x86 AniMesh oracle and licensed GOG DLLs"]
fn live_native_prepass() {
    use std::path::{Path, PathBuf};
    use std::process::Command;
    let exe = std::env::var_os("FPARKAN_ANIMESH_MESH_BOUNDS_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/oracle/animesh-pose-20261226/bounds/mesh-prepass/animesh_mesh_bounds.exe"));
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let output = Command::new(exe)
        .arg(Path::new(&root).join("AniMesh.dll"))
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output.status);
    let native = String::from_utf8(output.stdout).unwrap();
    let lines: Vec<_> = native.lines().collect();
    assert_eq!(lines.len(), 32);
    let mut differences = Vec::new();
    for (case, expected) in lines.into_iter().enumerate() {
        let actual = run(case as u32);
        let actual: Vec<_> = actual.split_whitespace().collect();
        let expected: Vec<_> = expected.split_whitespace().collect();
        if actual.len() != expected.len() {
            differences.push(format!(
                "case {case}: length {} != {}",
                actual.len(),
                expected.len()
            ));
        }
        if let Some((word, (actual, expected))) = actual
            .into_iter()
            .zip(expected)
            .enumerate()
            .find(|(_, (actual, expected))| actual != expected)
        {
            differences.push(format!("case {case}, field {word}: {actual} != {expected}"));
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}
