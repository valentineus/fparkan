//! The kernel32 and winmm calls of the Ngi32.dll resource files
//! ([`ResFileCom`], and CreateFileA / CloseHandle of
//! [`fparkan_x87::ngi32::construct::CtorCom`]) on the
//! [`Dx7`] object model: niOpenResFileEx 0x11a80 opens, reads the header of
//! and maps a game file read-only; Resolve 0x118d0 asks _access 0x2a9be
//! whether a file exists.
//!
//! The files come from an [`NgiFiles`] source the application installs
//! (the game's file system). Only the forms the game's callers make are
//! answered: CreateFileA read-only (GENERIC_READ, FILE_SHARE_READ,
//! OPEN_EXISTING, FILE_FLAG_RANDOM_ACCESS: flags 0), CreateFileMappingA
//! PAGE_READONLY of the whole file, MapViewOfFile FILE_MAP_READ of the
//! whole mapping, relative names. Anything else stops with the Ngi32 RVA
//! of the call.
//!
//! GetFileAttributesA answers the attributes the source gives
//! ([`NgiFiles::attributes`]). A missing file answers 0xffffffff with
//! GetLastError ERROR_FILE_NOT_FOUND (2), as Windows does for a missing
//! file in an existing directory.

use std::collections::BTreeMap;
use std::sync::Arc;

use fparkan_x87::ngi32::driver::Heap;
use fparkan_x87::ngi32::resfile::ResFileCom;

use super::dx7::Dx7;

/// The game files niOpenResFileEx and _access see, by the relative name
/// Ngi32 passes (without its NUL, as the caller spelled it).
pub trait NgiFiles: Send + Sync {
    /// The whole file, or `None` when there is no such file.
    fn read(&self, name: &[u8]) -> Option<Arc<[u8]>>;
    /// The file attributes GetFileAttributesA gives for the name
    /// (FILE_ATTRIBUTE_DIRECTORY 0x10 for a directory, say), or `None` when
    /// there is no such file or directory. It does not read the file.
    fn attributes(&self, name: &[u8]) -> Option<u32>;
}

/// The timeGetTime clock: milliseconds, wrapping at 2^32.
pub type NgiClock = Arc<dyn Fn() -> u32 + Send + Sync>;

/// INVALID_HANDLE_VALUE.
const INVALID_HANDLE: u32 = u32::MAX;
/// GENERIC_READ.
const GENERIC_READ: u32 = 0x8000_0000;
/// FILE_SHARE_READ.
const FILE_SHARE_READ: u32 = 1;
/// OPEN_EXISTING.
const OPEN_EXISTING: u32 = 3;
/// FILE_FLAG_RANDOM_ACCESS (0x11a80 with flags bit 0 clear).
const RANDOM_ACCESS: u32 = 0x1000_0000;
/// PAGE_READONLY.
const PAGE_READONLY: u32 = 2;
/// FILE_MAP_READ.
const FILE_MAP_READ: u32 = 4;
/// ERROR_FILE_NOT_FOUND.
const FILE_NOT_FOUND: u32 = 2;
/// ERROR_INVALID_HANDLE.
const INVALID_HANDLE_ERROR: u32 = 6;
/// ERROR_FILE_INVALID: CreateFileMappingA of an empty file.
const FILE_INVALID: u32 = 1006;
/// The mailslot of the 0x2a10 error branch.
const MAILSLOT: &[u8] = b"\\\\.\\mailslot\\ndebug";

/// First file or mapping handle. The CRT blocks of [`Dx7`] start at
/// 0x0a000000 and its COM handles at 0x0b000000; these are never mapped.
const FIRST_HANDLE: u32 = 0x0c00_0000;
/// First address of the file views. The views stay below [`VIEWS_END`].
const FIRST_VIEW: u32 = 0x4000_0000;
/// End of the address range of the file views.
const VIEWS_END: u32 = 0x5000_0000;
/// MapViewOfFile allocation granularity.
const VIEW_GRANULARITY: u32 = 0x1_0000;

/// A kernel object the model handed out.
enum Object {
    /// A file opened read-only, at `position`.
    File { bytes: Arc<[u8]>, position: u32 },
    /// A read-only mapping of a whole file.
    Mapping { bytes: Arc<[u8]> },
}

/// The file state of [`Dx7`]: the source, the clock, the open handles, the
/// next view address and the thread's last error.
pub(super) struct Files {
    source: Option<Arc<dyn NgiFiles>>,
    clock: Option<NgiClock>,
    objects: BTreeMap<u32, Object>,
    next_handle: u32,
    next_view: u32,
    last_error: u32,
}

