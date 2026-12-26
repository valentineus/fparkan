use super::*;

const ORIGIN: [u32; 3] = [0x43d1_0d35, 0x4433_5bb6, 0x42bd_0506];
const MODE: u32 = 0x8765_4321;
const CLASSES: [u32; 5] = [0, 1, 2, 3, 15];
const REPLY_SIZE: usize = 1156;

struct Host {
    scenario: u32,
    lists: [[u32; 2]; 5],
    events: Vec<[u32; 4]>,
    class: Option<u32>,
    incomplete: Option<usize>,
    null_provider: bool,
    null_children: bool,
}

impl Host {
    fn new(scenario: u32) -> Self {
        Self {
            scenario,
            lists: [[1, 2], [3, 0], [4, 0], [0; 2], [0; 2]],
            events: Vec::new(),
            class: None,
            incomplete: None,
            null_provider: false,
            null_children: false,
        }
    }

    fn bit(&self, bit: u32) -> bool {
        self.scenario & (1 << bit) != 0
    }

    fn filter(&self) -> [u32; 8] {
        [
            if self.bit(1) { 0x800e } else { 0x800f },
            0x1122_3344,
            0x5566_7788,
            0x1234_5678,
            0x8765_4321,
            9,
            10,
            11,
        ]
    }

    fn event(&mut self, code: u32, id: u32, a: u32, b: u32) {
        self.events.push([code, id, a, b]);
    }
}

impl RayHost for Host {
    type World = u32;
    type Scene = u32;
    type Provider = u32;
    type Children = u32;
    type Error = &'static str;

    fn first_landscape_79d0(
        &mut self,
        world: u32,
        _: &mut X87Stack,
    ) -> Result<Option<u32>, Self::Error> {
        assert_eq!(world, 0x55);
        self.event(1, 0, world, 0);
        Ok(if self.bit(0) { None } else { Some(0) })
    }

    fn scene_class(&mut self, scene: u32, _: &mut X87Stack) -> Result<u32, Self::Error> {
        let class = self.class.unwrap_or(CLASSES[scene as usize]);
        self.event(2, scene, class, 0);
        Ok(class)
    }

    fn query_provider(
        &mut self,
        scene: u32,
        interface: u32,
        out: &mut Option<u32>,
        _: &mut X87Stack,
    ) -> Result<u32, Self::Error> {
        assert_eq!(interface, 0x18);
        assert!(out.is_none());
        let result = if (scene == 0 && self.bit(2)) || (scene == 1 && self.bit(12)) {
            0
        } else {
            0x8000_0001
        };
        self.event(3, scene, interface, result);
        if result != 0 && !self.null_provider {
            *out = Some(scene);
        }
        Ok(result)
    }

    fn trace_provider(
        &mut self,
        provider: u32,
        mode: u32,
        origin: &[u32; 3],
        filter: &[u32; 8],
        hit: &mut RayHit<'_>,
        _: &mut X87Stack,
    ) -> Result<u32, Self::Error> {
        assert_eq!(mode, MODE);
        assert_eq!(*origin, ORIGIN);
        assert_eq!(*filter, self.filter());
        assert_eq!(*hit.prefix, [0, 0xffff_fffe, u32::MAX, u32::MAX, u32::MAX]);
        assert_eq!(*hit.tail, [None; 4]);
        let result = if (provider == 0 && self.bit(3)) || (provider == 2 && self.bit(13)) {
            0
        } else {
            0x8000_0000
        };
        self.event(4, provider, mode, result);
        if result == 0 {
            return Ok(0);
        }
        let roots = [
            0x3f80_0000,
            0x8000_0000,
            0,
            0x7fc1_2345,
            0x7f80_0001,
            0xbf80_0000,
            0x7f80_0000,
            0xff80_0000,
        ];
        let heights = [
            roots[((self.scenario >> 6) & 7) as usize],
            0x8000_0000,
            0,
            if self.bit(11) {
                0x7fc1_2345
            } else {
                0xbf80_0000
            },
            0x4000_0000,
        ];
        for i in 0..9 {
            if self.incomplete == Some(i) {
                continue;
            }
            let word = if i == 8 {
                heights[provider as usize]
            } else {
                0xa000_0000 | (provider << 8) | i as u32
            };
            hit.set_word(i, word);
        }
        Ok(result)
    }

