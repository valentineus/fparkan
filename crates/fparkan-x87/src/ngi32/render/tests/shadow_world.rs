use super::*;
use crate::ngi32::{
    create::{renderer_mut, renderer_ref, RENDERER_VTABLE},
    projection::{project_with_world, world_matrix},
    rows::Surface,
};

const SAMPLE: [u32; 16] = [
    0xbf76a77e, 0x3e891446, 0, 0x43ef8fde, 0xbe891446, 0xbf76a77e, 0, 0x4446fd04, 0, 0, 0x3f800000,
    0x3fcfb9c3, 0, 0, 0, 0x3f800000,
];
const SAMPLE_DEVICE: [u32; 16] = [
    0xbf76a77e, 0xbe891446, 0, 0, 0x3e891446, 0xbf76a77e, 0, 0, 0, 0, 0x3f800000, 0, 0x43ef8fde,
    0x4446fd04, 0x3fcfb9c3, 0x3f800000,
];
const QUIET: [u32; 16] = [
    0x40100101, 0x7fc01234, 0x4011072b, 0x40118a40, 0x40120d55, 0x4012906a, 0x4013137f, 0xffc11111,
    0x401419a9, 0x40149cbe, 0x80000000, 0x4015a2e8, 0x401625fd, 0x4016a912, 0x80001234, 0x4017af3c,
];
const QUIET_DEVICE: [u32; 16] = [
    0x40100101, 0x40120d55, 0x401419a9, 0x401625fd, 0x7fc01234, 0x4012906a, 0x40149cbe, 0x4016a912,
    0x4011072b, 0x4013137f, 0x80000000, 0x80001234, 0x40118a40, 0xffc11111, 0x4015a2e8, 0x4017af3c,
];
const IDENTITY: [u32; 16] = [
    0x3f800000, 0, 0, 0, 0, 0x3f800000, 0, 0, 0, 0, 0x3f800000, 0, 0, 0, 0, 0x3f800000,
];
const PROJECTION: [u32; 16] = [
    0xba4f185b, 0xbd41a613, 0xbe328aff, 0x42190f79, 0x3e38f74d, 0xbb45cf3c, 0xaeb90485, 0xc2a84bd4,
    0xbc7f1785, 0xbf6e8773, 0x3e816422, 0x443b276a, 0, 0, 0, 0x3f800000,
];
const POSITIONS: [[u32; 3]; 3] = [
    [0x3f800000, 0x40000000, 0x40400000],
    [0x40200000, 0xc1080000, 0x41000000],
    [0x43fa2492, 0x443bf497, 0x423d0506],
];

#[repr(align(16))]
struct AlignedMatrix([f32; 16]);

fn hex(word: &str) -> u32 {
    u32::from_str_radix(word, 16).unwrap()
}

fn words<const N: usize>(row: &[&str]) -> [u32; N] {
    assert_eq!(row.len(), N);
    std::array::from_fn(|i| hex(row[i]))
}

fn stack_image(row: &[&str]) -> X87Stack {
    assert_eq!(row.len(), 10);
    X87Stack {
        status: hex(row[0]).try_into().unwrap(),
        tags: hex(row[1]).try_into().unwrap(),
        st: std::array::from_fn(|i| {
            assert_eq!(row[i + 2].len(), 20);
            std::array::from_fn(|j| u8::from_str_radix(&row[i + 2][j * 2..j * 2 + 2], 16).unwrap())
        }),
    }
}

fn primed_stack(depth: u32) -> X87Stack {
    let mut stack = X87Stack::EMPTY;
    stack.st = [crate::fld32(1.0); 8];
    for _ in 0..depth {
        stack.fld_m32(0x3f800000);
    }
    stack
}

fn renderer_for_set(this: u32) -> Renderer {
    let mut renderer = [0x5a5a5a5a; 0x8cc / 4];
    renderer[0] = RENDERER_VTABLE;
    renderer[0x7f0 / 4] = this.wrapping_add(0x800) & !15;
    renderer[0x890 / 4] = 0;
    renderer
}

