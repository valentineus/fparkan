//! The Ngi32, World3D and CRT calls made while loading or releasing an ArealMap.

use fparkan_world::registry::get_ig_object;
use fparkan_world::registry::{class_objects_7a00, get_queue_5230, QueuePlayer};
use fparkan_x87::arealmap::area_record::links::SystemAreaLinkHost;
use fparkan_x87::arealmap::arrays::player_rows::{PlayerRowCall, PlayerRowMemory};
use fparkan_x87::arealmap::arrays::system_areas::SystemAreaMemory;
use fparkan_x87::arealmap::scene::query_system_20c60;
use fparkan_x87::arealmap::system_factory::{
    create_system_14440, SystemFactoryCall, SystemFactoryHost,
};
use fparkan_x87::arealmap::system_grid::SystemGridHost;
use fparkan_x87::arealmap::system_labels::{AreaReference, LabelError, SystemLabelHost};
use fparkan_x87::arealmap::system_objects::{system_zone_21020, SystemZoneHost};
use fparkan_x87::arealmap::system_owner::{
    construct_system_1cfb0, delete_system_24cd0, load_build_dat_1d34e, release_system_20d80,
    BuildDatHost, SystemReleaseHost,
};
use fparkan_x87::arealmap::system_resource::{
    load_system_1e0d0, SystemExceptionFormatHost, SystemExceptionFrame, SystemLoadCall,
    SystemLoadError, SystemLoadHost, SystemResourceHost,
};
use fparkan_x87::ngi32::construct::{free_block, malloc_block, CtorCom, CtorData};
use fparkan_x87::ngi32::driver::{delete_block, delete_block_with_result, new_block, Heap};
use fparkan_x87::ngi32::resfile::{
    copy_entry_12010, data_11f80, directory_df80, find_type_11f20, open_res_file_11a70,
    release_12060, LibraryDocuments, ResFileCom, ResFiles, LIBRARY_VTABLE,
};
use fparkan_x87::X87Stack;

use super::{system_globals, Dx7, Ngi};

#[cfg(test)]
mod copy_entry_live_tests;
#[path = "system_log_host.rs"]
mod system_log_host;
mod world_zone;

pub(super) fn initialize_world_zone_tables(heap: &mut Heap) {
    world_zone::initialize_tables(heap);
}
use system_log_host::GameLogHost;

pub(super) const IMAGE: u32 = 0x1000_0000;

// Stack storage belongs to the caller. It exists only during the factory call.
const FRAME: u32 = 0x5ffd_1000;
const FRAME_BYTES: usize = 0xd80;
const ROW_CALL: PlayerRowCall = PlayerRowCall {
    image: IMAGE,
    exception: FRAME,
    seh: u32::MAX,
};
const FACTORY_CALL: SystemFactoryCall = SystemFactoryCall {
    load: SystemLoadCall {
        rows: ROW_CALL,
        grid_exception: FRAME + 0x110,
        cursor_slot: FRAME + 0x220,
        log_number_slot: FRAME + 0x228,
        link_scratch: FRAME + 0x230,
        label_scratch: FRAME + 0x240,
        exception_frame: SystemExceptionFrame {
            object: FRAME + 0x250,
            summary: FRAME + 0x360,
            detail: FRAME + 0x560,
        },
    },
    exception_frame: SystemExceptionFrame {
        object: FRAME + 0x760,
        summary: FRAME + 0x870,
        detail: FRAME + 0xa70,
    },
};

