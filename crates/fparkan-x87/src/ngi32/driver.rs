//! Ngi32.dll Direct3D driver enumeration and selection.
//!
//! GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
//! `niGetD3DDriverAmount` asks DirectDraw for every display driver; for each
//! one 0x4c70 builds a 0x51c-byte driver record, lets Direct3D 7 offer its
//! devices to 0x5040 (which keeps the best accepted device and its display
//! modes, built by 0x51d0), and links the record into the hardware list
//! unless an equal record is already there. The exports select a record by
//! index and read its name, caps, texture size and mode list.
//!
//! DirectDraw, Direct3D, Win32 and the CRT heap are reached through
//! [`DriverCom`] with the original arguments in the original order. The
//! enumeration callbacks of the original are passed as Rust closures that the
//! adapter calls once per item, in DirectDraw's order, stopping when one
//! returns 0. Heap blocks live in [`Heap`], keyed by the address operator new
//! returned, so pointer words in records and mode nodes hold exactly what the
//! original stores. Where the original dereferences an unmapped address the
//! port panics with the RVA of the faulting instruction.

use std::collections::BTreeMap;

use super::construct::same_guid;
use super::render::{driver_caps_54b0, Globals};
use crate::X87Stack;

/// Size of a driver record (`operator new(0x51c)` @0x4dad).
pub const RECORD_BYTES: u32 = 0x51c;
/// Size of a display-mode node (`operator new(0x84)` @0x5229).
pub const MODE_BYTES: u32 = 0x84;

/// VA of the hardware device filter 0x4bd0 as stored in .data 0x3a484.
pub const HARDWARE_FILTER: u32 = 0x1000_4bd0;
/// VA of the software device filter 0x5030 as stored in .data 0x3a484.
pub const SOFTWARE_FILTER: u32 = 0x1000_5030;
/// VA of the `LPDDENUMCALLBACKEXA` 0x4c70.
pub const ENUM_DRIVER: u32 = 0x1000_4c70;
/// VA of the `LPDDENUMCALLBACKA` 0x53f0.
pub const ENUM_DRIVER_A: u32 = 0x1000_53f0;
/// VA of the `LPD3DENUMDEVICESCALLBACK7` 0x5040.
pub const ENUM_DEVICE: u32 = 0x1000_5040;
/// VA of the `LPDDENUMMODESCALLBACK2` 0x51d0.
pub const ENUM_MODE: u32 = 0x1000_51d0;

// Ngi32.dll .rdata 0x31278: IID_IDirectDraw7
pub const IID_DIRECT_DRAW7: [u32; 4] = [0x15e6_5ec0, 0x11d2_3b9c, 0x6000_2fb9, 0x5bea_9797];
// Ngi32.dll .rdata 0x31348: IID_IDirect3D7
pub const IID_DIRECT3D7: [u32; 4] = [0xf504_9e77, 0x11d2_4861, 0xa000_07a4, 0xa829_06c9];
// Ngi32.dll .rdata 0x31378: IID_IDirect3DHALDevice
pub const HAL_DEVICE: [u32; 4] = [0x84e6_3de0, 0x11cf_46aa, 0x0000_6f81, 0x6e15_20c0];
// Ngi32.dll .rdata 0x313b8: IID_IDirect3DTnLHalDevice
pub const TNL_HAL_DEVICE: [u32; 4] = [0xf504_9e78, 0x11d2_4861, 0xa000_07a4, 0xa829_06c9];

/// D3DDEVICEDESC7 (0xec bytes) as dwords.
pub type DeviceDesc = [u32; 0xec / 4];
/// DDSURFACEDESC2 (0x7c bytes) as dwords.
pub type SurfaceDesc = [u32; 0x7c / 4];
/// DDCAPS of DirectX 7 (0x17c bytes) as dwords.
pub type Caps = [u32; 0x17c / 4];
/// The 0x430-byte stack buffer of 0x5280 that receives DDDEVICEIDENTIFIER2.
pub type Identifier = [u32; 0x430 / 4];

/// `LPDDENUMCALLBACKEXA` arguments after the callback VA: lpGUID, the 16
/// bytes it points to (read only when lpGUID != 0), description, name,
/// context, hMonitor.
pub type EnumDriverEx<'a, C> =
    dyn FnMut(&mut C, u32, &[u32; 4], &[u8], &[u8], u32, u32) -> u32 + 'a;
/// `LPDDENUMCALLBACKA` arguments: lpGUID, its 16 bytes, description, name, context.
pub type EnumDriverA<'a, C> = dyn FnMut(&mut C, u32, &[u32; 4], &[u8], &[u8], u32) -> u32 + 'a;
/// `LPD3DENUMDEVICESCALLBACK7` arguments: description, name, desc, context.
pub type EnumDevice<'a, C> = dyn FnMut(&mut C, &[u8], &[u8], &DeviceDesc, u32) -> u32 + 'a;
/// `LPDDENUMMODESCALLBACK2` arguments: surface desc, context.
pub type EnumMode<'a, C> = dyn FnMut(&mut C, &SurfaceDesc, u32) -> u32 + 'a;

