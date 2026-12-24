use std::cell::RefCell;
use std::panic::{catch_unwind, AssertUnwindSafe};

use super::*;
use crate::terrain::camera::{mark_dirty_55280, notify_55370, Camera};
use crate::terrain::scene::{parent_54a50, set_parent_549f0};

// Terrain.dll 0x54a60 / 0x54b60, selected rows of s7m24-children.log.
const CHILDREN_VECTORS: &str = r#"
A 0 a ffffffff ffffffff 0 0 68001006 0 0 0 0 0 3a861000 1 a 3a860004 ffffffff 0 8899aabb 0 a 3a860800 12000001 12000002 12000003 12000004 12000005 12000006 12000007 12000008 12000009 1d 6 1 0 3a860800 b 3a860004 77123456 66774422 8899aabb 6 1 3a860004 3141fedc 12 3a860004 3a860800 1 3a860004 ffffffff 0 8899aabb 16 3a860800 3a860004 1 3a860004 ffffffff 0 8899aabb
A a a ffffffff ffffffff 0 0 68001006 0 0 0 1 1 3a862000 b 14 3a860004 ffffffff 0 8899aabb 0 14 12000000 12000001 12000002 12000003 12000004 12000005 12000006 12000007 12000008 12000009 3a860800 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d 25 a 50 3a862000 d 3a861000 3a861000 a a 6 b 0 3a860800 b 3a860004 77123456 66774422 8899aabb 6 b 3a860004 3141fedc 12 3a860004 3a860800 b 3a860004 ffffffff 0 8899aabb 16 3a860800 3a860004 b 3a860004 ffffffff 0 8899aabb
A 0 a ffffffff 0 0 0 68001006 0 0 0 0 0 3a861000 1 a 3a860004 0 0 8899aabb 0 a 3a860800 12000001 12000002 12000003 12000004 12000005 12000006 12000007 12000008 12000009 1f 6 1 0 3a860800 b 3a860004 77123456 66774422 8899aabb f 6e770 6 1 3a860004 3141fedc 12 3a860004 3a860800 1 3a860004 0 0 8899aabb 16 3a860800 3a860004 1 3a860004 0 0 8899aabb
A 0 a ffffffff 0 1 0 68001006 0 0 0 0 0 3a861000 1 a 3a860004 0 80000001 8899aabb 0 a 3a860800 12000001 12000002 12000003 12000004 12000005 12000006 12000007 12000008 12000009 1d 6 1 0 3a860800 b 3a860004 77123456 66774422 8899aabb 6 1 3a860004 3141fedc 12 3a860004 3a860800 1 3a860004 0 80000001 8899aabb 16 3a860800 3a860004 1 3a860004 0 80000001 8899aabb
A 0 a ffffffff 0 2 0 68001006 0 0 0 0 0 3a861000 1 a 3a860004 0 0 31415926 0 a 3a860800 12000001 12000002 12000003 12000004 12000005 12000006 12000007 12000008 12000009 1f 6 1 0 3a860800 b 3a860004 77123456 66774422 8899aabb f 6e770 6 1 3a860004 3141fedc 12 3a860004 3a860800 1 3a860004 0 0 31415926 16 3a860800 3a860004 1 3a860004 0 0 31415926
A 0 a ffffffff 0 3 0 68001006 0 0 0 0 0 3a861000 1 a 3a860004 0 80000001 31415926 0 a 3a860800 12000001 12000002 12000003 12000004 12000005 12000006 12000007 12000008 12000009 1d 6 1 0 3a860800 b 3a860004 77123456 66774422 8899aabb 6 1 3a860004 3141fedc 12 3a860004 3a860800 1 3a860004 0 80000001 31415926 16 3a860800 3a860004 1 3a860004 0 80000001 31415926
A 0 a ffffffff 0 4 0 68001006 0 0 0 0 0 3a861000 1 a 3a860004 0 0 8899aabb 0 a 3a860800 12000001 12000002 12000003 12000004 12000005 12000006 12000007 12000008 12000009 1f 6 1 0 3a860800 b 3a860004 77123456 66774422 8899aabb f 6e770 6 1 3a860004 3141fedc 12 3a860004 3a860800 1 3a860004 0 0 8899aabb 16 3a860800 3a860004 1 3a860004 0 0 8899aabb
A 0 a ffffffff 0 8 0 68001006 0 0 0 0 0 3a861000 1 a 3a860004 0 0 8899aabb 0 a 3a860800 12000001 12000002 12000003 12000004 12000005 12000006 12000007 12000008 12000009 21 6 1 0 3a860800 b 3a860004 77123456 66774422 8899aabb f 6e770 6 1 3a860004 3141fedc f 6e7b0 12 3a860004 3a860800 1 3a860004 0 0 8899aabb 16 3a860800 3a860004 1 3a860004 0 0 8899aabb
A 0 a ffffffff 0 c 0 68001006 0 0 0 0 0 3a861000 1 a 3a860004 0 0 8899aabb 0 a 3a860800 12000001 12000002 12000003 12000004 12000005 12000006 12000007 12000008 12000009 21 6 1 0 3a860800 b 3a860004 77123456 66774422 8899aabb f 6e770 6 1 3a860004 3141fedc f 6e7b0 12 3a860004 3a860800 1 3a860004 0 0 8899aabb 16 3a860800 3a860004 1 3a860004 0 0 8899aabb
A 0 a ffffffff 0 10 0 68001006 0 0 0 0 0 3a861000 1 a 3a860004 0 0 8899aabb 0 a 3a860800 12000001 12000002 12000003 12000004 12000005 12000006 12000007 12000008 12000009 21 f 6e808 6 1 44339900 3a860800 b 3a860004 77123456 66774422 8899aabb f 6e770 6 1 3a860004 3141fedc 12 3a860004 3a860800 1 3a860004 0 0 8899aabb 16 3a860800 3a860004 1 3a860004 0 0 8899aabb
A 0 a ffffffff 0 1f 0 68001006 0 0 0 0 0 3a861000 1 a 3a860004 0 80000001 31415926 0 a 3a860800 12000001 12000002 12000003 12000004 12000005 12000006 12000007 12000008 12000009 21 f 6e808 6 1 44339900 3a860800 b 3a860004 77123456 66774422 8899aabb 6 1 3a860004 3141fedc f 6e7b0 12 3a860004 3a860800 1 3a860004 0 80000001 31415926 16 3a860800 3a860004 1 3a860004 0 80000001 31415926
A 0 a ffffffff ffffffff 80 0 10066558 0 0 0 0 0 3a861000 1 a 3a860004 ffffffff 0 8899aabb 0 a 3a860800 12000001 12000002 12000003 12000004 12000005 12000006 12000007 12000008 12000009 8 12 3a860004 3a860800 1 3a860004 ffffffff 0 8899aabb
A 0 a ffffffff 0 90 0 10066558 0 0 0 0 0 3a861000 1 a 3a860004 0 0 8899aabb 0 a 3a860800 12000001 12000002 12000003 12000004 12000005 12000006 12000007 12000008 12000009 c f 6e808 f 6e770 12 3a860004 3a860800 1 3a860004 0 0 8899aabb
D 0 a ffffffff ffffffff 0 0 1 0 0 0 0 0 3a861000 0 a 0 ffffffff 0 8899aabb 1 a 12000000 12000001 12000002 12000003 12000004 12000005 12000006 12000007 12000008 12000009 1a f 6e8a8 6 0 0 3a860004 13 3a860004 3a860800 0 0 ffffffff 0 8899aabb 6 0 0 3141fedc 17 3a860800 3a860004 0 0 ffffffff 0 8899aabb
D 1 a 0 ffffffff 0 0 1 0 0 0 0 0 3a861000 0 a 0 ffffffff 0 8899aabb 1 a 3a860800 12000001 12000002 12000003 12000004 12000005 12000006 12000007 12000008 12000009 18 6 0 0 3a860004 13 3a860004 3a860800 0 0 ffffffff 0 8899aabb 6 0 0 3141fedc 17 3a860800 3a860004 0 0 ffffffff 0 8899aabb
D 4 a 0 ffffffff 0 0 1 0 0 0 0 0 3a861000 3 a 0 ffffffff 0 8899aabb 1 a 12000001 12000002 12000003 12000003 12000004 12000005 12000006 12000007 12000008 12000009 18 6 3 0 3a860004 13 3a860004 3a860800 3 0 ffffffff 0 8899aabb 6 3 0 3141fedc 17 3a860800 3a860004 3 0 ffffffff 0 8899aabb
D 4 a 2 ffffffff 0 0 1 0 0 0 0 0 3a861000 3 a 0 ffffffff 0 8899aabb 1 a 12000000 12000001 12000003 12000003 12000004 12000005 12000006 12000007 12000008 12000009 18 6 3 0 3a860004 13 3a860004 3a860800 3 0 ffffffff 0 8899aabb 6 3 0 3141fedc 17 3a860800 3a860004 3 0 ffffffff 0 8899aabb
D 4 a 3 ffffffff 0 0 1 0 0 0 0 0 3a861000 3 a 0 ffffffff 0 8899aabb 1 a 12000000 12000001 12000002 3a860800 12000004 12000005 12000006 12000007 12000008 12000009 18 6 3 0 3a860004 13 3a860004 3a860800 3 0 ffffffff 0 8899aabb 6 3 0 3141fedc 17 3a860800 3a860004 3 0 ffffffff 0 8899aabb
D 4 a 2 ffffffff 4 0 1 0 0 0 0 0 3a861000 3 a 0 ffffffff 0 8899aabb 1 a 12000000 12000001 12000003 12000003 12000004 12000005 12000006 12000007 12000008 12000009 1a 6 3 0 3a860004 f 6e850 13 3a860004 3a860800 3 0 ffffffff 0 8899aabb 6 3 0 3141fedc 17 3a860800 3a860004 3 0 ffffffff 0 8899aabb
D 4 a 2 ffffffff 8 0 1 0 0 0 0 0 3a861000 3 a 0 ffffffff 0 8899aabb 1 a 12000000 12000001 12000003 12000003 12000004 12000005 12000006 12000007 12000008 12000009 18 6 3 0 3a860004 13 3a860004 3a860800 3 0 ffffffff 0 8899aabb 6 3 0 3141fedc 17 3a860800 3a860004 3 0 ffffffff 0 8899aabb
D 4 a 2 ffffffff c 0 1 0 0 0 0 0 3a861000 3 a 0 ffffffff 0 8899aabb 1 a 12000000 12000001 12000003 12000003 12000004 12000005 12000006 12000007 12000008 12000009 1a 6 3 0 3a860004 f 6e850 13 3a860004 3a860800 3 0 ffffffff 0 8899aabb 6 3 0 3141fedc 17 3a860800 3a860004 3 0 ffffffff 0 8899aabb
D 4 a 2 ffffffff 10 0 1 0 0 0 0 0 3a861000 3 a 0 ffffffff 0 8899aabb 1 a 12000000 12000001 12000003 12000003 12000004 12000005 12000006 12000007 12000008 12000009 18 6 3 0 3a860004 13 3a860004 3a860800 3 0 ffffffff 0 8899aabb 6 3 0 3141fedc 17 3a860800 3a860004 3 0 ffffffff 0 8899aabb
D 4 a 2 ffffffff 40 0 1 0 0 0 0 0 3a861000 3 a 0 ffffffff 0 8899aabb 1 a 12000000 12000001 3a860800 3a860800 12000004 12000005 12000006 12000007 12000008 12000009 18 6 3 0 3a860004 13 3a860004 3a860800 3 0 ffffffff 0 8899aabb 6 3 0 3141fedc 17 3a860800 3a860004 3 0 ffffffff 0 8899aabb
D 4 a 2 ffffffff 80 0 1 0 0 0 0 0 3a861000 3 a 0 ffffffff 0 8899aabb 1 a 12000000 12000001 12000003 12000003 12000004 12000005 12000006 12000007 12000008 12000009 8 13 3a860004 3a860800 3 0 ffffffff 0 8899aabb
D 4 a 2 ffffffff c0 0 1 0 0 0 0 0 3a861000 3 a 0 ffffffff 0 8899aabb 1 a 12000000 12000001 3a860800 3a860800 12000004 12000005 12000006 12000007 12000008 12000009 8 13 3a860004 3a860800 3 0 ffffffff 0 8899aabb
A 0 a ffffffff ffffffff 20 0 68001006 0 0 0 1 0 3a862000 1 a 3a860004 ffffffff 0 8899aabb 0 a 3a860800 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d 20 a 30 3a862000 6 1 0 3a860800 b 3a860004 77123456 66774422 8899aabb 6 1 3a860004 3141fedc 12 3a860004 3a860800 1 3a860004 ffffffff 0 8899aabb 16 3a860800 3a860004 1 3a860004 ffffffff 0 8899aabb
A 0 0 ffffffff ffffffff 20 0 68001006 0 0 0 2 1 3a863000 1 a 3a860004 ffffffff 0 8899aabb 0 a 3a860800 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d 28 a 30 3a862000 a 30 3a863000 d 3a862000 3a862000 0 0 6 1 0 3a860800 b 3a860004 77123456 66774422 8899aabb 6 1 3a860004 3141fedc 12 3a860004 3a860800 1 3a860004 ffffffff 0 8899aabb 16 3a860800 3a860004 1 3a860004 ffffffff 0 8899aabb
D ffffffff a ffffffff ffffffff 0 0 1 0 0 0 0 0 3a861000 ffffffff a 0 ffffffff 0 8899aabb 1 a 12000000 12000001 12000002 12000003 12000004 12000005 12000006 12000007 12000008 12000009 1a f 6e8a8 6 ffffffff 0 3a860004 13 3a860004 3a860800 ffffffff 0 ffffffff 0 8899aabb 6 ffffffff 0 3141fedc 17 3a860800 3a860004 ffffffff 0 ffffffff 0 8899aabb
A 0 a ffffffff ffffffff 20 1 fceccccc 54af1 0 1 1 0 0 0 a 0 77123456 66774422 8899aabb 0 0 3 a 30 0
A 0 0 ffffffff ffffffff 20 1 68001006 0 0 0 2 0 3a863000 1 a 3a860004 ffffffff 0 8899aabb 0 a 3a860800 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d 23 a 30 0 a 30 3a863000 6 1 0 3a860800 b 3a860004 77123456 66774422 8899aabb 6 1 3a860004 3141fedc 12 3a860004 3a860800 1 3a860004 ffffffff 0 8899aabb 16 3a860800 3a860004 1 3a860004 ffffffff 0 8899aabb
A a a ffffffff ffffffff 0 1 fceccccc 54abd 0 1 1 0 3a861000 a a 0 77123456 66774422 8899aabb 0 a 12000000 12000001 12000002 12000003 12000004 12000005 12000006 12000007 12000008 12000009 3 a 50 0
D 0 a ffffffff ffffffff 20 1 1 0 0 0 1 0 0 0 a 0 ffffffff 0 8899aabb 1 0 1d a 30 0 f 6e8a8 6 0 0 3a860004 13 3a860004 3a860800 0 0 ffffffff 0 8899aabb 6 0 0 3141fedc 17 3a860800 3a860004 0 0 ffffffff 0 8899aabb
D 1 a ffffffff ffffffff 20 1 fceccccc 54b8f 0 0 1 0 0 1 a 3a860004 77123456 66774422 8899aabb 0 0 3 a 30 0
A 0 0 ffffffff ffffffff 20 2 fceccccc 54af1 0 1 2 1 0 0 a 0 77123456 66774422 8899aabb 0 0 b a 30 3a862000 a 30 0 d 3a862000 3a862000 0 0
A 0 a ffffffff ffffffff a0 0 10066558 0 0 0 1 0 3a862000 1 a 3a860004 ffffffff 0 8899aabb 0 a 3a860800 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d b a 30 3a862000 12 3a860004 3a860800 1 3a860004 ffffffff 0 8899aabb
A 0 0 ffffffff ffffffff a0 0 10066558 0 0 0 2 1 3a863000 1 a 3a860004 ffffffff 0 8899aabb 0 a 3a860800 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d 13 a 30 3a862000 a 30 3a863000 d 3a862000 3a862000 0 0 12 3a860004 3a860800 1 3a860004 ffffffff 0 8899aabb
A 0 a ffffffff ffffffff a0 1 fceccccc 54af1 0 1 1 0 0 0 a 0 77123456 66774422 8899aabb 0 0 3 a 30 0
A a a ffffffff ffffffff 80 1 fceccccc 54abd 0 1 1 0 3a861000 a a 0 77123456 66774422 8899aabb 0 a 12000000 12000001 12000002 12000003 12000004 12000005 12000006 12000007 12000008 12000009 3 a 50 0
D 1 a ffffffff ffffffff a0 1 fceccccc 54b8f 0 0 1 0 0 1 a 3a860004 77123456 66774422 8899aabb 0 0 3 a 30 0
A 0 0 ffffffff ffffffff a0 2 fceccccc 54af1 0 1 2 1 0 0 a 0 77123456 66774422 8899aabb 0 0 b a 30 3a862000 a 30 0 d 3a862000 3a862000 0 0
"#;

