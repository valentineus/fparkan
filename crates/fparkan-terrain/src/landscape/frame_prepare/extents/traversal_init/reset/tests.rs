use super::*;
use crate::landscape::frame_prepare::extents::selection::SelectionPrepared;
use crate::landscape::frame_prepare::extents::traversal_init::{initialize_116ea, ResetCall};

const IMAGE: u32 = 0x1000_0000;
const FRAME: u32 = 0x4200_0000;
const OWNER: u32 = IMAGE + 0x718f8;
const NIL_SLOT: u32 = IMAGE + 0x71a78;
const NIL: u32 = 0x3000_0000;
const HEADER: u32 = 0x3100_0000;
const ROOT: u32 = 0x3200_0000;
const LEFT: u32 = 0x3300_0000;
const RIGHT: u32 = 0x3400_0000;

#[derive(Debug, PartialEq, Eq)]
enum Event {
    Destroy(u32, u32, u32),
    Delete(u32, u32),
}

#[derive(Default)]
struct Host {
    events: Vec<Event>,
    replace_nil_after: Option<(u32, u32)>,
    reject_destroy: bool,
    reject_delete: bool,
}

impl Host {
    // Test implementation of the +15fa0 boundary, using the same heap.
    fn destroy(
        &mut self,
        heap: &mut Heap,
        owner: u32,
        mut node: u32,
        site: u32,
    ) -> Result<(), LightError> {
        self.events.push(Event::Destroy(owner, node, site));
        if self.reject_destroy {
            return Err(LightError::MissingBinding {
                rva: site,
                receiver: owner,
                slot: 0x15fa0,
            });
        }
        let mut nil = heap.word(NIL_SLOT, 0x15fa0);
        while node != nil {
            let right = heap.word(node + 8, 0x15fb4);
            self.destroy(heap, owner, right, 0x15fba)?;
            let next = heap.word(node, 0x15fbf);
            self.release(heap, node, 0x15fc2)?;
            nil = heap.word(NIL_SLOT, 0x15fc7);
            node = next;
        }
        Ok(())
    }
}

impl TraversalHost for Host {
    fn allocate(&mut self, _: &mut Heap, _: u32, _: u32) -> Result<u32, LightError> {
        panic!("unexpected allocation")
    }
    fn register_exit(&mut self, _: &mut Heap, _: u32, _: u32) -> Result<u32, LightError> {
        panic!("unexpected registration")
    }
    fn destroy_subtree(
        &mut self,
        heap: &mut Heap,
        owner: u32,
        root: u32,
        site: u32,
    ) -> Result<(), LightError> {
        self.destroy(heap, owner, root, site)
    }
    fn release(&mut self, heap: &mut Heap, node: u32, site: u32) -> Result<(), LightError> {
        self.events.push(Event::Delete(node, site));
        if self.reject_delete {
            return Err(LightError::MissingBinding {
                rva: site,
                receiver: node,
                slot: 0x579c0,
            });
        }
        assert!(heap.blocks.remove(&node).is_some());
        if let Some((after, nil)) = self.replace_nil_after {
            if node == after {
                heap.blocks.get_mut(&NIL_SLOT).unwrap()[0] = nil;
            }
        }
        Ok(())
    }
}

fn fixture() -> (Heap, [u32; 0x6a4 / 4], [u32; 4]) {
    let mut heap = Heap::default();
    heap.blocks
        .insert(OWNER, vec![0x1122_3344, HEADER, 0x5555_5555, 3, 1]);
    heap.blocks.insert(NIL_SLOT, vec![NIL, 7]);
    heap.blocks
        .insert(HEADER, vec![LEFT, ROOT, RIGHT, 0xaaaa_aaaa, 0, 0]);
    heap.blocks.insert(ROOT, vec![LEFT, HEADER, RIGHT, 1, 1, 0]);
    heap.blocks.insert(LEFT, vec![NIL, ROOT, NIL, 2, 2, 0]);
    heap.blocks.insert(RIGHT, vec![NIL, ROOT, NIL, 3, 3, 0]);
    (
        heap,
        [0xcccc_cccc; 0x6a4 / 4],
        [0, FRAME + 0x3c, LEFT, HEADER],
    )
}

#[test]
fn initialized_empty_owner_returns_header_to_the_live_frame() {
    let (mut heap, mut frame, mut arguments) = fixture();
    heap.blocks.get_mut(&OWNER).unwrap()[3] = 0;
    heap.blocks.get_mut(&HEADER).unwrap()[0] = HEADER;
    let selection = SelectionPrepared {
        eax: 0,
        ebx: 4,
        ecx: 0,
        edx: 0,
        esi: 0,
        edi: 0,
    };
    let mut host = Host::default();
    let call = initialize_116ea(
        &mut heap,
        FRAME,
        &mut frame,
        &mut arguments,
        IMAGE,
        selection,
        &mut host,
    )
    .unwrap();
    assert_eq!(
        call,
        ResetCall {
            receiver: OWNER,
            output: FRAME + 0x3c,
            begin: HEADER,
            end: HEADER
        }
    );
    let before = heap.clone();
    let eax = reset_158e0(
        &mut heap,
        FRAME,
        &mut frame,
        &mut arguments,
        IMAGE,
        call.receiver,
        &mut host,
    )
    .unwrap();
    assert_eq!(eax, FRAME + 0x3c);
    assert_eq!(frame[0x3c / 4], HEADER);
    assert_eq!(arguments, [IMAGE + 0x11737, FRAME + 0x3c, HEADER, HEADER]);
    assert_eq!(heap, before);
    assert!(host.events.is_empty());
}

