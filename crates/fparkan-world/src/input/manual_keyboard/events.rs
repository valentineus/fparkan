//! Keyboard edges and the event-clearing prefix of World3D.dll.

use crate::input::InputSnapshot;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ManualKeyEdge {
    Down,
    Up,
}

fn queue_manual_keyboard_event_10e90(
    input: &mut InputSnapshot,
    edge: ManualKeyEdge,
    scan_code: u16,
) {
    if input.manual_events.len() >= 100 {
        return;
    }
    let scan = u32::from(scan_code & 0x1ff);
    let state = match edge {
        ManualKeyEdge::Down => {
            if input.keyboard_enabled == 0 || input.keys[scan as usize] == 1 {
                return;
            }
            1
        }
        ManualKeyEdge::Up => 0,
    };
    input.keys[scan as usize] = state as u8;
    input.manual_events.push([state, scan, 0]);
}

impl InputSnapshot {
    /// World3D.dll RVA 0x10e90, the key-down branch.
    ///
    /// The scan index uses nine bits, including the extended-key bit.
    pub fn queue_manual_key_down_10e90(&mut self, scan_code: u16) {
        queue_manual_keyboard_event_10e90(self, ManualKeyEdge::Down, scan_code);
    }

    /// World3D.dll RVA 0x10e90, the key-up branch. Repeated releases queue.
    pub fn queue_manual_key_up_10e90(&mut self, scan_code: u16) {
        queue_manual_keyboard_event_10e90(self, ManualKeyEdge::Up, scan_code);
    }

    /// World3D.dll RVA 0x11200, the unconditional event and mouse-state stores.
    ///
    /// The remaining mouse and joystick work in 0x11200 is outside this prefix.
    pub fn clear_manual_input_prefix_11200(&mut self) {
        self.manual_events.clear();
        self.mouse_state = 0;
    }
}

#[cfg(test)]
mod tests;
