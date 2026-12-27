use super::*;
use std::collections::VecDeque;

const IMAGE: u32 = 0x1000_0000;
const FRAME: u32 = 0x4200_0000;
const OWNER: u32 = IMAGE + 0x718f8;
const NIL_SLOT: u32 = IMAGE + 0x71a78;
const NIL: u32 = 0x3000_0000;
const HEADER: u32 = 0x3100_0000;
const OLD_NIL: u32 = 0x3200_0000;

#[derive(Debug, PartialEq, Eq)]
enum Event {
    Allocate(u32, u32),
    Release(u32, u32),
    Register(u32, u32),
}

struct Host {
    allocations: VecDeque<u32>,
    events: Vec<Event>,
    replace_nil_on_release: Option<u32>,
    fail_register: bool,
}

impl Host {
    fn new(allocations: &[u32]) -> Self {
        Self {
            allocations: allocations.iter().copied().collect(),
            events: Vec::new(),
            replace_nil_on_release: None,
            fail_register: false,
        }
    }
}

impl TraversalHost for Host {
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, site: u32) -> Result<u32, LightError> {
        self.events.push(Event::Allocate(bytes, site));
        let address = self.allocations.pop_front().unwrap();
        if address != 0 {
            heap.blocks.insert(address, vec![0xcccc_cccc; 6]);
        }
        Ok(address)
    }

    fn release(&mut self, heap: &mut Heap, address: u32, site: u32) -> Result<(), LightError> {
        self.events.push(Event::Release(address, site));
        heap.blocks.remove(&address);
        if let Some(nil) = self.replace_nil_on_release {
            heap.blocks.get_mut(&NIL_SLOT).unwrap()[0] = nil;
        }
        Ok(())
    }

    fn register_exit(&mut self, _: &mut Heap, callback: u32, site: u32) -> Result<u32, LightError> {
        self.events.push(Event::Register(callback, site));
        if self.fail_register {
            Err(LightError::MissingBinding {
                rva: site,
                receiver: callback,
                slot: 0,
            })
        } else {
            Ok(0)
        }
    }
}

fn fixture(flag: u8, nil: u32, count: u32) -> (Heap, [u32; 0x6a4 / 4], [u32; 4]) {
    let mut heap = Heap::default();
    heap.blocks.insert(
        OWNER,
        vec![
            0x1122_3344,
            0x5555_5555,
            0x7788_99aa,
            0xbbbb_bbbb,
            0xdead_be00 | u32::from(flag),
        ],
    );
    heap.blocks.insert(NIL_SLOT, vec![nil, count]);
    let mut frame = [0x1234_5678; 0x6a4 / 4];
    frame[0x10 / 4] = 0xcdab_1234;
    (heap, frame, [1, 2, 3, 4])
}

fn selection() -> SelectionPrepared {
    SelectionPrepared {
        eax: 3,
        ebx: 2,
        ecx: 3,
        edx: 9,
        esi: 1,
        edi: 49,
    }
}

#[test]
fn first_initialization_allocates_nil_and_header_then_registers() {
    let (mut heap, mut frame, mut arguments) = fixture(0xa0, 0, 0);
    let mut host = Host::new(&[NIL, HEADER]);
    let result = initialize_116ea(
        &mut heap,
        FRAME,
        &mut frame,
        &mut arguments,
        IMAGE,
        selection(),
        &mut host,
    );
    assert_eq!(
        result,
        Ok(ResetCall {
            receiver: OWNER,
            output: FRAME + 0x3c,
            begin: HEADER,
            end: HEADER
        })
    );
    assert_eq!(frame[0x18 / 4], 2);
    assert_eq!(arguments, [1, FRAME + 0x3c, HEADER, HEADER]);
    assert_eq!(
        heap.blocks[&OWNER],
        [0x1122_abcd, HEADER, 0x7788_9900, 0, 0xdead_bea1]
    );
    assert_eq!(heap.blocks[&NIL_SLOT], [NIL, 1]);
    assert_eq!(heap.blocks[&NIL], [0, 0, 0, 0xcccc_cccc, 0xcccc_cccc, 1]);
    assert_eq!(
        heap.blocks[&HEADER],
        [HEADER, NIL, HEADER, 0xcccc_cccc, 0xcccc_cccc, 0]
    );
    assert_eq!(
        host.events,
        [
            Event::Allocate(0x18, 0x1584d),
            Event::Allocate(0x18, 0x1589f),
            Event::Register(IMAGE + 0x12120, 0x11717)
        ]
    );
}

#[test]
fn existing_nil_is_reloaded_after_release() {
    let (mut heap, mut frame, mut arguments) = fixture(0x80, OLD_NIL, 5);
    let mut host = Host::new(&[NIL, HEADER]);
    host.replace_nil_on_release = Some(OLD_NIL + 0x100);
    initialize_116ea(
        &mut heap,
        FRAME,
        &mut frame,
        &mut arguments,
        IMAGE,
        selection(),
        &mut host,
    )
    .unwrap();
    assert_eq!(heap.blocks[&NIL_SLOT], [OLD_NIL + 0x100, 6]);
    assert_eq!(heap.blocks[&HEADER][1], OLD_NIL + 0x100);
    assert!(!heap.blocks.contains_key(&NIL));
    assert_eq!(
        host.events,
        [
            Event::Allocate(0x18, 0x1584d),
            Event::Release(NIL, 0x1588f),
            Event::Allocate(0x18, 0x1589f),
            Event::Register(IMAGE + 0x12120, 0x11717)
        ]
    );
}

