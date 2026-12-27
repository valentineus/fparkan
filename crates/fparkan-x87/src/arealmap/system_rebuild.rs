//! Statistics and cell histogram rebuilt by System after its bounds change.

use crate::arealmap::arrays::player_rows::{throw, PlayerRowCall, PlayerRowMemory};
use crate::ngi32::driver::Heap;
use crate::X87Stack;

/// Virtual calls, stream operations and allocation used by `+1d910`.
pub trait SystemRebuildHost: PlayerRowMemory {
    fn area_count(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        system: u32,
        method: u32,
        site: u32,
    ) -> u32;
    fn area_row(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        system: u32,
        method: u32,
        index: u32,
        site: u32,
    ) -> u32;
    fn log(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        rva: u32,
        stream: u32,
        arg: u32,
        site: u32,
    ) -> u32;
}

/// Addresses used for the original image and the stack exception object.
#[derive(Clone, Copy, Debug)]
pub struct SystemRebuildCall {
    pub image: u32,
    pub exception: u32,
}

fn area_count(
    heap: &mut Heap,
    stack: &mut X87Stack,
    system: u32,
    table_site: u32,
    site: u32,
    host: &mut impl SystemRebuildHost,
) -> u32 {
    let table = heap.word(system, table_site);
    let method = heap.word(table.wrapping_add(0x14), site);
    host.area_count(heap, stack, system, method, site)
}

fn area_row(
    heap: &mut Heap,
    stack: &mut X87Stack,
    system: u32,
    index: u32,
    table_site: u32,
    site: u32,
    host: &mut impl SystemRebuildHost,
) -> u32 {
    let table = heap.word(system, table_site);
    let method = heap.word(table.wrapping_add(0x18), site);
    host.area_row(heap, stack, system, method, index, site)
}

fn log_line(
    heap: &mut Heap,
    stack: &mut X87Stack,
    image: u32,
    host: &mut impl SystemRebuildHost,
    site: u32,
    ops: &[(u32, u32, u32)],
) {
    let mut stream = host.log(heap, stack, 0x2d360, image.wrapping_add(0x43420), 0, site);
    for &(rva, arg, site) in ops {
        let arg = if rva == 0x2ced0 {
            image.wrapping_add(arg)
        } else {
            arg
        };
        stream = host.log(heap, stack, rva, stream, arg, site);
    }
}

fn allocation_error(heap: &mut Heap, call: SystemRebuildCall) -> [u32; 6] {
    throw(
        heap,
        PlayerRowCall {
            image: call.image,
            exception: call.exception,
            seh: 0,
        },
        8,
        0x3d2a8,
    )
}

/// The append-only use of ArealMap.dll `+28280` in the histogram builder.
fn grow_histogram_28280(
    heap: &mut Heap,
    old: u32,
    used: u32,
    new_capacity: u32,
    call: SystemRebuildCall,
    host: &mut impl SystemRebuildHost,
) -> Result<u32, [u32; 6]> {
    let new = host.allocate(heap, new_capacity.wrapping_mul(4), 0x282e7);
    if new == 0 {
        return Err(allocation_error(heap, call));
    }
    let mut i = 0_u32;
    while (i as i32) < (used as i32) {
        let value = heap.word(old.wrapping_add(i.wrapping_mul(4)), 0x28324);
        heap.set_word(new.wrapping_add(i.wrapping_mul(4)), value, 0x28327);
        i = i.wrapping_add(1);
    }
    if old != 0 {
        host.delete(heap, old, 0x2838c);
    }
    Ok(new)
}

fn rebuild_scale(heap: &mut Heap, stack: &mut X87Stack, system: u32) {
    stack.fld_m32(heap.word(system.wrapping_add(0x1a4), 0x1d92d));
    stack.fsub_m32(heap.word(system.wrapping_add(0x198), 0x1d933));
    let dx = stack.fst_m32();
    let x_status = stack.fcomp_m32(0x42c8_0000);
    if x_status & 0x0100 == 0 {
        stack.fld_m32(heap.word(system.wrapping_add(0x1a8), 0x1d94d));
        stack.fsub_m32(heap.word(system.wrapping_add(0x19c), 0x1d953));
        let y_status = stack.fcom_m32(0x42c8_0000);
        if y_status & 0x0100 == 0 {
            let width = heap.word(system.wrapping_add(0x1bc), 0x1d968);
            let height = heap.word(system.wrapping_add(0x1c0), 0x1d96e);
            stack.fild_m32(width as i32);
            stack.fdiv_m32(dx);
            let sx = stack.fstp_m32();
            heap.set_word(system.wrapping_add(0x1b0), sx, 0x1d984);
            stack.fild_m32(height as i32);
            stack.fdiv_st0_st1();
            let sy = stack.fstp_m32();
            heap.set_word(system.wrapping_add(0x1b4), sy, 0x1d990);
            stack.fstp_st0();
            return;
        }
        stack.fstp_st0();
    }
    heap.set_word(system.wrapping_add(0x1b0), 0x3f80_0000, 0x1d9a1);
    heap.set_word(system.wrapping_add(0x1b4), 0x3f80_0000, 0x1d9a7);
}

