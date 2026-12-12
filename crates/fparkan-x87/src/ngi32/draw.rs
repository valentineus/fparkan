use super::texture::{current_uv, Texture};
use crate::{draw_uv, X87Stack};

// Ngi32.dll RVA 0x75e0. Sets cached render states, remaps UVs and submits the draw.
#[allow(clippy::too_many_arguments)]
pub fn draw(
    renderer: &mut [u32; 212],
    device: bool,
    hresult: &mut u32,
    stack: &mut X87Stack,
    texture: &Texture,
    records: &[[u32; 8]],
    primitive: u32,
    flags: u32,
    vertices: &mut [[u32; 8]],
    count: u32,
    indices: &[u16],
    index_count: u32,
    mut set_state: impl FnMut(u32, u32) -> u32,
    draw_primitive: impl FnOnce(u32, u32, &[[u32; 8]], u32, u32) -> u32,
    draw_indexed: impl FnOnce(u32, u32, &[[u32; 8]], u32, &[u16], u32, u32) -> u32,
) -> u32 {
    if !device {
        return 0;
    }

    let fvf = if flags & 8 != 0 {
        0x1c4
    } else if flags & 16 != 0 {
        0x112
    } else {
        0x1e2
    };

    let lighting = (flags >> 4) & 1;
    if renderer[0x340 / 4] != lighting {
        renderer[0x340 / 4] = lighting;
        *hresult = set_state(0x89, lighting);
    }
    let cull = if flags & 4 != 0 { 1 } else { 2 };
    if renderer[0x174 / 4] != cull {
        renderer[0x174 / 4] = cull;
        *hresult = set_state(0x16, cull);
    }
    let clipping = !flags & 1;
    if renderer[0x33c / 4] != clipping {
        renderer[0x33c / 4] = clipping;
        *hresult = set_state(0x88, clipping);
    }

    if renderer[0x68 / 4] != 0 && texture[0x5c / 4] & 0xff00 != 0 {
        let address = current_uv(texture);
        if address != 0 && count as i32 > 0 {
            let offset = (address.wrapping_sub(texture[0x24 / 4]) / 4) as usize;
            let uv = records
                .as_flattened()
                .get(offset..offset + 4)
                .expect("Ngi32.dll RVA 0x75e0: UV address is outside the texture records");
            let remapped = vertices
                .get_mut(..count as usize)
                .expect("Ngi32.dll RVA 0x75e0: vertex count exceeds the supplied buffer");
            for vertex in remapped {
                vertex[6] = draw_uv(stack, vertex[6], uv[1], uv[0]);
                vertex[7] = draw_uv(stack, vertex[7], uv[3], uv[2]);
            }
        }
    }

    *hresult = if index_count != 0 {
        draw_indexed(primitive, fvf, vertices, count, indices, index_count, 0)
    } else {
        draw_primitive(primitive, fvf, vertices, count, 0)
    };
    *hresult
}
