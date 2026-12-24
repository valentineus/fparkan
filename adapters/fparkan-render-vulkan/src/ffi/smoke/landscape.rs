use super::Ngi;
use fparkan_terrain::landscape::query_scene_10680;
use fparkan_terrain::shade_frame::water_visible_28270;
use fparkan_world::registry::{class_objects_7a00, first_landscape_79d0, get_queue_5230};
use fparkan_x87::terrain::landscape::{compare_height_4f051, height_fe80, store_height_4f038};

impl Ngi {
    // Terrain.dll RVA 0x4eff0..0x4f06e, prefix of the reflection pass.
    pub(super) fn reflection_gate_4eff0(&mut self, stored: &mut u32) -> (u32, bool) {
        let settings = &self.terrain_buffers.settings_72c34;
        if settings[26] == 0 {
            return (0, false);
        }
        let embm = settings[30];
        let trace = std::env::var_os("FPARKAN_TRACE_TERRAIN_QUEUE").as_deref()
            == Some(std::ffi::OsStr::new("1"));
        let stack = &mut self.terrain_view.stack;
        let before = trace.then(|| (stack.status, stack.tags));
        let queue = get_queue_5230(self.queue_count_7951d0, self.queue_7951f0);
        assert!(
            queue != 0 && self.heap.mapped(queue),
            "Terrain.dll RVA 0x4f013: invalid world queue {queue:#x}"
        );
        assert_eq!(
            self.heap.word(queue, 0x4f013),
            0x10020a18,
            "Terrain.dll RVA 0x4f016: unknown world queue vtable"
        );
        let scene = first_landscape_79d0(
            queue,
            |this, kind, count| {
                assert_eq!(
                    (this, kind),
                    (queue, 1),
                    "World3D.dll RVA 0x79d0: unknown class request"
                );
                class_objects_7a00(&self.classes_3a758, kind, count)
            },
            |address| {
                *self
                    .classes_3a758
                    .get((address.wrapping_sub(0x1003a758) / 4) as usize)
                    .expect("World3D.dll RVA 0x79ee: missing class object")
            },
        );
        assert!(
            scene != 0 && self.heap.mapped(scene) && self.heap.word(scene, 0x4f019) == 0x10064474,
            "Terrain.dll RVA 0x4f019: unknown scene interface {scene:#x}"
        );
        let mut land = 0;
        query_scene_10680(&self.heap, scene, 5, &mut land, |outer, _, _| {
            panic!("Terrain.dll RVA 0x10694: unknown landscape outer {outer:#x}")
        });
        assert!(
            land != 0 && self.heap.mapped(land),
            "Terrain.dll RVA 0x4f02d: invalid landscape address {land:#x}"
        );
        let land_vtable = self.heap.word(land, 0x4f02d);
        assert_eq!(
            land_vtable, 0x10064444,
            "Terrain.dll RVA 0x4f02d: unknown landscape vtable"
        );
        height_fe80(stack, &self.heap, land);
        let fld = trace.then(|| (stack.status, stack.tags));
        let shade = self.terrain_view.main.owner[0x188 / 4];
        *stored = store_height_4f038(stack);
        assert!(
            shade != 0 && self.heap.mapped(shade) && self.heap.word(shade, 0x4f03c) == 0x10065108,
            "Terrain.dll RVA 0x4f03c: unknown CShade interface {shade:#x}"
        );
        let visible = water_visible_28270(&self.heap, shade, land_vtable);
        let mode = self.terrain_view.main.owner[0x1a0 / 4];
        let (eax, reached) = if mode != 0 {
            (mode, false)
        } else {
            let eax = u32::from(compare_height_4f051(stack, *stored));
            (eax, eax & 0x4000 == 0 && visible as u8 != 0)
        };
        if let (Some((sw, tags)), Some((fld_sw, fld_tags))) = (before, fld) {
            let height = *stored;
            let after = stack.status;
            let endtags = stack.tags;
            let passed = u8::from(reached);
            eprintln!("ngi32_coverage terrain_reflection_gate queue={queue:08x} scene={scene:08x} land={land:08x} shade={shade:08x} height={height:08x} visible={visible:08x} mode={mode:08x} embm={embm:08x} sw={sw:04x} tags={tags:04x} fld_sw={fld_sw:04x} fld_tags={fld_tags:04x} after={after:04x} endtags={endtags:04x} eax={eax:08x} passed={passed}");
        }
        (eax, reached)
    }
}

#[cfg(test)]
mod tests;
