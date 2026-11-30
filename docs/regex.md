# Regular expression translation

`z.string().regex(/.../flags)` is translated at generation time to a Rust `regex` pattern, so the generated code
accepts exactly the strings JS accepts. If that cannot be guaranteed the generator stops with
`<Schema.path>: regex /src/flags is not supported: <reason>`; nothing is ever approximated.

Supported flags: `i` and `u`. Anything else (`g`, `m`, `s`, `y`, `d`, `v`) is refused.

## How it works

- Every class (`[...]`, `.`, `\d`, `\s`, ...) is computed as an explicit set of ranges and written as `\x{..}`
  escapes. Rust's own class operators (`&&`, `~~`, `--`) cannot leak in: `[a&&b]` is the three characters
  `a`, `&`, `b`, and `[+--]` is the range `+` to `-`.
- **Without `u`, JS works on UTF-16 code units.** `/^.$/` does not match an emoji (two units). The pattern is
  written against a text where every code unit is one `char` (surrogates move to U+F0000..U+F07FF, see
  `zodiac_rs::js::utf16_units`), and the generated check uses `StrCheck::RegexUtf16`, which maps the input the same
  way (text without astral characters is not copied). Negated classes, `.`, `\S`, `\W` and `\D` therefore behave
  as in JS, including on half an emoji.
- **With `u`, JS works on code points**, like Rust: `StrCheck::Regex`, no mapping.
- `.` is `[^\n\r\u2028\u2029]`. `\s` is JS whitespace (includes U+FEFF, excludes U+0085). `\d`, `\w`, `\b`, `\B`
  are ASCII. `^` and `$` are the start and end of the text (no `m` flag).
- `/i` without `u` folds ASCII letters only, written by expanding each letter (`a` becomes `[Aa]`, a class gets
  the other case of every ASCII letter before it is negated). JS does fold non-ASCII letters with its own
  tables, which are not reproduced, so a non-ASCII literal or class with `/i` and no `u` is refused.
  `\w` and `[a-z]` do not match `ſ` (long s) or `K` (Kelvin) without `u`, as in JS.
- `/iu` uses Rust's `(?i)` (Unicode simple case folding, like JS) and negated classes stay negated natively.
  `\b`, `\B` and `\W` with `iu` are refused (JS adds two non-ASCII word characters there).
- Annex B (regexes without `u`): an unknown escape is the character (`\A` is `A`, `\p{L}` is the text `p{L}`,
  `\u{2}` is `u` repeated twice), a `{` that does not start a quantifier is a literal if it closes
  (`/a{x}/`), and `[\d-z]` is the union of `\d`, `-` and `z`.
- `(...)` and `(?:...)` are both non-capturing (nothing can refer to a group).
- Lazy quantifiers (`*?`) are kept; they do not change whether a string matches.

## Refused

Look-ahead and look-behind, named groups, back-references (`\1`, `\k<n>`), `\0` and other numeric escapes, `\cX`,
`\b` inside a class, `[]`, `[^]`, an unescaped `[` inside a class, a lone `{` that never closes, a quantifier with
nothing to repeat, `\p{...}` other than general categories (`L`, `Lu`, `Nd`, ...) and inside a class, escapes that
are errors with `u`, a lone surrogate with `u`, repetition counts the Rust `regex` crate rejects, and the
flags above.

`\p{...}` uses the Unicode tables of the Rust `regex` crate. A character assigned in a newer Unicode release than
your Node version (or the other way round) can differ.