/// DirectDraw 7, Direct3D 7, Win32 and CRT heap calls of the enumeration.
/// Handles are opaque; HRESULTs are returned as raw dwords. C strings are
/// passed without their NUL.
pub trait DriverCom {
    /// GetActiveWindow (IAT 0x31150).
    fn get_active_window(&mut self) -> u32;
    /// DirectDrawEnumerateExA (.data 0x3a378).
    fn direct_draw_enumerate_ex(
        &mut self,
        callback: u32,
        context: u32,
        flags: u32,
        each: &mut EnumDriverEx<'_, Self>,
    ) -> u32;
    /// DirectDrawEnumerateA (.data 0x3a374).
    fn direct_draw_enumerate(
        &mut self,
        callback: u32,
        context: u32,
        each: &mut EnumDriverA<'_, Self>,
    ) -> u32;
    /// DirectDrawCreateEx (.data 0x3a370). `out` is .data 0x3a480.
    fn direct_draw_create_ex(
        &mut self,
        guid: u32,
        out: &mut u32,
        iid: &[u32; 4],
        outer: u32,
    ) -> u32;
    /// IDirectDraw7::QueryInterface (+0x00).
    fn draw_query_interface(&mut self, draw: u32, iid: &[u32; 4], out: &mut u32) -> u32;
    /// IDirectDraw7::Release (+0x08).
    fn draw_release(&mut self, draw: u32) -> u32;
    /// IDirectDraw7::EnumDisplayModes (+0x20).
    fn draw_enum_display_modes(
        &mut self,
        draw: u32,
        flags: u32,
        desc: Option<&SurfaceDesc>,
        context: u32,
        callback: u32,
        each: &mut EnumMode<'_, Self>,
    ) -> u32;
    /// IDirectDraw7::GetCaps (+0x2c): driver caps, HEL caps.
    fn draw_get_caps(
        &mut self,
        draw: u32,
        driver: Option<&mut Caps>,
        hel: Option<&mut Caps>,
    ) -> u32;
    /// IDirectDraw7::GetDisplayMode (+0x30).
    fn draw_get_display_mode(&mut self, draw: u32, desc: &mut SurfaceDesc) -> u32;
    /// IDirectDraw7::GetAvailableVidMem (+0x5c).
    fn draw_get_available_vid_mem(
        &mut self,
        draw: u32,
        caps: &[u32; 4],
        total: &mut u32,
        free: &mut u32,
    ) -> u32;
    /// IDirectDraw7::GetDeviceIdentifier (+0x6c).
    fn draw_get_device_identifier(&mut self, draw: u32, ident: &mut Identifier, flags: u32) -> u32;
    /// IDirect3D7::EnumDevices (+0x0c).
    fn d3d_enum_devices(
        &mut self,
        d3d: u32,
        callback: u32,
        context: u32,
        each: &mut EnumDevice<'_, Self>,
    ) -> u32;
    /// IDirect3D7::Release (+0x08).
    fn d3d_release(&mut self, d3d: u32) -> u32;
    /// CRT operator new (RVA 0x2a8b0): block address or 0.
    fn operator_new(&mut self, size: u32) -> u32;
    /// Reserve host backing for a modeled allocation. Address sources with
    /// mutable state override this to commit only after storage succeeds.
    fn operator_new_with_storage(
        &mut self,
        size: u32,
        storage: impl FnOnce(usize) -> Option<Vec<u32>>,
    ) -> Option<(u32, Vec<u32>)> {
        let words = storage((size as usize).div_ceil(4))?;
        let block = self.operator_new(size);
        (block != 0).then_some((block, words))
    }
    /// CRT operator delete (RVA 0x2a78a).
    fn operator_delete(&mut self, block: u32);
}

/// Ngi32.dll .data words of the driver enumeration that [`Globals`] does not hold.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drivers {
    /// 0x34470, selected hardware driver index, -1 = default.
    pub selected: i32,
    /// 0x340ec, UseFirstCard: the default index is 0 if != 0, else count - 1.
    pub use_first_card: u32,
    /// 0x3a370, DirectDrawCreateEx (0 = not exported by DDRAW).
    pub create_ex: u32,
    /// 0x3a374, DirectDrawEnumerateA (0 = absent).
    pub enumerate: u32,
    /// 0x3a378, DirectDrawEnumerateExA (0 = absent).
    pub enumerate_ex: u32,
    /// 0x3a460, renderer singleton.
    pub renderer: u32,
    /// 0x3a468..0x3a46a, 3dfx Voodoo3, 3dfx Banshee and ATI Rage Pro seen.
    pub chips: [u8; 3],
    /// 0x3a470, software driver list head.
    pub software: u32,
    /// 0x3a474, hardware driver list head (next record at +0x518).
    pub hardware: u32,
    /// 0x3a47c, hardware driver count.
    pub count: i32,
    /// 0x3a484, active device filter VA: [`HARDWARE_FILTER`], [`SOFTWARE_FILTER`] or 0.
    pub filter: u32,
    /// 0x3a498, niGetD3DVideoModeList output array.
    pub modes: u32,
}

impl Default for Drivers {
    /// The image values before DllMain fills the DDRAW entry points.
    fn default() -> Self {
        Self {
            selected: -1,
            use_first_card: 1,
            create_ex: 0,
            enumerate: 0,
            enumerate_ex: 0,
            renderer: 0,
            chips: [0; 3],
            software: 0,
            hardware: 0,
            count: 0,
            filter: 0,
            modes: 0,
        }
    }
}

/// Blocks of the CRT heap by address, as dwords, the read-only file views
/// mapped into the address space, and the read-only memory of other modules
/// that a caller passes a pointer into.
///
/// A view stands for the memory a MapViewOfFile with FILE_MAP_READ (the
/// PAGE_READONLY section of niOpenResFileEx 0x11a80) gives the original: it
/// is read like any memory, and a write to it faults. Only the file bytes
/// are mapped; the zero-filled tail of the last page that the original's
/// view also has is not, so a read there panics as unmapped.
///
/// Module memory ([`Heap::map_module`]) stands for bytes of another module's
/// image, such as the iron3d .data strings World3D passes to niOpenResFile:
/// Ngi32 reads them, and a write to them panics as not modelled.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Heap {
    pub blocks: BTreeMap<u32, Vec<u32>>,
    /// Read-only views by base address ([`Heap::map_view`]).
    pub views: BTreeMap<u32, std::sync::Arc<[u8]>>,
    /// Read-only memory of other modules by start address
    /// ([`Heap::map_module`]).
    pub modules: BTreeMap<u32, std::sync::Arc<[u8]>>,
}

// Where an address lies: block, view or module memory start, and the byte
// offset in it.
#[derive(Clone, Copy)]
enum Slot {
    Block(u32, usize),
    View(u32, usize),
    Module(u32, usize),
}

impl Heap {
    // Block, view or module memory and byte offset of an address, if it is
    // mapped.
    fn find(&self, address: u32) -> Option<Slot> {
        if let Some((&start, words)) = self.blocks.range(..=address).next_back() {
            let offset = address - start;
            if (offset as usize) < words.len() * 4 {
                return Some(Slot::Block(start, offset as usize));
            }
        }
        if let Some((&start, bytes)) = self.views.range(..=address).next_back() {
            let offset = address - start;
            if (offset as usize) < bytes.len() {
                return Some(Slot::View(start, offset as usize));
            }
        }
        if let Some((&start, bytes)) = self.modules.range(..=address).next_back() {
            let offset = address - start;
            if (offset as usize) < bytes.len() {
                return Some(Slot::Module(start, offset as usize));
            }
        }
        None
    }

    // The read-only bytes that hold a view or module memory slot.
    fn read_only(&self, slot: Slot) -> Option<(u32, &[u8], usize)> {
        match slot {
            Slot::Block(..) => None,
            Slot::View(start, offset) => Some((start, &self.views[&start][..], offset)),
            Slot::Module(start, offset) => Some((start, &self.modules[&start][..], offset)),
        }
    }

