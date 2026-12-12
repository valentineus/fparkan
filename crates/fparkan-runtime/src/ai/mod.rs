//! ai.dll problem records. Words retain the original 32-bit layout.

#[cfg(test)]
mod condition_tests;
#[cfg(test)]
#[path = "../../../../tools/oracle/compare.rs"]
mod oracle;
#[cfg(test)]
mod problem_tests;
#[cfg(test)]
mod record_tests;

/// ai.dll RVA 0x2970.
pub fn list_count(words: &[u32; 5]) -> u32 {
    words[1]
}

/// ai.dll RVA 0x4330. The object passed to slot +0x18 at RVA 0x524c.
pub fn init_query(words: &mut [u32; 79]) -> &mut [u32; 79] {
    words[0] = 0;
    words[1] = 0;
    words[2] = 0;
    init_query_data((&mut words[3..68]).try_into().unwrap());
    init_query_tail((&mut words[68..75]).try_into().unwrap());
    words[75] = 0;
    words[76] = 0;
    words[77] = 0;
    words[78] = 0x3f80_0000;
    words
}

/// ai.dll RVA 0x4380.
pub fn init_query_data(words: &mut [u32; 65]) -> &mut [u32; 65] {
    words[0] = 0x204;
    words[1..].fill(0);
    words
}

/// ai.dll RVA 0x43a0. The three words after the first retain their input bits.
pub fn init_query_tail(words: &mut [u32; 7]) -> &mut [u32; 7] {
    words[0] = 0;
    words[4] = 0;
    words[5] = u32::MAX;
    words[6] = 0;
    words
}

/// ai.dll RVA 0x43c0.
pub fn init_record(words: &mut [u32; 8], image_base: u32) -> &mut [u32; 8] {
    init_record_list((&mut words[3..8]).try_into().unwrap(), image_base);
    words[0] = image_base.wrapping_add(0x343f4);
    words[2] = u32::MAX;
    words[1] = 0;
    // The list vtable has RVA 0x6d60 at +4.
    clear_list((&mut words[3..8]).try_into().unwrap());
    words
}

/// ai.dll RVA 0x4420.
pub fn copy_record<'a>(
    words: &'a mut [u32; 8],
    image_base: u32,
    source: &[u32; 8],
) -> &'a mut [u32; 8] {
    init_record_list((&mut words[3..8]).try_into().unwrap(), image_base);
    words[0] = image_base.wrapping_add(0x343f4);
    let id = source[2];
    let owner = source[1];
    words[2] = id;
    words[1] = owner;
    clear_list((&mut words[3..8]).try_into().unwrap());
    words
}

/// ai.dll RVA 0x4460.
pub fn init_record_with(
    words: &mut [u32; 8],
    image_base: u32,
    owner: u32,
    id: u32,
) -> &mut [u32; 8] {
    init_record_list((&mut words[3..8]).try_into().unwrap(), image_base);
    words[1] = owner;
    words[0] = image_base.wrapping_add(0x343f4);
    words[2] = id;
    clear_list((&mut words[3..8]).try_into().unwrap());
    words
}

/// ai.dll RVA 0x4490. `sete al` leaves the upper 24 bits of the record ID in EAX.
pub fn record_id_equal(words: &[u32; 8], other: &[u32; 8]) -> u32 {
    let other_id = other[2];
    let id = words[2];
    (id & 0xffff_ff00) | u32::from(id == other_id)
}

/// ai.dll RVA 0x44b0.
pub fn assign_record<'a>(words: &'a mut [u32; 8], source: &[u32; 8]) -> &'a mut [u32; 8] {
    let id = source[2];
    let owner = source[1];
    words[2] = id;
    words[1] = owner;
    clear_list((&mut words[3..8]).try_into().unwrap());
    words
}

/// ai.dll RVA 0x4510.
pub fn clear_record_list(words: &mut [u32; 8]) {
    clear_list((&mut words[3..8]).try_into().unwrap());
}

/// ai.dll RVA 0x4520.
pub fn reset_record(words: &mut [u32; 8]) {
    words[2] = u32::MAX;
    clear_list((&mut words[3..8]).try_into().unwrap());
}

/// ai.dll RVA 0x4790.
pub fn init_record_list(words: &mut [u32; 5], image_base: u32) -> &mut [u32; 5] {
    words[1] = 0;
    words[2] = 0;
    words[3] = 0;
    words[4] = 0x10;
    words[0] = image_base.wrapping_add(0x343f8);
    words
}

/// ai.dll RVA 0x4e50. Stack arguments in order from ESP+4 at entry.
pub fn init_problem(words: &mut [u32; 25], image_base: u32, args: [u32; 8]) -> &mut [u32; 25] {
    init_conditions((&mut words[13..18]).try_into().unwrap(), image_base);
    init_groups((&mut words[19..24]).try_into().unwrap(), image_base);
    words[0] = args[1];
    words[2] = args[6];
    words[3] = args[7];
    words[1] = args[5];
    words[24] = args[0];
    words[9] = args[3];
    words[10] = args[3];
    words[5] = args[2];
    words[4] = u32::MAX;
    words[6] = 0;
    words[7] = 0;
    words[8] = 0;
    words[11] = args[4];
    // Both freshly installed vtables have RVA 0x6d60 at +4.
    clear_list((&mut words[13..18]).try_into().unwrap());
    clear_list((&mut words[19..24]).try_into().unwrap());
    words[12] &= 0xffff_ff00;
    words[18] = 0;
    words
}

/// ai.dll RVA 0x6c80. List of 16-byte conditions.
pub fn init_conditions(words: &mut [u32; 5], image_base: u32) -> &mut [u32; 5] {
    words[1] = 0;
    words[2] = 0;
    words[3] = 0;
    words[4] = 0x10;
    words[0] = image_base.wrapping_add(0x3449c);
    words
}

/// ai.dll RVA 0x6cd0. List of 32-byte groups.
pub fn init_groups(words: &mut [u32; 5], image_base: u32) -> &mut [u32; 5] {
    words[1] = 0;
    words[2] = 0;
    words[3] = 0;
    words[4] = 0x10;
    words[0] = image_base.wrapping_add(0x344ac);
    words
}

/// ai.dll RVA 0x6d60.
pub fn clear_list(words: &mut [u32; 5]) {
    words[1] = 0;
}