fn globals_for_set(device: bool) -> Globals {
    let mut g = globals();
    if !device {
        g.device = 0;
    }
    g.hresult = 0x13572468;
    g
}

fn source(stage: u32) -> Option<[u32; 16]> {
    match stage {
        0 => Some(SAMPLE),
        1 | 3 => None,
        2 => {
            let mut source = std::array::from_fn(|i| 0x40100101 + i as u32 * 0x8315);
            source[1] = 0x7f801234;
            source[7] = 0xff811111;
            source[10] = 0x80000000;
            source[14] = 0x80001234;
            Some(source)
        }
        _ => unreachable!(),
    }
}

#[allow(clippy::too_many_arguments)]
fn check_set(
    renderer: &mut Renderer,
    this: u32,
    g: &mut Globals,
    stack: &mut X87Stack,
    stage: u32,
    hr: u32,
    saved: [u32; 16],
    device_matrix: [u32; 16],
    expected_stack: X87Stack,
) {
    let mut com = Log::replying(vec![hr]);
    let mut expected_renderer = *renderer;
    let pointer = renderer[0x7f0 / 4];
    let index = pointer.wrapping_sub(this) as usize / 4;
    let flag = u32::from(stage & 1 == 0);
    expected_renderer[0x890 / 4] = flag;
    expected_renderer[index..index + 16].copy_from_slice(&saved);
    let mut expected_globals = g.clone();
    if g.device != 0 {
        expected_globals.hresult = hr;
    }
    assert_eq!(
        set_world_8090(renderer, this, g, &mut com, stack, source(stage)),
        if g.device == 0 { 0 } else { hr },
        "stage {stage} EAX"
    );
    assert_eq!(*renderer, expected_renderer, "stage {stage} renderer");
    assert_eq!(*g, expected_globals, "stage {stage} globals");
    assert_eq!(*stack, expected_stack, "stage {stage} stack");
    assert_eq!(
        world_matrix(renderer[0x890 / 4], renderer[0x7f0 / 4]),
        if flag == 0 { 0 } else { pointer }
    );
    if g.device == 0 {
        assert!(com.calls.is_empty());
        assert_eq!(device_matrix, [0x55555555; 16]);
    } else {
        let mut expected_call = vec![0x2c, g.device, 1];
        expected_call.extend(device_matrix);
        assert_eq!(com.calls, [expected_call]);
    }
}

#[test]
fn shadow_world_setter_and_getter_fixed_vectors() {
    // s7k2-get.txt S c 0 1 1 and c 0 0 1, all four successive stages.
    for device in [false, true] {
        let this = THIS + 0xc;
        let mut renderer = renderer_for_set(this);
        assert_eq!(renderer[0x7f0 / 4] - this, 0x7f4);
        let mut g = globals_for_set(device);
        let mut stack = primed_stack(0);
        let first = stack;
        let mut last = first;
        last.status = 3;
        last.st[7] = [0, 0, 0, 0, 0, 0x3c, 0xaf, 0x97, 0, 0x40];
        for (stage, saved, device_matrix, expected) in [
            (0, SAMPLE, SAMPLE_DEVICE, first),
            (1, SAMPLE, IDENTITY, first),
            (2, QUIET, QUIET_DEVICE, last),
            (3, QUIET, IDENTITY, last),
        ] {
            check_set(
                &mut renderer,
                this,
                &mut g,
                &mut stack,
                stage,
                0x80004005,
                saved,
                if device {
                    device_matrix
                } else {
                    [0x55555555; 16]
                },
                expected,
            );
        }
    }
    for flag in [0, 1, 2, 0x100, 0x10000, 0x80000000, 0xffffffff] {
        for pointer in [0, 1, 0xfffffff0, 0x01230134] {
            assert_eq!(
                world_matrix(flag, pointer),
                if flag == 0 { 0 } else { pointer }
            );
        }
    }
}

fn trace(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/oracle/layer1/render-vtable")
        .join(name);
    std::fs::read_to_string(path).unwrap()
}

