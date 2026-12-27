//! Control.dll +0x1f4e0, the secondary collision interface query.

/// Query the primary interface from the secondary interface address.
/// The output is written only for identifiers 0 and 0x28.
///
/// # Errors
/// Propagates an inaccessible output pointer when the query succeeds.
pub fn query_collision_1f4e0<E>(
    secondary: u32,
    iid: u32,
    write_output: impl FnOnce(u32) -> Result<(), E>,
) -> Result<u32, E> {
    match iid {
        0 | 0x28 => {
            write_output(secondary.wrapping_sub(4))?;
            Ok(1)
        }
        _ => Ok(0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_is_written_only_for_supported_ids() {
        let mut output = 0x1234;
        for iid in [0, 0x28] {
            assert_eq!(
                query_collision_1f4e0(0x1004, iid, |value| {
                    output = value;
                    Ok::<_, ()>(())
                }),
                Ok(1)
            );
            assert_eq!(output, 0x1000);
        }
        assert_eq!(query_collision_1f4e0(0, u32::MAX, |_| Err(())), Ok(0));
        assert_eq!(query_collision_1f4e0(4, 0, |_| Err(())), Err(()));
    }
}
