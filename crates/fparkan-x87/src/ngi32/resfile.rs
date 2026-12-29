//! Ngi32.dll resource libraries: niOpenResFile 0x11a70 and niOpenResFileEx
//! 0x11a80, the library object (vtable 0x100318bc, 0x68 bytes) with its
//! constructor 0x11d80, Release 0x12060 and QueryInterface 0x120f0; the
//! resource-path object of niGetResPath 0x11700 (vtable 0x100318a8, 0x18
//! bytes) with SetPaths 0x11800, Resolve 0x118d0, Release 0x11770, AddRef
//! 0xdac0 and QueryInterface 0x117e0; the DllMain-detach sweeps 0x119f0
//! (open libraries) and 0x11750 (path object); and the library slots that
//! run on fparkan-nres (0x11e60, 0x11f50, 0x11f80, 0x11f20, 0x11fc0).
//!
//! GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
//! The library object is the heap block operator new returned:
//!
//! | offset | contents |
//! |---|---|
//! | +0x00 | vtable 0x100318bc |
//! | +0x04 | entry count (header +8; 1 in raw mode) |
//! | +0x08 | base: the MapViewOfFile view |
//! | +0x0c | directory: base + size - count * 0x40, or this + 0x1c in raw mode |
//! | +0x10 | _strdup of the path, or 0 |
//! | +0x14 | reference count (signed) |
//! | +0x18 | timeGetTime of the Release that reached <= 0 |
//! | +0x1c | raw mode only: one 64-byte directory row for the whole file |
//! | +0x5c | next library of the list at .data 0x3a66c |
//! | +0x64 | byte: writable (flags bit 1) |
//! | +0x65 | byte: kept cached at count 0 (flags bit 2) |
//!
//! The vtable (.rdata 0x318bc) has ten slots: +0x00 QueryInterface 0x120f0
//! (ids 0x105 and 0), +0x04 Release 0x12060, +0x08 rsLibNum 0x19df0,
//! +0x0c find by name 0x11e60, +0x10 entry size 0x11f50, +0x14 directory
//! 0xdf80, +0x18 data pointer 0x11f80, +0x1c copy entry 0x12010, +0x20 find
//! by type 0x11f20, +0x24 writable data pointer 0x11fc0.
//!
//! The path object: +0x00 vtable 0x100318a8 (+0x00 QueryInterface 0x117e0,
//! +0x04 Release 0x11770, +0x08 AddRef 0xdac0, +0x0c SetPaths 0x11800,
//! +0x10 Resolve 0x118d0), +0x04 reference count, +0x08 directory count,
//! +0x0c directory array {char *dir, u32 length}, +0x10 the buffer Resolve
//! returns, +0x14 its capacity in characters without the NUL.
//!
//! Every access goes through [`Heap`] with the RVA of its instruction;
//! where the original reads or writes an unmapped address the port panics
//! with that RVA. The kernel32 and winmm calls go through [`ResFileCom`].
//! The CRT helpers (_strdup 0x3083c, _strrchr 0x2aa10, _access 0x2a9be,
//! _strncpy 0x2a8c0 in driver.rs) are the one implementation of each.
//! __strcmpi 0x307b0 is [`fparkan_nres::cmp_ascii_casefold`] in the find
//! slot 0x11e60, which runs on the decoded directory, and the byte loop
//! `strcmpi_307b0` on the heap in niOpenResFileEx 0x11a80.

use std::collections::BTreeMap;
use std::sync::Arc;

use fparkan_nres::{decode, EntryId, NresDocument, ReadProfile};

use super::construct::{free_block, malloc_block, CtorCom, CtorData};
use super::driver::{delete_block, new_block, strncpy, DriverCom, Heap};
use super::fast::CopyMemory;
use crate::X87Stack;

/// VA of the library vtable (.rdata 0x318bc).
pub const LIBRARY_VTABLE: u32 = 0x1003_18bc;
/// Size of the library object (`operator new(0x68)` @0x11c9a).
pub const LIBRARY_BYTES: u32 = 0x68;
/// VA of the path-object vtable (.rdata 0x318a8).
pub const PATH_VTABLE: u32 = 0x1003_18a8;
/// Size of the path object (`operator new(0x18)` @0x1171b).
pub const PATH_BYTES: u32 = 0x18;
/// The NRes header magic "NRes".
const NRES_MAGIC: u32 = 0x7365_524e;
/// The type of the raw-mode directory row, "File".
const FILE_TYPE: u32 = 0x656c_6946;

/// Ngi32.dll .data words of the resource files.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResFiles {
    /// 0x3a668, the path object of niGetResPath 0x11700, or 0.
    pub path: u32,
    /// 0x3a66c, head of the open-library list (next at +0x5c).
    pub head: u32,
}

