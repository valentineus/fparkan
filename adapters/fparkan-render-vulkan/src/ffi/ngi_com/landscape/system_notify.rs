//! Terrain's synchronous notification to the owned ArealMap System.

use fparkan_terrain::landscape::query_scene_10680;
use fparkan_world::registry::get_queue_5230;
use fparkan_x87::arealmap::player::event::system_area_count_20300;
use fparkan_x87::arealmap::system_height::{SystemHeightHost, SystemHeightLocal};
use fparkan_x87::arealmap::system_owner::{
    system_message_1fe00, SystemBoundsHost, SystemMessageCall, SystemMessageHost,
};
use fparkan_x87::arealmap::system_rebuild::SystemRebuildHost;
use fparkan_x87::arealmap::system_resource::{
    SystemExceptionFrame, SystemLoadHost, SystemResourceHost,
};
use fparkan_x87::arealmap::system_row::system_row_20310;
use fparkan_x87::ngi32::driver::Heap;
use fparkan_x87::terrain::world::copy_world_data_11240;
use fparkan_x87::terrain::world::ray::RayHit;
use fparkan_x87::X87Stack;

use crate::ffi::terrain_buffers::world::{get_terrain_world_166a0, ray::cast_world_ray};

use super::system_host::SystemHost;
use super::{Dx7, Ngi};

const IMAGE: u32 = 0x1000_0000;
const TERRAIN: u32 = 0x1000_0000;
const FRAME: u32 = 0x5ffc_0000;
const FRAME_BYTES: u32 = 0x500;
const BOUNDS_OUTPUT: u32 = 0x5ffb_1000;

impl SystemMessageHost for SystemHost<'_> {
    fn query_scene(
        &mut self,
        heap: &mut Heap,
        scene: u32,
        table: u32,
        id: u32,
        out: u32,
        site: u32,
    ) -> u32 {
        assert_eq!(heap.word(scene, site), table);
        let mut value = heap.word(out, site);
        let result = query_scene_10680(heap, scene, id, &mut value, |outer, _, _| {
            panic!("ArealMap.dll RVA {site:#x}: unsupported outer scene {outer:#x}")
        });
        if result != 0 {
            heap.set_word(out, value, site);
        }
        result
    }

    fn get_world(&mut self, heap: &mut Heap, _: u32) -> u32 {
        get_terrain_world_166a0(heap, self.dx7, self.queue_count, self.queue)
    }

    fn get_queue(&mut self, _: &mut Heap, _: u32) -> u32 {
        get_queue_5230(self.queue_count, self.queue)
    }

    fn process_error(&mut self, _: &mut Heap, message: u32, site: u32) -> u32 {
        panic!("ArealMap.dll RVA {site:#x}: ngiProcessError({message:#x})")
    }
}

impl SystemHost<'_> {
    pub(super) fn message_log(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        rva: u32,
        receiver: u32,
        argument: u32,
        site: u32,
    ) -> u32 {
        match rva {
            0x2d360 => SystemResourceHost::log_stream(self, heap, stack, receiver, argument, site),
            0x2ced0 => SystemLoadHost::log_text_2ced0(self, heap, stack, receiver, argument, site),
            0x2cfe0 => self.log_number_value(heap, stack, receiver, argument),
            0x2d0f0 => super::system_host::log_insert(heap, receiver, 0x2d0f0),
            0x2d250 => super::system_host::log_insert(heap, receiver, 0x2d250),
            _ => panic!("ArealMap.dll RVA {site:#x}: unknown log call {rva:#x}"),
        }
    }
}

impl SystemHeightHost for SystemHost<'_> {
    fn height_log(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        rva: u32,
        receiver: u32,
        argument: u32,
        site: u32,
    ) -> u32 {
        self.message_log(heap, stack, rva, receiver, argument, site)
    }

    fn terrain_height(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        terrain: u32,
        method: u32,
        local: &mut SystemHeightLocal,
        site: u32,
    ) -> u32 {
        let origin: [u32; 3] = local.words[..3].try_into().unwrap();
        let filter: [u32; 8] = local.words[3..11].try_into().unwrap();
        let mut prefix: [u32; 5] = local.words[11..16].try_into().unwrap();
        let result = cast_world_ray(
            heap,
            stack,
            self.dx7,
            self.classes,
            self.errno,
            terrain,
            method,
            2,
            &origin,
            &filter,
            &mut RayHit::new(&mut prefix, &mut local.tail),
        );
        local.words[11..16].copy_from_slice(&prefix);
        result.unwrap_or_else(|error| panic!("ArealMap.dll RVA {site:#x}: Terrain ray {error:?}"))
    }
}

impl SystemRebuildHost for SystemHost<'_> {
    fn area_count(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        system: u32,
        method: u32,
        site: u32,
    ) -> u32 {
        assert_eq!(
            method,
            IMAGE + 0x20300,
            "ArealMap.dll RVA {site:#x}: unknown area count"
        );
        system_area_count_20300(heap, system)
    }

    fn area_row(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        system: u32,
        method: u32,
        index: u32,
        site: u32,
    ) -> u32 {
        assert_eq!(
            method,
            IMAGE + 0x20310,
            "ArealMap.dll RVA {site:#x}: unknown area row"
        );
        system_row_20310(
            heap,
            stack,
            system,
            index,
            IMAGE,
            &mut |heap, stack, rva, receiver, arg, site| {
                self.message_log(heap, stack, rva, receiver, arg, site)
            },
        )
    }

    fn log(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        rva: u32,
        receiver: u32,
        argument: u32,
        site: u32,
    ) -> u32 {
        self.message_log(heap, stack, rva, receiver, argument, site)
    }
}

