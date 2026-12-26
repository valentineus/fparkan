//! Replay the recorded event boundaries without loading the game. The capture
//! omits the settings pointer and binary80 payload, so neither is synthesized.

use super::*;
use std::path::PathBuf;

struct Mark {
    name: String,
    words: Vec<u32>,
    extra: Vec<(String, Vec<u32>)>,
}

impl Mark {
    fn extra<const N: usize>(&self, name: &str) -> [u32; N] {
        let mut found = self.extra.iter().filter(|(n, _)| n == name);
        let words = &found
            .next()
            .unwrap_or_else(|| panic!("{} missing {name}", self.name))
            .1;
        assert!(found.next().is_none(), "duplicate {name}");
        words.as_slice().try_into().unwrap()
    }

    fn cell(&self) -> Option<u32> {
        self.extra.iter().find(|(n, _)| n == "CELL").map(|(_, w)| {
            assert_eq!(w.len(), 1);
            w[0]
        })
    }

    fn fp(&self) -> [u32; 4] {
        self.words[1..5].try_into().unwrap()
    }

    fn step(&self, call: Call) -> ReplayStep {
        ReplayStep {
            call,
            fp: Some(self.fp()),
            cell: self.cell(),
            advance_status: false,
        }
    }
}

fn plain(call: Call) -> ReplayStep {
    ReplayStep {
        call,
        fp: None,
        cell: None,
        advance_status: false,
    }
}

fn parse(text: &str) -> Vec<Mark> {
    const MARKS: [&str; 12] = [
        "ENTRY",
        "ZERO_SHADE",
        "ZERO_SELECTOR",
        "ZERO_RETURN",
        "POSITIVE_BOUNDS",
        "POSITIVE_CACHE",
        "POSITIVE_SCAN",
        "POSITIVE_AF10",
        "POSITIVE_CLASS",
        "LIGHT",
        "POSITIVE_SETTINGS",
        "POSITIVE_RETURN",
    ];
    let mut marks: Vec<Mark> = vec![];
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let name = parts.next().unwrap();
        let words: Vec<u32> = parts.map(|w| u32::from_str_radix(w, 16).unwrap()).collect();
        if MARKS.contains(&name) {
            marks.push(Mark {
                name: name.into(),
                words,
                extra: vec![],
            });
        } else {
            marks
                .last_mut()
                .expect("data before first marker")
                .extra
                .push((name.into(), words));
        }
    }
    let names: Vec<_> = marks.iter().map(|m| m.name.as_str()).collect();
    let mut expected = vec![
        "ENTRY",
        "ZERO_SHADE",
        "ZERO_SELECTOR",
        "ZERO_RETURN",
        "ENTRY",
        "POSITIVE_BOUNDS",
        "POSITIVE_CACHE",
        "POSITIVE_SCAN",
        "POSITIVE_AF10",
        "POSITIVE_CLASS",
    ];
    expected.extend(["LIGHT"; 8]);
    expected.extend(["POSITIVE_SETTINGS", "POSITIVE_RETURN"]);
    assert_eq!(names, expected, "capture marker sequence");
    marks
}

fn host_at_entry(mark: &Mark) -> Host {
    let mut host = Host::default();
    host.interfaces = mark.extra("INTERFACES");
    host.root = mark.extra("ROOT");
    host.handles = mark.extra("LIGHT_HANDLES");
    let cache: [u32; 2] = mark.extra("CACHE");
    host.enabled = (cache[1] >> 8) as u8;
    host
}

fn check_owned_snapshot(host: &Host, mark: &Mark) {
    assert_eq!(
        host.interfaces,
        mark.extra::<10>("INTERFACES"),
        "{} interfaces",
        mark.name
    );
    assert_eq!(host.root, mark.extra::<16>("ROOT"), "{} root", mark.name);
    assert_eq!(
        host.handles,
        mark.extra::<8>("LIGHT_HANDLES"),
        "{} handles",
        mark.name
    );
    let cache: [u32; 2] = mark.extra("CACHE");
    assert_eq!(host.enabled, (cache[1] >> 8) as u8, "{} enabled", mark.name);
}

