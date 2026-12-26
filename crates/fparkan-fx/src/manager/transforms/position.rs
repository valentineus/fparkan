//! Effect's instance position setter and its synchronous frame query.

use super::{
    find_instance_ordinal_63d0,
    matrix::{read_matrix, virtual_method},
    read_word, rebuild_instance_transform_7c90, write_word, EffectArithmetic, MatrixQuery,
    MatrixQueryHost, TransformError,
};
use fparkan_x87::ngi32::{driver::Heap, point::transform_1cef0_mxcsr};

/// The current Ngi32 FastProc +0x84 entry. The GOG machine selects 0x1cef0.
/// Other targets remain explicit until their stateful behavior is connected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PositionPointTransform {
    Sse1cef0,
    Unsupported { address: u32 },
}

/// Effect.dll RVA 0x4830. Set the position of the first matching instance.
/// The frame query can change the input position before it is read.
/// Returns the rebuilt matrix address, or `u32::MAX` for an absent ID.
///
/// # Errors
/// Returns the first inaccessible operand, missing virtual method, unsupported
/// FastProc target or provider error. Earlier effects remain visible.
pub fn set_instance_position_4830(
    heap: &mut Heap,
    manager: u32,
    id: u32,
    selector: u32,
    position: u32,
    point_transform: PositionPointTransform,
    arithmetic: &mut EffectArithmetic<'_>,
    host: &mut impl MatrixQueryHost,
) -> Result<u32, TransformError> {
    let ordinal = find_instance_ordinal_63d0(heap, manager, id)?;
    if ordinal == u32::MAX {
        return Ok(u32::MAX);
    }
    let instances = read_word(heap, manager.wrapping_add(0x48), 0x484e)?;
    let anchors = read_word(heap, manager.wrapping_add(0x58), 0x4851)?;
    let instance = read_word(
        heap,
        instances.wrapping_add(ordinal.wrapping_mul(4)),
        0x4854,
    )?;
    let anchor_slot = anchors.wrapping_add(ordinal.wrapping_mul(4));
    let anchor = read_word(heap, anchor_slot, 0x4857)?;
    if anchor == u32::MAX {
        for (offset, load, store) in [
            (0, 0x4906, 0x4908),
            (4, 0x490a, 0x490d),
            (8, 0x4910, 0x4913),
        ] {
            let value = read_word(heap, position.wrapping_add(offset), load)?;
            write_word(heap, instance.wrapping_add(0x44 + offset), value, store)?;
        }
    } else {
        let mesh = read_word(heap, manager.wrapping_add(0x1c), 0x4866)?;
        let query = if mesh != 0 {
            let node = read_word(heap, anchor_slot, 0x486d)?;
            let method = virtual_method(heap, mesh, 0x486f, 0x10, 0x487d)?;
            MatrixQuery::Node {
                mesh,
                method,
                node,
                selector,
            }
        } else {
            let scene = read_word(heap, manager.wrapping_add(0x0c), 0x4882)?;
            let method = virtual_method(heap, scene, 0x488d, 0x20, 0x4892)?;
            MatrixQuery::Scene {
                scene,
                method,
                selector,
            }
        };
        let source = host.matrix(query, heap, arithmetic)?;
        // REP MOVSD copies the entire returned matrix before reading position.
        let matrix = read_matrix(heap, source, 0x48aa)?;
        let mut point = [0; 3];
        for (i, (word, rva)) in point.iter_mut().zip([0x48b0, 0x48ba, 0x48c6]).enumerate() {
            *word = read_word(heap, position.wrapping_add(i as u32 * 4), rva)?;
        }
        match point_transform {
            PositionPointTransform::Sse1cef0 => {
                transform_1cef0_mxcsr(
                    matrix[..12].try_into().unwrap(),
                    &mut point,
                    arithmetic.mxcsr,
                );
            }
            PositionPointTransform::Unsupported { address } => {
                return Err(TransformError::Call {
                    rva: 0x48d1,
                    address,
                });
            }
        }
        for (i, (value, rva)) in point.into_iter().zip([0x48e2, 0x48e9, 0x48ec]).enumerate() {
            write_word(heap, instance.wrapping_add(0x44 + i as u32 * 4), value, rva)?;
        }
    }
    rebuild_instance_transform_7c90(heap, arithmetic.stack, instance)
}

#[cfg(test)]
mod tests;
