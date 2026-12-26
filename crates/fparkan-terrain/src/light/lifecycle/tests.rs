use super::*;
use crate::light::LightAllocator;

const OWNER: u32 = 0x10000;
const OLD: u32 = 0x20000;
const NEW: u32 = 0x30000;
const SHADE: u32 = 0x40000;
const PARENT: u32 = 0x50000;

struct Fixture {
    heap: Heap,
    calls: Vec<(u32, u32)>,
    replace: bool,
    remove_owner: bool,
}

impl Fixture {
    fn new() -> Self {
        let mut heap = Heap::default();
        for base in [OWNER, OLD, NEW] {
            heap.blocks.insert(base, vec![0; 8]);
        }
        heap.set_word(OWNER + 0xc, OLD, 0);
        Self {
            heap,
            calls: Vec::new(),
            replace: false,
            remove_owner: false,
        }
    }
}

impl LightAllocator for Fixture {
    fn light_new(&mut self, _: &mut Heap, _: u32, _: u32) -> u32 {
        unreachable!()
    }
    fn light_delete(&mut self, _: &mut Heap, _: u32, _: u32) {
        unreachable!()
    }
}

impl ShadeLightHost for Fixture {
    fn query_parent(
        &mut self,
        _: &mut Heap,
        parent: u32,
        iid: u32,
        out: &mut u32,
    ) -> Result<u32, LightError> {
        self.calls.push((parent, iid));
        *out = 0x12345678;
        Ok(0)
    }
}

impl LifecycleHost for Fixture {
    fn heap(&mut self) -> &mut Heap {
        &mut self.heap
    }
    fn get_shade(&mut self) -> Result<u32, LightError> {
        self.calls.push((0x27720, 0));
        Ok(SHADE)
    }
    fn register(&mut self, shade: u32, owner: u32) -> Result<u32, LightError> {
        self.calls.push((shade, owner));
        Ok(0x87654321)
    }
    fn unregister(&mut self, shade: u32, owner: u32) -> Result<u32, LightError> {
        assert_eq!(self.heap.word(owner, 0), VTABLE);
        self.calls.push((shade, owner));
        if self.replace {
            self.heap.set_word(owner + 0xc, NEW, 0);
        }
        if self.remove_owner {
            self.heap.blocks.remove(&owner);
        }
        Ok(0x98765432)
    }
    fn delete(&mut self, address: u32, rva: u32) -> Result<(), LightError> {
        self.calls.push((rva, address));
        self.heap
            .blocks
            .remove(&address)
            .ok_or(LightError::Delete { rva, address })?;
        Ok(())
    }
}

#[test]
fn query_and_event_gates_preserve_outputs() {
    let mut f = Fixture::new();
    let mut heap = std::mem::take(&mut f.heap);
    for iid in [0, 0x0e, 6, 0x18, u32::MAX] {
        let mut out = 0xa5b6c7d8;
        let supported = iid == 0 || iid == 0x0e;
        assert_eq!(
            query_4c070(&mut f, &mut heap, OWNER, iid, &mut out).unwrap(),
            u32::from(supported)
        );
        assert_eq!(out, if supported { OWNER } else { 0xa5b6c7d8 });
    }
    heap.set_word(OWNER + 4, PARENT, 0);
    let mut out = 7;
    assert_eq!(
        query_4c070(&mut f, &mut heap, OWNER, 0xdeadbeef, &mut out),
        Ok(0)
    );
    assert_eq!(out, 0x12345678);
    assert_eq!(f.calls, [(PARENT, 0xdeadbeef)]);
    f.heap = heap;
    f.calls.clear();
    for (event, payload, result) in [
        (0, 0, 0xa5b6c7d8),
        (4, 1, 1),
        (4, 0x7fffffff, 0x7fffffff),
        (u32::MAX, 1, 0xa5b6c7d8),
        (4, 0, 0x87654321),
    ] {
        assert_eq!(
            event_4c050(&mut f, OWNER, event, payload, 0xa5b6c7d8),
            Ok(result)
        );
    }
    assert_eq!(f.calls, [(0x27720, 0), (SHADE, OWNER)]);
    assert_eq!(release_4c030(&mut f, 0), Ok(0));
    assert_eq!(f.calls.len(), 2);
}

#[test]
fn release_reloads_rows_after_unregister_and_reports_disappearing_owner() {
    let mut f = Fixture::new();
    f.replace = true;
    assert_eq!(release_4c030(&mut f, OWNER), Ok(0));
    assert_eq!(
        f.calls,
        [
            (0x27720, 0),
            (SHADE, OWNER),
            (0x4c00f, NEW),
            (0x4c03d, OWNER)
        ]
    );
    assert!(f.heap.blocks.contains_key(&OLD));
    assert!(!f.heap.blocks.contains_key(&NEW));
    assert!(!f.heap.blocks.contains_key(&OWNER));
    let mut f = Fixture::new();
    f.remove_owner = true;
    assert_eq!(
        release_4c030(&mut f, OWNER),
        Err(LightError::Read {
            rva: 0x4c007,
            address: OWNER + 0xc
        })
    );
    assert_eq!(f.calls, [(0x27720, 0), (SHADE, OWNER)]);
    assert!(f.heap.blocks.contains_key(&OLD));
}
