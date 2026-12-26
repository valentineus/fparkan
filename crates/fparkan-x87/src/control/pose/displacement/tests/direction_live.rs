use super::{direction::evaluate_direction, unhex};

const OBSERVED_BYTES: usize = 36;

#[test]
#[ignore = "requires FPARKAN_CONTROL_BODY_DIRECTION_LIVE_REPLAY from a local CDB capture"]
fn body_direction_matches_the_live_velocity_and_direction() {
    let path = std::env::var_os("FPARKAN_CONTROL_BODY_DIRECTION_LIVE_REPLAY")
        .expect("path to the body direction replay");
    let content = std::fs::read_to_string(path).unwrap();
    let mut count = 0;
    for line in content
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
    {
        let mut columns = line.split('\t');
        let label = columns.next().unwrap();
        let request = unhex(columns.next().unwrap());
        let observed = unhex(columns.next().unwrap());
        assert!(columns.next().is_none(), "{label}: unexpected extra column");
        assert_eq!(observed.len(), OBSERVED_BYTES, "{label}");
        let actual = evaluate_direction(&request);
        assert_eq!(&actual[..OBSERVED_BYTES], &observed, "{label}");
        count += 1;
    }
    assert_ne!(count, 0, "empty body direction replay");
}