    fn children(
        &mut self,
        scene: u32,
        from: &[u32; 3],
        to: &[u32; 3],
        zero: u32,
        out: &mut RayChildren<u32, u32>,
        _: &mut X87Stack,
    ) -> Result<u32, Self::Error> {
        assert!(std::ptr::eq(from, to));
        assert_eq!(*from, ORIGIN);
        assert_eq!(zero, 0);
        assert_eq!(*out, RayChildren::Scene(scene));
        if scene == 1 && self.bit(5) {
            self.lists[0][1] = 4;
        }
        let count = match scene {
            0 if self.bit(4) => u32::MAX,
            0 => 2,
            1 | 2 => 1,
            _ => 0,
        };
        self.event(5, scene, count, 0);
        if count != 0 && count != u32::MAX {
            *out = if self.null_children {
                RayChildren::Null
            } else {
                RayChildren::List(scene)
            };
        }
        Ok(count)
    }

    fn child_at(
        &mut self,
        children: RayChildren<u32, u32>,
        byte_offset: u32,
    ) -> Result<u32, Self::Error> {
        let RayChildren::List(list) = children else {
            return Err("child list");
        };
        assert_eq!(byte_offset % 4, 0);
        self.lists[list as usize]
            .get((byte_offset / 4) as usize)
            .copied()
            .ok_or("child index")
    }
}

