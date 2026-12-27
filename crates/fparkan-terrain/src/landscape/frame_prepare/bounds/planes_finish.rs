//! Terrain.dll +0x5737e through the normal return at +0x57589.

use super::planes::{BoundsFastProc, BoundsMemory};
use super::FrameMemory;
use crate::{landscape::frame_prepare::FrameBoundsCall, light::LightError};
use fparkan_x87::{ngi32::driver::Heap, X87Stack};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PointOperation {
    Rotate { matrix: u32, point: u32 },
    Scale { matrix: u32, scale: u32, point: u32 },
    Normalize { point: u32 },
}

pub(super) trait PlaneFastProc: BoundsFastProc {
    fn point(
        &mut self,
        memory: &mut dyn BoundsMemory,
        target: u32,
        operation: PointOperation,
    ) -> Result<(), LightError>;

    fn check_word(
        &mut self,
        memory: &mut dyn BoundsMemory,
        address: u32,
        rva: u32,
    ) -> Result<(), LightError> {
        memory.check_write(address, 4, rva)
    }
}

fn store_float(
    fast: &mut impl PlaneFastProc,
    memory: &mut dyn BoundsMemory,
    stack: &mut X87Stack,
    address: u32,
    rva: u32,
    pop: bool,
) -> Result<(), LightError> {
    fast.check_word(memory, address, rva)?;
    let value = if pop {
        stack.fstp_m32()
    } else {
        stack.fst_m32()
    };
    fast.write_word(memory, address, value, rva)
}

