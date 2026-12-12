//! State and messages from Joystick.dll.

pub mod device;
mod properties;
pub mod query;
pub use properties::{get_joy_caps, set_joy_range};

#[cfg(test)]
mod device_tests;
#[cfg(test)]
mod query_tests;
#[cfg(test)]
mod tests;

/// Joystick.dll RVA 0x1440. The two passes of EnumDevices use adjacent
/// byte counters at 0x6368 (write position) and 0x6369 (device count).
/// Outside QueryJoy the byte at 0x6368 counts devices opened by CreateJoy,
/// so the GUID pass starts at that index.
pub fn enum_joy(counters: &mut u32, instance: &[u32; 5], guids: Option<&mut [[u32; 4]]>) -> u32 {
    let mut bytes = counters.to_le_bytes();
    if let Some(table) = guids {
        let slot = table
            .get_mut(usize::from(bytes[0]))
            .expect("Joystick.dll RVA 0x1476: GUID table too short");
        slot.copy_from_slice(&instance[1..5]);
        bytes[0] = bytes[0].wrapping_add(1);
    } else {
        bytes[1] = bytes[1].wrapping_add(1);
    }
    *counters = u32::from_le_bytes(bytes);
    1
}

/// Joystick.dll globals for a single poll. The state buffers use the original
/// 80-byte stride, including for empty slots in the device table.
pub struct Joystick<'a> {
    /// RVA 0x6369.
    pub count: u8,
    /// RVA 0x6374. None denotes a null table, zero denotes a null entry.
    pub devices: Option<&'a [u32]>,
    /// RVA 0x6384. Only the low bytes of the three counts are read.
    pub caps: &'a [[u32; 11]],
    /// RVA 0x637c. The device can leave part or all of this buffer unchanged.
    pub current: &'a mut [u8],
    /// RVA 0x6380. Updated immediately after each difference.
    pub previous: &'a mut [u8],
}

impl Joystick<'_> {
    /// Joystick.dll RVA 0x1b90, PeekJoyMessage. The adapter receives the
    /// device, byte offset of the DirectInput method and its output buffer.
    /// All four HRESULTs are discarded. Each MSG retains its last three words.
    pub fn peek_joy_message(
        &mut self,
        messages: &mut [[u32; 7]],
        count: &mut u32,
        mut call: impl FnMut(u32, u32, &mut [u8]) -> u32,
    ) -> u32 {
        let mut written = 0;
        if self.count == 0 {
            *count = 0;
            return 0;
        }

        let mut write_message = |message, device_index, value| {
            let slot: &mut [u32; 7] = messages
                .get_mut(written)
                .expect("Joystick.dll RVA 0x1b90: message buffer is too short");
            slot[..4].copy_from_slice(&[0, message, device_index, value]);
            written += 1;
        };

        for i in 0..usize::from(self.count) {
            let Some(devices) = self.devices else {
                continue;
            };
            let device = *devices
                .get(i)
                .expect("Joystick.dll RVA 0x1b90: device table is too short");
            if device == 0 {
                continue;
            }

            let base = 80 * i;
            call(device, 0x1c, &mut []);
            call(device, 0x64, &mut []);
            call(
                device,
                0x24,
                self.current
                    .get_mut(base..base + 80)
                    .expect("Joystick.dll RVA 0x1b90: current state buffer is too short"),
            );
            call(device, 0x20, &mut []);

            let caps = self
                .caps
                .get(i)
                .expect("Joystick.dll RVA 0x1b90: capabilities table is too short");

            for j in 0..usize::from(caps[4] as u8) {
                let offset = base + 48 + j;
                let value = *self
                    .current
                    .get(offset)
                    .expect("Joystick.dll RVA 0x1b90: current state buffer is too short");
                let previous = self
                    .previous
                    .get_mut(offset)
                    .expect("Joystick.dll RVA 0x1b90: previous state buffer is too short");
                if *previous != value {
                    *previous = value;
                    let message = if value != 0 { 0x464 } else { 0x484 } + j as u32;
                    write_message(message, i as u32, 0);
                }
            }

            let mut compare_word = |offset, message| {
                let value: [u8; 4] = self
                    .current
                    .get(offset..offset + 4)
                    .and_then(|bytes: &[u8]| bytes.try_into().ok())
                    .expect("Joystick.dll RVA 0x1b90: current state buffer is too short");
                let previous = self
                    .previous
                    .get_mut(offset..offset + 4)
                    .expect("Joystick.dll RVA 0x1b90: previous state buffer is too short");
                if *previous != value {
                    previous.copy_from_slice(&value);
                    write_message(message, i as u32, u32::from_le_bytes(value));
                }
            };

            // The second word overlaps later axes and can even reach POVs.
            for j in 0..usize::from(caps[3] as u8) {
                compare_word(base + 4 * j, 0x4a8 + j as u32);
                compare_word(base + 4 * j + 12, 0x4ab + j as u32);
            }

            for j in 0..usize::from(caps[5] as u8) {
                compare_word(base + 32 + 4 * j, 0x4a4 + j as u32);
            }
        }

        *count = written as u32;
        0
    }
}