impl Files {
    pub(super) fn new() -> Self {
        Self {
            source: None,
            clock: None,
            objects: BTreeMap::new(),
            next_handle: FIRST_HANDLE,
            next_view: FIRST_VIEW,
            last_error: 0,
        }
    }

    /// Installs the game files.
    pub(super) fn set_source(&mut self, source: Arc<dyn NgiFiles>) {
        self.source = Some(source);
    }

    /// Installs the timeGetTime clock.
    pub(super) fn set_clock(&mut self, clock: NgiClock) {
        self.clock = Some(clock);
    }

    pub(super) fn source(&self, rva: u32) -> &dyn NgiFiles {
        self.source
            .as_deref()
            .unwrap_or_else(|| panic!("Ngi32.dll RVA {rva:#x}: no game file source is installed"))
    }

    fn handle(&mut self, object: Object) -> u32 {
        let handle = self.next_handle;
        self.next_handle += 4;
        self.objects.insert(handle, object);
        handle
    }

    /// CreateFileA of the read-only form.
    fn open(&mut self, name: &[u8]) -> u32 {
        relative(name, 0x11bb1, "CreateFileA");
        match self.source(0x11bb1).read(name) {
            Some(bytes) => self.handle(Object::File { bytes, position: 0 }),
            None => {
                self.last_error = FILE_NOT_FOUND;
                INVALID_HANDLE
            }
        }
    }

    /// CloseHandle of a file or mapping handle; `None` for another handle.
    fn close(&mut self, handle: u32) -> Option<u32> {
        self.objects.remove(&handle).map(|_| 1)
    }

    /// Maps `bytes` read-only into `heap` at the next free 64 KiB-aligned
    /// address from 0x40000000 and returns the base.
    fn map(&mut self, heap: &mut Heap, bytes: Arc<[u8]>) -> u32 {
        let base = self.next_view;
        let size = u32::try_from(bytes.len())
            .ok()
            .and_then(|len| len.checked_next_multiple_of(VIEW_GRANULARITY))
            .filter(|&size| size != 0 && base.checked_add(size).is_some_and(|end| end <= VIEWS_END))
            .unwrap_or_else(|| {
                panic!(
                    "Ngi32.dll RVA 0x31070: MapViewOfFile: no room for a view of {:#x} bytes \
                     at {base:#x}",
                    bytes.len()
                )
            });
        heap.map_view(base, bytes);
        self.next_view = base + size;
        base
    }
}

// A name the model answers: relative, without a drive or a leading '\' or
// '/' (Win32 takes both as the root of the current drive).
fn relative(name: &[u8], rva: u32, call: &str) {
    assert!(
        !name.contains(&b':') && !matches!(name.first(), Some(b'\\' | b'/')),
        "Ngi32.dll RVA {rva:#x}: {call} of the absolute name {:?} is not modelled",
        String::from_utf8_lossy(name)
    );
}

impl Dx7 {
    /// CreateFileA (IAT 0x31040): the read-only form of niOpenResFileEx
    /// 0x11a80 @0x11bb1. The mailslot of the 0x2a10 error branch is that
    /// branch's stop.
    pub(super) fn files_create_file_a(
        &mut self,
        name: &[u8],
        form: (u32, u32, u32, u32, u32, u32),
    ) -> u32 {
        if form
            == (
                GENERIC_READ,
                FILE_SHARE_READ,
                0,
                OPEN_EXISTING,
                RANDOM_ACCESS,
                0,
            )
        {
            return self.files.open(name);
        }
        if name == MAILSLOT {
            panic!(
                "Ngi32.dll RVA 0x2a10 error branch: not answered (malloc does not fail in the \
                 adapter)"
            );
        }
        panic!(
            "Ngi32.dll RVA 0x11bb1: CreateFileA {:?} with access {:#x}, share {:#x}, \
             security {:#x}, disposition {:#x}, attributes {:#x}, template {:#x} is not \
             modelled",
            String::from_utf8_lossy(name),
            form.0,
            form.1,
            form.2,
            form.3,
            form.4,
            form.5
        )
    }

    /// CloseHandle (IAT 0x31038) of a file or mapping handle.
    pub(super) fn files_close_handle(&mut self, handle: u32) -> u32 {
        self.files.close(handle).unwrap_or_else(|| {
            panic!(
                "Ngi32.dll RVA 0x31038: CloseHandle of {handle:#x}, not a handle the model \
                 handed out"
            )
        })
    }

