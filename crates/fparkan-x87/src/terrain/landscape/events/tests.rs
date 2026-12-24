use std::panic::{catch_unwind, AssertUnwindSafe};

use super::*;
use crate::terrain::{
    buffering_camera::query_inner_4d180,
    camera::{query_matrix, query_object_4fe40, Camera},
};

const BASE: u32 = 0x3a870000;
const PARENT: u32 = BASE + 4;
const CHILD: u32 = BASE + 0x8404;
const AREA: u32 = BASE + 0x8800;
const SECONDARY: u32 = BASE + 0x8c00;
const GRID: u32 = BASE + 0x9000;
const ROWS: u32 = BASE + 0xa000;
const OLD_DATA: u32 = 0x3b000000;
const NEW_DATA: u32 = 0x39000000;
const STEP: u32 = 0x1000;
const FILL: u32 = 0xbaadf00d;

struct Callbacks {
    camera: Camera,
    sphere: [u32; 4],
    event: u32,
    kind: u32,
    path: u32,
    lost: u32,
    allocations: u32,
    events: Vec<u32>,
}

impl Callbacks {
    fn area(&mut self, _: &mut Heap, _: &mut X87Stack, area: u32, child: u32, event: u32) -> u32 {
        assert_eq!((area, child, event), (AREA, CHILD, self.event));
        if self.path == 2 {
            return 5;
        }
        self.events.extend([0x1354e, area, child, event]);
        0xdad
    }

    fn class(&mut self, _: &mut Heap, _: &mut X87Stack, child: u32) -> u32 {
        assert_eq!(child, CHILD);
        if self.path == 2 {
            assert_eq!(self.kind, 5);
        } else {
            self.events.extend([0x13575, child]);
        }
        self.kind
    }

    fn query(&mut self, _: &mut Heap, _: &mut X87Stack, child: u32, id: u32) -> (u32, u32) {
        assert_eq!((child, id), (CHILD, 0x18));
        if self.path == 2 {
            let mut out = FILL;
            let eax = query_object_4fe40(&self.camera, child, id, &mut out, |inner, kind, out| {
                assert_eq!(inner, SECONDARY + 8);
                query_inner_4d180(inner, kind, out)
            });
            return (eax, out);
        }
        self.events.extend([0x13598, child, id]);
        match self.path {
            0 => (0, FILL),
            1 => (1, SECONDARY),
            3 => (0x80000000, SECONDARY),
            _ => unreachable!(),
        }
    }

    fn matrix(&mut self, _: &mut Heap, _: &mut X87Stack, child: u32, selector: u32) -> [u32; 16] {
        assert_eq!((child, selector), (CHILD, 0));
        let offset = if self.path == 2 {
            query_matrix(&mut self.camera, selector).unwrap()
        } else {
            assert_eq!(self.path, 0);
            self.events.extend([0x135a8, child, selector]);
            0x20
        };
        self.camera[offset as usize / 4..][..16].try_into().unwrap()
    }

    fn sphere(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        secondary: u32,
        mode: u32,
        bounds: &mut [u32; 4],
    ) {
        assert!(matches!(self.path, 1 | 3));
        assert_eq!((secondary, mode), (SECONDARY, 2));
        self.events.extend([0x13616, secondary, mode]);
        self.events.extend(*bounds);
        *bounds = self.sphere;
    }

    fn allocate(&mut self, heap: &mut Heap, bytes: u32, rva: u32) -> u32 {
        match rva {
            0x138cc | 0x1375b | 0x139a3 | 0x13b10 | 0x137ae | 0x139f6 | 0x13bbe | 0x13c40 => {
                assert_eq!(bytes, 0x190);
            }
            0x137ca | 0x13a12 | 0x13c66 => {
                assert!(matches!(bytes, 0x28 | 0x2c | 0x38 | 0x3c));
            }
            _ => panic!("unexpected allocation RVA {rva:#x}"),
        }
        let ordinal = self.allocations;
        assert!(ordinal < 24);
        self.allocations += 1;
        let addr = if self.lost & (1 << ordinal) == 0 {
            NEW_DATA + ordinal * STEP
        } else {
            0
        };
        let rounded = bytes.max(1).next_multiple_of(16);
        self.events.extend([0xa, rounded, addr]);
        if addr != 0 {
            assert!(heap
                .blocks
                .insert(addr, vec![FILL; (rounded as usize / 4).max(8)])
                .is_none());
        }
        addr
    }

