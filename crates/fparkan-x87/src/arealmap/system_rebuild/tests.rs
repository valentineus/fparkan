use super::*;
use std::path::PathBuf;
use std::process::Command;

const IMAGE: u32 = 0x1000_0000;
const SYSTEM: u32 = 0x4000;
const SYSTEM_TABLE: u32 = 0x7000;
const COUNT_METHOD: u32 = 0x7300;
const ROW_METHOD: u32 = 0x7400;
const DESCRIPTORS: u32 = 0x9000;
const ALTERNATE: u32 = 0xb000;
const EXCEPTION: u32 = 0xa000;

fn random_word(seed: &mut u32) -> u32 {
    *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
    *seed
}

struct Fixture {
    heap: Heap,
    rows: u32,
}

fn fixture(mode: u32) -> Fixture {
    let mut heap = Heap::default();
    let mut system = vec![0; 0x2ac / 4];
    let mut rows = [(0x7200, 0); 8];
    let mut descriptors = vec![0; 64];
    system[0] = SYSTEM_TABLE;
    system[0x1c4 / 4] = DESCRIPTORS;
    let row_count = match mode {
        0 => 0,
        1 => {
            for (offset, value) in [
                (0x198, 0xc1200000),
                (0x19c, 0xc1a00000),
                (0x1a4, 0x41200000),
                (0x1a8, 0x41a00000),
                (0x1bc, 2),
                (0x1c0, 2),
            ] {
                system[offset / 4] = value;
            }
            rows[..3].copy_from_slice(&[(0x7100, 3), (0x7200, 5), (0x7100, 9)]);
            for (slot, hits) in descriptors.iter_mut().zip([0, 2, 2, 5]) {
                *slot = hits << 22;
            }
            3
        }
        2 | 32 | 33 => {
            for (offset, value) in [
                (0x198, 0xc3800000),
                (0x19c, 0xc3000000),
                (0x1a4, 0x43800000),
                (0x1a8, 0x43c00000),
                (0x1bc, 3),
                (0x1c0, 2),
            ] {
                system[offset / 4] = value;
            }
            for (row, value) in rows
                .iter_mut()
                .zip([0, 1, 0x01000001, u32::MAX, 0x7fffffff])
            {
                *row = (0x7100, value);
            }
            for (slot, hits) in descriptors.iter_mut().zip([0, 1, 15, 17, 17, 4]) {
                *slot = hits << 22;
            }
            5
        }
        34..=39 => {
            for (offset, value) in [
                (0x198, 0xc3800000),
                (0x19c, 0xc3000000),
                (0x1a4, 0x43800000),
                (0x1a8, 0x43c00000),
                (0x1bc, 3),
                (0x1c0, 2),
            ] {
                system[offset / 4] = value;
            }
            rows[0] = (0x7100, 3);
            let hits = if mode == 38 {
                [1, 20, 3, 4, 5, 6]
            } else {
                [1, 2, 3, 4, 5, 6]
            };
            for (slot, hits) in descriptors.iter_mut().zip(hits) {
                *slot = hits << 22;
            }
            1
        }
        _ => {
            let mut seed = 0x341235 ^ mode;
            let values = [0, 1, u32::MAX, 0x01000001, 0x7fffffff, 0x80000000, 13, 37];
            let bounds = [
                0, 0x80000000, 0x42c80000, 0x43800000, 0x7fc01234, 0x7f800000,
            ];
            let n = if mode == 4 {
                4
            } else {
                random_word(&mut seed) % 9
            };
            for row in &mut rows[..n as usize] {
                let value = values[(random_word(&mut seed) % values.len() as u32) as usize];
                let typed = random_word(&mut seed) & 1;
                *row = (if typed != 0 { 0x7100 } else { 0x7200 }, value);
            }
            for offset in [0x198, 0x19c, 0x1a4, 0x1a8] {
                system[offset / 4] =
                    bounds[(random_word(&mut seed) % bounds.len() as u32) as usize];
            }
            let width = random_word(&mut seed) % 5;
            let height = random_word(&mut seed) % 4;
            system[0x1bc / 4] = width;
            system[0x1c0 / 4] = height;
            for i in 0..width * height {
                descriptors[i as usize] = (random_word(&mut seed) % 32) << 22 | i;
            }
            n
        }
    };
    heap.blocks.insert(SYSTEM, system);
    let mut table = vec![0; 7];
    table[5] = COUNT_METHOD;
    table[6] = ROW_METHOD;
    heap.blocks.insert(SYSTEM_TABLE, table);
    heap.blocks.insert(DESCRIPTORS, descriptors);
    let mut alternate = vec![0; 64];
    for (slot, hits) in alternate.iter_mut().zip([2, 4, 1, 3, 4, 5]) {
        *slot = hits << 22;
    }
    heap.blocks.insert(ALTERNATE, alternate);
    heap.blocks.insert(0x7100, vec![0, 0, 0, 0, 0, 0, 0, 0, 1]);
    heap.blocks.insert(0x7200, vec![0; 9]);
    for (i, (table, value)) in rows.into_iter().enumerate() {
        heap.blocks
            .insert(0x5000 + i as u32 * 0x20, vec![table, value]);
    }
    heap.blocks.insert(EXCEPTION, vec![0; 66]);
    let message = b"oracle allocation\0";
    let words = message
        .chunks(4)
        .map(|chunk| {
            let mut bytes = [0; 4];
            bytes[..chunk.len()].copy_from_slice(chunk);
            u32::from_le_bytes(bytes)
        })
        .collect();
    heap.blocks.insert(IMAGE + 0x3d2a8, words);
    Fixture {
        heap,
        rows: row_count,
    }
}

