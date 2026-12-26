use super::*;
use crate::shade_lights::{construct_27bf6, register_2a830};
use std::fmt::Write;

const SHADE: u32 = 0x10000;
const MANAGERS: [u32; 3] = [0x20000, 0x20100, 0x20200];
const WORLDS: [u32; 3] = [0x30000, 0x30100, 0x30200];
const IIDS18: [u32; 3] = [0x30010, 0x30110, 0x30210];
const IIDS6: [u32; 3] = [0x30020, 0x30120, 0x30220];
const WORLD_TABLE: u32 = 0x10001000;
const FILTER_TABLE: u32 = 0x10002000;
const OUTPUT: u32 = 0x40000;
const FILL: u32 = 0xcccccccc;

struct Fixture {
    next: u32,
    mode: u32,
    record: bool,
    events: Vec<(u32, u32, u32, u32)>,
    mutate_active: bool,
    mutate_local: bool,
    fail_new: bool,
}

impl LightAllocator for Fixture {
    fn light_new(&mut self, heap: &mut Heap, bytes: u32, _: u32) -> u32 {
        if std::mem::take(&mut self.fail_new) {
            return 0;
        }
        let address = self.next;
        self.next += 0x10000;
        assert!(heap
            .blocks
            .insert(address, vec![FILL; bytes as usize / 4])
            .is_none());
        address
    }
    fn light_delete(&mut self, heap: &mut Heap, address: u32, _: u32) {
        if address != 0 {
            assert!(heap.blocks.remove(&address).is_some());
        }
    }
}

impl ShadeLightHost for Fixture {
    fn query_parent(
        &mut self,
        _: &mut Heap,
        parent: u32,
        iid: u32,
        out: &mut u32,
    ) -> Result<u32, LightError> {
        let i = WORLDS.iter().position(|&w| w == parent).unwrap();
        if self.record {
            self.events
                .push((0, i as u32 + 1, iid, if *out == SHADE { 1 } else { *out }));
        }
        match iid {
            0x0e => {
                *out = MANAGERS[i];
                Ok(u32::from(self.mode != 1))
            }
            0x18 if self.mode == 2 => Ok(0),
            0x18 => {
                *out = IIDS18[i];
                Ok(1)
            }
            6 => {
                *out = IIDS6[i];
                Ok(u32::from(self.mode != 3))
            }
            _ => Ok(0),
        }
    }
}

impl SelectionHost for Fixture {
    fn query_selection(
        &mut self,
        heap: &mut Heap,
        receiver: u32,
        table: u32,
        iid: u32,
        out: &mut u32,
        rva: u32,
    ) -> Result<u32, LightError> {
        match table {
            LIGHT_TABLE => light::lifecycle::query_4c070(self, heap, receiver, iid, out),
            WORLD_TABLE => self.query_parent(heap, receiver, iid, out),
            _ => Err(LightError::MissingBinding {
                rva,
                receiver: table,
                slot: 0,
            }),
        }
    }

    fn active_count(
        &mut self,
        heap: &mut Heap,
        receiver: u32,
        table: u32,
        rva: u32,
    ) -> Result<u32, LightError> {
        assert_eq!(table, LIGHT_TABLE, "{rva:x}");
        let value = light::active_count_4c8e0(heap, receiver)?;
        if std::mem::take(&mut self.mutate_active) {
            let old = HEADERS.map(|o| heap.word(SHADE + o, 0));
            let replacement = HEADERS.map(|_| self.light_new(heap, 0x190, 0));
            for (group, (&base, &new)) in old.iter().zip(&replacement).enumerate() {
                let changed = [MANAGERS[1], IIDS18[2], IIDS6[2]][group];
                heap.set_word(base, changed, 0);
                heap.set_word(SHADE + HEADERS[group], new, 0);
            }
        }
        Ok(value)
    }

