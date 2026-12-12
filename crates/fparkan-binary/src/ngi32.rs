/// Ngi32.dll RVA 0x15b9d. MOV EAX,1 / RET.
pub fn seh_filter_15b9d() -> u32 {
    1
}

/// Ngi32.dll RVA 0x0002eb80
///
/// Левый срез должен содержать `count` байт или нулевой байт в этом
/// диапазоне. Правый срез должен быть читаем до первого различия
/// включительно или до конца просмотренной части левого среза.
pub fn strncmp(left: &[u8], right: &[u8], count: u32) -> i32 {
    if count == 0 {
        return 0;
    }

    let mut scanned = 0;
    let mut remaining = count;
    while remaining != 0 {
        let byte = left[scanned];
        scanned += 1;
        remaining -= 1;
        if byte == 0 {
            break;
        }
    }

    let mut offset = 0;
    let (right_byte, left_byte) = loop {
        let right_byte = right[offset];
        let left_byte = left[offset];
        offset += 1;
        if right_byte != left_byte || offset == scanned {
            break (right_byte, left_byte);
        }
    };

    if right_byte > left_byte {
        return -1;
    }
    if right_byte == left_byte {
        return 0;
    }
    1
}