#[test]
#[ignore = "requires the saved GOG s7k2-live-calls.hex window trace"]
fn shadow_world_setter_replays_live_calls_in_order() {
    let text = trace("s7k2-live-calls.hex");
    let this = hex(text
        .lines()
        .next()
        .unwrap()
        .split_whitespace()
        .nth(3)
        .unwrap());
    let mut renderer = renderer_for_set(this);
    let mut g = globals_for_set(true);
    let mut count = 0;
    let mut last_frame = 0;
    for line in text.lines() {
        let row: Vec<_> = line.split_whitespace().collect();
        let row: [u32; 61] = words(&row);
        let location = (row[0], row[1], row[2]);
        assert!((1..=24).contains(&row[0]));
        assert!(row[0] >= last_frame && row[0] <= last_frame + 1);
        last_frame = row[0];
        assert_eq!(row[3], this, "{location:x?}");
        assert_eq!(renderer[0x890 / 4], row[4], "{location:x?} before flag");
        let pointer = row[8];
        assert_eq!(renderer[0x7f0 / 4], pointer);
        assert_eq!(pointer, this + 0x800);
        assert!(matches!(row[7], 0 | 1));
        assert_eq!(row[6], 0xffff);
        let mut stack = X87Stack {
            status: row[5].try_into().unwrap(),
            tags: row[6].try_into().unwrap(),
            ..X87Stack::EMPTY
        };
        let mut expected_renderer = renderer;
        expected_renderer[0x890 / 4] = row[7];
        let saved: [u32; 16] = row[25..41].try_into().unwrap();
        if row[7] == 0 {
            assert_eq!(
                &renderer[0x800 / 4..0x840 / 4],
                &saved,
                "{location:x?} NULL input"
            );
        }
        expected_renderer[0x800 / 4..0x840 / 4].copy_from_slice(&saved);
        g.device = row[59];
        let hr = row[60];
        let mut com = Log::replying(vec![hr]);
        let mut expected_globals = g.clone();
        if g.device != 0 {
            expected_globals.hresult = hr;
        }
        assert_eq!(
            set_world_8090(
                &mut renderer,
                this,
                &mut g,
                &mut com,
                &mut stack,
                (row[7] != 0).then(|| row[9..25].try_into().unwrap()),
            ),
            if g.device == 0 { 0 } else { hr },
            "{location:x?} EAX"
        );
        assert_eq!(renderer, expected_renderer, "{location:x?} renderer");
        assert_eq!(g, expected_globals, "{location:x?} globals");
        assert_eq!(
            [u32::from(stack.status), u32::from(stack.tags)],
            row[57..59],
            "{location:x?} stack"
        );
        assert_eq!(
            world_matrix(renderer[0x890 / 4], renderer[0x7f0 / 4]),
            if row[7] == 0 { 0 } else { pointer },
            "{location:x?} getter"
        );
        if g.device == 0 {
            assert!(com.calls.is_empty());
        } else {
            let mut expected_call = vec![0x2c, g.device, 1];
            expected_call.extend_from_slice(&row[41..57]);
            assert_eq!(com.calls, [expected_call], "{location:x?} device");
        }
        count += 1;
    }
    assert_eq!((count, last_frame), (3891, 24));
    eprintln!("matched {count} live WORLD calls through frame {last_frame}");
}

