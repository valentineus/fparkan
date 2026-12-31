//! Compare the two Rust lookup paths on the licensed NRes corpus.
//! No native oracle is invoked by this test.

use crate::{decode, ReadProfile};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

#[derive(Default)]
struct Counts {
    valid: usize,
    invalid: usize,
    probes: usize,
    misses: usize,
    differences: usize,
    lookup_panics: usize,
    first_difference: Option<String>,
}

// Same file selection as the existing collect_nres_files corpus test.
fn collect(root: &Path, files: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in fs::read_dir(root)? {
        let path = entry?.path();
        if path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with('.'))
        {
            continue;
        }
        if path.is_dir() {
            collect(&path, files)?;
        } else if path.is_file() && path.metadata()?.len() >= 4 {
            let mut magic = [0; 4];
            fs::File::open(&path)?.read_exact(&mut magic)?;
            if &magic == b"NRes" {
                files.push(path);
            }
        }
    }
    Ok(())
}

fn scan(bytes: Vec<u8>, location: &str, counts: &mut Counts) {
    let document = decode(bytes.into(), ReadProfile::Compatible)
        .unwrap_or_else(|error| panic!("{location}: {error}"));
    if document.lookup_order_valid() {
        counts.valid += 1;
    } else {
        counts.invalid += 1;
    }

    for row in document.entries() {
        let name = row.name_bytes();
        // A malformed sort index can make either lookup path panic.
        let compatible = std::panic::catch_unwind(|| document.find_bytes(name)).map_err(|_| ());
        let direct =
            std::panic::catch_unwind(|| document.find_by_lookup(Some(name))).map_err(|_| ());
        counts.probes += 1;
        if compatible.is_err() || direct.is_err() {
            counts.lookup_panics += 1;
        }
        // A duplicate may resolve to another physical row. Both paths must
        // still select the same entry and name an existing matching entry.
        let matches_name = |result: &Result<Option<crate::EntryId>, ()>| {
            result
                .as_ref()
                .ok()
                .copied()
                .flatten()
                .and_then(|id| document.entry(id))
                .is_some_and(|entry| entry.name_bytes().eq_ignore_ascii_case(name))
        };
        if !matches_name(&compatible) || !matches_name(&direct) || compatible != direct {
            counts.differences += 1;
            counts.first_difference.get_or_insert_with(|| {
                format!(
                    "{location}, row {}, name {name:?}: find_bytes={compatible:?}, find_by_lookup={direct:?}",
                    row.id().0
                )
            });
        }

        let payload = document.payload(row.id()).expect("decoded row payload");
        if payload.starts_with(b"NRes") {
            let nested = format!("{location}::row {}", row.id().0);
            scan(payload.to_vec(), &nested, counts);
        }
    }

    // Entry names occupy at most NAME_LEN bytes. A longer ASCII name cannot
    // match any row, even if the corpus contains duplicates.
    let absent = vec![b'~'; crate::NAME_LEN + 1];
    let direct_miss =
        std::panic::catch_unwind(|| document.find_by_lookup(Some(&absent))).map_err(|_| ());
    counts.misses += 1;
    if direct_miss.is_err() {
        counts.lookup_panics += 1;
    }
    if direct_miss != Ok(None) {
        counts.differences += 1;
        counts.first_difference.get_or_insert_with(|| {
            format!("{location}, absent name: find_by_lookup={direct_miss:?}")
        });
    }
}

#[test]
#[ignore = "requires the licensed part 1 NRes corpus"]
fn licensed_compatible_lookup_matches_direct_lookup() {
    let root =
        PathBuf::from(std::env::var_os("FPARKAN_CORPUS_PART1_ROOT").expect("licensed corpus root"));
    let mut files = Vec::new();
    collect(&root, &mut files).expect("enumerate licensed NRes files");
    files.sort();
    assert_eq!(files.len(), 120, "part 1 NRes file count");
    let mut counts = Counts::default();
    for path in &files {
        let bytes = fs::read(path).expect("read licensed NRes file");
        scan(bytes, &path.display().to_string(), &mut counts);
    }
    eprintln!(
        "NRes tables: valid={}, invalid={}, probes={}, misses={}, differences={}, lookup_panics={}, first={:?}",
        counts.valid,
        counts.invalid,
        counts.probes,
        counts.misses,
        counts.differences,
        counts.lookup_panics,
        counts.first_difference
    );
    assert_eq!(
        counts.valid + counts.invalid,
        555,
        "part 1 nested table count"
    );
    assert_eq!(counts.probes, 12_936, "part 1 row count");
    assert_eq!(counts.misses, 555, "one direct miss per table");
    assert_eq!(counts.lookup_panics, 0, "lookup panics");
    assert!(
        counts.first_difference.is_none(),
        "{:?}",
        counts.first_difference
    );
}
