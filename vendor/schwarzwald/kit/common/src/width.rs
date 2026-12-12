//! Terminal display width of text.
//!
//! A CLI table pads by columns, not scalars: CJK and emoji take two, combining marks and joiners
//! take none. This counts per grapheme cluster, so a ZWJ family or a flag is one glyph of the
//! width a terminal draws it at, and a cut at a cluster boundary never leaves a stray joiner.

use unicode_segmentation::UnicodeSegmentation as _;
use unicode_width::UnicodeWidthStr;

/// Display columns of `s`.
#[must_use]
pub fn display_width(s: &str) -> usize {
    s.graphemes(true).map(UnicodeWidthStr::width).sum()
}

/// The longest prefix of `s` that fits in `max` columns, cut on a grapheme boundary.
#[must_use]
pub fn prefix_within_width(s: &str, max: usize) -> &str {
    let mut used = 0;
    for (i, g) in s.grapheme_indices(true) {
        used += UnicodeWidthStr::width(g);
        if used > max {
            return &s[..i];
        }
    }
    s
}

/// The longest prefix of `s` within `max_bytes`, cut on a grapheme boundary so a ZWJ sequence,
/// flag or combining mark is dropped whole rather than left as a different glyph.
#[must_use]
pub fn prefix_within_bytes(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = 0;
    for (i, g) in s.grapheme_indices(true) {
        if i + g.len() > max_bytes {
            break;
        }
        end = i + g.len();
    }
    &s[..end]
}

#[cfg(test)]
mod tests {
    use crate::width::{display_width, prefix_within_bytes, prefix_within_width};

    #[test]
    fn cjk_and_emoji_take_two_columns_marks_take_none() {
        assert_eq!(display_width("abc"), 3);
        assert_eq!(display_width("日本語"), 6);
        assert_eq!(display_width("한국어"), 6);
        assert_eq!(display_width("e\u{301}"), 1);
        assert_eq!(display_width("👨‍👩‍👧‍👦"), 2);
        assert_eq!(display_width("👍🏽"), 2);
        assert_eq!(display_width("🇯🇵"), 2);
        assert_eq!(display_width("שלום"), 4);
    }

    #[test]
    fn a_prefix_never_splits_a_cluster_or_exceeds_the_width() {
        assert_eq!(prefix_within_width("日本語", 5), "日本");
        assert_eq!(prefix_within_width("e\u{301}e\u{301}", 1), "e\u{301}");
        assert_eq!(prefix_within_width("👨‍👩‍👧‍👦x", 1), "");
        assert_eq!(prefix_within_width("abc", 9), "abc");
    }

    #[test]
    fn a_byte_prefix_drops_a_whole_cluster() {
        let family = "👨‍👩‍👧‍👦";
        assert_eq!(
            prefix_within_bytes(&format!("a{family}"), family.len()),
            "a"
        );
        assert_eq!(prefix_within_bytes("e\u{301}x", 2), "");
        assert_eq!(prefix_within_bytes("日本語", 7), "日本");
        for text in ["a\u{301}\u{200d}b", "👨‍👩‍👧‍👦🇯🇵👍🏽", "שלום x", "日本語e\u{301}"]
        {
            for max in 0..40 {
                let out = prefix_within_bytes(text, max);
                assert!(
                    out.len() <= max && text.starts_with(out),
                    "{text:?} at {max}"
                );
            }
        }
    }
}