impl Ngi {
    pub(super) fn with_system_host<T>(
        &mut self,
        dx7: &mut Dx7,
        run: impl FnOnce(&mut Heap, &mut X87Stack, &mut SystemHost<'_>) -> T,
    ) -> T {
        let mut host = SystemHost {
            dx7,
            files: &mut self.res_files,
            documents: &mut self.documents,
            data: &self.data,
            classes: &self.classes_3a758,
            world_groups: &self.groups_1554a8,
            world_diagnostic: &mut self.world_diagnostic_13d520,
            queue: self.queue_7951f0,
            queue_count: self.queue_count_7951d0,
            net_player: &self.queue_player,
            errno: &mut self.terrain_buffers.errno_73b9c,
            call: ROW_CALL,
            build_file: None,
            trace_world_zone: std::env::var_os("FPARKAN_TRACE_TERRAIN_QUEUE").as_deref()
                == Some(std::ffi::OsStr::new("1")),
        };
        run(&mut self.heap, &mut self.terrain_view.stack, &mut host)
    }

    // Terrain.dll RVA 0xee25..0xee3a, create and query the owned ArealMap.
    pub(super) fn bind_landscape_system_ee25(
        &mut self,
        dx7: &mut Dx7,
        base: u32,
        name: u32,
        scene: u32,
    ) {
        system_globals::initialize(&mut self.heap);
        assert!((0..FRAME_BYTES as u32).all(|offset| !self.heap.mapped(FRAME + offset)));
        self.heap.blocks.insert(FRAME, vec![0; FRAME_BYTES / 4]);
        let result = self.with_system_host(dx7, |heap, stack, host| {
            create_system_14440(heap, stack, 0, name, scene, FACTORY_CALL, host)
        });
        self.heap
            .blocks
            .remove(&FRAME)
            .expect("ArealMap caller frame");
        let secondary =
            result.unwrap_or_else(|error| panic!("ArealMap.dll RVA 0x14440: {error:?}"));
        assert_ne!(
            secondary, 0,
            "Terrain.dll RVA 0xee2a: null System interface"
        );
        assert_eq!(
            self.heap.word(secondary, 0xee2a),
            IMAGE + 0x397f8,
            "Terrain.dll RVA 0xee3a: unknown System interface"
        );
        let output = base.wrapping_add(0x7bec);
        let result = query_system_20c60(&mut self.heap, secondary, 0x302, output);
        assert_ne!(result, 0, "Terrain.dll RVA 0xee4f: System query failed");
    }

    // Terrain.dll RVA 0x100a8, release the primary System interface.
    pub(super) fn release_landscape_system_100a8(&mut self, dx7: &mut Dx7, scene: u32) {
        let system = self.heap.word(scene.wrapping_add(0x7be8), 0x100a0);
        assert_eq!(
            self.heap.word(system, 0x100a6),
            IMAGE + 0x39810,
            "Terrain.dll RVA 0x100a8: unknown System owner"
        );
        self.with_system_host(dx7, |heap, _, host| {
            release_system_20d80(heap, system, IMAGE, host)
        });
    }
}

pub(super) struct SystemHost<'a> {
    pub dx7: &'a mut Dx7,
    pub files: &'a mut ResFiles,
    pub documents: &'a mut LibraryDocuments,
    pub data: &'a CtorData,
    pub classes: &'a [u32],
    pub world_groups: &'a [u32],
    pub world_diagnostic: &'a mut [u8; 128],
    pub queue: u32,
    pub queue_count: u32,
    pub net_player: &'a QueuePlayer,
    pub errno: &'a mut u32,
    pub call: PlayerRowCall,
    pub build_file: Option<BuildFile>,
    trace_world_zone: bool,
}

impl SystemZoneHost for SystemHost<'_> {
    fn get_object(
        &mut self,
        _heap: &mut Heap,
        _: u32,
        method: u32,
        id: u32,
        site: u32,
    ) -> Result<u32, LabelError> {
        if method != 0x1000_7860 {
            return Err(LabelError::Unported(site));
        }
        let object = get_ig_object(self.world_groups, id, self.world_diagnostic);
        if self.trace_world_zone {
            eprintln!("ngi32_coverage system_zone_21020 get id={id:08x} object={object:08x}");
        }
        Ok(object)
    }

    fn query(
        &mut self,
        heap: &mut Heap,
        object: u32,
        method: u32,
        iid: u32,
        out: &mut u32,
        site: u32,
    ) -> Result<u32, LabelError> {
        let before = self.trace_world_zone.then(|| *out);
        let result = world_zone::query(heap, object, method, iid, out, site);
        if let Some(before) = before {
            eprintln!("ngi32_coverage system_zone_21020 query object={object:08x} method={method:08x} iid={iid:08x} before={before:08x} out={out:08x} result={result:?}");
        }
        result
    }
}

impl SystemHost<'_> {
    pub(super) fn log_number_value(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        logger: u32,
        value: u32,
    ) -> u32 {
        GameLogHost(self.call).number_value(heap, stack, logger, value)
    }
}