    /// Installs the game files of niOpenResFileEx and _access.
    pub(super) fn set_files(&mut self, source: Arc<dyn NgiFiles>) {
        self.files.set_source(source);
    }

    /// Installs the clock of timeGetTime.
    pub(super) fn set_clock(&mut self, clock: NgiClock) {
        self.files.set_clock(clock);
    }
}

impl ResFileCom for Dx7 {
    fn get_file_size(&mut self, file: u32, high: u32) -> u32 {
        assert_eq!(
            high, 0,
            "Ngi32.dll RVA 0x11bc5: GetFileSize with lpFileSizeHigh is not modelled"
        );
        match self.files.objects.get(&file) {
            Some(Object::File { bytes, .. }) => bytes.len() as u32,
            _ => panic!("Ngi32.dll RVA 0x11bc5: GetFileSize of {file:#x}, not a file handle"),
        }
    }

    fn read_file(
        &mut self,
        file: u32,
        buffer: &mut [u8; 16],
        count: u32,
        read: &mut u32,
        overlapped: u32,
    ) -> u32 {
        assert!(
            overlapped == 0 && count as usize <= buffer.len(),
            "Ngi32.dll RVA 0x11c0a: ReadFile of {count:#x} bytes, overlapped {overlapped:#x} \
             is not modelled"
        );
        let Some(Object::File { bytes, position }) = self.files.objects.get_mut(&file) else {
            panic!("Ngi32.dll RVA 0x11c0a: ReadFile of {file:#x}, not a file handle");
        };
        let start = (*position as usize).min(bytes.len());
        let n = (count as usize).min(bytes.len() - start);
        buffer[..n].copy_from_slice(&bytes[start..start + n]);
        *position += n as u32;
        *read = n as u32;
        1
    }

    fn create_file_mapping_a(
        &mut self,
        file: u32,
        security: u32,
        protect: u32,
        high: u32,
        low: u32,
        name: u32,
    ) -> u32 {
        assert!(
            (security, protect, high, low, name) == (0, PAGE_READONLY, 0, 0, 0),
            "Ngi32.dll RVA 0x11c5e: CreateFileMappingA with security {security:#x}, protect \
             {protect:#x}, size {high:#x}:{low:#x}, name {name:#x} is not modelled"
        );
        let bytes = match self.files.objects.get(&file) {
            Some(Object::File { bytes, .. }) => Arc::clone(bytes),
            _ => panic!("Ngi32.dll RVA 0x11c5e: CreateFileMappingA of {file:#x}, not a file"),
        };
        if bytes.is_empty() {
            // A mapping of an empty file fails with NULL.
            self.files.last_error = FILE_INVALID;
            return 0;
        }
        self.files.handle(Object::Mapping { bytes })
    }

    fn map_view_of_file(
        &mut self,
        heap: &mut Heap,
        mapping: u32,
        access: u32,
        high: u32,
        low: u32,
        bytes: u32,
    ) -> u32 {
        assert!(
            (access, high, low, bytes) == (FILE_MAP_READ, 0, 0, 0),
            "Ngi32.dll RVA 0x11c85: MapViewOfFile with access {access:#x}, offset \
             {high:#x}:{low:#x}, {bytes:#x} bytes is not modelled"
        );
        match self.files.objects.get(&mapping) {
            Some(Object::Mapping { bytes }) => {
                let bytes = Arc::clone(bytes);
                self.files.map(heap, bytes)
            }
            Some(Object::File { .. }) => {
                panic!("Ngi32.dll RVA 0x11c85: MapViewOfFile of the file handle {mapping:#x}")
            }
            None => {
                // MapViewOfFile(NULL) after a failed CreateFileMappingA.
                self.files.last_error = INVALID_HANDLE_ERROR;
                0
            }
        }
    }

    fn unmap_view_of_file(&mut self, heap: &mut Heap, base: u32) -> u32 {
        heap.unmap_view(base, 0x3106c);
        1
    }

    fn time_get_time(&mut self) -> u32 {
        let clock =
            self.files.clock.as_ref().unwrap_or_else(|| {
                panic!("Ngi32.dll RVA 0x31194: timeGetTime: no clock is installed")
            });
        clock()
    }

    fn get_file_attributes_a(&mut self, name: &[u8]) -> u32 {
        relative(name, 0x2a9c2, "GetFileAttributesA");
        self.files
            .source(0x2a9c2)
            .attributes(name)
            .unwrap_or_else(|| {
                self.files.last_error = FILE_NOT_FOUND;
                u32::MAX
            })
    }

    fn get_last_error(&mut self) -> u32 {
        self.files.last_error
    }
}
