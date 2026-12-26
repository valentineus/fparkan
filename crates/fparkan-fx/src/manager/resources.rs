//! Effect manager resource arrays.

use super::transforms::TransformError;
use fparkan_x87::ngi32::driver::Heap;

pub mod catalog;
pub mod material;
pub mod rows;
pub mod sound;
pub mod sound_rows;
pub use rows::{resize_rows_4f60, resize_slots_5000};

/// The CRT allocation boundary for the resource arrays. Successful allocation
/// publishes the returned block in `heap` before returning. Free releases the
/// block after the callback's effects have been applied.
pub trait RowAllocator {
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, rva: u32) -> Result<u32, TransformError>;
    fn free(&mut self, heap: &mut Heap, block: u32, rva: u32) -> Result<(), TransformError>;
}