    // Block, view or module memory and byte offset of an address, or the
    // fault of `rva`.
    fn slot(&self, address: u32, rva: u32) -> Slot {
        self.find(address).unwrap_or_else(|| {
            panic!("Ngi32.dll RVA {rva:#x}: access to unmapped address {address:#x}")
        })
    }

    // Block start and byte offset of an address to write, or the fault of
    // `rva`: unmapped, inside a read-only view, or in another module's
    // memory.
    fn writable(&self, address: u32, rva: u32) -> (u32, usize) {
        match self.slot(address, rva) {
            Slot::Block(start, offset) => (start, offset),
            Slot::View(start, _) => panic!(
                "Ngi32.dll RVA {rva:#x}: write to {address:#x} in the read-only view at {start:#x}"
            ),
            Slot::Module(start, _) => panic!(
                "Ngi32.dll RVA {rva:#x}: write to {address:#x} in the module memory at {start:#x} \
                 is not modelled"
            ),
        }
    }

    /// The dword at `address`; `rva` is the reading instruction.
    pub fn word(&self, address: u32, rva: u32) -> u32 {
        let slot = self.slot(address, rva);
        let (Slot::Block(_, offset) | Slot::View(_, offset) | Slot::Module(_, offset)) = slot;
        assert!(
            offset.is_multiple_of(4),
            "Ngi32.dll RVA {rva:#x}: unaligned dword at {address:#x}"
        );
        if let Slot::Block(start, offset) = slot {
            return self.blocks[&start][offset / 4];
        }
        match self.read_only(slot) {
            None => unreachable!("a block slot returned above"),
            Some((start, memory, offset)) => {
                let bytes = memory.get(offset..offset + 4).unwrap_or_else(|| {
                    panic!(
                        "Ngi32.dll RVA {rva:#x}: access to unmapped address {:#x}",
                        start as usize + memory.len()
                    )
                });
                u32::from_le_bytes(bytes.try_into().expect("four bytes"))
            }
        }
    }

    /// Stores the dword at `address`; `rva` is the writing instruction.
    pub fn set_word(&mut self, address: u32, value: u32, rva: u32) {
        let (start, offset) = self.writable(address, rva);
        assert!(
            offset.is_multiple_of(4),
            "Ngi32.dll RVA {rva:#x}: unaligned dword at {address:#x}"
        );
        self.blocks.get_mut(&start).expect("mapped block")[offset / 4] = value;
    }

    /// Store one little-endian x86 DWORD, including an unaligned destination
    /// or two adjacent writable blocks. Check the entire range before writing.
    ///
    /// # Errors
    /// Returns the first invalid byte address. Address zero is a null pointer.
    pub fn try_store_u32(&mut self, address: u32, value: u32) -> Result<(), u32> {
        if address == 0 {
            return Err(address);
        }
        if address.checked_add(3).is_some() {
            if let Some((&base, words)) = self.blocks.range_mut(..=address).next_back() {
                let offset = (address - base) as usize;
                if let Some(dst) = as_bytes_mut(words)
                    .get_mut(offset..)
                    .and_then(|s| s.get_mut(..4))
                {
                    dst.copy_from_slice(&value.to_le_bytes());
                    return Ok(());
                }
            }
        }
        let mut positions = [(0, 0); 4];
        for (i, position) in positions.iter_mut().enumerate() {
            let at = address.checked_add(i as u32).ok_or(0u32)?;
            let Some(Slot::Block(start, offset)) = self.find(at) else {
                return Err(at);
            };
            *position = (start, offset);
        }
        for ((start, offset), byte) in positions.into_iter().zip(value.to_le_bytes()) {
            as_bytes_mut(self.blocks.get_mut(&start).expect("checked block"))[offset] = byte;
        }
        Ok(())
    }

    /// The byte at `address`.
    pub fn byte(&self, address: u32, rva: u32) -> u8 {
        match self.slot(address, rva) {
            Slot::Block(start, offset) => {
                (self.blocks[&start][offset / 4] >> (offset % 4 * 8)) as u8
            }
            Slot::View(start, offset) => self.views[&start][offset],
            Slot::Module(start, offset) => self.modules[&start][offset],
        }
    }

    /// Stores the byte at `address`.
    pub fn set_byte(&mut self, address: u32, value: u8, rva: u32) {
        let (start, offset) = self.writable(address, rva);
        let word = &mut self.blocks.get_mut(&start).expect("mapped block")[offset / 4];
        let shift = offset % 4 * 8;
        *word = (*word & !(0xff << shift)) | (u32::from(value) << shift);
    }

    /// Store one byte in a writable block, returning the invalid address on failure.
    pub fn try_store_u8(&mut self, address: u32, value: u8) -> Result<(), u32> {
        if address == 0 {
            return Err(address);
        }
        let Some(Slot::Block(start, offset)) = self.find(address) else {
            return Err(address);
        };
        as_bytes_mut(self.blocks.get_mut(&start).expect("checked block"))[offset] = value;
        Ok(())
    }

    /// Whether `address` lies in a block, a view or module memory.
    pub fn mapped(&self, address: u32) -> bool {
        self.find(address).is_some()
    }

    /// Whether the byte at `address` belongs to a writable block.
    pub(crate) fn is_writable(&self, address: u32) -> bool {
        matches!(self.find(address), Some(Slot::Block(..)))
    }

    /// The bytes of the block, view or module memory that holds `address`,
    /// from `address` to its end, in memory order.
    pub fn bytes(&self, address: u32, rva: u32) -> &[u8] {
        match self.slot(address, rva) {
            Slot::Block(start, offset) => &as_bytes(&self.blocks[&start])[offset..],
            Slot::View(start, offset) => &self.views[&start][offset..],
            Slot::Module(start, offset) => &self.modules[&start][offset..],
        }
    }

    /// The bytes of the block that holds `address`, from `address` to the
    /// end of the block, for writing. A view faults: it is read-only.
    pub fn bytes_mut(&mut self, address: u32, rva: u32) -> &mut [u8] {
        let (start, offset) = self.writable(address, rva);
        let words = self.blocks.get_mut(&start).expect("mapped block");
        &mut as_bytes_mut(words)[offset..]
    }

