//! Terrain.dll's CSettings constructor and shade.cfg reader.

use crate::settings::{self, Descriptor, Settings};
use fparkan_binary::crt::text::CrtScanCursor;
use fparkan_x87::crt::dosmaperr;
use std::io::{BufReader, Read};

/// Terrain.dll's CRT error cells.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ErrorCells {
    pub errno: u32,
    pub doserrno: u32,
}

impl ErrorCells {
    fn set(&mut self, error: u32) {
        dosmaperr(error, 0x1007_13a8, &mut self.errno, &mut self.doserrno);
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Diagnostic {
    UnknownParameter,
    InvalidValue(usize),
}

/// Terrain.dll 0x38450. The caller supplies the CRT file operations and
/// diagnostic sink. The file name is relative to the process directory.
pub fn load_38450<R: Read>(
    self_va: u32,
    settings: &mut Settings,
    errors: &mut ErrorCells,
    open: impl FnOnce(&[u8], &[u8]) -> Result<R, u32>,
    close: impl FnOnce(R) -> Option<u32>,
    mut diagnostic: impl FnMut(Diagnostic),
) -> u32 {
    settings.vtable = 0x1006_56f0;
    settings::defaults(settings);
    let file = match open(b"shade.cfg", b"rt") {
        Ok(file) => file,
        Err(error) => {
            errors.set(error);
            return self_va;
        }
    };
    let mut descriptors = [Descriptor {
        name: [0; 20],
        kind: 0,
        low: 0,
        high: 0,
        flags: 0,
    }; 36];
    settings::init_descriptors(&mut descriptors);
    let mut reader = TextReader::new(file);
    let mut line = [0u8; 200];
    while reader.gets(&mut line, errors) {
        let mut value = 1;
        while line[value - 1] != b'=' && value != 100 {
            value += 1;
        }
        line[value - 1] = 0;
        let key_end = line
            .iter()
            .position(|&byte| byte == 0)
            .unwrap_or(line.len());
        let mut found = false;
        for (index, descriptor) in descriptors.iter().enumerate() {
            let end = descriptor
                .name
                .iter()
                .position(|&byte| byte == 0)
                .unwrap_or(20);
            if line[..key_end] != descriptor.name[..end] {
                continue;
            }
            found = true;
            match descriptor.kind {
                0 | 1 => {
                    let end = line[value..]
                        .iter()
                        .position(|&byte| byte == 0)
                        .map_or(line.len(), |offset| value + offset);
                    let mut scan = CrtScanCursor::new(&line[value..end]);
                    let result = if descriptor.kind == 0 {
                        scan.scan_float_word_1bc61()
                    } else {
                        scan.scan_decimal_word_1bc61()
                    };
                    match result {
                        Ok(word) => settings.values[index] = word,
                        Err(_) => diagnostic(Diagnostic::InvalidValue(index)),
                    }
                }
                2 => settings.values[index] = u32::from(line[value] == b'T'),
                _ => unreachable!("Terrain.dll 0x38450: invalid descriptor kind"),
            }
        }
        if !found {
            diagnostic(Diagnostic::UnknownParameter);
        }
    }
    if let Some(error) = close(reader.into_inner()) {
        errors.set(error);
    }
    self_va
}

/// Terrain.dll 0x383d0. The tail call always uses the module's settings object.
pub fn initialize_383d0<R: Read>(
    settings: &mut Settings,
    errors: &mut ErrorCells,
    open: impl FnOnce(&[u8], &[u8]) -> Result<R, u32>,
    close: impl FnOnce(R) -> Option<u32>,
    diagnostic: impl FnMut(Diagnostic),
) -> u32 {
    load_38450(0x1007_2c30, settings, errors, open, close, diagnostic)
}

/// The CRT's text-mode fgets, including CRLF and Ctrl-Z handling.
struct TextReader<R: Read> {
    file: BufReader<R>,
    pending: Option<u8>,
    ended: bool,
}

impl<R: Read> TextReader<R> {
    fn new(file: R) -> Self {
        Self {
            file: BufReader::new(file),
            pending: None,
            ended: false,
        }
    }

    fn raw(&mut self, errors: &mut ErrorCells) -> Option<u8> {
        if let Some(byte) = self.pending.take() {
            return Some(byte);
        }
        let mut byte = [0];
        match self.file.read(&mut byte) {
            Ok(0) => None,
            Ok(_) => Some(byte[0]),
            Err(error) => {
                if let Some(code) = error.raw_os_error() {
                    errors.set(code as u32);
                }
                None
            }
        }
    }

    fn gets(&mut self, line: &mut [u8; 200], errors: &mut ErrorCells) -> bool {
        if self.ended {
            return false;
        }
        let mut len = 0;
        while len != 199 {
            let Some(mut byte) = self.raw(errors) else {
                self.ended = true;
                break;
            };
            if byte == 0x1a {
                self.ended = true;
                break;
            }
            if byte == b'\r' {
                match self.raw(errors) {
                    Some(b'\n') => byte = b'\n',
                    Some(next) => self.pending = Some(next),
                    None => self.ended = true,
                }
            }
            line[len] = byte;
            len += 1;
            if byte == b'\n' || self.ended {
                break;
            }
        }
        if len != 0 {
            line[len] = 0;
        }
        len != 0
    }

    fn into_inner(self) -> R {
        self.file.into_inner()
    }
}

#[cfg(test)]
mod tests;
