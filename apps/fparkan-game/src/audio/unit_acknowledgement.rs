use super::{GameAudio, VariationRng};

#[cfg(test)]
#[path = "variation_tests.rs"]
mod variation_tests;

// The size banks at iron3d+0x5d8ba use these entries in the same order.
const ACKNOWLEDGEMENTS: [&str; 5] = [
    "VOICE_ACKNOWLEDGE",
    "VOICE_AFFIRMATIVE",
    "VOICE_OK",
    "VOICE_YES_SIR",
    "VOICE_EXECUTE",
];

#[derive(Debug, PartialEq, Eq)]
pub(super) struct UnitAcknowledgement {
    rng: VariationRng,
    previous: i32,
}

impl UnitAcknowledgement {
    pub(super) fn new(seed: u32) -> Self {
        Self {
            rng: VariationRng::from_clock(seed),
            previous: -1,
        }
    }

    pub(super) fn next(&mut self, size: u32) -> String {
        // iron3d+0x8ecc0 changes banks without resetting the previous index.
        let suffix = match size {
            1 | 2 => "_S",
            4 | 5 => "_B",
            _ => "",
        };
        let index = self
            .rng
            .choose(ACKNOWLEDGEMENTS.len(), &mut self.previous)
            .expect("non-empty acknowledgement bank");
        format!("{}{suffix}", ACKNOWLEDGEMENTS[index])
    }
}

impl GameAudio {
    pub(crate) fn queue_vehicle_capture_voice(&mut self) -> Result<String, String> {
        self.queue_unit_acknowledgement(4)
    }

    pub(crate) fn queue_unit_acknowledgement(&mut self, size: u32) -> Result<String, String> {
        let symbol = self.variation_state.borrow_mut().unit.next(size);
        self.queue_game_voice(&symbol)
    }
}

#[cfg(test)]
mod tests {
    use super::{UnitAcknowledgement, ACKNOWLEDGEMENTS};

    #[test]
    fn capture_acknowledgements_follow_the_native_bank_order_and_skip_repeats() {
        let mut voice = UnitAcknowledgement::new(0x156a_e3bf);
        let expected = [2, 3, 2, 3, 2, 4, 3, 4, 3, 0].map(|i| format!("{}_B", ACKNOWLEDGEMENTS[i]));
        let actual = std::array::from_fn::<_, 10, _>(|_| voice.next(4));
        assert_eq!(actual, expected);
    }

    #[test]
    fn changing_size_banks_keeps_the_same_non_repeating_selector() {
        let mut voice = UnitAcknowledgement::new(0x156a_e3bf);
        let actual = [4, 3, 2, 5, 1].map(|size| voice.next(size));
        assert_eq!(
            actual,
            [
                "VOICE_OK_B",
                "VOICE_YES_SIR",
                "VOICE_OK_S",
                "VOICE_YES_SIR_B",
                "VOICE_OK_S",
            ]
        );
    }
}
