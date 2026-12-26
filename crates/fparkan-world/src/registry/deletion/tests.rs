use std::collections::{BTreeMap, VecDeque};

use super::{delete_game_object_87e0, DeletionContext};

#[derive(Clone, Debug, PartialEq, Eq)]
enum Call {
    Count(u32),
    SetCount(u32),
    Pending(u32, u32),
    SetPending(u32, u32),
    Delay(u32),
    Handler(u32),
    Queue(u32),
    Id(u32, u32),
    Parent(u32, u32),
    ParentVtable(u32, u32),
    Detach(u32, u32, u32, u32),
    Callback(u32, u32, u32),
    Unregister(u32, u32, u32),
    Release(u32, u32),
    Nested(u32, u32),
}

struct Context {
    slots: [u32; 48],
    count: u32,
    delay: u32,
    handler: u32,
    queue: u32,
    ids: BTreeMap<u32, VecDeque<(u32, Option<u32>)>>,
    parents: BTreeMap<u32, u32>,
    vtables: BTreeMap<u32, u32>,
    releases: BTreeMap<u32, u32>,
    detach_result: u32,
    unregister_result: u32,
    callback_result: u32,
    callback_queue: Option<u32>,
    callback_vtable: Option<(u32, u32)>,
    reenter: Option<(u32, u32)>,
    calls: Vec<Call>,
}

impl Context {
    fn new(slots: [u32; 48], count: u32, delay: u32, handler: u32, queue: u32) -> Self {
        Self {
            slots,
            count,
            delay,
            handler,
            queue,
            ids: BTreeMap::new(),
            parents: BTreeMap::new(),
            vtables: BTreeMap::new(),
            releases: BTreeMap::new(),
            detach_result: 0,
            unregister_result: 0,
            callback_result: 0,
            callback_queue: None,
            callback_vtable: None,
            reenter: None,
            calls: Vec::new(),
        }
    }

    fn scene(&mut self, scene: u32, ids: &[u32], parent: u32, release: u32) {
        self.ids
            .insert(scene, ids.iter().map(|&id| (id, None)).collect());
        self.parents.insert(scene, parent);
        self.releases.insert(scene, release);
    }

    fn external_calls(&self) -> Vec<Call> {
        self.calls
            .iter()
            .filter(|call| {
                matches!(
                    call,
                    Call::Id(..)
                        | Call::Parent(..)
                        | Call::ParentVtable(..)
                        | Call::Detach(..)
                        | Call::Callback(..)
                        | Call::Unregister(..)
                        | Call::Release(..)
                        | Call::Nested(..)
                )
            })
            .cloned()
            .collect()
    }
}

impl DeletionContext for Context {
    fn pending_count(&mut self) -> u32 {
        self.calls.push(Call::Count(self.count));
        self.count
    }
    fn set_pending_count(&mut self, count: u32) {
        self.calls.push(Call::SetCount(count));
        self.count = count;
    }
    fn pending(&mut self, index: u32) -> u32 {
        let value = self.slots[index as usize];
        self.calls.push(Call::Pending(index, value));
        value
    }
    fn set_pending(&mut self, index: u32, scene: u32) {
        self.calls.push(Call::SetPending(index, scene));
        self.slots[index as usize] = scene;
    }
    fn delay(&mut self) -> u32 {
        self.calls.push(Call::Delay(self.delay));
        self.delay
    }
    fn handler(&mut self) -> u32 {
        self.calls.push(Call::Handler(self.handler));
        self.handler
    }
    fn queue(&mut self) -> u32 {
        self.calls.push(Call::Queue(self.queue));
        self.queue
    }
    fn get_id(&mut self, scene: u32) -> u32 {
        let (id, handler) = self.ids.get_mut(&scene).unwrap().pop_front().unwrap();
        if let Some(handler) = handler {
            self.handler = handler;
        }
        self.calls.push(Call::Id(scene, id));
        id
    }
    fn get_parent(&mut self, scene: u32) -> u32 {
        let parent = self.parents[&scene];
        self.calls.push(Call::Parent(scene, parent));
        parent
    }
    fn parent_vtable(&mut self, parent: u32) -> u32 {
        let vtable = self.vtables[&parent];
        self.calls.push(Call::ParentVtable(parent, vtable));
        vtable
    }
    fn detach(&mut self, parent: u32, scene: u32, entry_ecx: u32) -> u32 {
        self.calls
            .push(Call::Detach(parent, scene, entry_ecx, self.detach_result));
        self.detach_result
    }
    fn callback(&mut self, handler: u32, id: u32, event: u32) -> u32 {
        self.calls.push(Call::Callback(handler, id, event));
        if let Some(queue) = self.callback_queue.take() {
            self.queue = queue;
        }
        if let Some((parent, vtable)) = self.callback_vtable.take() {
            self.vtables.insert(parent, vtable);
        }
        if let Some((scene, flag)) = self.reenter.take() {
            let result = delete_game_object_87e0(self, scene, flag);
            self.calls.push(Call::Nested(scene, result));
        }
        self.callback_result
    }
    fn unregister(&mut self, queue: u32, scene: u32) -> u32 {
        self.calls
            .push(Call::Unregister(queue, scene, self.unregister_result));
        self.unregister_result
    }
    fn release(&mut self, scene: u32) -> u32 {
        let result = self.releases[&scene];
        self.calls.push(Call::Release(scene, result));
        result
    }
}

