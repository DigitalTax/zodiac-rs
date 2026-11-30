//! Translates a JS regular expression (the subset documented in `docs/regex.md`) into a Rust `regex` pattern
//! with the same meaning, or refuses it with an explanation.
//!
//! Two worlds:
//! - with the `u` flag JS works on code points, like Rust: the translation is direct;
//! - without it JS works on UTF-16 code units (`.` matches half an emoji). The generated check feeds the
//!   pattern text through `zodiac_rs::js::utf16_units`, where each code unit is one `char`, and the pattern
//!   is written against those units (see [`unit_ranges`]).
//!
//! Every character class is computed as an explicit set of ranges and emitted as `\x{..}` escapes, so nothing
//! of Rust's own class syntax (`&&`, `~~`, `--`, ...) can leak in.

/// The result of a successful translation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Translated {
    /// The Rust pattern.
    pub pattern: String,
    /// `true` when the pattern was written for UTF-16 code units (no `u` flag).
    pub utf16: bool,
}

use std::fmt::Write as _;

type Ranges = Vec<(u32, u32)>;

const WORD: [(u32, u32); 4] = [(0x30, 0x39), (0x41, 0x5A), (0x5F, 0x5F), (0x61, 0x7A)];
const SPACE: [(u32, u32); 10] = [
    (0x09, 0x0D),
    (0x20, 0x20),
    (0xA0, 0xA0),
    (0x1680, 0x1680),
    (0x2000, 0x200A),
    (0x2028, 0x2029),
    (0x202F, 0x202F),
    (0x205F, 0x205F),
    (0x3000, 0x3000),
    (0xFEFF, 0xFEFF),
];

fn normalize(mut ranges: Ranges) -> Ranges {
    ranges.sort_unstable();
    let mut out: Ranges = Vec::new();
    for (lo, hi) in ranges {
        match out.last_mut() {
            Some(last) if lo <= last.1.saturating_add(1) => last.1 = last.1.max(hi),
            _ => out.push((lo, hi)),
        }
    }
    out
}

fn complement(ranges: &[(u32, u32)], max: u32) -> Ranges {
    let mut out = Vec::new();
    let mut next = 0;
    for &(lo, hi) in &normalize(ranges.to_vec()) {
        if lo > next {
            out.push((next, lo - 1));
        }
        next = hi.saturating_add(1);
    }
    if next <= max {
        out.push((next, max));
    }
    out
}

/// Adds the other case of every ASCII letter in the set (what `/i` without `u` does to ASCII patterns).
fn fold_ascii(ranges: &[(u32, u32)]) -> Ranges {
    let mut out = ranges.to_vec();
    for &(lo, hi) in ranges {
        for c in lo.max(0x41)..=hi.min(0x7A) {
            if (0x41..=0x5A).contains(&c) {
                out.push((c + 32, c + 32));
            } else if (0x61..=0x7A).contains(&c) {
                out.push((c - 32, c - 32));
            }
        }
    }
    normalize(out)
}

/// A unit/code point range as the `char` ranges the Rust pattern uses. Without `u`, surrogates (which Rust
/// cannot hold) are moved to U+F0000.. exactly like `zodiac_rs::js::utf16_units`; with `u` they cannot occur.
fn unit_ranges(ranges: &[(u32, u32)], unicode: bool) -> Ranges {
    let mut out = Vec::new();
    for &(lo, hi) in ranges {
        if lo < 0xD800 {
            out.push((lo, hi.min(0xD7FF)));
        }
        if !unicode && hi >= 0xD800 && lo <= 0xDFFF {
            out.push((
                lo.max(0xD800) + 0xF0000 - 0xD800,
                hi.min(0xDFFF) + 0xF0000 - 0xD800,
            ));
        }
        if hi >= 0xE000 {
            out.push((lo.max(0xE000), hi));
        }
    }
    out
}

fn emit_ranges(ranges: &[(u32, u32)], negated: bool, unicode: bool) -> String {
    let mapped = unit_ranges(ranges, unicode);
    if mapped.is_empty() {
        // Nothing can match: a negated full class.
        return if negated {
            r"[\x{0}-\x{10FFFF}]".into()
        } else {
            r"[^\x{0}-\x{10FFFF}]".into()
        };
    }
    let mut out = String::from(if negated { "[^" } else { "[" });
    for (lo, hi) in mapped {
        if lo == hi {
            let _ = write!(out, r"\x{{{lo:X}}}");
        } else {
            let _ = write!(out, r"\x{{{lo:X}}}-\x{{{hi:X}}}");
        }
    }
    out.push(']');
    out
}

