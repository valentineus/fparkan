use super::*;
use fparkan_terrain::camera_layer::{
    bind::{set_camera_1e300, set_sorted_camera_1e4b0},
    layer_1e940,
};

fn word(heap: &Heap, address: u32, rva: u32) -> u32 {
    assert!(
        address.is_multiple_of(4) && heap.mapped(address.wrapping_add(3)) && heap.mapped(address),
        "Terrain.dll RVA {rva:#x}: unavailable word at {address:#x}"
    );
    heap.word(address, rva)
}

// Terrain.dll RVA 0x2a451..0x2a4fb of CShade::StartOfFrame (0x2a070),
// the inlined first traversal of CPrimBuffer::SetCamera.
#[allow(clippy::too_many_arguments)]
fn bind_camera_2a451<C>(
    ctx: &mut C,
    heap: fn(&mut C) -> &mut Heap,
    shade: u32,
    manager: fn(&mut C) -> u32,
    mut query: impl FnMut(&mut C, u32, u32, &mut u32) -> u32,
    mut report: impl FnMut(&mut C, u32, [u32; 3]),
    mut dispatch: impl FnMut(&mut C, u32, u32, u32, u32),
) {
    let owner = word(heap(ctx), shade.wrapping_add(0xc), 0x2a451);
    let mut first = word(heap(ctx), shade.wrapping_add(0xba4), 0x2a451);
    let mut second = 0;
    let manager = manager(ctx);
    if query(ctx, owner, 0x12, &mut first) == 0 {
        report(ctx, 0x2a483, [0x6a3fc, 0x6c108, 0x6c124]);
    }
    if query(ctx, owner, 0x14, &mut second) == 0 {
        report(ctx, 0x2a4ab, [0x6a3fc, 0x6c108, 0x6c0e4]);
    }
    let mut index = 0u32;
    let mut n = word(heap(ctx), manager.wrapping_add(0x10), 0x2a4b0);
    while (index as i32) < n as i32 {
        let table = word(heap(ctx), manager.wrapping_add(0x14), 0x2a4b9);
        let layer = word(
            heap(ctx),
            table.wrapping_add(index.wrapping_mul(4)),
            0x2a4bc,
        );
        assert_ne!(layer, 0, "Terrain.dll RVA 0x2a4cb: null layer");
        dispatch(ctx, layer, first, second, 0x2a4cb);
        n = word(heap(ctx), manager.wrapping_add(0x10), 0x2a4ce);
        index = index.wrapping_add(1);
    }
    index = 0;
    n = word(heap(ctx), manager.wrapping_add(0x18), 0x2a4d6);
    while (index as i32) < n as i32 {
        let table = word(heap(ctx), manager.wrapping_add(0x1c), 0x2a4df);
        let layer = word(
            heap(ctx),
            table.wrapping_add(index.wrapping_mul(4)),
            0x2a4e2,
        );
        assert_ne!(layer, 0, "Terrain.dll RVA 0x2a4f1: null layer");
        dispatch(ctx, layer, first, second, 0x2a4f1);
        n = word(heap(ctx), manager.wrapping_add(0x18), 0x2a4f4);
        index = index.wrapping_add(1);
    }
}

fn layer_matrix_word(pair: &CameraPair, address: u32, rva: u32) -> u32 {
    let owner_offset = address.wrapping_sub(pair.owner_address.wrapping_add(0x60));
    let local_offset = address.wrapping_sub(pair.component_address.wrapping_add(0x240));
    assert!(
        address.is_multiple_of(4),
        "Terrain.dll RVA {rva:#x}: unaligned matrix word {address:#x}"
    );
    if owner_offset < 0x40 {
        pair.owner[(0x60 + owner_offset) as usize / 4]
    } else if local_offset < 0x40 {
        pair.component[(0x240 + local_offset) as usize / 4]
    } else {
        panic!("Terrain.dll RVA {rva:#x}: unavailable matrix word at {address:#x}");
    }
}

