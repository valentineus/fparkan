use super::super::*;
use crate::animesh::scene::geometry::{mesh_corners_f760, mesh_sphere_f3b0};

mod geometry;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FloatingState {
    status: u16,
    tags: u16,
    mxcsr: u32,
}

impl FloatingState {
    fn capture(line: &str) -> Self {
        assert_eq!(hex(line, "cw"), 0x007f);
        let tags = hex(line, "tw").try_into().unwrap();
        assert_eq!(
            tags, 0xffff,
            "recorded callbacks must leave no live x87 values"
        );
        Self {
            status: hex(line, "sw").try_into().unwrap(),
            tags,
            mxcsr: hex(line, "mxcsr"),
        }
    }

    fn current(arithmetic: &SceneArithmetic<'_>) -> Self {
        Self {
            status: arithmetic.stack.status,
            tags: arithmetic.stack.tags,
            mxcsr: *arithmetic.mxcsr,
        }
    }

    fn restore(self, arithmetic: &mut SceneArithmetic<'_>) {
        arithmetic.stack.status = self.status;
        arithmetic.stack.tags = self.tags;
        *arithmetic.mxcsr = self.mxcsr;
    }
}

struct Part {
    corners: [[u32; 3]; 8],
    sphere: [u32; 4],
    node: Option<u32>,
    component: u32,
}

struct Node {
    model: [u32; 16],
    parent: Option<u32>,
    flags: u16,
    address: u32,
    component: u32,
    authored: u32,
}

#[derive(Debug)]
enum RecordedCall {
    Query(FloatingState),
    Sphere {
        node: u32,
        state: u32,
        words: [u32; 4],
        fp: FloatingState,
    },
    Corners {
        node: u32,
        state: u32,
        words: [[u32; 3]; 8],
        fp: FloatingState,
    },
}

struct Replay {
    bounds: MeshBounds,
    scale: Option<[u32; 3]>,
    parts: Vec<Part>,
    nodes: Vec<Node>,
    callbacks: std::vec::IntoIter<RecordedCall>,
    scene_state_ready: bool,
    pose_seen: bool,
    geometry: Option<geometry::LiveGeometry>,
}

impl MeshBoundsHost for Replay {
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
        self.parts.len().try_into().unwrap()
    }

    fn part(&self, index: u32) -> Option<PartBounds<'_>> {
        let part = self.parts.get(index as usize)?;
        Some(PartBounds {
            corners: &part.corners,
            sphere: part.sphere,
            node: part.node,
        })
    }

    fn node_count(&self) -> u32 {
        self.nodes.len().try_into().unwrap()
    }

    fn node(&self, index: u32) -> Option<NodeBounds<'_>> {
        let node = self.nodes.get(index as usize)?;
        Some(NodeBounds {
            model: &node.model,
            parent: node.parent,
        })
    }

    fn node_flag_word(&self, index: u32) -> Option<u16> {
        Some(self.nodes.get(index as usize)?.flags)
    }

    fn call(
        &mut self,
        call: BoundsCall<'_>,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<Option<u32>, MshError> {
        match call {
            BoundsCall::UpdatePose => {
                assert!(!self.pose_seen);
                // The saved entry is 951e, immediately after the original 8b30.
                if let Some(geometry) = &self.geometry {
                    geometry.check_clean_pose();
                }
                self.pose_seen = true;
            }
            BoundsCall::QueryIid17 => {
                assert!(self.pose_seen && !self.scene_state_ready);
                let Some(RecordedCall::Query(fp)) = self.callbacks.next() else {
                    panic!("expected the captured query for IID17");
                };
                assert_eq!(FloatingState::current(arithmetic), fp, "at IID17");
            }
            BoundsCall::SceneState => {
                assert!(!self.scene_state_ready);
                let state = match self.callbacks.as_slice().first() {
                    Some(
                        RecordedCall::Sphere { state, .. } | RecordedCall::Corners { state, .. },
                    ) => *state,
                    other => panic!("missing node request after scene state: {other:?}"),
                };
                self.scene_state_ready = true;
                if self.geometry.is_some() {
                    assert_eq!(state, 0, "AutoDemo scene-state getter");
                    return Ok(Some(0));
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
                assert!(std::mem::take(&mut self.scene_state_ready));
                let Some(RecordedCall::Sphere {
                    state: expected_state,
                    node: expected_node,
                    words,
                    fp,
                }) = self.callbacks.next()
                else {
                    panic!("expected node sphere for {node}")
                };
                assert_eq!(
                    (state, node, selector, flags),
                    (expected_state, expected_node, 0, FLAGS)
                );
                assert_eq!(*output, [0; 4]);
                if let Some(geometry) = &mut self.geometry {
                    let mut host = geometry.host(&self.nodes, self.scale);
                    mesh_sphere_f3b0(
                        &mut host,
                        [state, node],
                        selector,
                        flags,
                        output,
                        arithmetic,
                    )?;
                    assert_eq!(*output, words, "0xf3b0 node {node}");
                    assert_eq!(FloatingState::current(arithmetic), fp, "0xf3b0 node {node}");
                } else {
                    *output = words;
                    fp.restore(arithmetic);
                }
            }
            BoundsCall::NodeCorners {
                state,
                node,
                selector,
                flags,
                output,
            } => {
                assert!(std::mem::take(&mut self.scene_state_ready));
                let Some(RecordedCall::Corners {
                    state: expected_state,
                    node: expected_node,
                    words,
                    fp,
                }) = self.callbacks.next()
                else {
                    panic!("expected node corners for {node}")
                };
                assert_eq!(
                    (state, node, selector, flags),
                    (expected_state, expected_node, 0, FLAGS)
                );
                assert!(output.is_none());
                if let Some(geometry) = &mut self.geometry {
                    let mut host = geometry.host(&self.nodes, self.scale);
                    let mut computed = [[0; 3]; 8];
                    mesh_corners_f760(
                        &mut host,
                        [state, node],
                        selector,
                        flags,
                        &mut computed,
                        arithmetic,
                    )?;
                    assert_eq!(computed, words, "0xf760 node {node}");
                    assert_eq!(FloatingState::current(arithmetic), fp, "0xf760 node {node}");
                    *output = Some(computed);
                } else {
                    *output = Some(words);
                    fp.restore(arithmetic);
                }
            }
            BoundsCall::SupportSphere { .. } => panic!("the live IID17 query returned zero"),
        }
        Ok(None)
    }
}

