use super::{BodyProfileBinding, BodyProfileWords};
use std::process::Command;

const OWNER_BYTES: usize = 0x1c0;
const FRAME_BYTES: usize = OWNER_BYTES + 8;
const RESPONSE_BYTES: usize = FRAME_BYTES * 2;

fn pointer(token: u8) -> Option<BodyProfileWords> {
    match token {
        0 => None,
        1 => Some(BodyProfileWords::Original),
        2 => Some(BodyProfileWords::Current),
        _ => panic!("invalid pointer token {token}"),
    }
}

fn token(pointer: Option<BodyProfileWords>) -> u32 {
    match pointer {
        None => 0,
        Some(BodyProfileWords::Original) => 1,
        Some(BodyProfileWords::Current) => 2,
    }
}

fn requests() -> Vec<Vec<u8>> {
    let mut result = Vec::new();
    for a in 0..3 {
        for b in 0..3 {
            for c in 0..3 {
                for d in 0..3 {
                    result.push(vec![a, b, c, d]);
                }
            }
        }
    }
    result
}

fn model(request: &[u8]) -> Vec<u8> {
    let mut binding = BodyProfileBinding::default();
    let mut owner = [0u8; OWNER_BYTES];
    for (i, byte) in owner.iter_mut().enumerate() {
        *byte = (i * 73 + 0xa5) as u8;
    }
    let mut output = Vec::with_capacity(RESPONSE_BYTES);
    for pair in request.chunks_exact(2) {
        binding.bind_143e0(pointer(pair[0]), pointer(pair[1]));
        owner[0x1ac..0x1b0].copy_from_slice(&token(binding.base).to_le_bytes());
        owner[0x1b0..0x1b4].copy_from_slice(&token(binding.active).to_le_bytes());
        // The two volatile registers retain their incoming argument values.
        output.extend_from_slice(&u32::from(pair[0]).to_le_bytes());
        output.extend_from_slice(&u32::from(pair[1]).to_le_bytes());
        output.extend_from_slice(&owner);
    }
    output
}

#[test]
fn profile_binding_preserves_independent_null_and_aliased_arguments() {
    for request in requests() {
        let frames = model(&request);
        for (step, frame) in frames.chunks_exact(FRAME_BYTES).enumerate() {
            let pair = &request[step * 2..step * 2 + 2];
            assert_eq!(
                &frame[8 + 0x1ac..8 + 0x1b0],
                &u32::from(pair[0]).to_le_bytes()
            );
            assert_eq!(
                &frame[8 + 0x1b0..8 + 0x1b4],
                &u32::from(pair[1]).to_le_bytes()
            );
        }
    }
}

#[test]
#[ignore = "requires the SHA-checked GOG Control.dll and x86 control_profile_binding.exe"]
fn profile_binding_matches_control_143e0() {
    let inputs: Vec<_> = requests()
        .into_iter()
        .map(|mut request| {
            request.resize(4 + RESPONSE_BYTES, 0);
            request
        })
        .collect();
    let mut command = Command::new(
        std::env::var_os("FPARKAN_CONTROL_PROFILE_BINDING_ORACLE").expect("x86 profile oracle"),
    );
    command.arg(std::env::var_os("FPARKAN_CONTROL_DLL").expect("Control.dll"));
    let results = crate::oracle::standalone_results(command, 4, RESPONSE_BYTES, &inputs);
    for (input, (_, actual)) in inputs.iter().zip(results) {
        let request = &input[..4];
        assert_eq!(&actual[4..], model(request), "pointer tokens {request:?}");
    }
}
