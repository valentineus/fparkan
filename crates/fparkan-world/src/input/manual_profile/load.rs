//! In-place preparation of one World3D manual profile.

use std::{borrow::Cow, fmt};

use fparkan_binary::crt::text::CrtScanCursor;

use crate::input::manual_keyboard::{modifiers::ManualModifierLink, owner::ManualOwnerDevice};

use super::{
    joystick_scan_cdb0, keyboard_scan_c280, manual_command_d7b0, manual_device_class_c130,
    manual_option_d600,
};

mod dispatch;
mod modifier_table;
pub use dispatch::{
    dispatch_manual_rows_f100, ManualProfileDispatchContext, ManualProfileDispatchError,
};

const PROFILE_WORDS: usize = 0xc7a4 / 4;
const ROW_WORDS: usize = 0x88 / 4;
const DEVICES: [ManualOwnerDevice; 3] = [
    ManualOwnerDevice::Keyboard,
    ManualOwnerDevice::Mouse,
    ManualOwnerDevice::Joystick,
];
const TABLE_COUNTS: [usize; 3] = [0x24 / 4, 0x4428 / 4, 0x662c / 4];
const CAPACITY: [usize; 3] = [128, 64, 64];
const MOD_COUNT: usize = 0x8830 / 4;
const MOD_CODE: usize = 0x8834 / 4;
const MOD_STATE: usize = 0x8884 / 4;
const MOD_LINKS: usize = 0x88d4 / 4;
const MOD_LENGTH: usize = 0xc754 / 4;
const MOD_CAPACITY: usize = 20;
const LINK_CAPACITY: usize = 200;
const EXCLUDED_COUNT: usize = 0x58 / 4;
const EXCLUDED_FIRST: usize = 8 / 4;
const SCAN: usize = 0x5c / 4;

fn device_index(device: ManualOwnerDevice) -> usize {
    match device {
        ManualOwnerDevice::Keyboard => 0,
        ManualOwnerDevice::Mouse => 1,
        ManualOwnerDevice::Joystick => 2,
    }
}

fn row_at(device: usize, index: usize) -> usize {
    TABLE_COUNTS[device] + 1 + ROW_WORDS * index
}

#[derive(Debug, Eq, PartialEq)]
pub enum ManualProfileError {
    NameTooLong(usize),
    InputFieldTooLong { field: &'static str, bytes: usize },
    UninitializedRecord { remaining: usize },
    TableExhausted(ManualOwnerDevice),
    ModifierTableExhausted,
    ModifierLinksExhausted(u32),
    ExclusionsExhausted(ManualModifierLink),
}

impl fmt::Display for ManualProfileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "World3D.dll RVA 0xb4d0: {self:?}")
    }
}

impl std::error::Error for ManualProfileError {}

/// One physical profile. Each stored link is the byte offset of a row
/// inside this table. Moving the table leaves all of its links valid.
pub struct ManualProfileTable {
    words: Box<[u32; PROFILE_WORDS]>,
}

impl Default for ManualProfileTable {
    fn default() -> Self {
        Self {
            words: vec![0; PROFILE_WORDS]
                .into_boxed_slice()
                .try_into()
                .expect("fixed World3D profile size"),
        }
    }
}

impl ManualProfileTable {
    pub fn words(&self) -> &[u32] {
        self.words.as_slice()
    }

    pub(super) fn name_matches(&self, name: &[u8]) -> bool {
        let stored: [u8; 0x20] =
            std::array::from_fn(|index| self.words[index / 4].to_le_bytes()[index & 3]);
        stored
            .split(|&byte| byte == 0)
            .next()
            .is_some_and(|current| current.eq_ignore_ascii_case(name))
    }

    pub(super) fn owner_token(&self) -> u32 {
        self.words[0x20 / 4]
    }

    pub(super) fn set_owner_token(&mut self, token: u32) {
        self.words[0x20 / 4] = token;
    }