#[cfg(test)]
mod link_log_tests;

#[cfg(test)]
mod delete_tests;

#[cfg(test)]
mod world_diagnostic_tests;

#[cfg(test)]
mod world_zone_tests;

pub(super) struct BuildFile {
    handle: u32,
    pending: Option<u8>,
    eof: bool,
}

impl SystemHost<'_> {
    fn read_raw_build_byte(&mut self, file: u32) -> Option<u8> {
        let mut buffer = [0; 16];
        let mut count = 0;
        let ok = self.dx7.read_file(file, &mut buffer, 1, &mut count, 0);
        (ok != 0 && count != 0).then_some(buffer[0])
    }
}

// The formats used by the MException handler pass only %d and %s to 0x2e460.
// Read through the emulated address space, including the terminating bytes.
fn format_exception_text(
    heap: &mut Heap,
    destination: u32,
    format: u32,
    arguments: &[u32],
    site: u32,
) {
    let mut input = format;
    let mut output = destination;
    let mut argument = arguments.iter();
    loop {
        let byte = heap.byte(input, site);
        input = input.wrapping_add(1);
        match byte {
            0 => {
                heap.set_byte(output, 0, site);
                return;
            }
            b'%' => {
                let specifier = heap.byte(input, site);
                input = input.wrapping_add(1);
                match specifier {
                    b'%' => {
                        heap.set_byte(output, b'%', site);
                        output = output.wrapping_add(1);
                    }
                    b'd' => {
                        let value = *argument.next().expect("ArealMap 0x2e460: missing %d");
                        for byte in (value as i32).to_string().bytes() {
                            heap.set_byte(output, byte, site);
                            output = output.wrapping_add(1);
                        }
                    }
                    b's' => {
                        let mut source = *argument.next().expect("ArealMap 0x2e460: missing %s");
                        loop {
                            let byte = heap.byte(source, site);
                            if byte == 0 {
                                break;
                            }
                            heap.set_byte(output, byte, site);
                            source = source.wrapping_add(1);
                            output = output.wrapping_add(1);
                        }
                    }
                    _ => panic!("ArealMap.dll RVA {site:#x}: unsupported CRT format %{specifier}"),
                }
            }
            _ => {
                heap.set_byte(output, byte, site);
                output = output.wrapping_add(1);
            }
        }
    }
}

// ArealMap.dll 0x2d360 and 0x2ced0 copy the formatting state through
// the logger's +4 stream pointer, including the terminating byte.
fn copy_log_state(heap: &mut Heap, source: u32, target: u32, current: u32, site: u32) {
    let mut offset = 0x1c;
    loop {
        let byte = heap.byte(source.wrapping_add(offset), site);
        heap.set_byte(target.wrapping_add(offset), byte, site);
        offset = offset.wrapping_add(1);
        if byte == 0 {
            break;
        }
    }
    for offset in [0x120, 0x124] {
        let value = heap.word(source.wrapping_add(offset), site);
        heap.set_word(target.wrapping_add(offset), value, site);
    }
    heap.set_word(source.wrapping_add(0x128), current, site);
    heap.set_word(target.wrapping_add(0x128), current, site);
    for offset in [0x12c, 8] {
        let value = heap.word(source.wrapping_add(offset), site);
        heap.set_word(target.wrapping_add(offset), value, site);
    }
}

pub(super) fn log_insert(heap: &mut Heap, stream: u32, site: u32) -> u32 {
    // The stock logger has no output destination. Its stream is disabled after
    // 0x2d360 copies the logger's zero +0x120 field.
    if heap.word(stream.wrapping_add(0x120), site) != 0 {
        let current = heap.word(stream.wrapping_add(0x128), site) as i32;
        let limit = heap.word(stream.wrapping_add(0x124), site) as i32;
        assert!(
            current > limit,
            "ArealMap.dll RVA {site:#x}: enabled log stream is unported"
        );
    }
    let target = heap.word(stream.wrapping_add(4), site);
    if target == 0 {
        return stream;
    }
    let current = heap.word(stream.wrapping_add(0x12c), site);
    copy_log_state(heap, stream, target, current, site);
    target
}

