/// Terrain.dll RVA 0x58327. __CxxThrowException@8, up to the Win32 call.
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

/// Terrain.dll RVA 0x50da0. ECX = month, EDX = year.
pub fn days_in_month(month: i32, year: i32) -> u32 {
    let days = [0, 31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    if year % 4 == 0 && year % 100 != 0 && month == 2 {
        return 29;
    }
    if month <= 0 || month > 12 {
        return 0;
    }
    days[month as usize]
}

/// Terrain.dll RVA 0x50e40. The original excludes every multiple of 100.
pub fn is_leap_year(year: i32) -> u32 {
    if year % 4 != 0 || year % 100 == 0 {
        return 0;
    }
    1
}
