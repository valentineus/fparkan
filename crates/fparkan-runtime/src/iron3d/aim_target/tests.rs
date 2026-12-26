use super::*;

const ROWS: usize = 8;
const OWNER_WORDS: usize = 3 + 2 * ROWS;
const REQUEST: usize = (6 + 2 * OWNER_WORDS) * 4;
const MAX_EVENTS: usize = 1 + ROWS * 3;
const RESPONSE: usize = (2 + MAX_EVENTS * 5) * 4;

#[derive(Clone, Copy, Debug)]
struct Owner {
    span: i32,
    count: u32,
    id: u32,
    flags: [u32; ROWS],
    rows: [u32; ROWS],
}

#[derive(Clone, Debug)]
struct Case {
    scene: u32,
    changes: [u32; 4],
    initial: usize,
    owners: [Owner; 2],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Event(u32, u32, u32, u32, u32);

struct Probe<'a> {
    case: &'a Case,
    current: usize,
    events: Vec<Event>,
    fail_at: Option<usize>,
}

impl<'a> Probe<'a> {
    fn new(case: &'a Case) -> Self {
        Self {
            case,
            current: case.initial,
            events: Vec::new(),
            fail_at: None,
        }
    }

    fn event(&mut self, event: Event, change: u32) -> Result<(), usize> {
        let index = self.events.len();
        self.events.push(event);
        if self.fail_at == Some(index) {
            return Err(index);
        }
        self.current = match change {
            1 => 0,
            2 => 1,
            3 => self.current ^ 1,
            _ => self.current,
        };
        Ok(())
    }
}

impl AimTargetHost for Probe<'_> {
    type Scene = usize;
    type Error = usize;

    fn scene_id(&mut self, scene: usize) -> Result<u32, usize> {
        let id = self.case.owners[scene].id;
        self.event(Event(1, scene as u32, 0, 0, 0), self.case.changes[0])?;
        Ok(id)
    }

    fn row_span(&mut self) -> Result<u32, usize> {
        Ok(self.case.owners[self.current].span as u32)
    }

    fn physical_count(&mut self) -> Result<u32, usize> {
        let count = self.case.owners[self.current].count;
        self.event(Event(2, self.current as u32, 0, 0, 0), self.case.changes[1])?;
        Ok(count)
    }

    fn physical_row(&mut self, logical: u32) -> Result<u32, usize> {
        Ok(self.case.owners[self.current].rows[logical as usize])
    }

    fn manual_flags(&mut self, physical: u32) -> Result<u32, usize> {
        let flags = self.case.owners[self.current].flags[physical as usize];
        self.event(
            Event(3, self.current as u32, physical, 0, 0),
            self.case.changes[2],
        )?;
        Ok(flags)
    }

    fn publish(&mut self, physical: u32, id: u32, node: u32) -> Result<(), usize> {
        self.event(
            Event(4, self.current as u32, physical, id, node),
            self.case.changes[3],
        )
    }
}

fn base() -> Case {
    let a = Owner {
        span: 6 * 0x24 + 7,
        count: 4,
        id: 0x1300_0004,
        flags: [0, 1, 0x8000_0001, 4, 0, 0, 0, 0],
        rows: [2, 2, u32::MAX, 4, 0, 1, 7, 0x7fff_ffff],
    };
    let b = Owner {
        span: 2 * 0x24,
        count: 3,
        id: 0x9abc_def0,
        flags: [1, 0, 1, 1, 0, 0, 0, 0],
        rows: [1, 0, 2, 3, 4, 5, 6, 7],
    };
    Case {
        scene: 1,
        changes: [0; 4],
        initial: 0,
        owners: [a, b],
    }
}

fn put(bytes: &mut [u8], index: usize, value: u32) {
    bytes[index * 4..index * 4 + 4].copy_from_slice(&value.to_le_bytes());
}

fn encode(case: Case) -> Vec<u8> {
    let mut packet = vec![0; REQUEST + RESPONSE];
    put(&mut packet, 0, case.scene);
    for (i, change) in case.changes.into_iter().enumerate() {
        put(&mut packet, i + 1, change);
    }
    put(&mut packet, 5, case.initial as u32);
    for (i, owner) in case.owners.into_iter().enumerate() {
        let at = 6 + i * OWNER_WORDS;
        put(&mut packet, at, owner.span as u32);
        put(&mut packet, at + 1, owner.count);
        put(&mut packet, at + 2, owner.id);
        for (j, flags) in owner.flags.into_iter().enumerate() {
            put(&mut packet, at + 3 + j, flags);
        }
        for (j, row) in owner.rows.into_iter().enumerate() {
            put(&mut packet, at + 3 + ROWS + j, row);
        }
    }
    packet
}