/// The kernel32 and winmm calls of the resource files that
/// [`CtorCom`] does not declare (CreateFileA, CloseHandle, _malloc, free,
/// operator new and delete are there). Pointers to the caller's stack are
/// Rust references; results are raw dwords.
pub trait ResFileCom: CtorCom {
    /// GetFileSize (IAT 0x3107c); `high` is the lpFileSizeHigh pointer (NULL
    /// at 0x11bc5).
    fn get_file_size(&mut self, file: u32, high: u32) -> u32;
    /// ReadFile (IAT 0x31078) of `count` bytes into the 16-byte stack header
    /// of 0x11a80; `read` is lpNumberOfBytesRead (the flags argument slot).
    fn read_file(
        &mut self,
        file: u32,
        buffer: &mut [u8; 16],
        count: u32,
        read: &mut u32,
        overlapped: u32,
    ) -> u32;
    /// CreateFileMappingA (IAT 0x31074); `security` and `name` are pointers
    /// (NULL at 0x11c5e).
    fn create_file_mapping_a(
        &mut self,
        file: u32,
        security: u32,
        protect: u32,
        high: u32,
        low: u32,
        name: u32,
    ) -> u32;
    /// MapViewOfFile (IAT 0x31070): the base of the view, which the adapter
    /// maps into `heap` ([`Heap::map_view`]), or 0.
    fn map_view_of_file(
        &mut self,
        heap: &mut Heap,
        mapping: u32,
        access: u32,
        high: u32,
        low: u32,
        bytes: u32,
    ) -> u32;
    /// UnmapViewOfFile (IAT 0x3106c) of the view at `base`, which the adapter
    /// removes from `heap` ([`Heap::unmap_view`]).
    fn unmap_view_of_file(&mut self, heap: &mut Heap, base: u32) -> u32;
    /// timeGetTime (winmm IAT 0x31194).
    fn time_get_time(&mut self) -> u32;
    /// GetFileAttributesA (IAT 0x31108) of the name without its NUL.
    fn get_file_attributes_a(&mut self, name: &[u8]) -> u32;
    /// GetLastError (IAT 0x31104).
    fn get_last_error(&mut self) -> u32;
}

// The bytes of the C string at `address` without its NUL, each read at
// `rva` (REPNE SCASB or the loop of the CRT function).
fn string(heap: &Heap, address: u32, rva: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    loop {
        let byte = heap.byte(address.wrapping_add(bytes.len() as u32), rva);
        if byte == 0 {
            return bytes;
        }
        bytes.push(byte);
    }
}

// REP MOVSD of `n / 4` dwords at `dwords_rva`, then REP MOVSB of the
// `n % 4` bytes left at `bytes_rva`, from `src` to `dst`.
fn movs(heap: &mut Heap, dst: u32, src: u32, n: u32, dwords_rva: u32, bytes_rva: u32) {
    for i in 0..n {
        let rva = if i < n & !3 { dwords_rva } else { bytes_rva };
        let byte = heap.byte(src.wrapping_add(i), rva);
        heap.set_byte(dst.wrapping_add(i), byte, rva);
    }
}

// CRT __strcmpi 0x307b0 (fparkan-nres `strcmpi_307b0`, the one shared
// implementation) on two heap strings: whether `left` (EDI) and `right`
// (ESI) are equal ignoring ASCII case, each byte read with the RVA of the
// instruction that reads it.
fn strcmpi_307b0(heap: &Heap, left: u32, right: u32) -> bool {
    fparkan_nres::strcmpi_307b0(
        |i| heap.byte(right.wrapping_add(i as u32), 0x307d0),
        |i| heap.byte(left.wrapping_add(i as u32), 0x307d3),
    ) == std::cmp::Ordering::Equal
}

// CRT _strdup (Ngi32.dll RVA 0x3083c, class crt): strlen 0x2e780 @0x30846,
// _malloc 0x2a795 of length + 1 @0x3084d, strcpy 0x2e150 @0x3085a. Returns
// the copy, or 0 for NULL or when _malloc fails.
pub(super) fn strdup_3083c(heap: &mut Heap, com: &mut impl CtorCom, s: u32) -> u32 {
    if s == 0 {
        return 0;
    }
    let bytes = string(heap, s, 0x30846);
    let block = malloc_block(heap, com, bytes.len() as u32 + 1, 0x3084d);
    if block == 0 {
        return 0;
    }
    for (i, &byte) in bytes.iter().chain(&[0]).enumerate() {
        heap.set_byte(block.wrapping_add(i as u32), byte, 0x3085a);
    }
    block
}

// CRT _strrchr (Ngi32.dll RVA 0x2aa10, class crt): the last `c` in the
// string at `s`, its NUL included (the backward REPNE SCASB starts there),
// or 0.
pub(super) fn strrchr_2aa10(heap: &Heap, s: u32, c: u8) -> u32 {
    let length = string(heap, s, 0x2aa1c).len() as u32;
    let mut at = s.wrapping_add(length);
    for _ in 0..=length {
        if heap.byte(at, 0x2aa26) == c {
            return at;
        }
        at = at.wrapping_sub(1);
    }
    0
}

// CRT _access (Ngi32.dll RVA 0x2a9be, class crt): 0, or -1 when
// GetFileAttributesA fails or `mode` asks for writing (bit 1) on a
// read-only file. The failure paths also set the CRT errno and _doserrno
// (.data 0x3e0d4 / 0x3e0d8; _dosmaperr 0x2cbc2 @0x2a9d4, or 13 and 5 at
// 0x2a9e9); they are not kept: no Ngi32 code reads them.
pub(super) fn access_2a9be(heap: &Heap, com: &mut impl ResFileCom, path: u32, mode: u32) -> u32 {
    let name = string(heap, path, 0x2a9c2);
    let attributes = com.get_file_attributes_a(&name);
    if attributes == u32::MAX {
        com.get_last_error();
        return u32::MAX;
    }
    if attributes & 1 != 0 && mode & 2 != 0 {
        return u32::MAX;
    }
    0
}

// Ngi32.dll RVA 0x11a70 (niOpenResFile), __stdcall (path), RET 4:
// niOpenResFileEx(path, 0).
pub fn open_res_file_11a70(
    files: &mut ResFiles,
    heap: &mut Heap,
    com: &mut impl ResFileCom,
    path: u32,
) -> u32 {
    open_res_file_ex_11a80(files, heap, com, path, 0)
}

