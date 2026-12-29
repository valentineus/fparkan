//! Component selection for World3D.dll object loading.

/// A failure before the component loader is called by +0x7a50.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComponentSelectionError {
    /// The class is outside the jump table or selects its invalid-class branch.
    InvalidClass { class: u32 },
    /// No registered component has the requested component number.
    MissingComponent {
        class: u32,
        component: u32,
        rva: u32,
    },
    /// The supplied table cannot represent a native read.
    UnmappedRow { index: u32, rva: u32 },
}

impl ComponentSelectionError {
    /// RVA of the native error call or unmapped read for this failure.
    pub fn rva(self) -> u32 {
        match self {
            Self::InvalidClass { .. } => 0x7c6b,
            Self::MissingComponent { rva, .. } | Self::UnmappedRow { rva, .. } => rva,
        }
    }
}

/// World3D.dll RVA 0x7a50. Select the first registered component for a class.
///
/// The four words in each row are the component number, module, reserved word
/// and loader address. `count` is the raw signed count at +0x795284. A negative
/// count skips the scan but reaches the call through row zero in the original.
/// This function only selects the row. Loading and querying interface 6 remain
/// the caller's synchronous operations.
pub fn select_component_7a50(
    class: u32,
    rows: &[[u32; 4]],
    count: u32,
) -> Result<&[u32; 4], ComponentSelectionError> {
    use ComponentSelectionError as Error;

    // The jump table at +0x7c7c has eleven entries. Several classes share
    // their component scan. The other two entries report an invalid class.
    let (component, read_rva, missing_rva) = match class {
        1 => (0, 0x7a82, 0x7a9e),
        2 | 9 => (3, 0x7b41, 0x7bb7),
        3 => (1, 0x7aef, 0x7bb7),
        4 => (3, 0x7ac4, 0x7c2d),
        5 => (2, 0x7b1a, 0x7c2d),
        7 => (5, 0x7c15, 0x7c2d),
        10 => (4, 0x7b61, 0x7b7d),
        11 => (7, 0x7b9f, 0x7bb7),
        _ => return Err(Error::InvalidClass { class }),
    };

    if (count as i32) < 0 {
        return rows.first().ok_or(Error::UnmappedRow {
            index: 0,
            rva: 0x7bdc,
        });
    }
    for index in 0..count {
        let row = rows.get(index as usize).ok_or(Error::UnmappedRow {
            index,
            rva: read_rva,
        })?;
        if row[0] == component {
            return Ok(row);
        }
    }
    Err(Error::MissingComponent {
        class,
        component,
        rva: missing_rva,
    })
}

#[cfg(test)]
mod tests {
    use super::{select_component_7a50, ComponentSelectionError as Error};

    #[test]
    fn classes_follow_the_native_jump_table() {
        let rows: Vec<_> = (0..8).map(|number| [number, 0, 0, number + 10]).collect();
        for (class, component) in [
            (1, 0),
            (2, 3),
            (3, 1),
            (4, 3),
            (5, 2),
            (7, 5),
            (9, 3),
            (10, 4),
            (11, 7),
        ] {
            assert_eq!(select_component_7a50(class, &rows, 8), Ok(&rows[component]));
        }
        for class in [0, 6, 8, 12, u32::MAX] {
            assert_eq!(
                select_component_7a50(class, &rows, 8),
                Err(Error::InvalidClass { class })
            );
        }
    }

    #[test]
    fn scan_order_and_signed_count_match_the_native_branches() {
        let rows = [[1, 10, 20, 30], [1, 11, 21, 31], [3, 12, 22, 32]];
        assert_eq!(select_component_7a50(3, &rows, 3), Ok(&rows[0]));
        assert_eq!(select_component_7a50(2, &rows, 3), Ok(&rows[2]));
        assert_eq!(
            select_component_7a50(2, &rows, 2),
            Err(Error::MissingComponent {
                class: 2,
                component: 3,
                rva: 0x7bb7,
            })
        );
        assert_eq!(
            select_component_7a50(3, &rows, 0),
            Err(Error::MissingComponent {
                class: 3,
                component: 1,
                rva: 0x7bb7,
            })
        );
        assert_eq!(select_component_7a50(2, &rows, u32::MAX), Ok(&rows[0]));
        assert_eq!(
            select_component_7a50(2, &[], u32::MAX),
            Err(Error::UnmappedRow {
                index: 0,
                rva: 0x7bdc
            })
        );
        assert_eq!(
            select_component_7a50(11, &rows, 4),
            Err(Error::UnmappedRow {
                index: 3,
                rva: 0x7b9f
            })
        );
    }

    #[test]
    fn missing_component_reports_the_native_error_call() {
        for (class, component, rva) in [
            (1, 0, 0x7a9e),
            (2, 3, 0x7bb7),
            (3, 1, 0x7bb7),
            (4, 3, 0x7c2d),
            (5, 2, 0x7c2d),
            (7, 5, 0x7c2d),
            (9, 3, 0x7bb7),
            (10, 4, 0x7b7d),
            (11, 7, 0x7bb7),
        ] {
            let error = select_component_7a50(class, &[], 0).unwrap_err();
            assert_eq!(
                error,
                Error::MissingComponent {
                    class,
                    component,
                    rva
                }
            );
            assert_eq!(error.rva(), rva);
        }
        assert_eq!(select_component_7a50(0, &[], 0).unwrap_err().rva(), 0x7c6b);
    }
}
