#![allow(unsafe_code)]
//! The SetPaths inputs of iron3d.dll 0x5f7e0.

const VALUE_BYTES: usize = 0xff;
const DIRECTORY: u32 = 0x10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Value {
    Path,
    SrcPath,
}

impl Value {
    fn name(self) -> &'static [u8] {
        match self {
            Self::Path => b"Path\0",
            Self::SrcPath => b"SrcPath\0",
        }
    }
}

trait PathSource {
    type Key: Copy;

    fn open(&mut self) -> Option<Self::Key>;
    fn query(
        &mut self,
        key: Self::Key,
        value: Value,
        data: &mut [u8; VALUE_BYTES],
        size: &mut u32,
    ) -> u32;
    fn attributes(&mut self, nul_terminated_path: &[u8]) -> u32;
    fn close(&mut self, key: Self::Key);
}

// iron3d 0x5f850..0x5f92c. Query both values even if the first fails.
fn paths_from_source(source: &mut impl PathSource) -> Result<Vec<Vec<u8>>, String> {
    let Some(key) = source.open() else {
        // This branch supplies no paths. Its separate FORCE_CD_SOUND profile
        // read belongs to IGame+0xc8 and does not supply a SetPaths entry.
        return Ok(Vec::new());
    };
    let mut paths = Vec::new();
    let mut error = None;
    for value in [Value::Path, Value::SrcPath] {
        let mut data = [0; VALUE_BYTES];
        let mut size = VALUE_BYTES as u32;
        if source.query(key, value, &mut data, &mut size) != 0 {
            continue;
        }
        let end = data
            .get(..size as usize)
            .and_then(|bytes| bytes.iter().position(|&byte| byte == 0));
        let Some(end) = end else {
            // The original passes the buffer to an unbounded C-string read.
            // Bytes beyond the returned data are not established by the API.
            error.get_or_insert_with(|| format!("iron3d.dll RVA 0x5f890/0x5f8c3: {:?} has no terminator in the returned {size} bytes", value));
            continue;
        };
        if source.attributes(&data[..=end]) == DIRECTORY && end != 0 {
            paths.push(data[..end].to_vec());
        }
    }
    source.close(key);
    match error {
        Some(error) => Err(error),
        None => Ok(paths),
    }
}

#[cfg(windows)]
mod native {
    use super::{PathSource, Value, VALUE_BYTES};
    use windows_sys::Win32::Storage::FileSystem::GetFileAttributesA;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExA, RegQueryValueExA, HKEY, HKEY_LOCAL_MACHINE, KEY_READ,
        KEY_WOW64_32KEY,
    };

    pub(super) struct Registry;

    impl PathSource for Registry {
        type Key = HKEY;

        fn open(&mut self) -> Option<HKEY> {
            const KEY: &[u8] =
                b"SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths\\Iron_3d.exe\0";
            // The original is 32-bit. Match its registry view in a 64-bit build.
            let access = KEY_READ
                | if cfg!(target_pointer_width = "64") {
                    KEY_WOW64_32KEY
                } else {
                    0
                };
            let mut key: HKEY = std::ptr::null_mut();
            // SAFETY: KEY is NUL-terminated and key is a writable HKEY.
            let status =
                unsafe { RegOpenKeyExA(HKEY_LOCAL_MACHINE, KEY.as_ptr(), 0, access, &mut key) };
            (status == 0).then_some(key)
        }

        fn query(
            &mut self,
            key: HKEY,
            value: Value,
            data: &mut [u8; VALUE_BYTES],
            size: &mut u32,
        ) -> u32 {
            let mut kind = 0;
            // SAFETY: key is open, the name is NUL-terminated, and size is
            // initialized to the capacity of data. The caller ignores kind.
            unsafe {
                RegQueryValueExA(
                    key,
                    value.name().as_ptr(),
                    std::ptr::null(),
                    &mut kind,
                    data.as_mut_ptr(),
                    size,
                )
            }
        }

        fn attributes(&mut self, path: &[u8]) -> u32 {
            assert_eq!(path.last(), Some(&0));
            // SAFETY: the slice contains a NUL-terminated ANSI string.
            unsafe { GetFileAttributesA(path.as_ptr()) }
        }

        fn close(&mut self, key: HKEY) {
            // SAFETY: this is the key returned by open, closed once.
            unsafe {
                RegCloseKey(key);
            }
        }
    }
}

