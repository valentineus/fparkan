use super::{Heap, Ngi};
use fparkan_terrain::shade_frame::finish_2a6b0;
use fparkan_terrain::shader::apply_2f490;
use fparkan_x87::terrain::camera;

// Terrain.dll RVA 0x2f4ac, the shader record copied by 0x2f490.
fn shader_frame_words(heap: &Heap, shader: u32, rva: u32) -> [u32; 12] {
    std::array::from_fn(|i| heap.word(shader.wrapping_add(0x34 + 4 * i as u32), rva))
}

impl Ngi {
    // Terrain.dll RVA 0x4f470 @0x4f4b7..0x4f4f9, apply the camera's flag.
    pub(super) fn camera_shader_4f4b7(&mut self, desc: &mut [u32; 12], temp: &mut [u32; 12]) {
        let source = desc[2];
        desc[0] = 0x100647e4;
        desc[1] = 1;
        let flags = camera::flags(&self.terrain_view.main.owner);
        if (flags >> 5) & 1 != 0 {
            desc[2] |= 1;
        } else {
            desc[2] &= !1;
        }
        let shader = self.terrain_view.main.owner[0x190 / 4];
        assert!(
            shader != 0
                && self.heap.mapped(shader)
                && self.heap.word(shader, 0x4f4f4) == 0x1006527c,
            "Terrain.dll RVA 0x4f4f4: unknown shader interface {shader:#x}"
        );
        let trace = std::env::var_os("FPARKAN_TRACE_TERRAIN_QUEUE").as_deref()
            == Some(std::ffi::OsStr::new("1"));
        let before = trace.then(|| {
            (
                temp[2],
                self.terrain_view.stack.status,
                self.terrain_view.stack.tags,
                shader_frame_words(&self.heap, shader, 0x4f4f4),
            )
        });
        apply_2f490(
            &mut self.terrain_view.stack,
            &mut self.heap,
            shader,
            desc,
            temp,
        );
        if let Some((slot, sw, tags, old)) = before {
            let output = shader_frame_words(&self.heap, shader, 0x4f4f4);
            let after = self.terrain_view.stack.status;
            let endtags = self.terrain_view.stack.tags;
            eprintln!("ngi32_coverage terrain_shader_frame site=4f4f6 shader={shader:08x} source={source:08x} slot={slot:08x} sw={sw:04x} tags={tags:04x} old={old:08x?} output={output:08x?} after={after:04x} endtags={endtags:04x}");
        }
    }

    // Terrain.dll RVA 0x4f470 @0x4f54d..0x4f56f, clear the shader flag.
    pub(super) fn camera_shader_4f54d(&mut self, desc: &mut [u32; 12], temp: &mut [u32; 12]) {
        let source = desc[2];
        let shader = self.terrain_view.main.owner[0x190 / 4];
        desc[1] = 1;
        desc[2] &= !1;
        assert!(
            shader != 0
                && self.heap.mapped(shader)
                && self.heap.word(shader, 0x4f566) == 0x1006527c,
            "Terrain.dll RVA 0x4f566: unknown shader interface {shader:#x}"
        );
        let trace = std::env::var_os("FPARKAN_TRACE_TERRAIN_QUEUE").as_deref()
            == Some(std::ffi::OsStr::new("1"));
        let before = trace.then(|| {
            (
                temp[2],
                self.terrain_view.stack.status,
                self.terrain_view.stack.tags,
                shader_frame_words(&self.heap, shader, 0x4f566),
            )
        });
        apply_2f490(
            &mut self.terrain_view.stack,
            &mut self.heap,
            shader,
            desc,
            temp,
        );
        if let Some((slot, sw, tags, old)) = before {
            let output = shader_frame_words(&self.heap, shader, 0x4f566);
            let after = self.terrain_view.stack.status;
            let endtags = self.terrain_view.stack.tags;
            eprintln!("ngi32_coverage terrain_shader_frame site=4f56c shader={shader:08x} source={source:08x} slot={slot:08x} sw={sw:04x} tags={tags:04x} old={old:08x?} output={output:08x?} after={after:04x} endtags={endtags:04x}");
        }
    }

    // World3D.dll RVA 0x13bd0 @0x13cd9..0x13ce4, CShade slot +0x7c.
    pub(super) fn finish_camera_frame_13ce1(
        &mut self,
        shade: u32,
        desc: &mut [u32; 12],
        temp: &mut [u32; 12],
    ) -> (u32, u32) {
        // The next call reuses the stack eight bytes lower.
        desc.copy_within(0..10, 2);
        temp.copy_within(0..10, 2);
        let trace = std::env::var_os("FPARKAN_TRACE_TERRAIN_QUEUE").as_deref()
            == Some(std::ffi::OsStr::new("1"));
        let before = trace.then(|| {
            let shader = self.heap.word(shade.wrapping_add(0xbd0), 0x2a745);
            (
                shader,
                desc[2],
                temp[2],
                self.terrain_view.stack.status,
                self.terrain_view.stack.tags,
                shader_frame_words(&self.heap, shader, 0x2a75d),
            )
        });
        let (eax, edx) = finish_2a6b0(
            &mut self.terrain_view.stack,
            &mut self.heap,
            shade,
            &self.terrain_buffers.settings_72c34,
            desc,
            temp,
            0,
        );
        if let Some((shader, source, slot, sw, tags, old)) = before {
            let output = shader_frame_words(&self.heap, shader, 0x2a75d);
            let after = self.terrain_view.stack.status;
            let endtags = self.terrain_view.stack.tags;
            eprintln!("ngi32_coverage terrain_shader_frame site=13ce1 shader={shader:08x} source={source:08x} slot={slot:08x} sw={sw:04x} tags={tags:04x} old={old:08x?} output={output:08x?} after={after:04x} endtags={endtags:04x} eax={eax:08x} edx={edx:08x}");
        }
        (eax, edx)
    }
}

#[cfg(test)]
mod tests;