#[test]
fn initialized_owner_skips_construction_and_reads_the_live_header() {
    let (mut heap, mut frame, mut arguments) = fixture(0xa3, NIL, 8);
    heap.blocks.get_mut(&OWNER).unwrap()[1] = HEADER;
    heap.blocks.insert(HEADER, vec![OLD_NIL]);
    let mut host = Host::new(&[]);
    let result = initialize_116ea(
        &mut heap,
        FRAME,
        &mut frame,
        &mut arguments,
        IMAGE,
        selection(),
        &mut host,
    )
    .unwrap();
    assert_eq!(
        result,
        ResetCall {
            receiver: OWNER,
            output: FRAME + 0x3c,
            begin: OLD_NIL,
            end: HEADER
        }
    );
    assert_eq!(arguments, [1, FRAME + 0x3c, OLD_NIL, HEADER]);
    assert_eq!(heap.blocks[&NIL_SLOT], [NIL, 8]);
    assert!(host.events.is_empty());
}

#[test]
fn header_can_point_to_the_not_yet_overwritten_output_argument() {
    let (mut heap, mut frame, mut arguments) = fixture(1, 0, 0);
    heap.blocks.get_mut(&OWNER).unwrap()[1] = FRAME - 0x0c;
    arguments[1] = OLD_NIL;
    let mut host = Host::new(&[]);
    let reset = initialize_116ea(
        &mut heap,
        FRAME,
        &mut frame,
        &mut arguments,
        IMAGE,
        selection(),
        &mut host,
    )
    .unwrap();
    assert_eq!(reset.begin, OLD_NIL);
    assert_eq!(reset.end, FRAME - 0x0c);
    assert_eq!(arguments, [1, FRAME + 0x3c, OLD_NIL, FRAME - 0x0c]);
    assert!(host.events.is_empty());
}

#[test]
fn allocation_fault_keeps_guard_and_prior_writes() {
    let (mut heap, mut frame, mut arguments) = fixture(0x40, 0, 0);
    let mut host = Host::new(&[0]);
    assert_eq!(
        initialize_116ea(
            &mut heap,
            FRAME,
            &mut frame,
            &mut arguments,
            IMAGE,
            selection(),
            &mut host
        ),
        Err(LightError::Write {
            rva: 0x15852,
            address: 4
        })
    );
    assert_eq!(heap.blocks[&OWNER][0], 0x1122_abcd);
    assert_eq!(heap.blocks[&OWNER][2], 0x7788_9900);
    assert_eq!(heap.blocks[&OWNER][4], 0xdead_be41);
    assert_eq!(heap.blocks[&NIL_SLOT], [0, 0]);
    assert_eq!(frame[0x18 / 4], 2);
    assert_eq!(arguments, [1, IMAGE + 0x11712, FRAME + 0x12, FRAME + 0x13]);
    assert_eq!(host.events, [Event::Allocate(0x18, 0x1584d)]);
}

#[test]
fn registration_failure_keeps_the_constructed_owner() {
    let (mut heap, mut frame, mut arguments) = fixture(0, 0, 0);
    let mut host = Host::new(&[NIL, HEADER]);
    host.fail_register = true;
    assert_eq!(
        initialize_116ea(
            &mut heap,
            FRAME,
            &mut frame,
            &mut arguments,
            IMAGE,
            selection(),
            &mut host
        ),
        Err(LightError::MissingBinding {
            rva: 0x11717,
            receiver: IMAGE + 0x12120,
            slot: 0
        })
    );
    assert_eq!(heap.blocks[&OWNER][1], HEADER);
    assert_eq!(heap.blocks[&OWNER][4] & 1, 1);
    assert_eq!(heap.blocks[&NIL_SLOT], [NIL, 1]);
    assert_eq!(arguments[2..4], [IMAGE + 0x1171c, IMAGE + 0x12120]);
}

#[test]
fn invalid_header_fault_preserves_the_first_push() {
    let (mut heap, mut frame, mut arguments) = fixture(1, 0, 0);
    heap.blocks.get_mut(&OWNER).unwrap()[1] = 0;
    let mut host = Host::new(&[]);
    assert_eq!(
        initialize_116ea(
            &mut heap,
            FRAME,
            &mut frame,
            &mut arguments,
            IMAGE,
            selection(),
            &mut host
        ),
        Err(LightError::Read {
            rva: 0x11725,
            address: 0
        })
    );
    assert_eq!(frame[0x18 / 4], 2);
    assert_eq!(arguments, [1, 2, 3, 0]);
    assert!(host.events.is_empty());
}
