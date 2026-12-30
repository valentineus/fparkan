use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use fparkan_x87::ngi32::driver::{DriverCom, Heap};
use fparkan_x87::ngi32::resfile::{
    get_res_path_11700, open_res_file_ex_11a80, set_paths_11800, ResFiles,
};

use super::super::dx7::Dx7;
use super::NgiFiles;

// An empty, valid NRes library.
const LIB: &[u8] = b"NRes\x00\x01\x00\x00\x00\x00\x00\x00\x10\x00\x00\x00";

#[derive(Default)]
struct Files {
    directory_first: bool,
    calls: Mutex<Vec<(bool, Option<PathBuf>, Vec<u8>)>>,
}

impl Files {
    fn record(&self, read: bool, root: Option<&Path>, name: &[u8]) {
        self.calls
            .lock()
            .unwrap()
            .push((read, root.map(Path::to_path_buf), name.to_vec()));
    }

    fn exists(root: Option<&Path>, name: &[u8]) -> bool {
        match root {
            None => name == b"local.lib",
            Some(root) if root == Path::new(r"C:\First\") => name == b"first.lib",
            Some(root) if root == Path::new(r"C:\Second\") => name == b"sys.lib",
            _ => false,
        }
    }
}

impl NgiFiles for Files {
    fn read(&self, name: &[u8]) -> Option<Arc<[u8]>> {
        self.record(true, None, name);
        Self::exists(None, name).then(|| Arc::from(LIB))
    }

    fn attributes(&self, name: &[u8]) -> Option<u32> {
        self.record(false, None, name);
        Self::exists(None, name).then_some(0x20)
    }

    fn read_from_root(&self, root: &Path, name: &[u8]) -> Option<Arc<[u8]>> {
        self.record(true, Some(root), name);
        if self.directory_first && root == Path::new(r"C:\First\") && name == b"sys.lib" {
            return None;
        }
        Self::exists(Some(root), name).then(|| Arc::from(LIB))
    }

    fn attributes_from_root(&self, root: &Path, name: &[u8]) -> Option<u32> {
        self.record(false, Some(root), name);
        if self.directory_first && root == Path::new(r"C:\First\") && name == b"sys.lib" {
            return Some(0x10);
        }
        Self::exists(Some(root), name).then_some(0x20)
    }
}

const NAMES: u32 = 0x0019_b200;

fn setup(source: Arc<Files>) -> (Dx7, Heap, ResFiles, u32) {
    let mut dx7 = Dx7::captured();
    // The capture's initial allocation addresses belong to startup, which this
    // isolated resource test does not run.
    for _ in super::super::dx7_profile::NEW_SEQUENCE {
        dx7.operator_new(0);
    }
    dx7.set_files(source.clone());
    let mut heap = Heap::default();
    let mut files = ResFiles::default();
    let object = get_res_path_11700(&mut files, &mut heap, &mut dx7);
    const ARRAY: u32 = 0x0019_b000;
    const ROOTS: u32 = 0x0019_b100;
    let pointers: Vec<u8> = [ROOTS, ROOTS + 9]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect();
    heap.map_module(ARRAY, Arc::from(pointers));
    heap.map_module(ROOTS, Arc::from(&b"C:\\First\0C:\\Second\0"[..]));
    heap.map_module(
        NAMES,
        Arc::from(&b"sys.lib\0first.lib\0local.lib\0missing.lib\0"[..]),
    );
    set_paths_11800(&mut heap, &mut dx7, object, 2, ARRAY);
    dx7.set_resource_roots(&heap, object).unwrap();
    heap.modules.remove(&ARRAY);
    heap.modules.remove(&ROOTS);
    (dx7, heap, files, object)
}

#[test]
fn set_paths_resolves_and_opens_only_below_registered_roots() {
    let source = Arc::new(Files::default());
    let (mut dx7, mut heap, mut files, object) = setup(source.clone());

    // The normal niOpenResFileEx path invokes Resolve, then CreateFileA.
    assert_ne!(
        open_res_file_ex_11a80(&mut files, &mut heap, &mut dx7, NAMES, 0),
        0
    );
    assert_eq!(
        *source.calls.lock().unwrap(),
        [
            (false, None, b"sys.lib".to_vec()),
            (
                false,
                Some(PathBuf::from(r"C:\First\")),
                b"sys.lib".to_vec()
            ),
            (
                false,
                Some(PathBuf::from(r"C:\Second\")),
                b"sys.lib".to_vec()
            ),
            (
                true,
                Some(PathBuf::from(r"C:\Second\")),
                b"sys.lib".to_vec()
            ),
        ]
    );
    source.calls.lock().unwrap().clear();
    assert_ne!(
        open_res_file_ex_11a80(&mut files, &mut heap, &mut dx7, NAMES + 8, 0),
        0
    );
    assert_eq!(
        *source.calls.lock().unwrap(),
        [
            (false, None, b"first.lib".to_vec()),
            (
                false,
                Some(PathBuf::from(r"C:\First\")),
                b"first.lib".to_vec()
            ),
            (
                true,
                Some(PathBuf::from(r"C:\First\")),
                b"first.lib".to_vec()
            ),
        ]
    );
    source.calls.lock().unwrap().clear();
    assert_ne!(
        open_res_file_ex_11a80(&mut files, &mut heap, &mut dx7, NAMES + 18, 0),
        0
    );
    assert_eq!(
        *source.calls.lock().unwrap(),
        [
            (false, None, b"local.lib".to_vec()),
            (true, None, b"local.lib".to_vec())
        ]
    );
    source.calls.lock().unwrap().clear();
    assert_eq!(
        open_res_file_ex_11a80(&mut files, &mut heap, &mut dx7, NAMES + 28, 0),
        0
    );
    assert_eq!(
        *source.calls.lock().unwrap(),
        [
            (false, None, b"missing.lib".to_vec()),
            (
                false,
                Some(PathBuf::from(r"C:\First\")),
                b"missing.lib".to_vec()
            ),
            (
                false,
                Some(PathBuf::from(r"C:\Second\")),
                b"missing.lib".to_vec()
            ),
        ]
    );

    for name in [
        &br"C:\Other\sys.lib"[..],
        br"C:\FirstExtra\sys.lib",
        br"C:\First\..\sys.lib",
        br"C:\First\dir:stream",
        br"\\server\share\sys.lib",
    ] {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            fparkan_x87::ngi32::resfile::ResFileCom::get_file_attributes_a(&mut dx7, name);
        }));
        assert!(result.is_err());
    }
    set_paths_11800(&mut heap, &mut dx7, object, 0, 0);
    dx7.set_resource_roots(&heap, object).unwrap();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        fparkan_x87::ngi32::resfile::ResFileCom::get_file_attributes_a(
            &mut dx7,
            br"C:\Second\sys.lib",
        );
    }));
    assert!(result.is_err());
}

#[test]
fn a_directory_selected_by_resolve_does_not_fall_through_on_open() {
    let source = Arc::new(Files {
        directory_first: true,
        ..Files::default()
    });
    let (mut dx7, mut heap, mut files, _) = setup(source.clone());
    assert!(Files::exists(Some(Path::new(r"C:\Second\")), b"sys.lib"));
    assert_eq!(
        open_res_file_ex_11a80(&mut files, &mut heap, &mut dx7, NAMES, 0),
        0
    );
    assert_eq!(
        *source.calls.lock().unwrap(),
        [
            (false, None, b"sys.lib".to_vec()),
            (
                false,
                Some(PathBuf::from(r"C:\First\")),
                b"sys.lib".to_vec()
            ),
            (true, Some(PathBuf::from(r"C:\First\")), b"sys.lib".to_vec()),
        ]
    );
}
