use std::collections::{BTreeMap, VecDeque};

use super::super::DeletionContext;
use super::{drain_pending_13a6c, DrainContext, SweepDelta};
use crate::game_time::GameTime;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Call {
    Count(u32),
    SetCount(u32),
    Slot(u32, u32),
    SetDelay(u32),
    Id(u32, u32),
    Parent(u32, u32),
    Detach(u32, u32),
    Callback(u32, u32, u32),
    Unregister(u32, u32),
    Release(u32),
    Last(i32),
    Lo(u32),
    Hi(u32),
    Nested(SweepDelta),
}

struct Context {
    slots: [u32; 48],
    count: u32,
    delay: u32,
    handler: u32,
    queue: u32,
    ids: BTreeMap<u32, VecDeque<u32>>,
    parents: BTreeMap<u32, u32>,
    last: i32,
    lo: u32,
    hi: u32,
    // A callback can change the current slot and reenter the sweep.
    reenter: Option<u32>,
    calls: Vec<Call>,
}

impl Context {
    fn new() -> Self {
        Self {
            slots: [0; 48],
            count: 0,
            delay: 1,
            handler: 0,
            queue: 0,
            ids: BTreeMap::new(),
            parents: BTreeMap::new(),
            last: 0,
            lo: 0,
            hi: 0,
            reenter: None,
            calls: Vec::new(),
        }
    }

    fn scene(&mut self, scene: u32, ids: &[u32], parent: u32) {
        self.ids.insert(scene, ids.iter().copied().collect());
        self.parents.insert(scene, parent);
    }

