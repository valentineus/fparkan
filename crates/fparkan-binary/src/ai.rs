/// ai.dll RVA 0x2577c. MOV EAX,1 / RET.
pub fn seh_filter_2577c() -> u32 {
    1
}

/// ai.dll RVA 0x2591c. MOV EAX,1 / RET.
pub fn seh_filter_2591c() -> u32 {
    1
}

/// ai.dll RVA 0x259ac. MOV EAX,1 / RET.
pub fn seh_filter_259ac() -> u32 {
    1
}

/// ai.dll RVA 0x2ff24. MOV EAX,1 / RET.
pub fn seh_filter_2ff24() -> u32 {
    1
}

/// ai.dll RVA 0x318d6. MOV EAX,1 / RET.
pub fn seh_filter_318d6() -> u32 {
    1
}

/// ai.dll RVA 0x319cc. MOV EAX,1 / RET.
pub fn seh_filter_319cc() -> u32 {
    1
}

/// ai.dll RVA 0x1da10. __CxxThrowException@8, up to the Win32 call.
pub fn cxx_throw_exception(
    object: u32,
    throw_info: u32,
    raise_exception: impl FnOnce(u32, u32, u32, &[u32]),
) {
    let mut record = [0xe06d_7363, 1, 0, 0, 3, 0x1993_0520, 0, 0];
    record[6] = object;
    record[7] = throw_info;
    raise_exception(record[0], record[1], record[4], &record[5..]);
}