// The label and link paths still use their own stackless logging interface.
fn legacy_log_stream(heap: &mut Heap, owner: u32, argument: u32, site: u32) -> u32 {
    let stream = heap.word(owner.wrapping_add(4), site);
    if stream == 0 {
        return owner;
    }
    copy_log_state(heap, owner, stream, argument, site);
    if heap.word(owner.wrapping_add(0x120), site) != 0 {
        let limit = heap.word(owner.wrapping_add(0x124), site) as i32;
        assert!(
            argument as i32 > limit,
            "ArealMap.dll RVA {site:#x}: enabled logger is unported"
        );
    }
    stream
}

impl SystemExceptionFormatHost for SystemHost<'_> {
    fn format_2e460(
        &mut self,
        heap: &mut Heap,
        destination: u32,
        format: u32,
        arguments: &[u32],
        site: u32,
    ) {
        format_exception_text(heap, destination, format, arguments, site);
    }
}

impl BuildDatHost for SystemHost<'_> {
    fn open_build_dat(&mut self, _: &mut Heap, name: u32, mode: u32, site: u32) -> u32 {
        assert_eq!(
            (name, mode),
            (IMAGE + 0x3e64c, IMAGE + 0x3e648),
            "ArealMap.dll RVA {site:#x}: BuildDat open"
        );
        assert!(
            self.build_file.is_none(),
            "ArealMap.dll RVA {site:#x}: BuildDat already open"
        );
        let handle = self
            .dx7
            .files_create_file_a(b"BuildDat.lst", (0x8000_0000, 1, 0, 3, 0x1000_0000, 0));
        if handle == u32::MAX {
            return 0;
        }
        self.build_file = Some(BuildFile {
            handle,
            pending: None,
            eof: false,
        });
        handle
    }

    fn read_build_dat(&mut self, _: &mut Heap, file: u32, site: u32) -> Option<u8> {
        let state = self
            .build_file
            .as_mut()
            .expect("ArealMap.dll: BuildDat is closed");
        assert_eq!(
            state.handle, file,
            "ArealMap.dll RVA {site:#x}: BuildDat handle"
        );
        if state.eof {
            return None;
        }
        let first = state
            .pending
            .take()
            .or_else(|| self.read_raw_build_byte(file));
        match first {
            None | Some(0x1a) => {
                self.build_file.as_mut().unwrap().eof = true;
                None
            }
            Some(b'\r') => match self.read_raw_build_byte(file) {
                Some(b'\n') => Some(b'\n'),
                other => {
                    self.build_file.as_mut().unwrap().pending = other;
                    Some(b'\r')
                }
            },
            other => other,
        }
    }

    fn close_build_dat(&mut self, _: &mut Heap, file: u32, site: u32) {
        let state = self
            .build_file
            .take()
            .expect("ArealMap.dll: BuildDat is closed");
        assert_eq!(
            state.handle, file,
            "ArealMap.dll RVA {site:#x}: BuildDat handle"
        );
        self.dx7.close_handle(file);
    }

    fn build_dat_error(&mut self, heap: &mut Heap, message: u32, site: u32) {
        SystemResourceHost::process_error(self, heap, message, site);
    }
}

impl PlayerRowMemory for SystemHost<'_> {
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, site: u32) -> u32 {
        new_block(heap, self.dx7, bytes, site)
    }

    fn delete(&mut self, heap: &mut Heap, address: u32, site: u32) -> u32 {
        assert_ne!(
            address, 0,
            "ArealMap.dll RVA {site:#x}: null delete preserves incoming EAX"
        );
        // ArealMap's mode 1 returns HeapFree's BOOL. Only live blocks reach
        // this boundary, and removing the block represents a successful free.
        u32::from(delete_block_with_result(heap, self.dx7, address))
    }
}

impl SystemAreaMemory for SystemHost<'_> {
    fn release_aux(
        &mut self,
        _: &mut Heap,
        address: u32,
        vtable: u32,
        flags: u32,
        site: u32,
    ) -> u32 {
        panic!("ArealMap.dll RVA {site:#x}: unported auxiliary {address:#x} vtable {vtable:#x}, flags {flags:#x}")
    }
}