#[test]
#[ignore = "requires the saved GOG s7k2-get.txt vectors"]
fn shadow_world_getter_and_setter_match_original() {
    let mut getters = 0;
    let mut setters = 0;
    let mut renderer = renderer_for_set(THIS);
    let mut g = globals_for_set(false);
    let mut stack = X87Stack::EMPTY;
    let mut group = None;
    for line in trace("s7k2-get.txt").lines() {
        let row: Vec<_> = line.split_whitespace().collect();
        if row[0] == "G" {
            assert_eq!(row.len(), 5);
            let [offset, flag, pointer, expected] = words(&row[1..5]);
            let mut r = renderer_for_set(THIS + offset);
            r[0x890 / 4] = flag;
            r[0x7f0 / 4] = pointer;
            let before = r;
            assert_eq!(world_matrix(r[0x890 / 4], r[0x7f0 / 4]), expected, "{line}");
            assert_eq!(r, before);
            getters += 1;
        } else if row[0] == "S" {
            assert_eq!(row.len(), 54);
            let [offset, depth, dev, pass, stage, relative, flag, eax, hresult, calls, returned] =
                words(&row[1..12]);
            let this = THIS + offset;
            assert_eq!(stage, setters % 4);
            let hr = if pass == 1 { 0x80004005 } else { 0 };
            if stage == 0 {
                group = Some((offset, depth, dev, pass));
                renderer = renderer_for_set(this);
                g = globals_for_set(dev != 0);
                stack = primed_stack(depth);
            }
            assert_eq!(group, Some((offset, depth, dev, pass)));
            assert_eq!(renderer[0x7f0 / 4] - this, relative);
            assert_eq!(calls, dev);
            assert_eq!(eax, if dev != 0 { hr } else { 0 });
            assert_eq!(hresult, if dev != 0 { hr } else { 0x13572468 });
            assert_eq!(flag, u32::from(stage & 1 == 0));
            check_set(
                &mut renderer,
                this,
                &mut g,
                &mut stack,
                stage,
                hr,
                words(&row[12..28]),
                words(&row[28..44]),
                stack_image(&row[44..54]),
            );
            let pointer = world_matrix(renderer[0x890 / 4], renderer[0x7f0 / 4]);
            assert_eq!(if pointer == 0 { 0 } else { pointer - this }, returned);
            setters += 1;
        } else {
            assert_eq!(row, ["OK", "112", "256"]);
        }
    }
    assert_eq!((getters, setters), (112, 256));
    eprintln!("matched {getters} world getters and {setters} world setters");
}

fn check_project_case(row: &[&str]) {
    assert_eq!(row.len(), 106);
    assert_eq!(row[0], "D");
    let [scale, src, depth, dev] = words(&row[1..5]);
    let location = (scale, src, depth, dev);
    assert_eq!(words::<8>(&row[5..13]), [5, 2, 3, 1, 1, 1, 1, dev]);
    let source = words(&row[22..38]);
    let saved: [u32; 16] = words(&row[38..54]);
    let device_matrix: [u32; 16] = words(&row[54..70]);
    let expected_xy: [u32; 6] = words(&row[70..76]);
    let mut stack = stack_image(&row[76..86]);
    let mut heap = Heap::default();
    let mut renderer = [0xa5a5a5a5; 0x8cc / 4];
    renderer[0] = RENDERER_VTABLE;
    renderer[0x7f0 / 4] = THIS + 0x800;
    renderer[0x890 / 4] = 0x80000000;
    let mut expected_renderer = renderer;
    expected_renderer[0x890 / 4] = 1;
    expected_renderer[0x800 / 4..0x840 / 4].copy_from_slice(&saved);
    heap.blocks.insert(THIS, renderer.to_vec());
    let hr = if src & 1 != 0 { 0x88761234 } else { 0 };
    let mut g = globals_for_set(dev != 0);
    let mut com = Log::replying(vec![hr]);
    let eax = set_world_8090(
        renderer_mut(&mut heap, THIS),
        THIS,
        &mut g,
        &mut com,
        &mut stack,
        Some(source),
    );
    assert_eq!(eax, if dev != 0 { hr } else { 0 }, "{location:x?}");
    assert_eq!(g.hresult, hex(row[13]), "{location:x?} hresult");
    assert_eq!(
        renderer_ref(&heap, THIS),
        &expected_renderer,
        "{location:x?} stored WORLD"
    );
    assert_eq!(stack, stack_image(&row[86..96]), "{location:x?} after 8090");
    if dev != 0 {
        let mut expected_call = vec![0x2c, g.device, 1];
        expected_call.extend(device_matrix);
        assert_eq!(com.calls, [expected_call], "{location:x?}");
    } else {
        assert!(com.calls.is_empty());
        assert_eq!(device_matrix, [0x55555555; 16]);
    }

    let mut surface: Surface = [0; 34];
    surface[11] = THIS;
    surface[13] = 1;
    surface[24] = 0xb10000;
    surface[26] = 4;
    surface[27] = 1;
    surface[30] = 64;
    surface[31] = 64;
    let initial_surface = surface;
    let mut points = vec![[f32::from_bits(0x77777777); 2]; 4];
    let mut mxcsr = 0x1f80;
    let mut calls = 0;
    let mut aligned = AlignedMatrix([0.0; 16]);
    let matrix = AlignedMatrix(PROJECTION.map(f32::from_bits));
    let getter = &mut calls;
    let world = &mut aligned.0;
    let memory = &heap;
    assert_eq!(
        project_with_world(
            &mut surface,
            &mut [],
            &mut [],
            &mut stack,
            &mut points,
            3,
            0xff000000,
            &matrix.0,
            move |address| {
                *getter += 1;
                assert_eq!(address, THIS);
                let r = renderer_ref(memory, address);
                let pointer = world_matrix(r[0x890 / 4], r[0x7f0 / 4]);
                assert_eq!(pointer, THIS + 0x800);
                *world = std::array::from_fn(|i| {
                    f32::from_bits(memory.word(pointer + i as u32 * 4, 0x10888))
                });
                Some(&*world)
            },
            &mut mxcsr,
            |offset| POSITIONS[(offset / 16) as usize].map(f32::from_bits),
            16,
            3,
            &[],
            0,
        ),
        0
    );
    assert_eq!(calls, 1, "{location:x?} getter count");
    assert_eq!(aligned.0.map(f32::to_bits), saved);
    assert_eq!(surface, initial_surface);
    assert_eq!(points.len(), 4);
    let xy = std::array::from_fn::<_, 6, _>(|i| points[i / 2][i % 2].to_bits());
    assert_eq!(xy, expected_xy, "{location:x?} XY");
    assert_eq!(points[3].map(f32::to_bits), [0x77777777; 2]);
    assert_eq!(mxcsr, hex(row[14]), "{location:x?} MXCSR");
    assert_eq!(
        stack,
        stack_image(&row[96..106]),
        "{location:x?} after 10820"
    );
    assert_eq!(g.hresult, hex(row[13]));
    assert_eq!(renderer_ref(&heap, THIS), &expected_renderer);
}