/// Continue the ordinary plane-generation path after +0x57378.
/// The caller supplies the live argument words and the same x87/dispatch state
/// as the preceding bounds selector. The normal return leaves EAX equal to 0.
#[allow(clippy::too_many_arguments)]
pub(super) fn planes_5737e_with_host(
    call: &mut FrameBoundsCall,
    image: u32,
    frame_address: u32,
    frame: &mut [u32; 0x6a4 / 4],
    heap: &mut Heap,
    stack: &mut X87Stack,
    fast: &mut impl PlaneFastProc,
) -> Result<u32, LightError> {
    let receiver = call.receiver;
    // F = S-0x38. The caller maps F+0x10..F+0x23 in Heap so
    // aliases from the preceding selector and partial writes remain live.
    let mut memory = FrameMemory {
        base: frame_address,
        frame,
        arguments: &mut call.arguments,
        heap,
    };
    let counter = frame_address.wrapping_sub(0x28);
    let difference = frame_address.wrapping_sub(0x24);
    let point = frame_address.wrapping_sub(0x20);
    let arg0 = frame_address.wrapping_sub(0x10);
    let arg1 = frame_address.wrapping_sub(0x0c);
    let arg2 = frame_address.wrapping_sub(0x08);
    let arg3 = frame_address.wrapping_sub(0x04);

    let points = fast.read_word(&mut memory, receiver.wrapping_add(0x31c), 0x5737e)?;
    let planes = fast.read_word(&mut memory, receiver.wrapping_add(0x510), 0x57384)?;
    fast.write_word(&mut memory, arg0, receiver.wrapping_add(0x514), 0x57390)?;
    let mut copies = planes.wrapping_add(0xa0);
    let mut destination = planes.wrapping_add(0x10);
    fast.write_word(&mut memory, arg2, points.wrapping_add(0x14), 0x573a2)?;
    fast.write_word(
        &mut memory,
        difference,
        points.wrapping_sub(planes),
        0x573a6,
    )?;
    fast.write_word(&mut memory, counter, 5, 0x573aa)?;

    let mut point_end = points.wrapping_add(0x14);
    let mut delta = points.wrapping_sub(planes);
    loop {
        stack.fld_m32(fast.read_word(&mut memory, point_end.wrapping_add(4), 0x573c0)?);
        stack.fld_m32(fast.read_word(&mut memory, point_end, 0x573c3)?);
        stack.fld_m32(fast.read_word(&mut memory, delta.wrapping_add(destination), 0x573c7)?);
        let bounds = fast.read_word(&mut memory, arg3, 0x573ca)?;
        let lo = fast.read_byte(&mut memory, bounds.wrapping_add(0x6a), 0x573ce)?;
        let hi = fast.read_byte(&mut memory, bounds.wrapping_add(0x6b), 0x573ce)?;
        let selector = u16::from_le_bytes([lo, hi]);
        store_float(fast, &mut memory, stack, point, 0x573d2, true)?;
        store_float(
            fast,
            &mut memory,
            stack,
            point.wrapping_add(4),
            0x573d6,
            true,
        )?;
        store_float(
            fast,
            &mut memory,
            stack,
            point.wrapping_add(8),
            0x573da,
            true,
        )?;

        if selector == 2 || selector == 4 || selector == 8 {
            // +0x57950 and +0x57980 copy the point before loading the
            // matrix and dispatch slot. The source and destination coincide.
            let x = fast.read_word(
                &mut memory,
                point,
                if selector == 2 { 0x57959 } else { 0x57989 },
            )?;
            fast.write_word(
                &mut memory,
                point,
                x,
                if selector == 2 { 0x5795d } else { 0x5798d },
            )?;
            let y = fast.read_word(
                &mut memory,
                point.wrapping_add(4),
                if selector == 2 { 0x5795f } else { 0x5798f },
            )?;
            let z = fast.read_word(
                &mut memory,
                point.wrapping_add(8),
                if selector == 2 { 0x57962 } else { 0x57992 },
            )?;
            fast.write_word(
                &mut memory,
                point.wrapping_add(4),
                y,
                if selector == 2 { 0x57965 } else { 0x57995 },
            )?;
            fast.write_word(
                &mut memory,
                point.wrapping_add(8),
                z,
                if selector == 2 { 0x57968 } else { 0x5799d },
            )?;
            let matrix = fast.read_word(
                &mut memory,
                bounds,
                if selector == 2 { 0x5796f } else { 0x579a0 },
            )?;
            let table = fast.read_word(
                &mut memory,
                image.wrapping_add(0x640f8),
                if selector == 2 { 0x57971 } else { 0x579a6 },
            )?;
            let slot = if selector == 2 { 0x8c } else { 0xa4 };
            let target = fast.read_word(
                &mut memory,
                table.wrapping_add(slot),
                if selector == 2 { 0x57977 } else { 0x579ab },
            )?;
            let operation = if selector == 2 {
                PointOperation::Rotate { matrix, point }
            } else {
                PointOperation::Scale {
                    matrix,
                    scale: bounds.wrapping_add(0x5c),
                    point,
                }
            };
            fast.point(&mut memory, target, operation)?;
        }

        let table = fast.read_word(&mut memory, image.wrapping_add(0x640f8), 0x57417)?;
        let target = fast.read_word(&mut memory, table.wrapping_add(0x30), 0x57421)?;
        fast.point(&mut memory, target, PointOperation::Normalize { point })?;

        // Every MOV reloads the point word, including when a store aliases it.
        for (component, reads, writes) in [
            (
                0_u32,
                [0x57424, 0x5742a, 0x57431, 0x57438, 0x5743f],
                [0x57428, 0x5742e, 0x57435, 0x5743c, 0x57443],
            ),
            (
                4,
                [0x57445, 0x5744c, 0x57453, 0x5745a, 0x57461],
                [0x57449, 0x57450, 0x57457, 0x5745e, 0x57465],
            ),
            (
                8,
                [0x57468, 0x57472, 0x57479, 0x57480, 0x5748a],
                [0x5746f, 0x57476, 0x5747d, 0x57487, 0x5748e],
            ),
        ] {
            for (i, read_rva) in reads.into_iter().enumerate() {
                let value = fast.read_word(&mut memory, point.wrapping_add(component), read_rva)?;
                let address = if i == 0 {
                    destination.wrapping_add(component)
                } else {
                    copies.wrapping_add(component * 4 + 0x10 - 4 * i as u32)
                };
                fast.write_word(&mut memory, address, value, writes[i])?;
            }
        }
        copies = copies.wrapping_add(0x20);

        let indices = fast.read_word(&mut memory, arg0, 0x57490)?;
        let index = fast.read_word(&mut memory, indices, 0x57494)?;
        let vertex = receiver
            .wrapping_add(index.wrapping_mul(12))
            .wrapping_add(0x9c);
        stack.fld_m32(fast.read_word(&mut memory, vertex, 0x5749d)?);
        let remaining = fast
            .read_word(&mut memory, counter, 0x574a1)?
            .wrapping_sub(1);
        stack.fmul_m32(fast.read_word(&mut memory, destination, 0x574a5)?);
        let normal = vertex.wrapping_add(4);
        copies = copies.wrapping_add(0x10);
        stack.fchs();
        fast.write_word(&mut memory, arg0, indices.wrapping_add(0xc), 0x574b3)?;
        stack.fld_m32(fast.read_word(&mut memory, normal, 0x574b7)?);
        let _next_point = fast.read_word(&mut memory, arg2, 0x574bd)?;
        stack.fmul_m32(fast.read_word(&mut memory, destination.wrapping_add(4), 0x574c1)?);
        copies = copies.wrapping_add(0x10);
        let old_destination = destination;
        destination = destination.wrapping_add(0x10);
        stack.fsubp_st1();
        stack.fld_m32(fast.read_word(&mut memory, normal.wrapping_add(4), 0x574d0)?);
        fast.write_word(&mut memory, arg2, _next_point.wrapping_add(0x10), 0x574d6)?;
        stack.fmul_m32(fast.read_word(&mut memory, old_destination.wrapping_add(8), 0x574da)?);
        fast.write_word(&mut memory, counter, remaining, 0x574dd)?;
        stack.fsubp_st1();
        stack.fld_st(0);
        stack.fxch(1);
        store_float(
            fast,
            &mut memory,
            stack,
            destination.wrapping_sub(4),
            0x574e7,
            true,
        )?;
        store_float(
            fast,
            &mut memory,
            stack,
            copies.wrapping_sub(4),
            0x574ea,
            false,
        )?;
        store_float(
            fast,
            &mut memory,
            stack,
            copies.wrapping_sub(8),
            0x574ed,
            false,
        )?;
        store_float(
            fast,
            &mut memory,
            stack,
            copies.wrapping_sub(0xc),
            0x574f0,
            false,
        )?;
        store_float(
            fast,
            &mut memory,
            stack,
            copies.wrapping_sub(0x10),
            0x574f3,
            true,
        )?;
        if remaining == 0 {
            break;
        }
        delta = fast.read_word(&mut memory, difference, 0x573b4)?;
        point_end = fast.read_word(&mut memory, arg2, 0x573b8)?;
    }

    for (source, destination, rvas, store_rva) in [
        (
            0x50_u32,
            0,
            [0x5750b, 0x5750f, 0x57512, 0x57515, 0x57518],
            0x574fc,
        ),
        (
            0x54,
            4,
            [0x57520, 0x57523, 0x57526, 0x57529, 0x5752c],
            0x5751b,
        ),
        (
            0x58,
            8,
            [0x57534, 0x57537, 0x5753d, 0x57543, 0x57549],
            0x5752f,
        ),
    ] {
        stack.fld_m32(fast.read_word(&mut memory, planes.wrapping_add(source), store_rva)?);
        let output = if destination == 0 {
            Some(fast.read_word(&mut memory, arg1, 0x574ff)?)
        } else {
            None
        };
        stack.fchs();
        store_float(
            fast,
            &mut memory,
            stack,
            planes.wrapping_add(destination),
            rvas[0],
            false,
        )?;
        if let Some(output) = output {
            fast.write_word(&mut memory, output, receiver.wrapping_add(0x320), 0x5750d)?;
        }
        for (i, address) in [
            0x60 + destination * 4 + 0xc,
            0x60 + destination * 4 + 8,
            0x60 + destination * 4 + 4,
            0x60 + destination * 4,
        ]
        .into_iter()
        .enumerate()
        {
            store_float(
                fast,
                &mut memory,
                stack,
                planes.wrapping_add(address),
                rvas[i + 1],
                i == 3,
            )?;
        }
    }
    stack.fld_m32(fast.read_word(&mut memory, receiver.wrapping_add(0xe0), 0x5754f)?);
    stack.fmul_m32(fast.read_word(&mut memory, planes.wrapping_add(0x58), 0x57555)?);
    stack.fld_m32(fast.read_word(&mut memory, receiver.wrapping_add(0xdc), 0x57558)?);
    stack.fmul_m32(fast.read_word(&mut memory, planes.wrapping_add(0x54), 0x5755e)?);
    stack.faddp_st1();
    stack.fld_m32(fast.read_word(&mut memory, receiver.wrapping_add(0xd8), 0x57563)?);
    stack.fmul_m32(fast.read_word(&mut memory, planes.wrapping_add(0x50), 0x57569)?);
    stack.faddp_st1();
    for (i, (offset, rva)) in [
        (0xc, 0x5756e),
        (0x9c, 0x57571),
        (0x98, 0x57577),
        (0x94, 0x5757d),
        (0x90, 0x57583),
    ]
    .into_iter()
    .enumerate()
    {
        store_float(
            fast,
            &mut memory,
            stack,
            planes.wrapping_add(offset),
            rva,
            i == 4,
        )?;
    }
    Ok(0)
}

#[cfg(test)]
mod tests;
