use super::super::{mark_dirty_55280, query_matrix, query_object_4fe40, refresh_matrix_551c0};
use super::{set_matrix_54c70, Camera, MatrixEvent};
use crate::{ngi32::fast::matrix_product_1c540, X87Stack};

const PARENT: usize = 0x0c / 4;
const JOINT: usize = 0x10 / 4;
const DIRTY: usize = 0x120 / 4;
const LOCAL: std::ops::Range<usize> = 0x20 / 4..0x60 / 4;
const WORLD: std::ops::Range<usize> = 0x60 / 4..0xa0 / 4;

fn word(value: &str) -> u32 {
    u32::from_str_radix(value, 16).unwrap()
}

fn matrix(field: &str) -> [u32; 16] {
    field
        .split(',')
        .map(word)
        .collect::<Vec<_>>()
        .try_into()
        .unwrap()
}

fn compare(actual: &[u32], expected: &[u32], label: &str) {
    assert_eq!(actual.len(), expected.len(), "{label} size");
    if let Some((index, (actual, expected))) = actual
        .iter()
        .zip(expected)
        .enumerate()
        .find(|(_, (a, b))| a != b)
    {
        panic!("{label} word {index}: {actual:08x} != {expected:08x}");
    }
}

struct Written {
    epoch: usize,
    tid: u32,
    receiver: u32,
    camera: Camera,
}

