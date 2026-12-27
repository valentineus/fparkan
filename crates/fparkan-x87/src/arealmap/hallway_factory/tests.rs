use super::*;
use crate::arealmap::hallway::{query_aab0, PRIMARY_TABLE, SECONDARY_TABLE};
use crate::arealmap::system_log::{logger_enabled_2cea0, SystemLogHost, SystemTextLogHost};

const IMAGE: u32 = 0x1000_0000;
const LOGGER: u32 = IMAGE + 0x43420;
const STREAM: u32 = 0x2000_0000;
const TABLE: u32 = 0x2000_1000;
const OUTPUT: u32 = 0x2000_2000;
const OWNER: u32 = 0x2000_3000;
const SOURCE: u32 = 0x2000_4000;
const FRAME: u32 = 0x2000_5000;

#[derive(Debug, PartialEq, Eq)]
enum Event {
    Allocate(u32, u32),
    Load(u32, u32, u32),
    Open(u32, u32, u32),
    Close(u32, u32, u32, u32),
    Write(u32, u32, u32),
    Enabled(u32, u32, u32),
    Prepare(u32, u32, u32),
    Format(u32, u32, Vec<u32>, u32),
}

struct Host {
    events: Vec<Event>,
    allocation: Result<u32, HallwayFactoryError>,
    load: Result<u32, HallwayFactoryError>,
    fail_text: Option<(u32, HallwayFactoryError)>,
    loaded_image: Vec<u32>,
    watch_state: Option<u32>,
    states: Vec<(&'static str, u32)>,
}

impl Host {
    fn new() -> Self {
        Self {
            events: Vec::new(),
            allocation: Ok(OWNER),
            load: Ok(1),
            fail_text: None,
            loaded_image: Vec::new(),
            watch_state: None,
            states: Vec::new(),
        }
    }

    fn observe_state(&mut self, heap: &Heap, event: &'static str) {
        if let Some(address) = self.watch_state {
            self.states.push((event, heap.word(address, 0)));
        }
    }

    fn texts(&self) -> Vec<u32> {
        self.events
            .iter()
            .filter_map(|event| match event {
                Event::Write(_, text, _) if (IMAGE + 0x3d300..IMAGE + 0x3d400).contains(text) => {
                    Some(*text)
                }
                _ => None,
            })
            .collect()
    }
}

impl SystemLogHost for Host {
    type Error = HallwayFactoryError;

    fn open(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        logger: u32,
        method: u32,
        site: u32,
    ) -> Result<u32, Self::Error> {
        self.events.push(Event::Open(logger, method, site));
        Ok(OUTPUT)
    }

    fn write_2db60(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        stream: u32,
        text: u32,
        site: u32,
    ) -> Result<u32, Self::Error> {
        if (IMAGE + 0x3d300..IMAGE + 0x3d400).contains(&text) {
            self.observe_state(heap, "log");
        }
        self.events.push(Event::Write(stream, text, site));
        if let Some((at, error)) = self.fail_text {
            if at == text {
                return Err(error);
            }
        }
        Ok(stream)
    }

    fn close(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        logger: u32,
        method: u32,
        stream: u32,
        site: u32,
    ) -> Result<u32, Self::Error> {
        self.events.push(Event::Close(logger, method, stream, site));
        Ok(0)
    }
}

impl SystemTextLogHost for Host {
    fn enabled(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        logger: u32,
        method: u32,
        site: u32,
    ) -> Result<u32, Self::Error> {
        self.events.push(Event::Enabled(logger, method, site));
        Ok(logger_enabled_2cea0(heap, logger))
    }

    fn prepare(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        logger: u32,
        method: u32,
        site: u32,
    ) -> Result<(), Self::Error> {
        self.events.push(Event::Prepare(logger, method, site));
        Ok(())
    }
}

impl SystemExceptionFormatHost for Host {
    fn format_2e460(
        &mut self,
        heap: &mut Heap,
        destination: u32,
        format: u32,
        arguments: &[u32],
        site: u32,
    ) {
        self.observe_state(heap, "format");
        self.events
            .push(Event::Format(destination, format, arguments.to_vec(), site));
    }
}

impl HallwayFactoryHost for Host {
    fn allocate_hallway(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        size: u32,
        site: u32,
    ) -> Result<u32, HallwayFactoryError> {
        self.observe_state(heap, "allocate");
        self.events.push(Event::Allocate(size, site));
        self.allocation
    }