    fn external(&self) -> Vec<Call> {
        self.calls
            .iter()
            .filter(|call| {
                matches!(
                    call,
                    Call::Id(..)
                        | Call::Parent(..)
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
        let scene = self.slots[index as usize];
        self.calls.push(Call::Slot(index, scene));
        scene
    }
    fn set_pending(&mut self, _: u32, _: u32) {
        panic!("unexpected slot write")
    }
    fn delay(&mut self) -> u32 {
        self.delay
    }
    fn handler(&mut self) -> u32 {
        self.handler
    }
    fn queue(&mut self) -> u32 {
        self.queue
    }
    fn get_id(&mut self, scene: u32) -> u32 {
        let id = self
            .ids
            .get_mut(&scene)
            .expect("unknown scene")
            .pop_front()
            .expect("unexpected ID call");
        self.calls.push(Call::Id(scene, id));
        id
    }
    fn get_parent(&mut self, scene: u32) -> u32 {
        let parent = self.parents[&scene];
        self.calls.push(Call::Parent(scene, parent));
        parent
    }
    fn parent_vtable(&mut self, _: u32) -> u32 {
        panic!("unexpected parent vtable access")
    }
    fn detach(&mut self, _: u32, _: u32, _: u32) -> u32 {
        panic!("unexpected direct detach")
    }
    fn callback(&mut self, handler: u32, id: u32, event: u32) -> u32 {
        self.calls.push(Call::Callback(handler, id, event));
        if let Some(scene) = self.reenter.take() {
            self.slots[0] = 0;
            self.handler = 0;
            let delta = drain_pending_13a6c(self);
            self.calls.push(Call::Nested(delta));
            self.slots[0] = scene;
            self.count = 1;
        }
        0
    }
    fn unregister(&mut self, queue: u32, scene: u32) -> u32 {
        self.calls.push(Call::Unregister(queue, scene));
        0
    }
    fn release(&mut self, scene: u32) -> u32 {
        self.calls.push(Call::Release(scene));
        0
    }
}

impl DrainContext for Context {
    fn set_delay(&mut self, delay: u32) {
        self.calls.push(Call::SetDelay(delay));
        self.delay = delay;
    }
    fn detach_pending(&mut self, parent: u32, scene: u32) -> u32 {
        self.calls.push(Call::Detach(parent, scene));
        0
    }
    fn last_sweep_word(&mut self) -> i32 {
        self.calls.push(Call::Last(self.last));
        self.last
    }
    fn clock_lo(&mut self) -> u32 {
        self.calls.push(Call::Lo(self.lo));
        self.lo
    }
    fn clock_hi(&mut self) -> u32 {
        self.calls.push(Call::Hi(self.hi));
        self.hi
    }
}

#[test]
fn signed_stamp_and_sbb_flags() {
    use Call::*;
    for (last, lo, hi, low, high, high_overflow) in [
        (-1, 0, 0, 1, 0, false),
        (-1, u32::MAX, 0, 0, 1, false),
        (1, 0, 0, u32::MAX, u32::MAX, false),
        (1, 1, 0x80000000, 0, 0x80000000, false),
        (1, 0, 0x80000000, u32::MAX, 0x7fffffff, true),
        (-1, 0, 0x7fffffff, 1, 0x7fffffff, false),
        (-1, u32::MAX, 0x7fffffff, 0, 0x80000000, true),
        (i32::MIN, 0, 0, 0x80000000, 0, false),
        (i32::MIN, u32::MAX, 0, 0x7fffffff, 1, false),
    ] {
        let mut ctx = Context::new();
        (ctx.last, ctx.lo, ctx.hi) = (last, lo, hi);
        assert_eq!(
            drain_pending_13a6c(&mut ctx),
            SweepDelta {
                low,
                high,
                high_overflow
            }
        );
        assert_eq!(
            ctx.calls,
            [
                Count(0),
                SetDelay(0),
                Last(last),
                Lo(lo),
                Hi(hi),
                SetCount(0)
            ]
        );
    }
}

#[test]
fn signed_sweep_due_branches_and_low_threshold() {
    use super::SweepDelta as D;
    assert!(!D {
        low: 0xffff_ffff,
        high: 0x8000_0000,
        high_overflow: false
    }
    .due_13b30());
    assert!(D {
        low: 0,
        high: 1,
        high_overflow: false
    }
    .due_13b30());
    assert!(!D {
        low: 0,
        high: 1,
        high_overflow: true
    }
    .due_13b30());
    assert!(!D {
        low: 0x4e20,
        high: 0,
        high_overflow: false
    }
    .due_13b30());
    assert!(D {
        low: 0x4e21,
        high: 0,
        high_overflow: false
    }
    .due_13b30());
    assert!(D {
        low: 0x4e21,
        high: 1,
        high_overflow: true
    }
    .due_13b30());
}

#[test]
fn sweep_reloads_slots_after_reentry_and_count_after_each_slot() {
    use Call::*;
    let mut ctx = Context::new();
    ctx.slots[..3].copy_from_slice(&[1, 0, 3]);
    ctx.count = 3;
    ctx.handler = 8;
    ctx.queue = 9;
    ctx.reenter = Some(2);
    ctx.scene(1, &[11, 12], 0);
    // The nested sweep sees a tombstone at slot zero and handles scene 3.
    // The callback then installs scene 2 in the current slot for the outer sweep.
    ctx.scene(2, &[0], 0);
    ctx.scene(3, &[0, 0], 0);
    let zero = SweepDelta {
        low: 0,
        high: 0,
        high_overflow: false,
    };
    assert_eq!(drain_pending_13a6c(&mut ctx), zero);
    assert_eq!(
        ctx.external(),
        [
            Id(1, 11),
            Id(1, 12),
            Callback(8, 12, 2),
            Id(3, 0),
            Parent(3, 0),
            Id(3, 0),
            Release(3),
            Nested(zero),
            Parent(2, 0),
            Id(2, 0),
            Release(2),
        ]
    );
    assert_eq!(ctx.count, 0);
    assert_eq!(ctx.delay, 0);
    assert_eq!(&ctx.slots[..3], &[2, 0, 3]);
    assert_eq!(
        &ctx.calls[ctx.calls.len() - 5..],
        &[Count(1), Last(0), Lo(0), Hi(0), SetCount(0)]
    );
}

#[test]
fn tombstones_and_null_queue_fault() {
    use Call::*;
    let mut ctx = Context::new();
    ctx.count = 2;
    ctx.slots[1] = 5;
    ctx.scene(5, &[0, 6], 0);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        drain_pending_13a6c(&mut ctx)
    }));
    assert!(result.is_err());
    let panic = result.unwrap_err();
    let message = panic
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| panic.downcast_ref::<&str>().copied())
        .unwrap_or("");
    assert!(message.contains("World3D.dll RVA 0x13af2: access to unmapped read address 0x0"));
    assert_eq!(ctx.external(), [Id(5, 0), Parent(5, 0), Id(5, 6)]);
    assert_eq!(ctx.calls.last(), Some(&Slot(1, 5)));
    assert_eq!(ctx.count, 2);
    assert_eq!(ctx.delay, 0);
}