#[test]
#[ignore = "requires FPARKAN_TERRAIN_CAMERA_REPLAY prepared by tools/oracle/terrain_camera_live.py"]
fn live_54c70_writes_and_551c0_composes() {
    let path =
        std::env::var_os("FPARKAN_TERRAIN_CAMERA_REPLAY").expect("path to Terrain replay TSV");
    let input = std::fs::read_to_string(path).unwrap();
    let mut rows = input.lines();
    let header: Vec<_> = rows.next().unwrap().split('\t').collect();
    let mut writes: Vec<Written> = Vec::new();
    let mut composed = 0;
    for (line, row) in rows.enumerate() {
        let columns: Vec<_> = row.split('\t').collect();
        assert_eq!(columns.len(), header.len(), "TSV line {}", line + 2);
        let get = |name| columns[header.iter().position(|&column| column == name).unwrap()];
        let seq = get("seq").parse::<usize>().unwrap();
        let write_seq = get("write_seq").parse::<usize>().unwrap();
        let epoch = get("epoch").parse::<usize>().unwrap();
        let tid = word(get("tid"));
        let receiver = word(get("receiver"));
        let parent = word(get("parent"));
        let label = format!("{} {seq}, receiver {receiver:08x}", get("kind"));

        match get("kind") {
            "write" => {
                assert_eq!(seq, writes.len(), "{label}");
                assert_eq!(seq, write_seq, "{label}");
                match word(get("mode")) {
                    0x100 => assert_eq!(word(get("control_return_rva")), 0x23899, "{label}"),
                    0x200 => assert_eq!(word(get("control_return_rva")), 0x2387c, "{label}"),
                    mode => panic!("{label} invalid Control mode {mode:08x}"),
                }
                let mut camera = [0; 0x1a4 / 4];
                camera[PARENT] = parent;
                camera[JOINT] = word(get("joint"));
                camera[DIRTY] = word(get("dirty_before"));
                camera[LOCAL].copy_from_slice(&matrix(get("local_before")));
                camera[WORLD].copy_from_slice(&matrix(get("world_before")));
                let request = matrix(get("request"));
                let mut guard = word(get("guard_before"));
                let eax = set_matrix_54c70(
                    &mut camera,
                    receiver,
                    0,
                    &request,
                    &mut guard,
                    |cam, _, event| {
                        match event {
                            MatrixEvent::QueryIid6 { receiver: this } if this == receiver => {
                                let mut object = 0;
                                query_object_4fe40(
                                    cam,
                                    this,
                                    6,
                                    &mut object,
                                    |_, _, _| unreachable!(),
                                );
                                Ok(object)
                            }
                            MatrixEvent::InvalidateSelf { receiver: this } if this == receiver => {
                                // Replay the local dirty store with an empty fixture child table.
                                // This capture does not contain the virtual child calls.
                                Ok(mark_dirty_55280(cam, |_, _| unreachable!()))
                            }
                            _ => panic!("{label} unexpected fixture event {event:?}"),
                        }
                    },
                )
                .unwrap_or_else(|error| panic!("{label}: {error}"));
                assert_eq!(eax, word(get("eax")), "{label} EAX");
                assert_eq!(guard, word(get("guard_after")), "{label} guard");
                assert_eq!(camera[DIRTY], word(get("dirty_after")), "{label} dirty");
                compare(
                    &camera[LOCAL],
                    &matrix(get("local_after")),
                    &format!("{label} local"),
                );
                compare(
                    &camera[WORLD],
                    &matrix(get("world_after")),
                    &format!("{label} world"),
                );
                writes.push(Written {
                    epoch,
                    tid,
                    receiver,
                    camera,
                });
            }
            "compose" => {
                assert_eq!(seq, composed, "{label}");
                let latest = writes.iter().rposition(|write| {
                    (write.epoch, write.tid, write.receiver) == (epoch, tid, receiver)
                });
                assert_eq!(latest, Some(write_seq), "{label} associated write");
                let prior = writes
                    .iter()
                    .rev()
                    .take_while(|write| write.epoch == epoch)
                    .count();
                assert_eq!(
                    prior,
                    get("prior_writes").parse::<usize>().unwrap(),
                    "{label} write count"
                );
                let written = &writes[write_seq];
                let mut camera = written.camera;
                assert_eq!(camera[PARENT], parent, "{label} parent");
                compare(
                    &camera[LOCAL],
                    &matrix(get("resolved_local")),
                    &format!("{label} local input"),
                );
                let parent_words = matrix(get("parent_matrix"));
                let local_ptr = word(get("local_ptr"));
                let parent_ptr = word(get("parent_matrix_ptr"));
                assert_eq!(local_ptr, receiver + 0x1c, "{label}");
                assert_eq!(parent_ptr, parent + 0x778, "{label}");
                let world_ptr = receiver + 0x5c;
                let mut order = 0;
                refresh_matrix_551c0(
                    &mut camera,
                    receiver - 4,
                    &mut order,
                    |step, camera, this, selector| {
                        let want = match *step {
                            0 => {
                                assert_eq!((this, selector), (receiver, 0), "{label}");
                                receiver - 4 + query_matrix(camera, selector)?
                            }
                            1 => {
                                assert_eq!((this, selector), (parent, 2), "{label}");
                                parent_ptr
                            }
                            _ => panic!("{label} unexpected matrix query"),
                        };
                        *step += 1;
                        Ok(want)
                    },
                    |step, camera, out, a, b| {
                        assert_eq!(*step, 2, "{label}");
                        assert_eq!((out, a, b), (world_ptr, parent_ptr, local_ptr), "{label}");
                        // Preserve low address bits because the native dispatch tests alignment.
                        let out = out & 0xf;
                        let a = 0x50 | (a & 0xf);
                        let b = 0xa0 | (b & 0xf);
                        let mut memory = [0xa5; 0xf0];
                        for (base, input) in [(a, parent_words.as_slice()), (b, &camera[LOCAL])] {
                            for (index, value) in input.iter().enumerate() {
                                let address = base as usize + 4 * index;
                                memory[address..address + 4].copy_from_slice(&value.to_le_bytes());
                            }
                        }
                        // MXCSR and x87 entry state are fixture inputs. The capture supplies
                        // the matrices and pointers at the call, plus the observed product.
                        let mut stack = X87Stack::EMPTY;
                        let mut mxcsr = 0x1f80;
                        matrix_product_1c540(&mut memory, out, a, b, &mut mxcsr, &mut stack);
                        for (index, value) in camera[WORLD].iter_mut().enumerate() {
                            let address = out as usize + 4 * index;
                            *value = u32::from_le_bytes(
                                memory[address..address + 4].try_into().unwrap(),
                            );
                        }
                        *step += 1;
                        Ok(())
                    },
                )
                .unwrap_or_else(|error| panic!("{label}: {error}"));
                assert_eq!(order, 3, "{label} transform call count");
                compare(
                    &camera[WORLD],
                    &matrix(get("resolved_world")),
                    &format!("{label} world"),
                );
                composed += 1;
            }
            kind => panic!("{label} unknown record type {kind}"),
        }
    }
    assert!(
        !writes.is_empty() && composed > 0,
        "capture lacks a write or a composition"
    );
    eprintln!(
        "matched {} real Terrain writes and {composed} products",
        writes.len()
    );
}
