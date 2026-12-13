use std::ops::Range;
use unicode_general_category::{GeneralCategory::*, get_general_category};

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Token {
    Word { name: String, bracketed: bool },
    Number(String),
    Text { value: String, character: bool },
    Date,
    Punctuation(&'static str),
}

impl Token {
    /// Whether this is the unbracketed keyword, compared case- and width-insensitively.
    pub(super) fn is_keyword(&self, keyword: &str) -> bool {
        matches!(self, Self::Word { name, bracketed: false } if fold(name) == keyword)
    }
}

#[derive(Debug)]
pub(super) struct Spanned {
    pub token: Token,
    pub range: Range<usize>,
}

/// Reads the tokens of one logical directive line, following explicit line continuations.
pub(super) struct Lexer<'a> {
    source: &'a str,
    pub offset: usize,
}

const PUNCTUATION: [&str; 18] = [
    "<>", "<=", ">=", "<<", ">>", "(", ")", ",", "=", "<", ">", "+", "-", "*", "/", "\\", "^", "&",
];

impl<'a> Lexer<'a> {
    pub(super) fn new(source: &'a str, offset: usize) -> Self {
        Self { source, offset }
    }

    /// Returns `None` at a comment or the end of the logical line, leaving `offset` at its terminator.
    pub(super) fn next(&mut self) -> Result<Option<Spanned>, String> {
        self.skip_trivia();
        let rest = &self.source[self.offset..];
        let Some(c) = rest.chars().next().map(half) else {
            return Ok(None);
        };
        if is_newline(c) || is_apostrophe(c) || starts_rem(rest) {
            return Ok(None);
        }
        let start = self.offset;
        let after = &rest[rest.chars().next().unwrap().len_utf8()..];
        let next = after.chars().next().map(half);
        let token = if is_identifier_start(rest) {
            self.word()
        } else if c == '[' {
            self.bracketed()?
        } else if starts_number(c, next) {
            self.number()
        } else if is_quote(c) {
            self.text()?
        } else if c == '#' {
            self.date()?
        } else {
            self.punctuation()?
        };
        Ok(Some(Spanned {
            token,
            range: start..self.offset,
        }))
    }

    /// Skips whitespace and explicit line continuations (` _` with an optional comment before the line break).
    fn skip_trivia(&mut self) {
        loop {
            let rest = &self.source[self.offset..];
            let trimmed = rest.trim_start_matches(is_space);
            let skipped = rest.len() - trimmed.len();
            let continuation = (skipped > 0 || self.offset == 0)
                .then(|| continuation(trimmed))
                .flatten();
            match continuation {
                Some(width) => self.offset += skipped + width,
                None => {
                    self.offset += skipped;
                    return;
                }
            }
        }
    }

    fn take_while(&mut self, accept: impl Fn(char) -> bool) -> &'a str {
        let rest = &self.source[self.offset..];
        let len = rest
            .char_indices()
            .find(|&(_, c)| !accept(c))
            .map_or(rest.len(), |(i, _)| i);
        self.offset += len;
        &rest[..len]
    }

    fn word(&mut self) -> Token {
        let name = self.take_while(is_identifier_part).to_owned();
        Token::Word {
            name,
            bracketed: false,
        }
    }

    fn bracketed(&mut self) -> Result<Token, String> {
        self.take_half_count(1);
        let rest = &self.source[self.offset..];
        let (end, close) = rest
            .char_indices()
            .find(|&(_, c)| half(c) == ']')
            .ok_or("Unterminated bracketed identifier")?;
        let name = &rest[..end];
        if !is_identifier_start(name) || name.chars().any(|c| !is_identifier_part(c)) {
            return Err("Invalid bracketed identifier".into());
        }
        self.offset += end + close.len_utf8();
        Ok(Token::Word {
            name: name.to_owned(),
            bracketed: true,
        })
    }

    fn number(&mut self) -> Token {
        let digits = |c: char| c.is_ascii_digit() || c == '_';
        let mut text = if self.peek_half() == Some('&') {
            self.take_half_count(1) + &self.take_half(|c| c.is_ascii_alphanumeric() || c == '_')
        } else {
            let mut text = self.take_half(digits);
            if self.peek_half() == Some('.')
                && self.peek_half_at(1).is_some_and(|c| c.is_ascii_digit())
            {
                text += &(self.take_half_count(1) + &self.take_half(digits));
            }
            text + &self.exponent() + &self.take_half(|c| c.is_ascii_alphabetic())
        };
        if self.peek_half().is_some_and(|c| "%&@!#".contains(c)) {
            text += &self.take_half_count(1);
        }
        Token::Number(text)
    }

    fn exponent(&mut self) -> String {
        if !self
            .peek_half()
            .is_some_and(|c| c.eq_ignore_ascii_case(&'e'))
        {
            return String::new();
        }
        let signed = usize::from(self.peek_half_at(1).is_some_and(|c| "+-".contains(c)));
        if !self
            .peek_half_at(1 + signed)
            .is_some_and(|c| c.is_ascii_digit())
        {
            return String::new();
        }
        self.take_half_count(1 + signed) + &self.take_half(|c| c.is_ascii_digit() || c == '_')
    }

    /// Takes characters while `accept` holds for their ASCII forms, returning those forms.
    fn take_half(&mut self, accept: impl Fn(char) -> bool) -> String {
        self.take_while(|c| accept(half(c)))
            .chars()
            .map(half)
            .collect()
    }

    fn take_half_count(&mut self, count: usize) -> String {
        let rest = &self.source[self.offset..];
        let len = rest
            .char_indices()
            .nth(count)
            .map_or(rest.len(), |(i, _)| i);
        self.offset += len;
        rest[..len].chars().map(half).collect()
    }

    fn peek_half(&self) -> Option<char> {
        self.peek_half_at(0)
    }

    fn peek_half_at(&self, index: usize) -> Option<char> {
        self.source[self.offset..].chars().nth(index).map(half)
    }

    fn text(&mut self) -> Result<Token, String> {
        let mut chars = self.source[self.offset..].char_indices().skip(1).peekable();
        let mut value = String::new();
        loop {
            let (i, c) = chars.next().ok_or("Unterminated string literal")?;
            if is_newline(c) {
                return Err("Unterminated string literal".into());
            }
            if !is_quote(c) {
                value.push(c);
                continue;
            }
            if chars.next_if(|&(_, c)| is_quote(c)).is_some() {
                value.push('"');
                continue;
            }
            self.offset += i + c.len_utf8();
            break;
        }
        let character = self
            .peek_half()
            .is_some_and(|c| c.eq_ignore_ascii_case(&'c'))
            && !self.source[self.offset..]
                .chars()
                .nth(1)
                .is_some_and(is_identifier_part);
        if character {
            self.take_half_count(1);
        }
        Ok(Token::Text { value, character })
    }

    fn date(&mut self) -> Result<Token, String> {
        let rest = &self.source[self.offset..];
        let end = rest
            .char_indices()
            .skip(1)
            .find(|&(_, c)| half(c) == '#' || is_newline(c))
            .filter(|&(_, c)| !is_newline(c))
            .ok_or("Unterminated date literal")?;
        self.offset += end.0 + end.1.len_utf8();
        Ok(Token::Date)
    }

    fn punctuation(&mut self) -> Result<Token, String> {
        let rest: String = self.source[self.offset..]
            .chars()
            .take(2)
            .map(half)
            .collect();
        let symbol = PUNCTUATION
            .into_iter()
            .find(|p| rest.starts_with(p))
            .ok_or("Unexpected character in a conditional compilation directive")?;
        self.offset += self.source[self.offset..]
            .chars()
            .take(symbol.len())
            .map(char::len_utf8)
            .sum::<usize>();
        Ok(Token::Punctuation(symbol))
    }
}

