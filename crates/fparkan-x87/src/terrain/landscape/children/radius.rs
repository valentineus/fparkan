//! Terrain.dll 0x12252..0x124e9, the ordered, nonzero-radius branch.

use super::{
    append_child, read, write, ChildSource, LandscapeChildrenError, LandscapeChildrenHost,
};
use crate::{crt::floor::floor_583b3, ngi32::driver::Heap, X87Stack};

// The original stores each product as binary64 before calling floor. The
// helper leaves the floor on the x87 stack for the following FISTP.
fn floor_index(
    heap: &Heap,
    stack: &mut X87Stack,
    errno: &mut u32,
    grid: u32,
    axis: u32,
    rva: u32,
) -> u32 {
    stack.fsub_m32(read(heap, grid.wrapping_add(4 + 4 * axis), rva));
    stack.fmul_m32(read(heap, grid.wrapping_add(0x14 + 4 * axis), rva + 3));
    let bits = stack.fstp_m64();
    floor_583b3(stack, errno, bits);
    stack.fistp_m64() as u32
}

// Terrain.dll 0x1242c..0x1246f. The four residual operands are discarded
// after FCOMPP. The status is read after the first two FSTPs.
fn contains(stack: &mut X87Stack, origin: [u32; 3], radius: u32, sphere: [u32; 4]) -> bool {
    stack.fld_m32(radius);
    stack.fadd_m32(sphere[3]);
    stack.fld_m32(sphere[0]);
    stack.fsub_m32(origin[0]);
    stack.fld_m32(sphere[1]);
    stack.fsub_m32(origin[1]);
    stack.fld_m32(sphere[2]);
    stack.fsub_m32(origin[2]);
    stack.fld_st(0);
    stack.fmul_st0_st1();
    stack.fld_st(2);
    stack.fmul_st0_st3();
    stack.faddp_st1();
    stack.fld_st(3);
    stack.fmul_st0_st4();
    stack.faddp_st1();
    stack.fld_st(4);
    stack.fmul_st0_st5();
    stack.fcompp();
    stack.fstp_st0();
    stack.fstp_st0();
    let status = stack.status;
    stack.fstp_st0();
    stack.fstp_st0();
    status & 0x0100 == 0
}

