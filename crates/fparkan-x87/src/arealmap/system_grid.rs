use super::arrays::exception_2c950;
use crate::ngi32::driver::Heap;
use fparkan_binary::arealmap::cxx_throw_exception;

/// The system object's grid fields at +1bc through +1c8.
///
/// The DWORD descriptors are owned by the system. The u16 lists, including
/// their count words, remain in the loaded resource at +1c8.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SystemGridView {
    pub system: u32,
}

impl SystemGridView {
    pub fn width(self, heap: &Heap) -> u32 {
        heap.word(self.system.wrapping_add(0x1bc), 0x1e593)
    }

    pub fn height(self, heap: &Heap) -> u32 {
        heap.word(self.system.wrapping_add(0x1c0), 0x1e567)
    }

    pub fn descriptors(self, heap: &Heap) -> u32 {
        heap.word(self.system.wrapping_add(0x1c4), 0x1e59e)
    }

    pub fn lists(self, heap: &Heap) -> u32 {
        heap.word(self.system.wrapping_add(0x1c8), 0x1e56f)
    }

    /// Return the packed descriptor at the native x + y * width index.
    pub fn descriptor(self, heap: &Heap, x: u32, y: u32) -> Option<u32> {
        let width = self.width(heap);
        if x >= width || y >= self.height(heap) {
            return None;
        }
        let index = x.wrapping_add(y.wrapping_mul(width));
        Some(heap.word(
            self.descriptors(heap).wrapping_add(index.wrapping_mul(4)),
            0x1e5b1,
        ))
    }

    /// Address of the first candidate in the borrowed u16 stream.
    pub fn candidates(self, heap: &Heap, descriptor: u32) -> u32 {
        self.lists(heap)
            .wrapping_add((descriptor & 0x003f_ffff).wrapping_mul(2))
    }

    pub fn count(descriptor: u32) -> u32 {
        descriptor >> 22
    }
}

/// The allocation, deletion and error-reporting boundaries of the loader.
pub trait SystemGridHost {
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, rva: u32) -> u32;
    fn delete(&mut self, heap: &mut Heap, address: u32, rva: u32);
    /// At 0x1e4b9 this calls ngiProcessError. At 0x1e641 it first performs
    /// the logging calls at 0x1e62b and 0x1e637.
    fn process_error(&mut self, heap: &mut Heap, message: u32, rva: u32);
}

/// Addresses used by the loader's allocation exception path.
#[derive(Clone, Copy, Debug)]
pub struct SystemGridCall {
    pub image: u32,
    pub exception: u32,
}

/// State at the end of the grid block, before the area initialization loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SystemGridEnd {
    pub cursor: u32,
    /// False means the original returns 0 before initializing any areas.
    pub payload_matches: bool,
}

fn read_u16(heap: &Heap, address: u32, rva: u32) -> u16 {
    u16::from_le_bytes([
        heap.byte(address, rva),
        heap.byte(address.wrapping_add(1), rva),
    ])
}

fn read_u32(heap: &Heap, address: u32, rva: u32) -> u32 {
    u32::from_le_bytes(std::array::from_fn(|i| {
        heap.byte(address.wrapping_add(i as u32), rva)
    }))
}

fn allocation_error(heap: &mut Heap, call: SystemGridCall) -> [u32; 6] {
    exception_2c950(heap, call.exception, 8, call.image.wrapping_add(0x3d264));
    let mut record = [0; 6];
    cxx_throw_exception(
        call.exception,
        call.image.wrapping_add(0x3a53c),
        |code, flags, count, info| {
            record = [code, flags, count, info[0], info[1], info[2]];
        },
    );
    record
}

/// ArealMap.dll RVAs 0x1e496–0x1e646 in the system loader.
///
/// `grid` points to the two dimensions in the loaded payload. The original
/// checks the final cursor against the entire resource length before calling
/// the area initialization loop. A reported dimension error may return, so
/// the remaining instructions still run in that case.
#[allow(clippy::too_many_arguments)]
pub fn load_system_grid_1e496(
    heap: &mut Heap,
    system: u32,
    grid: u32,
    payload: u32,
    payload_size: u32,
    call: SystemGridCall,
    host: &mut impl SystemGridHost,
) -> Result<SystemGridEnd, [u32; 6]> {
    load_system_grid_with_cursor(heap, system, grid, payload, payload_size, call, None, host)
}