/// ArealMap.dll RVA `0x1d910`. Recalculate grid scales, log area statistics,
/// then rebuild the per-cell hit histogram. The original receives two unused
/// words (`128, 128`) from the message handler.
pub fn rebuild_system_statistics_1d910(
    heap: &mut Heap,
    stack: &mut X87Stack,
    system: u32,
    call: SystemRebuildCall,
    host: &mut impl SystemRebuildHost,
) -> Result<u32, [u32; 6]> {
    rebuild_scale(heap, stack, system);

    let first_count = area_count(heap, stack, system, 0x1d9ad, 0x1d9e3, host);
    let mut total = 0_i32;
    let mut typed_total = 0_i32;
    let mut all_minimum = i32::MAX;
    let mut all_maximum = 0_i32;
    let mut typed_minimum = i32::MAX;
    let mut typed_maximum = 0_i32;
    let mut typed_count = 0_i32;
    let mut typed_squares = 0_u32;
    if (first_count as i32) > 0 {
        let mut index = 0_i32;
        loop {
            let row = area_row(heap, stack, system, index as u32, 0x1d9ee, 0x1d9f2, host);
            let value = heap.word(row.wrapping_add(4), 0x1d9f5) as i32;
            total = total.wrapping_add(value);
            if value < all_minimum {
                all_minimum = value;
            }
            if value > all_maximum {
                all_maximum = value;
            }
            let row = area_row(heap, stack, system, index as u32, 0x1da18, 0x1da1c, host);
            let area_record = heap.word(row, 0x1da1f);
            if heap.word(area_record.wrapping_add(0x20), 0x1da21) != 0 {
                let product = value.wrapping_mul(value);
                stack.fild_m32(product);
                stack.fadd_m32(typed_squares);
                typed_squares = stack.fstp_m32();
                typed_total = typed_total.wrapping_add(value);
                typed_count = typed_count.wrapping_add(1);
                if value < typed_minimum {
                    typed_minimum = value;
                }
                if value > typed_maximum {
                    typed_maximum = value;
                }
            }
            index = index.wrapping_add(1);
            let count = area_count(heap, stack, system, 0x1da5e, 0x1da62, host);
            if index >= count as i32 {
                break;
            }
        }
    }

    stack.fild_m32(total);
    let sum_all_bits = stack.fstp_m32();
    let all_count = area_count(heap, stack, system, 0x1da73, 0x1da7a, host);
    stack.fild_m32(all_count as i32);
    stack.fdivr_m32(sum_all_bits);
    let all_mean_bits = stack.fstp_m32();

    let typed_mean_bits = if typed_count > 0 {
        stack.fild_m32(typed_total);
        stack.fidiv_m32(typed_count);
        stack.fstp_m32()
    } else {
        0
    };
    if typed_count > 0 {
        stack.fild_m32(typed_count);
        stack.fdivr_m32(typed_squares);
        typed_squares = stack.fstp_m32();
    } else {
        typed_squares = 0;
    }

    let mut all_squared_deviations = 0_u32;
    let mut typed_squared_deviations = 0_u32;
    let mut index = 0_i32;
    let mut count = area_count(heap, stack, system, 0x1dac1, 0x1dac4, host);
    while (count as i32) > 0 && index < count as i32 {
        let row = area_row(heap, stack, system, index as u32, 0x1dacb, 0x1dacf, host);
        let value_bits = heap.word(row.wrapping_add(4), 0x1dad2);
        stack.fild_m32(value_bits as i32);
        let rounded_value = stack.fst_m32();
        stack.fsub_m32(all_mean_bits);
        stack.fld_st(0);
        stack.fmul_st0_st1();
        stack.fadd_m32(all_squared_deviations);
        all_squared_deviations = stack.fstp_m32();
        stack.fstp_st0();
        let row = area_row(heap, stack, system, index as u32, 0x1dad5, 0x1daf7, host);
        let area_record = heap.word(row, 0x1dafa);
        if heap.word(area_record.wrapping_add(0x20), 0x1dafc) != 0 {
            stack.fld_m32(rounded_value);
            stack.fsub_m32(typed_mean_bits);
            stack.fld_st(0);
            stack.fmul_st0_st1();
            stack.fadd_m32(typed_squared_deviations);
            typed_squared_deviations = stack.fstp_m32();
            stack.fstp_st0();
        }
        index = index.wrapping_add(1);
        count = area_count(heap, stack, system, 0x1db19, 0x1db1d, host);
    }

    stack.fld_m32(all_squared_deviations);
    stack.fsqrt();
    let all_root_bits = stack.fstp_m32();
    let count = area_count(heap, stack, system, 0x1db2a, 0x1db31, host);
    stack.fild_m32(count as i32);
    stack.fdivr_m32(all_root_bits);
    let all_mean_square_difference = stack.fstp_m32();

    let typed_mean_square_difference = if typed_count > 0 {
        stack.fild_m32(typed_count);
        stack.fdivr_m32(typed_squared_deviations);
        stack.fsqrt();
        stack.fstp_m32()
    } else {
        0
    };

    let max_y = heap.word(system.wrapping_add(0x1a8), 0x1db60);
    let max_x = heap.word(system.wrapping_add(0x1a4), 0x1db66);
    let min_y = heap.word(system.wrapping_add(0x19c), 0x1db6c);
    let min_x = heap.word(system.wrapping_add(0x198), 0x1db78);
    log_line(
        heap,
        stack,
        call.image,
        host,
        0x1db9c,
        &[
            (0x2ced0, 0x3e730, 0x1dba3),
            (0x2d250, min_x, 0x1dbaa),
            (0x2ced0, 0x3e73c, 0x1dbb1),
            (0x2d250, min_y, 0x1dbb8),
            (0x2ced0, 0x3e740, 0x1dbbf),
            (0x2d250, max_x, 0x1dbc6),
            (0x2ced0, 0x3e748, 0x1dbcd),
            (0x2d250, max_y, 0x1dbd4),
            (0x2ced0, 0x3e74c, 0x1dbdb),
        ],
    );

    log_line(
        heap,
        stack,
        call.image,
        host,
        0x1dbec,
        &[(0x2ced0, 0x3e750, 0x1dbf3)],
    );
    let count = area_count(heap, stack, system, 0x1dbf8, 0x1dbfb, host);
    log_line(
        heap,
        stack,
        call.image,
        host,
        0x1dc0b,
        &[(0x2ced0, 0x3e764, 0x1dc12), (0x2cfe0, count, 0x1dc19)],
    );
    log_line(
        heap,
        stack,
        call.image,
        host,
        0x1dc2f,
        &[
            (0x2ced0, 0x3e780, 0x1dc36),
            (0x2d250, all_mean_bits, 0x1dc3d),
        ],
    );
    log_line(
        heap,
        stack,
        call.image,
        host,
        0x1dc53,
        &[
            (0x2ced0, 0x3e79c, 0x1dc5a),
            (0x2d250, all_mean_square_difference, 0x1dc61),
        ],
    );
    log_line(
        heap,
        stack,
        call.image,
        host,
        0x1dc77,
        &[
            (0x2ced0, 0x3e7b8, 0x1dc7e),
            (0x2cfe0, all_minimum as u32, 0x1dc85),
        ],
    );
    log_line(
        heap,
        stack,
        call.image,
        host,
        0x1dc9b,
        &[
            (0x2ced0, 0x3e7d4, 0x1dca2),
            (0x2cfe0, all_maximum as u32, 0x1dca9),
        ],
    );
    log_line(
        heap,
        stack,
        call.image,
        host,
        0x1dcba,
        &[(0x2ced0, 0x3e7f0, 0x1dcc1)],
    );
    log_line(
        heap,
        stack,
        call.image,
        host,
        0x1dcd3,
        &[
            (0x2ced0, 0x3e80c, 0x1dcda),
            (0x2cfe0, typed_count as u32, 0x1dce1),
        ],
    );
    log_line(
        heap,
        stack,
        call.image,
        host,
        0x1dcf7,
        &[
            (0x2ced0, 0x3e828, 0x1dcfe),
            (0x2d250, typed_mean_bits, 0x1dd05),
        ],
    );
    log_line(
        heap,
        stack,
        call.image,
        host,
        0x1dd1b,
        &[
            (0x2ced0, 0x3e844, 0x1dd22),
            (0x2d250, typed_squares, 0x1dd29),
        ],
    );
    log_line(
        heap,
        stack,
        call.image,
        host,
        0x1dd3f,
        &[
            (0x2ced0, 0x3e860, 0x1dd46),
            (0x2d250, typed_mean_square_difference, 0x1dd4d),
        ],
    );
    log_line(
        heap,
        stack,
        call.image,
        host,
        0x1dd63,
        &[
            (0x2ced0, 0x3e87c, 0x1dd6a),
            (0x2cfe0, typed_minimum as u32, 0x1dd71),
        ],
    );

    // +1dd76 emits the maximum typed vertex count.
    log_line(
        heap,
        stack,
        call.image,
        host,
        0x1dd87,
        &[
            (0x2ced0, 0x3e898, 0x1dd8e),
            (0x2cfe0, typed_maximum as u32, 0x1dd95),
        ],
    );

    let mut grid_x = 0_u32;
    let mut total_hits = 0_u32;
    let mut histogram = 0_u32;
    let mut used = 0_u32;
    let mut capacity = 0_u32;
    let mut grid_width = heap.word(system.wrapping_add(0x1bc), 0x1ddba);
    while (grid_x as i32) < (grid_width as i32) {
        let mut grid_height = heap.word(system.wrapping_add(0x1c0), 0x1ddd6);
        let mut grid_y = 0_u32;
        while (grid_y as i32) < (grid_height as i32) {
            let stride = heap.word(system.wrapping_add(0x1bc), 0x1ddea);
            let descriptors = heap.word(system.wrapping_add(0x1c4), 0x1ddf0);
            let packed = heap.word(
                descriptors.wrapping_add(
                    grid_y
                        .wrapping_mul(stride)
                        .wrapping_add(grid_x)
                        .wrapping_mul(4),
                ),
                0x1ddfb,
            );
            let hits = packed >> 22;
            total_hits = total_hits.wrapping_add(hits);
            if (hits as i32) < (used as i32) {
                let slot = histogram.wrapping_add(hits.wrapping_mul(4));
                let count = heap.word(slot, 0x1deb8).wrapping_add(1);
                heap.set_word(slot, count, 0x1deb8);
            } else {
                let new_length = hits.wrapping_add(1);
                if (new_length as i32) > (capacity as i32) {
                    let new_capacity = new_length.wrapping_add(16);
                    histogram =
                        match grow_histogram_28280(heap, histogram, used, new_capacity, call, host)
                        {
                            Ok(new) => new,
                            Err(record) => {
                                if histogram != 0 {
                                    host.delete(heap, histogram, 0x4141);
                                }
                                return Err(record);
                            }
                        };
                    capacity = new_capacity;
                }
                let mut i = used;
                while (i as i32) < (hits as i32) {
                    heap.set_word(histogram.wrapping_add(i.wrapping_mul(4)), 0, 0x1de95);
                    i = i.wrapping_add(1);
                }
                heap.set_word(histogram.wrapping_add(hits.wrapping_mul(4)), 1, 0x1deae);
                used = new_length;
            }
            grid_y = grid_y.wrapping_add(1);
            grid_height = heap.word(system.wrapping_add(0x1c0), 0x1debc);
        }
        grid_x = grid_x.wrapping_add(1);
        grid_width = heap.word(system.wrapping_add(0x1bc), 0x1ded7);
    }

    log_line(
        heap,
        stack,
        call.image,
        host,
        0x1def6,
        &[(0x2ced0, 0x3e8b4, 0x1defd)],
    );
    let grid_height = heap.word(system.wrapping_add(0x1c0), 0x1df02);
    log_line(
        heap,
        stack,
        call.image,
        host,
        0x1df20,
        &[
            (0x2ced0, 0x3e8c8, 0x1df27),
            (0x2cfe0, grid_width, 0x1df2e),
            (0x2ced0, 0x3e8dc, 0x1df35),
            (0x2cfe0, grid_height, 0x1df3c),
            (0x2ced0, 0x3e8e0, 0x1df43),
        ],
    );
    let all_cells = grid_width.wrapping_mul(grid_height);
    stack.fild_m32(total_hits as i32);
    stack.fidiv_m32(all_cells as i32);
    let hit_mean = stack.fstp_m32();
    log_line(
        heap,
        stack,
        call.image,
        host,
        0x1df67,
        &[(0x2ced0, 0x3e8e4, 0x1df6e), (0x2d250, hit_mean, 0x1df75)],
    );
    let mut i = 0_u32;
    while (i as i32) < (used as i32) {
        let count = heap.word(histogram.wrapping_add(i.wrapping_mul(4)), 0x1df92);
        log_line(
            heap,
            stack,
            call.image,
            host,
            0x1dfa3,
            &[
                (0x2ced0, 0x3e8f4, 0x1dfaa),
                (0x2cfe0, i, 0x1dfb1),
                (0x2ced0, 0x3e8fc, 0x1dfb8),
                (0x2cfe0, count, 0x1dfbf),
                (0x2ced0, 0x3e900, 0x1dfc6),
            ],
        );
        i = i.wrapping_add(1);
    }

    let result = if histogram != 0 {
        host.delete(heap, histogram, 0x1dff1)
    } else {
        0
    };
    Ok(result)
}

#[cfg(test)]
mod tests;