#[allow(clippy::too_many_arguments)]
pub(super) fn landscape_radius<H: LandscapeChildrenHost>(
    heap: &mut Heap,
    stack: &mut X87Stack,
    errno: &mut u32,
    landscape: u32,
    point: u32,
    output_slot: u32,
    host: &mut H,
) -> Result<u32, LandscapeChildrenError<H::Error>> {
    let count_slot = landscape.wrapping_add(0x7c10);
    write(heap, count_slot, 0, 0x1225b);
    let x = read(heap, point, 0x12265);
    stack.fld_m32(read(heap, point.wrapping_add(0x18), 0x12267));
    let radius = stack.fstp_m32();
    stack.fld_m32(read(heap, point, 0x1226e));
    stack.fsub_m32(read(heap, point.wrapping_add(0x18), 0x12271));
    stack.fld_m32(read(heap, point, 0x12274));
    stack.fadd_m32(read(heap, point.wrapping_add(0x18), 0x12277));
    let y = read(heap, point.wrapping_add(4), 0x1227a);
    let upper_x = stack.fstp_m32();
    stack.fld_m32(read(heap, point.wrapping_add(4), 0x1228c));
    stack.fsub_m32(read(heap, point.wrapping_add(0x18), 0x1228f));
    let z = read(heap, point.wrapping_add(8), 0x12285);
    let grid = read(heap, landscape.wrapping_add(0x7b60), 0x12296);
    let lower_y = stack.fstp_m32();
    stack.fld_m32(read(heap, point.wrapping_add(4), 0x122a0));
    stack.fadd_m32(read(heap, point.wrapping_add(0x18), 0x122a3));
    let upper_y = stack.fstp_m32();

    let mut x_min = floor_index(heap, stack, errno, grid, 0, 0x122aa);
    let grid = read(heap, landscape.wrapping_add(0x7b60), 0x122b8);
    stack.fld_m32(upper_x);
    let mut x_max = floor_index(heap, stack, errno, grid, 0, 0x122ca);
    let grid = read(heap, landscape.wrapping_add(0x7b60), 0x122d8);
    stack.fld_m32(lower_y);
    let mut y_min = floor_index(heap, stack, errno, grid, 1, 0x122ee);
    let grid = read(heap, landscape.wrapping_add(0x7b60), 0x122fc);
    stack.fld_m32(upper_y);
    let mut y_max = floor_index(heap, stack, errno, grid, 1, 0x12312);
    // The last FISTP writes the same local later passed to the matrix call.
    let mut matrix = y_max;

    if (x_min as i32) < 0 {
        x_min = 0;
    }
    if (y_min as i32) < 0 {
        y_min = 0;
    }
    let grid = read(heap, landscape.wrapping_add(0x7b60), 0x12341);
    let width = read(heap, grid.wrapping_add(0x1c), 0x12347);
    if (x_max as i32) >= (width as i32) {
        x_max = width.wrapping_sub(1);
    }
    let height = read(heap, grid.wrapping_add(0x20), 0x12353);
    if (y_max as i32) >= (height as i32) {
        y_max = height.wrapping_sub(1);
    }

    let table = landscape.wrapping_add(0x7b70);
    let mut secondary = None;
    let mut x_index = x_min;
    while (x_index as i32) <= (x_max as i32) {
        let mut y_index = y_min;
        while (y_index as i32) <= (y_max as i32) {
            // Height is live at each cell. The resulting byte offset remains
            // fixed for the entire cell even if callbacks replace the grid.
            let grid = read(heap, landscape.wrapping_add(0x7b60), 0x12385);
            let height = read(heap, grid.wrapping_add(0x20), 0x1238b);
            let offset = height
                .wrapping_mul(x_index)
                .wrapping_add(y_index)
                .wrapping_mul(12);
            let mut row = read(heap, table, 0x12398).wrapping_add(offset);
            let mut index = 0u32;
            if (read(heap, row.wrapping_add(4), 0x123a3) as i32) > 0 {
                loop {
                    let backing = read(heap, row, 0x123ac);
                    let child = read(heap, backing.wrapping_add(index.wrapping_mul(4)), 0x123b8);
                    let queried = host
                        .query(heap, stack, errno, child, 0x18, &mut secondary)
                        .map_err(LandscapeChildrenError::Host)?;
                    let mut sphere = [0; 4];
                    if queried != 0 {
                        let address = match secondary {
                            Some(0) => {
                                return Err(LandscapeChildrenError::UninitializedInterface {
                                    rva: 0x123f2,
                                });
                            }
                            Some(address) => address,
                            None => {
                                return Err(LandscapeChildrenError::UninitializedInterface {
                                    rva: 0x123f2,
                                });
                            }
                        };
                        host.sphere(heap, stack, errno, address, 2, &mut sphere)
                            .map_err(LandscapeChildrenError::Host)?;
                    } else {
                        host.scene_matrix(heap, stack, errno, child, 0, &mut matrix)
                            .map_err(LandscapeChildrenError::Host)?;
                        if matrix == 0 {
                            return Err(LandscapeChildrenError::UninitializedInterface {
                                rva: 0x1240f,
                            });
                        }
                        let address = matrix;
                        sphere[0] = read(heap, address.wrapping_add(0x0c), 0x1240f);
                        sphere[1] = read(heap, address.wrapping_add(0x1c), 0x12416);
                        sphere[2] = read(heap, address.wrapping_add(0x2c), 0x1241d);
                    }
                    if contains(stack, [x, y, z], radius, sphere) {
                        let list = read(heap, landscape.wrapping_add(0x7c0c), 0x16541);
                        append_child(
                            heap,
                            stack,
                            errno,
                            landscape,
                            list,
                            ChildSource::Captured(child),
                            host,
                        )?;
                    }
                    index = index.wrapping_add(1);
                    row = read(heap, table, 0x12494).wrapping_add(offset);
                    if (index as i32) >= (read(heap, row.wrapping_add(4), 0x1249d) as i32) {
                        break;
                    }
                }
            }
            y_index = y_index.wrapping_add(1);
        }
        x_index = x_index.wrapping_add(1);
    }
    let list = read(heap, landscape.wrapping_add(0x7c0c), 0x124d4);
    write(heap, output_slot, list, 0x124db);
    Ok(read(heap, count_slot, 0x124dd))
}