impl SystemBoundsHost for SystemHost<'_> {
    fn query_bounds(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        scene: u32,
        method: u32,
        kind: u32,
        corners: &mut [u32; 24],
        site: u32,
    ) -> u32 {
        assert_eq!(
            (method, kind),
            (TERRAIN + 0x11240, 2),
            "ArealMap.dll RVA {site:#x}: unknown scene bounds"
        );
        assert!((0..0x60).all(|offset| !heap.mapped(BOUNDS_OUTPUT + offset)));
        heap.blocks.insert(BOUNDS_OUTPUT, corners.to_vec());
        let result = copy_world_data_11240(heap, scene, kind, BOUNDS_OUTPUT);
        let output = heap
            .blocks
            .remove(&BOUNDS_OUTPUT)
            .expect("System bounds output");
        corners.copy_from_slice(&output);
        result
    }

    fn reset_format(&mut self, heap: &mut Heap, _: &mut X87Stack, owner: u32, site: u32) {
        SystemLoadHost::reset_format_2ce40(self, heap, owner, site);
    }
}

impl Ngi {
    // Terrain.dll RVA 0x13d21, the primary System's message 4.
    pub(in crate::ffi) fn notify_landscape_system_13d21(
        &mut self,
        dx7: &mut Dx7,
        scene: u32,
        game_ms: u32,
    ) -> Result<(), String> {
        let system = self.heap.word(scene.wrapping_add(0x7be8), 0x13d19);
        let table = self.heap.word(system, 0x13d1f);
        assert_eq!(
            table,
            IMAGE + 0x39810,
            "Terrain.dll RVA 0x13d21: unknown System vtable"
        );
        assert_eq!(
            self.heap.word(table.wrapping_add(8), 0x13d21),
            IMAGE + 0x1fe00,
            "Terrain.dll RVA 0x13d21: unknown System message"
        );
        let trace = std::env::var_os("FPARKAN_TRACE_TERRAIN_QUEUE").as_deref()
            == Some(std::ffi::OsStr::new("1"));
        let errno_before = self.terrain_buffers.errno_73b9c;
        // The native handler's exception and catch objects live on its stack.
        if game_ms != 0 {
            assert!((0..FRAME_BYTES).all(|offset| !self.heap.mapped(FRAME + offset)));
            self.heap
                .blocks
                .insert(FRAME, vec![0xbaad_f00d; FRAME_BYTES as usize / 4]);
        }
        let call = SystemMessageCall {
            image: IMAGE,
            exception: FRAME,
            catch: SystemExceptionFrame {
                object: FRAME + 0x110,
                summary: FRAME + 0x220,
                detail: FRAME + 0x320,
            },
            corners: [0xbaad_f00d; 24],
        };
        let result = self.with_system_host(dx7, |heap, stack, host| {
            system_message_1fe00(heap, stack, system, 4, game_ms, call, host)
        });
        if game_ms != 0 {
            self.heap
                .blocks
                .remove(&FRAME)
                .expect("System message frame");
        }
        if let Ok(eax) = result {
            if trace {
                let word = |offset| self.heap.word(system.wrapping_add(offset), 0x13d21);
                let mesh = word(0x10);
                let queue = word(0x14);
                let world = word(0x18);
                let world_owner = self.world_7951a4;
                let queue_owner = get_queue_5230(self.queue_count_7951d0, self.queue_7951f0);
                let errno_after = self.terrain_buffers.errno_73b9c;
                let caught = eax == IMAGE + 0x1fe75;
                let details = if game_ms != 0 && !caught {
                    let bounds: [u32; 6] = std::array::from_fn(|i| word(0x198 + i as u32 * 4));
                    let scale = [word(0x1b0), word(0x1b4)];
                    let rows = word(0x30);
                    let count = word(0x28);
                    let sample = (0..count as i32)
                        .map(|i| i as u32)
                        .take_while(|&i| {
                            (i as i32) < count as i32
                                && self.heap.mapped(rows.wrapping_add(i.wrapping_mul(0x78)))
                        })
                        .find_map(|i| {
                            let row = rows.wrapping_add(i.wrapping_mul(0x78));
                            let n = self.heap.word(row.wrapping_add(8), 0x13d21);
                            if n as i32 <= 0 {
                                return None;
                            }
                            let heights = self.heap.word(row.wrapping_add(0x70), 0x13d21);
                            self.heap
                                .mapped(heights)
                                .then(|| [i, n, heights, self.heap.word(heights, 0x13d21)])
                        });
                    let sample = sample.unwrap_or([u32::MAX, 0, 0, 0]);
                    format!(" bounds={bounds:08x?} scale={scale:08x?} row={sample:08x?}")
                } else {
                    String::new()
                };
                eprintln!("ngi32_coverage terrain_system_notify scene={scene:08x} system={system:08x} arg={game_ms:08x} eax={eax:08x} mesh={mesh:08x} queue={queue:08x} queue_owner={queue_owner:08x} world={world:08x} world_owner={world_owner:08x} errno_before={errno_before:08x} errno_after={errno_after:08x} caught={caught}{details}");
            }
        }
        result
            .map(|_| ())
            .map_err(|error| format!("ArealMap.dll System message 4: {error:?}"))
    }
}
