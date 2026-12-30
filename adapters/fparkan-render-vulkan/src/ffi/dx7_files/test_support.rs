//! Resource-file dispatch fixture for tests crossing the game adapter boundary.

use std::sync::Arc;

use fparkan_x87::ngi32::driver::{DriverCom, Heap};
use fparkan_x87::ngi32::resfile::{
    get_res_path_11700, open_res_file_ex_11a80, set_paths_11800, ResFiles,
};

use super::super::dx7::Dx7;
use super::NgiFiles;

/// Runs the resource-file path without creating a Vulkan device.
pub struct ResourceFileFixture {
    dx7: Dx7,
    heap: Heap,
    files: ResFiles,
}

impl ResourceFileFixture {
    /// Copies the supplied directory strings through the normal SetPaths path.
    pub fn new(source: Arc<dyn NgiFiles>, roots: &[&[u8]]) -> Result<Self, &'static str> {
        assert!(roots.len() <= 2);
        let mut dx7 = Dx7::captured();
        for _ in super::super::dx7_profile::NEW_SEQUENCE {
            dx7.operator_new(0);
        }
        dx7.set_files(source);
        let mut heap = Heap::default();
        let mut files = ResFiles::default();
        let object = get_res_path_11700(&mut files, &mut heap, &mut dx7);
        const ARRAY: u32 = 0x0019_b000;
        const ROOTS: u32 = 0x0019_b100;
        if !roots.is_empty() {
            let mut pointers = Vec::new();
            let mut strings = Vec::new();
            for root in roots {
                assert!(!root.is_empty() && root.len() < 0xff && !root.contains(&0));
                pointers.extend_from_slice(&(ROOTS + strings.len() as u32).to_le_bytes());
                strings.extend_from_slice(root);
                strings.push(0);
            }
            heap.map_module(ARRAY, Arc::from(pointers));
            heap.map_module(ROOTS, Arc::from(strings));
        }
        set_paths_11800(&mut heap, &mut dx7, object, roots.len() as u32, ARRAY);
        dx7.set_resource_roots(&heap, object)?;
        // SetPaths owns its copies after the caller's mapping is removed.
        heap.modules.remove(&ARRAY);
        heap.modules.remove(&ROOTS);
        Ok(Self { dx7, heap, files })
    }

    /// Opens a resource by its relative name with the normal read-only flags.
    pub fn open(&mut self, name: &[u8]) -> u32 {
        assert!(!name.is_empty() && !name.contains(&0));
        const NAME: u32 = 0x0019_b400;
        let mut bytes = name.to_vec();
        bytes.push(0);
        self.heap.map_module(NAME, Arc::from(bytes));
        let result =
            open_res_file_ex_11a80(&mut self.files, &mut self.heap, &mut self.dx7, NAME, 0);
        self.heap.modules.remove(&NAME);
        result
    }
}
