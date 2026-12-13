pub mod exit;

/// MisLoad.dll RVA 0x7d5b. __CxxThrowException@8, up to the Win32 call.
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