/// Reads only the two App Paths values used for iron3d 0x5f7e0 SetPaths.
/// The separate IGame+0xc8 profile field is outside this boundary.
pub fn iron3d_resource_paths_5f7e0() -> Result<Vec<Vec<u8>>, String> {
    #[cfg(windows)]
    {
        paths_from_source(&mut native::Registry)
    }
    #[cfg(not(windows))]
    {
        Err("iron3d.dll RVA 0x5f7e0: Windows registry is unavailable".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    #[derive(Debug, PartialEq, Eq)]
    enum Call {
        Open,
        Query(Value, u32),
        Attributes(Vec<u8>),
        Close,
    }

    struct Fake {
        opens: bool,
        queries: VecDeque<(Value, u32, Vec<u8>)>,
        attrs: VecDeque<u32>,
        calls: Vec<Call>,
    }

    impl PathSource for Fake {
        type Key = u32;

        fn open(&mut self) -> Option<u32> {
            self.calls.push(Call::Open);
            self.opens.then_some(7)
        }

        fn query(
            &mut self,
            key: u32,
            value: Value,
            data: &mut [u8; VALUE_BYTES],
            size: &mut u32,
        ) -> u32 {
            assert_eq!(key, 7);
            self.calls.push(Call::Query(value, *size));
            let (expected, status, bytes) = self.queries.pop_front().unwrap();
            assert_eq!(value, expected);
            data[..bytes.len()].copy_from_slice(&bytes);
            *size = bytes.len() as u32;
            status
        }

        fn attributes(&mut self, path: &[u8]) -> u32 {
            self.calls.push(Call::Attributes(path.to_vec()));
            self.attrs.pop_front().unwrap()
        }

        fn close(&mut self, key: u32) {
            assert_eq!(key, 7);
            self.calls.push(Call::Close);
        }
    }

    #[test]
    fn preserves_order_and_requires_exact_directory_attributes() {
        let mut fake = Fake {
            opens: true,
            queries: [
                (Value::Path, 0, b"C:\\game\0".to_vec()),
                (Value::SrcPath, 0, b"D:\\src\0".to_vec()),
            ]
            .into(),
            attrs: [0x30, DIRECTORY].into(),
            calls: Vec::new(),
        };
        assert_eq!(paths_from_source(&mut fake).unwrap(), [b"D:\\src".to_vec()]);
        assert_eq!(
            fake.calls,
            [
                Call::Open,
                Call::Query(Value::Path, 255),
                Call::Attributes(b"C:\\game\0".to_vec()),
                Call::Query(Value::SrcPath, 255),
                Call::Attributes(b"D:\\src\0".to_vec()),
                Call::Close
            ]
        );
    }

    #[test]
    fn open_and_query_failures_do_not_query_attributes() {
        let mut fake = Fake {
            opens: false,
            queries: VecDeque::new(),
            attrs: VecDeque::new(),
            calls: Vec::new(),
        };
        assert!(paths_from_source(&mut fake).unwrap().is_empty());
        assert_eq!(fake.calls, [Call::Open]);
        fake.opens = true;
        fake.calls.clear();
        fake.queries = [(Value::Path, 2, vec![]), (Value::SrcPath, 234, vec![1, 2])].into();
        assert!(paths_from_source(&mut fake).unwrap().is_empty());
        assert_eq!(
            fake.calls,
            [
                Call::Open,
                Call::Query(Value::Path, 255),
                Call::Query(Value::SrcPath, 255),
                Call::Close
            ]
        );
    }

    #[test]
    fn duplicate_paths_are_kept_and_empty_paths_are_still_checked() {
        let mut fake = Fake {
            opens: true,
            queries: [
                (Value::Path, 0, b"same\0".to_vec()),
                (Value::SrcPath, 0, b"same\0".to_vec()),
            ]
            .into(),
            attrs: [DIRECTORY, DIRECTORY].into(),
            calls: Vec::new(),
        };
        assert_eq!(
            paths_from_source(&mut fake).unwrap(),
            [b"same".to_vec(), b"same".to_vec()]
        );
        fake.queries = [(Value::Path, 0, vec![0]), (Value::SrcPath, 1, vec![])].into();
        fake.attrs = [u32::MAX].into();
        assert!(paths_from_source(&mut fake).unwrap().is_empty());
        assert!(fake.calls.contains(&Call::Attributes(vec![0])));
    }

    #[test]
    fn unterminated_success_is_reported_after_closing_key() {
        let mut fake = Fake {
            opens: true,
            queries: [
                (Value::Path, 0, vec![b'x'; 255]),
                (Value::SrcPath, 2, vec![]),
            ]
            .into(),
            attrs: VecDeque::new(),
            calls: Vec::new(),
        };
        assert!(paths_from_source(&mut fake)
            .unwrap_err()
            .contains("no terminator"));
        assert_eq!(
            fake.calls,
            [
                Call::Open,
                Call::Query(Value::Path, 255),
                Call::Query(Value::SrcPath, 255),
                Call::Close
            ]
        );
    }
}
