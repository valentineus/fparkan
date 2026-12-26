use std::collections::BTreeMap;
use std::path::Path;

use super::{file_offset, gog_root, ledger_size, mask_highlow, relocations, u32_at};
use crate::{sha256, sha256_hex};

const WORLD: &str = "World3D.dll";
const FASSIGN: u32 = 0x1828a;
const DECIMAL: u32 = 0x1ecc9;
const IEEE: u32 = 0x1d330;
const SINGLE: u32 = 0x1d4b2;
const DOUBLE: u32 = 0x1d49c;

// Module, __fassign, decimal-to-LD12 and the common LD12-to-IEEE routine.
const COPIES: &[(&str, u32, u32, u32)] = &[
    (WORLD, FASSIGN, DECIMAL, IEEE),
    ("AniMesh.dll", 0x19c65, 0x1eb9e, 0x1d0d1),
    ("ArealMap.dll", 0x2f6e1, 0x349d5, 0x341a7),
    ("Behavior.dll", 0x4dc05, 0x54e61, 0x52293),
    ("Control.dll", 0x33a0c, 0x399b7, 0x36158),
    ("Effect.dll", 0x153c3, 0x1c027, 0x1953c),
    ("iron3d.dll", 0xb8006, 0xbf536, 0xbe9cc),
    ("MisLoad.dll", 0x8c45, 0xca60, 0xb5aa),
    ("Ngi32.dll", 0x2b29e, 0x2f661, 0x2df57),
    ("services.dll", 0x1314f, 0x17bf8, 0x165d0),
    ("Terrain.dll", 0x5983e, 0x614af, 0x5f65b),
    ("Wizard.dll", 0x4cc1, 0xa4e8, 0x8c66),
];

