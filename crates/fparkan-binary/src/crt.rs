//! Подпрограммы статического рантайма MSVC. DLL игры несут
//! байт-в-байт одинаковые копии; здесь одна реализация на все копии.

pub mod control87;
pub mod decimal;
pub mod ld12;
pub mod text;

/// MSVC CRT memcmp. Копии: iron3d.dll RVA 0x000b5af0, services.dll RVA 0x00030a30.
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

/// MSVC CRT strcmp. Копии: ai.dll RVA 0x00022150, ArealMap.dll RVA 0x0002fa60,
/// Behavior.dll RVA 0x0004e4a0, iron3d.dll RVA 0x000b8d60, MisLoad.dll RVA 0x0000afa0,
/// services.dll RVA 0x00014100, Terrain.dll RVA 0x0005a980, Wizard.dll RVA 0x000054f0,
/// World3D.dll RVA 0x0001d8e0.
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

/// MSVC CRT strncmp. Копии: ai.dll RVA 0x0002fda0, AniMesh.dll RVA 0x0001dbb0,
/// ArealMap.dll RVA 0x000357d0, Behavior.dll RVA 0x00054620, Control.dll RVA 0x00038ea0,
/// Effect.dll RVA 0x0001b510, iron3d.dll RVA 0x000bd0b0, Net.dll RVA 0x0000c5e0,
/// Ngi32.dll RVA 0x0002eb80, services.dll RVA 0x00017330, Terrain.dll RVA 0x0005ffe0,
/// Wizard.dll RVA 0x00009980, World3D.dll RVA 0x0001e450.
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

/// MSVC CRT ??_H, последовательный вызов конструкторов элементов массива.
/// Копии: ai.dll RVA 0x2b70, AniMesh.dll RVA 0x28b0, Control.dll RVA 0x1c60,
/// Effect.dll RVA 0x2040, Terrain.dll RVA 0x1330.
/// Возвращаемое слово соответствует EAX исходной процедуры stdcall.
pub fn vector_constructor_iterator(
    mut address: u32,
    stride: u32,
    count: u32,
    mut constructor: impl FnMut(u32) -> u32,
) -> u32 {
    let eax = count.wrapping_sub(1);
    if (eax as i32) < 0 {
        return eax;
    }
    let mut remaining = count;
    loop {
        let eax = constructor(address);
        address = address.wrapping_add(stride);
        remaining = remaining.wrapping_sub(1);
        if remaining == 0 {
            return eax;
        }
    }
}

/// MSVC CRT, Terrain.dll RVA 0x5848b with cleanup at 0x584f5.
pub fn eh_vector_constructor_iterator<S>(
    mut address: u32,
    stride: u32,
    count: u32,
    state: &mut S,
    mut construct: impl FnMut(&mut S, u32),
    mut destroy: impl FnMut(&mut S, u32),
) {
    let mut done = 0u32;
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        while (done as i32) < count as i32 {
            construct(state, address);
            address = address.wrapping_add(stride);
            done = done.wrapping_add(1);
        }
    }));
    if let Err(error) = result {
        // Clean up the completed prefix before continuing the original unwind.
        unwind_vector_destructor(address, stride, done, state, &mut destroy);
        std::panic::resume_unwind(error);
    }
}

/// MSVC CRT, Terrain.dll RVA 0x57e20 with cleanup at 0x57e88.
pub fn eh_vector_destructor_iterator<S>(
    mut address: u32,
    stride: u32,
    mut count: u32,
    state: &mut S,
    mut destroy: impl FnMut(&mut S, u32),
) {
    address = address.wrapping_add(stride.wrapping_mul(count));
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| loop {
        count = count.wrapping_sub(1);
        if (count as i32) < 0 {
            break;
        }
        address = address.wrapping_sub(stride);
        destroy(state, address);
    }));
    if let Err(error) = result {
        // Clean up the elements below the failed callback and resume its unwind.
        unwind_vector_destructor(address, stride, count, state, &mut destroy);
        std::panic::resume_unwind(error);
    }
}

/// MSVC CRT, Terrain.dll RVA 0x57ea0, cleanup from the supplied end pointer.
pub(crate) fn unwind_vector_destructor<S>(
    mut end: u32,
    stride: u32,
    mut count: u32,
    state: &mut S,
    mut destroy: impl FnMut(&mut S, u32),
) {
    loop {
        count = count.wrapping_sub(1);
        if (count as i32) < 0 {
            break;
        }
        end = end.wrapping_sub(stride);
        destroy(state, end);
    }
}
