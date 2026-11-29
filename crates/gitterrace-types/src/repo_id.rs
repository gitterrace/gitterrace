//! The shape of a repository id and of the `gitterrace://` link that carries it, spelled once
//! for the crate that derives an id, the one that parses a link and the one that serves it.

/// Hex digits of the root commit kept in a repository id. 12 makes an accidental clash between
/// two served repos negligible while keeping permalinks short.
pub const REPO_ID_LEN: usize = 12;

/// The scheme of a permalink.
pub const LINK_SCHEME: &str = "gitterrace://";

/// Whether `s` is a repository id: [`REPO_ID_LEN`] lowercase hex digits.
#[must_use]
pub fn is_repo_id(s: &str) -> bool {
    s.len() == REPO_ID_LEN && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_is_twelve_lowercase_hex_digits_and_nothing_else() {
        assert!(is_repo_id("0123456789ab"));
        assert!(!is_repo_id("0123456789a"));
        assert!(!is_repo_id("0123456789abc"));
        assert!(!is_repo_id("0123456789AB"));
        assert!(!is_repo_id("0123456789ag"));
    }
}
