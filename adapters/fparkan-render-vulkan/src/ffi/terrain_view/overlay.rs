use fparkan_x87::ngi32::render::{Globals, Renderer};
use fparkan_x87::ngi32::state::{get_render_state, set_render_state};

use super::*;

impl CameraPair {
    // iron3d.dll RVA 0x35e00, owner flag bit 0x10.
    fn camera_overlay_flag_35e00(&self, owner: u32, eax: u32) -> u32 {
        if owner == 0 {
            return eax & 0xffffff00;
        }
        assert!(
            owner == self.owner_address && self.owner[0] == 0x100665b4,
            "iron3d.dll RVA 0x35e04: unknown camera owner"
        );
        (camera::flags(&self.owner) >> 4) & 1
    }
}

impl Ngi {
    // iron3d.dll RVA 0x60de0, camera callback through the render-state
    // restores. The HUD body at 0x60f6f..0x6118a is supplied by the caller.
    pub(in crate::ffi) fn camera_callback_60de0<C>(
        &mut self,
        context: &mut C,
        renderer: u32,
        stack_slot: &mut u32,
        mut emit: impl FnMut(&mut C, u32, u32, u32) -> u32,
        reset: impl FnOnce(&mut C, &mut Renderer, u32, &mut Globals, &mut X87Stack),
        plate: impl FnOnce(&mut C, [u32; 6]) -> Result<(), VulkanSmokeRendererError>,
        body: impl FnOnce(&mut C, &mut Ngi) -> Result<(), VulkanSmokeRendererError>,
    ) -> Result<(), VulkanSmokeRendererError> {
        let old = self.terrain_view.overlay_toggle_10a618;
        let toggle = u8::from(old == 0);
        self.terrain_view.overlay_toggle_10a618 = toggle;
        let trace = std::env::var_os("FPARKAN_TRACE_TERRAIN_QUEUE").as_deref()
            == Some(std::ffi::OsStr::new("1"));
        if toggle != 0 {
            let debug = self.terrain_view.debug_keys_ea;
            let main = &self.terrain_view.main;
            // Only AL is consumed by this caller, so the incoming high
            // bits of EAX (the wrapper field address) are dead here.
            if debug == 0 || main.camera_overlay_flag_35e00(main.wrapper[1], 0) & 0xff == 0 {
                if trace {
                    eprintln!(
                        "ngi32_coverage iron_camera_skip toggle={toggle:02x} debug={debug:02x}"
                    );
                }
                return Ok(());
            }
        }
        let rva = if toggle != 0 { 0x60e2a } else { 0x60f08 };
        assert!(
            renderer != 0
                && renderer == self.world_renderer
                && self.heap.mapped(renderer)
                && self.heap.word(renderer, rva) == RENDERER_VTABLE,
            "iron3d.dll RVA {rva:#x}: unknown renderer"
        );

        let states = &[28, 7, 14, 23, 8][..if toggle != 0 { 5 } else { 4 }];
        let mut saved = [0; 5];
        {
            let device = self.globals.device;
            let r: &mut [u32; 267] = (&mut renderer_mut(&mut self.heap, renderer)[..267])
                .try_into()
                .unwrap();
            for (&state, value) in states.iter().zip(&mut saved) {
                get_render_state(r, state, value, 0);
            }
            for (&state, value) in states.iter().zip([0, 0, 0, 8, 3]) {
                set_render_state(
                    r,
                    device != 0,
                    0,
                    &mut self.globals.hresult,
                    state,
                    value,
                    |k, v, _| emit(context, device, k, v),
                );
            }
        }

        if toggle == 0 {
            reset(
                context,
                renderer_mut(&mut self.heap, renderer),
                renderer,
                &mut self.globals,
                &mut self.terrain_view.stack,
            );
        }
        let snapshot = |ngi: &Ngi| {
            let r = renderer_ref(&ngi.heap, renderer);
            let mut result = [0; 5];
            for (&state, value) in states.iter().zip(&mut result) {
                *value = r[0x11c / 4 + state as usize];
            }
            result
        };
        let active = trace.then(|| snapshot(self));
        if toggle != 0 {
            plate(context, [0, 0, 640, 480, 0xff000000, 0])?;
        } else {
            body(context, self)?;
        }
        let before = trace.then(|| snapshot(self));
        {
            let device = self.globals.device;
            let r: &mut [u32; 267] = (&mut renderer_mut(&mut self.heap, renderer)[..267])
                .try_into()
                .unwrap();
            if toggle != 0 {
                set_render_state(
                    r,
                    device != 0,
                    0,
                    &mut self.globals.hresult,
                    8,
                    saved[4],
                    |k, v, _| emit(context, device, k, v),
                );
            }
            for (&state, value) in states[..4].iter().zip(saved[..4].iter().copied()) {
                if state == 23 {
                    // The last pushed state number remains in the stack slot
                    // at 0x60ef9 or 0x611b8, even if 0x8700 skips the device.
                    *stack_slot = state;
                }
                set_render_state(
                    r,
                    device != 0,
                    0,
                    &mut self.globals.hresult,
                    state,
                    value,
                    |k, v, _| emit(context, device, k, v),
                );
            }
        }
        if let (Some(active), Some(before)) = (active, before) {
            let restored = snapshot(self);
            let name = if toggle != 0 {
                "iron_camera_plate"
            } else {
                "iron_camera_overlay"
            };
            let n = states.len();
            eprintln!(
                "ngi32_coverage {name} renderer={renderer:08x} saved={:08x?} active={:08x?} before={:08x?} restored={:08x?} slot={:08x}",
                &saved[..n], &active[..n], &before[..n], &restored[..n], *stack_slot
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
