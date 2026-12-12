use crate::oracle::compare_abi;
use crate::terrain::{days_in_month, is_leap_year};

// EAX at 0x50e40 and February at 0x50da0, independently captured.
const YEARS: [(i32, u32, u32); 18] = [
    (i32::MIN, 1, 29),
    (-400, 0, 28),
    (-100, 0, 28),
    (-4, 1, 29),
    (-1, 0, 28),
    (0, 0, 28),
    (1, 0, 28),
    (4, 1, 29),
    (100, 0, 28),
    (400, 0, 28),
    (1900, 0, 28),
    (1996, 1, 29),
    (1999, 0, 28),
    (2000, 0, 28),
    (2004, 1, 29),
    (2100, 0, 28),
    (2400, 0, 28),
    (i32::MAX, 0, 28),
];

const MONTHS: [i32; 17] = [
    i32::MIN,
    -1,
    0,
    1,
    2,
    3,
    4,
    5,
    6,
    7,
    8,
    9,
    10,
    11,
    12,
    13,
    i32::MAX,
];

#[test]
fn matches_captured_calendar() {
    for (year, leap, feb) in YEARS {
        assert_eq!(is_leap_year(year), leap, "{year}");
        assert_eq!(
            MONTHS.map(|month| days_in_month(month, year)),
            [0, 0, 0, 31, feb, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31, 0, 0],
            "{year}"
        );
    }
}

#[test]
#[ignore = "requires GOG Terrain.dll and the x86 oracle"]
fn matches_original() {
    let mut years = Vec::new();
    let mut dates = Vec::new();
    for (year, _, _) in YEARS {
        years.push([year.to_le_bytes(), [0xa5; 4]].concat());
        for month in MONTHS {
            dates.push([month.to_le_bytes(), year.to_le_bytes()].concat());
        }
    }
    compare_abi("Terrain.dll", 0x50e40, 0, "calendar", &years, |bytes| {
        is_leap_year(i32::from_le_bytes(bytes[..4].try_into().unwrap()))
    });
    compare_abi("Terrain.dll", 0x50da0, 0, "calendar", &dates, |bytes| {
        days_in_month(
            i32::from_le_bytes(bytes[..4].try_into().unwrap()),
            i32::from_le_bytes(bytes[4..].try_into().unwrap()),
        )
    });
}
