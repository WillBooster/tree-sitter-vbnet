use super::lexer::{Lexer, Spanned, Token, fold, half, is_space};
use super::line_at;
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    If,
    ElseIf,
    Else,
    EndIf,
    Const,
}

impl std::fmt::Display for Kind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::If => "#If",
            Self::ElseIf => "#ElseIf",
            Self::Else => "#Else",
            Self::EndIf => "#End If",
            Self::Const => "#Const",
        })
    }
}

pub(super) struct Directive {
    pub kind: Kind,
    /// Tokens after the keyword, without a trailing `Then`.
    pub tokens: Vec<Spanned>,
    /// From the start of the first physical line to the end of the last, excluding its line terminator.
    pub extent: Range<usize>,
    /// The start of the line after the directive.
    pub next: usize,
}

pub(super) enum Line {
    Conditional(Directive),
    /// `#Region`, `#ExternalSource`, `#Disable Warning` and other directives the selector keeps.
    Other,
    Code,
}

/// Classifies the line at `start`, which begins with `#` after whitespace.
pub(super) fn read(source: &str, start: usize) -> Result<Line, String> {
    let line = line_at(source, start).0;
    let hash = line.len() - line.trim_start_matches(is_space).len();
    let mut lexer = Lexer::new(
        source,
        start + hash + line[hash..].chars().next().unwrap().len_utf8(),
    );
    let Ok(Some(first)) = lexer.next() else {
        return Ok(Line::Code);
    };
    let Token::Word {
        name,
        bracketed: false,
    } = &first.token
    else {
        return Ok(Line::Code);
    };
    let mut tokens = Vec::new();
    let Some(kind) = keyword(name, &mut lexer, &mut tokens)? else {
        return Ok(Line::Other);
    };
    while let Some(token) = lexer.next()? {
        tokens.push(token);
    }
    validate(kind, &mut tokens)?;
    let (rest, next) = line_at(source, lexer.offset);
    Ok(Line::Conditional(Directive {
        kind,
        tokens,
        extent: start..lexer.offset + rest.len(),
        next,
    }))
}

/// The conditional directive that `name` and the token after it begin, or `None` for another directive.
fn keyword(
    name: &str,
    lexer: &mut Lexer,
    tokens: &mut Vec<Spanned>,
) -> Result<Option<Kind>, String> {
    Ok(Some(match fold(name).as_str() {
        "if" => Kind::If,
        "elseif" => Kind::ElseIf,
        "const" => Kind::Const,
        "endif" => return Err("Use #End If instead of #EndIf".into()),
        keyword @ ("else" | "end") => match (keyword, lexer.next()?) {
            ("else", Some(t)) if t.token.is_keyword("if") => Kind::ElseIf,
            ("else", second) => {
                tokens.extend(second);
                Kind::Else
            }
            (_, Some(t)) if t.token.is_keyword("if") => Kind::EndIf,
            _ => return Ok(None),
        },
        _ => return Ok(None),
    }))
}

/// Drops the optional `Then` and checks that only `#If`, `#ElseIf` and `#Const` have an argument.
fn validate(kind: Kind, tokens: &mut Vec<Spanned>) -> Result<(), String> {
    if matches!(kind, Kind::If | Kind::ElseIf)
        && tokens.last().is_some_and(|t| t.token.is_keyword("then"))
    {
        tokens.pop();
    }
    match (matches!(kind, Kind::Else | Kind::EndIf), tokens.is_empty()) {
        (false, true) => Err("Expected an expression".into()),
        (true, false) => Err("Unexpected text after the directive".into()),
        _ => Ok(()),
    }
}

pub(super) fn is_hash(line: &str) -> bool {
    line.trim_start_matches(is_space)
        .starts_with(|c| half(c) == '#')
}