    fn delete(&mut self, heap: &mut Heap, addr: u32, rva: u32) {
        assert!(matches!(rva, 0x137ee | 0x13a36 | 0x13c93));
        // Terrain.dll 0x579c0 skips HeapFree on the null pointer.
        if addr != 0 {
            self.events.extend([0xd, addr]);
            assert!(heap.blocks.remove(&addr).is_some());
        }
    }
}

fn row_address(index: u32, cells: u32) -> u32 {
    if index == cells {
        PARENT + 0x7b70
    } else {
        ROWS + index * 12
    }
}

fn check_event(row: &str) {
    let words: Vec<_> = row
        .strip_prefix("G ")
        .unwrap()
        .split_ascii_whitespace()
        .map(|n| u32::from_str_radix(n, 16).unwrap())
        .collect();
    let &[event, kind, path, pattern, lost, x, y, radius, width, height, ox, oy, sx, sy, sw, eax, fault, op, addr, errno_after, cw, sw_after, tags_after, st7_lo, st7_hi, st7_exp, count, ref tail @ ..] =
        words.as_slice()
    else {
        panic!("malformed vector {row}");
    };
    let (events, changed) = tail.split_at(count as usize);
    assert!(changed.len().is_multiple_of(12), "{row}");
    let mut heap = Heap::default();
    heap.blocks.insert(BASE, vec![FILL; 0x10000 / 4]);
    let cells = if (width as i32) > 0 && (height as i32) > 0 {
        width * height
    } else {
        0
    };
    assert!(cells <= 64, "{row}");
    for (address, word) in [
        (PARENT + 0x7be8, AREA),
        (PARENT + 0x7b5c, GRID),
        (PARENT + 0x7b6c, ROWS),
        (GRID + 4, ox),
        (GRID + 8, oy),
        (GRID + 0x14, sx),
        (GRID + 0x18, sy),
        (GRID + 0x1c, width),
        (GRID + 0x20, height),
        (GRID + 0x24, cells),
    ] {
        heap.set_word(address, word, 0);
    }

    for index in 0..=cells {
        let address = row_address(index, cells);
        let mut data = OLD_DATA + index * STEP;
        let (mut count, mut cap) = (0, 100);
        let mut words = std::array::from_fn::<_, 8, _>(|i| 0x71000000 + index * 0x100 + i as u32);
        let pattern = if pattern == 12 { index % 12 } else { pattern };
        match pattern {
            0 => {}
            1 => {
                count = 3;
                words[0] = CHILD;
                words[2] = CHILD;
            }
            2 => {
                count = 4;
                cap = 4;
            }
            3 => {
                count = 5;
                cap = 5;
                words[1] = CHILD;
                words[2] = CHILD;
                words[4] = CHILD;
            }
            4 => data = 0,
            5 => {
                data = 0;
                cap = 0;
            }
            6 => {
                count = 1;
                words[0] = CHILD;
            }
            7 => {
                count = 3;
                cap = 5;
            }
            8 => {
                data = 0;
                count = 1;
            }
            9 => {
                count = 2;
                cap = 1;
                words[0] = CHILD;
            }
            10 => count = u32::MAX,
            11 => {
                count = 3;
                words[1] = CHILD;
            }
            13 => cap = 0,
            14 => {
                count = 4;
                cap = 4;
                words[3] = CHILD;
            }
            15 => {
                count = 3;
                words[..3].copy_from_slice(&[0x0b089da0, 0x0b08dc20, 0x03c3cd50]);
            }
            _ => panic!("unknown initial pattern {pattern:#x}"),
        }
        for (offset, word) in [(0, data), (4, count), (8, cap)] {
            heap.set_word(address + offset, word, 0);
        }
        heap.blocks.insert(OLD_DATA + index * STEP, words.to_vec());
    }
    let mut expected_heap = heap.clone();
    let mut camera: Camera = [FILL; 0x1a4 / 4];
    camera[0x10 / 4] = u32::MAX;
    camera[0x2c / 4] = x;
    camera[0x3c / 4] = y;
    if path == 2 {
        camera[0x4 / 4] = 0x10066558;
        camera[0x134 / 4] = 0x10066550;
        camera[0x138 / 4] = 0;
        camera[0x198 / 4] = SECONDARY + 8;
    }
    let mut ctx = Callbacks {
        camera,
        sphere: [x, y, 0x4228babe, radius],
        event,
        kind,
        path,
        lost,
        allocations: 0,
        events: Vec::new(),
    };
    let mut stack = X87Stack {
        status: sw as u16,
        ..X87Stack::EMPTY
    };
    let mut errno = 0x55ac00ff;
    let mut returned = 0xfceccccc;
    let mut run = || {
        returned = landscape_event_13530(
            &mut heap,
            &mut stack,
            &mut errno,
            PARENT,
            CHILD,
            event,
            &mut ctx,
            Callbacks::area,
            Callbacks::class,
            Callbacks::query,
            Callbacks::matrix,
            Callbacks::sphere,
            Callbacks::allocate,
            Callbacks::delete,
        );
    };
    if fault == 0 {
        assert_eq!((op, addr), (0, 0), "{row}");
        run();
    } else {
        let panic = catch_unwind(AssertUnwindSafe(run)).expect_err(row);
        let access = match op {
            0 => "read",
            1 => "write",
            _ => panic!("unknown fault direction {op}"),
        };
        let expected =
            format!("Terrain.dll RVA {fault:#x}: access to unmapped {access} address {addr:#x}");
        assert_eq!(
            panic.downcast_ref::<String>().expect("address fault"),
            &expected,
            "{row}"
        );
    }
    assert_eq!(returned, eax, "{row}");
    assert_eq!(errno, errno_after, "{row}");
    assert_eq!(cw, 0x007f, "{row}");
    let mut after = X87Stack {
        status: sw_after as u16,
        tags: tags_after as u16,
        ..X87Stack::EMPTY
    };
    after.st[7][..4].copy_from_slice(&st7_lo.to_le_bytes());
    after.st[7][4..8].copy_from_slice(&st7_hi.to_le_bytes());
    after.st[7][8..].copy_from_slice(&(st7_exp as u16).to_le_bytes());
    assert_eq!(stack, after, "{row}");
    assert_eq!(ctx.camera, camera, "{row}");
    assert_eq!(ctx.events, events, "{row}");

    let mut events = events;
    while let Some((&id, tail)) = events.split_first() {
        let args = match id {
            0x1354e => 3,
            0x13575 => 1,
            0x13598 | 0x135a8 => 2,
            0x13616 => 6,
            0xa => {
                let (rounded, address) = (tail[0], tail[1]);
                if address != 0 {
                    assert!(
                        expected_heap
                            .blocks
                            .insert(address, vec![FILL; (rounded as usize / 4).max(8)])
                            .is_none(),
                        "{row}"
                    );
                }
                2
            }
            0xd => {
                assert!(expected_heap.blocks.remove(&tail[0]).is_some(), "{row}");
                1
            }
            _ => panic!("unexpected callback {id:#x}, {row}"),
        };
        events = &tail[args..];
    }

    let mut prev = None;
    for values in changed.chunks_exact(12) {
        let (index, ptr) = (values[0], values[1]);
        assert!(
            index <= cells && prev.is_none_or(|prev| index > prev),
            "{row}"
        );
        prev = Some(index);
        let address = row_address(index, cells);
        for (offset, &word) in [0, 4, 8].into_iter().zip(&values[1..4]) {
            expected_heap.set_word(address + offset, word, 0);
        }
        if ptr == 0 {
            assert_eq!(values[4..], [0; 8], "{row}");
        } else {
            expected_heap.blocks.get_mut(&ptr).unwrap()[..8].copy_from_slice(&values[4..]);
        }
    }
    assert!(heap == expected_heap, "heap differs, {row}");
}

