//! A JSON-lines reader that cannot be made to hold a file in memory: a line longer than the cap
//! is skipped unread, and the read stops at a byte budget.

use std::io::{self, BufRead};

/// What a read saw besides the lines it handed over.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Counts {
    /// Lines handed to the callback.
    pub lines: u64,
    /// Lines longer than the cap, skipped.
    pub too_long: u64,
    /// Bytes consumed.
    pub bytes: u64,
    /// The byte budget ended the read before the end of the input.
    pub cut: bool,
}

/// Calls `f(offset, line)` for each non-empty line of `r`, `offset` being where the line starts.
///
/// A final line without a newline is handed over too: a half-written one fails the caller's
/// parse and is skipped there.
///
/// # Errors
/// When the reader fails.
pub fn for_each_line<R: BufRead>(
    mut r: R,
    max_line: usize,
    max_bytes: u64,
    mut f: impl FnMut(u64, &[u8]),
) -> io::Result<Counts> {
    let mut c = Counts::default();
    let mut buf: Vec<u8> = Vec::new();
    let mut skipping = false;
    let mut start = 0u64;
    let mut pos = 0u64;
    loop {
        let chunk = r.fill_buf()?;
        if chunk.is_empty() {
            if skipping {
                c.too_long += 1;
            } else if !buf.is_empty() {
                c.lines += 1;
                f(start, &buf);
            }
            break;
        }
        if pos >= max_bytes {
            c.cut = true;
            break;
        }
        let (take, found) =
            chunk.iter().position(|&b| b == b'\n').map_or((chunk.len(), false), |i| (i, true));
        if !skipping {
            if buf.len() + take > max_line {
                skipping = true;
                buf.clear();
            } else {
                buf.extend_from_slice(&chunk[..take]);
            }
        }
        let used = take + usize::from(found);
        r.consume(used);
        pos += used as u64;
        if found {
            if skipping {
                c.too_long += 1;
            } else if !buf.is_empty() {
                c.lines += 1;
                f(start, &buf);
            }
            buf.clear();
            skipping = false;
            start = pos;
        }
    }
    c.bytes = pos;
    Ok(c)
}

#[cfg(test)]
mod tests {
    use std::io::{BufReader, Cursor};

    use super::{Counts, for_each_line};

    fn lines(input: &[u8], max_line: usize, max_bytes: u64) -> (Vec<(u64, String)>, Counts) {
        let mut got = Vec::new();
        let c = for_each_line(Cursor::new(input), max_line, max_bytes, |o, l| {
            got.push((o, String::from_utf8_lossy(l).into_owned()));
        })
        .expect("read");
        (got, c)
    }

    #[test]
    fn lines_come_with_their_offsets_and_blanks_are_skipped() {
        let (got, c) = lines(b"ab\n\ncde\nf", 100, 1000);
        assert_eq!(got, [(0, "ab".to_owned()), (4, "cde".to_owned()), (8, "f".to_owned())]);
        assert_eq!((c.lines, c.too_long, c.cut), (3, 0, false));
    }

    #[test]
    fn a_line_over_the_cap_is_skipped_and_the_next_one_is_read() {
        let mut input = vec![b'x'; 5000];
        input.extend_from_slice(b"\nok\n");
        let (got, c) = lines(&input, 100, 1_000_000);
        assert_eq!(got, [(5001, "ok".to_owned())]);
        assert_eq!(c.too_long, 1);
    }

    #[test]
    fn an_endless_line_never_grows_the_buffer_past_the_cap() {
        // Fed in 8-byte chunks so the cap is hit over many fills.
        let input = vec![b'y'; 100_000];
        let r = BufReader::with_capacity(8, Cursor::new(input));
        let mut seen = 0;
        let c = for_each_line(r, 64, u64::MAX, |_, _| seen += 1).expect("read");
        assert_eq!((seen, c.too_long, c.bytes), (0, 1, 100_000));
    }

    #[test]
    fn the_byte_budget_cuts_the_read() {
        let input = b"aaaa\n".repeat(1000);
        let r = BufReader::with_capacity(16, Cursor::new(input));
        let mut seen = 0u64;
        let c = for_each_line(r, 100, 100, |_, _| seen += 1).expect("read");
        assert!(c.cut && c.bytes < 200 && seen < 40, "{c:?} {seen}");
    }
}
