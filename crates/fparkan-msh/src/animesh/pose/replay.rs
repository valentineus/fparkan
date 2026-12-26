use super::matrix::{node_matrix_5320, NodeMatrixTable};
use super::{set_node_sample_5630, NodePosePhase, PoseInterpolation, PoseNodeCache};
use fparkan_x87::X87Stack;

#[test]
#[ignore = "set FPARKAN_ANIMESH_NODE_REPLAY to the TSV from tools/oracle/animesh_node_live.py"]
fn live_node_matrices_and_phase_writes() {
    let path = std::env::var_os("FPARKAN_ANIMESH_NODE_REPLAY").unwrap();
    let replay = std::fs::read_to_string(path).unwrap();
    let (mut getters, mut setters, mut changed) = (0, 0, 0);
    for line in replay.lines().filter(|line| !line.starts_with('#')) {
        let (kind, raw) = line.split_once('\t').unwrap();
        let values: Vec<_> = raw
            .split('\t')
            .map(|word| u32::from_str_radix(word, 16).unwrap())
            .collect();
        match (kind, values.as_slice()) {
            ("G", &[seq, stage, _, node, before, count, after, after_count, out, eax]) => {
                assert_eq!((seq, stage), (getters / 2, 1 + (getters % 2) * 2));
                let mut table = NodeMatrixTable {
                    base: before,
                    count,
                };
                let mut pointer = 0;
                let returned = node_matrix_5320(&mut table, node, 0, &mut pointer, |table| {
                    // The capture supplies the state after the actual 0x8b30 call.
                    table.base = after;
                    table.count = after_count;
                    Ok(())
                })
                .unwrap();
                assert_eq!((returned, pointer), (eax, out), "{seq}/{stage} node {node}");
                getters += 1;
            }
            (
                "S",
                &[seq, _, node, a, b, c, d, valid, alpha, weight, metric, next, next_weight, dirty, sw, observed_alpha, observed_weight],
            ) => {
                // This call only accesses the named node and the mesh dirty byte.
                let phase = NodePosePhase {
                    phase_words: [[a, b], [c, d]],
                    alpha,
                    weight,
                    metric_128: metric,
                };
                let mut phases = vec![phase; node as usize + 1];
                let mut caches = vec![
                    PoseNodeCache {
                        flags: 0,
                        valid: valid.try_into().unwrap()
                    };
                    phases.len()
                ];
                let mut pose = PoseInterpolation {
                    phase_words: [[0; 2]; 2],
                    alpha: 0,
                    weight: 0,
                    dirty: dirty.try_into().unwrap(),
                };
                let mut stack = X87Stack {
                    status: sw.try_into().unwrap(),
                    ..X87Stack::EMPTY
                };
                set_node_sample_5630(
                    &mut pose,
                    &mut caches,
                    &mut phases,
                    &mut stack,
                    node,
                    next,
                    next_weight,
                )
                .unwrap();
                let phase = phases[node as usize];
                assert_eq!(
                    (phase.alpha, phase.weight),
                    (observed_alpha, observed_weight),
                    "{seq} node {node}"
                );
                changed += u32::from((alpha, weight) != (observed_alpha, observed_weight));
                setters += 1;
            }
            _ => panic!("invalid AniMesh replay row {line}"),
        }
    }
    assert!(getters > 0 && getters % 2 == 0 && setters > changed && changed > 0);
    eprintln!("matched {getters} AniMesh getters and {setters} phase setters ({changed} changed)");
}
