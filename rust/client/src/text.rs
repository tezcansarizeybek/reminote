//! Text the way JavaScript counts and trims it, because the other clients do.

/// What JavaScript calls white space.
pub fn is_space(c: char) -> bool {
    c == '\u{feff}' || c.is_whitespace() && c != '\u{85}'
}
pub fn trim(s: &str) -> &str {
    s.trim_matches(is_space)
}
pub fn trim_end(s: &str) -> &str {
    s.trim_end_matches(is_space)
}
pub fn length(s: &str) -> usize {
    s.encode_utf16().count()
}
/// The first `most` UTF-16 units, without half of a character at the end.
pub fn start(s: &str, most: usize) -> &str {
    let mut units = 0;
    for (i, c) in s.char_indices() {
        units += c.len_utf16();
        if units > most {
            return &s[..i];
        }
    }
    s
}
