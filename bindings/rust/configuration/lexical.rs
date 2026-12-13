use super::lexer::{half, is_apostrophe, is_identifier_part, is_identifier_start, is_quote};

/// Tracks the string literals that can continue onto the next line, so a `#` line inside one stays text.
#[derive(Default)]
pub(super) struct LexicalState(Vec<Context>);

#[derive(Clone, Copy, PartialEq)]
enum Context {
    Text {
        interpolated: bool,
    },
    /// An interpolation hole.
    Hole,
    /// Parentheses or braces inside a hole.
    Group,
    Format,
}

impl LexicalState {
    pub(super) fn in_code(&self) -> bool {
        matches!(self.0.last(), None | Some(Context::Hole | Context::Group))
    }

    pub(super) fn is_closed(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn consume(&mut self, line: &str) {
        let mut rest = line;
        while let Some(c) = rest.chars().next() {
            let n = match self.0.last().copied() {
                Some(Context::Text { interpolated }) => self.text(rest, c, interpolated),
                Some(Context::Format) => {
                    if half(c) == '}' || is_quote(c) {
                        self.0.pop();
                    }
                    if is_quote(c) { 0 } else { c.len_utf8() }
                }
                context => match self.code(rest, c, context) {
                    Some(n) => n,
                    None => return,
                },
            };
            rest = &rest[n..];
        }
    }

    /// Returns `None` at a comment, which ends the line.
    fn code(&mut self, rest: &str, c: char, context: Option<Context>) -> Option<usize> {
        let width = c.len_utf8();
        let next = rest[width..].chars().next();
        let nested = context.is_some();
        match half(c) {
            _ if is_apostrophe(c) => return None,
            _ if is_quote(c) => self.0.push(Context::Text {
                interpolated: false,
            }),
            '$' if next.is_some_and(is_quote) => {
                self.0.push(Context::Text { interpolated: true });
                return Some(width + next.unwrap().len_utf8());
            }
            '[' => {
                let close = rest.char_indices().find(|&(_, c)| half(c) == ']');
                return Some(close.map_or(rest.len(), |(i, c)| i + c.len_utf8()));
            }
            '(' | '{' if nested => self.0.push(Context::Group),
            ')' | '}' if context == Some(Context::Group) => {
                self.0.pop();
            }
            '}' if context == Some(Context::Hole) => {
                self.0.pop();
            }
            ':' if context == Some(Context::Hole) => {
                self.0.pop();
                self.0.push(Context::Format);
            }
            _ if is_identifier_start(rest) => {
                let len = rest.find(|c| !is_identifier_part(c)).unwrap_or(rest.len());
                let word: String = rest[..len].chars().map(half).collect();
                return (!word.eq_ignore_ascii_case("rem")).then_some(len);
            }
            _ => (),
        }
        Some(width)
    }

    fn text(&mut self, rest: &str, c: char, interpolated: bool) -> usize {
        let width = c.len_utf8();
        let next = rest[width..].chars().next();
        if is_quote(c) {
            if next.is_some_and(is_quote) {
                return width + next.unwrap().len_utf8();
            }
            self.0.pop();
        } else if interpolated && matches!(half(c), '{' | '}') {
            if next.is_some_and(|n| half(n) == half(c)) {
                return width + next.unwrap().len_utf8();
            }
            if half(c) == '{' {
                self.0.push(Context::Hole);
            }
        }
        width
    }
}
