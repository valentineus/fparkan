use super::*;

const AREAL: u32 = 0x1000_0000;
const NGI: u32 = 0x2000_0000;
const TERRAIN: u32 = 0x3000_0000;
const MESH_IMAGE: u32 = 0x4000_0000;
const HALL: u32 = 0x1000;
const BUILDING: u32 = 0x2000;
const MESH: u32 = 0x3000;
const ROWS: u32 = 0x4000;
const NODES: u32 = 0x5000;
const ID: u32 = 0x6000;
const OUTER: u32 = 0x7000;
const PROVIDER: u32 = 0x8000;
const MATRIX: u32 = 0x9000;
const OUTPUT: u32 = 0xa000;
const FAST: u32 = 0xb000;
const RESULT: u32 = 0xc000;
const ALT_TABLE: u32 = 0xd000;
const ID_TABLE: u32 = 0xe000;
const OUTER_TABLE: u32 = 0xf000;
const PROVIDER_TABLE: u32 = 0x11000;

const MATRIX_WORDS: [u32; 12] = [
    0x3f800000, 0, 0, 0x41200000, 0, 0x3f800000, 0, 0x41a00000, 0, 0, 0x3f800000, 0x41f00000,
];

fn fixture(scenario: u32) -> Heap {
    let mut heap = Heap::default();
    for (base, words) in [
        (HALL, 0x80 / 4),
        (BUILDING, 0x40 / 4),
        (MESH, 0x220 / 4),
        (ROWS, 3 * 0x5c / 4),
        (NODES, 2 * 0x130 / 4),
        (ID, 1),
        (OUTER, 1),
        (PROVIDER, 1),
        (MATRIX, 12),
        (OUTPUT, 13),
        (FAST, 7),
        (RESULT, 3),
        (ALT_TABLE, 16),
        (ID_TABLE, 10),
        (OUTER_TABLE, 1),
        (PROVIDER_TABLE, 5),
        (AREAL + 0x39420, 16),
        (AREAL + 0x390e8, 1),
        (TERRAIN + 0x6551c, 1),
        (TERRAIN + 0x654f4, 1),
        (MESH_IMAGE + 0x2057c, 30),
        (MESH_IMAGE + 0x201d4, 1),
    ] {
        heap.blocks.insert(base, vec![0; words]);
    }
    let set = |heap: &mut Heap, address, value| heap.set_word(address, value, 0);
    for (address, value) in [
        (
            HALL,
            if scenario == 8 {
                ALT_TABLE
            } else {
                AREAL + 0x39420
            },
        ),
        (HALL + 8, BUILDING),
        (HALL + 0x10, ID),
        (HALL + 0x14, MESH),
        (HALL + 0x28, ROWS),
        (AREAL + 0x39420 + 0x14, AREAL + 0xa760),
        (ALT_TABLE + 0x14, 0xfeed0008),
        (AREAL + 0x390e8, FAST),
        (FAST + 0x18, NGI + 0x23fc0),
        (BUILDING, TERRAIN + 0x6551c),
        (BUILDING + 8, TERRAIN + 0x654f4),
        (
            BUILDING + 0x14,
            if (5..=7).contains(&scenario) {
                OUTER
            } else {
                0
            },
        ),
        (BUILDING + 0x34, MESH),
        (TERRAIN + 0x6551c, TERRAIN + 0x33ab0),
        (TERRAIN + 0x654f4, TERRAIN + 0x339f0),
        (MESH, MESH_IMAGE + 0x2057c),
        (MESH + 0x14, MESH_IMAGE + 0x201d4),
        (
            MESH + 0x14 + 0x1c4,
            if matches!(scenario, 1 | 3) { 0 } else { MESH },
        ),
        (MESH_IMAGE + 0x2057c, MESH_IMAGE + 0x6f70),
        (MESH_IMAGE + 0x2057c + 0x10, MESH_IMAGE + 0x5320),
        (MESH_IMAGE + 0x2057c + 0x74, MESH_IMAGE + 0x5b40),
        (MESH_IMAGE + 0x201d4, MESH_IMAGE + 0x1320),
        (MESH + 0x1a8, NODES),
        (MESH + 0x1ac, 2),
        (ID, ID_TABLE),
        (ID_TABLE + 0x24, 0xfeed0001),
        (OUTER, OUTER_TABLE),
        (OUTER_TABLE, 0xfeed0002),
        (PROVIDER, PROVIDER_TABLE),
        (PROVIDER_TABLE + 0x10, 0xfeed0003),
    ] {
        set(&mut heap, address, value);
    }
    for (i, value) in MATRIX_WORDS.into_iter().enumerate() {
        set(&mut heap, MATRIX + 4 * i as u32, value);
        for node in [NODES, NODES + 0x130] {
            set(&mut heap, node + 0x20 + 4 * i as u32, value);
        }
    }
    set(&mut heap, NODES + 0x130 + 0x1c, 1);
    for (i, value) in [
        0x3fc00000,
        if scenario == 6 {
            0x7fc12345
        } else {
            0xc0200000
        },
        0x40500000,
    ]
    .into_iter()
    .enumerate()
    {
        set(&mut heap, ROWS + 0x5c + 4 + 4 * i as u32, value);
    }
    for (offset, value) in [
        (0x10, 0xa0a0a0a0),
        (0x14, 0),
        (
            0x1c,
            if scenario == 4 {
                u32::MAX
            } else if scenario == 3 {
                0
            } else {
                3
            },
        ),
        (0x24, 0x1234),
        (0x4c, 0x5678),
        (0x50, 0x9abc),
        (0x58, 0xdef0),
    ] {
        set(&mut heap, ROWS + 0x5c + offset, value);
    }
    for i in 0..13 {
        set(&mut heap, OUTPUT + 4 * i, 0x77777777);
    }
    heap
}