struct Parser<'a> {
    src: &'a [char],
    pos: usize,
    unicode: bool,
    icase: bool,
    out: String,
}

type Res<T> = Result<T, String>;

/// One thing an escape or class atom can be.
enum Item {
    Char(u32),
    Set(Ranges),
}

impl Parser<'_> {
    fn peek(&self) -> Option<char> {
        self.src.get(self.pos).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<char> {
        self.src.get(self.pos + offset).copied()
    }

    fn domain(&self) -> u32 {
        if self.unicode { 0x10_FFFF } else { 0xFFFF }
    }

    /// `i` without `u` folds ASCII only and cannot be reproduced for anything else: refuse non-ASCII.
    fn check_icase(&self, c: u32) -> Res<()> {
        if self.icase && !self.unicode && c > 0x7F {
            return Err("a non-ASCII character with the `i` flag and without `u` (JS folds it with its own tables)".into());
        }
        Ok(())
    }

    /// Hex digits at the cursor, exactly `n` of them.
    fn hex(&self, offset: usize, n: usize) -> Option<u32> {
        let digits: String = (0..n)
            .map(|i| self.peek_at(offset + i))
            .collect::<Option<String>>()?;
        if digits.chars().all(|c| c.is_ascii_hexdigit()) {
            u32::from_str_radix(&digits, 16).ok()
        } else {
            None
        }
    }

    /// Parses an escape (the cursor is on the backslash). `in_class` changes `\b` and `-`.
    fn escape(&mut self, in_class: bool) -> Res<Item> {
        self.pos += 1;
        let Some(c) = self.peek() else {
            return Err("a trailing backslash".into());
        };
        self.pos += 1;
        let set = |r: &[(u32, u32)]| Item::Set(r.to_vec());
        Ok(match c {
            'd' => set(&[(0x30, 0x39)]),
            'D' => Item::Set(complement(&[(0x30, 0x39)], self.domain())),
            'w' => set(&WORD),
            'W' => Item::Set(complement(&WORD, self.domain())),
            's' => set(&SPACE),
            'S' => Item::Set(complement(&SPACE, self.domain())),
            't' => Item::Char(9),
            'n' => Item::Char(10),
            'v' => Item::Char(11),
            'f' => Item::Char(12),
            'r' => Item::Char(13),
            'b' if in_class => return Err("`\\b` inside a class (a backspace in JS)".into()),
            '0'..='9' => return Err("a numeric escape (back-reference or octal)".into()),
            'c' => return Err("a control escape `\\cX`".into()),
            'k' => return Err("a named back-reference `\\k`".into()),
            'x' => match self.hex(0, 2) {
                Some(v) => {
                    self.pos += 2;
                    Item::Char(v)
                }
                None if self.unicode => return Err("an invalid `\\x` escape".into()),
                None => Item::Char(u32::from('x')),
            },
            'u' => self.unicode_escape()?,
            'p' | 'P' if self.unicode => {
                return Err("a property escape here (only `\\p{..}` outside classes)".into());
            }
            c if self.unicode && !"^$\\.*+?()[]{}|/-".contains(c) => {
                return Err(format!("the escape `\\{c}` (invalid with the `u` flag)"));
            }
            c if self.unicode && c == '-' && !in_class => {
                return Err("`\\-` outside a class (invalid with `u`)".into());
            }
            c => Item::Char(u32::from(c)),
        })
    }

    fn unicode_escape(&mut self) -> Res<Item> {
        if self.unicode && self.peek() == Some('{') {
            let close = (self.pos..self.src.len())
                .find(|i| self.src[*i] == '}')
                .ok_or("an unterminated `\\u{`")?;
            let digits: String = self.src[self.pos + 1..close].iter().collect();
            let v = u32::from_str_radix(&digits, 16).map_err(|_| "an invalid `\\u{..}` escape")?;
            if v > 0x10_FFFF || (0xD800..=0xDFFF).contains(&v) {
                return Err("a `\\u{..}` escape that is not a Unicode scalar value".into());
            }
            self.pos = close + 1;
            return Ok(Item::Char(v));
        }
        let Some(v) = self.hex(0, 4) else {
            return if self.unicode {
                Err("an invalid `\\u` escape".into())
            } else {
                Ok(Item::Char(u32::from('u')))
            };
        };
        self.pos += 4;
        if self.unicode
            && (0xD800..=0xDBFF).contains(&v)
            && self.peek() == Some('\\')
            && self.peek_at(1) == Some('u')
        {
            if let Some(low) = self.hex(2, 4).filter(|l| (0xDC00..=0xDFFF).contains(l)) {
                self.pos += 6;
                return Ok(Item::Char(0x10000 + ((v - 0xD800) << 10) + (low - 0xDC00)));
            }
        }
        if self.unicode && (0xD800..=0xDFFF).contains(&v) {
            return Err("a lone surrogate `\\uXXXX` with the `u` flag".into());
        }
        Ok(Item::Char(v))
    }

    /// The units a literal character is made of: one code point with `u`, UTF-16 units without.
    fn units(&self, c: u32) -> Vec<u32> {
        if !self.unicode && c > 0xFFFF {
            let v = c - 0x10000;
            vec![0xD800 + (v >> 10), 0xDC00 + (v & 0x3FF)]
        } else {
            vec![c]
        }
    }

    fn push_char(&mut self, c: u32) -> Res<()> {
        self.check_icase(c)?;
        for unit in self.units(c) {
            let folded = self.icase
                && !self.unicode
                && char::from_u32(unit).is_some_and(|ch| ch.is_ascii_alphabetic());
            let ranges = if folded {
                fold_ascii(&[(unit, unit)])
            } else {
                vec![(unit, unit)]
            };
            self.out
                .push_str(&emit_ranges(&ranges, false, self.unicode));
        }
        Ok(())
    }

    fn push_set(&mut self, ranges: &[(u32, u32)], negated: bool) {
        let native_negation = self.icase && self.unicode; // Rust folds the class, then negates: as JS does.
        let mut set = ranges.to_vec();
        if self.icase && !self.unicode {
            set = fold_ascii(&set);
        }
        let out = if negated && !native_negation {
            emit_ranges(&complement(&set, self.domain()), false, self.unicode)
        } else {
            emit_ranges(&normalize(set), negated, self.unicode)
        };
        self.out.push_str(&out);
    }

    fn class(&mut self) -> Res<()> {
        self.pos += 1; // [
        let negated = self.peek() == Some('^');
        if negated {
            self.pos += 1;
        }
        let mut set: Ranges = Vec::new();
        loop {
            let Some(c) = self.peek() else {
                return Err("an unterminated character class".into());
            };
            if c == ']' {
                self.pos += 1;
                break;
            }
            if c == '[' {
                return Err("an unescaped `[` inside a class".into());
            }
            let item = if c == '\\' {
                self.escape(true)?
            } else {
                self.pos += 1;
                Item::Char(u32::from(c))
            };
            // A range `a-b`: the dash must be followed by a class atom that is not `]`.
            if self.peek() == Some('-') && self.peek_at(1).is_some_and(|n| n != ']') {
                self.pos += 1;
                let high = if self.peek() == Some('\\') {
                    self.escape(true)?
                } else if let Some(h) = self.peek() {
                    self.pos += 1;
                    if h == '[' {
                        return Err("an unescaped `[` inside a class".into());
                    }
                    Item::Char(u32::from(h))
                } else {
                    return Err("an unterminated character class".into());
                };
                match (item, high) {
                    (Item::Char(lo), Item::Char(hi)) => {
                        if lo > hi {
                            return Err("a class range out of order".into());
                        }
                        self.check_icase(lo)?;
                        self.check_icase(hi)?;
                        set.extend(self.range_units(lo, hi));
                    }
                    (lo, hi) if !self.unicode => {
                        // Annex B: `[\d-z]` is the union of `\d`, `-` and `z`.
                        for part in [lo, Item::Char(u32::from('-')), hi] {
                            self.add_item(&mut set, part)?;
                        }
                    }
                    _ => return Err("a class range with a class escape (invalid with `u`)".into()),
                }
            } else {
                self.add_item(&mut set, item)?;
            }
        }
        if set.is_empty() {
            return Err(if negated {
                "`[^]` (matches everything)".into()
            } else {
                "`[]` (matches nothing)".into()
            });
        }
        self.push_set(&set, negated);
        Ok(())
    }

    fn range_units(&self, lo: u32, hi: u32) -> Ranges {
        if !self.unicode && hi > 0xFFFF {
            // Astral ends without `u` are surrogate units: `[a-😀]` is `a` to the high surrogate.
            let h = self.units(hi);
            let l = self.units(lo);
            return vec![(l[0], h[0])];
        }
        vec![(lo, hi)]
    }

    fn add_item(&self, set: &mut Ranges, item: Item) -> Res<()> {
        match item {
            Item::Set(r) => set.extend(r),
            Item::Char(c) => {
                self.check_icase(c)?;
                for unit in self.units(c) {
                    set.push((unit, unit));
                }
            }
        }
        Ok(())
    }

    /// A `{n}`, `{n,}` or `{n,m}` at the cursor, if it is one.
    fn braces(&self) -> Option<(usize, String)> {
        let close = (self.pos..self.src.len()).find(|i| self.src[*i] == '}')?;
        let body: String = self.src[self.pos + 1..close].iter().collect();
        let mut parts = body.splitn(2, ',');
        let first = parts.next()?;
        let second = parts.next();
        let digits = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
        let ok = digits(first) && second.is_none_or(|s| s.is_empty() || digits(s));
        ok.then(|| (close + 1, format!("{{{body}}}")))
    }

    fn quantifier(&mut self) {
        let text = match self.peek() {
            Some(c @ ('*' | '+' | '?')) => {
                self.pos += 1;
                c.to_string()
            }
            Some('{') => match self.braces() {
                Some((end, text)) => {
                    self.pos = end;
                    text
                }
                None => return,
            },
            _ => return,
        };
        self.out.push_str(&text);
        if self.peek() == Some('?') {
            self.pos += 1;
            self.out.push('?');
        }
    }

    fn disjunction(&mut self, depth: usize) -> Res<()> {
        loop {
            while let Some(c) = self.peek() {
                if c == '|' || c == ')' {
                    break;
                }
                self.term(depth)?;
            }
            if self.peek() == Some('|') {
                self.pos += 1;
                self.out.push('|');
            } else {
                return Ok(());
            }
        }
    }

    fn term(&mut self, depth: usize) -> Res<()> {
        let Some(c) = self.peek() else { return Ok(()) };
        match c {
            '^' => {
                self.pos += 1;
                self.out.push_str(r"\A");
                self.no_quantifier("an anchor")
            }
            '$' => {
                self.pos += 1;
                self.out.push_str(r"\z");
                self.no_quantifier("an anchor")
            }
            '(' => {
                self.pos += 1;
                if self.peek() == Some('?') {
                    if self.peek_at(1) != Some(':') {
                        return Err("a look-around or named group `(?...)`".into());
                    }
                    self.pos += 2;
                }
                if depth > 200 {
                    return Err("groups nested more than 200 deep".into());
                }
                self.out.push_str("(?:");
                self.disjunction(depth + 1)?;
                if self.peek() != Some(')') {
                    return Err("an unterminated group".into());
                }
                self.pos += 1;
                self.out.push(')');
                {
                    self.quantifier();
                    Ok(())
                }
            }
            '[' => {
                self.class()?;
                {
                    self.quantifier();
                    Ok(())
                }
            }
            '.' => {
                self.pos += 1;
                self.push_set(&[(0x0A, 0x0A), (0x0D, 0x0D), (0x2028, 0x2029)], true);
                {
                    self.quantifier();
                    Ok(())
                }
            }
            '*' | '+' | '?' => Err(format!("a quantifier `{c}` with nothing to repeat")),
            '{' => {
                if self.braces().is_some() {
                    return Err("a quantifier `{n}` with nothing to repeat".into());
                }
                if self.unicode {
                    return Err("a lone `{` (invalid with the `u` flag)".into());
                }
                // Annex B: a `{` that is not a quantifier is a literal, but only when it closes: `a{` is refused.
                if !self.src[self.pos..].contains(&'}') {
                    return Err("an unterminated `{` (escape it as `\\{`)".into());
                }
                self.pos += 1;
                self.push_char(u32::from('{'))?;
                {
                    self.quantifier();
                    Ok(())
                }
            }
            '}' | ']' => {
                if self.unicode {
                    return Err(format!("a lone `{c}` (invalid with the `u` flag)"));
                }
                self.pos += 1;
                self.push_char(u32::from(c))?;
                {
                    self.quantifier();
                    Ok(())
                }
            }
            '\\' => self.escape_term(),
            c => {
                self.pos += 1;
                self.push_char(u32::from(c))?;
                {
                    self.quantifier();
                    Ok(())
                }
            }
        }
    }

    fn no_quantifier(&self, what: &str) -> Res<()> {
        if matches!(self.peek(), Some('*' | '+' | '?'))
            || (self.peek() == Some('{') && self.braces().is_some())
        {
            return Err(format!("a quantifier after {what}"));
        }
        Ok(())
    }

    fn escape_term(&mut self) -> Res<()> {
        match self.peek_at(1) {
            Some(b @ ('b' | 'B')) => {
                if self.icase && self.unicode {
                    return Err(format!(
                        "`\\{b}` with the `i` and `u` flags (JS adds two non-ASCII word characters)"
                    ));
                }
                self.pos += 2;
                self.out
                    .push_str(if b == 'b' { r"(?-u:\b)" } else { r"(?-u:\B)" });
                self.no_quantifier("a word boundary")
            }
            Some(p @ ('p' | 'P')) if self.unicode => {
                self.pos += 2;
                if self.peek() != Some('{') {
                    return Err("a `\\p` without `{name}`".into());
                }
                let close = (self.pos..self.src.len())
                    .find(|i| self.src[*i] == '}')
                    .ok_or("an unterminated `\\p{`")?;
                let name: String = self.src[self.pos + 1..close].iter().collect();
                if !is_general_category(&name) {
                    return Err(format!(
                        "the Unicode property `{name}` (only general categories are supported)"
                    ));
                }
                self.pos = close + 1;
                let _ = write!(self.out, r"\{p}{{{name}}}");
                {
                    self.quantifier();
                    Ok(())
                }
            }
            Some('W') if self.icase && self.unicode => Err(
                "`\\W` with the `i` and `u` flags (JS adds two non-ASCII word characters)".into(),
            ),
            _ => {
                match self.escape(false)? {
                    Item::Char(c) => self.push_char(c)?,
                    Item::Set(r) => self.push_set(&r, false),
                }
                {
                    self.quantifier();
                    Ok(())
                }
            }
        }
    }
}