    /// Maps `bytes` read-only at `base`, the address MapViewOfFile returned
    /// for the whole file. The view shares `bytes` and copies nothing.
    ///
    /// Panics if `base` is not a multiple of the 64 KiB allocation
    /// granularity, or the view is empty, does not fit below 4 GiB, or
    /// overlaps a block, another view or module memory.
    pub fn map_view(&mut self, base: u32, bytes: std::sync::Arc<[u8]>) {
        let end = u64::from(base) + bytes.len() as u64;
        assert!(
            base.is_multiple_of(0x1_0000) && !bytes.is_empty() && end <= 1 << 32,
            "MapViewOfFile: a view of {:#x} bytes at {base:#x} does not fit",
            bytes.len()
        );
        assert!(
            !self.overlaps_block(base, end)
                && !self.overlaps_view(base, end)
                && !self.overlaps_module(base, end),
            "MapViewOfFile: the view {base:#x}..{end:#x} overlaps mapped memory"
        );
        self.views.insert(base, bytes);
    }

    /// Removes the view that starts at `base`, as UnmapViewOfFile does with
    /// the base MapViewOfFile returned; `rva` is the calling instruction.
    /// Returns the view's bytes.
    ///
    /// Panics if no view starts at `base` (UnmapViewOfFile would fail with
    /// ERROR_INVALID_ADDRESS, which no caller in the port expects).
    pub fn unmap_view(&mut self, base: u32, rva: u32) -> std::sync::Arc<[u8]> {
        self.views.remove(&base).unwrap_or_else(|| {
            panic!("Ngi32.dll RVA {rva:#x}: UnmapViewOfFile of {base:#x}, not a view start")
        })
    }

    /// Maps `bytes` of another module's image read-only at `address`: memory
    /// a caller passes a pointer into (a string of its .data, say). The
    /// memory shares `bytes` and copies nothing.
    ///
    /// Panics if the memory is empty, does not fit below 4 GiB, or overlaps
    /// a block, a view or other module memory.
    pub fn map_module(&mut self, address: u32, bytes: std::sync::Arc<[u8]>) {
        let end = u64::from(address) + bytes.len() as u64;
        assert!(
            !bytes.is_empty() && end <= 1 << 32,
            "module memory of {:#x} bytes at {address:#x} does not fit",
            bytes.len()
        );
        assert!(
            !self.overlaps_block(address, end)
                && !self.overlaps_view(address, end)
                && !self.overlaps_module(address, end),
            "module memory {address:#x}..{end:#x} overlaps mapped memory"
        );
        self.modules.insert(address, bytes);
    }

    // Whether a block overlaps the bytes `start..end`.
    fn overlaps_block(&self, start: u32, end: u64) -> bool {
        let before = self
            .blocks
            .range(..=start)
            .next_back()
            .is_some_and(|(&at, w)| u64::from(at) + w.len() as u64 * 4 > u64::from(start));
        let after = self
            .blocks
            .range(start..)
            .next()
            .is_some_and(|(&at, _)| u64::from(at) < end);
        before || after
    }

    /// Whether a view overlaps the bytes `start..end`.
    pub(super) fn overlaps_view(&self, start: u32, end: u64) -> bool {
        let before = self
            .views
            .range(..=start)
            .next_back()
            .is_some_and(|(&at, b)| u64::from(at) + b.len() as u64 > u64::from(start));
        let after = self
            .views
            .range(start..)
            .next()
            .is_some_and(|(&at, _)| u64::from(at) < end);
        before || after
    }

    /// Whether module memory overlaps the bytes `start..end`.
    pub(super) fn overlaps_module(&self, start: u32, end: u64) -> bool {
        let before = self
            .modules
            .range(..=start)
            .next_back()
            .is_some_and(|(&at, b)| u64::from(at) + b.len() as u64 > u64::from(start));
        let after = self
            .modules
            .range(start..)
            .next()
            .is_some_and(|(&at, _)| u64::from(at) < end);
        before || after
    }
}

// The dwords of a block as the bytes the original sees. fparkan-x87 builds
// only for x86 and x86_64 (lib.rs), which are little-endian, so the native
// byte order of a `u32` is the memory order of the original's dword.
fn as_bytes(words: &[u32]) -> &[u8] {
    // SAFETY: `u8` has alignment 1 and no invalid values; the slice covers
    // exactly the `words.len() * 4` initialized bytes of `words` and borrows
    // them for the lifetime of `words`.
    unsafe { std::slice::from_raw_parts(words.as_ptr().cast::<u8>(), words.len() * 4) }
}

fn as_bytes_mut(words: &mut [u32]) -> &mut [u8] {
    // SAFETY: as in `as_bytes`; every byte pattern is a valid `u32`, so
    // writes through the byte view leave `words` valid, and the mutable
    // borrow of `words` is held for the lifetime of the view.
    unsafe { std::slice::from_raw_parts_mut(words.as_mut_ptr().cast::<u8>(), words.len() * 4) }
}

/// CRT operator new (RVA 0x2a8b0, class crt) called at `rva`. A new block
/// holds 0xbaadf00d like the debug heap until the caller writes it.
pub fn new_block(heap: &mut Heap, com: &mut impl DriverCom, size: u32, rva: u32) -> u32 {
    let Some((block, words)) = com.operator_new_with_storage(size, try_block_words) else {
        return 0;
    };
    {
        let end = u64::from(block) + words.len() as u64 * 4;
        let before = heap
            .blocks
            .range(..=block)
            .next_back()
            .is_some_and(|(&start, w)| u64::from(start) + w.len() as u64 * 4 > u64::from(block));
        let after = heap
            .blocks
            .range(block..)
            .next()
            .is_some_and(|(&start, _)| u64::from(start) < end);
        assert!(
            !before && !after,
            "Ngi32.dll RVA {rva:#x}: operator new returned {block:#x} inside a live block"
        );
        assert!(
            !heap.overlaps_view(block, end),
            "Ngi32.dll RVA {rva:#x}: operator new returned {block:#x} inside a file view"
        );
        assert!(
            !heap.overlaps_module(block, end),
            "Ngi32.dll RVA {rva:#x}: operator new returned {block:#x} inside module memory"
        );
        heap.blocks.insert(block, words);
    }
    block
}

fn try_block_words(count: usize) -> Option<Vec<u32>> {
    let mut words = Vec::new();
    words.try_reserve_exact(count).ok()?;
    words.resize(count, 0xbaad_f00d);
    Some(words)
}

#[cfg(test)]
mod allocation_tests {
    use super::try_block_words;

    #[test]
    fn backing_allocation_reports_capacity_failure() {
        assert_eq!(try_block_words(2).unwrap(), [0xbaad_f00d; 2]);
        assert!(try_block_words(usize::MAX).is_none());
    }
}