/// The loader passes a writable pointer argument, advanced at each native
/// read. Its value is visible to allocation and error-reporting callbacks.
#[allow(clippy::too_many_arguments)]
pub(crate) fn load_system_grid_with_cursor(
    heap: &mut Heap,
    system: u32,
    grid: u32,
    payload: u32,
    payload_size: u32,
    call: SystemGridCall,
    cursor_slot: Option<u32>,
    host: &mut impl SystemGridHost,
) -> Result<SystemGridEnd, [u32; 6]> {
    let width = read_u32(heap, grid, 0x1e496);
    if let Some(slot) = cursor_slot {
        heap.set_word(slot, grid.wrapping_add(4), 0x1e49b);
    }
    let height = read_u32(heap, grid.wrapping_add(4), 0x1e4a1);
    if let Some(slot) = cursor_slot {
        heap.set_word(slot, grid.wrapping_add(8), 0x1e4ab);
    }
    if width == 0 || height == 0 {
        host.process_error(heap, call.image.wrapping_add(0x3eadc), 0x1e4b9);
    }
    let descriptor_slot = system.wrapping_add(0x1c4);
    let old = heap.word(descriptor_slot, 0x1e4c1);
    if old != 0 {
        host.delete(heap, old, 0x1e4cc);
    }
    heap.set_word(descriptor_slot, 0, 0x1e4db);
    heap.set_word(system.wrapping_add(0x1bc), 0, 0x1e4e1);
    heap.set_word(system.wrapping_add(0x1c0), 0, 0x1e4e7);
    let cells = width.wrapping_mul(height);
    if (cells as i32) > 0 {
        let descriptors = host.allocate(heap, cells.wrapping_mul(4), 0x1e523);
        heap.set_word(descriptor_slot, descriptors, 0x1e52b);
        if descriptors == 0 {
            return Err(allocation_error(heap, call));
        }
    }
    let lists = cursor_slot
        .map(|slot| heap.word(slot, 0x1e558))
        .unwrap_or_else(|| grid.wrapping_add(8));
    heap.set_word(system.wrapping_add(0x1bc), width, 0x1e561);
    heap.set_word(system.wrapping_add(0x1c0), height, 0x1e567);
    heap.set_word(system.wrapping_add(0x1c8), lists, 0x1e56f);

    let mut cursor = lists;
    let mut offset = 0u32;
    let mut x = 0u32;
    while (x as i32) < (width as i32) {
        let mut y = 0u32;
        while (y as i32) < (height as i32) {
            let count = u32::from(read_u16(heap, cursor, 0x1e590));
            let index = y
                .wrapping_mul(heap.word(system.wrapping_add(0x1bc), 0x1e593))
                .wrapping_add(x);
            let address = heap
                .word(descriptor_slot, 0x1e59e)
                .wrapping_add(index.wrapping_mul(4));
            let old = heap.word(address, 0x1e5b1);
            heap.set_word(
                address,
                (old & 0x003f_ffff) | count.wrapping_shl(22),
                0x1e5c3,
            );
            cursor = cursor_slot
                .map(|slot| heap.word(slot, 0x1e5c5))
                .unwrap_or(cursor)
                .wrapping_add(2);
            if let Some(slot) = cursor_slot {
                heap.set_word(slot, cursor, 0x1e5ce);
            }
            let index = y
                .wrapping_mul(heap.word(system.wrapping_add(0x1bc), 0x1e5d1))
                .wrapping_add(x);
            let address = heap
                .word(descriptor_slot, 0x1e5dc)
                .wrapping_add(index.wrapping_mul(4));
            let old = heap.word(address, 0x1e5ef);
            let first = offset.wrapping_add(1) & 0x003f_ffff;
            offset = offset.wrapping_add(count).wrapping_add(1);
            heap.set_word(address, (old & 0xffc0_0000) | first, 0x1e5ff);
            cursor = cursor_slot
                .map(|slot| heap.word(slot, 0x1e601))
                .unwrap_or(cursor)
                .wrapping_add(count.wrapping_mul(2));
            if let Some(slot) = cursor_slot {
                heap.set_word(slot, cursor, 0x1e60a);
            }
            y = y.wrapping_add(1);
        }
        x = x.wrapping_add(1);
    }
    let payload_matches = cursor.wrapping_sub(payload) == payload_size;
    if !payload_matches {
        host.process_error(heap, call.image.wrapping_add(0x3eb1c), 0x1e641);
    }
    Ok(SystemGridEnd {
        cursor,
        payload_matches,
    })
}

#[cfg(test)]
mod tests;