struct Host {
    mode: u32,
    rows: u32,
    counts: u32,
    serial: u32,
    allocations: Vec<(u32, u32)>,
    events: Vec<u32>,
}

impl SystemRebuildHost for Host {
    fn area_count(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        system: u32,
        method: u32,
        site: u32,
    ) -> u32 {
        assert_eq!(system, SYSTEM);
        assert_eq!(method, COUNT_METHOD);
        let result = if self.mode == 4 && self.counts == 0 {
            2
        } else {
            self.rows
        };
        self.counts += 1;
        self.events.extend([1, site, result]);
        result
    }

    fn area_row(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        system: u32,
        method: u32,
        index: u32,
        site: u32,
    ) -> u32 {
        assert_eq!(system, SYSTEM);
        assert_eq!(method, ROW_METHOD);
        assert!(index < self.rows);
        let row = 0x5000 + index * 0x20;
        self.events.extend([2, site, index, row]);
        row
    }

    fn log(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        rva: u32,
        stream: u32,
        arg: u32,
        site: u32,
    ) -> u32 {
        self.events.extend([4, site, rva, stream, arg]);
        if (self.mode == 36 && site == 0x1def6) || (self.mode == 37 && site == 0x1defd) {
            heap.set_word(SYSTEM + 0x1c0, if self.mode == 36 { 7 } else { 5 }, 0);
            heap.set_word(SYSTEM + 0x1bc, 9, 0);
        }
        if self.mode == 39 && site == 0x1def6 {
            stack.fld_m32(0x7f800001);
            stack.fstp_st0();
        }
        IMAGE + 0x43420
    }
}

impl PlayerRowMemory for Host {
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, site: u32) -> u32 {
        let serial = self.serial;
        self.serial += 1;
        if serial == 0 && (self.mode == 34 || self.mode == 35) {
            heap.set_word(SYSTEM + 0x1bc, if self.mode == 34 { 2 } else { 1 }, 0);
            heap.set_word(SYSTEM + 0x1c0, if self.mode == 34 { 3 } else { 1 }, 0);
            heap.set_word(SYSTEM + 0x1c4, ALTERNATE, 0);
        }
        if (self.mode == 32 && serial == 0) || (self.mode == 33 && serial == 1) {
            self.events.extend([3, site, bytes, 0]);
            return 0;
        }
        let id = 0x10000 + serial * 0x10000;
        heap.blocks
            .insert(id, vec![0xcccccccc; (bytes / 4) as usize]);
        self.allocations.push((id, bytes));
        self.events.extend([3, site, bytes, id]);
        id
    }

    fn delete(&mut self, heap: &mut Heap, address: u32, site: u32) -> u32 {
        let index = self
            .allocations
            .iter()
            .position(|&(id, _)| id == address)
            .unwrap();
        let (_, bytes) = self.allocations.remove(index);
        self.events.extend([5, site, address, bytes / 4]);
        self.events.extend(heap.blocks.remove(&address).unwrap());
        if self.mode == 38 && site == 0x2838c {
            heap.set_word(SYSTEM + 0x1bc, 1, 0);
            heap.set_word(SYSTEM + 0x1c0, 1, 0);
            heap.set_word(SYSTEM + 0x1c4, ALTERNATE, 0);
        }
        0x1234_5678
    }
}