fn run_capture(payload: u32, entry: &Mark, host: &mut Host) -> u32 {
    let [cw, sw, tw, mxcsr] = entry.fp();
    assert_eq!((cw, tw), (0x007f, 0xffff));
    let mut stack = X87Stack::EMPTY;
    stack.status = sw.try_into().unwrap();
    stack.tags = tw.try_into().unwrap();
    let mut mxcsr = mxcsr;
    let mut cell = entry.cell().unwrap();
    let result = mesh_event_4_6fc0(
        payload,
        host,
        &mut SceneArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
            cell: &mut cell,
        },
    )
    .unwrap();
    assert!(
        host.replay.as_ref().unwrap().is_empty(),
        "unconsumed callbacks"
    );
    assert_eq!(stack.tags, 0xffff);
    result
}

fn load_marks() -> Vec<Mark> {
    let path = std::env::var_os("FPARKAN_ANIMESH_MESH_EVENT4_REPLAY")
        .map(PathBuf::from)
        .expect("set FPARKAN_ANIMESH_MESH_EVENT4_REPLAY to mesh-activation.tsv");
    parse(&std::fs::read_to_string(path).unwrap())
}

fn replay(marks: &[Mark]) {
    let (entry, shade, selector, returned) = (&marks[0], &marks[1], &marks[2], &marks[3]);
    assert_eq!((entry.words[0], entry.words[5]), (0, 0));
    let queries: [u32; 8] = shade.extra("QUERIES");
    let mesh = returned.words[5];
    assert_ne!(mesh, 0);
    assert_eq!(queries[1], mesh + 4);
    let interfaces: [u32; 10] = returned.extra("INTERFACES");
    assert_eq!(&interfaces[..8], &queries);
    let mut host = host_at_entry(entry);
    // The mesh identity is an opaque token for its unrecorded slot zero.
    host.primary = Some(mesh);
    host.query_values = queries.map(Some);
    host.shade = Some(shade.words[5]);
    host.shade_output = Some(interfaces[9]);
    host.scene_matrix = selector.extra("SELECTOR2");
    host.final_eax = returned.words[5];
    let mut steps = VecDeque::new();
    for query in [
        MeshPrimaryQuery::Q06,
        MeshPrimaryQuery::Q18,
        MeshPrimaryQuery::Q0d,
        MeshPrimaryQuery::Q0e,
        MeshPrimaryQuery::Q0a,
        MeshPrimaryQuery::Q16,
        MeshPrimaryQuery::Q204,
        MeshPrimaryQuery::Q13,
    ] {
        steps.push_back(plain(Call::Primary(mesh, query)));
    }
    steps.push_back(shade.step(Call::Shade));
    steps.push_back(plain(Call::StoreShade(host.shade)));
    steps.push_back(plain(Call::QueryShade(host.shade.unwrap())));
    steps.push_back(selector.step(Call::Copy(interfaces[0], 2)));
    steps.push_back(returned.step(Call::Final([0, 0xffff_fffe, u32::MAX, u32::MAX, u32::MAX])));
    host.replay = Some(steps);
    assert_eq!(run_capture(0, entry, &mut host), returned.words[5]);
    check_owned_snapshot(&host, returned);

    let entry = &marks[4];
    let (bounds, cache, scan, refreshed, class) =
        (&marks[5], &marks[6], &marks[7], &marks[8], &marks[9]);
    let settings = &marks[18];
    let returned = &marks[19];
    let payload = entry.words[5];
    assert!(payload != 0 && entry.words[0] == 1);
    for mark in [cache, scan, refreshed, class] {
        assert_eq!(mark.fp(), bounds.fp(), "{} changed FP state", mark.name);
        if let Some(cell) = mark.cell() {
            assert_eq!(Some(cell), bounds.cell(), "{} changed Ngi cell", mark.name);
        }
    }
    for mark in [bounds, cache, refreshed] {
        assert_eq!(
            mark.extra::<10>("INTERFACES"),
            entry.extra::<10>("INTERFACES")
        );
        assert_eq!(mark.extra::<16>("ROOT"), entry.extra::<16>("ROOT"));
        assert_eq!(
            mark.extra::<8>("LIGHT_HANDLES"),
            entry.extra::<8>("LIGHT_HANDLES")
        );
    }
    assert_eq!(
        scan.extra::<3>("ROW_HEADER"),
        refreshed.extra::<4>("TABLE")[1..]
    );
    assert_eq!(
        cache.extra::<10>("INTERFACES"),
        refreshed.extra::<10>("INTERFACES")
    );
    let mut host = host_at_entry(entry);
    host.kind = class.words[5];
    assert_eq!(class.words[6], u32::from(matches!(host.kind, 2..=4)));
    host.manager = Some(host.interfaces[3]);
    host.settings = Some(Settings::Observed);
    host.setting_eax = settings.words[5];
    host.setting_output = Some(settings.words[6]);
    host.finish_eax = returned.words[5];
    host.refresh_eax = refreshed.words[5];
    let mut steps = VecDeque::new();
    // The captured 0x9510 call changes SW. Later boundaries must retain it.
    let mut bounds_step = bounds.step(Call::Bounds);
    bounds_step.advance_status = true;
    steps.push_back(bounds_step);
    steps.push_back(refreshed.step(Call::Refresh));
    steps.push_back(class.step(Call::Kind(host.interfaces[0])));
    steps.push_back(plain(Call::Enabled(class.words[6] as u8)));
    let manager = host.manager.unwrap();
    for row in 0..8 {
        let light = &marks[10 + row];
        assert_eq!(light.words[5], row as u32);
        let handle = light.words[6];
        let direction: [u32; 3] = light.extra("DIRECTION");
        host.allocated[row] = handle;
        let mode = u32::from(row >= 6);
        let flags = if mode == 0 { 0x8000_0000 } else { 0x8400_0000 };
        steps.push_back(light.step(Call::Allocate(manager, 3)));
        steps.push_back(plain(Call::StoreHandle(row, handle)));
        // The trace records allocation boundaries and directions. The intervening
        // calls are checked against the native instruction arguments and order.
        steps.push_back(plain(Call::Flags(manager, handle, flags)));
        steps.push_back(plain(Call::Mode(manager, handle, mode)));
        steps.push_back(plain(Call::Direction(manager, handle, 0, direction)));
        steps.push_back(plain(Call::FinishLight(manager, handle, 0)));
    }
    steps.push_back(plain(Call::CreateSettings));
    steps.push_back(settings.step(Call::Setting(Settings::Observed, 0x0008_001e)));
    steps.push_back(plain(Call::Cell(returned.words[6])));
    steps.push_back(returned.step(Call::Finish(
        0,
        [0xbf80_0000, 0x3f80_0000, 0xbf80_0000],
        [0x3e80_0000, 0x3e80_0000, 0x3e80_0000, 0x3f80_0000],
        0x3eb3_3333,
    )));
    host.replay = Some(steps);
    assert_eq!(run_capture(payload, entry, &mut host), returned.words[5]);
    assert_eq!(host.global, returned.words[6]);
    check_owned_snapshot(&host, returned);
}

#[test]
#[ignore = "requires FPARKAN_ANIMESH_MESH_EVENT4_REPLAY from the validated live capture"]
fn event4_matches_recorded_boundaries() {
    replay(&load_marks());
}

#[test]
#[ignore = "requires FPARKAN_ANIMESH_MESH_EVENT4_REPLAY from the validated live capture"]
#[should_panic(expected = "recorded FP state differs")]
fn stale_final_status_is_rejected() {
    let mut marks = load_marks();
    marks[19].words[2] ^= 0x10;
    replay(&marks);
}
