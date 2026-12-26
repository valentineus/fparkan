use super::{
    root_node_pivot_5df0, short, word, words, NodeSampleAuthor, NodeSampleKey, NodeSampleSource,
    PoseInterpolation, ROTATION_DECODE_SCALE,
};
use fparkan_x87::{
    control::pose::interpolation::{interpolate_owner_pose_15a50, PoseInterpolationState},
    X87Stack,
};

fn replay(control_chain: bool) {
    let source_path = std::env::var_os("FPARKAN_ANIMESH_PIVOT_LIVE_REPLAY")
        .expect("path to the live AniMesh pivot replay");
    let text = std::fs::read_to_string(source_path).unwrap();
    let mut cases = 0;
    for line in text
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
    {
        let mut columns = line.split('\t');
        let label = columns.next().unwrap();
        let pivot_packet = hex(columns.next().unwrap());
        let expected_pivot = observed::<8>(columns.next().unwrap());
        let control = observed::<74>(columns.next().unwrap());
        let expected_control = observed::<21>(columns.next().unwrap());
        assert!(columns.next().is_none());

        let pivot = words::<21>(&pivot_packet, 0);
        assert_eq!(pivot[0], 0, "{label}");
        assert_eq!(pivot[1], ROTATION_DECODE_SCALE, "{label}");
        assert_eq!(pivot[18], 0x007f, "{label}");
        assert_eq!(control[5], 0x007f, "{label}");
        let mut cursor = 84;
        let map = (0..pivot[5])
            .map(|_| {
                let word = short(&pivot_packet, cursor);
                cursor += 2;
                word
            })
            .collect::<Vec<_>>();
        let keys = (0..=pivot[3])
            .map(|_| {
                let key = NodeSampleKey {
                    position: words(&pivot_packet, cursor),
                    frame: word(&pivot_packet, cursor + 12),
                    rotation: std::array::from_fn(|i| {
                        short(&pivot_packet, cursor + 16 + i * 2) as i16
                    }),
                };
                cursor += 24;
                key
            })
            .collect::<Vec<_>>();
        assert_eq!(cursor, pivot_packet.len(), "{label}");
        let author = [NodeSampleAuthor {
            map_start: if pivot[2] == 0xffff { 0xffff } else { 0 },
            last_key: pivot[3] as u16,
        }];
        let source = NodeSampleSource {
            authors: &author,
            frame_map: &map,
            keys: &keys,
            frame_count: pivot[4],
        };
        let pose = PoseInterpolation {
            phase_words: [[pivot[10], pivot[11]], [pivot[12], pivot[13]]],
            alpha: pivot[14],
            weight: pivot[15],
            dirty: 0,
        };
        let query = |stack: &mut X87Stack, cell: &mut u32, csr: &mut u32| {
            root_node_pivot_5df0(
                source,
                0,
                pose,
                pivot[6] as u8,
                take(&pivot, 7),
                stack,
                cell,
                csr,
            )
            .unwrap()
        };

        cases += 1;
        if !control_chain {
            let mut pure_stack = empty_stack(pivot[19], pivot[20]);
            let (mut pure_cell, mut pure_csr) = (pivot[16], pivot[17]);
            let pure = query(&mut pure_stack, &mut pure_cell, &mut pure_csr);
            same(
                label,
                "5df0 exit",
                &observe(pure, pure_cell, pure_csr, &pure_stack),
                &expected_pivot,
            );

            continue;
        }

        let mut state = PoseInterpolationState {
            flags: control[0],
            relative: take(&control, 8),
            previous: take(&control, 12),
            current: take(&control, 16),
            prior: take(&control, 20),
            base: take(&control, 36),
            published: take(&control, 52),
            old_pivot: take(&control, 68),
            new_pivot: take(&control, 71),
        };
        let (mut ctl_cell, mut ctl_csr) = (control[3], control[4]);
        let mut ctl_stack = empty_stack(control[6], control[7]);
        let mut callbacks = 0;
        interpolate_owner_pose_15a50(
            &mut state,
            control[1],
            control[2],
            &mut ctl_stack,
            &mut ctl_csr,
            &mut ctl_cell,
            |out, stack, csr, cell| {
                callbacks += 1;
                same(
                    label,
                    "5df0 entry",
                    &[
                        *cell,
                        *csr,
                        0x007f,
                        u32::from(stack.status),
                        u32::from(stack.tags),
                    ],
                    &pivot[16..21],
                );
                *out = query(stack, cell, csr);
                same(
                    label,
                    "5df0 composed exit",
                    &observe(*out, *cell, *csr, stack),
                    &expected_pivot,
                );
                Ok::<(), std::convert::Infallible>(())
            },
        )
        .unwrap();
        assert_eq!(callbacks, 1, "{label}");
        same(
            label,
            "15a50 exit",
            &state.published,
            &expected_control[..16],
        );
        same(
            label,
            "15a50 exit FP",
            &observe([], ctl_cell, ctl_csr, &ctl_stack),
            &expected_control[16..],
        );
    }
    assert_ne!(cases, 0, "empty pivot replay");
}

fn empty_stack(status: u32, tags: u32) -> X87Stack {
    assert_eq!(tags, 0xffff);
    X87Stack {
        status: status as u16,
        tags: tags as u16,
        ..X87Stack::EMPTY
    }
}

fn observe<const N: usize>(values: [u32; N], cell: u32, csr: u32, stack: &X87Stack) -> Vec<u32> {
    values
        .into_iter()
        .chain([
            cell,
            csr,
            0x007f,
            u32::from(stack.status),
            u32::from(stack.tags),
        ])
        .collect()
}

fn same(label: &str, boundary: &str, actual: &[u32], expected: &[u32]) {
    assert_eq!(actual.len(), expected.len(), "{label} {boundary}");
    for (i, (actual, expected)) in actual.iter().zip(expected).enumerate() {
        assert_eq!(
            actual, expected,
            "{label} {boundary} word {i}: got {actual:08x}, want {expected:08x}"
        );
    }
}

fn take<const N: usize>(bits: &[u32], at: usize) -> [u32; N] {
    bits[at..at + N].try_into().unwrap()
}

fn hex(bits: &str) -> Vec<u8> {
    (0..bits.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&bits[index..index + 2], 16).unwrap())
        .collect()
}

fn observed<const N: usize>(column: &str) -> [u32; N] {
    let packet = hex(column);
    assert_eq!(packet.len(), N * 4);
    words(&packet, 0)
}

#[test]
#[ignore = "requires FPARKAN_ANIMESH_PIVOT_LIVE_REPLAY from the local CDB capture"]
fn pivot_matches_live_samples() {
    replay(false);
}

#[test]
#[ignore = "requires FPARKAN_ANIMESH_PIVOT_LIVE_REPLAY from the local CDB capture"]
fn pivot_matches_live_control_pose() {
    replay(true);
}
