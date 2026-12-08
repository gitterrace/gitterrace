//! What a prompt snippet may show.
//!
//! A prompt that looks like it carries a credential is replaced
//! whole: a half-hidden secret still tells where it was pasted, and the snippet is a hint, not
//! the record. A false positive costs a hint, a miss leaks, so the rules lean to redact.

/// What a refused snippet shows instead.
pub const REDACTED: &str = "[redacted]";

/// Longest stretch of a prompt looked at, so a pasted file costs nothing.
const SCAN_CHARS: usize = 4096;

/// Known credential prefixes and the fewest characters that must follow each.
const PREFIXES: [(&str, usize); 13] = [
    ("sk-", 8),
    ("ghp_", 16),
    ("gho_", 16),
    ("ghs_", 16),
    ("ghu_", 16),
    ("github_pat_", 16),
    ("glpat-", 12),
    ("AKIA", 12),
    ("ASIA", 12),
    ("xoxb-", 8),
    ("xoxp-", 8),
    ("xoxa-", 8),
    ("AIza", 20),
];

/// Parts of a name that say its value is a credential.
const SECRET_NAMES: [&str; 8] =
    ["key", "secret", "token", "password", "passwd", "pwd", "auth", "credential"];

/// The first `max_chars` characters of `text` on one line, or [`REDACTED`] when it looks like it
/// holds a credential. Control characters and runs of space become one space.
pub fn snippet(text: &str, max_chars: usize) -> String {
    let flat: String =
        text.chars().take(SCAN_CHARS).map(|c| if c.is_control() { ' ' } else { c }).collect();
    let flat = flat.split_whitespace().collect::<Vec<_>>().join(" ");
    if looks_secret(&flat) {
        return REDACTED.to_owned();
    }
    if flat.chars().count() <= max_chars {
        return flat;
    }
    let mut s: String = flat.chars().take(max_chars.saturating_sub(3)).collect();
    s.push_str("...");
    s
}

/// Whether `text` carries something shaped like a key, token, password or private key.
pub fn looks_secret(text: &str) -> bool {
    if text.contains("-----BEGIN") {
        return true;
    }
    let words: Vec<&str> = text.split_whitespace().map(trim_word).collect();
    words.iter().enumerate().any(|(i, w)| {
        let next = words.get(i + 1).copied().unwrap_or("");
        word_secret(w) || header_secret(w, next)
    })
}

fn trim_word(w: &str) -> &str {
    w.trim_matches(|c: char| matches!(c, '"' | '\'' | '`' | ',' | ';' | '(' | ')' | '<' | '>'))
}

fn word_secret(w: &str) -> bool {
    prefixed(w) || jwt(w) || blob(w) || assignment(w)
}

const fn token_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '-' || c == '_'
}

fn prefixed(w: &str) -> bool {
    PREFIXES.iter().any(|(p, min)| {
        w.strip_prefix(p).is_some_and(|t| t.chars().count() >= *min && t.chars().all(token_char))
    })
}

fn jwt(w: &str) -> bool {
    w.starts_with("eyJ") && w.len() >= 20 && w.matches('.').count() == 2
}

/// A long run of base64 or hex characters with a digit in it: not a word, not a path.
fn blob(w: &str) -> bool {
    let blob_byte =
        |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=' | b'_' | b'-');
    w.len() >= 32
        && w.bytes().all(blob_byte)
        && w.bytes().any(|b| b.is_ascii_digit())
        && w.bytes().any(|b| b.is_ascii_alphabetic())
}

/// `NAME=value` where the name says credential and a value follows.
fn assignment(w: &str) -> bool {
    let Some((name, value)) = w.split_once('=') else {
        return false;
    };
    let name = name.trim_start_matches('-').to_ascii_lowercase();
    let value = value.trim_matches(|c: char| matches!(c, '"' | '\''));
    !value.is_empty()
        && !name.is_empty()
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
        && SECRET_NAMES.iter().any(|s| name.contains(s))
}

/// `Authorization: <value>` and `Bearer <token>`: the value is the next word.
fn header_secret(w: &str, next: &str) -> bool {
    if w.eq_ignore_ascii_case("bearer") {
        return next.len() >= 8;
    }
    if w.eq_ignore_ascii_case("authorization:") {
        return next.len() >= 5;
    }
    w.len() > "authorization:".len()
        && w.get(.."authorization:".len()).is_some_and(|h| h.eq_ignore_ascii_case("authorization:"))
}

#[cfg(test)]
mod tests {
    use super::{REDACTED, looks_secret, snippet};

    fn redacted(s: &str) -> bool {
        snippet(s, 200) == REDACTED
    }

    #[test]
    fn an_sk_key_is_redacted() {
        assert!(redacted("use sk-abcdefghijklmnop for the call"));
    }

    #[test]
    fn a_github_token_is_redacted() {
        assert!(redacted("push with ghp_0123456789abcdefghij0123"));
    }

    #[test]
    fn an_aws_key_id_is_redacted() {
        assert!(redacted("the id is AKIAIOSFODNN7EXAMPLE ok"));
    }

    #[test]
    fn a_jwt_is_redacted() {
        // Built from parts so no secret scanner reads a token in the source.
        let jwt = ["eyJhbGciOiJIUzI1NiJ9", "eyJzdWIiOiIxMjM0In0", "c2lnbmF0dXJl"].join(".");
        assert!(redacted(&format!("token {jwt} here")));
    }

    #[test]
    fn a_private_key_block_is_redacted() {
        assert!(redacted("-----BEGIN RSA PRIVATE KEY-----"));
    }

    #[test]
    fn a_long_base64_or_hex_blob_is_redacted() {
        assert!(redacted("secret a3f9c2e1b7d84a6f9e0c1d2b3a4f5e6d7c8b9a0f"));
        assert!(redacted("QUJDREVGR0hJSktMTU5PUFFSU1RVVldYWVowMTIzNDU2Nzg5"));
    }

    #[test]
    fn a_key_value_assignment_is_redacted() {
        assert!(redacted("export API_KEY=abc123"));
        assert!(redacted("DB_SECRET=\"hunter2\""));
    }

    #[test]
    fn password_and_token_assignments_are_redacted() {
        assert!(redacted("login with password=hunter2 please"));
        assert!(redacted("curl --token=abcdef now"));
    }

    #[test]
    fn an_authorization_header_is_redacted() {
        assert!(redacted("Authorization: Basic dXNlcjpwYXNz"));
        assert!(redacted("authorization:Basic-dXNlcjpwYXNz"));
    }

    #[test]
    fn a_bearer_token_is_redacted() {
        assert!(redacted("send Bearer abcdef0123456789 along"));
    }

    #[test]
    fn plain_prose_stays() {
        for s in [
            "add a retry to the token bucket and bearer of good news",
            "the authorization: flow is slow",
            "set password= to nothing",
            "rename very-long-kebab-case-identifier-without-digits-anywhere",
            "fix the sk-short bug",
        ] {
            assert_eq!(snippet(s, 200), s, "{s}");
            assert!(!looks_secret(s), "{s}");
        }
    }

    #[test]
    fn a_snippet_is_one_line_and_cut_to_the_length() {
        assert_eq!(snippet("a\n\n  b\tc", 200), "a b c");
        let s = snippet(&"word ".repeat(100), 20);
        assert_eq!(s.chars().count(), 20);
        assert!(s.ends_with("..."));
    }

    #[test]
    fn a_secret_past_the_cut_still_redacts_the_snippet() {
        let text = format!("{} sk-abcdefghijklmnop", "word ".repeat(100));
        assert!(redacted(&text));
    }
}