/// CRT operator delete (RVA 0x2a78a, class crt) called at `rva`; NULL is a no-op.
pub fn delete_block(heap: &mut Heap, com: &mut impl DriverCom, block: u32, rva: u32) {
    let removed = delete_block_with_result(heap, com, block);
    assert!(
        block == 0 || removed,
        "Ngi32.dll RVA {rva:#x}: operator delete of {block:#x}, not a live block"
    );
}

/// Delete a block once and report whether live storage was removed.
pub fn delete_block_with_result(heap: &mut Heap, com: &mut impl DriverCom, block: u32) -> bool {
    com.operator_delete(block);
    if block == 0 {
        return false;
    }
    heap.blocks.remove(&block).is_some()
}

// CRT strncpy (RVA 0x2a8c0, class crt) called at `rva`: copies `src` up to
// its NUL, at most `count` bytes, and pads with NUL up to `count`.
pub(super) fn strncpy(heap: &mut Heap, dst: u32, src: &[u8], count: u32, rva: u32) {
    let mut copying = true;
    for i in 0..count {
        let mut value = 0;
        if copying {
            value = src.get(i as usize).copied().unwrap_or(0);
            copying = value != 0;
        }
        heap.set_byte(dst.wrapping_add(i), value, rva);
    }
}

// REPE CMPSB over `bytes` bytes at `offset` of two records; only equality is used.
fn same(heap: &Heap, a: u32, b: u32, offset: u32, bytes: u32, rva: u32) -> bool {
    (0..bytes / 4).all(|k| {
        let at = offset + k * 4;
        heap.word(a + at, rva) == heap.word(b + at, rva)
    })
}

// Ngi32.dll RVA 0x49d0
pub fn free_drivers_49d0(
    globals: &mut Globals,
    drivers: &mut Drivers,
    heap: &mut Heap,
    com: &mut impl DriverCom,
) {
    while drivers.hardware != 0 {
        let record = drivers.hardware;
        let mut node = heap.word(record + 0x514, 0x49e2);
        drivers.hardware = heap.word(record + 0x518, 0x49ea);
        heap.set_word(record + 0x514, 0, 0x49f5);
        while node != 0 {
            let block = node;
            node = heap.word(node + 0x80, 0x4a02);
            delete_block(heap, com, block, 0x4a09);
        }
        delete_block(heap, com, record, 0x4a16);
    }
    let record = drivers.software;
    if record != 0 {
        let mut node = heap.word(record + 0x514, 0x4a31);
        heap.set_word(record + 0x514, 0, 0x4a39);
        while node != 0 {
            let block = node;
            node = heap.word(node + 0x80, 0x4a43);
            delete_block(heap, com, block, 0x4a4a);
        }
        delete_block(heap, com, drivers.software, 0x4a5c);
        drivers.software = 0;
    }
    globals.driver_ptr = 0;
    globals.window = 0;
}

// Ngi32.dll RVA 0x4a80 (niGetD3DVideoModeList). `out` is not written when
// operator new fails.
pub fn get_d3d_video_mode_list_4a80(
    drivers: &mut Drivers,
    heap: &mut Heap,
    com: &mut impl DriverCom,
    _unused: u32,
    out: &mut u32,
) -> u32 {
    let mut n = 0_u32;
    let old = drivers.modes;
    if drivers.count == 0 {
        *out = old;
        return n;
    }
    delete_block(heap, com, old, 0x4a97);
    let mut index = drivers.selected;
    let mut record = drivers.hardware;
    if index == -1 {
        index = if drivers.use_first_card != 0 {
            0
        } else {
            drivers.count.wrapping_sub(1)
        };
    }
    if index > 0 {
        loop {
            index -= 1;
            record = heap.word(record.wrapping_add(0x518), 0x4ad1);
            if index == 0 {
                break;
            }
        }
    }
    let head = heap.word(record.wrapping_add(0x514), 0x4ad9);
    let mut node = head;
    while node != 0 {
        if heap.word(node + 0x7c, 0x4ae5) != 0 {
            n += 1;
        }
        node = heap.word(node + 0x80, 0x4aed);
    }
    let array = new_block(heap, com, n << 4, 0x4afd);
    drivers.modes = array;
    if array == 0 {
        return array;
    }
    let mut node = head;
    let mut entry = array;
    while node != 0 {
        let memory = heap.word(node + 0x7c, 0x4b20);
        if memory != 0 {
            heap.set_word(entry, heap.word(node + 0xc, 0x4b27), 0x4b2a);
            heap.set_word(entry + 4, heap.word(node + 8, 0x4b2d), 0x4b30);
            heap.set_word(entry + 8, heap.word(node + 0x54, 0x4b33), 0x4b36);
            heap.set_word(entry + 0xc, memory, 0x4b38);
            entry += 0x10;
        }
        node = heap.word(node + 0x80, 0x4b3e);
    }
    *out = array;
    n
}

// Ngi32.dll RVA 0x4b60 (niGetD3DDriverAmount)
pub fn get_d3d_driver_amount_4b60(
    globals: &mut Globals,
    drivers: &mut Drivers,
    heap: &mut Heap,
    com: &mut impl DriverCom,
    window: u32,
) -> u32 {
    let mut eax = window;
    if window == 0 {
        eax = com.get_active_window();
    }
    globals.window = eax;
    if drivers.hardware == 0 {
        drivers.count = 0;
        drivers.filter = HARDWARE_FILTER;
        if drivers.enumerate_ex != 0 {
            com.direct_draw_enumerate_ex(
                ENUM_DRIVER,
                0,
                5,
                &mut |com, guid, data, description, name, context, monitor| {
                    enum_driver_4c70(
                        globals,
                        drivers,
                        heap,
                        com,
                        guid,
                        data,
                        description,
                        name,
                        context,
                        monitor,
                    )
                },
            );
        } else if drivers.enumerate != 0 {
            com.direct_draw_enumerate(
                ENUM_DRIVER_A,
                0,
                &mut |com, guid, data, description, name, context| {
                    enum_driver_a_53f0(
                        globals,
                        drivers,
                        heap,
                        com,
                        guid,
                        data,
                        description,
                        name,
                        context,
                    )
                },
            );
        }
    }
    let n = drivers.count as u32;
    globals.draw = 0;
    drivers.filter = 0;
    globals.window = 0;
    n
}