// Ngi32.dll RVA 0x11a80 (niOpenResFileEx), __stdcall (path, flags), RET 8.
// A relative path goes through the path object's Resolve; an open library
// of the same name (ignoring case) gets one more reference. Otherwise the
// file is opened (flags bit 0: FILE_FLAG_SEQUENTIAL_SCAN instead of
// RANDOM_ACCESS, bit 1: writable, bit 2: kept cached at count 0, bit 3:
// raw, any file), its NRes header checked (not in raw mode), mapped whole,
// and a library object made. The walk over the open libraries also frees
// every kept library unused for more than 10 s.
// Original quirks: path[1] is read even when path[0] is NUL; the name test
// comes before the eviction test, so a kept library at count 0 is revived
// by a hit; libraries after a hit are not swept; a hit ignores the new
// flags; ReadFile's byte count goes to the flags argument slot; the
// CreateFileMappingA result is tested against -1 (it fails with NULL,
// which goes on to MapViewOfFile); the view is not unmapped when operator
// new fails.
pub fn open_res_file_ex_11a80(
    files: &mut ResFiles,
    heap: &mut Heap,
    com: &mut impl ResFileCom,
    path: u32,
    flags: u32,
) -> u32 {
    let object = files.path;
    let mut node = files.head;
    let name = if object != 0
        && heap.byte(path, 0x11a9c) != b'\\'
        && heap.byte(path.wrapping_add(1), 0x11aa1) != b':'
    {
        // 0x11aa7, 0x11aab: object->vtbl[+0x10](object, path)
        let vtable = heap.word(object, 0x11aa7);
        assert!(
            vtable == PATH_VTABLE,
            "Ngi32.dll RVA 0x11aab: call through slot 0x10 of vtable {vtable:#x}, \
             not the path object's"
        );
        resolve_118d0(heap, com, object, path)
    } else {
        path
    };
    if name == 0 {
        return 0;
    }
    while node != 0 {
        let node_name = heap.word(node.wrapping_add(0x10), 0x11ad0);
        if node_name != 0 && strcmpi_307b0(heap, node_name, name) {
            let count = heap.word(node.wrapping_add(0x14), 0x11be8).wrapping_add(1);
            heap.set_word(node.wrapping_add(0x14), count, 0x11bed);
            return node;
        }
        let keep = heap.byte(node.wrapping_add(0x65), 0x11ae9);
        let next = heap.word(node.wrapping_add(0x5c), 0x11aee);
        if keep != 0 && heap.word(node.wrapping_add(0x14), 0x11af3) as i32 <= 0 {
            let now = com.time_get_time();
            let released = heap.word(node.wrapping_add(0x18), 0x11afe);
            if now.wrapping_sub(released) > 10_000 {
                let node_name = heap.word(node.wrapping_add(0x10), 0x11b08);
                heap.set_word(node, LIBRARY_VTABLE, 0x11b0d);
                if node_name != 0 {
                    free_block(heap, com, node_name, 0x11b16);
                    let base = heap.word(node.wrapping_add(8), 0x11b1b);
                    com.unmap_view_of_file(heap, base);
                }
                if files.head == node {
                    files.head = heap.word(node.wrapping_add(0x5c), 0x11b32);
                } else {
                    let mut prev = files.head;
                    let mut at = heap.word(prev.wrapping_add(0x5c), 0x11b3d);
                    while at != node {
                        prev = at;
                        at = heap.word(prev.wrapping_add(0x5c), 0x11b46);
                    }
                    let after = heap.word(node.wrapping_add(0x5c), 0x11b4d);
                    heap.set_word(prev.wrapping_add(0x5c), after, 0x11b50);
                }
                heap.set_word(node.wrapping_add(0x5c), 0, 0x11b54);
                delete_block(heap, com, node, 0x11b57);
            }
        }
        node = next;
    }
    let write = (flags >> 1) as u8 & 1;
    let access = if write != 0 { 0xc000_0000 } else { 0x8000_0000 };
    let share = if write != 0 { 3 } else { 1 };
    let attributes = if flags & 1 != 0 {
        0x0800_0000
    } else {
        0x1000_0000
    };
    let file_name = string(heap, name, 0x11bb1);
    let file = com.create_file_a(&file_name, access, share, 0, 3, attributes, 0);
    if file == u32::MAX {
        return 0;
    }
    let size = com.get_file_size(file, 0);
    let raw = (flags >> 3) as u8 & 1;
    // The 16-byte stack header [ESP+0x18]: {magic, version, count, size}.
    // Raw mode writes only count and size; the rest is never read.
    let mut header = [0_u8; 16];
    if raw != 0 {
        header[12..16].copy_from_slice(&size.to_le_bytes());
        header[8..12].copy_from_slice(&1_u32.to_le_bytes());
    } else {
        // lpNumberOfBytesRead is the flags argument slot [ESP+0x30].
        let mut read = flags;
        let result = com.read_file(file, &mut header, 0x10, &mut read, 0);
        let word =
            |i: usize| u32::from_le_bytes(header[4 * i..4 * i + 4].try_into().expect("four bytes"));
        if result == 0
            || read != 0x10
            || word(0) != NRES_MAGIC
            || word(1) != 0x100
            || size != word(3)
        {
            com.close_handle(file);
            return 0;
        }
    }
    let count = u32::from_le_bytes(header[8..12].try_into().expect("four bytes"));
    let total = u32::from_le_bytes(header[12..16].try_into().expect("four bytes"));
    let protect = if write != 0 { 4 } else { 2 };
    let mapping = com.create_file_mapping_a(file, 0, protect, 0, 0, 0);
    com.close_handle(file);
    if mapping == u32::MAX {
        return 0;
    }
    let view_access = if write != 0 { 2 } else { 4 };
    let view = com.map_view_of_file(heap, mapping, view_access, 0, 0, 0);
    com.close_handle(mapping);
    if view == 0 {
        return 0;
    }
    let this = new_block(heap, com, LIBRARY_BYTES, 0x11c9a);
    if this == 0 {
        return 0;
    }
    // 0x11caf..0x11cb4: (flags >> 2) & 0xffffff01, of which 0x11d80 keeps
    // the low byte.
    let keep = ((flags >> 2) & 0xffff_ff01) as u8;
    construct_11d80(
        files, heap, com, this, view, count, total, name, write, keep, raw,
    )
}

