// MSVC CRT, fgets на логических байтах FILE. World3D.dll RVA 0x17a24,
// Behavior.dll 0x4d847, iron3d.dll 0xb507b, Net.dll 0x808d, Terrain.dll 0x58a9a.
pub fn fgets(dst: &mut [u8], n: i32, src: &mut &[u8], flags: &mut u32) -> bool {
    if n <= 0 {
        return false;
    }
    let mut count = 0;
    while count < (n - 1) as usize {
        let Some((&byte, rest)) = src.split_first() else {
            *flags |= 0x10;
            if count == 0 {
                return false;
            }
            break;
        };
        *src = rest;
        *dst.get_mut(count)
            .expect("World3D.dll RVA 0x17a5c: fgets за границей буфера") = byte;
        count += 1;
        if byte == b'\n' {
            break;
        }
    }
    *dst.get_mut(count)
        .expect("World3D.dll RVA 0x17a68: fgets за границей буфера") = 0;
    true
}

// MSVC CRT World3D.dll RVA 0x1765f и 0x1bc61, формат "%d %s %s" у 0x26bec.
pub fn sscanf_d_s_s(input: &[u8], id: &mut u32, first: &mut [u8], second: &mut [u8]) -> i32 {
    let whitespace = |byte: u8| matches!(byte, b' ' | 9..=13);
    let mut at = 0;
    while input.get(at).is_some_and(|&byte| whitespace(byte)) {
        at += 1;
    }
    let mut negative = false;
    match input.get(at) {
        Some(b'-') => {
            negative = true;
            at += 1;
        }
        Some(b'+') => at += 1,
        _ => {}
    }
    if matches!(input.get(at), None | Some(0)) {
        return -1;
    }
    let start = at;
    let mut value = 0u32;
    while let Some(&byte @ b'0'..=b'9') = input.get(at) {
        value = value.wrapping_mul(10).wrapping_add(u32::from(byte - b'0'));
        at += 1;
    }
    if at == start {
        return 0;
    }
    *id = if negative {
        value.wrapping_neg()
    } else {
        value
    };

    let mut assigned = 1;
    for dst in [first, second] {
        while input.get(at).is_some_and(|&byte| whitespace(byte)) {
            at += 1;
        }
        if matches!(input.get(at), None | Some(0)) {
            return assigned;
        }
        let mut count = 0;
        while let Some(&byte) = input.get(at) {
            if byte == 0 || whitespace(byte) {
                break;
            }
            *dst.get_mut(count)
                .expect("World3D.dll RVA 0x1bc61: sscanf за границей буфера") = byte;
            at += 1;
            count += 1;
        }
        *dst.get_mut(count)
            .expect("World3D.dll RVA 0x1bc61: sscanf за границей буфера") = 0;
        assigned += 1;
    }
    assigned
}

#[cfg(test)]
mod tests;