const PARENT: u32 = 0x3a860004;
const CHILD: u32 = 0x3a860800;
const LIST: u32 = 0x3a861000;
const FIRST_BLOCK: u32 = 0x3a862000;
const SECOND_BLOCK: u32 = 0x3a863000;
const ENTRY_ECX: u32 = 0x3141fedc;
const FAULT_EAX: u32 = 0xfceccccc;

struct TestContext {
    owner: Camera,
    events: RefCell<Vec<u32>>,
    mode: u32,
    lost: u32,
    allocations: u32,
    frees: u32,
    queries: u32,
    attaching: bool,
}

impl TestContext {
    fn parent(&self) -> u32 {
        parent_54a50(self.owner[1..0x134 / 4].try_into().unwrap())
    }

    fn get_parent(&mut self, _: &mut Heap, child: u32) -> u32 {
        assert_eq!(child, CHILD);
        self.parent()
    }

    fn allocate(&mut self, heap: &mut Heap, size: u32, rva: u32) -> u32 {
        assert!(self.allocations < 2);
        let address = if self.allocations == 0 {
            FIRST_BLOCK
        } else {
            SECOND_BLOCK
        };
        self.allocations += 1;
        let address = if self.allocations == self.lost {
            0
        } else {
            address
        };
        assert_eq!(
            size,
            match rva {
                0x54a8a | 0x54b70 => 0x28,
                0x54aa8 => heap
                    .word(PARENT + 0x18, 0)
                    .wrapping_mul(4)
                    .wrapping_add(0x28),
                _ => panic!("unexpected allocation RVA {rva:#x}"),
            },
        );
        let heap_size = size.wrapping_add(0xf) & !0xf;
        self.events.get_mut().extend([0xa, heap_size, address]);
        if address != 0 {
            assert!(heap
                .blocks
                .insert(address, vec![0xbaadf00d; (heap_size / 4) as usize])
                .is_none());
        }
        address
    }