#[derive(Debug)]
struct Marker {
    name: String,
    fields: BTreeMap<String, u32>,
    rows: Vec<(u32, Vec<u32>)>,
}

impl Marker {
    fn field(&self, name: &str) -> u32 {
        *self
            .fields
            .get(name)
            .unwrap_or_else(|| panic!("{} missing {name}", self.name))
    }

    fn dump(&self, count: usize) -> Vec<u32> {
        let address = self.rows.first().expect("missing debugger dump").0;
        self.dump_at(address, count)
    }

    fn dump_at(&self, address: u32, count: usize) -> Vec<u32> {
        let mut words = Vec::new();
        let first = self
            .rows
            .iter()
            .position(|(at, _)| *at == address)
            .unwrap_or_else(|| panic!("{} missing dump at {address:08x}", self.name));
        let mut address = address;
        for (at, row) in &self.rows[first..] {
            assert_eq!(*at, address, "noncontiguous {} dump", self.name);
            words.extend(row);
            if words.len() >= count {
                words.truncate(count);
                return words;
            }
            address = address.wrapping_add(4 * row.len() as u32);
        }
        panic!("short {} dump: {} of {count}", self.name, words.len());
    }
}

fn dump_row(line: &str) -> Option<(u32, Vec<u32>)> {
    let mut fields = line.split_whitespace();
    let address = fields.next()?;
    if address.len() != 8 || !address.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let words: Vec<_> = fields.collect();
    if words.is_empty()
        || words.len() > 4
        || words
            .iter()
            .any(|w| w.len() != 8 || !w.bytes().all(|c| c.is_ascii_hexdigit()))
    {
        return None;
    }
    Some((
        u32::from_str_radix(address, 16).unwrap(),
        words
            .iter()
            .map(|w| u32::from_str_radix(w, 16).unwrap())
            .collect(),
    ))
}

fn native_frames(text: &str) -> Vec<Vec<Marker>> {
    let relevant = [
        "PREQUEUE",
        "TICK",
        "TICKTIME",
        "TICKSET",
        "POSTQUEUE",
        "DRAIN",
        "DCHECK",
        "DCB",
        "EVENT",
        "DPARENT",
        "DUNLINKED",
        "UNREG",
        "DREL",
        "DRET",
        "DRESET",
        "END139A0",
    ];
    let lines: Vec<_> = text.lines().collect();
    let mut frames: Vec<Vec<Marker>> = Vec::new();
    let mut active = false;
    for (index, line) in lines.iter().enumerate() {
        let Some(rest) = line.strip_prefix("==") else {
            continue;
        };
        let mut tokens = rest.split_whitespace();
        let Some(name) = tokens.next() else { continue };
        if !relevant.contains(&name) {
            continue;
        }
        if name == "PREQUEUE" {
            frames.push(Vec::new());
            active = true;
        }
        if !active {
            continue;
        }
        let fields: BTreeMap<_, _> = tokens
            .filter_map(|word| {
                let (key, value) = word.split_once('=')?;
                let value = if key == "f" {
                    value.parse::<u32>().ok()?
                } else {
                    u32::from_str_radix(value, 16).ok()?
                };
                Some((key.to_owned(), value))
            })
            .collect();
        let rows = lines[index + 1..]
            .iter()
            .map_while(|line| dump_row(line))
            .collect();
        frames.last_mut().unwrap().push(Marker {
            name: name.to_owned(),
            fields,
            rows,
        });
        if name == "END139A0" {
            active = false;
        }
    }
    assert!(!active, "unterminated native frame");
    frames
}

