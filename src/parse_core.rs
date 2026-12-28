use log::debug;
use std::cmp::min;
use std::error::Error;
use std::fmt::{Display, Formatter};

#[derive(Debug)]
pub enum ParserError {
    Incomplete,
    Invalid,
}

impl Display for ParserError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self)
    }
}

impl Error for ParserError {}

#[inline(always)]
pub fn ch_next(text: &str) -> Option<(char, &'_ str)> {
    let len = text.len();
    if len == 0 {
        return None;
    }
    let mut idx = 0;
    for i in 1..=min(4, len) {
        if text.is_char_boundary(i) {
            idx = i;
            break;
        }
    }

    let (first, rest) = text.split_at(idx);
    let first = from_utf8(first.as_bytes());

    Some((first, rest))
}

/// Decode the UTF-8 bytes for a single character.
///
/// # Panics
///
/// Panics if `code_units` is empty, longer than four bytes, invalid UTF-8,
/// or encodes more than one character.
#[inline]
fn from_utf8(code_units: &[u8]) -> char {
    debug_assert!((1..=4).contains(&code_units.len()));

    let b0 = code_units[0];
    let code_point = match code_units.len() {
        1 => {
            debug_assert!(b0 <= 0b0111_1111, "invalid UTF-8 code units");
            b0 as u32
        }
        2 => {
            let b1 = code_units[1];
            debug_assert!(
                (0b1100_0010..=0b1101_1111).contains(&b0),
                "invalid UTF-8 code units"
            );
            debug_assert!(b1 & 0b1100_0000 == 0b1000_0000, "invalid UTF-8 code units");
            (((b0 & 0b0001_1111) as u32) << 6) | (b1 & 0b0011_1111) as u32
        }
        3 => {
            let b1 = code_units[1];
            let b2 = code_units[2];
            debug_assert!(
                (0b1110_0000..=0b1110_1111).contains(&b0),
                "invalid UTF-8 code units"
            );
            debug_assert!(b1 & 0b1100_0000 == 0b1000_0000, "invalid UTF-8 code units");
            debug_assert!(b2 & 0b1100_0000 == 0b1000_0000, "invalid UTF-8 code units");
            (((b0 & 0b0000_1111) as u32) << 12)
                | (((b1 & 0b0011_1111) as u32) << 6)
                | (b2 & 0b0011_1111) as u32
        }
        4 => {
            let b1 = code_units[1];
            let b2 = code_units[2];
            let b3 = code_units[3];
            debug_assert!(
                (0b1111_0000..=0b1111_0100).contains(&b0),
                "invalid UTF-8 code units"
            );
            debug_assert!(b1 & 0b1100_0000 == 0b1000_0000, "invalid UTF-8 code units");
            debug_assert!(b2 & 0b1100_0000 == 0b1000_0000, "invalid UTF-8 code units");
            debug_assert!(b3 & 0b1100_0000 == 0b1000_0000, "invalid UTF-8 code units");
            (((b0 & 0b0000_0111) as u32) << 18)
                | (((b1 & 0b0011_1111) as u32) << 12)
                | (((b2 & 0b0011_1111) as u32) << 6)
                | (b3 & 0b0011_1111) as u32
        }
        _ => unreachable!(),
    };

    let min_code_point = match code_units.len() {
        1 => 0,
        2 => 0b1000_0000,
        3 => 0b1000_0000_0000,
        4 => 0b1_0000_0000_0000_0000,
        _ => unreachable!(),
    };
    debug_assert!(code_point >= min_code_point, "invalid UTF-8 code units");

    char::from_u32(code_point).expect("invalid UTF-8 code units")
}

#[allow(unused)]
#[inline]
pub fn token(cmd: &mut &str) -> Result<char, ParserError> {
    if let Some((tok, rest)) = ch_next(cmd) {
        *cmd = rest;
        debug!("token {:?} {:?}", cmd, tok);
        Ok(tok)
    } else {
        Err(ParserError::Incomplete)
    }
}

#[allow(unused)]
#[inline]
pub fn peek(cmd: &str) -> Result<(char, &str), ParserError> {
    if let Some((tok, rest)) = ch_next(cmd) {
        Ok((tok, rest))
    } else {
        Err(ParserError::Incomplete)
    }
}

#[allow(unused)]
#[inline]
pub fn parse_whitespace<'a>(orig_cmd: &mut &'a str) -> Result<(), ParserError> {
    let mut cmd = *orig_cmd;
    loop {
        let Some((tok, rest)) = ch_next(cmd) else {
            return Err(ParserError::Incomplete);
        };
        if !tok.is_whitespace() {
            *orig_cmd = cmd;
            break Ok(());
        }
        cmd = rest;
    }
}

#[allow(unused)]
#[inline]
pub fn parse_str<'a>(orig_cmd: &mut &'a str, expect: &str) -> Result<bool, ParserError> {
    let mut cmd = *orig_cmd;

    let mut expect = expect.chars();
    let r = loop {
        let Some(ee) = expect.next() else {
            break Ok(true);
        };
        let Some((tok, rest)) = ch_next(cmd) else {
            return Err(ParserError::Incomplete);
        };
        if ee != tok {
            break Ok(false);
        }
        cmd = rest;
    }?;

    if r {
        loop {
            let Some((tok, rest)) = ch_next(cmd) else {
                *orig_cmd = cmd;
                break;
            };
            if tok != ' ' {
                *orig_cmd = cmd;
                break;
            }
            cmd = rest;
        }
        Ok(true)
    } else {
        Ok(false)
    }
}

#[allow(unused)]
#[inline]
pub fn peek_token<'a>(orig_cmd: &'a str, expect: &str) -> Result<Option<&'a str>, ParserError> {
    let mut cmd = orig_cmd;
    let mut expect = expect.chars();
    loop {
        let Some(ee) = expect.next() else {
            break Ok(Some(cmd));
        };
        let Some((tok, rest)) = ch_next(cmd) else {
            return Err(ParserError::Incomplete);
        };
        cmd = rest;
        if ee != tok {
            break Ok(None);
        }
    }
}