#[test]
fn complete_tree_clears_right_subtrees_then_the_left_spine() {
    let (mut heap, mut frame, mut arguments) = fixture();
    let mut host = Host::default();
    let eax = reset_158e0(
        &mut heap,
        FRAME,
        &mut frame,
        &mut arguments,
        IMAGE,
        OWNER,
        &mut host,
    )
    .unwrap();
    assert_eq!(eax, FRAME + 0x3c);
    assert_eq!(
        host.events,
        [
            Event::Destroy(OWNER, RIGHT, 0x15913),
            Event::Destroy(OWNER, NIL, 0x15fba),
            Event::Delete(RIGHT, 0x15fc2),
            Event::Delete(ROOT, 0x1591b),
            Event::Destroy(OWNER, NIL, 0x15913),
            Event::Delete(LEFT, 0x1591b),
        ]
    );
    assert_eq!(
        heap.blocks[&HEADER],
        [HEADER, NIL, HEADER, 0xaaaa_aaaa, 0, 0]
    );
    assert_eq!(
        heap.blocks[&OWNER],
        [0x1122_3344, HEADER, 0x5555_5555, 0, 1]
    );
    assert_eq!(heap.blocks[&NIL_SLOT], [NIL, 7]);
    for node in [ROOT, LEFT, RIGHT] {
        assert!(!heap.blocks.contains_key(&node));
    }
    assert_eq!(frame[0x3c / 4], HEADER);
}

#[test]
fn nil_is_reloaded_after_the_delete() {
    let (mut heap, mut frame, mut arguments) = fixture();
    let new_nil = 0x3500_0000;
    heap.blocks.get_mut(&ROOT).unwrap()[0] = new_nil;
    heap.blocks.get_mut(&ROOT).unwrap()[2] = NIL;
    arguments[2] = LEFT;
    let mut host = Host {
        replace_nil_after: Some((ROOT, new_nil)),
        ..Host::default()
    };
    reset_158e0(
        &mut heap,
        FRAME,
        &mut frame,
        &mut arguments,
        IMAGE,
        OWNER,
        &mut host,
    )
    .unwrap();
    assert_eq!(
        host.events,
        [
            Event::Destroy(OWNER, NIL, 0x15913),
            Event::Delete(ROOT, 0x1591b)
        ]
    );
    assert_eq!(
        heap.blocks[&HEADER],
        [HEADER, new_nil, HEADER, 0xaaaa_aaaa, 0, 0]
    );
    assert_eq!(frame[0x3c / 4], HEADER);
    assert!(heap.blocks.contains_key(&LEFT));
}

#[test]
fn unbound_dependencies_stop_before_header_publication() {
    for reject_destroy in [true, false] {
        let (mut heap, mut frame, mut arguments) = fixture();
        heap.blocks.get_mut(&ROOT).unwrap()[2] = NIL;
        let before = heap.clone();
        let mut host = Host {
            reject_destroy,
            reject_delete: !reject_destroy,
            ..Host::default()
        };
        let error = reset_158e0(
            &mut heap,
            FRAME,
            &mut frame,
            &mut arguments,
            IMAGE,
            OWNER,
            &mut host,
        )
        .unwrap_err();
        assert_eq!(
            error,
            if reject_destroy {
                LightError::MissingBinding {
                    rva: 0x15913,
                    receiver: OWNER,
                    slot: 0x15fa0,
                }
            } else {
                LightError::MissingBinding {
                    rva: 0x1591b,
                    receiver: ROOT,
                    slot: 0x579c0,
                }
            }
        );
        assert_eq!(heap, before);
        assert_eq!(frame[0x3c / 4], 0xcccc_cccc);
    }
}

#[test]
fn a_partial_range_stops_at_the_iterator_helper() {
    for size in [0, 3] {
        let (mut heap, mut frame, mut arguments) = fixture();
        heap.blocks.get_mut(&OWNER).unwrap()[3] = size;
        arguments[2] = RIGHT;
        let before = heap.clone();
        let mut host = Host::default();
        assert_eq!(
            reset_158e0(
                &mut heap,
                FRAME,
                &mut frame,
                &mut arguments,
                IMAGE,
                OWNER,
                &mut host
            ),
            Err(LightError::MissingBinding {
                rva: 0x15961,
                receiver: FRAME - 8,
                slot: 0x15fe0
            })
        );
        assert_eq!(heap, before);
        assert!(host.events.is_empty());
    }
}

#[test]
fn equal_range_returns_its_cursor_even_for_a_nonempty_owner() {
    let (mut heap, mut frame, mut arguments) = fixture();
    arguments[2] = RIGHT;
    arguments[3] = RIGHT;
    let before = heap.clone();
    let mut host = Host::default();
    reset_158e0(
        &mut heap,
        FRAME,
        &mut frame,
        &mut arguments,
        IMAGE,
        OWNER,
        &mut host,
    )
    .unwrap();
    assert_eq!(frame[0x3c / 4], RIGHT);
    assert_eq!(heap, before);
    assert!(host.events.is_empty());
}