    fn local_count(
        &mut self,
        heap: &mut Heap,
        receiver: u32,
        table: u32,
        rva: u32,
    ) -> Result<u32, LightError> {
        assert_eq!(table, LIGHT_TABLE, "{rva:x}");
        let value = light::local_count_4c8f0(heap, receiver)?;
        if std::mem::take(&mut self.mutate_local) {
            for offset in HEADERS {
                let replacement = heap.word(SHADE + offset, 0);
                heap.set_word(replacement, 0, 0);
            }
        }
        Ok(value)
    }

    fn filter_class(
        &mut self,
        heap: &mut Heap,
        receiver: u32,
        table: u32,
    ) -> Result<u32, LightError> {
        if table != FILTER_TABLE {
            return Err(LightError::MissingBinding {
                rva: 0x2aec6,
                receiver: table,
                slot: 0x2c,
            });
        }
        let i = IIDS6.iter().position(|&p| p == receiver).unwrap();
        let class = heap.word(receiver + 4, 0);
        if self.record {
            self.events.push((1, i as u32 + 1, class, 0));
        }
        Ok(class)
    }
}

fn fixture() -> (Fixture, Heap) {
    let mut heap = Heap::default();
    heap.blocks.insert(SHADE, vec![FILL; 0x1950 / 4]);
    heap.blocks.insert(OUTPUT, vec![0xfefefefe; 3]);
    for i in 0..3 {
        let mut manager = vec![0; 8];
        manager[0] = LIGHT_TABLE;
        manager[1] = WORLDS[i];
        manager[2] = IIDS6[i];
        manager[6] = [1, 1, 0][i];
        manager[7] = [1, 0, 0][i];
        heap.blocks.insert(MANAGERS[i], manager);
        heap.blocks.insert(WORLDS[i], vec![WORLD_TABLE]);
        heap.blocks.insert(IIDS18[i], vec![0]);
        heap.blocks
            .insert(IIDS6[i], vec![FILTER_TABLE, [0, 7, 2][i]]);
    }
    let mut host = Fixture {
        next: 0x100000,
        mode: 0,
        record: false,
        events: Vec::new(),
        mutate_active: false,
        mutate_local: false,
        fail_new: false,
    };
    construct_27bf6(&mut host, &mut heap, SHADE);
    construct_27c59(&mut host, &mut heap, SHADE);
    (host, heap)
}

fn norm_base(heap: &Heap, value: u32) -> u32 {
    for (i, header) in SELECTED_HEADERS.into_iter().enumerate() {
        if value == heap.word(SHADE + header, 0) {
            return 0xd0000000 + i as u32;
        }
    }
    value
}

fn norm_item(group: usize, value: u32) -> u32 {
    let values = [MANAGERS, IIDS18, IIDS6][group];
    values
        .iter()
        .position(|&p| p == value)
        .map_or(value, |i| i as u32 + 1)
}

fn line(out: &mut String, tag: &str, words: impl IntoIterator<Item = u32>) {
    write!(out, "{tag}").unwrap();
    for word in words {
        write!(out, " {word:08x}").unwrap();
    }
    out.push('\n');
}

fn run_case(
    host: &mut Fixture,
    heap: &mut Heap,
    out: &mut String,
    id: u32,
    focus: u32,
    flags: u32,
    outputs: [u32; 3],
) {
    host.events.clear();
    host.record = true;
    let result = select_2abb0(host, heap, SHADE, focus, 0xdeadbeef, flags, outputs).unwrap();
    host.record = false;
    let counts = SELECTED_HEADERS.map(|h| norm_base(heap, heap.word(SHADE + h + 4, 0)));
    let capacities = SELECTED_HEADERS.map(|h| heap.word(SHADE + h + 8, 0));
    let outs = (0..3).map(|i| norm_base(heap, heap.word(OUTPUT + 4 * i, 0)));
    line(
        out,
        "C",
        [id, norm_base(heap, result)]
            .into_iter()
            .chain(counts)
            .chain(capacities)
            .chain(outs),
    );
    for group in 0..3 {
        let header = SHADE + SELECTED_HEADERS[group];
        let count = heap.word(header + 4, 0);
        let capacity = heap.word(header + 8, 0);
        let base = heap.word(header, 0);
        if count <= capacity && count <= 120 {
            let shown = count + u32::from(count < 100);
            line(
                out,
                "R",
                [group as u32]
                    .into_iter()
                    .chain((0..shown).map(|i| norm_item(group, heap.word(base + i * 4, 0)))),
            );
        } else {
            line(out, "R", [group as u32]);
        }
    }
    for &(kind, object, value, seed) in &host.events {
        line(
            out,
            if kind == 0 { "Q" } else { "F" },
            [object, value, seed],
        );
    }
}

