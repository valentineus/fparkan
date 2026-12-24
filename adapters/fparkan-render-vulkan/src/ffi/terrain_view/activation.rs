use super::{report_uninitialized, CameraPair};
use fparkan_x87::terrain::{buffering_camera, camera};
use fparkan_x87::X87Stack;

impl CameraPair {
    // Terrain.dll RVA 0x4fb60, notification through the owner+4 interface.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::ffi) fn notify_4fb60(
        &mut self,
        mut eax: u32,
        arg: u32,
        primitive: u32,
        scratch: [u32; 4],
        stack: &mut X87Stack,
        listener: impl FnOnce(u32, u32, u32) -> u32,
        get_info: impl FnOnce(u32, &mut X87Stack) -> [u32; 4],
    ) -> u32 {
        let address = self.owner[0x194 / 4];
        if address != 0 {
            eax = listener(address, 4, arg);
        }
        let address = self.owner[0x19c / 4];
        if address != 0 {
            assert!(
                address == self.component_address && self.component[0] == 0x10066344,
                "Terrain.dll RVA 0x4fb97: unknown camera component"
            );
            eax = arg;
            buffering_camera::event_4d200(
                &mut self.component,
                4,
                arg,
                |child, this, id, offset| {
                    assert!(
                        this == self.owner_address && self.owner[0] == 0x100665b4,
                        "Terrain.dll RVA 0x4d200: unknown owner"
                    );
                    eax = camera::query_4ef40(
                        &self.owner,
                        this,
                        id,
                        &mut child[offset / 4],
                        |this, id, out| {
                            assert_eq!(
                                this,
                                self.component_address.wrapping_add(8),
                                "Terrain.dll RVA 0x4fca0: unknown query interface"
                            );
                            buffering_camera::query_inner_4d180(this, id, out)
                        },
                    );
                    eax
                },
            );
        }
        if arg == 0 {
            return eax;
        }
        assert_ne!(address, 0, "Terrain.dll RVA 0x4fbae: null camera component");
        buffering_camera::set_reflection_4e440(
            &mut self.component,
            self.owner[0x1a0 / 4],
            &mut (),
            &mut report_uninitialized,
        );
        buffering_camera::set_renderer_4d650(
            &mut self.component,
            self.owner[0x184 / 4],
            &mut (),
            &mut report_uninitialized,
        );
        buffering_camera::set_prim_buffer_4d6a0(
            &mut self.component,
            primitive,
            &mut (),
            &mut report_uninitialized,
        );
        let [width, height, _, _] = get_info(self.owner[0x184 / 4], stack);
        assert_eq!(
            self.owner[0], 0x100665b4,
            "Terrain.dll RVA 0x4fc19: unknown camera owner"
        );
        buffering_camera::camera_set_rect_4efa0(
            &mut self.component,
            &[0, 0, width, height],
            &mut (),
            &mut report_uninitialized,
        );
        let desc = [
            scratch[0], scratch[1], 0x80000000, 0x3e4ccccd, 0x461c4000, 0x3fd9999a, scratch[2],
            scratch[3],
        ];
        eax = buffering_camera::camera_set_projection_4f5a0(
            &mut self.owner,
            self.component_address,
            &mut self.component,
            &desc,
            stack,
            &mut (),
            &mut report_uninitialized,
        );
        self.owner[0x164 / 4] = 0;
        self.owner[0x160 / 4] = 0;
        self.owner[0x16c / 4] = 0;
        self.owner[0x180 / 4] = 0x3fd9999a;
        self.owner[0x168 / 4] = 3;
        eax
    }

    // iron3d.dll RVA 0x36610 @0x368d8..0x368fd, activate the main camera.
    pub(super) fn activate_main_368d8(&mut self) {
        if self.wrapper[1] != 0 {
            assert!(
                self.wrapper[1] == self.owner_address && self.owner[0] == 0x100665b4,
                "iron3d.dll RVA 0x368de: unknown camera owner"
            );
            let flags = camera::flags(&self.owner) | 1;
            buffering_camera::camera_set_flags_4f730(
                &mut self.owner,
                self.component_address,
                &mut self.component,
                flags,
                &mut (),
                &mut report_uninitialized,
            );
        }
        assert_ne!(
            self.wrapper[1], 0,
            "iron3d.dll RVA 0x368f2: null camera owner"
        );
        camera::set_callback(&mut self.owner, 0x10060de0);
    }

    // iron3d.dll RVA 0x36920 @0x36bd0..0x36bf5, activate an instrument camera.
    pub(super) fn activate_instrument_36bd0(&mut self) {
        if self.wrapper[1] != 0 {
            assert!(
                self.wrapper[1] == self.owner_address && self.owner[0] == 0x100665b4,
                "iron3d.dll RVA 0x36bd6: unknown camera owner"
            );
            let flags = camera::flags(&self.owner) | 1;
            buffering_camera::camera_set_flags_4f730(
                &mut self.owner,
                self.component_address,
                &mut self.component,
                flags,
                &mut (),
                &mut report_uninitialized,
            );
        }
        assert_ne!(
            self.wrapper[1], 0,
            "iron3d.dll RVA 0x36bea: null camera owner"
        );
        camera::set_callback(&mut self.owner, 0x10060de0);
    }
}

#[cfg(test)]
mod tests;
