//! The sign-in code an owner reads off the terminal and types into a page: its alphabet, how it
//! is drawn and how a typed one is read. The rules for asking and spending it live in `owner`.

/// Symbols of a code, each one of 32: 60 bits, drawn uniformly. The rate bounds in `owner`
/// already make guessing hopeless at fewer bits; the margin is for a bound that a later change
/// loosens and for a code read off a shared screen in part.
pub(crate) const LEN: usize = 12;
/// Symbols per group when the code is shown, so it is read and typed in three short pieces.
const GROUP: usize = 4;

/// The symbols of a code: Crockford's base32, digits and capitals without `I`, `L`, `O`, `U`.
/// A fixed alphabet of exactly 32 lets one random byte give one uniform symbol (32 divides 256),
/// and the reading rules in `typed` forgive the letters a person mistakes for digits.
const SYMBOLS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// A fresh code from the system generator, one byte per symbol. `None` when the generator fails.
pub(crate) fn draw() -> Option<String> {
    let mut raw = [0u8; LEN];
    getrandom::fill(&mut raw).ok()?;
    Some(raw.iter().map(|b| symbol(*b)).collect())
}

/// The symbol for a uniform byte: its low five bits, so each symbol takes exactly 8 of the 256
/// byte values and none is favoured. No rejection loop, so no time or bias depends on the draw.
fn symbol(b: u8) -> char {
    char::from(SYMBOLS[usize::from(b & 0x1f)])
}

/// The code as shown: groups of `GROUP` joined by `-`.
pub(crate) fn grouped(code: &str) -> String {
    let mut out = String::with_capacity(code.len() + code.len() / GROUP);
    for (i, c) in code.chars().enumerate() {
        if i > 0 && i.is_multiple_of(GROUP) {
            out.push('-');
        }
        out.push(c);
    }
    out
}

/// What a person typed, read as a code: case, spaces and dashes do not count, and the letters
/// Crockford reads as digits (`O` as `0`, `I` and `L` as `1`) are read so.
pub(crate) fn typed(offered: &str) -> String {
    offered
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| match c.to_ascii_uppercase() {
            'O' => '0',
            'I' | 'L' => '1',
            c => c,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_code_holds_at_least_sixty_uniform_bits() {
        let symbols = super::SYMBOLS;
        let distinct: std::collections::BTreeSet<u8> = symbols.iter().copied().collect();
        assert_eq!(distinct.len(), symbols.len(), "no symbol twice");
        let bits = super::LEN as f64 * (symbols.len() as f64).log2();
        assert!(bits >= 60.0, "{bits} bits");
        // Every byte value maps to a symbol, and each symbol takes the same share of them.
        let mut hits = std::collections::BTreeMap::<char, usize>::new();
        for b in 0..=u8::MAX {
            *hits.entry(super::symbol(b)).or_default() += 1;
        }
        assert_eq!(hits.len(), symbols.len());
        assert!(hits.values().all(|n| *n == 256 / symbols.len()), "{hits:?}");
        let code = super::draw().expect("rng");
        assert_eq!(code.len(), super::LEN);
        assert!(code.bytes().all(|c| symbols.contains(&c)), "{code}");
    }

    #[test]
    fn a_typed_code_forgives_case_dashes_and_lookalike_letters() {
        assert_eq!(super::typed(" 0il1-abcd-wxyz "), "0111ABCDWXYZ");
        assert_eq!(super::typed("o0O0"), "0000");
        assert_eq!(super::grouped("0123456789AB"), "0123-4567-89AB");
    }
}
