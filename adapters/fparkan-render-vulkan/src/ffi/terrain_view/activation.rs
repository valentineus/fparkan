use super::{report_uninitialized, CameraPair};
use fparkan_x87::terrain::{buffering_camera, camera};

impl CameraPair {
    // Terrain.dll RVA 0x4fb60 @0x4fc47..0x4fc6d, notification tail.
    pub(super) fn notify_4fc47(&mut self, arg: u32) {
        if arg != 0 {
            self.owner[0x164 / 4] = 0;
            self.owner[0x160 / 4] = 0;
            self.owner[0x16c / 4] = 0;
            self.owner[0x180 / 4] = 0x3fd9999a;
            self.owner[0x168 / 4] = 3;
        }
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
