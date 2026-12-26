use super::{evaluate, unhex};

const OBSERVED_BYTES: usize = 88;

#[test]
#[ignore = "requires FPARKAN_CONTROL_BODY_DISPLACEMENT_LIVE_REPLAY from a local CDB capture"]
fn body_displacement_replays_observed_matrix_and_velocity() {
    let path = std::env::var_os("FPARKAN_CONTROL_BODY_DISPLACEMENT_LIVE_REPLAY")
        .expect("path to the body displacement replay");
    let content = std::fs::read_to_string(path).unwrap();
    let mut rows = 0;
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
        let actual = evaluate(&request);
        assert_eq!(&actual[..OBSERVED_BYTES], &observed, "{label}");
        rows += 1;
    }
    assert_ne!(rows, 0, "empty displacement replay");
}
