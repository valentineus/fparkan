use super::*;

const SHADE: u32 = 0x10000;
const OWNERS: [u32; 2] = [0x20000, 0x21000];
const PARENTS: [u32; 2] = [0x30000, 0x31000];
const INTERFACES: [[u32; 2]; 3] = [OWNERS, [0x30004, 0x31004], [0x30008, 0x31008]];

struct Fixture {
    next: u32,
    queries: Vec<(u32, [u32; 3], u32)>,
    frees: Vec<u32>,
    replace: Option<u32>,
    query_mode: u32,
}

impl LightAllocator for Fixture {
    fn light_new(&mut self, heap: &mut Heap, bytes: u32, _: u32) -> u32 {
        let address = self.next;
        self.next += 0x10000;
        assert!(heap
            .blocks
            .insert(address, vec![0xbaadf00d; bytes as usize / 4])
            .is_none());
        address
    }

    fn light_delete(&mut self, heap: &mut Heap, address: u32, _: u32) {
        self.frees.push(address);
        if address != 0 {
            assert!(heap.blocks.remove(&address).is_some());
        }
    }
}

impl ShadeLightHost for Fixture {
    fn query_parent(
        &mut self,
        heap: &mut Heap,
        parent: u32,
        iid: u32,
        out: &mut u32,
    ) -> Result<u32, LightError> {
        let counts = HEADERS.map(|offset| heap.word(SHADE + offset + 4, 0));
        self.queries.push((iid, counts, *out));
        let which = PARENTS.iter().position(|&p| p == parent).unwrap();
        let group = match iid {
            0x18 => 1,
            6 => 2,
            _ => return Ok(0),
        };
        if self.query_mode == 1 {
            return Ok(0);
        }
        *out = INTERFACES[group][which];
        if iid == 0x18 {
            if let Some(replacement) = self.replace.take() {
                heap.set_word(SHADE + HEADERS[1], replacement, 0);
            }
        }
        Ok(u32::from(self.query_mode != 2))
    }
}

fn fixture() -> (Fixture, Heap) {
    let mut heap = Heap::default();
    heap.blocks.insert(SHADE, vec![0xa5a5a5a5; 0x1950 / 4]);
    for (owner, parent) in OWNERS.into_iter().zip(PARENTS) {
        let mut words = vec![0; 8];
        words[0] = 0x10066184;
        words[1] = parent;
        heap.blocks.insert(owner, words);
    }
    let mut host = Fixture {
        next: 0x100000,
        queries: Vec::new(),
        frees: Vec::new(),
        replace: None,
        query_mode: 0,
    };
    construct_27bf6(&mut host, &mut heap, SHADE);
    (host, heap)
}

fn normalized(value: u32, group: usize) -> u32 {
    if value == 0 {
        return 0;
    }
    INTERFACES[group].iter().position(|&p| p == value).unwrap() as u32 + 1
}

fn headers(heap: &Heap) -> ([u32; 3], [u32; 3]) {
    (
        HEADERS.map(|o| heap.word(SHADE + o + 4, 0)),
        HEADERS.map(|o| heap.word(SHADE + o + 8, 0)),
    )
}

fn item(heap: &Heap, group: usize, index: u32) -> u32 {
    let data = heap.word(SHADE + HEADERS[group], 0);
    normalized(heap.word(data + index * 4, 0), group)
}

fn line(out: &mut String, tag: &str, words: impl IntoIterator<Item = u32>) {
    use std::fmt::Write;
    write!(out, "{tag}").unwrap();
    for word in words {
        write!(out, " {word:08x}").unwrap();
    }
    out.push('\n');
}