    fn load_hallway_0a400(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        owner: u32,
        first: u32,
        second: u32,
    ) -> Result<u32, HallwayFactoryError> {
        self.observe_state(heap, "load");
        self.events.push(Event::Load(owner, first, second));
        if owner != 0 {
            self.loaded_image = (0..0x58 / 4)
                .map(|i| heap.word(owner + i * 4, 0xa400))
                .collect();
        }
        self.load
    }
}

fn fixture(enabled: bool) -> (Heap, X87Stack, HallwayFactoryFrame) {
    let mut heap = Heap::default();
    heap.blocks.insert(LOGGER, vec![0; 0x130 / 4]);
    heap.blocks.insert(STREAM, vec![0; 0x130 / 4]);
    heap.blocks.insert(TABLE, vec![0; 0x1c / 4]);
    heap.blocks.insert(OWNER, vec![0xdead_beef; 0x60 / 4]);
    heap.blocks.insert(SOURCE, vec![0; 0x108 / 4]);
    heap.blocks.insert(FRAME, vec![0xaabb_ccdd; 0x320 / 4]);
    heap.set_word(LOGGER, TABLE, 0);
    heap.set_word(LOGGER + 4, STREAM, 0);
    heap.set_word(LOGGER + 0x120, u32::from(enabled), 0);
    heap.set_word(LOGGER + 0x124, 0x7fff_ffff, 0);
    heap.set_word(STREAM, TABLE, 0);
    for offset in [0, 4, 0x14, 0x18] {
        heap.set_word(TABLE + offset, 0x2100_0000 + offset, 0);
    }
    heap.set_word(SOURCE + 4, 3, 0);
    (
        heap,
        X87Stack::EMPTY,
        HallwayFactoryFrame {
            image: IMAGE,
            ebp: FRAME + 0x320,
        },
    )
}

fn exception() -> [u32; 6] {
    [0xe06d_7363, 0, 3, 0x1993_0520, SOURCE, IMAGE + 0x3a53c]
}

#[test]
fn factory_publishes_the_complete_owner_and_returns_the_primary_interface() {
    let (mut heap, mut stack, frame) = fixture(true);
    let initial_stack = stack;
    let mut host = Host::new();
    let result = create_hallway_96a0(
        &mut heap, &mut stack, 0x1111, 0x2222, 0x3333, frame, &mut host,
    );
    assert_eq!(result, Ok(OWNER + 4));
    assert_eq!(stack, initial_stack);
    assert_eq!(host.texts(), [IMAGE + 0x3d314]);
    assert!(host.events.contains(&Event::Allocate(0x58, 0x96e2)));
    assert!(host.events.contains(&Event::Load(OWNER, 0x1111, 0x2222)));
    let expected = [
        SECONDARY_TABLE,
        PRIMARY_TABLE,
        0x3333,
        0,
        0,
        0,
        IMAGE + 0x394b4,
        IMAGE + 0x394d0,
        0,
        0,
        0,
        0x10,
        IMAGE + 0x394b8,
        0,
        0,
        0,
        0x10,
        IMAGE + 0x3949c,
        0,
        0,
        0,
        0x10,
    ];
    assert_eq!(host.loaded_image, expected);
    assert_eq!(heap.word(OWNER + 0x58, 0), 0xdead_beef);
    let mut out = 0xffff_ffff;
    assert_eq!(query_aab0(OWNER + 4, 0x303, &mut out), 1);
    assert_eq!(out, OWNER);
    assert_eq!(query_aab0(OWNER + 4, 0x304, &mut out), 0);
    assert_eq!(out, 0);
}

#[test]
fn zero_load_logs_twice_even_when_allocation_is_null() {
    for allocation in [0, OWNER] {
        let (mut heap, mut stack, frame) = fixture(true);
        let mut host = Host::new();
        host.allocation = Ok(allocation);
        host.load = Ok(0);
        let result = create_hallway_96a0(&mut heap, &mut stack, 7, 8, 9, frame, &mut host);
        assert_eq!(result, Ok(if allocation == 0 { 0 } else { OWNER + 4 }));
        assert!(host.events.contains(&Event::Load(allocation, 7, 8)));
        assert_eq!(
            host.texts(),
            [IMAGE + 0x3d314, IMAGE + 0x3d32c, IMAGE + 0x3d358]
        );
        if allocation == 0 {
            assert_eq!(heap.word(OWNER, 0), 0xdead_beef);
        }
    }
}

#[test]
fn catches_only_mexception_and_destroys_the_catch_object() {
    let (mut heap, mut stack, frame) = fixture(true);
    let mut host = Host::new();
    host.load = Err(HallwayFactoryError::Exception(exception()));
    assert_eq!(
        create_hallway_96a0(&mut heap, &mut stack, 1, 2, 3, frame, &mut host),
        Ok(0)
    );
    let object = frame.ebp - 0x318;
    assert_eq!(heap.word(object, 0), IMAGE + 0x39be0);
    assert_eq!(heap.word(object + 4, 0), 3);
    assert!(host.events.contains(&Event::Format(
        frame.ebp - 0x110,
        IMAGE + 0x3fe08,
        vec![3],
        0x2ca21
    )));
    assert!(host.events.contains(&Event::Format(
        frame.ebp - 0x210,
        IMAGE + 0x3fe24,
        vec![IMAGE + 0x3fab0 + (3 << 6), object + 8],
        0x2ca4c
    )));
    assert_eq!(
        host.texts(),
        [
            IMAGE + 0x3d314,
            IMAGE + 0x3d394,
            IMAGE + 0x3d3c4,
            IMAGE + 0x3d3d6
        ]
    );
    assert!(host
        .events
        .contains(&Event::Write(OUTPUT, frame.ebp - 0x110, 0x2cf63)));
    assert!(host
        .events
        .contains(&Event::Write(OUTPUT, frame.ebp - 0x210, 0x2cf63)));

    for error in [
        HallwayFactoryError::Exception([0; 6]),
        HallwayFactoryError::Unported(0xa400),
    ] {
        let (mut heap, mut stack, frame) = fixture(false);
        let mut host = Host::new();
        host.load = Err(error);
        assert_eq!(
            create_hallway_96a0(&mut heap, &mut stack, 1, 2, 3, frame, &mut host),
            Err(error)
        );
        assert!(!host
            .events
            .iter()
            .any(|event| matches!(event, Event::Format(..))));
    }
}

#[test]
fn logger_faults_obey_the_try_boundary_and_catch_cleanup() {
    let error = HallwayFactoryError::Exception(exception());
    let (mut heap, mut stack, frame) = fixture(true);
    let mut host = Host::new();
    host.fail_text = Some((IMAGE + 0x3d314, error));
    assert_eq!(
        create_hallway_96a0(&mut heap, &mut stack, 1, 2, 3, frame, &mut host),
        Err(error)
    );
    assert!(!host
        .events
        .iter()
        .any(|event| matches!(event, Event::Allocate(..))));

    let (mut heap, mut stack, frame) = fixture(true);
    let mut host = Host::new();
    host.load = Err(error);
    let nested = HallwayFactoryError::Exception([0; 6]);
    host.fail_text = Some((IMAGE + 0x3d394, nested));
    assert_eq!(
        create_hallway_96a0(&mut heap, &mut stack, 1, 2, 3, frame, &mut host),
        Err(nested)
    );
    assert_eq!(heap.word(frame.ebp - 0x318, 0), IMAGE + 0x39be0);
}

#[test]
fn catch_state_is_visible_to_callbacks_and_preserved_during_unwind() {
    for fail_catch_log in [false, true] {
        let (mut heap, mut stack, frame) = fixture(true);
        let mut host = Host::new();
        host.watch_state = Some(frame.ebp - 4);
        host.load = Err(HallwayFactoryError::Exception(exception()));
        let nested = HallwayFactoryError::Exception([0; 6]);
        if fail_catch_log {
            host.fail_text = Some((IMAGE + 0x3d394, nested));
        }
        let result = create_hallway_96a0(&mut heap, &mut stack, 1, 2, 3, frame, &mut host);
        assert_eq!(result, if fail_catch_log { Err(nested) } else { Ok(0) });
        assert_eq!(
            &host.states[..6],
            &[
                ("log", 0xaabb_ccdd),
                ("allocate", 0),
                ("load", 0),
                ("format", 2),
                ("format", 2),
                ("log", 2),
            ]
        );
        assert_eq!(
            heap.word(frame.ebp - 4, 0),
            if fail_catch_log { 2 } else { 1 }
        );
    }
}