fn field<'a>(line: &'a str, key: &str) -> &'a str {
    line.split_whitespace()
        .filter_map(|word| word.split_once('='))
        .find_map(|(actual, value)| (actual == key).then_some(value))
        .unwrap_or_else(|| panic!("missing {key} in {line}"))
}

fn hex(line: &str, key: &str) -> u32 {
    u32::from_str_radix(field(line, key), 16).unwrap()
}

fn decimal(line: &str, key: &str) -> u32 {
    field(line, key).parse().unwrap()
}

fn dump<const N: usize>(lines: &[&str], address: u32) -> [u32; N] {
    let mut output = [0; N];
    for (row, chunk) in output.chunks_mut(4).enumerate() {
        let mut words = lines[row].split_whitespace();
        assert_eq!(
            u32::from_str_radix(words.next().unwrap(), 16).unwrap(),
            address + row as u32 * 16
        );
        for word in chunk {
            *word = u32::from_str_radix(words.next().unwrap(), 16).unwrap();
        }
        assert_eq!(words.next(), None, "extra data in {}", lines[row]);
    }
    output
}

fn groups<const N: usize>(words: &[u32]) -> [[u32; 3]; N] {
    assert_eq!(words.len(), N * 3);
    std::array::from_fn(|i| words[3 * i..3 * i + 3].try_into().unwrap())
}

fn bounds_from_dump(lines: &[&str], mesh: u32, dirty_row: usize) -> MeshBounds {
    let words = dump::<63>(lines, mesh + 0x54);
    let dirty = flags_from_dump(lines[dirty_row], mesh)[6];
    MeshBounds {
        corners: groups(&words[..24]),
        filtered_corners: groups(&words[24..48]),
        sphere: words[48..52].try_into().unwrap(),
        filtered_sphere: words[52..56].try_into().unwrap(),
        extents: words[56..].try_into().unwrap(),
        dirty,
    }
}

fn flags_from_dump(line: &str, mesh: u32) -> [u8; 7] {
    let mut byte_dump = line.split_whitespace();
    assert_eq!(
        u32::from_str_radix(byte_dump.next().unwrap(), 16).unwrap(),
        mesh + 0x1fc
    );
    std::array::from_fn(|_| u8::from_str_radix(byte_dump.next().unwrap(), 16).unwrap())
}

fn one_record(lines: &[&str], prefix: &str) -> usize {
    let mut matches = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.starts_with(prefix));
    let (i, _) = matches.next().unwrap_or_else(|| panic!("missing {prefix}"));
    assert!(matches.next().is_none(), "duplicate {prefix}");
    i
}

fn option_ordinal(word: u32) -> Option<u32> {
    (word != u32::MAX).then_some(word)
}

#[test]
#[ignore = "requires the local AutoDemo BOUNDS_IN/BOUNDS_OUT trace"]
fn autodemo_33_node_prepass_matches_live() {
    replay_prepass(false);
}