// Ngi32.dll RVA 0x4bd0. Callers test AL only; EAX above AL is not returned.
pub fn hardware_filter_4bd0(desc: &DeviceDesc) -> u8 {
    if desc[0] & 0x80000 == 0 {
        return 0;
    }
    let guid = &desc[0xc4 / 4..0xc4 / 4 + 4];
    if guid != HAL_DEVICE && guid != TNL_HAL_DEVICE {
        return 0;
    }
    // TEST CH,CH; JS: D3DPRASTERCAPS_ZBUFFERLESSHSR
    if desc[0x44 / 4] & 0x8000 == 0 {
        // TEST CH,7: DDBD_16 | DDBD_24 | DDBD_32 Z-buffer depths
        if desc[0x78 / 4] & 0x700 == 0 {
            return 0;
        }
    }
    let width = desc[0x84 / 4];
    if width != 0 && width < 0x100 {
        return 0;
    }
    let height = desc[0x88 / 4];
    if height != 0 && height < 0x100 {
        return 0;
    }
    let caps = desc[0x5c / 4];
    if caps & 1 == 0 {
        return 0;
    }
    ((caps as u8) >> 2) & 1
}

// Ngi32.dll RVA 0x4c70
#[allow(clippy::too_many_arguments)]
pub fn enum_driver_4c70(
    globals: &mut Globals,
    drivers: &mut Drivers,
    heap: &mut Heap,
    com: &mut impl DriverCom,
    guid: u32,
    guid_data: &[u32; 4],
    description: &[u8],
    name: &[u8],
    _context: u32,
    monitor: u32,
) -> u32 {
    if guid != 0 && drivers.filter == SOFTWARE_FILTER {
        return 1;
    }
    if drivers.create_ex == 0 {
        return 1;
    }
    globals.draw = 0;
    let hr = com.direct_draw_create_ex(guid, &mut globals.draw, &IID_DIRECT_DRAW7, 0);
    if (hr as i32) < 0 {
        return 1;
    }
    let draw = globals.draw;
    assert!(draw != 0, "Ngi32.dll RVA 0x4cd3: IDirectDraw7 is null");
    let mut d3d = 0;
    let hr = com.draw_query_interface(draw, &IID_DIRECT3D7, &mut d3d);
    if (hr as i32) < 0 {
        if globals.draw == 0 {
            return 1;
        }
        com.draw_release(globals.draw);
        globals.draw = 0;
        return 1;
    }
    let caps = [0x1000_5000, 0, 0, 0];
    // The stack locals are uninitialised; GetAvailableVidMem fills them on success.
    let mut total = 0;
    let mut free = 0;
    let hr = com.draw_get_available_vid_mem(globals.draw, &caps, &mut total, &mut free);
    if (hr as i32) < 0 {
        // The IDirect3D7 interface is not released (original leak).
        if globals.draw == 0 {
            return 1;
        }
        com.draw_release(globals.draw);
        globals.draw = 0;
        return 1;
    }
    let mut desc: SurfaceDesc = [0; 0x1f];
    desc[0] = 0x7c;
    assert!(
        globals.draw != 0,
        "Ngi32.dll RVA 0x4d84: IDirectDraw7 is null"
    );
    com.draw_get_display_mode(globals.draw, &mut desc);
    let bytes = (desc[0x54 / 4] >> 3)
        .wrapping_mul(desc[0x08 / 4])
        .wrapping_mul(desc[0x0c / 4]);
    total = total.wrapping_add(bytes);
    let record = new_block(heap, com, RECORD_BYTES, 0x4dad);
    if record == 0 {
        // Enumeration stops; IDirectDraw7 and IDirect3D7 leak.
        return 0;
    }
    for k in 0..RECORD_BYTES / 4 {
        heap.set_word(record + k * 4, 0, 0x4dca);
    }
    if guid != 0 {
        for (k, &word) in guid_data.iter().enumerate() {
            heap.set_word(record + k as u32 * 4, word, 0x4dd4);
        }
        heap.set_word(record + 0x10, record, 0x4de8);
    }
    strncpy(heap, record + 0x18, description, 0x27, 0x4df9);
    strncpy(heap, record + 0x40, name, 0x27, 0x4e0c);
    heap.set_word(record + 0x414, monitor, 0x4e18);
    heap.set_word(record + 0x410, total, 0x4e22);
    let draw = globals.draw;
    heap.set_word(record + 0x294, 0x17c, 0x4e42);
    let mut block: Caps = std::array::from_fn(|k| heap.word(record + 0x294 + k as u32 * 4, 0x4e42));
    if drivers.filter == HARDWARE_FILTER {
        assert!(draw != 0, "Ngi32.dll RVA 0x4e4a: IDirectDraw7 is null");
        com.draw_get_caps(draw, Some(&mut block), None);
    } else {
        assert!(draw != 0, "Ngi32.dll RVA 0x4e55: IDirectDraw7 is null");
        com.draw_get_caps(draw, None, Some(&mut block));
    }
    for (k, &word) in block.iter().enumerate() {
        heap.set_word(record + 0x294 + k as u32 * 4, word, 0x4e5e);
    }
    if heap.word(record + 0x29c, 0x4e5e) & 0x80000 != 0 && heap.word(record + 0x10, 0x4e6a) == 0 {
        heap.set_word(record + 0x508, 1, 0x4e71);
    }
    assert!(d3d != 0, "Ngi32.dll RVA 0x4e7f: IDirect3D7 is null");
    com.d3d_enum_devices(
        d3d,
        ENUM_DEVICE,
        record,
        &mut |com, description, name, desc, context| {
            enum_device_5040(
                globals,
                drivers,
                heap,
                com,
                description,
                name,
                desc,
                context,
            )
        },
    );
    let mut keep = false;
    if heap.word(record + 0x14, 0x4e8b) != 0 {
        let mut duplicate = false;
        device_identifier_5280(globals, drivers, heap, com, guid, record);
        let mut other = if drivers.filter == HARDWARE_FILTER {
            drivers.hardware
        } else {
            drivers.software
        };
        while other != 0 {
            if heap.word(other + 0x510, 0x4ec6) == heap.word(record + 0x510, 0x4ec0)
                && same(heap, record, other, 0x294, 0x17c, 0x4ee1)
                && same(heap, record, other, 0x418, 0xec, 0x4f01)
                && heap.word(other + 0x410, 0x4f0e) == heap.word(record + 0x410, 0x4f14)
                && same(heap, record, other, 0x68, 0x28, 0x4f29)
                && same(heap, record, other, 0x90, 0x200, 0x4f49)
            {
                duplicate = true;
            }
            other = heap.word(other + 0x518, 0x4f62);
        }
        keep = !duplicate;
    }
    if keep {
        let mut tail = if drivers.filter == HARDWARE_FILTER {
            drivers.hardware
        } else {
            drivers.software
        };
        if tail == 0 {
            if drivers.filter == HARDWARE_FILTER {
                drivers.hardware = record;
            } else {
                drivers.software = record;
            }
        } else {
            loop {
                let next = heap.word(tail + 0x518, 0x4fd6);
                if next == 0 {
                    break;
                }
                tail = next;
            }
            heap.set_word(tail + 0x518, record, 0x4fdc);
        }
        device_identifier_5280(globals, drivers, heap, com, guid, record);
        if drivers.filter == HARDWARE_FILTER {
            drivers.count = drivers.count.wrapping_add(1);
        }
    } else {
        let mut node = heap.word(record + 0x514, 0x4f78);
        heap.set_word(record + 0x514, 0, 0x4f80);
        while node != 0 {
            let block = node;
            node = heap.word(node + 0x80, 0x4f92);
            delete_block(heap, com, block, 0x4f99);
        }
        delete_block(heap, com, record, 0x4fa6);
    }
    if d3d != 0 {
        com.d3d_release(d3d);
    }
    if globals.draw != 0 {
        com.draw_release(globals.draw);
        globals.draw = 0;
    }
    1
}