// Ngi32.dll RVA 0x11d80, __thiscall (ECX this; base, count, size, path,
// write, keep, raw), RET 0x1c. The three flags are bytes. Raw mode builds
// one directory row in the object: type "File", size = file size, the name
// after the last '\' (or the whole path), at most 0x23 bytes, data offset
// 0. The new library goes to the head of the list .data 0x3a66c; its name
// is _strdup(path) when there is a path (none from niOpenResInMem). A
// failed _malloc leaves the name 0: the library is then never found by
// name and never unmapped.
#[allow(clippy::too_many_arguments)]
pub fn construct_11d80(
    files: &mut ResFiles,
    heap: &mut Heap,
    com: &mut impl CtorCom,
    this: u32,
    base: u32,
    count: u32,
    size: u32,
    path: u32,
    write: u8,
    keep: u8,
    raw: u8,
) -> u32 {
    heap.set_byte(this.wrapping_add(0x65), keep, 0x11d92);
    heap.set_byte(this.wrapping_add(0x64), write, 0x11d99);
    heap.set_word(this.wrapping_add(4), count, 0x11da5);
    heap.set_word(this.wrapping_add(0xc), 0, 0x11da8);
    heap.set_word(this.wrapping_add(0x10), 0, 0x11dab);
    heap.set_word(this.wrapping_add(0x14), 1, 0x11dae);
    heap.set_word(this.wrapping_add(0x5c), 0, 0x11db5);
    heap.set_word(this, LIBRARY_VTABLE, 0x11db8);
    heap.set_word(this.wrapping_add(8), base, 0x11dbe);
    if raw != 0 {
        let row = this.wrapping_add(0x1c);
        heap.set_word(this.wrapping_add(0xc), row, 0x11dc6);
        heap.set_word(row, FILE_TYPE, 0x11dc9);
        heap.set_word(this.wrapping_add(0x20), 0, 0x11dd6);
        heap.set_word(this.wrapping_add(0x24), 0, 0x11dd9);
        heap.set_word(this.wrapping_add(0x28), size, 0x11ddc);
        heap.set_word(this.wrapping_add(0x2c), 1, 0x11ddf);
        heap.set_word(this.wrapping_add(0x54), 0, 0x11de6);
        heap.set_word(this.wrapping_add(0x58), 0, 0x11de9);
        heap.set_byte(this.wrapping_add(0x53), 0, 0x11dec);
        let slash = strrchr_2aa10(heap, path, b'\\');
        let (src, rva) = if slash == 0 {
            (path, 0x11e04)
        } else {
            (slash.wrapping_add(1), 0x11e16)
        };
        let bytes = heap.bytes(src, rva).to_vec();
        strncpy(heap, this.wrapping_add(0x30), &bytes, 0x23, rva);
    } else {
        let directory = base.wrapping_sub(count << 6).wrapping_add(size);
        heap.set_word(this.wrapping_add(0xc), directory, 0x11e29);
    }
    let head = files.head;
    heap.set_word(this.wrapping_add(0x5c), head, 0x11e34);
    files.head = this;
    if path != 0 {
        let name = strdup_3083c(heap, com, path);
        heap.set_word(this.wrapping_add(0x10), name, 0x11e48);
    }
    this
}

// Ngi32.dll RVA 0x12060, library vtable slot +0x04, __thiscall (ECX this),
// RET. Returns the new count. At a count <= 0 the time is stored; a
// library that is not kept is then unmapped (when it has a name), unlinked
// and deleted. Original quirks: a kept library stays mapped at count 0 and
// its count may go negative; the list walk has no NULL check, so a library
// missing from the list faults reading +0x5c of address 0 (at 0x120b6 on an
// empty list, else 0x120c2).
pub fn release_12060(
    files: &mut ResFiles,
    heap: &mut Heap,
    com: &mut impl ResFileCom,
    this: u32,
) -> u32 {
    let count = heap.word(this.wrapping_add(0x14), 0x12063).wrapping_sub(1);
    heap.set_word(this.wrapping_add(0x14), count, 0x1206c);
    if count as i32 > 0 {
        return count;
    }
    let now = com.time_get_time();
    heap.set_word(this.wrapping_add(0x18), now, 0x12077);
    if heap.byte(this.wrapping_add(0x65), 0x1207a) != 0 {
        return count;
    }
    let name = heap.word(this.wrapping_add(0x10), 0x12081);
    heap.set_word(this, LIBRARY_VTABLE, 0x12086);
    if name != 0 {
        free_block(heap, com, name, 0x1208f);
        let base = heap.word(this.wrapping_add(8), 0x12094);
        com.unmap_view_of_file(heap, base);
    }
    if files.head == this {
        files.head = heap.word(this.wrapping_add(0x5c), 0x120ab);
    } else {
        let mut prev = files.head;
        let mut at = heap.word(prev.wrapping_add(0x5c), 0x120b6);
        while at != this {
            prev = at;
            at = heap.word(prev.wrapping_add(0x5c), 0x120c2);
        }
        let after = heap.word(this.wrapping_add(0x5c), 0x120c9);
        heap.set_word(prev.wrapping_add(0x5c), after, 0x120cc);
    }
    heap.set_word(this.wrapping_add(0x5c), 0, 0x120d0);
    delete_block(heap, com, this, 0x120d7);
    count
}