impl SystemResourceHost for SystemHost<'_> {
    fn open_map(&mut self, heap: &mut Heap, name: u32, _: u32) -> u32 {
        open_res_file_11a70(self.files, heap, self.dx7, name)
    }

    fn find_type(
        &mut self,
        heap: &mut Heap,
        library: u32,
        table: u32,
        kind: u32,
        site: u32,
    ) -> u32 {
        assert_eq!(
            table, LIBRARY_VTABLE,
            "ArealMap.dll RVA {site:#x}: library vtable"
        );
        find_type_11f20(self.documents, heap, library, kind)
    }

    fn data(
        &mut self,
        heap: &mut Heap,
        library: u32,
        table: u32,
        index: u32,
        flags: u32,
        site: u32,
    ) -> u32 {
        assert_eq!(
            table, LIBRARY_VTABLE,
            "ArealMap.dll RVA {site:#x}: library vtable"
        );
        data_11f80(self.documents, heap, library, index, flags)
    }

    fn directory(&mut self, heap: &mut Heap, library: u32, table: u32, site: u32) -> u32 {
        assert_eq!(
            table, LIBRARY_VTABLE,
            "ArealMap.dll RVA {site:#x}: library vtable"
        );
        directory_df80(heap, library)
    }

    fn malloc_payload(&mut self, heap: &mut Heap, bytes: u32, site: u32) -> u32 {
        malloc_block(heap, self.dx7, bytes, site)
    }

    fn free_payload(&mut self, heap: &mut Heap, payload: u32, site: u32) {
        free_block(heap, self.dx7, payload, site);
    }

    fn copy_entry(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        library: u32,
        table: u32,
        index: u32,
        destination: u32,
        site: u32,
    ) -> u32 {
        assert_eq!(
            table, LIBRARY_VTABLE,
            "ArealMap.dll RVA {site:#x}: library vtable"
        );
        #[cfg(test)]
        let capture =
            copy_entry_live_tests::before(heap, self.data, stack, library, index, destination);
        let result = copy_entry_12010(heap, self.data, stack, library, index, destination);
        #[cfg(test)]
        copy_entry_live_tests::after(capture, heap, stack, result);
        result
    }

    fn close_map(&mut self, heap: &mut Heap, library: u32, table: u32, site: u32) {
        assert_eq!(
            table, LIBRARY_VTABLE,
            "ArealMap.dll RVA {site:#x}: library vtable"
        );
        release_12060(self.files, heap, self.dx7, library);
    }

    fn release_configuration(&mut self, _: &mut Heap, owner: u32, table: u32, site: u32) {
        panic!("ArealMap.dll RVA {site:#x}: unported configuration {owner:#x} vtable {table:#x}");
    }

    fn log_stream(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        owner: u32,
        argument: u32,
        _: u32,
    ) -> u32 {
        GameLogHost(self.call).stream(heap, stack, owner, argument)
    }

    fn log_string(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        stream: u32,
        text: u32,
        _: u32,
    ) {
        GameLogHost(self.call).text(heap, stack, stream, text);
    }

    fn process_error(&mut self, _: &mut Heap, message: u32, site: u32) {
        panic!("ArealMap.dll RVA {site:#x}: ngiProcessError({message:#x})");
    }
}

impl SystemGridHost for SystemHost<'_> {
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, site: u32) -> u32 {
        new_block(heap, self.dx7, bytes, site)
    }

    fn delete(&mut self, heap: &mut Heap, address: u32, site: u32) {
        delete_block(heap, self.dx7, address, site);
    }

    fn process_error(&mut self, heap: &mut Heap, message: u32, site: u32) {
        SystemResourceHost::process_error(self, heap, message, site);
    }
}