    pub(super) fn visit_pending(
        &mut self,
        device: ManualOwnerDevice,
        visit: &mut dyn FnMut(&mut u32),
    ) {
        let kind = device_index(device);
        let count = self.row_count(device);
        for index in 0..count {
            visit(&mut self.words[row_at(kind, index) + 0x80 / 4]);
        }
    }

    pub fn row_count(&self, device: ManualOwnerDevice) -> usize {
        self.words[TABLE_COUNTS[device_index(device)]] as usize
    }

    pub fn rows(&self, device: ManualOwnerDevice) -> impl Iterator<Item = &[u32; ROW_WORDS]> + '_ {
        let kind = device_index(device);
        let first = row_at(kind, 0);
        let end = row_at(kind, self.row_count(device));
        self.words[first..end]
            .chunks_exact(ROW_WORDS)
            .map(|row| row.try_into().expect("fixed World3D binding row size"))
    }

    /// A physical slot can be linked by a modifier even when outside the
    /// published prefix, as happens with JOY rows on a disabled device.
    pub fn physical_row(&self, link: ManualModifierLink) -> Option<&[u32; ROW_WORDS]> {
        let device = device_index(link.source);
        let index = link.physical_index as usize;
        if index >= CAPACITY[device] {
            return None;
        }
        let first = row_at(device, index);
        self.words[first..first + ROW_WORDS].try_into().ok()
    }

    pub fn physical_row_mut(&mut self, link: ManualModifierLink) -> Option<&mut [u32; ROW_WORDS]> {
        let device = device_index(link.source);
        let index = link.physical_index as usize;
        if index >= CAPACITY[device] {
            return None;
        }
        let first = row_at(device, index);
        (&mut self.words[first..first + ROW_WORDS]).try_into().ok()
    }

    /// World3D.dll RVA 0xb4d0, after opening a regular CRT text file.
    /// Success publishes the active prefixes and retains each unwritten slot.
    pub fn load_b4d0(
        &mut self,
        name: &[u8],
        file: &[u8],
        joystick_count: i32,
    ) -> Result<(), ManualProfileError> {
        let name = name.split(|&byte| byte == 0).next().unwrap_or_default();
        if name.len() >= 0x20 {
            return Err(ManualProfileError::NameTooLong(name.len()));
        }
        for (index, byte) in name.iter().copied().chain(std::iter::once(0)).enumerate() {
            let shift = (index & 3) * 8;
            let word = &mut self.words[index / 4];
            *word = (*word & !(0xff << shift)) | (u32::from(byte) << shift);
        }
        self.words[0x20 / 4] = 0;
        for count in TABLE_COUNTS {
            self.words[count] = 0;
        }
        self.words[MOD_COUNT] = 0;
        self.words[MOD_LENGTH..MOD_LENGTH + MOD_CAPACITY].fill(0);

        let file = crt_rt_bytes(file);
        let mut cursor = CrtScanCursor::new(&file);
        let mut fields = RecordFields::default();
        while let Ok(tag) = cursor.scan_word_1bc61() {
            let tag = checked_token(tag, "record type", 0x80)?;
            let device = if tag.eq_ignore_ascii_case(b"KEY") {
                Some(0)
            } else if tag.eq_ignore_ascii_case(b"MOUSE") {
                Some(1)
            } else if tag.eq_ignore_ascii_case(b"JOY") {
                Some(2)
            } else {
                None
            };
            if let Some(device) = device {
                fields.read(&mut cursor)?;
                cursor.skip_through_line_end();
                let record = fields
                    .complete()
                    .ok_or(ManualProfileError::UninitializedRecord {
                        remaining: cursor.remaining().len(),
                    })?;
                self.write_record(device, record, joystick_count)?;
            } else {
                cursor.skip_through_line_end();
            }
        }
        self.extend_modifiers(false)?;
        self.extend_modifiers(true)?;
        Ok(())
    }

    fn write_record(
        &mut self,
        device: usize,
        record: CompleteRecord<'_>,
        joystick_count: i32,
    ) -> Result<(), ManualProfileError> {
        let index = self.words[TABLE_COUNTS[device]] as usize;
        if index >= CAPACITY[device] {
            return Err(ManualProfileError::TableExhausted(DEVICES[device]));
        }
        let start = row_at(device, index);
        let modifier = required_modifier(record.modifier);
        self.words[start] = device as u32;
        self.words[start + 1] = modifier;
        self.register_modifier_c080(modifier, start)?;
        let scan = match device {
            0 => keyboard_scan_c280(record.scan),
            1 => mouse_scan(record.scan),
            _ => joystick_scan_cdb0(record.scan),
        };
        let active = match device {
            1 if matches!(scan, 0x1fe | 0x1ff) => 2,
            2 if (0x24e..=0x253).contains(&scan) => 2,
            _ => 0,
        };
        self.words[start + EXCLUDED_COUNT..start + ROW_WORDS].copy_from_slice(&[
            0,
            scan,
            record.edge,
            manual_device_class_c130(record.class),
            manual_command_d7b0(record.command),
            record.gain,
            record.ordinal,
            manual_option_d600(record.mode),
            record.baseline,
            record.duration,
            active,
            0,
        ]);
        if device != 2 || joystick_count > 0 {
            self.words[TABLE_COUNTS[device]] += 1;
        }
        Ok(())
    }

    /// World3D.dll RVA 0xc080, register a modifier and its physical row.
    fn register_modifier_c080(&mut self, code: u32, row: usize) -> Result<(), ManualProfileError> {
        if code == 0 {
            return Ok(());
        }
        let count = self.words[MOD_COUNT] as usize;
        if let Some(modifier) = self.words[MOD_CODE..MOD_CODE + count]
            .iter()
            .position(|&existing| existing == code)
        {
            return self.append_modifier_link(modifier, row);
        }
        if count >= MOD_CAPACITY {
            return Err(ManualProfileError::ModifierTableExhausted);
        }
        self.words[MOD_CODE + count] = code;
        self.words[MOD_STATE + count] = 0;
        self.append_modifier_link(count, row)?;
        self.words[MOD_COUNT] += 1;
        Ok(())
    }

    fn append_modifier_link(
        &mut self,
        modifier: usize,
        row: usize,
    ) -> Result<(), ManualProfileError> {
        let count = self.words[MOD_LENGTH + modifier] as usize;
        if count == LINK_CAPACITY {
            return Err(ManualProfileError::ModifierLinksExhausted(
                self.words[MOD_CODE + modifier],
            ));
        }
        self.words[MOD_LINKS + LINK_CAPACITY * modifier + count] = (row * 4) as u32;
        self.words[MOD_LENGTH + modifier] += 1;
        Ok(())
    }

    fn extend_modifiers(&mut self, reverse_links: bool) -> Result<(), ManualProfileError> {
        for modifier in 0..self.words[MOD_COUNT] as usize {
            let code = self.words[MOD_CODE + modifier];
            let links = MOD_LINKS + LINK_CAPACITY * modifier;
            let direct_count = self.words[MOD_LENGTH + modifier] as usize;
            for link in links..links + direct_count {
                let source = self.words[link] as usize / 4;
                let scan = self.words[source + SCAN];
                for (device, kind) in DEVICES.into_iter().enumerate() {
                    for index in 0..self.row_count(kind) {
                        let row = row_at(device, index);
                        if self.words[row + 1] != 0 || self.words[row + SCAN] != scan {
                            continue;
                        }
                        if reverse_links {
                            self.append_modifier_link(modifier, row)?;
                        } else {
                            let count = self.words[row + EXCLUDED_COUNT] as usize;
                            if count == EXCLUDED_COUNT - EXCLUDED_FIRST {
                                return Err(ManualProfileError::ExclusionsExhausted(
                                    ManualModifierLink {
                                        source: kind,
                                        physical_index: index as u32,
                                    },
                                ));
                            }
                            self.words[row + EXCLUDED_FIRST + count] = code;
                            self.words[row + EXCLUDED_COUNT] += 1;
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

fn crt_rt_bytes(file: &[u8]) -> Cow<'_, [u8]> {
    let file = file.split(|&byte| byte == 0x1a).next().unwrap_or_default();
    if !file.windows(2).any(|pair| pair == b"\r\n") {
        return Cow::Borrowed(file);
    }
    Cow::Owned(
        file.iter()
            .enumerate()
            .filter_map(|(index, &byte)| {
                (byte != b'\r' || file.get(index + 1) != Some(&b'\n')).then_some(byte)
            })
            .collect(),
    )
}

fn checked_token<'a>(
    word: &'a [u8],
    field: &'static str,
    capacity: usize,
) -> Result<&'a [u8], ManualProfileError> {
    if word.len() >= capacity {
        return Err(ManualProfileError::InputFieldTooLong {
            field,
            bytes: word.len(),
        });
    }
    Ok(word.split(|&byte| byte == 0).next().unwrap_or_default())
}

fn mouse_scan(word: &[u8]) -> u32 {
    [
        (b"SCAN_NULL".as_slice(), 0),
        (b"SCAN_MOUSE_X", 0x1fe),
        (b"SCAN_MOUSE_Y", 0x1ff),
        (b"SCAN_LMOUSE", 0x200),
        (b"SCAN_RMOUSE", 0x201),
        (b"SCAN_MMOUSE", 0x202),
    ]
    .into_iter()
    .find_map(|(name, scan)| word.eq_ignore_ascii_case(name).then_some(scan))
    .unwrap_or(u32::MAX)
}

fn required_modifier(word: &[u8]) -> u32 {
    let keyboard = keyboard_scan_c280(word);
    if keyboard != u32::MAX {
        return keyboard;
    }
    let mouse = mouse_scan(word);
    if mouse != u32::MAX {
        return mouse;
    }
    joystick_scan_cdb0(word)
}

#[derive(Default)]
struct RecordFields<'a> {
    modifier: Option<&'a [u8]>,
    scan: Option<&'a [u8]>,
    edge: Option<u32>,
    class: Option<&'a [u8]>,
    command: Option<&'a [u8]>,
    gain: Option<u32>,
    ordinal: Option<u32>,
    mode: Option<&'a [u8]>,
    baseline: Option<u32>,
    duration: Option<u32>,
}

struct CompleteRecord<'a> {
    modifier: &'a [u8],
    scan: &'a [u8],
    edge: u32,
    class: &'a [u8],
    command: &'a [u8],
    gain: u32,
    ordinal: u32,
    mode: &'a [u8],
    baseline: u32,
    duration: u32,
}

impl<'a> RecordFields<'a> {
    fn read(&mut self, cursor: &mut CrtScanCursor<'a>) -> Result<(), ManualProfileError> {
        // The loader ignores fscanf's conversion count. A failed conversion
        // ends the formatted read and leaves the previous fields available.
        macro_rules! field {
            ($target:ident, $scan:ident $(, $capacity:expr)?) => {
                match cursor.$scan() {
                    Ok(value) => {
                        $(let value = checked_token(value, stringify!($target), $capacity)?;)?
                        self.$target = Some(value);
                    }
                    Err(_) => return Ok(()),
                }
            };
        }
        field!(modifier, scan_word_1bc61, 0x28);
        field!(scan, scan_word_1bc61, 0x20);
        field!(edge, scan_decimal_word_1bc61);
        field!(class, scan_word_1bc61, 0x20);
        field!(command, scan_word_1bc61, 0x20);
        field!(gain, scan_float_word_1bc61);
        field!(ordinal, scan_decimal_word_1bc61);
        field!(mode, scan_word_1bc61, 0x20);
        field!(baseline, scan_float_word_1bc61);
        field!(duration, scan_decimal_word_1bc61);
        Ok(())
    }

    fn complete(&self) -> Option<CompleteRecord<'a>> {
        Some(CompleteRecord {
            modifier: self.modifier?,
            scan: self.scan?,
            edge: self.edge?,
            class: self.class?,
            command: self.command?,
            gain: self.gain?,
            ordinal: self.ordinal?,
            mode: self.mode?,
            baseline: self.baseline?,
            duration: self.duration?,
        })
    }
}

#[cfg(test)]
mod tests;