struct Host {
    scenario: u32,
    calls: [u32; 4],
}

impl PositionHost for Host {
    fn query(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        receiver: u32,
        method: u32,
        iid: u32,
        out: &mut u32,
    ) -> u32 {
        assert_eq!(
            (receiver, method, iid, *out),
            (BUILDING, TERRAIN + 0x33ab0, 0xb, HALL)
        );
        if (5..=7).contains(&self.scenario) {
            assert_eq!(heap.word(BUILDING + 0x14, 0), OUTER);
            self.calls[0] += 1;
            *out = PROVIDER;
            return if self.scenario == 7 { 0 } else { 0x80000001 };
        }
        assert_eq!(heap.word(BUILDING + 8, 0), TERRAIN + 0x654f4);
        assert_eq!(heap.word(TERRAIN + 0x654f4, 0), TERRAIN + 0x339f0);
        assert_eq!(heap.word(BUILDING + 0x34, 0), MESH);
        assert_eq!(heap.word(MESH_IMAGE + 0x2057c, 0), MESH_IMAGE + 0x6f70);
        assert_eq!(heap.word(MESH_IMAGE + 0x201d4, 0), MESH_IMAGE + 0x1320);
        *out = heap.word(MESH + 0x14 + 0x1c4, 0);
        u32::from(*out != 0)
    }

    fn matrix(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        receiver: u32,
        method: u32,
        joint: u32,
        selector: u32,
        out: &mut u32,
    ) -> u32 {
        assert_eq!((joint, selector), (0, 2));
        if receiver == PROVIDER {
            assert_eq!((method, *out), (0xfeed0003, MATRIX));
            self.calls[1] += 1;
            if self.scenario == 6 {
                *out = NODES + 0x20;
            }
            return 0x80000000;
        }
        assert_eq!((receiver, method), (MESH, MESH_IMAGE + 0x5320));
        *out = NODES + 0x20;
        2
    }

    fn position(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        receiver: u32,
        method: u32,
        index: u32,
        out: u32,
        _: u32,
    ) -> u32 {
        assert_eq!((receiver, method, index), (HALL, 0xfeed0008, 1));
        self.calls[3] += 1;
        for i in 0..3 {
            heap.set_word(out + i * 4, 7 + i, 0);
        }
        0x80000001
    }

    fn identity(&mut self, heap: &mut Heap, _: &mut X87Stack, receiver: u32, method: u32) -> u32 {
        assert_eq!((receiver, method), (ID, 0xfeed0001));
        self.calls[2] += 1;
        if self.scenario == 4 {
            heap.set_word(ROWS + 0x5c + 0x14, 1, 0);
        }
        if self.scenario == 10 {
            heap.set_word(ROWS + 0x5c + 0x14, 2, 0);
        }
        0x12345678
    }

