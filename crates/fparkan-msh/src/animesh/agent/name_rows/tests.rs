use super::*;
use proptest::prelude::*;
use std::process::Command;

const BYTES: usize = 16 * 0x4c;
const REQUEST: usize = 6 * 4;
const RESPONSE: usize = 6 * 4 + 2 * BYTES;

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn backing(seed: u32) -> Vec<u8> {
    (0..BYTES)
        .map(|i| (seed.wrapping_add((i as u32).wrapping_mul(73)) ^ (i as u32 >> 3)) as u8)
        .collect()
}

struct Allocator {
    allow: bool,
    new: Option<Vec<u8>>,
    freed: Option<Vec<u8>>,
    calls: u32,
    size: u32,
}

impl AgentNameAllocator for Allocator {
    fn allocate_names(&mut self, size: u32) -> Option<Vec<u8>> {
        self.calls += 1;
        self.size = size;
        if self.allow && size as usize <= BYTES {
            self.new.take()
        } else {
            None
        }
    }

    fn release_names(&mut self, storage: Vec<u8>) {
        assert!(self.freed.replace(storage).is_none());
    }
}

fn packet(values: [u32; 6]) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    for (i, value) in values.into_iter().enumerate() {
        put(&mut bytes, i * 4, value);
    }
    bytes
}

fn run(bytes: &mut [u8]) -> u32 {
    let [requested, length, capacity, has_old, allow, seed] =
        std::array::from_fn(|i| word(bytes, i * 4));
    let old = backing(seed);
    let new = backing(!seed);
    let mut allocator = Allocator {
        allow: allow != 0,
        new: Some(new.clone()),
        freed: None,
        calls: 0,
        size: 0,
    };
    let mut rows = AgentNameRows {
        storage: (has_old != 0).then(|| old.clone()),
        length,
        capacity,
    };
    resize_agent_name_rows_3ed0(&mut rows, requested as i32, &mut allocator).unwrap();
    let allocated = allocator.new.is_none();
    let tag = if allocated {
        2
    } else if has_old != 0 {
        1
    } else {
        0
    };
    let released = allocator.freed.is_some();
    let old_result = if released {
        allocator.freed.as_ref().unwrap().as_slice()
    } else if !allocated && has_old != 0 {
        rows.storage.as_ref().unwrap()
    } else {
        &old
    };
    let new_result = if allocated {
        rows.storage.as_ref().unwrap()
    } else {
        allocator.new.as_ref().unwrap()
    };
    let reply = &mut bytes[REQUEST..];
    for (i, value) in [
        tag,
        rows.length,
        rows.capacity,
        allocator.calls,
        allocator.size,
        u32::from(released),
    ]
    .into_iter()
    .enumerate()
    {
        put(reply, i * 4, value);
    }
    reply[24..24 + BYTES].copy_from_slice(old_result);
    reply[24 + BYTES..].copy_from_slice(new_result);
    0
}

fn native(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let mut command = Command::new(
        std::env::var_os("FPARKAN_ANIMESH_NAME_ROWS_ORACLE").expect("x86 name rows oracle"),
    );
    let root = std::env::var_os("FPARKAN_GOG_ROOT").expect("GOG root");
    command.arg(std::path::Path::new(&root).join("AniMesh.dll"));
    crate::oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
fn name_rows_resize_preserves_unused_bytes_and_failed_growth() {
    let mut failed = packet([3, 1, 2, 1, 0, 0x1234]);
    assert_eq!(run(&mut failed), 0);
    let reply = &failed[REQUEST..];
    assert_eq!(
        (0..6).map(|i| word(reply, i * 4)).collect::<Vec<_>>(),
        [1, 3, 2, 1, 4 * 0x4c, 0]
    );
    assert_eq!(&reply[24..24 + BYTES], backing(0x1234));
    assert_eq!(&reply[24 + BYTES..], backing(!0x1234));

    let mut grown = packet([3, 1, 2, 1, 1, 0x1234]);
    assert_eq!(run(&mut grown), 0);
    let reply = &grown[REQUEST..];
    assert_eq!(
        (0..6).map(|i| word(reply, i * 4)).collect::<Vec<_>>(),
        [2, 3, 4, 1, 4 * 0x4c, 1]
    );
    let new = &reply[24 + BYTES..];
    assert_eq!(&new[..0x4c], &backing(0x1234)[..0x4c]);
    for row in new[0x4c..4 * 0x4c].chunks_exact(0x4c) {
        assert_eq!([row[0], row[0x20]], [0, 0]);
        assert_eq!(&row[0x40..0x44], &[0xff; 4]);
        assert_eq!(&row[0x48..0x4c], &[0xff; 4]);
    }
    assert_eq!(&new[4 * 0x4c..], &backing(!0x1234)[4 * 0x4c..]);

    // Signed negative requests skip initialization even when the wrapped
    // allocation size is small enough to succeed.
    let mut negative = packet([i32::MIN as u32, 1, 1, 1, 1, 0x1234]);
    assert_eq!(run(&mut negative), 0);
    let reply = &negative[REQUEST..];
    assert_eq!(
        (0..6).map(|i| word(reply, i * 4)).collect::<Vec<_>>(),
        [2, 0x8000_0000, 0x8000_0001, 1, 0x4c, 1]
    );
    let new = &reply[24 + BYTES..];
    assert_eq!(&new[..0x4c], &backing(0x1234)[..0x4c]);
    assert_eq!(&new[0x4c..], &backing(!0x1234)[0x4c..]);
}

#[test]
fn wrapped_positive_allocation_reports_the_full_required_size() {
    let mut rows = AgentNameRows {
        storage: None,
        length: 0,
        capacity: 0,
    };
    let mut allocator = Allocator {
        allow: true,
        new: Some(vec![0; 0x4c]),
        freed: None,
        calls: 0,
        size: 0,
    };
    let result = resize_agent_name_rows_3ed0(&mut rows, 1 << 30, &mut allocator);
    assert_eq!(
        result,
        Err(NameRowsError::AllocationTooShort {
            required: ((1u64 << 30) + 1) * 0x4c,
            actual: 0x4c,
        })
    );
    assert_eq!((allocator.calls, allocator.size), (1, 0x4c));
    assert_eq!((rows.length, rows.capacity), (0, 0));
    assert!(rows.storage.is_none());
}

#[test]
#[ignore = "requires the SHA-checked GOG AniMesh.dll and x86 name rows oracle"]
fn name_rows_matches_animesh_3ed0() {
    crate::property::compare(
        "AniMesh.dll RVA 0x3ed0",
        crate::property::seed(0x3ed0),
        256,
        (
            prop_oneof![-2i32..=12, Just(i32::MIN), Just(i32::MAX)],
            0u32..=8,
            any::<u32>(),
            any::<bool>(),
            any::<bool>(),
            any::<u32>(),
        ),
        |(requested, capacity, length_seed, has_old, allow, seed)| {
            let length = length_seed % (capacity + 1);
            let allow = allow && requested != i32::MAX && (requested != i32::MIN || length <= 1);
            packet([
                requested as u32,
                length,
                capacity,
                u32::from(has_old || length != 0),
                u32::from(allow),
                seed,
            ])
        },
        native,
        run,
    );
}
