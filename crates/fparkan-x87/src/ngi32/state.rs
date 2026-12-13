// GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.

/// Ngi32.dll .data 0x346b8..0x347f8 as (render state, value) pairs, file
/// contents: the six rows of five at RVA 0x346e0 and the five pairs before
/// and after them (the last five are the start of the record list at
/// 0x347d0, which 0x6940 rewrites at run time).
#[rustfmt::skip]
pub const BLEND_PAIRS: [(u32, u32); 40] = [
    (0, 0), (0, 0), (0, 0), (0, 0), (0, 0),
    (19, 2), (20, 1), (25, 8), (15, 0), (27, 0),
    (19, 5), (20, 1), (25, 7), (15, 1), (27, 1),
    (19, 5), (20, 2), (25, 7), (15, 1), (27, 1),
    (19, 1), (20, 3), (25, 7), (15, 1), (27, 1),
    (19, 5), (20, 6), (25, 7), (15, 1), (27, 1),
    (19, 9), (20, 3), (25, 7), (15, 1), (27, 1),
    (0, 18), (1, 0), (17, 1), (0, 16), (1, u32::MAX),
];

/// Ngi32.dll RVA 0x8680. Saves the blend mode and applies five cached states.
pub fn set_blend_mode(
    renderer: &mut [u32; 267],
    mode: u32,
    mut emit: impl FnMut(u32, u32, &[u32; 267]) -> u32,
) -> u32 {
    let previous = renderer[0xf4 / 4];
    renderer[0xf4 / 4] = mode;
    let address = 0x346e0_u32.wrapping_add(mode.wrapping_mul(40));
    let start = (address.wrapping_sub(0x346b8) / 8) as usize;
    for index in start..start + 5 {
        let &(state, value) = BLEND_PAIRS
            .get(index)
            .expect("Ngi32.dll RVA 0x8680: blend state table access out of bounds");
        let cached = &mut renderer[71 + state as usize];
        if *cached != value {
            *cached = value;
            emit(state, value, renderer);
        }
    }
    previous
}

/// Ngi32.dll RVA 0x86e0. Copies the cached state after the signed range check.
pub fn get_render_state(
    renderer: &[u32; 267],
    state: u32,
    output: &mut u32,
    output_address: u32,
) -> u32 {
    if state as i32 >= 156 {
        return state;
    }
    let offset = 0x11c_u32.wrapping_add(state.wrapping_mul(4));
    *output = *renderer
        .get((offset / 4) as usize)
        .expect("Ngi32.dll RVA 0x86e0: renderer cache access out of bounds");
    output_address
}

/// Ngi32.dll RVA 0x8700. Writes an unlocked state and records the device result.
pub fn set_render_state(
    renderer: &mut [u32; 267],
    device: bool,
    eax: u32,
    hresult: &mut u32,
    state: u32,
    value: u32,
    mut emit: impl FnMut(u32, u32, &[u32; 267]) -> u32,
) -> u32 {
    if !device {
        return eax;
    }
    let flag_offset = 0x38c_u32.wrapping_add(state);
    let flag_word = renderer
        .get((flag_offset / 4) as usize)
        .expect("Ngi32.dll RVA 0x8700: renderer flag access out of bounds");
    if (flag_word >> (flag_offset % 4 * 8)) as u8 != 0 {
        return state;
    }
    let offset = 0x11c_u32.wrapping_add(state.wrapping_mul(4));
    let cached = renderer
        .get_mut((offset / 4) as usize)
        .expect("Ngi32.dll RVA 0x8700: renderer cache access out of bounds");
    if *cached == value {
        return state;
    }
    *cached = value;
    *hresult = emit(state, value, renderer);
    *hresult
}