#[test]
fn shadow_world_projection_fixed_vectors() {
    // s7k1-world.txt, D d 0 0 1: finite scale, and D 0 1 0 1: quieted WORLD.
    let rows = [
        "D d 0 0 1 5 2 3 1 1 1 1 1 00000000 1fa0
         3dfff463 3dfff5dd 3dfffec5 410005cf 41000512 4100009e 00080002
         bdf69c4e 3d090ed8 00000000 43ef8fde bd090e0e bdf69dba 00000000 4446fd04
         00000000 00000000 3dfffec5 3fcfb9c3 00000000 00000000 00000000 3f800000
         bdf69c4e 3d090ed8 00000000 43ef8fde bd090e0e bdf69dba 00000000 4446fd04
         00000000 00000000 3dfffec5 3fcfb9c3 00000000 00000000 00000000 3f800000
         bdf69c4e bd090e0e 00000000 00000000 3d090ed8 bdf69dba 00000000 00000000
         00000000 00000000 3dfffec5 00000000 43ef8fde 4446fd04 3fcfb9c3 3f800000
         41d75464 41f86b0c 41825c36 41c55800 43915afa c3b0a0cd
         0120 ffff
         0000000000000080ff3f 0000000000000080ff3f 0000000000000080ff3f 0000000000000080ff3f
         0000000000000080ff3f 0000000000000080ff3f 0000000000000080ff3f 0000000000c5fefffb3f
         0120 ffff
         0000000000000080ff3f 0000000000000080ff3f 0000000000000080ff3f 0000000000000080ff3f
         0000000000000080ff3f 0000000000000080ff3f 0000000000000080ff3f 0000000000000080ff3f
         0120 ffff
         0000000000000080ff3f 0000000000000080ff3f 0000000000000080ff3f 0000000000000080ff3f
         0000000000000080ff3f 0000000000000080ff3f 000000000017289a0140 0000000000cda0b007c0",
        "D 0 1 0 1 5 2 3 1 1 1 1 1 88761234 1fb2
         3f800000 3f800000 3f800000 3f800000 3f800000 3f800000 00080000
         bf76a77e 7fc01234 00000000 43ef8fde be891446 bf76a77e 00000000 ff811111
         00000000 00000000 80000000 3fcfb9c3 00000000 00000000 80001234 3f800000
         bf76a77e 7fc01234 00000000 43ef8fde be891446 bf76a77e 00000000 ffc11111
         00000000 00000000 80000000 3fcfb9c3 00000000 00000000 80001234 3f800000
         bf76a77e be891446 00000000 00000000 7fc01234 bf76a77e 00000000 00000000
         00000000 00000000 80000000 80001234 43ef8fde ffc11111 3fcfb9c3 3f800000
         ffc11111 ffc11111 ffc11111 ffc11111 ffc11111 ffc11111
         4001 ffff
         0000000000000080ff3f 0000000000000080ff3f 0000000000000080ff3f 0000000000000080ff3f
         0000000000000080ff3f 0000000000000080ff3f 0000000000000080ff3f 00000000000000000080
         4003 ffff
         0000000000000080ff3f 0000000000000080ff3f 0000000000000080ff3f 0000000000000080ff3f
         0000000000000080ff3f 0000000000000080ff3f 0000000000000080ff3f 0000000000000080ff3f
         4023 ffff
         0000000000000080ff3f 0000000000000080ff3f 0000000000000080ff3f 0000000000000080ff3f
         0000000000000080ff3f 0000000000000080ff3f 00000000003412c0ff7f 00000000001111c1ffff",
    ];
    for row in rows {
        check_project_case(&row.split_whitespace().collect::<Vec<_>>());
    }
}

