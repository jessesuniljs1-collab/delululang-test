//! What this binary says to a person, held to one rule: only the toolchain moves the cursor (SAY-1, D-V2-253).
//!
//! Hundreds of lines here print a string somebody else wrote: a package's name, an artifact's manifest, a lock's entry. Each is
//! escaped where it is known for one (`delulu_diag::terminal_line`), and twice in one day a reader found the places where it was
//! not: a report that erased itself and wrote another. So the four printing macros are this module's, in the whole crate. To a
//! terminal, every control character but a line's end, a tab and a colour is shown and not obeyed. To a file or a pipe the bytes
//! are exact, for a machine reads them.
//!
//! It is the backstop, not the rule: a line break and a colour pass, so a string of someone else's is still escaped by name.

use std::io::IsTerminal as _;

macro_rules! println {
    () => { std::println!() };
    ($($t:tt)*) => { crate::say::out(std::format_args!($($t)*), "\n") };
}
macro_rules! print {
    ($($t:tt)*) => { crate::say::out(std::format_args!($($t)*), "") };
}
macro_rules! eprintln {
    () => { std::eprintln!() };
    ($($t:tt)*) => { crate::say::err(std::format_args!($($t)*), "\n") };
}
macro_rules! eprint {
    ($($t:tt)*) => { crate::say::err(std::format_args!($($t)*), "") };
}

pub(crate) fn out(text: std::fmt::Arguments<'_>, end: &str) {
    if std::io::stdout().is_terminal() {
        std::print!("{}{end}", held(&text.to_string()));
    } else {
        std::print!("{text}{end}");
    }
}

pub(crate) fn err(text: std::fmt::Arguments<'_>, end: &str) {
    if std::io::stderr().is_terminal() {
        std::eprint!("{}{end}", held(&text.to_string()));
    } else {
        std::eprint!("{text}{end}");
    }
}

/// `text` with every control character shown that is not a line's end, a tab, or part of a colour.
fn held(text: &str) -> std::borrow::Cow<'_, str> {
    if !text.chars().any(|c| c.is_control() && c != '\n' && c != '\t') {
        return text.into();
    }
    let mut said = String::with_capacity(text.len() + 16);
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let colour = colour_at(rest);
        if colour > 0 {
            said.push_str(&rest[..colour]);
            rest = &rest[colour..];
            continue;
        }
        rest = &rest[c.len_utf8()..];
        if c.is_control() && c != '\n' && c != '\t' && !(c == '\r' && rest.starts_with('\n')) {
            said.extend(c.escape_unicode());
        } else {
            said.push(c);
        }
    }
    said.into()
}

/// The length of the colour sequence `s` begins with, `ESC [ digits ; digits m`, or 0. One that conceals is none.
fn colour_at(s: &str) -> usize {
    let Some(body) = s.strip_prefix("\u{1b}[") else { return 0 };
    let n = body.find(|c: char| !c.is_ascii_digit() && c != ';').unwrap_or(body.len());
    let conceals = body[..n].split(';').any(|p| p.trim_start_matches('0') == "8");
    if body[n..].starts_with('m') && !conceals {
        n + 3
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::held;

    #[test]
    fn only_a_colour_passes() {
        for (text, want) in [
            ("plain — text\n\tand a tab\r\n", "plain — text\n\tand a tab\r\n"),
            ("\u{1b}[1;31merror\u{1b}[0m x", "\u{1b}[1;31merror\u{1b}[0m x"),
            ("\u{1b}[38;2;1;2;3mtheme\u{1b}[0m", "\u{1b}[38;2;1;2;3mtheme\u{1b}[0m"),
            ("a\u{1b}[2A\r\u{1b}[Jb", "a\\u{1b}[2A\\u{d}\\u{1b}[Jb"),
            ("\u{1b}[8mhidden", "\\u{1b}[8mhidden"),
            ("\u{1b}[0;08mhidden", "\\u{1b}[0;08mhidden"),
            ("\u{1b}]0;title\u{7}", "\\u{1b}]0;title\\u{7}"),
            ("\u{9b}2J \u{1b}", "\\u{9b}2J \\u{1b}"),
        ] {
            assert_eq!(held(text), want, "{text:?}");
        }
    }
}
