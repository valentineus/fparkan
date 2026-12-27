use super::*;

#[test]
fn initialization_preserves_gap_and_registers_after_all_stores() {
    for image in [0x0040_0000, 0x1000_0000, 0x6500_0000] {
        for result in [0, u32::MAX, 0x1234_5678] {
            let mut globals = FrustumGlobals {
                words: [0xa5a5_5a5a; 27],
            };
            let mut expected = [0xa5a5_5a5a; 27];
            expected[0] = image + 0x71920;
            expected[4..20].fill(0);
            for i in [4, 9, 14, 19] {
                expected[i] = 0x3f80_0000;
            }
            expected[20..26].fill(0x3f80_0000);
            expected[26] = 0x0001_0000;
            assert_eq!(
                initialize_11cc0(&mut globals, image, |state, handler| {
                    assert_eq!(handler, image + 0x11df0);
                    assert_eq!(state.words(), &expected);
                    state.words_mut()[5] = 0x1122_3344;
                    result
                }),
                result
            );
            expected[5] = 0x1122_3344;
            assert_eq!(globals.words(), &expected);
            assert_eq!(exit_11df0(result), result);
            assert_eq!(globals.words(), &expected);
        }
    }
}

#[test]
fn repeated_initialization_replaces_only_the_native_stores() {
    #[repr(C)]
    struct Surround {
        before: u32,
        globals: FrustumGlobals,
        after: u32,
    }
    let mut state = Surround {
        before: 0x1234_5678,
        globals: FrustumGlobals::default(),
        after: 0x8765_4321,
    };
    assert_eq!(std::mem::size_of::<FrustumGlobals>(), 0x6c);
    initialize_11cc0(&mut state.globals, 0x1000_0000, |_, _| 0);
    state.globals.words_mut().fill(0xdead_beef);
    initialize_11cc0(&mut state.globals, 0x6500_0000, |_, _| 0);
    assert_eq!(state.globals.words()[0], 0x6507_1920);
    assert_eq!(&state.globals.words()[1..4], &[0xdead_beef; 3]);
    assert_eq!(state.globals.words()[4], 0x3f80_0000);
    assert_eq!(state.globals.words()[5], 0);
    assert_eq!(state.globals.words()[26], 0x0001_0000);
    assert_eq!((state.before, state.after), (0x1234_5678, 0x8765_4321));
}