// Ngi32.dll RVA 0x120f0, library vtable slot +0x00, __fastcall (ECX this,
// EDX id; out), RET 4. Ids 0x105 and 0 give the library itself (1); any
// other id gives 0 and leaves `out` alone.
pub fn query_interface_120f0(this: u32, id: u32, out: &mut u32) -> u32 {
    if id != 0x105 && id != 0 {
        return 0;
    }
    *out = this;
    1
}

// Ngi32.dll RVA 0x119f0, called from DllMain 0x2d70's detach (0x2f29) and
// the error exits of 0x2a10, 0x41e0 and ngiProcessError 0x4340: deletes
// every library of the list, unmapping those with a name, whatever their
// count. Original quirk: a library without a name is unlinked as the head
// without the test (0x11a0d jumps to 0x11a28); it is the head, as is every
// library this loop reaches, so the walk 0x11a33.. never runs.
pub fn close_res_files_119f0(files: &mut ResFiles, heap: &mut Heap, com: &mut impl ResFileCom) {
    let mut node = files.head;
    while node != 0 {
        let name = heap.word(node.wrapping_add(0x10), 0x11a02);
        heap.set_word(node, LIBRARY_VTABLE, 0x11a07);
        let unlink_head = if name == 0 {
            true
        } else {
            free_block(heap, com, name, 0x11a10);
            let base = heap.word(node.wrapping_add(8), 0x11a15);
            com.unmap_view_of_file(heap, base);
            files.head == node
        };
        if unlink_head {
            files.head = heap.word(node.wrapping_add(0x5c), 0x11a28);
        } else {
            let mut prev = files.head;
            let mut at = heap.word(prev.wrapping_add(0x5c), 0x11a33);
            while at != node {
                prev = at;
                at = heap.word(prev.wrapping_add(0x5c), 0x11a42);
            }
            let after = heap.word(node.wrapping_add(0x5c), 0x11a49);
            heap.set_word(prev.wrapping_add(0x5c), after, 0x11a4c);
        }
        heap.set_word(node.wrapping_add(0x5c), 0, 0x11a50);
        delete_block(heap, com, node, 0x11a57);
        node = files.head;
    }
}

// Ngi32.dll RVA 0x11700 (niGetResPath), no arguments, RET. The path object
// (one per process, .data 0x3a668) with one more reference: AddRef through
// its slot +8 when it exists, else operator new(0x18) and the fields.
// Returns 0 (and stores it) when operator new fails.
pub fn get_res_path_11700(files: &mut ResFiles, heap: &mut Heap, com: &mut impl DriverCom) -> u32 {
    let object = files.path;
    if object != 0 {
        // 0x1170c, 0x1170f: object->vtbl[+8](object)
        let vtable = heap.word(object, 0x1170c);
        assert!(
            vtable == PATH_VTABLE,
            "Ngi32.dll RVA 0x1170f: call through slot 0x8 of vtable {vtable:#x}, \
             not the path object's"
        );
        add_ref_dac0(heap, object);
        return files.path;
    }
    let block = new_block(heap, com, PATH_BYTES, 0x1171b);
    if block == 0 {
        files.path = 0;
        return 0;
    }
    heap.set_word(block.wrapping_add(8), 0, 0x11727);
    heap.set_word(block.wrapping_add(0xc), 0, 0x1172a);
    heap.set_word(block.wrapping_add(0x10), 0, 0x1172d);
    heap.set_word(block.wrapping_add(0x14), 0, 0x11730);
    heap.set_word(block.wrapping_add(4), 1, 0x11733);
    heap.set_word(block, PATH_VTABLE, 0x1173a);
    files.path = block;
    block
}

// Ngi32.dll RVA 0xdac0, path vtable slot +0x08 (AddRef), __stdcall (this),
// RET 4. Returns the new count.
pub fn add_ref_dac0(heap: &mut Heap, this: u32) -> u32 {
    let count = heap.word(this.wrapping_add(4), 0xdac4).wrapping_add(1);
    heap.set_word(this.wrapping_add(4), count, 0xdac8);
    count
}

// Ngi32.dll RVA 0x117e0, path vtable slot +0x00, __fastcall (ECX this, EDX
// id; out), RET 4. Ids 0x10b and 0 give the object itself (1); any other
// id gives 0 and leaves `out` alone.
pub fn query_path_interface_117e0(this: u32, id: u32, out: &mut u32) -> u32 {
    if id != 0x10b && id != 0 {
        return 0;
    }
    *out = this;
    1
}

