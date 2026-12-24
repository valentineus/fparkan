//! WinMM answers used by Ngi32.dll RVA 0xce30. The GOG capture gives the
//! same numeric control layout on all three devices. Volume changes affect
//! only the profile's stored values, with no effect on system volume.

use fparkan_x87::ngi32::mixer::MixerCom;

use super::Dx7;

// Ngi32.dll RVAs 0xcfec and 0xd006 use the same MIXERCONTROLDETAILS header.
fn control_index(id: u32, header: &[u32; 5], flags: u32, rva: u32) -> usize {
    assert!(
        id < 3 && flags == 0,
        "Ngi32.dll RVA {rva:#x}: unsupported mixer device or detail flags"
    );
    match *header {
        [0x18, 4, 1, 0, 4] => 0,
        [0x18, 6, 1, 0, 4] => 1,
        _ => panic!("Ngi32.dll RVA {rva:#x}: unsupported mixer detail header {header:08x?}"),
    }
}

impl MixerCom for Dx7 {
    // Ngi32.dll RVA 0xce65, mixerGetNumDevs IAT 0x31184.
    fn mixer_get_num_devs(&mut self) -> u32 {
        3
    }

    // Ngi32.dll RVA 0xce88, mixerGetDevCapsA IAT 0x31180.
    fn mixer_get_dev_caps_a(&mut self, id: u32, caps: &mut [u32; 12], size: u32) -> u32 {
        assert!(
            id < 3 && size == 0x30,
            "Ngi32.dll RVA 0xce88: unsupported mixer capability request"
        );
        caps[..2].copy_from_slice(&[0x680001, 0xa00]);
        caps[10..12].copy_from_slice(&[0, 1]);
        0
    }

    // Ngi32.dll RVA 0xceb9, mixerGetLineInfoA IAT 0x3118c.
    fn mixer_get_line_info_a(&mut self, id: u32, line: &mut [u32; 42], flags: u32) -> u32 {
        assert!(
            id < 3 && flags == 3 && line[0] == 0xa8,
            "Ngi32.dll RVA 0xceb9: unsupported mixer line request"
        );
        let component = line[6];
        let (index, target_device) = match component {
            0x1005 => (0, 0),
            0x1008 => (1, id),
            _ => panic!("Ngi32.dll RVA 0xceb9: unsupported mixer component {component:#x}"),
        };
        line[..10].copy_from_slice(&[
            0xa8,
            0,
            index,
            index << 16,
            0x80000001,
            0,
            component,
            1,
            0,
            2,
        ]);
        line[30..34].copy_from_slice(&[index, target_device, 0x640001, 0xa00]);
        0
    }

    // Ngi32.dll RVA 0xcf07, mixerGetLineControlsA IAT 0x31190.
    fn mixer_get_line_controls_a(
        &mut self,
        id: u32,
        header: &[u32; 5],
        flags: u32,
        control: &mut [u32; 37],
    ) -> u32 {
        assert!(
            id < 3 && flags == 2,
            "Ngi32.dll RVA 0xcf07: unsupported mixer device or control flags"
        );
        let control_id = match *header {
            [0x18, 0, 0x50030001, 1, 0x94] => 4,
            [0x18, 0x10000, 0x50030001, 1, 0x94] => 6,
            _ => panic!("Ngi32.dll RVA 0xcf07: unsupported mixer control header {header:08x?}"),
        };
        control[..5].copy_from_slice(&[0x94, control_id, 0x50030001, 1, 0]);
        control[25..37].copy_from_slice(&[0, 0xffff, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0]);
        0
    }

    // Ngi32.dll RVA 0xd006, mixerGetControlDetailsA IAT 0x31178.
    fn mixer_get_control_details_a(
        &mut self,
        id: u32,
        header: &[u32; 5],
        flags: u32,
        raw: &mut u32,
    ) -> u32 {
        let control = control_index(id, header, flags, 0xd006);
        *raw = self.mixer_values[id as usize][control];
        0
    }

    // Ngi32.dll RVA 0xcfec, mixerSetControlDetails IAT 0x3117c.
    fn mixer_set_control_details(
        &mut self,
        id: u32,
        header: &[u32; 5],
        flags: u32,
        raw: u32,
    ) -> u32 {
        let control = control_index(id, header, flags, 0xcfec);
        self.mixer_values[id as usize][control] = raw;
        0
    }
}

#[cfg(test)]
mod tests;
