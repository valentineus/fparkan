use crate::X87Stack;

/// ArealMap.dll RVA 0x17660. Leave the XY length in ST(0).
pub fn horizontal_length_17660(stack: &mut X87Stack, vector: &[u32; 3]) {
    crate::behavior::length_xy_on_stack(stack, vector);
}

#[cfg(test)]
mod tests;