fn unique<'a>(frame: &'a [Marker], name: &str) -> &'a Marker {
    let mut found = frame.iter().filter(|marker| marker.name == name);
    let result = found.next().unwrap_or_else(|| panic!("missing {name}"));
    assert!(found.next().is_none(), "duplicate {name}");
    result
}

fn check_clock(frame: &[Marker], base: u32) {
    let before = unique(frame, "TICKTIME");
    let after = unique(frame, "TICKSET");
    let post = unique(frame, "POSTQUEUE");
    // dd world+795140 L6, in little-endian DWORD order.
    let words = before.dump_at(base.wrapping_add(0x795140), 6);
    let pair = |i| u64::from(words[i]) | (u64::from(words[i + 1]) << 32);
    let mut clock = GameTime {
        mode: before.field("mode"),
        game_ms: before.field("ms"),
        paused_ms: pair(2),
        pause_start: pair(4),
        clock_ms: u64::from(before.field("lo")) | (u64::from(before.field("hi")) << 32),
        offset_ms: pair(0),
        last_sweep_ms: 0,
    };
    assert_eq!(clock.pause_start, 0);
    clock.queue_clock_6bf0(before.field("os"));
    assert_eq!(after.field("eax"), clock.clock_ms as u32);
    assert_eq!(after.field("ecx"), (clock.clock_ms >> 32) as u32);
    for native in [after, post] {
        assert_eq!(clock.mode, native.field("mode"));
        assert_eq!(clock.game_ms, native.field("ms"));
        assert_eq!(clock.clock_ms as u32, native.field("lo"));
        assert_eq!((clock.clock_ms >> 32) as u32, native.field("hi"));
    }
    assert_eq!(after.dump_at(base.wrapping_add(0x795140), 6), words);
}