fn result_words() -> Vec<u32> {
    let mut output = Vec::new();
    for mode in 0..40 {
        let Fixture { mut heap, rows } = fixture(mode);
        let mut host = Host {
            mode,
            rows,
            counts: 0,
            serial: 0,
            allocations: Vec::new(),
            events: Vec::new(),
        };
        let mut stack = X87Stack::EMPTY;
        if mode == 1 || mode >= 34 {
            stack.fld_m32(0x3fc00000);
            stack.fld_m32(0xc0100000);
        }
        let result = rebuild_system_statistics_1d910(
            &mut heap,
            &mut stack,
            SYSTEM,
            SystemRebuildCall {
                image: IMAGE,
                exception: EXCEPTION,
            },
            &mut host,
        );
        assert_eq!(result.is_err(), mode == 32 || mode == 33);
        assert!(host.allocations.is_empty());
        output.extend([mode, result.unwrap_or(0)]);
        if result.is_ok() {
            output.extend([0x007f, u32::from(stack.status), u32::from(stack.tags)]);
            for bytes in stack.st.as_flattened().chunks_exact(4) {
                output.push(u32::from_le_bytes(bytes.try_into().unwrap()));
            }
        } else {
            output.extend([0; 23]);
        }
        output.extend_from_slice(heap.blocks.get(&SYSTEM).unwrap());
        output.extend_from_slice(heap.blocks.get(&DESCRIPTORS).unwrap());
        output.extend_from_slice(heap.blocks.get(&ALTERNATE).unwrap());
        output.extend(result.err().unwrap_or([0; 6]));
        output.extend_from_slice(heap.blocks.get(&EXCEPTION).unwrap());
        output.push(host.events.len() as u32);
        output.extend(host.events);
    }
    output
}

#[test]
fn rebuild_releases_histogram_and_preserves_descriptor_data() {
    let words = result_words();
    assert!(!words.is_empty());
    let mut fixture = fixture(2);
    let descriptors = fixture.heap.blocks.get(&DESCRIPTORS).unwrap().clone();
    let mut host = Host {
        mode: 2,
        rows: fixture.rows,
        counts: 0,
        serial: 0,
        allocations: Vec::new(),
        events: Vec::new(),
    };
    let mut stack = X87Stack::EMPTY;
    rebuild_system_statistics_1d910(
        &mut fixture.heap,
        &mut stack,
        SYSTEM,
        SystemRebuildCall {
            image: IMAGE,
            exception: EXCEPTION,
        },
        &mut host,
    )
    .unwrap();
    assert!(host.allocations.is_empty());
    assert_eq!(host.serial, 2);
    assert_eq!(fixture.heap.blocks.get(&DESCRIPTORS).unwrap(), &descriptors);
    assert_eq!(fixture.heap.word(SYSTEM + 0x1b0, 0), 0x3bc00000);
    assert_eq!(fixture.heap.word(SYSTEM + 0x1b4, 0), 0x3b800000);
}

#[test]
#[ignore = "requires the verified GOG ArealMap.dll and x86 system-rebuild oracle"]
fn rebuild_matches_native_statistics_and_histogram() {
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let oracle = std::env::var_os("FPARKAN_AREALMAP_SYSTEM_REBUILD_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/arealmap-system-rebuild.exe")
        });
    let native = Command::new(oracle)
        .arg(root.join("ArealMap.dll"))
        .current_dir(&root)
        .output()
        .expect("launch native System rebuild oracle");
    assert!(
        native.status.success(),
        "native oracle: {} {}",
        native.status,
        String::from_utf8_lossy(&native.stderr)
    );
    assert_eq!(native.stdout.len() % 4, 0);
    let expected: Vec<u32> = native
        .stdout
        .chunks_exact(4)
        .map(|word| u32::from_le_bytes(word.try_into().unwrap()))
        .collect();
    let actual = result_words();
    if let Some(index) = actual.iter().zip(&expected).position(|(a, b)| a != b) {
        let start = index.saturating_sub(8);
        let end = (index + 9).min(actual.len()).min(expected.len());
        panic!("native System rebuild word {index:#x}: expected {:08x}, got {:08x}; expected {:08x?}, actual {:08x?}",
            expected[index], actual[index], &expected[start..end], &actual[start..end]);
    }
    assert_eq!(actual.len(), expected.len());
}
