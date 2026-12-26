use super::*;
use crate::terrain::camera::{query_object_4fe40, try_mark_dirty_55280};
use std::fmt::Write;

#[derive(Clone, Copy)]
enum Request {
    Other,
    Local,
    World,
    SignedZero,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Behavior {
    Plain,
    ChangeLinks,
    MakeDirty,
    MakeClean,
    Detach,
    ClearJoint,
}

struct Scenario {
    name: &'static str,
    selector: u32,
    dirty: u32,
    joint: u32,
    parent: u32,
    count: u32,
    guard: u32,
    request: Request,
    behavior: Behavior,
}

fn scenarios() -> [Scenario; 13] {
    use Behavior::*;
    use Request::*;
    let make = |name, selector, dirty, joint, parent, count, guard, request, behavior| Scenario {
        name,
        selector,
        dirty,
        joint,
        parent,
        count,
        guard,
        request,
        behavior,
    };
    let none = u32::MAX;
    [
        make("local_equal_0", 0, 0, none, 3, 2, 0xa4, Local, Plain),
        make("local_equal_1", 1, 0, 7, 3, 2, 0xa4, Local, Plain),
        make("world_equal_2", 2, 0, 7, 3, 2, 0xa4, World, Plain),
        make("signed_zero", 0, 0, none, 0, 0, 0xa4, SignedZero, Plain),
        make("dirty_equal", 0, 8, none, 3, 0, 0xa5, Local, Plain),
        make("local_write_1", 1, 0, 7, 3, 2, 0xa5, Other, Plain),
        make("world_write_2", 2, 0, 7, 0, 0, 0xa5, Other, Plain),
        make("world_detach_2", 2, 0, 7, 3, 0, 0xa5, Other, Detach),
        make("joint_cleared_0", 0, 9, 7, 3, 0, 0xa5, Other, ClearJoint),
        make(
            "negative_count",
            0,
            0,
            none,
            0,
            0x80000001,
            0xa5,
            Other,
            Plain,
        ),
        make("query_sets_dirty", 0, 0, none, 3, 2, 0xa5, Other, MakeDirty),
        make(
            "query_clears_dirty",
            0,
            9,
            none,
            3,
            0,
            0xa5,
            Local,
            MakeClean,
        ),
        make(
            "callback_reloads",
            0,
            0,
            none,
            3,
            1,
            0xa5,
            Other,
            ChangeLinks,
        ),
    ]
}

fn links(camera: &mut Camera, parent: u32, list: u32, count: u32) {
    camera[0x0c / 4] = parent;
    camera[0x14 / 4] = list;
    camera[0x18 / 4] = count;
}

fn child_at(cell: u32) -> u32 {
    match cell {
        0x1000 => 5,
        0x1004 => 6,
        0x2000 => 6,
        0x2004 => 7,
        _ => panic!("unexpected child cell {cell:x}"),
    }
}

#[derive(Debug)]
struct Event {
    call: String,
    state: [u32; 4],
}

fn record(events: &mut Vec<Event>, camera: &Camera, guard: u32, call: String) {
    events.push(Event {
        call,
        state: [camera[0x120 / 4], guard, camera[0x20 / 4], camera[0x5c / 4]],
    });
}

fn matrix_text(words: &[u32]) -> String {
    words
        .iter()
        .map(|w| format!("{w:08x}"))
        .collect::<Vec<_>>()
        .join(",")
}

fn run(s: &Scenario) -> String {
    let local: [u32; 16] = std::array::from_fn(|i| {
        if i == 15 {
            0
        } else if i == 7 {
            0x7fc12345
        } else {
            0x3f800000 + i as u32
        }
    });
    let world: [u32; 16] = std::array::from_fn(|i| 0x40000000 + i as u32);
    let request: [u32; 16] = match s.request {
        Request::Other => std::array::from_fn(|i| 0x41000000 + i as u32),
        Request::Local => local,
        Request::World => world,
        Request::SignedZero => {
            let mut words = local;
            words[15] = 0x80000000;
            words
        }
    };
    let mut camera: Camera = [0; 0x1a4 / 4];
    links(
        &mut camera,
        s.parent,
        if s.count != 0 { 0x1000 } else { 0 },
        s.count,
    );
    camera[0x10 / 4] = s.joint;
    camera[0x120 / 4] = s.dirty;
    camera[0x20 / 4..0x60 / 4].copy_from_slice(&local);
    camera[0x60 / 4..0xa0 / 4].copy_from_slice(&world);
    let mut guard = s.guard;
    let mut events = Vec::new();
    let mut registrations = 0;
    let eax = set_matrix_54c70(
        &mut camera,
        1,
        s.selector,
        &request,
        &mut guard,
        |cam, g, event| {
            Ok(match event {
                MatrixEvent::QueryIid6 { receiver } => {
                    assert_eq!(receiver, 1);
                    record(&mut events, cam, *g, "q.1.6".into());
                    let mut object = 0;
                    query_object_4fe40(cam, receiver, 6, &mut object, |_, _, _| {
                        panic!("external query")
                    });
                    assert_eq!(object, 1);
                    match s.behavior {
                        Behavior::ChangeLinks => object = 2,
                        Behavior::MakeDirty => cam[0x120 / 4] = 0x80000005,
                        Behavior::MakeClean => cam[0x120 / 4] = 0,
                        Behavior::Detach => cam[0x0c / 4] = 0,
                        Behavior::ClearJoint => cam[0x10 / 4] = u32::MAX,
                        Behavior::Plain => {}
                    }
                    object
                }
                MatrixEvent::ReadChild { cell } => child_at(cell),
                MatrixEvent::Notify {
                    receiver,
                    source,
                    event,
                } => {
                    record(
                        &mut events,
                        cam,
                        *g,
                        format!("n.{receiver:x}.{source:x}.{event:x}"),
                    );
                    if s.behavior == Behavior::ChangeLinks {
                        match (receiver, event) {
                            (2, 8) => links(cam, 4, 0x1000, 2),
                            (5, 4) => links(cam, 4, 0x2000, 2),
                            (2, 9) => links(cam, 3, 0x2000, 2),
                            (6, 5) => cam[0x18 / 4] = 0xfffffffe,
                            _ => {}
                        }
                    }
                    0x83310000 | event
                }
                MatrixEvent::InvalidateSelf { receiver } => {
                    assert_eq!(receiver, 1);
                    record(&mut events, cam, *g, "d.1".into());
                    try_mark_dirty_55280(cam, |cam, cell| {
                        let child = child_at(cell);
                        record(&mut events, cam, *g, format!("d.{child:x}"));
                        if s.behavior == Behavior::ChangeLinks && child == 6 {
                            links(cam, 4, 0x1000, 1);
                        }
                        Ok(())
                    })?
                }
                MatrixEvent::RegisterExit { callback } => {
                    assert_eq!((callback, *g), (0x10055100, 0xa5));
                    registrations += 1;
                    0
                }
            })
        },
    )
    .unwrap_or_else(|e| panic!("{}: {e}", s.name));
    assert_eq!(registrations, usize::from(s.name == "signed_zero"));
    let list = camera[0x14 / 4];
    let mut line = format!(
        "{} selector={:08x} eax={eax:08x} guard={guard:08x} dirty={:08x} parent={:08x} list={list:08x} count={:08x} joint={:08x} local={} world={} events=",
        s.name, s.selector, camera[0x120 / 4], camera[0x0c / 4], camera[0x18 / 4],
        camera[0x10 / 4], matrix_text(&camera[0x20 / 4..0x60 / 4]),
        matrix_text(&camera[0x60 / 4..0xa0 / 4]),
    );
    for (i, e) in events.iter().enumerate() {
        if i != 0 {
            line.push(',');
        }
        line.push_str(&e.call);
    }
    line.push_str(" checkpoints=");
    for (i, e) in events.iter().enumerate() {
        if i != 0 {
            line.push(',');
        }
        let [dirty, guard, first, last] = e.state;
        write!(line, "{dirty:08x}.{guard:08x}.{first:08x}.{last:08x}").unwrap();
    }
    line
}

// Native callback checkpoints for the synthetic scenarios.
const STATES: [[u32; 4]; 11] = [
    [0, 0xa4, 0x3f800000, 0],
    [0, 0xa5, 0x3f800000, 0x80000000],
    [1, 0xa5, 0x3f800000, 0x80000000],
    [8, 0xa5, 0x3f800000, 0],
    [0, 0xa5, 0x3f800000, 0],
    [0, 0xa5, 0x41000000, 0x4100000f],
    [1, 0xa5, 0x41000000, 0x4100000f],
    [9, 0xa5, 0x3f800000, 0],
    [9, 0xa5, 0x41000000, 0x4100000f],
    [0x80000005, 0xa5, 0x41000000, 0x4100000f],
    [1, 0xa5, 0x3f800000, 0],
];

// name, EAX, guard, dirty, parent, list, count, joint, callback@checkpoint.
const EXPECTED: [(&str, u32, u32, u32, u32, u32, u32, u32, &str); 13] = [
    ("local_equal_0", 0x40, 0xa4, 0, 3, 0x1000, 2, u32::MAX, ""),
    ("local_equal_1", 0x40, 0xa4, 0, 3, 0x1000, 2, 7, ""),
    ("world_equal_2", 0x40, 0xa4, 0, 3, 0x1000, 2, 7, ""),
    ("signed_zero", 0, 0xa5, 1, 0, 0, 0, u32::MAX, "q.1.6@0,n.1.1.8@0,d.1@1,n.1.1.9@2"),
    ("dirty_equal", 8, 0xa5, 1, 3, 0, 0, u32::MAX, "q.1.6@3,d.1@3"),
    ("local_write_1", 2, 0xa5, 1, 3, 0x1000, 2, 7, "q.1.6@4,n.1.1.8@4,n.3.1.0@4,n.5.1.4@4,n.6.1.4@4,d.1@5,d.5@6,d.6@6,n.1.1.9@6,n.3.1.1@6,n.5.1.5@6,n.6.1.5@6"),
    ("world_write_2", 0, 0xa5, 1, 0, 0, 0, 7, "q.1.6@4,n.1.1.8@4,d.1@5,n.1.1.9@6"),
    ("world_detach_2", 0, 0xa5, 1, 0, 0, 0, 7, "q.1.6@4,n.1.1.8@4,d.1@5,n.1.1.9@6"),
    ("joint_cleared_0", 9, 0xa5, 1, 3, 0, 0, u32::MAX, "q.1.6@7,d.1@8"),
    ("negative_count", 0x80000001, 0xa5, 1, 0, 0x1000, 0x80000001, u32::MAX, "q.1.6@4,n.1.1.8@4,d.1@5,n.1.1.9@6"),
    ("query_sets_dirty", 0x80000005, 0xa5, 1, 3, 0x1000, 2, u32::MAX, "q.1.6@4,d.1@9,d.5@6,d.6@6"),
    ("query_clears_dirty", 0, 0xa5, 1, 3, 0, 0, u32::MAX, "q.1.6@7,n.1.1.8@4,n.3.1.0@4,d.1@4,n.1.1.9@10,n.3.1.1@10"),
    ("callback_reloads", 0xfffffffe, 0xa5, 1, 3, 0x2000, 0xfffffffe, u32::MAX, "q.1.6@4,n.2.2.8@4,n.4.2.0@4,n.5.2.4@4,n.7.2.4@4,d.1@5,d.6@6,n.2.2.9@6,n.3.2.1@6,n.6.2.5@6"),
];

#[test]
fn native_set_matrix_vectors() {
    for (scenario, expected) in scenarios().iter().zip(EXPECTED) {
        let (name, eax, guard, dirty, parent, list, count, joint, calls) = expected;
        assert_eq!(scenario.name, name);
        let mut expected_line = format!(
            "{name} selector={:08x} eax={eax:08x} guard={guard:08x} dirty={dirty:08x} parent={parent:08x} list={list:08x} count={count:08x} joint={joint:08x} ",
            scenario.selector,
        );
        let local: [u32; 16] = std::array::from_fn(|i| {
            if i == 15 {
                0
            } else if i == 7 {
                0x7fc12345
            } else {
                0x3f800000 + i as u32
            }
        });
        let world: [u32; 16] = std::array::from_fn(|i| 0x40000000 + i as u32);
        let expected_local = if calls.is_empty() {
            local
        } else {
            match scenario.request {
                Request::Other => std::array::from_fn(|i| 0x41000000 + i as u32),
                Request::Local => local,
                Request::World => world,
                Request::SignedZero => {
                    let mut m = local;
                    m[15] = 0x80000000;
                    m
                }
            }
        };
        write!(
            expected_line,
            "local={} world={} events=",
            matrix_text(&expected_local),
            matrix_text(&world)
        )
        .unwrap();
        let pairs: Vec<_> = calls
            .split(',')
            .filter(|s| !s.is_empty())
            .map(|s| s.split_once('@').unwrap())
            .collect();
        expected_line.push_str(&pairs.iter().map(|p| p.0).collect::<Vec<_>>().join(","));
        expected_line.push_str(" checkpoints=");
        expected_line.push_str(
            &pairs
                .iter()
                .map(|p| {
                    let [d, g, a, b] = STATES[p.1.parse::<usize>().unwrap()];
                    format!("{d:08x}.{g:08x}.{a:08x}.{b:08x}")
                })
                .collect::<Vec<_>>()
                .join(","),
        );
        assert_eq!(run(scenario), expected_line, "{name}");
    }
}

#[test]
#[ignore = "set FPARKAN_TERRAIN_CAMERA_SET_ORACLE to the native synthetic output"]
fn compare_native_set_matrix() {
    let path = std::env::var_os("FPARKAN_TERRAIN_CAMERA_SET_ORACLE").expect("native output path");
    let native = std::fs::read_to_string(path).unwrap();
    let rows: Vec<_> = native
        .lines()
        .filter(|line| !line.starts_with('#'))
        .collect();
    let actual: Vec<_> = scenarios().iter().map(run).collect();
    assert_eq!(rows, actual.iter().map(String::as_str).collect::<Vec<_>>());
}
