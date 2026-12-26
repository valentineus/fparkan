//! World3D.dll input cells at the entrance to the object walk.

pub mod manual;
pub mod manual_axis;
pub mod manual_flags;
pub mod manual_keyboard;
pub mod manual_profile;
pub mod manual_weapon;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InputSnapshot {
    /// RVA 0x234fc.
    pub keyboard_enabled: u32,
    /// RVA 0x23500.
    pub active: u32,
    /// RVA 0x2a490, cleared as 0xaf doublewords at RVA 0x13fe4.
    pub keys: [u8; 700],
    /// RVA 0x7951d4.
    pub mouse_shift: [i32; 3],
    /// RVA 0x13d5a8, count at 0x795214. Each row holds state, code and device.
    pub manual_events: Vec<[u32; 3]>,
    /// RVA 0x79520c.
    pub mouse_state: u32,
    /// RVA 0x79522c.
    pub joystick: u32,
}

impl Default for InputSnapshot {
    fn default() -> Self {
        Self {
            keyboard_enabled: 1,
            active: 1,
            keys: [0; 700],
            mouse_shift: [0; 3],
            manual_events: Vec::new(),
            mouse_state: 0,
            joystick: 0,
        }
    }
}

impl InputSnapshot {
    /// World3D.dll RVA 0x145a0, stdIsKeyPressed. SETE only replaces AL.
    pub fn std_is_key_pressed(&self, index: u32) -> u32 {
        let key = self
            .keys
            .get(index as usize)
            .expect("World3D.dll RVA 0x145a0: key outside table");
        (index & !0xff) | u32::from(*key == 1)
    }

    /// World3D.dll RVA 0x145c0, stdLockKeyboard.
    pub fn std_lock_keyboard(&mut self) {
        self.keyboard_enabled = 0;
    }

    /// World3D.dll RVA 0x145d0, stdUnlockKeyboard.
    pub fn std_unlock_keyboard(&mut self) {
        self.keyboard_enabled = 1;
    }

    /// World3D.dll RVA 0x14720, stdIsApplicationActive.
    pub fn std_is_application_active(&self) -> u32 {
        self.active
    }

    /// World3D.dll RVA 0x14760, stdGetMouseShift. EAX retains the second word.
    pub fn std_get_mouse_shift(&self, x: &mut i32, y: &mut i32, z: &mut i32) -> u32 {
        *x = self.mouse_shift[0];
        *y = self.mouse_shift[1];
        *z = self.mouse_shift[2];
        self.mouse_shift[1] as u32
    }
}

#[cfg(test)]
mod tests;
