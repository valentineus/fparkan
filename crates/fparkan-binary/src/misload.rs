/// MisLoad.dll RVA 0x0000afa0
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