#[test]
#[ignore = "requires the saved S7m32 native.log"]
fn autodemo_sweep_and_queue_clock_replay() {
    use Call::*;
    let path = std::env::var_os("FPARKAN_S7M32_NATIVE").expect("FPARKAN_S7M32_NATIVE");
    let raw = std::fs::read(path).unwrap();
    let text = String::from_utf8_lossy(&raw);
    let before_window = text
        .split_once("==WINDOW_START ")
        .expect("missing window start")
        .0;
    let base = before_window
        .lines()
        .filter_map(|line| line.strip_prefix("==ARM World3D base="))
        .map(|value| u32::from_str_radix(value.trim(), 16).unwrap())
        .last()
        .expect("missing World3D base");
    let pending_address = base.wrapping_add(0x1525c8);
    let frames = native_frames(&text);
    let mut nonempty = 0;
    let mut releases = 0;
    let mut previous_slots = None;
    for frame in &frames {
        let pre = unique(frame, "PREQUEUE");
        let tick = unique(frame, "TICK");
        let post = unique(frame, "POSTQUEUE");
        let reset = unique(frame, "DRESET");
        let end = unique(frame, "END139A0");
        let number = pre.field("f");
        for marker in frame {
            // Other game code can emit EVENT and UNREG during this interval.
            if marker.name != "EVENT" && marker.name != "UNREG" {
                assert_eq!(marker.field("f"), number);
            }
        }
        assert_eq!(tick.field("ret"), base.wrapping_add(0x13a6c));
        check_clock(frame, base);
        let count = post.field("pending");
        assert_eq!(reset.field("n"), count);
        assert_eq!(reset.field("pending"), count);
        assert_eq!(reset.field("delay"), 0);
        assert_eq!(end.field("pending"), 0);
        assert_eq!(end.field("delay"), 0);
        nonempty += usize::from(count != 0);
        if let Some(previous) = previous_slots.take() {
            assert_eq!(pre.dump_at(pending_address, 48), previous);
        }
        let slots = post.dump_at(pending_address, 48);
        assert_eq!(reset.dump_at(pending_address, 48), slots);
        previous_slots = Some(slots.clone());
        let drains: Vec<_> = frame
            .iter()
            .enumerate()
            .filter(|(_, m)| m.name == "DRAIN")
            .collect();
        assert_eq!(drains.len(), count as usize);
        let mut ctx = Context::new();
        ctx.slots.copy_from_slice(&slots);
        ctx.count = count;
        ctx.delay = post.field("delay");
        ctx.handler = post.field("cb");
        ctx.queue = post.field("q");
        ctx.lo = post.field("lo");
        ctx.hi = post.field("hi");
        // last_sweep_word and the sweep's arithmetic return are absent from this capture.
        let mut expected = Vec::new();
        for (index, (start, drain)) in drains.iter().enumerate() {
            assert_eq!(drain.field("i"), index as u32);
            assert_eq!(drain.field("o"), slots[index]);
            assert_eq!(drain.field("eax"), count);
            assert_eq!(drain.dump_at(pending_address, 48), slots);
            assert_eq!(drain.field("delay"), 0);
            let segment = &frame[*start..];
            let stop = segment
                .iter()
                .position(|m| m.name == "DRET")
                .expect("missing DRET");
            let segment = &segment[..=stop];
            let order: Vec<_> = segment
                .iter()
                .filter_map(|m| match m.name.as_str() {
                    "DRAIN" | "DCHECK" | "DCB" | "DPARENT" | "DUNLINKED" | "DREL" | "DRET" => {
                        Some(m.name.as_str())
                    }
                    "EVENT" if m.field("ret") == base.wrapping_add(0x13ab2) => Some("EVENT"),
                    "UNREG" if m.field("ret") == base.wrapping_add(0x13af7) => Some("UNREG"),
                    _ => None,
                })
                .collect();
            assert_eq!(
                order,
                [
                    "DRAIN",
                    "DCHECK",
                    "DCB",
                    "EVENT",
                    "DPARENT",
                    "DUNLINKED",
                    "UNREG",
                    "DREL",
                    "DRET"
                ]
            );
            let scene = slots[index];
            let first = unique(segment, "DCHECK").field("eax");
            let cb = unique(segment, "DCB");
            let second = cb.field("eax");
            assert_eq!(cb.dump(2), [second, 2]);
            let parent = unique(segment, "DPARENT").field("eax");
            let third = unique(segment, "DUNLINKED").field("eax");
            let rel = unique(segment, "DREL");
            assert_eq!(rel.field("o"), scene);
            let ret = unique(segment, "DRET");
            assert_eq!(ret.field("o"), scene);
            assert_eq!(ret.field("i"), index as u32);
            assert_eq!(ret.field("eax"), 0);
            assert_ne!(first, 0);
            assert_ne!(parent, 0);
            assert_ne!(third, 0);
            let event = segment
                .iter()
                .find(|m| m.name == "EVENT" && m.field("ret") == base.wrapping_add(0x13ab2))
                .expect("missing callback event");
            assert_eq!(event.field("id"), second);
            assert_eq!(event.field("event"), 2);
            let unregister = segment
                .iter()
                .find(|m| m.name == "UNREG" && m.field("ret") == base.wrapping_add(0x13af7))
                .expect("missing unregister");
            assert_eq!(unregister.field("o"), scene);
            assert_eq!(unregister.field("s"), ctx.queue);
            ctx.scene(scene, &[first, second, third], parent);
            expected.extend([
                Id(scene, first),
                Id(scene, second),
                Callback(cb.field("cb"), second, 2),
                Parent(scene, parent),
                Detach(parent, scene),
                Id(scene, third),
                Unregister(ctx.queue, scene),
                Release(scene),
            ]);
            releases += 1;
        }
        drain_pending_13a6c(&mut ctx);
        assert_eq!(ctx.external(), expected, "native frame {number}");
        assert_eq!(ctx.count, end.field("pending"));
        assert_eq!(ctx.delay, end.field("delay"));
        assert_eq!(ctx.handler, end.field("cb"));
        assert_eq!(ctx.queue, end.field("q"));
        assert_eq!(ctx.slots.as_slice(), slots);
    }
    assert_eq!(frames.len(), 51);
    assert_eq!(nonempty, 24);
    assert_eq!(releases, 55);
}