// Ngi32.dll RVA 0x5030. Callers test AL only.
pub fn software_filter_5030(desc: &DeviceDesc) -> u8 {
    !((desc[0] >> 19) as u8) & 1
}

// Ngi32.dll RVA 0x5040
#[allow(clippy::too_many_arguments)]
pub fn enum_device_5040(
    globals: &mut Globals,
    drivers: &mut Drivers,
    heap: &mut Heap,
    com: &mut impl DriverCom,
    _description: &[u8],
    name: &[u8],
    desc: &DeviceDesc,
    record: u32,
) -> u32 {
    let hardware = (desc[0] >> 19) & 1;
    if hardware == 0 {
        if heap.word(record + 0x510, 0x5056) != 0 {
            return 1;
        }
        if heap.word(record + 0x10, 0x5064) != 0 {
            return 1;
        }
    }
    if drivers.filter != 0 {
        let accepted = match drivers.filter {
            HARDWARE_FILTER => hardware_filter_4bd0(desc),
            SOFTWARE_FILTER => software_filter_5030(desc),
            other => panic!("Ngi32.dll RVA 0x507a: device filter {other:#x} is not code"),
        };
        if accepted == 0 {
            return 1;
        }
    }
    let current = heap.word(record + 0x14, 0x5084);
    if current != 0
        && same_guid(heap, current, &TNL_HAL_DEVICE, 0x5097)
        && desc[0xc4 / 4..0xc4 / 4 + 4] == HAL_DEVICE
    {
        return 1;
    }
    heap.set_word(record + 0x504, hardware, 0x50c8);
    strncpy(heap, record + 0x68, name, 0x27, 0x50ce);
    for (k, &word) in desc.iter().enumerate() {
        heap.set_word(record + 0x418 + k as u32 * 4, word, 0x50e0);
    }
    heap.set_word(record + 0x14, record + 0x4dc, 0x50e8);
    let mut node = heap.word(record + 0x514, 0x50eb);
    heap.set_word(record + 0x514, 0, 0x50f8);
    while node != 0 {
        let block = node;
        node = heap.word(node + 0x80, 0x5102);
        delete_block(heap, com, block, 0x5109);
    }
    let draw = globals.draw;
    assert!(draw != 0, "Ngi32.dll RVA 0x511a: IDirectDraw7 is null");
    com.draw_enum_display_modes(
        draw,
        0,
        None,
        record,
        ENUM_MODE,
        &mut |com, desc, context| enum_mode_51d0(heap, com, desc, context),
    );
    let caps2 = heap.word(record + 0x29c, 0x5128);
    let head = heap.word(record + 0x514, 0x5133);
    let mut total = heap.word(record + 0x410, 0x5139);
    heap.set_word(record + 0x510, 0, 0x513f);
    if caps2 & 0x80000 == 0
        && heap.word(record + 0x418, 0x5147) & 0x4000 != 0
        && caps2 & 0x200 == 0
        && heap.word(record + 0x49c, 0x5154) == 0x100
        && total > 0x40_0000
    {
        // The 4 MB texture budget stays local; +0x410 keeps the full value.
        total = 0x40_0000;
    }
    if head != 0 {
        let zless = desc[0x44 / 4] & 0x8000;
        let mut n = 0_u32;
        let mut node = head;
        loop {
            let mut factor = heap.word(node + 0x54, 0x5180) >> 3;
            n = n.wrapping_add(1);
            factor <<= 1;
            if zless == 0 {
                factor = factor.wrapping_add(2);
            }
            let need = heap
                .word(node + 0xc, 0x5190)
                .wrapping_mul(heap.word(node + 8, 0x5193))
                .wrapping_mul(factor);
            if need < total {
                heap.set_word(node + 0x7c, total - need, 0x51a2);
            }
            node = heap.word(node + 0x80, 0x51a5);
            if node == 0 {
                break;
            }
        }
        heap.set_word(record + 0x510, n, 0x51af);
    }
    1
}

// Ngi32.dll RVA 0x51d0
pub fn enum_mode_51d0(
    heap: &mut Heap,
    com: &mut impl DriverCom,
    desc: &SurfaceDesc,
    record: u32,
) -> u32 {
    let depths = heap.word(record + 0x48c, 0x51d5);
    let bpp = desc[0x54 / 4];
    if bpp == 32 {
        if depths & 0x100 == 0 {
            return 1;
        }
    } else if bpp == 24 {
        if depths & 0x200 == 0 {
            return 1;
        }
    } else if bpp == 16 {
        if depths & 0x400 == 0 {
            return 1;
        }
    } else if bpp == 8 {
        return 1;
    }
    let node = new_block(heap, com, MODE_BYTES, 0x5229);
    if node == 0 {
        return 0;
    }
    for k in 0..MODE_BYTES / 4 {
        heap.set_word(node + k * 4, 0, 0x5241);
    }
    let mut next = heap.word(record + 0x514, 0x5243);
    for (k, &word) in desc.iter().enumerate() {
        heap.set_word(node + k as u32 * 4, word, 0x5252);
    }
    let mut slot = record + 0x514;
    while next != 0 {
        slot = next + 0x80;
        next = heap.word(slot, 0x5266);
    }
    heap.set_word(slot, node, 0x526c);
    1
}

