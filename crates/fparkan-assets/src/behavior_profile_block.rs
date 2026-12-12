/// The 128-byte Behavior.dll profile block from the GOG release.
#[repr(transparent)]
pub struct BehaviorProfileBlock(pub [u32; 32]);

impl BehaviorProfileBlock {
    // Behavior.dll RVA 0x22d90
    pub fn construct(&mut self) -> &mut Self {
        self.0[28] = 0;
        self.0[29] = 0;
        self.0[30] = 0;
        self.0[31] = 16;
        self.0[27] = 0x591b0; // Module-relative vtable address.
        self.0[1] = 1;
        self.0[2] = 1;
        self.0[3] = 1;
        self.0[4] = 1;
        self.0[5] = 1;
        self.0[6] = 1;
        self.0[7] = 1;
        self.0[8] = 1;
        self.0[9] = 1;
        self.0[10] = 1;
        self.0[11] = 1;
        self.0[12] = 1;
        self.0[13] = 1;
        self.0[14] = 1;
        self.0[15] = 1;
        self.0[16] = 1;
        self.0[17] = 1;
        self.0[18] = 1;
        self.0[0] = 0x8100_0000;
        self.0[19] = 0x42c8_0000;
        self.0[20] = 0;
        self.0[21] = 0x41a0_0000;
        self.0[22] = 0x40a0_0000;
        self.0[23] = 0x42c8_0000;
        self.0[24] = 0x42c8_0000;
        self.0[25] = 0;
        self.0[26] = 0;
        self
    }

    // Behavior.dll RVA 0x22e20, binder virtual call at vtable offset +0x20
    pub fn register(
        &mut self,
        mut bind: impl FnMut(&'static str, &'static str, &mut u32) -> u32,
    ) -> u32 {
        bind("DWORD", "Type", &mut self.0[0]);
        bind("BOOL", "CanMove", &mut self.0[1]);
        bind("BOOL", "CanFire", &mut self.0[2]);
        bind("BOOL", "CanTargeting", &mut self.0[3]);
        bind("BOOL", "CanControlDevice", &mut self.0[4]);
        bind("BOOL", "Task_Stop", &mut self.0[5]);
        bind("BOOL", "Task_Go", &mut self.0[6]);
        bind("BOOL", "Task_Attack", &mut self.0[7]);
        bind("BOOL", "Task_Search", &mut self.0[8]);
        bind("BOOL", "Task_Patrol", &mut self.0[9]);
        bind("BOOL", "Task_Reload", &mut self.0[10]);
        bind("BOOL", "Task_Repare", &mut self.0[11]);
        bind("BOOL", "Task_Transport", &mut self.0[12]);
        bind("BOOL", "Task_Build", &mut self.0[13]);
        bind("BOOL", "Task_RandomGo", &mut self.0[14]);
        bind("BOOL", "Task_Charge", &mut self.0[15]);
        bind("BOOL", "Task_Mine", &mut self.0[16]);
        bind("BOOL", "Task_Construct", &mut self.0[17]);
        bind("BOOL", "Task_Research", &mut self.0[18]);
        bind("float", "Store_Ore_Maximum", &mut self.0[19]);
        bind("float", "Store_Ore_Now", &mut self.0[20]);
        bind("float", "Transfer_Ore_OnBoard", &mut self.0[21]);
        bind("float", "Transfer_Ore_OffBoard", &mut self.0[22]);
        bind("float", "Transfer_Power_In", &mut self.0[23]);
        bind("float", "Transfer_Power_Out", &mut self.0[24]);
        bind("float", "Use_Power", &mut self.0[25]);
        bind("float", "Use_Ore", &mut self.0[26])
    }
}

#[cfg(test)]
#[path = "../../../tools/oracle/compare.rs"]
mod oracle;

#[cfg(test)]
mod tests {
    use super::{oracle, BehaviorProfileBlock};

    const CONSTRUCTED_WORDS: [u32; 32] = [
        0x8100_0000,
        1,
        1,
        1,
        1,
        1,
        1,
        1,
        1,
        1,
        1,
        1,
        1,
        1,
        1,
        1,
        1,
        1,
        1,
        0x42c8_0000,
        0,
        0x41a0_0000,
        0x40a0_0000,
        0x42c8_0000,
        0x42c8_0000,
        0,
        0,
        0x591b0,
        0,
        0,
        0,
        16,
    ];

