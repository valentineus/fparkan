use crate::{ai, ngi32, oracle::compare};

// Six-byte filters referenced by the SEH scope tables in GOG PE32 images.
type Filter = fn() -> u32;
const FILTERS: [(&str, u32, Filter); 7] = [
    ("ai.dll", 0x2577c, ai::seh_filter_2577c),
    ("ai.dll", 0x2591c, ai::seh_filter_2591c),
    ("ai.dll", 0x259ac, ai::seh_filter_259ac),
    ("ai.dll", 0x2ff24, ai::seh_filter_2ff24),
    ("ai.dll", 0x318d6, ai::seh_filter_318d6),
    ("ai.dll", 0x319cc, ai::seh_filter_319cc),
    ("Ngi32.dll", 0x15b9d, ngi32::seh_filter_15b9d),
];

#[test]
fn execute_handler() {
    for (module, rva, filter) in FILTERS {
        assert_eq!(filter(), 1, "{module} RVA {rva:#x}");
    }
}

#[test]
#[ignore = "requires GOG and 32-bit Windows PowerShell"]
fn execute_handler_matches_original() {
    for (module, rva, filter) in FILTERS {
        compare(module, rva, 0, &[vec![]], |_| filter());
    }
}