fn controlled_step(
    ctx: &mut Context,
    scene: u32,
    flag: u32,
    count: u32,
    first: [u32; 4],
    eax: u32,
    calls: &[Call],
) {
    ctx.calls.clear();
    let delay = ctx.delay;
    assert_eq!(delete_game_object_87e0(ctx, scene, flag), eax);
    let mut slots = [0; 48];
    slots[..4].copy_from_slice(&first);
    assert_eq!(ctx.slots, slots);
    assert_eq!(ctx.count, count);
    assert_eq!(ctx.delay, delay);
    assert_eq!(ctx.external_calls(), calls);
}

#[test]
fn controlled_native_checkpoints() {
    // tools/oracle/world_delete.cpp, s7m32-delete-review/world_delete.log, OK 12.
    use Call::*;
    let tail = [0x31415926, 0x27182818];
    let mut slots = [0; 48];
    slots[2..4].copy_from_slice(&tail);
    let mut ctx = Context::new(slots, 0, 1, 3, 1);
    controlled_step(&mut ctx, 1, 0, 1, [1, 0, tail[0], tail[1]], 1, &[]);
    controlled_step(&mut ctx, 2, 0, 2, [1, 2, tail[0], tail[1]], 1, &[]);
    controlled_step(&mut ctx, 2, 0, 2, [1, 2, tail[0], tail[1]], 1, &[]);
    ctx.scene(2, &[0, 0], 0, 0x5a22);
    controlled_step(
        &mut ctx,
        2,
        2,
        2,
        [1, 0, tail[0], tail[1]],
        0x5a22,
        &[Id(2, 0), Parent(2, 0), Id(2, 0), Release(2, 0x5a22)],
    );

    let id = 0x1500000c;
    ctx.delay = 0;
    ctx.queue = 0;
    ctx.scene(3, &[id, id, id], 0, 0x6733);
    controlled_step(
        &mut ctx,
        3,
        0,
        2,
        [1, 0, tail[0], tail[1]],
        0,
        &[
            Id(3, id),
            Id(3, id),
            Callback(3, id, 2),
            Parent(3, 0),
            Id(3, id),
        ],
    );
    ctx.queue = 1;
    ctx.unregister_result = 0x4455;
    ctx.scene(3, &[id, id, id], 0, 0x6733);
    controlled_step(
        &mut ctx,
        3,
        0,
        2,
        [1, 0, tail[0], tail[1]],
        0x6733,
        &[
            Id(3, id),
            Id(3, id),
            Callback(3, id, 2),
            Parent(3, 0),
            Id(3, id),
            Unregister(1, 3, 0x4455),
            Release(3, 0x6733),
        ],
    );
    ctx.scene(1, &[0, 0], 0, 0x1111);
    ctx.scene(3, &[id, id, id], 0, 0x6733);
    ctx.reenter = Some((1, 1));
    controlled_step(
        &mut ctx,
        3,
        0,
        2,
        [0, 0, tail[0], tail[1]],
        0x6733,
        &[
            Id(3, id),
            Id(3, id),
            Callback(3, id, 2),
            Id(1, 0),
            Parent(1, 0),
            Id(1, 0),
            Release(1, 0x1111),
            Nested(1, 0x1111),
            Parent(3, 0),
            Id(3, id),
            Unregister(1, 3, 0x4455),
            Release(3, 0x6733),
        ],
    );
    ctx.scene(3, &[id, id], 0, 0x6733);
    ctx.handler = 0;
    controlled_step(
        &mut ctx,
        3,
        0,
        2,
        [0, 0, tail[0], tail[1]],
        0x6733,
        &[
            Id(3, id),
            Parent(3, 0),
            Id(3, id),
            Unregister(1, 3, 0x4455),
            Release(3, 0x6733),
        ],
    );
    ctx.handler = 3;
    ctx.scene(4, &[id, 0x1500001c, 0], 0, 0x7844);
    ctx.ids.get_mut(&4).unwrap()[1].1 = Some(7);
    controlled_step(
        &mut ctx,
        4,
        1,
        2,
        [0, 0, tail[0], tail[1]],
        0x7844,
        &[
            Id(4, id),
            Id(4, 0x1500001c),
            Callback(7, 0x1500001c, 2),
            Parent(4, 0),
            Id(4, 0),
            Release(4, 0x7844),
        ],
    );
    assert_eq!(ctx.handler, 7);
    ctx.handler = 3;
    ctx.scene(3, &[id, id, id], 0, 0x6733);
    ctx.callback_queue = Some(0);
    controlled_step(
        &mut ctx,
        3,
        1,
        2,
        [0, 0, tail[0], tail[1]],
        0,
        &[
            Id(3, id),
            Id(3, id),
            Callback(3, id, 2),
            Parent(3, 0),
            Id(3, id),
        ],
    );
    assert_eq!(ctx.queue, 0);
    ctx.count = 0;
    ctx.delay = 0x80000001;
    controlled_step(&mut ctx, 1, 0, 1, [1, 0, tail[0], tail[1]], 0x80000001, &[]);
    controlled_step(&mut ctx, 1, 0, 1, [1, 0, tail[0], tail[1]], 0, &[]);
}