    fn lookup(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        receiver: u32,
        method: u32,
        pair: [u32; 2],
        mode: u32,
    ) -> u32 {
        assert_eq!(
            (receiver, method, pair[0], mode),
            (MESH, MESH_IMAGE + 0x5b40, 0x12345678, 0)
        );
        if pair[1] >= 2 {
            assert_eq!(self.scenario, 10);
            return 0;
        }
        let value = heap.word(NODES + pair[1] * 0x130 + 0x1c, 0);
        heap.set_word(RESULT + 8, value, 0);
        RESULT
    }

    fn transform(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        method: u32,
        matrix: u32,
        point: u32,
    ) {
        assert_eq!(
            (self.scenario, method, matrix, point),
            (11, 0xfeed0011, NODES + 0x20, OUTPUT + 4)
        );
        heap.set_word(point, 0x11223344, 0);
        stack.fld_m32(0x3f800000);
    }
}

fn run(scenario: u32) -> String {
    let mut heap = fixture(scenario);
    let mut host = Host {
        scenario,
        calls: [0; 4],
    };
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(0x3fc00000);
    let call = PositionCall {
        areal_image: AREAL,
        ngi_image: NGI,
        ecx: MATRIX,
    };
    let out = if scenario == 9 {
        let row = ROWS + 0x5c;
        heap.set_word(row + 0x34, 0x77777777, 0);
        heap.set_word(row + 0x64, 0x77777777, 0);
        row + 0x38
    } else {
        OUTPUT + 4
    };
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if matches!(scenario, 2..=4 | 8..=10) {
            describe_a6c0(&mut heap, &mut stack, HALL, 1, out, call, &mut host)
        } else {
            position_a760(&mut heap, &mut stack, HALL, 1, out, call, &mut host)
        }
    }));
    if scenario == 10 {
        let error = result.unwrap_err();
        let message = error
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| error.downcast_ref::<&str>().copied())
            .unwrap();
        assert!(message.contains("ArealMap.dll RVA 0xa73e: null lookup result"));
        let mut line = String::from("F 10 a73e 00000008");
        for i in 0..13 {
            line.push_str(&format!(
                " {:08x}",
                heap.word(out.wrapping_sub(4) + i * 4, 0)
            ));
        }
        for count in host.calls {
            line.push_str(&format!(" {count}"));
        }
        return line;
    }
    let eax = result.unwrap();
    let mut line = format!("C {scenario} {eax:08x}");
    for i in 0..13 {
        line.push_str(&format!(
            " {:08x}",
            heap.word(out.wrapping_sub(4) + i * 4, 0)
        ));
    }
    line.push_str(&format!(" 007f {:04x} {:04x} ", stack.status, stack.tags));
    for byte in stack.st.iter().flatten() {
        line.push_str(&format!("{byte:02x}"));
    }
    for count in host.calls {
        line.push_str(&format!(" {count}"));
    }
    line
}

#[test]
fn branches_preserve_output_and_callbacks() {
    for scenario in 0..11 {
        let line = run(scenario);
        let prefix = if scenario == 10 { "F" } else { "C" };
        assert!(line.starts_with(&format!("{prefix} {scenario} ")));
        assert!(line.contains(" 77777777 "));
    }
}

#[test]
fn overridden_fastproc_receives_the_live_point_and_stack() {
    let mut heap = fixture(0);
    heap.set_word(FAST + 0x18, 0xfeed0011, 0);
    let mut stack = X87Stack::EMPTY;
    let mut host = Host {
        scenario: 11,
        calls: [0; 4],
    };
    let call = PositionCall {
        areal_image: AREAL,
        ngi_image: NGI,
        ecx: MATRIX,
    };
    assert_eq!(
        position_a760(&mut heap, &mut stack, HALL, 1, OUTPUT + 4, call, &mut host),
        1
    );
    assert_eq!(heap.word(OUTPUT + 4, 0), 0x11223344);
    assert_ne!(stack.tags, X87Stack::EMPTY.tags);
}

#[test]
#[ignore = "requires the x86 GOG oracle"]
fn native_hallway_positions() {
    let oracle = std::env::var_os("FPARKAN_AREALMAP_HALLWAY_POSITION_ORACLE").unwrap();
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let result = std::process::Command::new(oracle)
        .arg(root)
        .output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");
    let output = String::from_utf8(result.stdout).unwrap();
    let actual: Vec<_> = output
        .lines()
        .filter(|line| line.starts_with("C ") || line.starts_with("F "))
        .collect();
    let expected: Vec<_> = (0..11).map(run).collect();
    for (expected, actual) in expected.iter().zip(&actual) {
        assert_eq!(expected, actual);
    }
    assert_eq!(expected.len(), actual.len());
}