    const BINDINGS: [(&str, &str); 27] = [
        ("DWORD", "Type"),
        ("BOOL", "CanMove"),
        ("BOOL", "CanFire"),
        ("BOOL", "CanTargeting"),
        ("BOOL", "CanControlDevice"),
        ("BOOL", "Task_Stop"),
        ("BOOL", "Task_Go"),
        ("BOOL", "Task_Attack"),
        ("BOOL", "Task_Search"),
        ("BOOL", "Task_Patrol"),
        ("BOOL", "Task_Reload"),
        ("BOOL", "Task_Repare"),
        ("BOOL", "Task_Transport"),
        ("BOOL", "Task_Build"),
        ("BOOL", "Task_RandomGo"),
        ("BOOL", "Task_Charge"),
        ("BOOL", "Task_Mine"),
        ("BOOL", "Task_Construct"),
        ("BOOL", "Task_Research"),
        ("float", "Store_Ore_Maximum"),
        ("float", "Store_Ore_Now"),
        ("float", "Transfer_Ore_OnBoard"),
        ("float", "Transfer_Ore_OffBoard"),
        ("float", "Transfer_Power_In"),
        ("float", "Transfer_Power_Out"),
        ("float", "Use_Power"),
        ("float", "Use_Ore"),
    ];

    #[test]
    fn constructor_rewrites_every_word_and_returns_self() {
        let mut profile = BehaviorProfileBlock([0xa5a5_a5a5; 32]);
        let address = std::ptr::from_ref(&profile);
        let constructed = profile.construct();
        assert_eq!(std::ptr::from_ref(constructed), address);
        assert_eq!(constructed.0, CONSTRUCTED_WORDS);
    }

    #[test]
    fn register_uses_ordered_mutable_fields_and_returns_the_last_reply() {
        let mut profile = BehaviorProfileBlock(CONSTRUCTED_WORDS);
        let mut index = 0;
        let result = profile.register(|field_type, name, field| {
            assert_eq!((field_type, name), BINDINGS[index]);
            assert_eq!(*field, CONSTRUCTED_WORDS[index]);
            *field = 0xabcd_0000 + index as u32;
            index += 1;
            index as u32
        });
        assert_eq!(index, BINDINGS.len());
        assert_eq!(result, 27);
        for (index, word) in profile.0[..27].iter().enumerate() {
            assert_eq!(*word, 0xabcd_0000 + index as u32);
        }
        assert_eq!(profile.0[27..], CONSTRUCTED_WORDS[27..]);
    }

    #[test]
    #[ignore = "requires the original GOG Behavior.dll"]
    fn compare_gog_behavior_profile_block() {
        const BLOCK_LEN: usize = 128;
        const ROW_LEN: usize = 36;

        fn read_block(bytes: &[u8]) -> BehaviorProfileBlock {
            BehaviorProfileBlock(std::array::from_fn(|index| {
                let offset = index * 4;
                u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
            }))
        }

        fn write_block(bytes: &mut [u8], words: &[u32; 32]) {
            for (slot, word) in bytes[..BLOCK_LEN].chunks_exact_mut(4).zip(words) {
                slot.copy_from_slice(&word.to_le_bytes());
            }
        }

        oracle::compare_abi(
            "Behavior.dll",
            0x22d90,
            0x591b0,
            "bprofile",
            &[vec![0xa5; BLOCK_LEN]],
            |packet| {
                let mut profile = read_block(packet);
                let address = std::ptr::from_ref(&profile).addr();
                let constructed = profile.construct();
                write_block(packet, &constructed.0);
                let returned_address = std::ptr::from_ref(constructed).addr();
                assert_eq!(returned_address, address);
                (returned_address - address) as u32
            },
        );

        let mut registration = vec![0xa5; BLOCK_LEN + BINDINGS.len() * ROW_LEN];
        write_block(&mut registration, &CONSTRUCTED_WORDS);
        oracle::compare_abi(
            "Behavior.dll",
            0x22e20,
            0x591b0,
            "bprofile",
            &[registration],
            |packet| {
                let mut profile = read_block(packet);
                let base = profile.0.as_ptr().addr();
                let mut index = 0;
                let result = profile.register(|field_type, name, field| {
                    let row_start = BLOCK_LEN + index * ROW_LEN;
                    let row = &mut packet[row_start..row_start + ROW_LEN];
                    let offset = (std::ptr::from_ref(field).addr() - base) as u32;
                    row[..4].copy_from_slice(&offset.to_le_bytes());
                    row[4..4 + field_type.len()].copy_from_slice(field_type.as_bytes());
                    row[4 + field_type.len()] = 0;
                    row[12..12 + name.len()].copy_from_slice(name.as_bytes());
                    row[12 + name.len()] = 0;
                    let reply = 0x3141_5900 + index as u32;
                    index += 1;
                    reply
                });
                assert_eq!(index, BINDINGS.len());
                write_block(packet, &profile.0);
                result
            },
        );
    }
}