#[test]
fn signed_scan_and_raw_delay() {
    use Call::*;
    let mut slots = [0; 48];
    slots[..3].copy_from_slice(&[7, 7, 9]);
    let mut ctx = Context::new(slots, 3, 0x80000001, 0, 0);
    ctx.scene(7, &[0, 0], 0, 0x44);
    assert_eq!(delete_game_object_87e0(&mut ctx, 7, 9), 0x44);
    slots[0] = 0;
    assert_eq!(ctx.slots, slots);
    assert_eq!(ctx.count, 3);
    assert_eq!(
        ctx.calls,
        [
            Count(3),
            Pending(0, 7),
            SetPending(0, 0),
            Id(7, 0),
            Parent(7, 0),
            Id(7, 0),
            Release(7, 0x44)
        ]
    );

    ctx.calls.clear();
    ctx.count = 0x80000000;
    ctx.scene(8, &[0, 0], 0, 0x55);
    ctx.delay = 0;
    assert_eq!(delete_game_object_87e0(&mut ctx, 8, 0), 0x55);
    assert_eq!(
        ctx.calls,
        [
            Count(0x80000000),
            Delay(0),
            Id(8, 0),
            Parent(8, 0),
            Id(8, 0),
            Release(8, 0x55)
        ]
    );
    assert_eq!(ctx.slots, slots);
    assert_eq!(ctx.count, 0x80000000);

    ctx.calls.clear();
    ctx.count = 2;
    ctx.delay = 0x80000001;
    assert_eq!(delete_game_object_87e0(&mut ctx, 8, 0), 0x80000001);
    slots[2] = 8;
    assert_eq!(ctx.slots, slots);
    assert_eq!(ctx.count, 3);
    assert_eq!(
        ctx.calls,
        [
            Count(2),
            Pending(0, 0),
            Pending(1, 7),
            Delay(0x80000001),
            SetPending(2, 8),
            SetCount(3)
        ]
    );
}

#[test]
fn parent_vtable_is_read_after_callback() {
    use Call::*;
    let mut ctx = Context::new([0; 48], 0, 0, 5, 0);
    ctx.scene(10, &[1, 2, 0], 20, 0x1234);
    ctx.vtables.insert(20, 0x100);
    ctx.callback_vtable = Some((20, 0x200));
    ctx.detach_result = 9;
    assert_eq!(delete_game_object_87e0(&mut ctx, 10, 1), 0x1234);
    assert_eq!(
        ctx.external_calls(),
        [
            Id(10, 1),
            Id(10, 2),
            Callback(5, 2, 2),
            Parent(10, 20),
            ParentVtable(20, 0x200),
            Detach(20, 10, 0x200, 9),
            Id(10, 0),
            Release(10, 0x1234)
        ]
    );
    assert_eq!(ctx.slots, [0; 48]);
}