fn dispatch_layer(
    heap: &mut Heap,
    stack: &mut X87Stack,
    pair: &mut CameraPair,
    layer: u32,
    first: u32,
    second: u32,
    rva: u32,
) {
    match word(heap, layer, rva) {
        0x10064cd4 | 0x10064d64 | 0x10064ca4 => {
            set_camera_1e300(heap, layer, first, second);
        }
        0x10064d34 | 0x10064d04 => {
            set_sorted_camera_1e4b0(
                stack,
                &mut (heap, pair),
                |ctx| ctx.0,
                layer,
                first,
                second,
                |(_, pair), this, selector, out| {
                    assert_eq!(
                        this,
                        pair.component_address.wrapping_add(4),
                        "Terrain.dll RVA 0x1e4cf: unknown IPosition"
                    );
                    assert_eq!(
                        pair.component[1], 0x10066334,
                        "Terrain.dll RVA 0x1e4cf: invalid IPosition vtable"
                    );
                    let owner_address = pair.owner_address;
                    let matrix_present = pair.matrix_present;
                    buffering_camera::query_matrix_4e3f0(
                        &pair.component,
                        pair.component_address,
                        selector,
                        out,
                        &mut pair.owner,
                        &mut report_uninitialized,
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
                    )
                },
                |(_, pair), address, rva| layer_matrix_word(pair, address, rva),
            );
        }
        vt => panic!("Terrain.dll RVA {rva:#x}: unknown layer vtable {vt:#x}"),
    }
}

impl Ngi {
    pub(super) fn bind_camera_layers_2a451(&mut self, shade: u32, pair: &mut CameraPair) {
        bind_camera_2a451(
            &mut (
                &mut self.heap,
                &mut self.terrain_view.stack,
                &mut *pair,
                &self.terrain_buffers.primitive_buffers,
            ),
            |ctx| ctx.0,
            shade,
            |ctx| ctx.3[0],
            |(_, _, pair, _), owner, id, out| pair.query_owner(owner, id, out),
            |_, rva, _| match rva {
                0x2a483 => eprintln!(
                    "Terrain.dll RVA 0x2a483: Camera doesn't support ICamera2 in \
                     CPrimBuffer::SetCamera(), TERRAIN.DLL"
                ),
                0x2a4ab => eprintln!(
                    "Terrain.dll RVA 0x2a4ab: Camera doesn't support IPosition in \
                     CPrimBuffer::SetCamera(), TERRAIN.DLL"
                ),
                _ => unreachable!(),
            },
            |(heap, stack, pair, _), layer, first, second, rva| {
                dispatch_layer(heap, stack, pair, layer, first, second, rva)
            },
        );
        self.trace_terrain_bind(shade, pair);
    }

    fn trace_terrain_bind(&self, shade: u32, pair: &CameraPair) {
        if std::env::var_os("FPARKAN_TRACE_TERRAIN_QUEUE").as_deref()
            != Some(std::ffi::OsStr::new("1"))
        {
            return;
        }
        let manager = self.terrain_buffers.primitive_buffers[0];
        let layers = (0..18)
            .map(|i| {
                if i < 4 {
                    layer_1e940(&self.heap, manager, 0, i)
                } else {
                    layer_1e940(&self.heap, manager, 1, i - 4)
                }
            })
            .collect::<Vec<_>>();
        let pairs = layers
            .iter()
            .map(|&layer| {
                let first = self.heap.word(layer.wrapping_add(0x90), 0x1e308);
                let second = self.heap.word(layer.wrapping_add(0x94), 0x1e30e);
                format!("{first:08x}{second:08x}")
            })
            .collect::<Vec<_>>()
            .join(",");
        let sorted = layers[9..12]
            .iter()
            .flat_map(|&layer| {
                [0xc4, 0xc8, 0xcc].map(|offset| self.heap.word(layer.wrapping_add(offset), 0x1e4fc))
            })
            .map(|word| format!("{word:08x}"))
            .collect::<Vec<_>>()
            .join(",");
        let position = self.heap.word(layers[0].wrapping_add(0x94), 0x1e30e);
        let matrix = if pair.component[0x238 / 4] == 0 {
            &pair.component[0x240 / 4..0x280 / 4]
        } else {
            &pair.owner[0x60 / 4..0xa0 / 4]
        };
        let [x, y, z] = [3, 7, 11].map(|i| matrix[i]);
        eprintln!(
            "ngi32_coverage terrain_bind shade={shade:08x} manager={manager:08x} current={:08x} \
             position={position:08x} eye={x:08x},{y:08x},{z:08x} pairs={pairs} sorted={sorted}",
            pair.component_address
        );
    }
}

#[cfg(test)]
mod tests;
