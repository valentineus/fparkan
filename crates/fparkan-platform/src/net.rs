//! Net.dll session queries and host/join dialog globals.

pub mod instances;

#[cfg(test)]
mod tests;

/// Net.dll RVA 0x4ac0, vtable 0xe6d8 + 0x30.
pub fn session_mode(object: &[u8; 0x3a44]) -> u32 {
    u32::from_le_bytes(object[0x3858..0x385c].try_into().unwrap())
}

/// Net.dll RVA 0x6150, vtable 0xe6d8 + 0x3c. Only AL carries the flag.
pub fn local_player_id(object: &[u8; 0x3a44], output: &mut u32, incoming_eax: u32) -> u32 {
    if object[0x3960] != 0 {
        let eax = u32::from_le_bytes(object[0x3964..0x3968].try_into().unwrap());
        *output = eax;
        return (eax & !0xff) | 1;
    }
    *output = 0;
    incoming_eax & !0xff
}

pub struct HostJoin {
    /// RVA 0x14fc8.
    pub instance: u32,
    /// RVA 0x10044.
    pub host_mode: u32,
    /// RVA 0x18728.
    pub selected: u32,
}

impl HostJoin {
    /// Net.dll RVA 0x1e70. The adapter dispatches the procedure by its RVA.
    pub fn net_select_host_join(
        &mut self,
        parent: u32,
        dialog: impl FnOnce(&mut Self, u32, u32, u32, u32, u32) -> u32,
    ) -> u32 {
        let module = self.instance;
        self.host_mode = u32::MAX;
        dialog(self, module, 0x68, parent, 0x1eb0, module);
        self.host_mode
    }

    /// Net.dll RVA 0x1ea0. The entire mode word is returned unchanged.
    pub fn net_get_host_mode(&self) -> u32 {
        self.host_mode
    }

    /// Net.dll RVA 0x1eb0. WM_DESTROY calls EndDialog even after a choice.
    pub fn host_join_dialog(
        &mut self,
        hwnd: u32,
        message: u32,
        wparam: u32,
        _lparam: u32,
        end: impl FnOnce(&mut Self, u32, u32) -> u32,
        focus: impl FnOnce(&mut Self, u32) -> u32,
    ) -> u32 {
        match message {
            2 => {
                end(self, hwnd, 0);
                if self.selected == 0 {
                    self.host_mode = u32::MAX;
                }
            }
            0x110 => {
                focus(self, hwnd);
                self.selected = 0;
            }
            0x111 => match wparam & 0xffff {
                0x3f1 => {
                    self.selected = 1;
                    self.host_mode = 1;
                    end(self, hwnd, 1);
                }
                0x3f2 => {
                    self.host_mode = 0;
                    self.selected = 1;
                    end(self, hwnd, 1);
                }
                _ => {}
            },
            _ => {}
        }
        0
    }
}
