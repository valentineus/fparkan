use super::*;
use crate::ffi::terrain_buffers::{
    primitive_layer::layer_desc_d770,
    shade::mask::{
        copy::{assign_2a172, copy_frustum_4dee0, copy_planes_1c000},
        matrix_24d20,
    },
};
use fparkan_binary::crt::vector_constructor_iterator;
use fparkan_terrain::camera_layer::{layer_1e940, params_1e330};
use fparkan_x87::terrain::frustum::build_564e0;

// Terrain.dll RVA 0x4d9c0, CBufferingCamera::GetFrustum (slot +0x4c).
#[allow(clippy::too_many_arguments)]
fn get_frustum_4d9c0(
    heap: &Heap,
    pair: &mut CameraPair,
    this: u32,
    stack: &mut X87Stack,
    dst: &mut [u32],
    destination: u32,
    m: &mut [u32],
    base: u32,
    selection: [u32; 2],
    mut report: impl FnMut(u32, [u32; 3]),
) -> u32 {
    assert_eq!(
        this, pair.component_address,
        "Terrain.dll RVA 0x4d9c0: unknown camera component"
    );
    if pair.component[0x288 / 4] & 0xff == 0 {
        report(0x4d9c0, [0x6a3fc, 0x6dc98, 0x6dcac]);
    }
    let one = 0x3f800000;
    matrix_24d20(
        &mut m[..0x50 / 4],
        base,
        [one, 0, 0, 0, 0, one, 0, 0, 0, 0, one, 0, 0, 0, 0, one],
    );
    m[0x50 / 4..0x5c / 4].copy_from_slice(&[one, 0x42c80000, one]);
    m[0x6c / 4] = 0;
    m[0x70 / 4] = 0x3f7fff58;
    m[0x74 / 4..0x84 / 4].copy_from_slice(&[0, 0, 640, 480]);
    m[0x94 / 4] = 0x3f400000;
    vector_constructor_iterator(base.wrapping_add(0xe4), 12, 6, layer_desc_d770);
    stack.fld_m32(m[0x58 / 4]);
    stack.fmul_m32(0x3f000000);
    m[0x51c / 4] = 1;
    stack.fptan();
    m[0x524 / 4] = 1;
    m[0x31c / 4] = base.wrapping_add(0x13b) & !15;
    for offset in [0x534, 0x53c, 0x548] {
        m[offset / 4] = 3;
    }
    let [table, row] = selection;
    for offset in [0x518, 0x540, 0x544] {
        m[offset / 4] = 4;
    }
    let owner = pair.component[0x220 / 4];
    m[0x510 / 4] = base.wrapping_add(0x32f) & !15;
    m[0x550 / 4..0x564 / 4].copy_from_slice(&[0, 0, one, one, one]);
    m[0x564 / 4] &= 0xff000000;
    for (offset, value) in [
        (0x514, 0),
        (0x520, 0),
        (0x528, 2),
        (0x52c, 0),
        (0x530, 2),
        (0x538, 0),
        (0x54c, 2),
    ] {
        m[offset / 4] = value;
    }
    for offset in [0x90, 0x88, 0x8c, 0x84] {
        m[offset / 4] = 0;
    }
    stack.fstp_st0();
    m[0x98 / 4] = stack.fstp_m32();

    assert_eq!(
        heap.word(owner, 0x4dbc6),
        0x10064df0,
        "Terrain.dll RVA 0x4dbc6: invalid primitive buffer vtable"
    );
    let layer = layer_1e940(heap, owner, table, row);
    assert!(
        matches!(
            heap.word(layer, 0x4dbd6),
            0x10064cd4 | 0x10064d34 | 0x10064d64 | 0x10064d04 | 0x10064ca4
        ),
        "Terrain.dll RVA 0x4dbd6: invalid layer vtable"
    );
    let p = params_1e330(layer);
    assert_eq!(
        pair.component[1], 0x10066334,
        "Terrain.dll RVA 0x4dbed: invalid position vtable"
    );
    let mut pointer = 0;
    let owner_address = pair.owner_address;
    let matrix_present = pair.matrix_present;
    buffering_camera::query_matrix_4e3f0(
        &pair.component,
        this,
        2,
        &mut pointer,
        &mut pair.owner,
        &mut |_, method, args| report(method, args),
        |owner, provider, selector, out| {
            CameraPair::query_matrix_provider(
                owner,
                owner_address,
                matrix_present,
                provider,
                selector,
                out,
            )
        },
    );
    let source = if pointer != 0 && pointer == this.wrapping_add(0x240) {
        &pair.component[0x240 / 4..0x280 / 4]
    } else if pointer != 0 && pointer == owner_address.wrapping_add(0x60) {
        &pair.owner[0x60 / 4..0xa0 / 4]
    } else {
        panic!("Terrain.dll RVA 0x4dbfd: missing or unknown camera matrix {pointer:#x}");
    };
    let index = m[0].wrapping_sub(base) as usize / 4;
    m[index..index + 16].copy_from_slice(source);
    m[0x564 / 4] &= 0xffff0000;

    let [left, top, right, bottom] =
        *buffering_camera::rect_4d900(&pair.component, &mut (), &mut |_, method, args| {
            report(method, args)
        });
    let h = bottom.wrapping_sub(top);
    let w = right.wrapping_sub(left);
    stack.fild_m32(h as i32);
    stack.fild_m32(w as i32);
    stack.fld_st(1);
    stack.fdiv_st0_st1();
    m[0x78 / 4] = top;
    m[0x74 / 4] = left;
    m[0x7c / 4] = w;
    m[0x80 / 4] = h;
    m[0x94 / 4] = stack.fstp_m32();
    stack.fld_st(0);
    stack.fmul_m32(0x3f000000);
    stack.fiadd_m32(left as i32);
    m[0x64 / 4] = stack.fstp_m32();
    stack.fld_m32(0x40000000);
    stack.fdiv_st0_st1();
    m[0x5c / 4] = stack.fstp_m32();
    stack.fstp_st0();
    stack.fld_st(0);
    stack.fmul_m32(0x3f000000);
    stack.fiadd_m32(top as i32);
    m[0x68 / 4] = stack.fstp_m32();
    stack.fld_m32(0x40000000);
    stack.fdiv_st0_st1();
    stack.fmul_m32(m[0x94 / 4]);
    m[0x60 / 4] = stack.fstp_m32();
    stack.fstp_st0();
    stack.fld_m32(heap.word(p.wrapping_add(0x10), 0x4dcc3));
    stack.fld_m32(heap.word(p.wrapping_add(0xc), 0x4dcc6));
    m[0x6c / 4] = stack.fstp_m32();
    m[0x70 / 4] = stack.fstp_m32();

    let mode = buffering_camera::mode_4d930(&pair.component, &mut (), &mut |_, method, args| {
        report(method, args)
    });
    match mode {
        0 => {
            let fov = pair.component[0x234 / 4];
            let near = heap.word(p.wrapping_add(4), 0x4de29);
            stack.fld_m32(heap.word(p.wrapping_add(8), 0x4de2c));
            stack.fld_m32(m[0x58 / 4]);
            let equal = stack.fcomp_m32(fov) & 0x4000 != 0
                && {
                    stack.fld_m32(m[0x54 / 4]);
                    stack.fcomp_st1() & 0x4000 != 0
                }
                && {
                    stack.fld_m32(m[0x50 / 4]);
                    stack.fcomp_m32(near) & 0x4000 != 0
                };
            if equal {
                stack.fstp_st0();
            } else {
                stack.fld_m32(fov);
                stack.fmul_m32(0x3f000000);
                m[0x58 / 4] = fov;
                m[0x564 / 4] &= 0xffffff00;
                stack.fptan();
                m[0x564 / 4] &= 0xff0000ff;
                m[0x50 / 4] = near;
                stack.fstp_st0();
                m[0x98 / 4] = stack.fstp_m32();
                m[0x54 / 4] = stack.fstp_m32();
            }
        }
        2 => {
            let w = *buffering_camera::window_4d810(&pair.component);
            stack.fld_m32(heap.word(p.wrapping_add(8), 0x4dd33));
            stack.fld_m32(m[0x560 / 4]);
            let status = stack.fcomp_m32(w[4]);
            let near = heap.word(p.wrapping_add(4), 0x4dd43);
            let equal = status & 0x4000 != 0
                && (0..4).all(|i| {
                    stack.fld_m32(m[0x550 / 4 + i]);
                    stack.fcomp_m32(w[i]) & 0x4000 != 0
                })
                && {
                    stack.fld_m32(m[0x54 / 4]);
                    stack.fcomp_st1() & 0x4000 != 0
                }
                && {
                    stack.fld_m32(m[0x50 / 4]);
                    stack.fcomp_m32(near) & 0x4000 != 0
                };
            if equal {
                stack.fstp_st0();
            } else {
                m[0x560 / 4] = w[4];
                m[0x550 / 4..0x55c / 4].copy_from_slice(&w[..3]);
                m[0x54 / 4] = stack.fstp_m32();
                m[0x55c / 4] = w[3];
                m[0x564 / 4] = (m[0x564 / 4] & 0xff000000) | 0x00010000;
                m[0x50 / 4] = near;
            }
        }
        _ => {
            let mode =
                buffering_camera::mode_4d930(&pair.component, &mut (), &mut |_, method, args| {
                    report(method, args)
                });
            report(0x4dd17, [0x6a3fc, 0x6dda4, mode]);
        }
    }
    copy_frustum_4dee0(dst, destination, m, base)
}