// Ngi32.dll RVA 0x5280
pub fn device_identifier_5280(
    globals: &mut Globals,
    drivers: &mut Drivers,
    heap: &mut Heap,
    com: &mut impl DriverCom,
    guid: u32,
    record: u32,
) {
    let draw = globals.draw;
    let mut ident: Identifier = [0; 0x430 / 4];
    assert!(draw != 0, "Ngi32.dll RVA 0x52a0: IDirectDraw7 is null");
    let flags = u32::from(guid == 0);
    globals.hresult = com.draw_get_device_identifier(draw, &mut ident, flags);
    heap.set_word(record + 0x290, ident[0x428 / 4], 0x52d1);
    let vendor = ident[0x408 / 4];
    for k in 0..0x80 {
        heap.set_word(record + 0x90 + k * 4, ident[0x200 / 4 + k as usize], 0x52e3);
    }
    heap.set_word(record + 0x50c, 1, 0x52ea);
    let device = ident[0x40c / 4];
    if vendor == 0x12d2 {
        if device == 0x18 || device == 0x19 {
            heap.set_word(record + 0x50c, 2, 0x5309);
        }
    } else if vendor == 0x10de {
        if device == 0x20 {
            heap.set_word(record + 0x50c, 4, 0x5330);
        } else if device < 0x28 {
            // 0x5362 CMP EAX,0x100; JC: always taken here, so the
            // fall-through into the GeForce range test never runs.
            if device >= 0x100 && device <= 0x103 {
                heap.set_word(record + 0x50c, 0x10, 0x5372);
            }
        } else if device < 0x100 {
            heap.set_word(record + 0x50c, 8, 0x5350);
        } else if device <= 0x103 {
            heap.set_word(record + 0x50c, 0x10, 0x5372);
        }
    } else if vendor == 0x121a {
        heap.set_word(record + 0x50c, 0x20, 0x5395);
        if device == 5 {
            drivers.chips[0] = 1;
        } else if device == 3 {
            drivers.chips[1] = 1;
        }
    } else if vendor == 0x1002 && device == 0x4750 {
        drivers.chips[2] = 1;
    }
}

// Ngi32.dll RVA 0x53f0
#[allow(clippy::too_many_arguments)]
pub fn enum_driver_a_53f0(
    globals: &mut Globals,
    drivers: &mut Drivers,
    heap: &mut Heap,
    com: &mut impl DriverCom,
    guid: u32,
    guid_data: &[u32; 4],
    description: &[u8],
    name: &[u8],
    _context: u32,
) -> u32 {
    enum_driver_4c70(
        globals,
        drivers,
        heap,
        com,
        guid,
        guid_data,
        description,
        name,
        0,
        0,
    )
}

// Ngi32.dll RVA 0x5410 (niSelectD3DDriver). Returns the address of the
// adapter description or, when it is empty, of the D3D device name.
pub fn select_d3d_driver_5410(drivers: &mut Drivers, heap: &Heap, index: i32) -> u32 {
    if index < 0 || index >= drivers.count {
        return 0;
    }
    let mut ecx = index;
    let mut record = drivers.hardware;
    drivers.selected = index;
    if ecx > 0 {
        loop {
            ecx -= 1;
            record = heap.word(record.wrapping_add(0x518), 0x5431);
            if ecx == 0 {
                break;
            }
        }
    }
    let description = record.wrapping_add(0x90);
    if heap.byte(description, 0x5439) != 0 {
        return description;
    }
    record.wrapping_add(0x68)
}

// Ngi32.dll RVA 0x5460 (niGetD3DDriverCaps)
pub fn get_d3d_driver_caps_5460(
    globals: &Globals,
    drivers: &mut Drivers,
    heap: &Heap,
    x87: &mut X87Stack,
    index: i32,
) -> u32 {
    let record;
    if index >= 0 && index < drivers.count {
        let mut edx = index;
        let mut ecx = drivers.hardware;
        drivers.selected = index;
        if edx > 0 {
            loop {
                edx -= 1;
                ecx = heap.word(ecx.wrapping_add(0x518), 0x5483);
                if edx == 0 {
                    break;
                }
            }
        }
        record = ecx;
    } else if index == -1 {
        if drivers.renderer == 0 {
            return 0;
        }
        record = globals.driver_ptr;
    } else {
        return 0;
    }
    if record == 0 {
        return 0;
    }
    driver_caps_54b0(heap, record, x87)
}

// Ngi32.dll RVA 0x55e0 (niGetMaxTextureSize)
pub fn get_max_texture_size_55e0(
    drivers: &mut Drivers,
    heap: &Heap,
    index: i32,
    whql: Option<&mut u32>,
) -> u32 {
    if index < 0 || index >= drivers.count {
        return 0;
    }
    let mut eax = index;
    let mut record = drivers.hardware;
    drivers.selected = index;
    if eax > 0 {
        loop {
            eax -= 1;
            record = heap.word(record.wrapping_add(0x518), 0x5601);
            if eax == 0 {
                break;
            }
        }
    }
    let mut size = heap.word(record.wrapping_add(0x49c), 0x5609);
    let height = heap.word(record.wrapping_add(0x4a0), 0x560f);
    if size >= height {
        size = height;
    }
    if size == 0 {
        size = 0x100;
    }
    if let Some(whql) = whql {
        *whql = heap.word(record + 0x290, 0x562c);
    }
    size
}

// Ngi32.dll RVA 0x5640 (niGet3DRender). `add_ref` is the renderer's
// vtable slot +0x08 (0x10180).
pub fn get_3d_render_5640(drivers: &Drivers, add_ref: impl FnOnce(u32) -> u32) -> u32 {
    let renderer = drivers.renderer;
    if renderer != 0 {
        add_ref(renderer);
    }
    drivers.renderer
}

#[cfg(test)]
mod tests {
    use super::Heap;

    #[test]
    fn checked_byte_store_preserves_neighbors_and_rejects_read_only_addresses() {
        let mut heap = Heap::default();
        heap.blocks.insert(0x100, vec![0x4433_2211, 0x8877_6655]);
        heap.views.insert(0x200, [0x9a, 0xbc].into());
        heap.modules.insert(0x300, [0xde, 0xf0].into());

        assert_eq!(heap.try_store_u8(0x103, 0xaa), Ok(()));
        assert_eq!(heap.try_store_u8(0x107, 0xbb), Ok(()));
        for invalid in [0, 0x108, 0x200, 0x300] {
            assert_eq!(heap.try_store_u8(invalid, 0), Err(invalid));
        }
        assert_eq!(
            heap.bytes(0x100, 0),
            [0x11, 0x22, 0x33, 0xaa, 0x55, 0x66, 0x77, 0xbb]
        );
        assert_eq!(heap.bytes(0x200, 0), [0x9a, 0xbc]);
        assert_eq!(heap.bytes(0x300, 0), [0xde, 0xf0]);
    }
}