fn is_general_category(name: &str) -> bool {
    const CATEGORIES: [&str; 38] = [
        "L", "Lu", "Ll", "Lt", "Lm", "Lo", "M", "Mn", "Mc", "Me", "N", "Nd", "Nl", "No", "P", "Pc",
        "Pd", "Ps", "Pe", "Pi", "Pf", "Po", "S", "Sm", "Sc", "Sk", "So", "Z", "Zs", "Zl", "Zp",
        "C", "Cc", "Cf", "Cs", "Co", "Cn", "LC",
    ];
    CATEGORIES.contains(&name)
}

/// Translates `/source/flags`. Supports the flags `i` and `u`.
///
/// # Errors
/// A sentence saying what the generator cannot reproduce exactly.
pub fn translate(source: &str, flags: &str) -> Result<Translated, String> {
    if let Some(f) = flags.chars().find(|f| !"iu".contains(*f)) {
        return Err(format!("the flag `{f}` is not supported"));
    }
    let chars: Vec<char> = source.chars().collect();
    let unicode = flags.contains('u');
    let icase = flags.contains('i');
    let mut parser = Parser {
        src: &chars,
        pos: 0,
        unicode,
        icase,
        out: String::new(),
    };
    if icase && unicode {
        parser.out.push_str("(?i)");
    }
    parser.disjunction(0)?;
    if parser.pos < chars.len() {
        return Err("an unmatched `)`".into());
    }
    let pattern = parser.out;
    regex::Regex::new(&pattern).map_err(|e| format!("it has no Rust equivalent: {e}"))?;
    Ok(Translated {
        pattern,
        utf16: !unicode,
    })
}

#[cfg(test)]
mod tests {
    use super::translate;

    fn ok(src: &str, flags: &str) -> regex::Regex {
        regex::Regex::new(&translate(src, flags).unwrap().pattern).unwrap()
    }

    #[test]
    fn dot_excludes_line_terminators() {
        let re = ok("^.$", "u");
        assert!(
            re.is_match("a") && !re.is_match("\r") && !re.is_match("\u{2028}") && re.is_match("😀")
        );
    }

    #[test]
    fn refuses_what_it_cannot_reproduce() {
        for (src, flags) in [
            ("(?=a)", ""),
            ("(a)\\1", ""),
            ("[\\b]", ""),
            ("a{", ""),
            ("[^]", ""),
            ("é", "i"),
        ] {
            assert!(translate(src, flags).is_err(), "{src}");
        }
        assert!(
            translate(r"\p{L}", "").is_ok(),
            "without `u` it is the text p{{L}}"
        );
    }
}
