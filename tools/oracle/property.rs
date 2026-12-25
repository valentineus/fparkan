//! Differential tests for independent, resettable oracle calls. Keep the
//! original value trees so shrinking does not depend on regenerating a case.

use proptest::strategy::{Strategy, ValueTree};
use proptest::test_runner::{Config, RngAlgorithm, RngSeed, TestRunner};

pub(crate) fn seed(default: u64) -> u64 {
    match std::env::var("PROPTEST_RNG_SEED") {
        Ok(value) => value
            .parse()
            .unwrap_or_else(|error| panic!("invalid PROPTEST_RNG_SEED {value:?}: {error}")),
        Err(std::env::VarError::NotPresent) => default,
        Err(error) => panic!("could not read PROPTEST_RNG_SEED: {error}"),
    }
}

pub(crate) fn compare<S: Strategy>(
    label: &str,
    seed: u64,
    cases: u32,
    strategy: S,
    encode: impl Fn(S::Value) -> Vec<u8>,
    original: impl Fn(&[Vec<u8>]) -> Vec<(u32, Vec<u8>)>,
    rust: impl Fn(&mut [u8]) -> u32,
) {
    let context = format!("{label}, seed {seed}");
    assert!(cases > 0, "{context}: no property cases");
    let mut runner = TestRunner::new(Config {
        cases,
        rng_algorithm: RngAlgorithm::ChaCha,
        rng_seed: RngSeed::Fixed(seed),
        failure_persistence: None,
        ..Config::default()
    });
    let trees: Vec<_> = (1..=cases)
        .map(|case| {
            strategy.new_tree(&mut runner).unwrap_or_else(|error| {
                panic!("{context}, case {case}: could not generate input: {error}")
            })
        })
        .collect();
    let inputs: Vec<_> = trees.iter().map(|tree| encode(tree.current())).collect();

    let checked_original = |inputs: &[Vec<u8>], first_case: usize| {
        let results = original(inputs);
        assert_eq!(
            results.len(),
            inputs.len(),
            "{context}, starting at case {first_case}: wrong result count from the original"
        );
        for (index, (input, (_, memory))) in inputs.iter().zip(&results).enumerate() {
            let case = first_case + index;
            assert_eq!(
                memory.len(),
                input.len(),
                "{context}, case {case}: wrong memory length from the original"
            );
        }
        results
    };

    let results = checked_original(&inputs, 1);
    for (index, ((mut tree, input), result)) in
        trees.into_iter().zip(inputs).zip(results).enumerate()
    {
        let Some(difference) = first_difference(&input, &result, &rust) else {
            continue;
        };
        let case = index + 1;
        let mut failure = (format!("{:?}", tree.current()), input, difference);
        let mut changed = tree.simplify();
        // A shrink candidate requires a fresh oracle process. Bound the number of calls.
        for _ in 0..256 {
            if !changed {
                break;
            }
            let value = tree.current();
            let debug = format!("{value:?}");
            let input = encode(value);
            let results = checked_original(std::slice::from_ref(&input), case);
            changed = match first_difference(&input, &results[0], &rust) {
                Some(difference) => {
                    failure = (debug, input, difference);
                    tree.simplify()
                }
                None => tree.complicate(),
            };
        }

        let (value, input, difference) = failure;
        let hex = crate::oracle::hex(&input);
        let limit = if changed {
            "\nshrink limit reached"
        } else {
            ""
        };
        panic!("{context}, case {case}\nvalue {value}\ninput hex {hex}\n{difference}{limit}");
    }
}

fn first_difference(
    input: &[u8],
    (expected_eax, expected_memory): &(u32, Vec<u8>),
    rust: &impl Fn(&mut [u8]) -> u32,
) -> Option<String> {
    let mut memory = input.to_vec();
    let eax = rust(&mut memory);
    if eax != *expected_eax {
        return Some(format!(
            "EAX: original {expected_eax:#010x}, Rust {eax:#010x}"
        ));
    }
    memory
        .iter()
        .zip(expected_memory)
        .enumerate()
        .find(|(_, (actual, expected))| actual != expected)
        .map(|(offset, (actual, expected))| {
            format!("memory offset {offset:#x}: original {expected:#04x}, Rust {actual:#04x}")
        })
}

#[cfg(test)]
mod tests {
    use super::compare;
    use std::cell::RefCell;
    use std::panic::catch_unwind;

    #[test]
    fn batches_a_reproducible_series() {
        let run = || {
            let mut batches = RefCell::new(Vec::new());
            let transform = |memory: &mut [u8]| {
                memory.reverse();
                u32::from(memory[0]) << 24
            };
            // The synthetic original swaps bytes and returns the new first byte in EAX.
            compare(
                "synthetic",
                42,
                1024,
                0..=u16::MAX,
                |value| value.to_le_bytes().to_vec(),
                |inputs| {
                    batches.borrow_mut().push(inputs.to_vec());
                    inputs
                        .iter()
                        .cloned()
                        .map(|mut memory| (transform(&mut memory), memory))
                        .collect()
                },
                transform,
            );
            let batches = batches.get_mut();
            assert_eq!(batches.len(), 1);
            assert_eq!(batches[0].len(), 1024);
            batches.pop().unwrap()
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn shrinks_a_return_mismatch_with_fresh_singleton_calls() {
        let mut batches = RefCell::new(Vec::new());
        // Zero passes, so shrinking must backtrack from it and report the byte 1.
        let error = catch_unwind(std::panic::AssertUnwindSafe(|| {
            compare(
                "synthetic",
                42,
                16,
                0..=u8::MAX,
                |value| vec![value],
                |inputs| {
                    batches.borrow_mut().push(inputs.to_vec());
                    inputs
                        .iter()
                        .map(|input| (u32::from(input[0]) << 24, input.clone()))
                        .collect()
                },
                |_| 0,
            );
        }))
        .unwrap_err();
        let message = error.downcast_ref::<String>().unwrap();
        assert!(message.contains("synthetic, seed 42, case "));
        assert!(message.contains("\nvalue 1\ninput hex 01\n"));
        assert!(message.contains("EAX: original 0x01000000, Rust 0x00000000"));
        let batches = batches.get_mut();
        assert_eq!(batches[0].len(), 16);
        assert!(batches[1..].iter().all(|batch| batch.len() == 1));
        assert!(batches[1..].iter().any(|batch| batch[0] == [0]));
        assert!(batches[1..].iter().any(|batch| batch[0] == [1]));
    }

    #[test]
    #[should_panic(expected = "memory offset 0x1: original 0x01, Rust 0x00")]
    fn shrinks_a_memory_mismatch_even_when_eax_matches() {
        compare(
            "synthetic",
            42,
            16,
            0..=u8::MAX,
            |value| vec![0, value],
            |inputs| inputs.iter().map(|input| (7, input.clone())).collect(),
            |memory| {
                memory[1] = 0;
                7
            },
        );
    }

    #[test]
    #[should_panic(expected = "case 2: wrong memory length from the original")]
    fn validates_the_batch_before_comparing() {
        compare(
            "synthetic",
            42,
            2,
            0..=u8::MAX,
            |value| vec![value],
            |_| vec![(1, vec![0]), (0, vec![])],
            |_| panic!("invalid oracle batch must fail before running Rust"),
        );
    }
}
