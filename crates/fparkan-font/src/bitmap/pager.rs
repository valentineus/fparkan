use super::{BitmapFont, WINDOWS_1251};

// iron3d.dll RVA 0x92d20.
enum Token<'a> {
    Newline,
    Spaces(&'a [u8]),
    Text(&'a [u8]),
}

fn token(input: &[u8]) -> (Token<'_>, usize) {
    if input[0] == b'\n' {
        return (Token::Newline, 1);
    }
    if input.starts_with(b"<<") {
        let content = &input[2..];
        if let Some(end) = content.windows(2).position(|pair| pair == b">>") {
            return (Token::Text(&content[..end]), end + 4);
        }
        return (Token::Text(content), input.len());
    }
    if input[0] == b' ' {
        let end = input
            .iter()
            .position(|&byte| byte != b' ')
            .unwrap_or(input.len());
        return (Token::Spaces(&input[..end]), end);
    }
    let mut end = 1;
    while end < input.len() && input[end] != b' ' && !input[end..].starts_with(b"<<") {
        end += 1;
    }
    (Token::Text(&input[..end]), end)
}

// iron3d.dll RVA 0x933b0. The float at RVA 0xe6728 is 0x3f7ae148.
fn scaled_width(logical_width: i32, display_scale: f32) -> i32 {
    let factor = f32::from_bits(0x3f7a_e148);
    let scaled = f64::from(display_scale) * f64::from(factor) * f64::from(logical_width);
    // FISTP stores a signed 64-bit integer. Its low word is used by the caller.
    if !scaled.is_finite()
        || scaled >= 9_223_372_036_854_775_808.0
        || scaled < -9_223_372_036_854_775_808.0
    {
        return 0;
    }
    (scaled.round_ties_even() as i64) as i32
}

pub(super) fn wrap_at_scale(
    font: &BitmapFont,
    text: &str,
    logical_width: i32,
    display_scale: f32,
) -> Result<Option<Vec<String>>, String> {
    if logical_width < 9 || text.is_empty() {
        return Ok(None);
    }
    wrap(font, text, scaled_width(logical_width, display_scale)).map(Some)
}

fn wrap(font: &BitmapFont, text: &str, max_width: i32) -> Result<Vec<String>, String> {
    let (bytes, _, unmappable) = WINDOWS_1251.encode(text);
    if unmappable {
        return Err("game text contains characters outside CP1251".into());
    }
    let mut rows = Vec::new();
    let mut cursor = 0;
    while cursor < bytes.len() {
        let row_start = cursor;
        let mut row = Vec::new();
        let mut width = 0_i32;
        while cursor < bytes.len() {
            let (kind, consumed) = token(&bytes[cursor..]);
            let part = match kind {
                Token::Newline => {
                    cursor += consumed;
                    break;
                }
                Token::Spaces(_) if row.is_empty() => {
                    cursor += consumed;
                    continue;
                }
                Token::Spaces(part) | Token::Text(part) => part,
            };
            let count = i32::try_from(part.len()).map_err(|_| "game text is too wide")?;
            let next_width = width.wrapping_add(font.font.measure(part, count));
            if next_width > max_width {
                // The native loop retries this token on the next row. A token that
                // cannot fit on an empty row never advances that loop.
                if cursor == row_start {
                    return Err(
                        "iron3d.dll+0x933b0 retries an overwide token without advancing".into(),
                    );
                }
                break;
            }
            row.extend_from_slice(part);
            width = next_width;
            cursor += consumed;
        }
        let (decoded, _) = WINDOWS_1251.decode_without_bom_handling(&row);
        rows.push(decoded.into_owned());
    }
    Ok(rows)
}

#[cfg(test)]
mod tests;