#[derive(Debug)]
struct Marker {
    name: String,
    line: usize,
    fields: BTreeMap<String, u32>,
    words: Vec<u32>,
    rows: Vec<(u32, usize)>,
}

impl Marker {
    fn field(&self, name: &str) -> u32 {
        *self
            .fields
            .get(name)
            .unwrap_or_else(|| panic!("line {} {} lacks {name}", self.line, self.name))
    }
}

fn hex_fields(line: &str) -> BTreeMap<String, u32> {
    line.split_ascii_whitespace()
        .filter_map(|word| {
            let (name, value) = word.split_once('=')?;
            Some((name.to_owned(), u32::from_str_radix(value, 16).ok()?))
        })
        .collect()
}

fn dump_words(lines: &[&str], start: usize) -> (Vec<u32>, Vec<(u32, usize)>) {
    let mut result = Vec::new();
    let mut rows = Vec::new();
    for line in &lines[start..] {
        let words: Vec<_> = line.split_ascii_whitespace().collect();
        if !(2..=5).contains(&words.len())
            || words
                .iter()
                .any(|w| w.len() != 8 || !w.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            break;
        }
        rows.push((u32::from_str_radix(words[0], 16).unwrap(), words.len() - 1));
        result.extend(
            words[1..]
                .iter()
                .map(|w| u32::from_str_radix(w, 16).unwrap()),
        );
    }
    (result, rows)
}

fn native_records(bytes: &[u8]) -> Vec<Vec<Marker>> {
    let text = String::from_utf8_lossy(bytes);
    let lines: Vec<_> = text.lines().collect();
    let world = lines
        .iter()
        .take_while(|line| !line.starts_with("==WINDOW_START"))
        .filter_map(|line| line.strip_prefix("==ARM World3D base="))
        .last()
        .map(|base| u32::from_str_radix(base.split_ascii_whitespace().next().unwrap(), 16).unwrap())
        .expect("World3D base");
    let mut records: Vec<Vec<Marker>> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    let mut split_headers = 0;
    let mut max_depth = 0;
    let mut nested_releases = 0;
    let pending_base = world.wrapping_add(0x1525c8);
    for (i, &line) in lines.iter().enumerate() {
        let Some(name) = line
            .split_ascii_whitespace()
            .next()
            .and_then(|s| s.strip_prefix("=="))
        else {
            continue;
        };
        if !matches!(
            name,
            "DEL87E0"
                | "DEFER"
                | "DELCHECK"
                | "DELCB"
                | "EVENT"
                | "DEL885E"
                | "DEL8864"
                | "PUNLINK"
                | "PUNLINKED"
                | "DEL8876"
                | "UNREG"
                | "DEL888A"
                | "DELREL"
                | "DEL8891"
        ) {
            continue;
        }
        let mut dump_start = i + 1;
        let header = if name == "DEL87E0" && line.contains("f=***") {
            split_headers += 1;
            assert_eq!(i + 1, 7605);
            dump_start += 1;
            format!("{}{}", line.split("***").next().unwrap(), lines[i + 1])
        } else {
            line.to_owned()
        };
        let fields = hex_fields(&header);
        if name == "EVENT" && fields.get("ret") != Some(&world.wrapping_add(0x885b)) {
            continue;
        }
        if name == "UNREG" && fields.get("ret") != Some(&world.wrapping_add(0x888a)) {
            continue;
        }
        let (words, rows) = if matches!(name, "DEL87E0" | "DEFER" | "DELCB" | "PUNLINK" | "UNREG") {
            dump_words(&lines, dump_start)
        } else {
            (Vec::new(), Vec::new())
        };
        if name == "DEL87E0" {
            assert_eq!(words.len(), 55, "line {}", i + 1);
            let scene = fields["o"];
            let mut expected = vec![(scene, 4), (scene.wrapping_add(16), 3)];
            expected.extend((0..12).map(|n| (pending_base.wrapping_add(n * 16), 4)));
            assert_eq!(rows, expected, "line {}", i + 1);
        } else if name == "DEFER" {
            assert_eq!(words.len(), 48, "line {}", i + 1);
            let expected: Vec<_> = (0..12)
                .map(|n| (pending_base.wrapping_add(n * 16), 4))
                .collect();
            assert_eq!(rows, expected, "line {}", i + 1);
        }
        let mark = Marker {
            name: name.to_owned(),
            line: i + 1,
            fields,
            words,
            rows,
        };
        if name == "DEL87E0" {
            if let Some(&parent) = stack.last() {
                assert_eq!(
                    records[parent].last().unwrap().name,
                    "DELREL",
                    "line {}",
                    i + 1
                );
                nested_releases += 1;
            }
            stack.push(records.len());
            records.push(vec![mark]);
            max_depth = max_depth.max(stack.len());
            continue;
        }
        let frame = *stack.last().expect("marker outside deletion");
        if name == "EVENT" {
            assert_eq!(
                records[frame].last().unwrap().name,
                "DELCB",
                "line {}",
                i + 1
            );
        } else {
            let entry = &records[frame][0];
            let scene = entry.field("o");
            assert_eq!(mark.field("o"), scene, "line {}", i + 1);
            let sp = entry.field("sp");
            match name {
                "DELCB" => {
                    assert_eq!(
                        mark.rows,
                        [(sp.wrapping_sub(12), 4), (sp.wrapping_add(4), 2)]
                    );
                    assert_eq!(&mark.words[..2], &[mark.field("id"), 2]);
                }
                "PUNLINK" => {
                    assert_eq!(mark.field("sp"), sp.wrapping_sub(12));
                    assert_eq!(
                        mark.rows,
                        [(sp.wrapping_sub(12), 4), (sp.wrapping_add(4), 1)]
                    );
                    assert_eq!(&mark.words[..2], &[mark.field("p"), scene]);
                }
                "UNREG" => {
                    assert_eq!(mark.rows[0], (sp.wrapping_sub(16), 3));
                    assert_eq!(
                        &mark.words[..3],
                        &[mark.field("ret"), mark.field("s"), scene]
                    );
                    assert_eq!(mark.rows[1], (scene, 4));
                    assert_eq!(mark.rows[2], (scene.wrapping_add(16), 3));
                }
                _ => {}
            }
        }
        records[frame].push(mark);
        if matches!(name, "DEFER" | "DEL8891") {
            assert_eq!(stack.pop(), Some(frame), "return at {}", i + 1);
        }
    }
    assert!(stack.is_empty(), "unclosed deletion calls");
    assert_eq!(split_headers, 1);
    assert_eq!(max_depth, 3);
    assert_eq!(nested_releases, 27);
    assert_eq!(records.len(), 175);
    records
}