#[test]
fn landscape_event_matches_original() {
    // Terrain.dll 0x13530 in s7m27-grid.log. Rows 0 and 1 use the two AutoMAP positions.
    for row in r"
G 2 5 2 f 0 43fa2492 443bf497 0 8 8 0 0 3bdc28f6 3bdc28f6 4020 5 0 0 0 55ac00ff 7f 120 ffff 0 a0000000 4001 0 1d 3b01d000 4 64 b089da0 b08dc20 3c3cd50 3a878404 71001d04 71001d05 71001d06 71001d07
G 2 5 2 0 0 4414d653 4414d653 0 8 8 0 0 3bdc28f6 3bdc28f6 120 4 0 0 0 55ac00ff 7f 4020 ffff 0 80000000 4001 0 24 3b024000 1 64 3a878404 71002401 71002402 71002403 71002404 71002405 71002406 71002407
G 2 5 0 1 0 3f800000 0 0 3 2 0 0 3f800000 3f800000 0 0 0 0 0 55ac00ff 7f 4000 ffff 0 0 0 c 1354e 3a878800 3a878404 2 13575 3a878404 13598 3a878404 18 135a8 3a878404 0 2 3b002000 2 64 71000201 3a878404 3a878404 71000203 71000204 71000205 71000206 71000207
G 2 5 0 2 0 3f800000 0 0 3 2 0 0 3f800000 3f800000 0 0 0 0 0 55ac00ff 7f 4000 ffff 0 0 0 11 1354e 3a878800 3a878404 2 13575 3a878404 13598 3a878404 18 135a8 3a878404 0 a 40 39000000 d 3b002000 2 39000000 5 e 71000200 71000201 71000202 71000203 3a878404 baadf00d baadf00d baadf00d
G 2 5 0 3 0 3f800000 0 0 3 2 0 0 3f800000 3f800000 0 0 0 0 0 55ac00ff 7f 4000 ffff 0 0 0 c 1354e 3a878800 3a878404 2 13575 3a878404 13598 3a878404 18 135a8 3a878404 0 2 3b002000 3 5 71000200 71000203 3a878404 3a878404 3a878404 71000205 71000206 71000207
G 2 6 0 3 0 3f800000 0 0 3 2 0 0 3f800000 3f800000 0 6 0 0 0 55ac00ff 7f 0 ffff 0 0 0 b 1354e 3a878800 3a878404 2 13575 3a878404 a 40 39000000 d 3b006000 6 39000000 6 f 71000600 3a878404 3a878404 71000603 3a878404 3a878404 baadf00d baadf00d
G 2 6 0 4 0 3f800000 0 0 3 2 0 0 3f800000 3f800000 0 1 0 0 0 55ac00ff 7f 0 ffff 0 0 0 9 1354e 3a878800 3a878404 2 13575 3a878404 a 190 39000000 6 39000000 1 64 3a878404 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d
G 2 6 0 5 0 3f800000 0 0 3 2 0 0 3f800000 3f800000 0 1 0 0 0 55ac00ff 7f 0 ffff 0 0 0 e 1354e 3a878800 3a878404 2 13575 3a878404 a 190 39000000 a 30 39001000 d 39000000 6 39001000 1 a 3a878404 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d
G 2 7 0 8 0 3f800000 0 0 3 2 0 0 3f800000 3f800000 0 2 0 0 0 55ac00ff 7f 0 ffff 0 0 0 9 1354e 3a878800 3a878404 2 13575 3a878404 a 190 39000000 6 39000000 2 64 baadf00d 3a878404 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d
G 2 8 1 6 0 3f800000 3f000000 bf000000 3 2 0 0 3f800000 3f800000 0 0 0 0 0 55ac00ff 7f 4020 ffff 0 0 0 10 1354e 3a878800 3a878404 2 13575 3a878404 13598 3a878404 18 13616 3a878c00 2 0 0 0 0
G 2 8 1 3 0 c0100000 40500000 3fa00000 3 2 c0100000 40600000 3fd55555 3f800000 0 0 0 0 0 55ac00ff 7f 4020 ffff 0 80000000 3fff 10 1354e 3a878800 3a878404 2 13575 3a878404 13598 3a878404 18 13616 3a878c00 2 0 0 0 0 0 3b000000 3 5 71000000 71000003 3a878404 3a878404 3a878404 71000005 71000006 71000007 1 3b001000 3 5 71000100 71000103 3a878404 3a878404 3a878404 71000105 71000106 71000107 2 3b002000 3 5 71000200 71000203 3a878404 3a878404 3a878404 71000205 71000206 71000207 3 3b003000 3 5 71000300 71000303 3a878404 3a878404 3a878404 71000305 71000306 71000307 4 3b004000 3 5 71000400 71000403 3a878404 3a878404 3a878404 71000405 71000406 71000407 5 3b005000 3 5 71000500 71000503 3a878404 3a878404 3a878404 71000505 71000506 71000507
G 2 5 0 2 1 0 0 0 3 2 0 0 3f800000 3f800000 0 fceccccc 13a26 1 0 55ac00ff 7f 4000 ffff 0 0 0 f 1354e 3a878800 3a878404 2 13575 3a878404 13598 3a878404 18 135a8 3a878404 0 a 40 0
G 2 5 0 4 3 0 0 0 3 2 0 0 3f800000 3f800000 0 fceccccc 13a5a 1 0 55ac00ff 7f 4000 ffff 0 0 0 12 1354e 3a878800 3a878404 2 13575 3a878404 13598 3a878404 18 135a8 3a878404 0 a 190 0 a 190 0
G 2 5 0 8 1 0 0 0 3 2 0 0 3f800000 3f800000 0 fceccccc 139ba 0 0 55ac00ff 7f 4000 ffff 0 0 0 f 1354e 3a878800 3a878404 2 13575 3a878404 13598 3a878404 18 135a8 3a878404 0 a 190 0
G 2 6 0 2 1 0 0 0 3 2 0 0 3f800000 3f800000 0 fceccccc 13c83 1 0 55ac00ff 7f 0 ffff 0 0 0 9 1354e 3a878800 3a878404 2 13575 3a878404 a 40 0
G 2 6 0 4 1 0 0 0 3 2 0 0 3f800000 3f800000 0 fceccccc 13cc0 1 0 55ac00ff 7f 0 ffff 0 0 0 9 1354e 3a878800 3a878404 2 13575 3a878404 a 190 0
G 2 6 0 5 2 0 0 0 3 2 0 0 3f800000 3f800000 0 fceccccc 13cc0 1 0 55ac00ff 7f 0 ffff 0 0 0 e 1354e 3a878800 3a878404 2 13575 3a878404 a 190 39000000 a 30 0 d 39000000 6 0 0 a 0 0 0 0 0 0 0 0
G 2 7 0 8 3 0 0 0 3 2 0 0 3f800000 3f800000 0 fceccccc 13cc0 1 4 55ac00ff 7f 0 ffff 0 0 0 9 1354e 3a878800 3a878404 2 13575 3a878404 a 190 0
G 2 4 0 1 0 bf800000 3fffffff 0 3 2 0 0 3f800000 3f800000 0 ffffffff 0 0 0 55ac00ff 7f 120 ffff 0 80000000 3fff c 1354e 3a878800 3a878404 2 13575 3a878404 13598 3a878404 18 135a8 3a878404 0
G 2 4 0 1 0 ff822222 3fffffff 0 3 2 0 0 3f800000 3f800000 0 1 0 0 0 21 7f 121 ffff 0 80000000 3fff c 1354e 3a878800 3a878404 2 13575 3a878404 13598 3a878404 18 135a8 3a878404 0 1 3b001000 2 64 71000101 3a878404 3a878404 71000103 71000104 71000105 71000106 71000107
G 0 5 2 f 0 43fa2492 443bf497 0 8 8 0 0 3bdc28f6 3bdc28f6 4020 5 0 0 0 55ac00ff 7f 120 ffff 0 a0000000 4001 0
G 0 5 0 1 0 3f800000 0 0 3 2 0 0 3f800000 3f800000 0 0 0 0 0 55ac00ff 7f 4000 ffff 0 0 0 c 1354e 3a878800 3a878404 0 13575 3a878404 13598 3a878404 18 135a8 3a878404 0 2 3b002000 1 64 71000201 3a878404 3a878404 71000203 71000204 71000205 71000206 71000207
G 0 5 0 3 0 3f800000 0 0 3 2 0 0 3f800000 3f800000 0 0 0 0 0 55ac00ff 7f 4000 ffff 0 0 0 c 1354e 3a878800 3a878404 0 13575 3a878404 13598 3a878404 18 135a8 3a878404 0 2 3b002000 2 5 71000200 71000203 3a878404 3a878404 3a878404 71000205 71000206 71000207
G 0 6 0 3 0 3f800000 0 0 3 2 0 0 3f800000 3f800000 0 fffffffd 0 0 0 55ac00ff 7f 0 ffff 0 0 0 6 1354e 3a878800 3a878404 0 13575 3a878404
G 0 6 0 a 0 3f800000 0 0 3 2 0 0 3f800000 3f800000 0 fffffffd 0 0 0 55ac00ff 7f 0 ffff 0 0 0 6 1354e 3a878800 3a878404 0 13575 3a878404
G 0 8 1 6 0 3f800000 3f000000 bf000000 3 2 0 0 3f800000 3f800000 0 0 0 0 0 55ac00ff 7f 4020 ffff 0 0 0 10 1354e 3a878800 3a878404 0 13575 3a878404 13598 3a878404 18 13616 3a878c00 2 0 0 0 0
G 0 8 3 6 0 3f800000 42b80000 3f400000 3 2 0 0 3f800000 3f800000 0 5b 0 0 0 55ac00ff 7f 120 ffff 0 b8000000 4005 10 1354e 3a878800 3a878404 0 13575 3a878404 13598 3a878404 18 13616 3a878c00 2 0 0 0 0
G 0 5 0 8 1 0 0 0 3 2 0 0 3f800000 3f800000 0 fceccccc 138e3 0 0 55ac00ff 7f 4000 ffff 0 0 0 f 1354e 3a878800 3a878404 0 13575 3a878404 13598 3a878404 18 135a8 3a878404 0 a 190 0
G 1 5 2 f 0 43fa2492 443bf497 0 8 8 0 0 3bdc28f6 3bdc28f6 4020 5 0 0 0 55ac00ff 7f 120 ffff 0 a0000000 4001 0 1d 3b01d000 4 64 b089da0 b08dc20 3c3cd50 3a878404 71001d04 71001d05 71001d06 71001d07
G 1 5 0 1 0 3f800000 0 0 3 2 0 0 3f800000 3f800000 0 0 0 0 0 55ac00ff 7f 4000 ffff 0 0 0 c 1354e 3a878800 3a878404 1 13575 3a878404 13598 3a878404 18 135a8 3a878404 0 2 3b002000 2 64 71000201 3a878404 3a878404 71000203 71000204 71000205 71000206 71000207
G 1 5 0 2 0 3f800000 0 0 3 2 0 0 3f800000 3f800000 0 0 0 0 0 55ac00ff 7f 4000 ffff 0 0 0 11 1354e 3a878800 3a878404 1 13575 3a878404 13598 3a878404 18 135a8 3a878404 0 a 40 39000000 d 3b002000 2 39000000 5 e 71000200 71000201 71000202 71000203 3a878404 baadf00d baadf00d baadf00d
G 1 5 0 3 0 3f800000 0 0 3 2 0 0 3f800000 3f800000 0 0 0 0 0 55ac00ff 7f 4000 ffff 0 0 0 c 1354e 3a878800 3a878404 1 13575 3a878404 13598 3a878404 18 135a8 3a878404 0 2 3b002000 3 5 71000200 71000203 3a878404 3a878404 3a878404 71000205 71000206 71000207
G 1 5 0 2 1 0 0 0 3 2 0 0 3f800000 3f800000 0 fceccccc 137de 1 0 55ac00ff 7f 4000 ffff 0 0 0 f 1354e 3a878800 3a878404 1 13575 3a878404 13598 3a878404 18 135a8 3a878404 0 a 40 0
G 1 5 0 4 3 0 0 0 3 2 0 0 3f800000 3f800000 0 fceccccc 13812 1 0 55ac00ff 7f 4000 ffff 0 0 0 12 1354e 3a878800 3a878404 1 13575 3a878404 13598 3a878404 18 135a8 3a878404 0 a 190 0 a 190 0
G 1 5 0 8 1 0 0 0 3 2 0 0 3f800000 3f800000 0 fceccccc 13772 0 0 55ac00ff 7f 4000 ffff 0 0 0 f 1354e 3a878800 3a878404 1 13575 3a878404 13598 3a878404 18 135a8 3a878404 0 a 190 0
G 3 5 2 f 0 43fa2492 443bf497 0 8 8 0 0 3bdc28f6 3bdc28f6 4020 8 0 0 0 55ac00ff 7f 120 ffff 0 a0000000 4001 0
G 3 5 0 1 0 3f800000 0 0 3 2 0 0 3f800000 3f800000 0 2 0 0 0 55ac00ff 7f 4000 ffff 0 0 0 c 1354e 3a878800 3a878404 3 13575 3a878404 13598 3a878404 18 135a8 3a878404 0 0 3b000000 1 64 71000001 3a878404 3a878404 71000003 71000004 71000005 71000006 71000007 1 3b001000 1 64 71000101 3a878404 3a878404 71000103 71000104 71000105 71000106 71000107 2 3b002000 1 64 71000201 3a878404 3a878404 71000203 71000204 71000205 71000206 71000207 3 3b003000 1 64 71000301 3a878404 3a878404 71000303 71000304 71000305 71000306 71000307 4 3b004000 1 64 71000401 3a878404 3a878404 71000403 71000404 71000405 71000406 71000407 5 3b005000 1 64 71000501 3a878404 3a878404 71000503 71000504 71000505 71000506 71000507
G 3 6 0 1 0 3f800000 0 0 3 2 0 0 3f800000 3f800000 0 2 0 0 0 55ac00ff 7f 0 ffff 0 0 0 6 1354e 3a878800 3a878404 3 13575 3a878404 6 3b006000 2 64 71000601 3a878404 3a878404 71000603 71000604 71000605 71000606 71000607
G 3 6 0 2 0 3f800000 0 0 3 2 0 0 3f800000 3f800000 0 4 0 0 0 55ac00ff 7f 0 ffff 0 0 0 6 1354e 3a878800 3a878404 3 13575 3a878404
G 3 6 0 3 0 3f800000 0 0 3 2 0 0 3f800000 3f800000 0 4 0 0 0 55ac00ff 7f 0 ffff 0 0 0 6 1354e 3a878800 3a878404 3 13575 3a878404 6 3b006000 4 5 71000600 3a878404 71000603 3a878404 3a878404 71000605 71000606 71000607
G 3 7 0 3 0 3f800000 0 0 3 2 0 0 3f800000 3f800000 0 4 0 0 0 55ac00ff 7f 0 ffff 0 0 0 6 1354e 3a878800 3a878404 3 13575 3a878404 6 3b006000 4 5 71000600 3a878404 71000603 3a878404 3a878404 71000605 71000606 71000607
G 3 6 0 4 0 3f800000 0 0 3 2 0 0 3f800000 3f800000 0 0 0 0 0 55ac00ff 7f 0 ffff 0 0 0 9 1354e 3a878800 3a878404 3 13575 3a878404 a 190 39000000 6 39000000 0 64 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d
G 3 5 0 8 1 0 0 0 3 2 0 0 3f800000 3f800000 0 fceccccc 13b27 0 0 55ac00ff 7f 4000 ffff 0 0 0 f 1354e 3a878800 3a878404 3 13575 3a878404 13598 3a878404 18 135a8 3a878404 0 a 190 0
G 3 6 0 8 1 0 0 0 3 2 0 0 3f800000 3f800000 0 fceccccc 13be4 0 0 55ac00ff 7f 0 ffff 0 0 0 9 1354e 3a878800 3a878404 3 13575 3a878404 a 190 0
G 4 5 2 f 0 43fa2492 443bf497 0 8 8 0 0 3bdc28f6 3bdc28f6 4020 8 0 0 0 55ac00ff 7f 120 ffff 0 a0000000 4001 0
G 4 7 0 8 0 3f800000 0 0 3 2 0 0 3f800000 3f800000 0 1 0 0 0 55ac00ff 7f 0 ffff 0 0 0 6 1354e 3a878800 3a878404 4 13575 3a878404
G ffffffff 6 0 3 0 3f800000 0 0 3 2 0 0 3f800000 3f800000 0 fffffffc 0 0 0 55ac00ff 7f 0 ffff 0 0 0 6 1354e 3a878800 3a878404 ffffffff 13575 3a878404
".trim().lines() {
        check_event(row);
    }
}

#[test]
#[ignore = "requires the native Terrain.dll vectors"]
fn landscape_event_matches_original_full() {
    let path =
        std::env::var_os("FPARKAN_S7M27_GRID").expect("set FPARKAN_S7M27_GRID to s7m27-grid.log");
    let log = std::fs::read_to_string(path).unwrap();
    let mut rows = log.lines();
    for _ in 0..1098 {
        check_event(rows.next().unwrap());
    }
    assert_eq!(rows.next(), Some("OK 1098"));
    assert_eq!(rows.next(), None);
}
