//! Local owner fields used by Control.dll +0xe980 selectors 0xa2 and 0xb3.

/// Byte and word accesses to the same owner and input pointer used by +0xe980.
pub trait LocalDamageMessageHost {
    type Error;

    fn read_owner_word(&mut self, offset: u32) -> Result<u32, Self::Error>;
    fn read_input_byte(&mut self) -> Result<u8, Self::Error>;
    fn read_input_word(&mut self) -> Result<u32, Self::Error>;
    fn write_owner_byte(&mut self, offset: u32, value: u8) -> Result<(), Self::Error>;
    fn write_owner_word(&mut self, offset: u32, value: u32) -> Result<(), Self::Error>;
}

/// Control.dll +0xe980, the two local selectors and the default case.
/// The dispatcher handles the remaining selectors before calling this leaf.
/// The default case returns zero without accessing the owner or input.
///
/// # Errors
/// Propagates the first inaccessible word or byte after any earlier writes.
pub fn local_damage_message_e980<H: LocalDamageMessageHost>(
    selector: u32,
    host: &mut H,
) -> Result<u32, H::Error> {
    match selector {
        0xa2 => {
            let value = host.read_input_byte()?;
            host.write_owner_byte(0x5b0, value)?;
            Ok(1)
        }
        0xb3 => {
            let enabled = host.read_owner_word(0x50)? == 4 && host.read_input_word()? != 0;
            host.write_owner_byte(0x65c, u8::from(enabled))?;
            for offset in [0x1d4, 0x1d8, 0x1dc] {
                host.write_owner_word(offset, 0)?;
            }
            Ok(1)
        }
        _ => Ok(0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Audit {
        class: u32,
        input: u32,
        accesses: Vec<(u8, u32, u32)>,
    }

    impl LocalDamageMessageHost for Audit {
        type Error = ();

        fn read_owner_word(&mut self, offset: u32) -> Result<u32, ()> {
            self.accesses.push((0, offset, 0));
            Ok(self.class)
        }

        fn read_input_byte(&mut self) -> Result<u8, ()> {
            self.accesses.push((1, 0, 0));
            Ok(self.input as u8)
        }

        fn read_input_word(&mut self) -> Result<u32, ()> {
            self.accesses.push((2, 0, 0));
            Ok(self.input)
        }

        fn write_owner_byte(&mut self, offset: u32, value: u8) -> Result<(), ()> {
            self.accesses.push((3, offset, u32::from(value)));
            Ok(())
        }

        fn write_owner_word(&mut self, offset: u32, value: u32) -> Result<(), ()> {
            self.accesses.push((4, offset, value));
            Ok(())
        }
    }

    #[test]
    fn access_width_order_and_raw_nonzero() {
        let mut host = Audit {
            class: 4,
            input: 0x8000_00ab,
            ..Audit::default()
        };
        assert_eq!(local_damage_message_e980(0xa2, &mut host), Ok(1));
        assert_eq!(host.accesses, [(1, 0, 0), (3, 0x5b0, 0xab)]);
        host.accesses.clear();
        assert_eq!(local_damage_message_e980(0xb3, &mut host), Ok(1));
        assert_eq!(
            host.accesses,
            [
                (0, 0x50, 0),
                (2, 0, 0),
                (3, 0x65c, 1),
                (4, 0x1d4, 0),
                (4, 0x1d8, 0),
                (4, 0x1dc, 0),
            ]
        );
        host.accesses.clear();
        host.class = 3;
        assert_eq!(local_damage_message_e980(0xb3, &mut host), Ok(1));
        assert_eq!(
            host.accesses,
            [
                (0, 0x50, 0),
                (3, 0x65c, 0),
                (4, 0x1d4, 0),
                (4, 0x1d8, 0),
                (4, 0x1dc, 0),
            ]
        );
        host.accesses.clear();
        assert_eq!(local_damage_message_e980(0xffff_ffff, &mut host), Ok(0));
        assert!(host.accesses.is_empty());
    }
}
