//! Bytes written as text, two lowercase hexadecimal digits each.

use std::fmt::Write as _;

/// `bytes`, two lowercase hexadecimal digits each.
#[must_use]
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(
        String::with_capacity(bytes.len() * 2),
        |mut written, byte| {
            let _ = write!(written, "{byte:02x}");
            written
        },
    )
}

#[cfg(test)]
mod tests;
