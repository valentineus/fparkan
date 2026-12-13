/// Behavior.dll RVA 0x4c6e8. __CxxThrowException@8, up to the Win32 call.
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

/// Behavior.dll RVA 0x48240.
///
/// `source` завершается нулевым байтом, `destination` вмещает токен и нуль.
pub fn scan_expression_token(source: &[u8], destination: &mut [u8], next: &mut u32) -> u32 {
    let mut input = 0;
    let mut output = 0;
    while source[input] != 0 && source[input] as i8 <= 32 {
        input += 1;
    }

    let first = source[input];
    if first.is_ascii_digit() || first == b'.' {
        let mut dot = first == b'.';
        let mut sign = false;
        while source[input] as i8 > 32 {
            let byte = source[input];
            match byte {
                b'0'..=b'9' => sign = false,
                b'.' => {
                    if dot {
                        break;
                    }
                    dot = true;
                    sign = false;
                }
                b'e' | b'E' => {
                    sign = true;
                    dot = false;
                }
                b'+' | b'-' => {
                    if !sign {
                        break;
                    }
                    sign = false;
                }
                _ => break,
            }
            destination[output] = byte;
            input += 1;
            output += 1;
        }
    } else if (first as i8 > 32 && first < b'0') || first == b'^' || first == b'|' {
        destination[0] = first;
        destination[1] = 0;
        input += 1;
        while source[input] != 0 && source[input] as i8 <= 32 {
            input += 1;
        }
        *next = input as u32;
        return 1;
    } else {
        while matches!(source[input], b'A'..=b'z' | b'0'..=b'9') || source[input] == b'_' {
            destination[output] = source[input];
            input += 1;
            output += 1;
        }
    }

    while source[input] != 0 && source[input] as i8 <= 32 {
        input += 1;
    }
    *next = input as u32;
    destination[output] = 0;
    1
}

/// Behavior.dll RVA 0x00048ca0.
///
/// Поля объекта содержат адрес таблицы методов, знаковую ёмкость и смещение
/// буфера. Нулевое смещение обозначает пустой указатель.
pub fn assign_string<'a>(
    object: &'a mut [u32; 3],
    source: u32,
    spare: u32,
    memory: &mut [u8],
    delete: impl FnOnce(u32),
    allocate: impl FnOnce(u32) -> u32,
) -> &'a mut [u32; 3] {
    if source != 0 {
        let mut length = 0u32;
        while memory[source.wrapping_add(length) as usize] != 0 {
            length = length.wrapping_add(1);
        }

        if length as i32 > object[1] as i32 {
            if object[2] != 0 {
                delete(object[2]);
            }
            object[2] = 0;
            object[1] = 0;

            if length as i32 > 0 {
                object[1] = spare.wrapping_add(length);
                let size = object[1].wrapping_add(1);
                object[2] = allocate(size);
                let mut i = 0u32;
                while (i as i32) < size as i32 {
                    memory[object[2].wrapping_add(i) as usize] = 0;
                    i = i.wrapping_add(1);
                }
            } else {
                object[1] = 0;
                object[2] = 0;
            }
        }

        if length as i32 > 0 {
            let mut i = 0u32;
            loop {
                let byte = memory[source.wrapping_add(i) as usize];
                memory[object[2].wrapping_add(i) as usize] = byte;
                if byte == 0 {
                    break;
                }
                i = i.wrapping_add(1);
            }
        }
    } else {
        if object[2] != 0 {
            delete(object[2]);
        }
        object[2] = 0;
        object[1] = 0;
    }

    object
}

/// Behavior.dll RVA 0x00047430.
pub fn assign_first_string<'a>(
    objects: &'a mut [[u32; 3]; 3],
    source: u32,
    spare: u32,
    memory: &mut [u8],
    delete: impl FnOnce(u32),
    allocate: impl FnOnce(u32) -> u32,
) -> &'a mut [u32; 3] {
    assign_string(&mut objects[0], source, spare, memory, delete, allocate)
}

/// Behavior.dll RVA 0x00047440.
pub fn assign_second_string<'a>(
    objects: &'a mut [[u32; 3]; 3],
    source: u32,
    spare: u32,
    memory: &mut [u8],
    delete: impl FnOnce(u32),
    allocate: impl FnOnce(u32) -> u32,
) -> &'a mut [u32; 3] {
    assign_string(&mut objects[1], source, spare, memory, delete, allocate)
}

/// Behavior.dll RVA 0x00047450.
pub fn assign_third_string<'a>(
    objects: &'a mut [[u32; 3]; 3],
    source: u32,
    spare: u32,
    memory: &mut [u8],
    delete: impl FnOnce(u32),
    allocate: impl FnOnce(u32) -> u32,
) -> &'a mut [u32; 3] {
    assign_string(&mut objects[2], source, spare, memory, delete, allocate)
}

#[cfg(test)]
mod string_tests;