// Ngi32.dll RVA 0x11770, path vtable slot +0x04 (Release), __thiscall (ECX
// this), RET. Returns the new count. At a count <= 0 the directories, the
// array, the buffer and the object are deleted and .data 0x3a668 cleared.
pub fn release_path_11770(
    files: &mut ResFiles,
    heap: &mut Heap,
    com: &mut impl DriverCom,
    this: u32,
) -> u32 {
    let count = heap.word(this.wrapping_add(4), 0x11774).wrapping_sub(1);
    heap.set_word(this.wrapping_add(4), count, 0x1177c);
    if count as i32 > 0 {
        return count;
    }
    let directories = heap.word(this.wrapping_add(8), 0x11781);
    heap.set_word(this, PATH_VTABLE, 0x11787);
    if directories != 0 {
        let mut entry = heap.word(this.wrapping_add(0xc), 0x1178f);
        let mut left = directories;
        loop {
            let directory = heap.word(entry, 0x11795);
            delete_block(heap, com, directory, 0x11798);
            entry = entry.wrapping_add(8);
            left -= 1;
            if left == 0 {
                break;
            }
        }
    }
    let array = heap.word(this.wrapping_add(0xc), 0x117a7);
    delete_block(heap, com, array, 0x117ab);
    let buffer = heap.word(this.wrapping_add(0x10), 0x117b0);
    heap.set_word(this.wrapping_add(0xc), 0, 0x117b6);
    delete_block(heap, com, buffer, 0x117b9);
    heap.set_word(this.wrapping_add(0x10), 0, 0x117bf);
    heap.set_word(this.wrapping_add(0x14), 0, 0x117c2);
    files.path = 0;
    delete_block(heap, com, this, 0x117cb);
    count
}

// Ngi32.dll RVA 0x11750, called from DllMain 0x2d70's detach (0x2f2e) and
// the error exits of 0x2a10, 0x41e0 and ngiProcessError 0x4340: Release
// through slot +4 of the path object until .data 0x3a668 is 0.
pub fn release_res_path_11750(files: &mut ResFiles, heap: &mut Heap, com: &mut impl DriverCom) {
    let mut object = files.path;
    while object != 0 {
        // 0x11760, 0x11762: object->vtbl[+4](object)
        let vtable = heap.word(object, 0x11760);
        assert!(
            vtable == PATH_VTABLE,
            "Ngi32.dll RVA 0x11762: call through slot 0x4 of vtable {vtable:#x}, \
             not the path object's"
        );
        release_path_11770(files, heap, com, object);
        object = files.path;
    }
}

// Ngi32.dll RVA 0x11800, path vtable slot +0x0c (SetPaths), __stdcall
// (this, count, array), RET 0xc. Deletes the old directories and array,
// then copies the `count` strings `array` points to, each with a '\'
// appended when it does not end in one. EAX is the count after the loop
// and operator delete's EAX for count 0; no caller reads it, the port
// returns nothing. Original quirks: operator new results are not checked;
// an empty string reads the byte before its copy (0x1189d).
pub fn set_paths_11800(
    heap: &mut Heap,
    com: &mut impl DriverCom,
    this: u32,
    count: u32,
    array: u32,
) {
    let old = heap.word(this.wrapping_add(8), 0x11806);
    if old != 0 {
        let mut entry = heap.word(this.wrapping_add(0xc), 0x1180e);
        let mut left = old;
        loop {
            let directory = heap.word(entry, 0x11813);
            delete_block(heap, com, directory, 0x11816);
            entry = entry.wrapping_add(8);
            left -= 1;
            if left == 0 {
                break;
            }
        }
    }
    let old_array = heap.word(this.wrapping_add(0xc), 0x11824);
    delete_block(heap, com, old_array, 0x11828);
    heap.set_word(this.wrapping_add(0xc), 0, 0x11836);
    heap.set_word(this.wrapping_add(8), count, 0x1183d);
    if count == 0 {
        return;
    }
    let entries = new_block(heap, com, count.wrapping_mul(8), 0x1184e);
    heap.set_word(this.wrapping_add(0xc), entries, 0x1185a);
    let mut cursor = entries;
    let mut index = 0_u32;
    loop {
        let source = heap.word(array.wrapping_add(index.wrapping_mul(4)), 0x11868);
        let length = string(heap, source, 0x11872).len() as u32;
        let copy = new_block(heap, com, length.wrapping_add(2), 0x1187d);
        heap.set_byte(copy.wrapping_add(length).wrapping_add(1), 0, 0x11889);
        heap.set_byte(copy.wrapping_add(length), 0, 0x1188e);
        movs(heap, copy, source, length, 0x11894, 0x1189b);
        let mut kept = length;
        if heap.byte(copy.wrapping_add(length).wrapping_sub(1), 0x1189d) != b'\\' {
            heap.set_byte(copy.wrapping_add(length), b'\\', 0x118a9);
            kept = kept.wrapping_add(1);
        }
        heap.set_word(cursor, copy, 0x118b2);
        heap.set_word(cursor.wrapping_add(4), kept, 0x118b8);
        index = index.wrapping_add(1);
        cursor = cursor.wrapping_add(8);
        if index >= count {
            return;
        }
    }
}