    fn delete(&mut self, heap: &mut Heap, pointer: u32, rva: u32) {
        assert_eq!(rva, 0x54ace);
        // The CRT call runs even for zero, where it skips HeapFree.
        if pointer != 0 {
            assert!([FIRST_BLOCK, LIST].contains(&pointer));
            self.frees += 1;
            self.events.get_mut().extend([
                0xd,
                pointer,
                heap.word(PARENT + 0x10, 0),
                heap.word(PARENT + 0x14, 0),
                heap.word(PARENT + 0x18, 0),
            ]);
            assert!(heap.blocks.remove(&pointer).is_some());
        }
    }

    fn query(&mut self, heap: &mut Heap, parent: u32, id: u32, out: &mut u32) -> u32 {
        assert_eq!((parent, id), (PARENT, 6));
        self.queries += 1;
        if self.mode & 0x80 != 0 {
            *out = PARENT;
            return 1;
        }
        let current_parent = self.parent();
        self.events
            .get_mut()
            .extend([6, heap.word(PARENT + 0x14, 0), current_parent, *out]);
        *out = PARENT;
        u32::from(
            (self.queries != 1 || self.mode & 4 == 0) && (self.queries != 2 || self.mode & 8 == 0),
        )
    }

    fn set_parent(&mut self, _: &mut Heap, child: u32, parent: u32, joint: u32) -> u32 {
        assert_eq!(child, CHILD);
        let eax = if self.attaching { joint } else { self.owner[1] };
        let scene = &mut self.owner[1..0x134 / 4];
        let prior_joint = scene[0xc / 4];
        let prior_valid = scene[0x128 / 4];
        let mode = self.mode;
        let events = &self.events;
        set_parent_549f0(
            scene.try_into().unwrap(),
            eax,
            parent,
            joint,
            |address, id, out| {
                assert_eq!((address, id), (PARENT, 0xb));
                if mode & 0x80 != 0 {
                    return 0;
                }
                events
                    .borrow_mut()
                    .extend([0xb, parent, prior_joint, prior_valid, *out]);
                if mode & 2 != 0 {
                    *out = 0x31415926;
                }
                if mode & 1 != 0 {
                    0x80000001
                } else {
                    0
                }
            },
            |message| {
                events.borrow_mut().extend([0xf, message]);
                0x68000000 | message
            },
        )
    }