fn scenario() -> String {
    let (mut host, mut heap) = fixture();
    for i in [0, 1, 2, 0] {
        register_2a830(&mut host, &mut heap, SHADE, MANAGERS[i]).unwrap();
    }
    let mut out = String::new();
    let normal = [OUTPUT, OUTPUT + 4, OUTPUT + 8];
    run_case(&mut host, &mut heap, &mut out, 0, 0, 0, normal);
    run_case(&mut host, &mut heap, &mut out, 1, IIDS18[1], 0, normal);
    run_case(&mut host, &mut heap, &mut out, 2, IIDS18[1], 2, normal);
    heap.set_word(IIDS6[1] + 4, 0x80000007, 0);
    run_case(&mut host, &mut heap, &mut out, 3, IIDS18[1], 2, normal);
    heap.set_word(IIDS6[1] + 4, 7, 0);
    run_case(&mut host, &mut heap, &mut out, 4, WORLDS[1], 1, normal);
    run_case(&mut host, &mut heap, &mut out, 5, WORLDS[1], 3, [OUTPUT; 3]);
    run_case(&mut host, &mut heap, &mut out, 6, WORLDS[2], 1, [0; 3]);
    host.mode = 1;
    run_case(&mut host, &mut heap, &mut out, 7, WORLDS[0], 1, normal);
    host.mode = 2;
    run_case(&mut host, &mut heap, &mut out, 8, WORLDS[0], 1, normal);
    host.mode = 3;
    run_case(
        &mut host,
        &mut heap,
        &mut out,
        9,
        WORLDS[0],
        1,
        [SHADE + 0x18d8, 0, 0],
    );
    host.mode = 0;
    for _ in 0..98 {
        register_2a830(&mut host, &mut heap, SHADE, MANAGERS[0]).unwrap();
    }
    run_case(&mut host, &mut heap, &mut out, 10, IIDS18[1], 0, normal);
    for capacity in [1u32, 0x40000000, 0x80000000, 0xc0000000, 0x40000001] {
        let (mut host, mut heap) = fixture();
        let header = SHADE + SELECTED_HEADERS[0];
        let old = heap.word(header, 0);
        heap.set_word(old, 0xabcdef01, 0);
        heap.set_word(header + 4, capacity, 0);
        heap.set_word(header + 8, capacity, 0);
        heap.set_word(OUTPUT, 0x12345678, 0);
        let result = append_word_2cca0(&mut host, &mut heap, header, OUTPUT).unwrap();
        let data = heap.word(header, 0);
        line(
            &mut out,
            "D",
            [
                capacity,
                result,
                heap.word(header + 4, 0),
                heap.word(header + 8, 0),
                heap.word(data, 0),
                if capacity & 0x3fff_ffff != 0 {
                    heap.word(data + 4, 0)
                } else {
                    0
                },
            ],
        );
    }
    out
}

