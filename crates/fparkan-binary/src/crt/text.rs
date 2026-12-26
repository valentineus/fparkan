mod scan;

pub use scan::{CrtScanCursor, CrtScanError};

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
    let input = input.split(|&byte| byte == 0).next().unwrap_or_default();
    let mut cursor = CrtScanCursor::new(input);
    *id = match cursor.scan_decimal_word_1bc61() {
        Ok(value) => value,
        Err(CrtScanError::EndOfInput) => return -1,
        Err(CrtScanError::NoMatch) => return 0,
    };

    let mut assigned = 1;
    for dst in [first, second] {
        let Ok(word) = cursor.scan_word_1bc61() else {
            return assigned;
        };
        for (index, &byte) in word.iter().enumerate() {
            *dst.get_mut(index)
                .expect("World3D.dll RVA 0x1bc61: sscanf за границей буфера") = byte;
        }
        *dst.get_mut(word.len())
            .expect("World3D.dll RVA 0x1bc61: sscanf за границей буфера") = 0;
        assigned += 1;
    }
    assigned
}

#[cfg(test)]
mod tests;