fn replay_prepass(compute_geometry: bool) {
    let path = replay_path("FPARKAN_ANIMESH_BOUNDS_LIVE_REPLAY");
    let bytes = std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<_> = text.lines().collect();
    let start = one_record(&lines, "BOUNDS_IN ");
    let end = one_record(&lines, "BOUNDS_OUT ");
    assert!(start < end);
    let source = lines[start];
    let target = lines[end];
    let mesh = hex(source, "mesh");
    assert_eq!(
        (hex(target, "mesh"), hex(target, "tid")),
        (mesh, hex(source, "tid"))
    );
    assert_eq!(
        (decimal(source, "parts"), decimal(source, "nodes")),
        (6, 33)
    );
    assert_eq!(
        (
            decimal(target, "q"),
            decimal(target, "first"),
            decimal(target, "corners"),
            decimal(target, "second")
        ),
        (1, 33, 33, 33)
    );

    let state = one_record(&lines, "BOUNDS_IN_STATE");
    assert!(start < state && state < end);
    let initial = bounds_from_dump(&lines[state + 1..], mesh, 21);
    let expected = bounds_from_dump(&lines[end + 1..], mesh, 16);
    assert_ne!(initial.dirty, 0);
    assert_eq!(expected.dirty, 0);
    let scale_bits = dump::<20>(&lines[state + 17..], mesh + 0x154);
    let scale = (scale_bits[0] as u8 != 0).then(|| scale_bits[1..4].try_into().unwrap());

    let mut completed = [0; 3];
    let mut parts = Vec::new();
    let mut nodes = Vec::new();
    let mut callbacks = Vec::new();
    for (i, &line) in lines.iter().enumerate().take(end).skip(state + 1) {
        if line.starts_with("BOUNDS_PART ") {
            assert_eq!(decimal(line, "ordinal") as usize, parts.len());
            let words = dump::<30>(&lines[i + 1..], hex(line, "addr"));
            parts.push(Part {
                corners: groups(&words[..24]),
                sphere: words[24..28].try_into().unwrap(),
                node: option_ordinal(words[28]),
                component: words[29],
            });
        } else if line.starts_with("BOUNDS_NODE ") {
            assert_eq!(decimal(line, "ordinal") as usize, nodes.len());
            nodes.push(Node {
                model: dump::<16>(&lines[i + 1..], hex(line, "addr") + 0x60),
                parent: option_ordinal(hex(line, "parent")),
                flags: hex(line, "header_flags").try_into().unwrap(),
                address: hex(line, "addr"),
                component: decimal(line, "component"),
                authored: decimal(line, "authored"),
            });
        } else if line.starts_with("BOUNDS_QI ") {
            assert!(callbacks.is_empty());
            assert_eq!(hex(line, "mesh"), mesh);
            assert_eq!(hex(line, "eax"), 0);
            callbacks.push(RecordedCall::Query(FloatingState::capture(line)));
        } else if line.starts_with("BOUNDS_CORNERS ") {
            let node = decimal(line, "node");
            assert_eq!(
                (node, completed[0], completed[2]),
                (completed[1], completed[1] + 1, 0)
            );
            completed[1] += 1;
            callbacks.push(RecordedCall::Corners {
                node,
                state: hex(line, "state"),
                words: groups(&dump::<24>(&lines[i + 1..], hex(line, "out"))),
                fp: FloatingState::capture(line),
            });
        } else if line.starts_with("BOUNDS_SPHERE_FIRST ")
            || line.starts_with("BOUNDS_SPHERE_SECOND ")
        {
            let pass = if line.starts_with("BOUNDS_SPHERE_FIRST ") {
                assert_eq!(completed[0], completed[1]);
                assert_eq!(completed[2], 0);
                0
            } else {
                assert_eq!((completed[0], completed[1]), (33, 33));
                2
            };
            let node = decimal(line, "node");
            assert_eq!(node, completed[pass]);
            completed[pass] += 1;
            callbacks.push(RecordedCall::Sphere {
                node,
                state: hex(line, "state"),
                words: dump(&lines[i + 1..], hex(line, "out")),
                fp: FloatingState::capture(line),
            });
        } else {
            assert!(
                !line.starts_with("BOUNDS_SUPPORT"),
                "unexpected IID17 provider"
            );
        }
    }
    assert_eq!(completed, [33; 3]);
    assert_eq!((parts.len(), nodes.len(), callbacks.len()), (6, 33, 100));

    let geometry = compute_geometry.then(|| {
        let flags = flags_from_dump(lines[state + 22], mesh);
        geometry::LiveGeometry::load(&nodes, &mut parts, &scale_bits, flags)
    });
    let mut host = Replay {
        bounds: initial,
        scale,
        parts,
        nodes,
        callbacks: callbacks.into_iter(),
        scene_state_ready: false,
        pose_seen: false,
        geometry,
    };
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0;
    let mut cell = 0;
    let mut arithmetic = SceneArithmetic {
        stack: &mut stack,
        mxcsr: &mut mxcsr,
        cell: &mut cell,
    };
    FloatingState::capture(source).restore(&mut arithmetic);
    mesh_bounds_9510(&mut host, &mut arithmetic).unwrap();
    assert!(host.pose_seen && !host.scene_state_ready && host.callbacks.as_slice().is_empty());
    assert_eq!(host.bounds, expected);
    assert_eq!(
        FloatingState::current(&arithmetic),
        FloatingState::capture(target)
    );
}

fn replay_path(variable: &str) -> std::path::PathBuf {
    let path = std::env::var_os(variable).unwrap_or_else(|| panic!("set {variable}"));
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}
