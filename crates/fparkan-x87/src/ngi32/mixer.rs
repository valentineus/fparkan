//! Ngi32.dll mixer control queries and updates across the WinMM boundary.

use crate::X87Stack;

pub trait MixerCom {
    /// Ngi32.dll IAT RVA 0x31184.
    fn mixer_get_num_devs(&mut self) -> u32;
    /// Ngi32.dll IAT RVA 0x31180.
    fn mixer_get_dev_caps_a(&mut self, id: u32, caps: &mut [u32; 12], size: u32) -> u32;
    /// Ngi32.dll IAT RVA 0x3118c.
    fn mixer_get_line_info_a(&mut self, id: u32, line: &mut [u32; 42], flags: u32) -> u32;
    /// Ngi32.dll IAT RVA 0x31190.
    fn mixer_get_line_controls_a(
        &mut self,
        id: u32,
        header: &[u32; 5],
        flags: u32,
        control: &mut [u32; 37],
    ) -> u32;
    /// Ngi32.dll IAT RVA 0x31178.
    fn mixer_get_control_details_a(
        &mut self,
        id: u32,
        header: &[u32; 5],
        flags: u32,
        raw: &mut u32,
    ) -> u32;
    /// Ngi32.dll IAT RVA 0x3117c.
    fn mixer_set_control_details(
        &mut self,
        id: u32,
        header: &[u32; 5],
        flags: u32,
        raw: u32,
    ) -> u32;
}

/// Ngi32.dll RVA 0xce30, enumerate devices and read or write a volume control.
pub fn mix_ce30(
    com: &mut impl MixerCom,
    stack: &mut X87Stack,
    kind: u32,
    write: u32,
    value: &mut u32,
) -> u32 {
    let component = match kind {
        1 => 0x1005,
        2 => 0x1008,
        _ => return kind.wrapping_sub(2) & 0xffffff00,
    };
    let zero = 0; // Ngi32.dll RVA 0x316ac.
    let one = 0x3f800000; // Ngi32.dll RVA 0x316b0.
    let mut caps = [0; 12];
    let mut line = [0; 42];
    let mut control = [0; 37];
    let mut raw = 0;
    let mut hr = 1;
    let count = com.mixer_get_num_devs();
    for id in 0..count {
        hr = com.mixer_get_dev_caps_a(id, &mut caps, 0x30);
        if hr != 0 {
            continue;
        }
        line[0] = 0xa8;
        line[6] = component;
        hr = com.mixer_get_line_info_a(id, &mut line, 3);
        if hr != 0 {
            continue;
        }
        let header = [0x18, line[3], 0x50030001, 1, 0x94];
        hr = com.mixer_get_line_controls_a(id, &header, 2, &mut control);
        if hr != 0 {
            continue;
        }
        let details = [0x18, control[1], 1, 0, 4];
        let lo = control[25];
        let hi = control[26];

        if write & 0xff != 0 {
            stack.fld_m32(*value);
            if (stack.fcom_m32(zero) & 0x500).count_ones() == 1 {
                stack.fstp_st0();
                stack.fld_m32(zero);
            } else if stack.fcom_m32(one) & 0x4100 == 0 {
                stack.fstp_st0();
                stack.fld_m32(one);
            }
            stack.fild_m64(i64::from(hi.wrapping_sub(lo)));
            stack.fxch(1);
            stack.fsub_m32(zero);
            stack.fmulp_st(1);
            stack.fld_m32(one);
            stack.fsub_m32(zero);
            stack.fdivp_st1();
            stack.fiadd_m32(lo as i32);
            let tmp = stack.fstp_m32();
            stack.fld_m32(tmp);
            raw = stack.fistp_m32() as u32;
            hr = com.mixer_set_control_details(id, &details, 0, raw);
        } else {
            *value = 0;
            hr = com.mixer_get_control_details_a(id, &details, 0, &mut raw);
            if hr != 0 {
                continue;
            }
            stack.fild_m64(i64::from(raw.wrapping_sub(lo)));
            stack.fld_m32(one);
            stack.fsub_m32(zero);
            stack.fmulp_st(1);
            stack.fidiv_m32(hi.wrapping_sub(lo) as i32);
            stack.fadd_m32(zero);
            *value = stack.fstp_m32();
        }
    }
    u32::from(hr == 0)
}

/// Ngi32.dll RVA 0xd080, set the volume through the mixer.
pub fn set_volume_d080(
    com: &mut impl MixerCom,
    stack: &mut X87Stack,
    kind: u32,
    mut value: u32,
) -> u32 {
    if kind as i32 <= 0 || kind as i32 > 2 {
        return kind & 0xffffff00;
    }
    mix_ce30(com, stack, kind, 1, &mut value)
}

/// Ngi32.dll RVA 0xd0b0, get the volume through the mixer.
pub fn get_volume_d0b0(
    com: &mut impl MixerCom,
    stack: &mut X87Stack,
    kind: u32,
    output_address: u32,
    value: &mut u32,
) -> u32 {
    if output_address == 0 {
        return 0;
    }
    *value = 0;
    if kind as i32 <= 0 || kind as i32 > 2 {
        return output_address & 0xffffff00;
    }
    mix_ce30(com, stack, kind, 0, value)
}

#[cfg(test)]
mod tests;