fn one<'a>(record: &'a [Marker], name: &str) -> &'a Marker {
    let mut found = record.iter().filter(|m| m.name == name);
    let mark = found
        .next()
        .unwrap_or_else(|| panic!("missing {name} in {record:?}"));
    assert!(found.next().is_none(), "duplicate {name} at {}", mark.line);
    mark
}

fn check_native(record: &[Marker], stats: &mut [usize; 6]) {
    use Call::*;
    let entry = &record[0];
    let scene = entry.field("o");
    let flag = entry.field("opt");
    let count = entry.field("pending");
    let delay = entry.field("delay");
    let handler = entry.field("cb");
    let slots: [u32; 48] = entry.words[7..].try_into().unwrap();
    let mut ctx = Context::new(slots, count, delay, handler, entry.field("q"));
    let mut expected = vec![Count(count)];
    assert!((count as i32) >= 0 && count <= 48, "line {}", entry.line);
    for index in 0..count {
        assert_ne!(
            slots[index as usize], scene,
            "duplicate at line {}",
            entry.line
        );
        expected.push(Pending(index, slots[index as usize]));
    }
    stats[0] += 1;
    if record[1].name == "DEFER" {
        assert_eq!(record.len(), 2);
        assert_eq!(flag, 0);
        assert_ne!(delay, 0);
        let deferred = &record[1];
        expected.extend([Delay(delay), SetPending(count, scene), SetCount(count + 1)]);
        let eax = delete_game_object_87e0(&mut ctx, scene, flag);
        assert_eq!(eax, deferred.field("eax"), "line {}", entry.line);
        assert_eq!(ctx.count, deferred.field("pending"));
        assert_eq!(ctx.slots.as_slice(), deferred.words.as_slice());
        assert_eq!(ctx.delay, deferred.field("delay"));
        assert_eq!(ctx.handler, deferred.field("cb"));
        assert_eq!(ctx.queue, deferred.field("q"));
        assert_eq!(ctx.calls, expected, "line {}", entry.line);
        stats[1] += 1;
        return;
    }

    assert_eq!(flag, 1);
    let first = one(record, "DELCHECK").field("id");
    let parent = one(record, "DEL8864").field("eax");
    let last = one(record, "DEL8876");
    let last_id = last.field("eax");
    let released = one(record, "DEL8891").field("eax");
    // The trace observes the target. The external virtual implementation is
    // outside this dispatcher replay.
    assert_ne!(one(record, "DELREL").field("call"), 0);
    let mut names = vec!["DEL87E0", "DELCHECK"];
    let mut ids = vec![first];
    expected.push(Id(scene, first));
    if first != 0 {
        expected.push(Handler(handler));
        if handler != 0 {
            let callback = one(record, "DELCB");
            let second = callback.field("id");
            let event = one(record, "EVENT");
            assert_eq!(event.field("id"), second);
            assert_eq!(event.field("event"), 2);
            assert_eq!(callback.field("cb"), handler);
            ids.push(second);
            expected.extend([
                Id(scene, second),
                Handler(handler),
                Callback(handler, second, 2),
            ]);
            names.extend(["DELCB", "EVENT"]);
            ctx.callback_result = one(record, "DEL885E").field("eax");
            stats[2] += 1;
        }
    }
    names.extend(["DEL885E", "DEL8864"]);
    expected.push(Parent(scene, parent));
    let detached = one(record, "PUNLINKED").field("eax");
    if parent != 0 {
        let unlink = one(record, "PUNLINK");
        assert_eq!(unlink.field("p"), parent);
        assert_ne!(unlink.field("call"), 0);
        let vtable = unlink.field("vt");
        ctx.vtables.insert(parent, vtable);
        ctx.detach_result = detached;
        expected.extend([
            ParentVtable(parent, vtable),
            Detach(parent, scene, vtable, detached),
        ]);
        names.push("PUNLINK");
        stats[3] += 1;
    }
    names.extend(["PUNLINKED", "DEL8876"]);
    ids.push(last_id);
    expected.push(Id(scene, last_id));
    if last_id != 0 {
        let queue = last.field("q");
        assert_ne!(queue, 0, "unobserved null queue at line {}", entry.line);
        expected.push(Queue(queue));
        let unregister = one(record, "UNREG");
        assert_eq!(unregister.field("s"), queue);
        assert_eq!(unregister.field("o"), scene);
        ctx.unregister_result = one(record, "DEL888A").field("eax");
        expected.push(Unregister(queue, scene, ctx.unregister_result));
        names.push("UNREG");
        stats[4] += 1;
    }
    names.extend(["DEL888A", "DELREL", "DEL8891"]);
    assert_eq!(
        record.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(),
        names,
        "line {}",
        entry.line
    );
    ctx.scene(scene, &ids, parent, released);
    expected.push(Release(scene, released));
    assert_eq!(
        delete_game_object_87e0(&mut ctx, scene, flag),
        released,
        "line {}",
        entry.line
    );
    let end = one(record, "DEL8891");
    assert_eq!(ctx.count, end.field("pending"));
    assert_eq!(ctx.delay, end.field("delay"));
    assert_eq!(ctx.handler, end.field("cb"));
    assert_eq!(ctx.queue, end.field("q"));
    // The immediate return marker has no 48-slot dump. This checks only the
    // isolated context's invariant, not a native post-call snapshot.
    assert_eq!(ctx.slots, slots, "line {}", entry.line);
    assert_eq!(ctx.calls, expected, "line {}", entry.line);
    assert!(ctx.ids[&scene].is_empty());
    stats[5] += 1;
}

#[test]
#[ignore = "requires the saved S7m32 native.log"]
fn autodemo_native_replay() {
    let path = std::env::var_os("FPARKAN_S7M32_NATIVE").expect("FPARKAN_S7M32_NATIVE");
    let bytes = std::fs::read(path).unwrap();
    let records = native_records(&bytes);
    let mut stats = [0; 6];
    for record in &records {
        check_native(record, &mut stats);
    }
    assert_eq!(stats, [175, 55, 24, 29, 24, 120]);
}
