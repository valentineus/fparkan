use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use fparkan_render_vulkan::{NgiFiles, ResourceFileFixture};
use fparkan_vfs::MemoryVfs;

use super::GameFiles;

const LIB: &[u8] = b"NRes\x00\x01\x00\x00\x00\x00\x00\x00\x10\x00\x00\x00";

struct TempFixture(PathBuf);

impl TempFixture {
    fn new() -> Self {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp");
        std::fs::create_dir_all(&base).unwrap();
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = base.join(format!("resource-path-r55-{}-{nonce}", std::process::id()));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for TempFixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

// The wire roots stay portable. Only this test maps them to its own directories.
struct MappedRoots {
    game: GameFiles,
    roots: [PathBuf; 2],
    calls: Mutex<Vec<(bool, usize, Vec<u8>)>>,
}

impl MappedRoots {
    fn index(root: &Path) -> usize {
        if root == Path::new(r"C:\First\") {
            0
        } else if root == Path::new(r"C:\Second\") {
            1
        } else {
            panic!("unexpected root {root:?}");
        }
    }
}

impl NgiFiles for MappedRoots {
    fn read(&self, name: &[u8]) -> Option<Arc<[u8]>> {
        self.game.read(name)
    }

    fn attributes(&self, name: &[u8]) -> Option<u32> {
        self.game.attributes(name)
    }

    fn read_from_root(&self, root: &Path, name: &[u8]) -> Option<Arc<[u8]>> {
        let index = Self::index(root);
        self.calls
            .lock()
            .unwrap()
            .push((true, index, name.to_vec()));
        self.game.read_from_root(&self.roots[index], name)
    }

    fn attributes_from_root(&self, root: &Path, name: &[u8]) -> Option<u32> {
        let index = Self::index(root);
        self.calls
            .lock()
            .unwrap()
            .push((false, index, name.to_vec()));
        self.game.attributes_from_root(&self.roots[index], name)
    }
}

#[test]
fn rooted_directory_open_and_nested_miss_follow_resolve_order() {
    let temp = TempFixture::new();
    let first = temp.0.join("first");
    let second = temp.0.join("second");
    std::fs::create_dir_all(first.join("sys.lib")).unwrap();
    std::fs::create_dir_all(second.join("nested")).unwrap();
    std::fs::write(first.join("nested"), b"not a directory").unwrap();
    std::fs::write(second.join("sys.lib"), LIB).unwrap();
    std::fs::write(second.join("ok.lib"), LIB).unwrap();
    std::fs::write(second.join("nested/sys.lib"), LIB).unwrap();

    let source = Arc::new(MappedRoots {
        game: GameFiles(Arc::new(MemoryVfs::default())),
        roots: [first, second],
        calls: Mutex::new(Vec::new()),
    });
    let mut files = ResourceFileFixture::new(source.clone(), &[br"C:\First", br"C:\Second"])
        .expect("set paths");
    assert_ne!(files.open(b"ok.lib"), 0);
    assert_eq!(
        *source.calls.lock().unwrap(),
        [
            (false, 0, b"ok.lib".to_vec()),
            (false, 1, b"ok.lib".to_vec()),
            (true, 1, b"ok.lib".to_vec()),
        ]
    );
    source.calls.lock().unwrap().clear();
    assert_ne!(files.open(br"nested\sys.lib"), 0);
    assert_eq!(
        *source.calls.lock().unwrap(),
        [
            (false, 0, br"nested\sys.lib".to_vec()),
            (false, 1, br"nested\sys.lib".to_vec()),
            (true, 1, br"nested\sys.lib".to_vec()),
        ]
    );
    source.calls.lock().unwrap().clear();
    // The directory wins Resolve. Opening it fails without trying the next root.
    assert_eq!(files.open(b"sys.lib"), 0);
    assert_eq!(
        *source.calls.lock().unwrap(),
        [
            (false, 0, b"sys.lib".to_vec()),
            (true, 0, b"sys.lib".to_vec())
        ]
    );
    source.calls.lock().unwrap().clear();
    assert_eq!(files.open(b"missing.lib"), 0);
    assert_eq!(
        *source.calls.lock().unwrap(),
        [
            (false, 0, b"missing.lib".to_vec()),
            (false, 1, b"missing.lib".to_vec())
        ]
    );
}