#[test]
#[ignore = "requires the saved GOG s7k1-world.txt vectors"]
fn shadow_world_projection_matches_original() {
    let text = trace("s7k1-world.txt");
    let mut count = 0;
    for line in text.lines().skip(28).filter(|line| line.starts_with("D ")) {
        check_project_case(&line.split_whitespace().collect::<Vec<_>>());
        count += 1;
    }
    assert_eq!(count, 480);
    eprintln!("matched {count} WORLD setter/getter/projection vectors");
}

#[test]
fn shadow_world_projection_queries_only_after_the_surface_checks() {
    for (has, lock, count, expected_calls, eax) in [
        (0, 1, 3, 0, 0),
        (1, 0, 3, 0, 1),
        (1, 1, 0, 1, 0),
        (1, 1, 3, 1, 0),
    ] {
        let mut surface: Surface = [0; 34];
        surface[11] = 0x12340000;
        surface[13] = has;
        surface[27] = lock;
        surface[30] = 64;
        surface[31] = 64;
        let mut points = Vec::new();
        let mut stack = X87Stack::EMPTY;
        let mut mxcsr = 0x1f80;
        let matrix = AlignedMatrix(IDENTITY.map(f32::from_bits));
        let mut calls = 0;
        assert_eq!(
            project_with_world(
                &mut surface,
                &mut [],
                &mut [],
                &mut stack,
                &mut points,
                0x32100000,
                0xff000000,
                &matrix.0,
                |address| {
                    assert_eq!(address, 0x12340000);
                    calls += 1;
                    assert_eq!(world_matrix(0xffffffff, 0), 0);
                    None
                },
                &mut mxcsr,
                |offset| POSITIONS[(offset / 16) as usize].map(f32::from_bits),
                16,
                count,
                &[],
                0
            ),
            eax
        );
        assert_eq!(calls, expected_calls);
        assert_eq!(
            points.len(),
            if expected_calls != 0 {
                count as usize
            } else {
                0
            }
        );
        assert_eq!(mxcsr, 0x1f80);
        if expected_calls == 0 {
            assert_eq!(stack, X87Stack::EMPTY);
        }
    }
}