    fn notify(&mut self, heap: &mut Heap, this: u32, other: u32, event: u32) -> u32 {
        assert!([(PARENT, CHILD), (CHILD, PARENT)].contains(&(this, other)));
        if self.mode & 0x80 != 0 && this == CHILD {
            let eax = if event == 6 { self.owner[1] } else { other };
            return notify_55370(eax, this, other, event);
        }
        let parent = self.parent();
        self.events.get_mut().extend([
            0x10 + event,
            this,
            other,
            heap.word(PARENT + 0x14, 0),
            parent,
            self.owner[1 + 0xc / 4],
            self.owner[1 + 0x128 / 4],
            self.owner[1 + 0x12c / 4],
        ]);
        0x68001000 | event
    }

    fn mark_dirty(&mut self, _: &mut Heap, child: u32) -> u32 {
        assert_eq!(child, CHILD);
        mark_dirty_55280(&mut self.owner, |_, _| {
            unreachable!("the camera has no children")
        })
    }

    fn report(&mut self, _: &mut Heap, message: u32) -> u32 {
        self.events.get_mut().extend([0xf, message]);
        0x68000000 | message
    }
}

fn check_children_vectors(rows: &str) -> usize {
    let mut checked = 0;
    for row in rows.lines().filter(|row| !row.is_empty()) {
        let mut words = row.split_ascii_whitespace();
        let attaching = match words.next().unwrap() {
            "A" => true,
            "D" => false,
            _ => panic!("invalid link vector {row}"),
        };
        let mut word = || u32::from_str_radix(words.next().expect(row), 16).unwrap();
        let [count, capacity, pos, joint, mode, lost, eax, ip, address, write, allocations, frees, list, final_count, final_capacity]:
            [u32; 15] = std::array::from_fn(|_| word());
        let expected_child: [u32; 5] = std::array::from_fn(|_| word());
        let size = word();
        let expected_list: Vec<_> = (0..size).map(|_| word()).collect();
        let event_count = word();
        let expected_events: Vec<_> = (0..event_count).map(|_| word()).collect();
        assert!(words.next().is_none(), "{row}");
        let mut heap = Heap::default();
        let mut parent = vec![0; 0x134 / 4];
        parent[0] = 0x100644d0;
        parent[1] = if mode & 0x80 == 0 {
            0x3a864000
        } else {
            0x10064474
        };
        parent[1 + 0x10 / 4..=1 + 0x18 / 4].copy_from_slice(&[
            if mode & 0x20 == 0 { LIST } else { 0 },
            count,
            capacity,
        ]);
        heap.blocks.insert(PARENT - 4, parent);
        let mut list_words: Vec<_> = (0..50).map(|index| 0x12000000 + index).collect();
        if pos < count && pos < 50 {
            list_words[pos as usize] = CHILD;
            if mode & 0x40 != 0 && pos + 1 < count && pos < 49 {
                list_words[pos as usize + 1] = CHILD;
            }
        }
        heap.blocks.insert(LIST, list_words);
        let mut owner = [0; 0x1a4 / 4];
        owner[0] = 0x100665b4;
        owner[1] = if mode & 0x80 == 0 {
            0x3a865000
        } else {
            0x10066558
        };
        owner[1 + 0x8 / 4] = if mode & 0x10 != 0 {
            0x44339900
        } else if attaching {
            0
        } else {
            PARENT
        };
        owner[1 + 0xc / 4] = 0x77123456;
        owner[1 + 0x128 / 4] = 0x66774422;
        owner[1 + 0x12c / 4] = 0x8899aabb;
        let mut ctx = TestContext {
            owner,
            events: RefCell::new(Vec::new()),
            mode,
            lost,
            allocations: 0,
            frees: 0,
            queries: 0,
            attaching,
        };
        let result = catch_unwind(AssertUnwindSafe(|| {
            if attaching {
                attach_child_54a60(
                    &mut heap,
                    PARENT,
                    CHILD,
                    joint,
                    ENTRY_ECX,
                    &mut ctx,
                    TestContext::get_parent,
                    TestContext::allocate,
                    TestContext::delete,
                    TestContext::query,
                    TestContext::set_parent,
                    TestContext::notify,
                    TestContext::report,
                )
            } else {
                detach_child_54b60(
                    &mut heap,
                    PARENT,
                    CHILD,
                    ENTRY_ECX,
                    &mut ctx,
                    TestContext::allocate,
                    TestContext::query,
                    TestContext::set_parent,
                    TestContext::notify,
                    TestContext::mark_dirty,
                    TestContext::report,
                )
            }
        }));
        if ip == 0 {
            assert_eq!(result.unwrap(), eax, "{row}");
            assert_eq!((address, write), (0, 0), "{row}");
        } else {
            assert_eq!(eax, FAULT_EAX, "{row}");
            let error = result.expect_err(row);
            let access = if write == 0 { "read" } else { "write" };
            let expected = format!(
                "Terrain.dll RVA {ip:#x}: access to unmapped {access} address {address:#x}"
            );
            assert_eq!(
                error.downcast_ref::<String>().expect("address fault"),
                &expected,
                "{row}"
            );
        }
        assert_eq!((ctx.allocations, ctx.frees), (allocations, frees), "{row}");
        assert_eq!(
            [0x10, 0x14, 0x18].map(|offset| heap.word(PARENT + offset, 0)),
            [list, final_count, final_capacity],
            "{row}",
        );
        assert_eq!(
            [0x8, 0xc, 0x128, 0x12c, 0x11c].map(|offset| ctx.owner[1 + offset / 4]),
            expected_child,
            "{row}",
        );
        if list != 0 {
            assert_eq!(heap.blocks[&list][..size as usize], expected_list, "{row}");
        } else {
            assert_eq!(size, 0, "{row}");
        }
        assert_eq!(ctx.events.into_inner(), expected_events, "{row}");
        checked += 1;
    }
    checked
}

#[test]
fn children_match_original_vectors() {
    assert_eq!(check_children_vectors(CHILDREN_VECTORS), 40);
}

#[test]
#[ignore = "requires the original Terrain.dll child-link trace (FPARKAN_S7M24_CHILDREN)"]
fn children_match_original_full() {
    let path = std::env::var_os("FPARKAN_S7M24_CHILDREN").expect("child-link trace path");
    let text = std::fs::read_to_string(path).expect("child-link trace");
    let (rows, end) = text.trim_end().rsplit_once('\n').expect("trace terminator");
    assert_eq!(end, "OK 724");
    assert_eq!(check_children_vectors(rows), 724);
}