#[test]
fn selection_callbacks_use_latched_bases_and_saved_identities() {
    let (mut host, mut heap) = fixture();
    register_2a830(&mut host, &mut heap, SHADE, MANAGERS[0]).unwrap();
    let old = HEADERS.map(|h| heap.word(SHADE + h, 0));
    host.mutate_active = true;
    host.mutate_local = true;
    // Manager 1 has no local lights, so the focus matches the saved IID18.
    assert_eq!(
        select_2abb0(&mut host, &mut heap, SHADE, IIDS18[2], 0, 2, [0; 3]),
        Ok(1)
    );
    for (base, expected) in old.into_iter().zip([MANAGERS[1], IIDS18[2], IIDS6[2]]) {
        heap.set_word(base, expected, 0);
    }
    for (group, expected) in [MANAGERS[1], IIDS18[2], IIDS6[2]].into_iter().enumerate() {
        let base = heap.word(SHADE + SELECTED_HEADERS[group], 0);
        assert_eq!(heap.word(base, 0), expected);
    }
}

#[test]
fn indirect_append_reads_source_after_growth_and_preserves_failure_effects() {
    let (mut host, mut heap) = fixture();
    let header = SHADE + SELECTED_HEADERS[0];
    let original = heap.word(header, 0);
    heap.set_word(header + 4, 1, 0);
    heap.set_word(header + 8, 1, 0);
    heap.set_word(original, 0x12345678, 0);
    assert_eq!(
        append_word_2cca0(&mut host, &mut heap, header, header),
        Ok(1)
    );
    let grown = heap.word(header, 0);
    assert_ne!(grown, original);
    assert!(!heap.mapped(original));
    assert_eq!(heap.word(grown, 0), 0x12345678);
    assert_eq!(heap.word(grown + 4, 0), grown);
    heap.set_word(header + 4, 21, 0);
    host.fail_new = true;
    assert_eq!(
        append_word_2cca0(&mut host, &mut heap, header, header),
        Err(LightError::Write {
            rva: 0x2cce2,
            address: 0
        })
    );
    assert_eq!(heap.word(header, 0), grown);
    assert_eq!(heap.word(header + 4, 0), 21);
}

#[test]
fn focus_scan_filter_growth_and_aliases() {
    let trace = scenario();
    let cases: Vec<Vec<u32>> = trace
        .lines()
        .filter_map(|line| line.strip_prefix("C "))
        .map(|line| {
            line.split_whitespace()
                .map(|word| u32::from_str_radix(word, 16).unwrap())
                .collect()
        })
        .collect();
    let expected = [2, 3, 2, 3, 1, 1, 0, 2, 1, 0xd0000000, 101];
    assert_eq!(cases.len(), expected.len());
    for (id, (case, result)) in cases.iter().zip(expected).enumerate() {
        assert_eq!(&case[..2], &[id as u32, result]);
    }
    assert_eq!(&cases[5][8..11], &[0xd0000002, 0xd0000001, 0xd0000002]);
    assert_eq!(&cases[9][2..5], &[0xd0000000, 1, 1]);
    assert_eq!(&cases[10][5..8], &[120; 3]);
}

#[test]
#[ignore = "requires GOG and the 32-bit terrain_shade_lights oracle"]
fn selection_matches_original_full() {
    let root = std::path::PathBuf::from(
        std::env::var_os("FPARKAN_GOG_ROOT")
            .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into()),
    );
    let exe = std::env::var_os("FPARKAN_TERRAIN_SHADE_SELECTION_ORACLE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/terrain_shade_lights.exe")
        });
    let output = std::process::Command::new(exe)
        .arg(root.join("AniMesh.dll"))
        .arg("--selection")
        .output()
        .expect("launch Terrain CShade selection oracle");
    assert!(
        output.status.success(),
        "Terrain selection oracle: {:?}",
        output.status
    );
    let native = String::from_utf8(output.stdout)
        .unwrap()
        .replace("\r\n", "\n");
    let rust = scenario();
    for (i, (actual, expected)) in rust.lines().zip(native.lines()).enumerate() {
        assert_eq!(actual, expected, "line {i}");
    }
    assert_eq!(rust.lines().count(), native.lines().count());
}