// Ngi32.dll RVA 0x118d0, path vtable slot +0x10 (Resolve), __stdcall (this,
// path), RET 8. The object's buffer holding `path` when _access(path, 4)
// finds it, else the first directory + path that _access finds, else 0.
// The buffer grows (operator delete, then new of the length + 1) when the
// name is longer than its capacity; the next Resolve reuses it. Original
// quirk: the new buffer is not checked.
pub fn resolve_118d0(heap: &mut Heap, com: &mut impl ResFileCom, this: u32, path: u32) -> u32 {
    let length = string(heap, path, 0x118e2).len() as u32;
    if access_2a9be(heap, com, path, 4) == 0 {
        if length as i32 > heap.word(this.wrapping_add(0x14), 0x11900) as i32 {
            let old = heap.word(this.wrapping_add(0x10), 0x11905);
            delete_block(heap, com, old, 0x11909);
            let buffer = new_block(heap, com, length.wrapping_add(1), 0x11912);
            heap.set_word(this.wrapping_add(0x10), buffer, 0x1191a);
            heap.set_word(this.wrapping_add(0x14), length, 0x1191d);
        }
        let buffer = heap.word(this.wrapping_add(0x10), 0x11923);
        movs(heap, buffer, path, length.wrapping_add(1), 0x1192b, 0x11932);
        return heap.word(this.wrapping_add(0x10), 0x11934);
    }
    if heap.word(this.wrapping_add(8), 0x11941) == 0 {
        return 0;
    }
    let mut index = 0_u32;
    loop {
        let entries = heap.word(this.wrapping_add(0xc), 0x11954);
        let entry = entries.wrapping_add(index.wrapping_mul(8));
        let directory_length = heap.word(entry.wrapping_add(4), 0x1195b);
        let capacity = heap.word(this.wrapping_add(0x14), 0x11966);
        let total = length.wrapping_add(directory_length);
        if total as i32 > capacity as i32 {
            let old = heap.word(this.wrapping_add(0x10), 0x11970);
            delete_block(heap, com, old, 0x11974);
            let buffer = new_block(heap, com, total.wrapping_add(1), 0x1197d);
            heap.set_word(this.wrapping_add(0x10), buffer, 0x11985);
            heap.set_word(this.wrapping_add(0x14), total, 0x11988);
        }
        let directory = heap.word(entry, 0x1198b);
        let buffer = heap.word(this.wrapping_add(0x10), 0x1198d);
        movs(heap, buffer, directory, directory_length, 0x11997, 0x1199e);
        let buffer = heap.word(this.wrapping_add(0x10), 0x119a4);
        movs(
            heap,
            buffer.wrapping_add(directory_length),
            path,
            length.wrapping_add(1),
            0x119b4,
            0x119be,
        );
        if access_2a9be(heap, com, buffer, 4) == 0 {
            return heap.word(this.wrapping_add(0x10), 0x11934);
        }
        index = index.wrapping_add(1);
        if index >= heap.word(this.wrapping_add(8), 0x119d4) {
            return 0;
        }
    }
}

/// The NRes documents of the libraries whose directory slots run on
/// fparkan-nres: find by name 0x11e60 ([`NresDocument::find_by_lookup`]),
/// entry size 0x11f50, data pointer 0x11f80, find by type 0x11f20 and the
/// writable data pointer 0x11fc0. A document is the decoded view of a
/// library opened from a whole NRes file; for it the slot reads of
/// [this+4] and [this+0xc] are the header count and base + directory
/// offset. It is made on the first slot call on a library and made again
/// when the library's view is another one (the library was deleted and its
/// block reused). Raw-mode libraries and niOpenResInMem libraries are not
/// modelled.
#[derive(Clone, Debug, Default)]
pub struct LibraryDocuments {
    documents: BTreeMap<u32, (u32, Arc<[u8]>, NresDocument)>,
}

impl LibraryDocuments {
    // The document of the library at `this` for the slot at `slot`; `count`
    // and `directory` are the instructions reading [this+4] and [this+0xc].
    fn document(
        &mut self,
        heap: &Heap,
        this: u32,
        slot: u32,
        count: u32,
        directory: u32,
    ) -> &NresDocument {
        let count = heap.word(this.wrapping_add(4), count);
        let directory = heap.word(this.wrapping_add(0xc), directory);
        let base = heap.word(this.wrapping_add(8), slot);
        assert!(
            directory != this.wrapping_add(0x1c),
            "Ngi32.dll RVA {slot:#x}: slot on a raw-mode library is not modelled"
        );
        let Some(view) = heap.views.get(&base) else {
            panic!(
                "Ngi32.dll RVA {slot:#x}: slot on an in-memory library (base {base:#x} is not \
                 a view) is not modelled"
            );
        };
        let fresh = self
            .documents
            .get(&this)
            .is_some_and(|(at, bytes, _)| *at == base && Arc::ptr_eq(bytes, view));
        if !fresh {
            let document =
                decode(Arc::clone(view), ReadProfile::Compatible).unwrap_or_else(|error| {
                    panic!("Ngi32.dll RVA {slot:#x}: the library view at {base:#x}: {error}")
                });
            self.documents
                .insert(this, (base, Arc::clone(view), document));
        }
        let document = &self.documents[&this].2;
        assert!(
            document.entry_count() as u32 == count
                && base.wrapping_add(document.directory_offset()) == directory,
            "Ngi32.dll RVA {slot:#x}: library {this:#x} count {count:#x} directory \
             {directory:#x} differ from its view's header"
        );
        document
    }
}

// Ngi32.dll RVA 0x11e60, library vtable slot +0x0c, __stdcall (this,
// name), RET 8, on [`NresDocument::find_by_lookup`]: the entry index, or -1
// (also for a NULL name, which reads nothing of the library). The binary
// search follows the sort indices of the rows it visits; __strcmpi compares
// the name (left, read at 0x307d3) with the row's name at +0x14.
pub fn find_11e60(documents: &mut LibraryDocuments, heap: &Heap, this: u32, name: u32) -> u32 {
    if name == 0 {
        return u32::MAX;
    }
    let needle = string(heap, name, 0x307d3);
    documents
        .document(heap, this, 0x11e60, 0x11e75, 0x11e7f)
        .find_by_lookup(Some(&needle))
        .map_or(u32::MAX, |id| id.0)
}

// Ngi32.dll RVA 0x11f50, library vtable slot +0x10, __stdcall (this,
// index), RET 8, on [`NresDocument::entry_size`]: -1 for an index outside
// the directory.
pub fn entry_size_11f50(
    documents: &mut LibraryDocuments,
    heap: &Heap,
    this: u32,
    index: u32,
) -> u32 {
    documents
        .document(heap, this, 0x11f50, 0x11f58, 0x11f61)
        .entry_size(EntryId(index))
}