impl SystemAreaLinkHost for SystemHost<'_> {
    fn link_log(
        &mut self,
        heap: &mut Heap,
        rva: u32,
        receiver: u32,
        argument: u32,
        site: u32,
    ) -> u32 {
        match rva {
            0x2d360 => legacy_log_stream(heap, receiver, argument, site),
            0x2ced0 | 0x2cfe0 | 0x2d0f0 | 0x2d250 => log_insert(heap, receiver, rva),
            _ => panic!("ArealMap.dll RVA {site:#x}: unsupported link log {rva:#x}"),
        }
    }

    fn get_queue_5230(&mut self, _: &mut Heap, _: u32) -> u32 {
        get_queue_5230(self.queue_count, self.queue)
    }

    fn class_objects_7a00(
        &mut self,
        heap: &mut Heap,
        queue: u32,
        class: u32,
        count: &mut u32,
        site: u32,
    ) -> u32 {
        assert_eq!(
            queue, self.queue,
            "ArealMap.dll RVA {site:#x}: unexpected queue"
        );
        assert_eq!(
            heap.word(queue, site),
            0x1002_0a18,
            "World3D.dll RVA 0x7a00: queue vtable"
        );
        class_objects_7a00(self.classes, class, count)
    }

    fn class_object_at(&mut self, _: &mut Heap, objects: u32, index: u32, site: u32) -> u32 {
        let offset = objects
            .checked_sub(0x1003_a75c)
            .filter(|offset| offset.is_multiple_of(4))
            .unwrap_or_else(|| {
                panic!("World3D.dll RVA {site:#x}: invalid class array {objects:#x}")
            });
        self.classes[(offset / 4).wrapping_add(index) as usize]
    }
}

impl SystemLabelHost for SystemHost<'_> {
    fn zone_owner_21020(
        &mut self,
        heap: &mut Heap,
        system: u32,
        id: u32,
        _site: u32,
    ) -> Result<u32, LabelError> {
        let result = system_zone_21020(heap, system, id, IMAGE, self);
        if self.trace_world_zone {
            eprintln!("ngi32_coverage system_zone_21020 system={system:08x} id={id:08x} result={result:?}");
        }
        result
    }

    fn query_zone_303(
        &mut self,
        heap: &mut Heap,
        object: u32,
        table: u32,
        out: &mut u32,
        site: u32,
    ) -> Result<u32, LabelError> {
        let before = self.trace_world_zone.then(|| *out);
        let result = world_zone::query_zone(heap, object, table, out, site);
        if let Some(before) = before {
            eprintln!("ngi32_coverage system_zone_303 object={object:08x} table={table:08x} before={before:08x} out={out:08x} result={result:?}");
        }
        result
    }

    fn zone_field(
        &mut self,
        heap: &mut Heap,
        zone: u32,
        table: u32,
        slot: u32,
        reference: AreaReference,
        site: u32,
    ) -> Result<u32, LabelError> {
        let result = world_zone::field(heap, zone, table, slot, reference, site);
        if self.trace_world_zone {
            eprintln!("ngi32_coverage system_zone_field zone={zone:08x} table={table:08x} slot={slot:02x} ref={reference:08x?} result={result:?}");
        }
        result
    }

    fn log_stream(&mut self, heap: &mut Heap, owner: u32, channel: u32, site: u32) -> u32 {
        legacy_log_stream(heap, owner, channel, site)
    }

    fn log_string(&mut self, heap: &mut Heap, stream: u32, _: u32, site: u32) {
        log_insert(heap, stream, site);
    }
}

impl SystemLoadHost for SystemHost<'_> {
    fn reset_format_2ce40(&mut self, heap: &mut Heap, logger: u32, site: u32) {
        heap.set_word(logger.wrapping_add(8), 0, site);
    }

    fn log_text_2ced0(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        stream: u32,
        text: u32,
        _: u32,
    ) -> u32 {
        GameLogHost(self.call).text(heap, stack, stream, text)
    }

    fn log_number_2cfe0(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        stream: u32,
        slot: u32,
        _: u32,
    ) -> u32 {
        GameLogHost(self.call).number(heap, stack, stream, slot)
    }
}