fn execute(packet: &mut [u8]) -> u32 {
    fn word(bytes: &[u8], index: usize) -> u32 {
        u32::from_le_bytes(bytes[index * 4..index * 4 + 4].try_into().unwrap())
    }
    let (input, output) = packet.split_at_mut(REQUEST);
    assert_eq!(output.len(), RESPONSE);
    let case = Case {
        scene: word(input, 0),
        changes: std::array::from_fn(|i| word(input, i + 1)),
        initial: word(input, 5) as usize,
        owners: std::array::from_fn(|i| {
            let at = 6 + i * OWNER_WORDS;
            Owner {
                span: word(input, at) as i32,
                count: word(input, at + 1),
                id: word(input, at + 2),
                flags: std::array::from_fn(|j| word(input, at + 3 + j)),
                rows: std::array::from_fn(|j| word(input, at + 3 + ROWS + j)),
            }
        }),
    };
    let mut probe = Probe::new(&case);
    let result =
        publish_aim_target(case.scene.checked_sub(1).map(|x| x as usize), &mut probe).unwrap();
    output.fill(0);
    put(output, 0, result);
    put(output, 1, probe.events.len() as u32);
    for (i, Event(kind, owner, arg, id, node)) in probe.events.into_iter().enumerate() {
        for (j, value) in [kind, owner, arg, id, node].into_iter().enumerate() {
            put(output, 2 + i * 5 + j, value);
        }
    }
    0
}

#[test]
fn publication_keeps_duplicates_and_uses_only_manual_bit_zero() {
    let case = base();
    let mut probe = Probe::new(&case);
    assert_eq!(publish_aim_target(Some(0), &mut probe), Ok(6));
    let published: Vec<_> = probe
        .events
        .iter()
        .filter_map(|event| match *event {
            Event(4, _, row, id, node) => Some((row, id, node)),
            _ => None,
        })
        .collect();
    assert_eq!(
        published,
        [
            (2, 0x1300_0004, 0),
            (2, 0x1300_0004, 0),
            (1, 0x1300_0004, 0)
        ]
    );
    assert_eq!(probe.events.iter().filter(|e| e.0 == 2).count(), 6);
    assert_eq!(probe.events.iter().filter(|e| e.0 == 3).count(), 4);
}

#[test]
fn callback_error_stops_at_the_first_failure() {
    let case = base();
    let mut probe = Probe::new(&case);
    probe.fail_at = Some(6);
    assert_eq!(publish_aim_target(Some(0), &mut probe), Err(6));
    assert_eq!(probe.events.len(), 7);
    assert_eq!(probe.events[3], Event(4, 0, 2, 0x1300_0004, 0));
    assert_eq!(probe.events[6], Event(4, 0, 2, 0x1300_0004, 0));
}

#[test]
fn owner_is_reread_after_callbacks_and_span_is_latched() {
    let mut case = base();
    case.owners[0].span = 3 * 0x24;
    case.owners[0].rows[0] = 0;
    case.owners[1].rows[0] = 2;
    case.changes = [0, 2, 1, 0];
    let mut probe = Probe::new(&case);
    assert_eq!(publish_aim_target(Some(0), &mut probe), Ok(3));
    assert_eq!(
        &probe.events[..4],
        &[
            Event(1, 0, 0, 0, 0),
            Event(2, 0, 0, 0, 0),
            Event(3, 1, 2, 0, 0),
            Event(4, 0, 2, 0x1300_0004, 0),
        ]
    );
    assert_eq!(probe.events.iter().filter(|e| e.0 == 2).count(), 3);
}

#[test]
fn empty_and_reversed_spans_preserve_the_native_eax() {
    for (span, expected) in [
        (0, 0),
        (1, 0x38e3_8e39),
        (35, 0xc71c_71cb),
        (-36, 0xffff_fffc),
        (-37, 0xc71c_71c3),
    ] {
        let mut case = base();
        case.owners[0].span = span;
        let mut probe = Probe::new(&case);
        assert_eq!(publish_aim_target(Some(0), &mut probe), Ok(expected));
        assert_eq!(probe.events, [Event(1, 0, 0, 0, 0)]);
    }
}

mod native;
mod policy;