fn starts_number(c: char, next: Option<char>) -> bool {
    let next = |accept: fn(char) -> bool| next.is_some_and(accept);
    c.is_ascii_digit()
        || (c == '.' && next(|c| c.is_ascii_digit()))
        || (c == '&' && next(|c| "hob".contains(c.to_ascii_lowercase())))
}

/// Width of `_`, trailing whitespace, an optional comment and the line break, if `text` continues the line.
fn continuation(text: &str) -> Option<usize> {
    let after = text.strip_prefix(|c| half(c) == '_')?;
    if after.starts_with(is_identifier_part) {
        return None;
    }
    let after = after.trim_start_matches(is_space);
    let comment = if after.starts_with(|c| is_apostrophe(half(c))) {
        after.find(is_newline).unwrap_or(after.len())
    } else {
        0
    };
    let after = &after[comment..];
    let newline = after.chars().next().filter(|&c| is_newline(c))?;
    let width = newline.len_utf8() + usize::from(after.starts_with("\r\n"));
    Some(text.len() - after.len() + width)
}

fn starts_rem(text: &str) -> bool {
    let mut chars = text.chars().map(half);
    chars
        .by_ref()
        .take(3)
        .collect::<String>()
        .eq_ignore_ascii_case("rem")
        && !text.chars().nth(3).is_some_and(is_identifier_part)
}

/// Maps full-width ASCII forms to ASCII, which Visual Basic treats as equivalent.
pub(super) fn half(c: char) -> char {
    match c {
        '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0).unwrap(),
        _ => c,
    }
}

/// The comparison key of a name: Visual Basic names ignore case and character width.
pub(super) fn fold(name: &str) -> String {
    name.chars()
        .map(half)
        .flat_map(char::to_lowercase)
        .collect()
}

pub(super) fn is_newline(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

pub(super) fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\u{feff}') || get_general_category(c) == SpaceSeparator
}

pub(super) fn is_quote(c: char) -> bool {
    matches!(c, '"' | '\u{201c}' | '\u{201d}' | '\u{ff02}')
}

pub(super) fn is_apostrophe(c: char) -> bool {
    matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{ff07}')
}

fn is_letter(c: char) -> bool {
    matches!(
        get_general_category(c),
        UppercaseLetter
            | LowercaseLetter
            | TitlecaseLetter
            | ModifierLetter
            | OtherLetter
            | LetterNumber
    )
}

pub(super) fn is_identifier_part(c: char) -> bool {
    is_letter(c)
        || matches!(
            get_general_category(c),
            DecimalNumber | ConnectorPunctuation | NonspacingMark | SpacingMark | Format
        )
}

/// A letter, or `_` followed by an identifier character.
pub(super) fn is_identifier_start(text: &str) -> bool {
    let mut chars = text.chars();
    match chars.next() {
        Some(c) if is_letter(c) => true,
        Some(c) if half(c) == '_' => chars.next().is_some_and(is_identifier_part),
        _ => false,
    }
}
