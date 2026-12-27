//! World3D.dll MAN interface queries.

use fparkan_x87::X87Stack;

/// The two registers returned by the MAN query.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ManualQueryRegisters {
    pub eax: u32,
    pub edx: u32,
}

/// World3D.dll RVA 0xec40. Dispatch slot zero on the current outer or the
/// MAN primary interface at owner + 4. The callback receives the receiver,
/// incoming EDX, output address and output word. It may change the x87 stack
/// or write the output before returning an error.
pub fn query_manual_ec40<E>(
    owner: u32,
    outer: u32,
    edx: u32,
    output_address: u32,
    output: &mut u32,
    stack: &mut X87Stack,
    dispatch: impl FnOnce(u32, u32, u32, &mut u32, &mut X87Stack) -> Result<ManualQueryRegisters, E>,
) -> Result<ManualQueryRegisters, E> {
    let receiver = if outer != 0 {
        outer
    } else {
        owner.wrapping_add(4)
    };
    dispatch(receiver, edx, output_address, output, stack)
}

/// World3D.dll RVA 0xb1f0. Query the MAN primary interface. Selector zero
/// loads the output address into EDX, while selector 0x19 preserves EDX.
/// Other selectors leave the output and EDX unchanged.
pub fn query_manual_b1f0(
    receiver: u32,
    edx: u32,
    output_address: u32,
    output: &mut u32,
) -> ManualQueryRegisters {
    match edx {
        0 => {
            *output = receiver.wrapping_sub(4);
            ManualQueryRegisters {
                eax: 1,
                edx: output_address,
            }
        }
        0x19 => {
            *output = receiver.wrapping_sub(4);
            ManualQueryRegisters { eax: 1, edx }
        }
        _ => ManualQueryRegisters { eax: 0, edx },
    }
}

#[cfg(test)]
mod tests;
