/// services.dll RVA 0x12b23. __CxxThrowException@8, up to the Win32 call.
pub fn cxx_throw_exception(
    object: u32,
    throw_info: u32,
    raise_exception: impl FnOnce(u32, u32, u32, &[u32]),
) {
    let mut record = [0xe06d_7363, 1, 0, 0, 3, 0x1993_0520, 0, 0];
    record[6] = object;
    record[7] = throw_info;
    raise_exception(record[0], record[1], record[4], &record[5..]);
}

/// services.dll RVA 0x00030a30
///
/// Оба среза должны содержать `count` байт. При выровненном начале и
/// неполном последнем слове оба среза должны включать слово целиком.
pub fn memcmp(left: &[u8], right: &[u8], mut count: u32) -> i32 {
    if count == 0 {
        return 0;
    }

    let mut offset = 0;
    if (left.as_ptr() as usize | right.as_ptr() as usize) & 3 != 0 {
        if count & 1 != 0 {
            let left_byte = left[0];
            let right_byte = right[0];
            if left_byte != right_byte {
                return if left_byte < right_byte { -1 } else { 1 };
            }
            offset += 1;
            count -= 1;
            if count == 0 {
                return 0;
            }
        }

        loop {
            let left_byte = left[offset];
            let right_byte = right[offset];
            if left_byte != right_byte {
                return if left_byte < right_byte { -1 } else { 1 };
            }

            let left_byte = left[offset + 1];
            let right_byte = right[offset + 1];
            if left_byte != right_byte {
                return if left_byte < right_byte { -1 } else { 1 };
            }

            offset += 2;
            count -= 2;
            if count == 0 {
                return 0;
            }
        }
    }

    let mut tail = count & 3;
    let mut words = count >> 2;
    while words != 0 {
        let left_word = u32::from_le_bytes(left[offset..offset + 4].try_into().unwrap());
        let right_word = u32::from_le_bytes(right[offset..offset + 4].try_into().unwrap());
        offset += 4;
        words -= 1;
        if left_word != right_word {
            let left_word = u32::from_le_bytes(left[offset - 4..offset].try_into().unwrap());
            let right_word = u32::from_le_bytes(right[offset - 4..offset].try_into().unwrap());
            let left_byte = left_word as u8;
            let right_byte = right_word as u8;
            if left_byte != right_byte {
                return if left_byte < right_byte { -1 } else { 1 };
            }

            let left_byte = (left_word >> 8) as u8;
            let right_byte = (right_word >> 8) as u8;
            if left_byte != right_byte {
                return if left_byte < right_byte { -1 } else { 1 };
            }

            let left_word = left_word >> 16;
            let right_word = right_word >> 16;
            let left_byte = left_word as u8;
            let right_byte = right_word as u8;
            if left_byte != right_byte {
                return if left_byte < right_byte { -1 } else { 1 };
            }

            return if left_word >> 8 < right_word >> 8 {
                -1
            } else {
                1
            };
        }
    }

    if tail == 0 {
        return 0;
    }

    let left_word = u32::from_le_bytes(left[offset..offset + 4].try_into().unwrap());
    let right_word = u32::from_le_bytes(right[offset..offset + 4].try_into().unwrap());
    let left_byte = left_word as u8;
    let right_byte = right_word as u8;
    if left_byte != right_byte {
        return if left_byte < right_byte { -1 } else { 1 };
    }
    tail -= 1;
    if tail == 0 {
        return 0;
    }

    let left_byte = (left_word >> 8) as u8;
    let right_byte = (right_word >> 8) as u8;
    if left_byte != right_byte {
        return if left_byte < right_byte { -1 } else { 1 };
    }
    tail -= 1;
    if tail == 0 {
        return 0;
    }

    let left_byte = left_word & 0xff0000;
    let right_byte = right_word & 0xff0000;
    if left_byte != right_byte {
        return if left_byte < right_byte { -1 } else { 1 };
    }

    0
}

/// services.dll RVA 0x00014100
///
/// Строки завершаются нулевым байтом. Левый срез должен включать все
/// байты до ближайшей границы 4-байтового выравнивания после нуля.
pub fn strcmp(mut left: &[u8], mut right: &[u8]) -> i32 {
    if left.as_ptr() as usize & 3 != 0 {
        if left.as_ptr() as usize & 1 != 0 {
            let left_byte = left[0];
            let right_byte = right[0];
            if left_byte != right_byte {
                return if left_byte < right_byte { -1 } else { 1 };
            }
            if left_byte == 0 {
                return 0;
            }
            left = &left[1..];
            right = &right[1..];
        }

        if left.as_ptr() as usize & 2 != 0 {
            let left_word = u16::from_le_bytes(left[..2].try_into().unwrap());
            let left_byte = left_word as u8;
            let right_byte = right[0];
            if left_byte != right_byte {
                return if left_byte < right_byte { -1 } else { 1 };
            }
            if left_byte == 0 {
                return 0;
            }

            let left_byte = (left_word >> 8) as u8;
            let right_byte = right[1];
            if left_byte != right_byte {
                return if left_byte < right_byte { -1 } else { 1 };
            }
            if left_byte == 0 {
                return 0;
            }
            left = &left[2..];
            right = &right[2..];
        }
    }

    loop {
        let left_word = u32::from_le_bytes(left[..4].try_into().unwrap());
        let left_byte = left_word as u8;
        let right_byte = right[0];
        if left_byte != right_byte {
            return if left_byte < right_byte { -1 } else { 1 };
        }
        if left_byte == 0 {
            return 0;
        }

        let left_byte = (left_word >> 8) as u8;
        let right_byte = right[1];
        if left_byte != right_byte {
            return if left_byte < right_byte { -1 } else { 1 };
        }
        if left_byte == 0 {
            return 0;
        }

        let left_word = left_word >> 16;
        let left_byte = left_word as u8;
        let right_byte = right[2];
        if left_byte != right_byte {
            return if left_byte < right_byte { -1 } else { 1 };
        }
        if left_byte == 0 {
            return 0;
        }

        let left_byte = (left_word >> 8) as u8;
        let right_byte = right[3];
        if left_byte != right_byte {
            return if left_byte < right_byte { -1 } else { 1 };
        }
        left = &left[4..];
        right = &right[4..];
        if left_byte == 0 {
            return 0;
        }
    }
}

/// services.dll RVA 0x00017330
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