// Canonical RVA, body size, and (CALL instruction offset, canonical target).
// Calls to leaves outside this comparison still have their targets
// checked for consistent pairing where they are called more than once.
type Routine = (u32, usize, &'static [(usize, u32)]);
const ROUTINES: &[Routine] = &[
    (FASSIGN, 62, &[(0x12, 0x1d4c8), (0x2d, 0x1d4f5)]),
    (0x1d4c8, 45, &[(0x17, DECIMAL), (0x23, DOUBLE)]),
    (0x1d4f5, 45, &[(0x17, DECIMAL), (0x23, SINGLE)]),
    (
        DECIMAL,
        1185,
        &[
            (0x14a, 0x1bbd1),
            (0x1bb, 0x1bbd1),
            (0x21c, 0x1bbd1),
            (0x308, 0x1bbd1),
            (0x352, 0x1bbd1),
            (0x3ca, 0x1ec02),
            (0x440, 0x1fa0e),
        ],
    ),
    (DOUBLE, 22, &[(0x0d, IEEE)]),
    (SINGLE, 22, &[(0x0d, IEEE)]),
    (
        IEEE,
        364,
        &[
            (0x4d, 0x1d288),
            (0x5f, 0x1d27c),
            (0x75, 0x1d261),
            (0x81, 0x1d1d5),
            (0x9e, 0x1d27c),
            (0xb6, 0x1d261),
            (0xc0, 0x1d2a3),
            (0xcc, 0x1d1d5),
            (0xda, 0x1d2a3),
            (0xf1, 0x1d27c),
            (0x101, 0x1d2a3),
            (0x125, 0x1d2a3),
        ],
    ),
    (0x1bbd1, 117, &[(0x5e, 0x1e488)]),
    (
        0x1ec02,
        199,
        &[
            (0x30, 0x1eba7),
            (0x36, 0x1eba7),
            (0x40, 0x1eb49),
            (0x46, 0x1eba7),
            (0x61, 0x1eb49),
            (0xac, 0x1eba7),
        ],
    ),
    (0x1fa0e, 124, &[(0x69, 0x1f7ee)]),
    (
        0x1f7ee,
        544,
        &[(0xf5, 0x1eb28), (0x13c, 0x1eba7), (0x17d, 0x1ebd5)],
    ),
    (
        0x1eb49,
        94,
        &[
            (0xf, 0x1eb28),
            (0x23, 0x1eb28),
            (0x3b, 0x1eb28),
            (0x53, 0x1eb28),
        ],
    ),
    (0x1eba7, 46, &[]),
    (0x1ebd5, 45, &[]),
    (0x1d1d5, 140, &[(0x48, 0x1d136), (0x57, 0x1d17f)]),
    (0x1d261, 27, &[]),
    (0x1d27c, 12, &[]),
    (0x1d288, 27, &[]),
    (0x1d2a3, 141, &[]),
    (0x1d136, 73, &[]),
    (0x1d17f, 86, &[(0x2b, 0x1eb28), (0x42, 0x1eb28)]),
    (0x1eb28, 33, &[]),
];

struct Image {
    bytes: Vec<u8>,
    fixups: Vec<u32>,
    base: u32,
}

impl Image {
    fn load(module: &str) -> Self {
        let path = gog_root().join(module);
        let bytes =
            std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let documented = include_str!("../../../../../docs/reference/original-binaries.md");
        let (_, gog_binaries) = documented.split_once("## Сборка GOG").unwrap();
        let module_cell = format!("`{module}`");
        let mut fields = gog_binaries
            .lines()
            .map(|line| line.split('|').map(str::trim).skip(1))
            .find_map(|mut fields| (fields.next() == Some(module_cell.as_str())).then_some(fields))
            .unwrap_or_else(|| panic!("{module} missing from GOG binary reference"));
        assert_eq!(
            bytes.len(),
            fields.next().unwrap().parse::<usize>().unwrap()
        );
        let digest = fields.next().unwrap().trim_matches('`');
        assert_eq!(sha256_hex(&sha256(&bytes)), digest, "{module} SHA-256");

        let fixups = relocations(&bytes);
        let base = u32_at(&bytes, u32_at(&bytes, 0x3c) as usize + 24 + 28);
        Self {
            bytes,
            fixups,
            base,
        }
    }

    fn read(&self, rva: u32, size: usize) -> &[u8] {
        let pos = file_offset(&self.bytes, rva);
        &self.bytes[pos..pos + size]
    }

    fn ieee_format(&self, wrapper: u32) -> &[u8] {
        let push = self.read(wrapper, 5);
        assert_eq!(push[0], 0x68);
        assert!(self.fixups.contains(&(wrapper + 1)));
        self.read(u32_at(push, 1) - self.base, 24)
    }
}

fn normalized_tree(module: &str, assign: u32, decimal: u32, ieee: u32) -> Vec<Vec<u8>> {
    let image = Image::load(module);
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/reference/ledger")
        .join(format!("{module}.tsv"));
    let ledger = std::fs::read_to_string(&path).unwrap();
    let crt_sizes: BTreeMap<_, _> = ledger
        .lines()
        .skip(1)
        .filter_map(|row| {
            let mut fields = row.split('\t');
            let rva = fields.next()?;
            let size = fields.next()?;
            fields.next()?;
            (fields.next()? == "crt").then(|| {
                (
                    u32::from_str_radix(rva.trim_start_matches("0x"), 16).unwrap(),
                    size.parse::<usize>().unwrap(),
                )
            })
        })
        .collect();

    let mut addresses = BTreeMap::from([(FASSIGN, assign), (DECIMAL, decimal), (IEEE, ieee)]);
    let mut bodies = Vec::new();
    for &(canonical, size, calls) in ROUTINES {
        let rva = addresses[&canonical];
        assert_eq!(crt_sizes.get(&rva), Some(&size), "{module}+{rva:#x} CRT");
        let mut body = image.read(rva, size).to_vec();
        mask_highlow(&mut body, rva, &image.fixups);
        for &(at, target) in calls {
            assert_eq!(body[at], 0xe8, "{module}+{rva:#x} call at {at:#x}");
            let actual = (rva + u32::try_from(at).unwrap() + 5).wrapping_add(u32_at(&body, at + 1));
            let expected = addresses.entry(target).or_insert(actual);
            assert_eq!(actual, *expected, "{module}+{rva:#x} call at {at:#x}");
            body[at + 1..at + 5].fill(0);
        }
        bodies.push(body);
    }
    bodies.push(image.ieee_format(addresses[&SINGLE]).to_vec());
    bodies.push(image.ieee_format(addresses[&DOUBLE]).to_vec());
    println!(
        "{module} CRT: __fassign {assign:#x}, decimal {decimal:#x}, IEEE32 {:#x}, IEEE64 {:#x}, IEEE common {ieee:#x}",
        addresses[&SINGLE], addresses[&DOUBLE],
    );
    bodies
}

#[test]
#[ignore = "requires the original GOG DLLs"]
fn decimal_and_ld12_copies_match_gog() {
    let canonical = normalized_tree(WORLD, FASSIGN, DECIMAL, IEEE);
    for &(module, assign, decimal, ieee) in &COPIES[1..] {
        let copy = normalized_tree(module, assign, decimal, ieee);
        let names = ROUTINES
            .iter()
            .map(|routine| format!("World3D+{:#x}", routine.0))
            .chain(["IEEE32 format".to_owned(), "IEEE64 format".to_owned()]);
        for ((name, actual), expected) in names.zip(copy).zip(&canonical) {
            assert!(actual == *expected, "{module} differs from {name}");
        }
    }
    // ai.dll uses a different __fassign body and is outside this CRT family.
    assert_eq!(ledger_size("ai.dll", 0x21950), 72);
}