impl Ngi {
    // Terrain.dll RVA 0x2a070 @0x2a0e0..0x2a338, three GetFrustum calls,
    // their plane calculations, copies and the inlined frustum assignment.
    pub(super) fn write_frusta_2a0e0(&mut self, shade: u32, pair: &mut CameraPair) {
        // Logical stack addresses within the temporary frame. Reuse both
        // blocks throughout the three calls.
        let mut dst = [0; 0x568 / 4];
        let mut m = [0; 0x568 / 4];
        let mut holder = 0;
        let report = |method, args: [u32; 3]| {
            if method == 0x4dd17 {
                eprintln!("Not supported projection type: {} in CBufferingCamera::GetFrustum(), TERRAIN.DLL", args[2] as i32);
            } else {
                report_uninitialized(&mut (), method, args);
            }
        };
        for (selection, rva, copy_rva, offset) in [
            ([0, 0], 0x2a0d1, 0x2a10f, 0x770),
            ([1, 6], 0x2a114, 0x2a151, 0x964),
        ] {
            let component = self.heap.word(shade.wrapping_add(0xbb8), rva);
            assert_eq!(
                component, pair.component_address,
                "Terrain.dll RVA {rva:#x}: unknown camera component"
            );
            assert_eq!(
                pair.component[0], 0x10066344,
                "Terrain.dll RVA {rva:#x}: invalid camera component vtable"
            );
            let returned = get_frustum_4d9c0(
                &self.heap,
                pair,
                component,
                &mut self.terrain_view.stack,
                &mut dst,
                0x678,
                &mut m,
                0x02c,
                selection,
                report,
            );
            build_564e0(
                &mut self.terrain_view.stack,
                &mut self.mxcsr,
                &self.data.dispatch,
                &mut dst,
                returned,
                None,
                0x620,
                0,
                &mut |slot, address| {
                    assert_eq!(slot, 0x620);
                    holder = address;
                },
            );
            let source = holder.wrapping_sub(returned) as usize / 4;
            let src = dst
                .get(source..source + 0x1f4 / 4)
                .unwrap_or_else(|| panic!("Terrain.dll RVA {copy_rva:#x}: planes outside frustum"));
            let words = self
                .heap
                .blocks
                .get_mut(&shade)
                .unwrap_or_else(|| panic!("Terrain.dll RVA {copy_rva:#x}: missing CShade"));
            copy_planes_1c000(
                &mut words[offset / 4..(offset + 0x1f4) / 4],
                shade.wrapping_add(offset as u32),
                src,
                holder,
            );
        }
        let component = self.heap.word(shade.wrapping_add(0xbb8), 0x2a156);
        assert_eq!(
            component, pair.component_address,
            "Terrain.dll RVA 0x2a156: unknown camera component"
        );
        assert_eq!(
            pair.component[0], 0x10066344,
            "Terrain.dll RVA 0x2a156: invalid camera component vtable"
        );
        let returned = get_frustum_4d9c0(
            &self.heap,
            pair,
            component,
            &mut self.terrain_view.stack,
            &mut dst,
            0x678,
            &mut m,
            0x02c,
            [0, 0],
            report,
        );
        let words = self
            .heap
            .blocks
            .get_mut(&shade)
            .expect("Terrain.dll RVA 0x2a172: missing CShade");
        assign_2a172(
            &mut words[0x14 / 4..0x57c / 4],
            shade.wrapping_add(0x14),
            &dst,
            returned,
        );
        if std::env::var_os("FPARKAN_TRACE_TERRAIN_QUEUE").is_some() {
            let mat = words[0x14 / 4];
            let index = mat.wrapping_sub(shade) as usize / 4;
            let q = &words[index..index + 16];
            let params = &words[0x64 / 4..0xb0 / 4];
            let flags = words[0x578 / 4];
            let stack = &self.terrain_view.stack;
            eprintln!(
                "ngi32_coverage terrain_frustum shade={shade:08x} component={component:08x} mat={mat:08x} q={q:08x?} params={params:08x?} flags={flags:08x} sw={:04x} tags={:04x}",
                stack.status, stack.tags
            );
        }
        let mut holder28 = 0;
        build_564e0(
            &mut self.terrain_view.stack,
            &mut self.mxcsr,
            &self.data.dispatch,
            &mut words[0x14 / 4..0x57c / 4],
            shade.wrapping_add(0x14),
            None,
            0x628,
            0,
            &mut |slot, address| {
                assert_eq!(slot, 0x628);
                holder28 = address;
            },
        );
        assert_eq!(
            holder28,
            shade.wrapping_add(0x140),
            "Terrain.dll RVA 0x2a338: unknown planes holder"
        );
        let (frustum, copies) = words.split_at_mut(0x57c / 4);
        let source = holder28.wrapping_sub(shade) as usize / 4;
        copy_planes_1c000(
            &mut copies[..0x1f4 / 4],
            shade.wrapping_add(0x57c),
            &frustum[source..source + 0x1f4 / 4],
            holder28,
        );
        if std::env::var_os("FPARKAN_TRACE_TERRAIN_QUEUE").is_some() {
            let flags = words[0x578 / 4];
            let rect = &words[0x98 / 4..0xa8 / 4];
            let points = &words[0xf8 / 4..0x140 / 4];
            let planes = |offset: usize| {
                let index = words[offset / 4].wrapping_sub(shade) as usize / 4;
                &words[index..index + 24]
            };
            let (a, b, c) = (planes(0x960), planes(0xb54), planes(0x76c));
            let stack = &self.terrain_view.stack;
            eprintln!(
                "ngi32_coverage terrain_planes shade={shade:08x} component={component:08x} \
                 flags={flags:08x} sw={:04x} tags={:04x} mxcsr={:08x} rect={rect:08x?} \
                 points={points:08x?} a={a:08x?} b={b:08x?} c={c:08x?}",
                stack.status, stack.tags, self.mxcsr
            );
        }
    }
}

#[cfg(test)]
mod frame_prepare_tests;
#[cfg(test)]
mod tests;
