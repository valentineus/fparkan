//! Net.dll globals used by the host/join dialog, as PE32 words.

#[cfg(test)]
mod tests;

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