impl SystemFactoryHost for SystemHost<'_> {
    fn allocate_system(&mut self, heap: &mut Heap, bytes: u32, site: u32) -> u32 {
        new_block(heap, self.dx7, bytes, site)
    }

    fn delete_allocation(&mut self, heap: &mut Heap, allocation: u32, site: u32) {
        delete_block(heap, self.dx7, allocation, site);
    }

    fn construct_system(
        &mut self,
        heap: &mut Heap,
        owner: u32,
        scene: u32,
        call: SystemLoadCall,
    ) -> Result<u32, [u32; 6]> {
        let player = self.net_player;
        construct_system_1cfb0(
            heap,
            owner,
            scene,
            call.rows,
            self,
            || player.get_net_player_num_9110(),
            |heap, host| {
                load_build_dat_1d34e(heap, call.rows, call.rows.image.wrapping_add(0x42ff8), host)
            },
        )
    }

    fn load_system(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        owner: u32,
        _mode: u32,
        name: u32,
        call: SystemLoadCall,
    ) -> Result<u32, SystemLoadError> {
        load_system_1e0d0(heap, stack, owner, name, call, self)
    }

    fn factory_error(&mut self, heap: &mut Heap, message: u32, site: u32) {
        SystemResourceHost::process_error(self, heap, message, site);
    }

    fn reset_format_2ce40(&mut self, heap: &mut Heap, logger: u32, site: u32) {
        SystemLoadHost::reset_format_2ce40(self, heap, logger, site);
    }

    fn open_log_2d360(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        logger: u32,
        site: u32,
    ) -> u32 {
        SystemResourceHost::log_stream(self, heap, stack, logger, 0, site)
    }

    fn log_text_2ced0(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        stream: u32,
        text: u32,
        site: u32,
    ) -> u32 {
        SystemLoadHost::log_text_2ced0(self, heap, stack, stream, text, site)
    }
}

impl SystemReleaseHost for SystemHost<'_> {
    fn delete_system(&mut self, heap: &mut Heap, system: u32, flags: u32, _: u32) {
        delete_system_24cd0(heap, system, flags, self.call, self);
    }
}

#[cfg(test)]
mod tests {
    use super::{format_exception_text, log_insert, Heap};

    #[test]
    fn disabled_log_insert_copies_only_the_native_state() {
        let mut heap = Heap::default();
        heap.blocks.insert(0x1000, vec![0xa5a5_a5a5; 0x134 / 4]);
        heap.blocks.insert(0x2000, vec![0xcccc_cccc; 0x134 / 4]);
        heap.set_word(0x1004, 0x2000, 0);
        heap.set_word(0x101c, 0x0062_6163, 0);
        heap.set_word(0x1120, 0, 0);
        heap.set_word(0x1124, 17, 0);
        heap.set_word(0x112c, 3, 0);
        heap.set_word(0x1008, 9, 0);
        let mut expected = heap.clone();
        expected.set_word(0x201c, 0x0062_6163, 0);
        for (offset, value) in [(0x120, 0), (0x124, 17), (0x128, 3), (0x12c, 3), (8, 9)] {
            expected.set_word(0x2000 + offset, value, 0);
        }
        expected.set_word(0x1128, 3, 0);
        assert_eq!(log_insert(&mut heap, 0x1000, 0x2ced0), 0x2000);
        assert_eq!(heap, expected);
        heap.set_word(0x1004, 0, 0);
        let before = heap.clone();
        assert_eq!(log_insert(&mut heap, 0x1000, 0x2ced0), 0x1000);
        assert_eq!(heap, before);
    }

    #[test]
    fn exception_formatting_writes_terminated_bytes() {
        let mut heap = Heap::default();
        for (address, bytes) in [
            (0x1000, &b"code %d\0"[..]),
            (0x1100, &b"%s : \"%s\"\0"[..]),
            (0x1200, &b"first\0"[..]),
            (0x1300, &b"second\0"[..]),
            (0x1400, &b"plain\0"[..]),
        ] {
            let mut words = vec![0; bytes.len().div_ceil(4)];
            for (index, byte) in bytes.iter().copied().enumerate() {
                words[index / 4] |= u32::from(byte) << ((index % 4) * 8);
            }
            heap.blocks.insert(address, words);
        }
        heap.blocks.insert(0x2000, vec![0xa5a5_a5a5; 32]);
        for (format, arguments, expected) in [
            (0x1000, &[(i32::MIN as u32)][..], &b"code -2147483648\0"[..]),
            (0x1100, &[0x1200, 0x1300][..], &b"first : \"second\"\0"[..]),
            (0x1400, &[][..], &b"plain\0"[..]),
        ] {
            format_exception_text(&mut heap, 0x2000, format, arguments, 0x2e460);
            assert_eq!(&heap.bytes(0x2000, 0)[..expected.len()], expected);
        }
    }
}