// Ngi32.dll RVA 0x11f80, library vtable slot +0x18, __stdcall (this,
// index, touch), RET 0xc, on [`NresDocument::payload_offset`]: the entry's
// data pointer ([this+8] + data offset, `ADD ESI,EDX` @0x11fa4), or 0 for
// an index outside the directory. A non-zero `touch` reads the data's
// pages (0x197d0).
pub fn data_11f80(
    documents: &mut LibraryDocuments,
    heap: &Heap,
    this: u32,
    index: u32,
    touch: u32,
) -> u32 {
    let offset = documents
        .document(heap, this, 0x11f80, 0x11f88, 0x11f91)
        .payload_offset(EntryId(index), touch);
    offset.map_or(0, |offset| {
        heap.word(this.wrapping_add(8), 0x11f99)
            .wrapping_add(offset)
    })
}

/// Ngi32.dll RVA 0xdf80, library slot +0x14. The same body returns
/// a count for tables 0x316f0 and 0x318e4. It never follows the pointer.
pub fn directory_df80(heap: &Heap, this: u32) -> u32 {
    heap.word(this.wrapping_add(0xc), 0xdf84)
}

// Ngi32.dll RVA 0x12010, library slot +0x1c, __stdcall (this, index, dst).
pub fn copy_entry_12010(
    heap: &mut Heap,
    data: &CtorData,
    stack: &mut X87Stack,
    this: u32,
    index: u32,
    dst: u32,
) -> u32 {
    let count = heap.word(this.wrapping_add(4), 0x12018);
    if (index as i32) >= (count as i32) || (index as i32) < 0 {
        return 0;
    }
    let directory = heap.word(this.wrapping_add(0xc), 0x12021);
    let row = directory.wrapping_add(index.wrapping_shl(6));
    let size = u32::from_le_bytes(heap.read::<4>(row.wrapping_add(0xc), 0x12029));
    let offset = u32::from_le_bytes(heap.read::<4>(row.wrapping_add(0x38), 0x1202c));
    let source = heap
        .word(this.wrapping_add(8), 0x12030)
        .wrapping_add(offset);
    const COPY: usize = (0x3a1b8 - 0x3a058) / 4;
    match data.dispatch[COPY] {
        0x1002_6070 => {
            super::fast::copy_offset_26070(heap, dst, 0, source, size);
        }
        0x1001_e5d0 => {
            super::fast::copy_offset_1e5d0_memory(heap, dst, 0, source, size, stack);
        }
        va => panic!("Ngi32.dll RVA 0x1203d: call to {va:#x}, which is not ported"),
    }
    match data.dispatch[super::texture_object::FINISH_ROWS] {
        super::texture_object::EMMS_HELPER => {
            super::rows::finish(stack, 0);
        }
        super::texture_object::NO_EMMS => {}
        va => panic!("Ngi32.dll RVA 0x12043: call to {va:#x}, which is not ported"),
    }
    1
}

#[cfg(test)]
mod copy_entry_tests;

#[cfg(test)]
mod copy_fault11_tests;

// Ngi32.dll RVA 0x11f20, library vtable slot +0x20, __stdcall (this,
// type), RET 8, on [`NresDocument::find_type`]: the first entry of the
// type in directory order, or -1.
pub fn find_type_11f20(documents: &mut LibraryDocuments, heap: &Heap, this: u32, kind: u32) -> u32 {
    documents
        .document(heap, this, 0x11f20, 0x11f24, 0x11f2e)
        .find_type(kind)
        .map_or(u32::MAX, |id| id.0)
}

// Ngi32.dll RVA 0x11fc0, library vtable slot +0x24, __stdcall (this,
// index, touch), RET 0xc, on [`NresDocument::writable_payload_offset`]
// with the byte [this+0x64] (0x11fd1): as 0x11f80, but 0 for a library
// that is not writable.
pub fn writable_data_11fc0(
    documents: &mut LibraryDocuments,
    heap: &Heap,
    this: u32,
    index: u32,
    touch: u32,
) -> u32 {
    let document = documents.document(heap, this, 0x11fc0, 0x11fc8, 0x11fd8);
    // The byte is read only for an index inside the directory (0x11fcb,
    // 0x11fcf).
    let inside = (index as i32) < document.entry_count() as i32 && index as i32 >= 0;
    let flag = if inside {
        heap.byte(this.wrapping_add(0x64), 0x11fd1)
    } else {
        0
    };
    let offset = document.writable_payload_offset(EntryId(index), touch, flag);
    offset.map_or(0, |offset| {
        heap.word(this.wrapping_add(8), 0x11fe0)
            .wrapping_add(offset)
    })
}

#[test]
fn directory_df80_returns_the_raw_field_for_all_three_tables() {
    // GOG Ngi32.dll 0xdf80, s7m25-directory.cpp. Slots +0x28, +0x14, +8.
    let mut heap = Heap::default();
    for table in [0x1003_16f0, LIBRARY_VTABLE, 0x1003_18e4] {
        for bits in [0, 1, 0x0964_41f8, 0x8000_0000, u32::MAX] {
            let fields = [table, 0xa567_bccd, 0x1255_2334, bits, 0xaabb_ccdd];
            heap.blocks.insert(0x3a87_1000, fields.to_vec());
            assert_eq!(directory_df80(&heap, 0x3a87_1000), bits);
            assert_eq!(heap.blocks[&0x3a87_1000], fields);
        }
    }
}