fn run(scenario: u32) -> Vec<u8> {
    let mut host = Host::new(scenario);
    let filter = host.filter();
    let mut prefix = [
        0x9000_0000,
        0x9000_0001,
        0x9000_0002,
        0x9000_0003,
        0x9000_0004,
    ];
    let mut tail = [
        Some(0x9000_0005),
        Some(0x9000_0006),
        Some(0x9000_0007),
        Some(0x9000_0008),
    ];
    let mut stack = X87Stack {
        status: 0x0120,
        ..X87Stack::EMPTY
    };
    let direct = host.bit(9);
    if direct {
        tail[3] = Some(if host.bit(10) { 0x8000_0000 } else { 0 });
    }
    let mut hit = RayHit::new(&mut prefix, &mut tail);
    let eax = if direct {
        cast_ray_17210(
            &mut host, 0x55, 0, &mut stack, MODE, &ORIGIN, &filter, &mut hit,
        )
    } else {
        cast_ray_171d0(
            &mut host, 0x55, &mut stack, MODE, &ORIGIN, &filter, &mut hit,
        )
    }
    .unwrap();
    let mut bytes = Vec::with_capacity(REPLY_SIZE);
    let words = std::iter::once(eax)
        .chain(prefix)
        .chain(tail.map(Option::unwrap))
        .chain([u32::from(stack.status), u32::from(stack.tags)]);
    for word in words {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.extend_from_slice(stack.st.as_flattened());
    bytes.extend_from_slice(&(host.events.len() as u32).to_le_bytes());
    assert!(host.events.len() <= 64);
    host.events.resize(64, [0; 4]);
    for event in host.events {
        for word in event {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
    }
    assert_eq!(bytes.len(), REPLY_SIZE);
    bytes
}

#[test]
fn bounded_tree_order_and_raw_status() {
    let bytes = run(1 << 5);
    let word = |offset| u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap());
    assert_eq!(word(0), 1);
    assert_eq!(word(4), 0xa000_0300);
    assert_eq!(word(36), 0xbf80_0000);
    let count = word(128) as usize;
    let classes: Vec<_> = (0..count)
        .filter_map(|i| {
            let at = 132 + 16 * i;
            (word(at) == 2).then(|| word(at + 4))
        })
        .collect();
    assert_eq!(classes, [0, 1, 3, 4]);
    let absent = run(1);
    assert_eq!(
        &absent[4..40],
        &(0..9u32)
            .flat_map(|i| (0x9000_0000 | i).to_le_bytes())
            .collect::<Vec<_>>()
    );
}

#[test]
fn x87_signed_zero_ties_and_unordered_comparisons() {
    // Direct calls preserve the caller's initial best height. The root has no
    // traversed children in these cases.
    let tie = run((1 << 9) | (1 << 4) | (1 << 6));
    assert_eq!(u32::from_le_bytes(tie[0..4].try_into().unwrap()), 0);
    assert_eq!(u32::from_le_bytes(tie[36..40].try_into().unwrap()), 0);
    let nan = run((1 << 9) | (1 << 4) | (3 << 6));
    assert_eq!(u32::from_le_bytes(nan[0..4].try_into().unwrap()), 1);
    assert_eq!(
        u32::from_le_bytes(nan[36..40].try_into().unwrap()),
        0x7fc1_2345
    );
}

#[test]
fn missing_words_preserve_native_partial_stores() {
    for (missing, rva, stored) in [
        (5, 0x172c0, 4),
        (6, 0x172ca, 5),
        (7, 0x172d8, 6),
        (8, 0x17292, 0),
    ] {
        let mut host = Host::new(1 << 4);
        host.incomplete = Some(missing);
        let filter = host.filter();
        let mut prefix = [0x9000_0000; 5];
        let mut tail = [Some(0x9000_0000); 4];
        tail[3] = Some(0x7f7f_ffff);
        let mut stack = X87Stack::EMPTY;
        let mut hit = RayHit::new(&mut prefix, &mut tail);
        assert_eq!(
            cast_ray_17210(&mut host, 0x55, 0, &mut stack, MODE, &ORIGIN, &filter, &mut hit),
            Err(RayError::UninitializedWord {
                rva,
                record: RayWord::Candidate,
                index: missing
            })
        );
        for i in 0..9 {
            let expected = if i < stored {
                0xa000_0000 | i as u32
            } else if i == 8 {
                0x7f7f_ffff
            } else {
                0x9000_0000
            };
            assert_eq!(hit.word(i), Some(expected), "missing {missing}, word {i}");
        }
    }
}

#[test]
fn invalid_interfaces_and_classes_stop_at_the_native_boundary() {
    for case in 0..3 {
        let mut host = Host::new(0);
        host.class = if case == 0 { Some(16) } else { None };
        host.null_provider = case == 1;
        host.null_children = case == 2;
        let filter = host.filter();
        let mut prefix = [0; 5];
        let mut tail = [Some(0); 4];
        let mut stack = X87Stack::EMPTY;
        let result = cast_ray_171d0(
            &mut host,
            0x55,
            &mut stack,
            MODE,
            &ORIGIN,
            &filter,
            &mut RayHit::new(&mut prefix, &mut tail),
        );
        let expected = match case {
            0 => RayError::ClassOutsideTable {
                rva: 0x1724f,
                class: 16,
            },
            1 => RayError::MissingProvider { rva: 0x1727a },
            _ => RayError::MissingChildren { rva: 0x1730e },
        };
        assert_eq!(result, Err(expected));
    }
}

// GOG Terrain.dll AF87D1B2E728A0BE73C52BE3B44CC196AB46DA7799F25A15D40F8C9B0B425EAD.
#[test]
#[ignore = "requires the x86 Terrain.dll ray fixture and GOG installation"]
fn native_bounded_tree_exhaustive() {
    use crate::oracle;
    use std::{path::PathBuf, process::Command};
    let exe = std::env::var_os("FPARKAN_TERRAIN_RAY_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/terrain_world_ray.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Terrain.dll")).arg("--stdio");
    let inputs: Vec<_> = (0..1u32 << 14)
        .map(|i| {
            let mut packet = Vec::with_capacity(4 + REPLY_SIZE);
            packet.extend_from_slice(&i.to_le_bytes());
            packet.resize(4 + REPLY_SIZE, 0);
            packet
        })
        .collect();
    let original = oracle::standalone_results(command, 4, REPLY_SIZE, &inputs);
    for (scenario, (_, packet)) in original.iter().enumerate() {
        let actual = run(scenario as u32);
        let expected = &packet[4..];
        if let Some(i) = actual.iter().zip(expected).position(|(a, b)| a != b) {
            panic!(
                "Terrain ray scenario {scenario:#06x}, reply byte {i}: Rust {:02x}, native {:02x}",
                actual[i], expected[i]
            );
        }
    }
}
