use super::rows::{fill, finish, Span, Surface};

// Ngi32.dll RVA 0x103f0
pub fn polygon(
    obj: &mut Surface,
    rows: &mut [Span],
    pixels: &mut [u8],
    stack: &mut crate::X87Stack,
    color: u32,
    points: &[[f32; 2]],
) -> u32 {
    let count = points.len() as i32;
    crate::scan_push(stack, f32::MAX);
    let mut top = None;
    for (index, point) in points.iter().enumerate() {
        if crate::scan_greater(stack, point[1]) {
            crate::scan_pop(stack);
            top = Some(index);
            crate::scan_push(stack, point[1]);
        }
    }
    let mut y = crate::scan_round_pop(stack).max(0);
    let mut l_end = y - 1;
    let mut r_end = y - 1;
    let mut remaining = count;
    let mut moved = false;
    if count <= 0 {
        return l_end as u32;
    }

    let mut l = top.expect("Ngi32.dll RVA 0x103f0: missing top vertex");
    let mut r = l;
    let last = count as usize - 1;
    // The original loads the bit pattern of the vertex count with FLD.
    crate::scan_push(stack, f32::from_bits(count as u32));
    let (mut dxl, mut dxr, mut xr) = (0.0, 0.0, 0.0);
    loop {
        while l_end <= y && remaining > 0 {
            let next = if l == 0 { last } else { l - 1 };
            crate::scan_pop(stack);
            crate::scan_push(stack, points[next][1]);
            l_end = crate::scan_round_pop(stack).min(obj[31] as i32);
            remaining -= 1;
            dxl = crate::scan_edge(stack, points[l], points[next], y);
            l = next;
        }
        while r_end <= y && remaining > 0 {
            let next = if r == last { 0 } else { r + 1 };
            crate::scan_push(stack, points[next][1]);
            r_end = crate::scan_round_pop(stack).min(obj[31] as i32);
            remaining -= 1;
            dxr = crate::scan_edge(stack, points[r], points[next], y);
            r = next;
            xr = crate::scan_store_pop(stack);
        }
        while y < l_end && y < r_end {
            let (left, mut right) = crate::scan_step(stack, dxl, dxr, &mut xr);
            let left = left.max(0);
            if right >= obj[30] as i32 {
                right = (obj[30] as i32).wrapping_sub(1);
            }
            let row = rows
                .get_mut(y as usize)
                .expect("Ngi32.dll RVA 0x103f0: row index outside span table");
            y += 1;
            if left > right {
                continue;
            }
            if row[0] == i32::MAX as u32 {
                row[..3].copy_from_slice(&[left as u32, right as u32, color]);
                obj[33] = (obj[33] & !255) | 1;
                continue;
            }

            let old_left = row[0] as i32;
            let old_right = row[1] as i32;
            let replace = if row[2] != color {
                true
            } else if left < old_left {
                if right < old_left {
                    true
                } else {
                    row[0] = left as u32;
                    if right > old_right {
                        row[1] = right as u32;
                    }
                    false
                }
            } else if left > old_right {
                true
            } else {
                if right > old_right {
                    row[1] = right as u32;
                }
                false
            };
            if replace {
                row.copy_within(..3, 3);
                row[..3].copy_from_slice(&[left as u32, right as u32, color]);
                moved = true;
            }
        }
        if remaining <= 0 {
            break;
        }
    }

    crate::scan_pop(stack);
    if !moved {
        return 0;
    }

    let mut eax = obj[31];
    let mut offset = obj[28];
    for row_index in 0..obj[31] as i32 {
        let row = rows
            .get_mut(row_index as usize)
            .expect("Ngi32.dll RVA 0x103f0: row index outside span table");
        let left = row[3];
        let right = row[4];
        eax = left;
        if (left as i32) < right as i32 {
            eax = fill(
                pixels,
                offset.wrapping_add(left.wrapping_mul(2)),
                right.wrapping_sub(left).wrapping_add(1),
                row[5],
                stack,
            );
            row[3] = 0x7fff_ffff;
            row[4] = 0x8000_0000;
        }
        offset = offset.wrapping_add(obj[29]);
    }
    finish(stack, eax)
}