fn scenario() -> String {
    let (mut host, mut heap) = fixture();
    let mut out = String::new();
    for i in 0..101 {
        let result = register_2a830(&mut host, &mut heap, SHADE, OWNERS[i % 2]).unwrap();
        let (counts, capacities) = headers(&heap);
        let q18 = host.queries[2 * i];
        let q6 = host.queries[2 * i + 1];
        assert_eq!((q18.0, q6.0, q18.2, q6.2), (0x18, 6, 0, 0));
        line(
            &mut out,
            "A",
            [i as u32, result]
                .into_iter()
                .chain(counts)
                .chain(capacities)
                .chain(q18.1)
                .chain(q6.1)
                .chain((0..3).map(|g| item(&heap, g, i as u32))),
        );
    }
    let result = unregister_2aa60(&mut host, &mut heap, SHADE, OWNERS[0]).unwrap();
    let (counts, capacities) = headers(&heap);
    line(
        &mut out,
        "R",
        [result].into_iter().chain(counts).chain(capacities),
    );
    for group in 0..3 {
        line(
            &mut out,
            "S",
            [group as u32]
                .into_iter()
                .chain((0..101).map(|i| item(&heap, group, i))),
        );
    }
    for i in 1..101 {
        let result = unregister_2aa60(&mut host, &mut heap, SHADE, OWNERS[i % 2]).unwrap();
        assert_eq!(result, (100 - i) as u32);
    }
    let (counts, capacities) = headers(&heap);
    line(&mut out, "Z", counts.into_iter().chain(capacities));
    let old = heap.word(SHADE + HEADERS[1], 0);
    let replacement = host.light_new(&mut heap, 120 * 4, 0);
    heap.blocks.get_mut(&old).unwrap().fill(0x12121212);
    heap.blocks.get_mut(&replacement).unwrap().fill(0x34343434);
    host.replace = Some(replacement);
    let result = register_2a830(&mut host, &mut heap, SHADE, OWNERS[0]).unwrap();
    let (counts, capacities) = headers(&heap);
    line(
        &mut out,
        "B",
        [result].into_iter().chain(counts).chain(capacities).chain([
            heap.word(old, 0),
            heap.word(old + 119 * 4, 0),
            item(&heap, 1, 0),
            heap.word(replacement + 119 * 4, 0),
        ]),
    );
    unregister_2aa60(&mut host, &mut heap, SHADE, OWNERS[0]).unwrap();
    host.light_delete(&mut heap, old, 0);
    for mode in [1, 2] {
        host.query_mode = mode;
        let result = register_2a830(&mut host, &mut heap, SHADE, OWNERS[0]).unwrap();
        let (counts, capacities) = headers(&heap);
        line(
            &mut out,
            "F",
            [mode, result]
                .into_iter()
                .chain(counts)
                .chain(capacities)
                .chain((0..3).map(|g| item(&heap, g, 0))),
        );
        unregister_2aa60(&mut host, &mut heap, SHADE, OWNERS[0]).unwrap();
    }
    destroy_284f9(&mut host, &mut heap, SHADE);
    assert_eq!(heap.blocks.len(), 3);
    out
}

#[test]
fn registration_growth_removal_and_callback_rebinding() {
    assert_eq!(scenario().lines().count(), 109);
    let (mut host, mut heap) = fixture();
    let old = heap.word(SHADE + HEADERS[1], 0);
    let replacement = host.light_new(&mut heap, 0x190, 0);
    host.replace = Some(replacement);
    assert_eq!(
        register_2a830(&mut host, &mut heap, SHADE, OWNERS[0]),
        Ok(1)
    );
    assert_eq!(heap.word(SHADE + HEADERS[1], 0), replacement);
    assert_eq!(heap.word(old, 0), 0xbaadf00d);
    assert_eq!(heap.word(replacement, 0), INTERFACES[1][0]);
    assert!(matches!(
        unregister_2aa60(&mut host, &mut heap, SHADE, 0x1234),
        Err(LightError::MissingRegistration { rva: 0x4fe60, .. })
    ));
    assert_eq!(headers(&heap).0, [1, 1, 1]);
    destroy_284f9(&mut host, &mut heap, SHADE);
    assert_eq!(host.frees.len(), 3);
    assert_eq!(host.frees[1], replacement);
}

#[test]
#[ignore = "requires GOG and the 32-bit terrain_shade_lights oracle"]
fn shade_lights_matches_original_full() {
    let root = std::path::PathBuf::from(
        std::env::var_os("FPARKAN_GOG_ROOT")
            .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into()),
    );
    let exe = std::env::var_os("FPARKAN_TERRAIN_SHADE_LIGHTS_ORACLE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/terrain_shade_lights.exe")
        });
    let output = std::process::Command::new(exe)
        .arg(root.join("AniMesh.dll"))
        .output()
        .expect("launch Terrain CShade light oracle");
    assert!(
        output.status.success(),
        "Terrain CShade light oracle: {:?}",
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
