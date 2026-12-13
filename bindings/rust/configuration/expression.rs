use super::lexer::{Spanned, Token, fold};
use super::operator::{binary, choose};
use super::value::{Integral, Type, Value};

/// Evaluates a conditional compilation expression. `lookup` receives each constant name as written.
pub(super) fn evaluate(
    tokens: &[Spanned],
    lookup: &mut dyn FnMut(&str) -> Value,
) -> Result<Value, String> {
    let mut parser = Parser {
        tokens,
        index: 0,
        depth: 0,
        lookup,
    };
    let value = parser.expression(0)?;
    if parser.index < tokens.len() {
        return Err(INVALID.into());
    }
    Ok(value)
}

const INVALID: &str = "Invalid conditional compilation expression";

struct Parser<'t, 'f> {
    tokens: &'t [Spanned],
    index: usize,
    depth: usize,
    lookup: &'f mut dyn FnMut(&str) -> Value,
}

/// Bounds the recursion over nested operands so the stack, including a Wasm one, cannot overflow.
const MAX_DEPTH: usize = 256;

impl Parser<'_, '_> {
    fn expression(&mut self, minimum: u8) -> Result<Value, String> {
        if self.depth == MAX_DEPTH {
            return Err("Conditional compilation expression is nested too deeply".into());
        }
        self.depth += 1;
        let value = self.operations(minimum);
        self.depth -= 1;
        value
    }

    fn operations(&mut self, minimum: u8) -> Result<Value, String> {
        let mut left = self.prefix()?;
        while let Some((operator, precedence)) = self.peek().and_then(binary_operator) {
            if precedence < minimum {
                break;
            }
            self.index += 1;
            let right = self.expression(precedence + 1)?;
            left = binary(&operator, &left, &right)?;
        }
        Ok(left)
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.index).map(|t| &t.token)
    }

    fn advance(&mut self) -> Result<&Token, String> {
        let token = self.tokens.get(self.index).ok_or(INVALID)?;
        self.index += 1;
        Ok(&token.token)
    }

    fn expect(&mut self, punctuation: &str) -> Result<(), String> {
        match self.advance()? {
            Token::Punctuation(p) if *p == punctuation => Ok(()),
            _ => Err(format!(
                "Expected '{punctuation}' in a conditional compilation expression"
            )),
        }
    }

    fn prefix(&mut self) -> Result<Value, String> {
        match self.advance()?.clone() {
            Token::Punctuation("(") => {
                let value = self.expression(0)?;
                self.expect(")")?;
                Ok(value)
            }
            Token::Punctuation("-") => self.expression(UNARY)?.negate(),
            Token::Punctuation("+") => self.expression(UNARY)?.plus(),
            Token::Number(text) => number(&text),
            Token::Text {
                value,
                character: false,
            } => Ok(Value::String(value)),
            Token::Text {
                value,
                character: true,
            } => character(&value),
            Token::Word {
                name,
                bracketed: true,
            } => Ok((self.lookup)(&name)),
            Token::Word { name, .. } => self.word(&name),
            Token::Date => Err("Date values are not supported in conditional compilation".into()),
            Token::Punctuation(_) => Err(INVALID.into()),
        }
    }

    fn word(&mut self, name: &str) -> Result<Value, String> {
        let key = fold(name);
        if let Some(target) = Type::of_function(&key) {
            let target = target?;
            self.expect("(")?;
            let value = self.expression(0)?;
            self.expect(")")?;
            return value.convert(target);
        }
        match key.as_str() {
            "true" => Ok(Value::Boolean(true)),
            "false" => Ok(Value::Boolean(false)),
            "nothing" => Ok(Value::Nothing),
            "not" => self.expression(NOT)?.not(),
            "if" => self.conditional(),
            "ctype" => {
                let (value, target) = self.cast()?;
                value.convert(target)
            }
            "directcast" => {
                let (value, target) = self.cast()?;
                value.direct_cast(target)
            }
            _ if RESERVED.contains(&key.as_str()) => Err(format!(
                "'{name}' is not supported in a conditional compilation expression"
            )),
            _ => Ok((self.lookup)(name)),
        }
    }

    /// The `(expression, Type)` arguments of `CType` and `DirectCast`.
    fn cast(&mut self) -> Result<(Value, Type), String> {
        self.expect("(")?;
        let value = self.expression(0)?;
        self.expect(",")?;
        let target = match self.advance()? {
            Token::Word {
                name,
                bracketed: false,
            } => Type::named(&fold(name))?,
            _ => return Err("Expected a type name".into()),
        };
        self.expect(")")?;
        Ok((value, target))
    }

    fn conditional(&mut self) -> Result<Value, String> {
        self.expect("(")?;
        let mut arguments = vec![self.expression(0)?];
        while self.peek() == Some(&Token::Punctuation(",")) {
            self.index += 1;
            arguments.push(self.expression(0)?);
        }
        self.expect(")")?;
        match arguments.as_slice() {
            [first, second] => match first {
                Value::Nothing => Ok(second.clone()),
                Value::String(_) => Ok(first.clone()),
                _ => Err("The first operand of a two-argument If must be a reference".into()),
            },
            [condition, yes, no] => {
                if condition.truth()? {
                    choose(yes, no)
                } else {
                    choose(no, yes)
                }
            }
            _ => Err("If takes two or three arguments".into()),
        }
    }
}

const NOT: u8 = 4;
const UNARY: u8 = 13;

/// Visual Basic operator precedence, lowest first. All binary operators associate to the left.
// code-gauge-allow functionNcss -- one lookup table of the precedence levels
fn binary_operator(token: &Token) -> Option<(String, u8)> {
    let operator = match token {
        Token::Punctuation(p) => (*p).to_owned(),
        Token::Word {
            name,
            bracketed: false,
        } => fold(name),
        _ => return None,
    };
    let precedence = match operator.as_str() {
        "xor" => 1,
        "or" | "orelse" => 2,
        "and" | "andalso" => 3,
        "=" | "<>" | "<" | ">" | "<=" | ">=" => 5,
        "<<" | ">>" => 6,
        "&" => 7,
        "+" | "-" => 8,
        "mod" => 9,
        "\\" => 10,
        "*" | "/" => 11,
        "^" => 14,
        _ => return None,
    };
    Some((operator, precedence))
}

fn character(value: &str) -> Result<Value, String> {
    let mut chars = value.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if c.len_utf16() == 1 => Ok(Value::Char(c)),
        _ => Err("A character literal must contain one UTF-16 code unit".into()),
    }
}

fn number(text: &str) -> Result<Value, String> {
    let text = text.replace('_', "");
    let value = match text.strip_prefix('&') {
        Some(rest) => radix_literal(rest),
        None => decimal_literal(&text),
    };
    value.ok_or_else(|| format!("Invalid or unsupported numeric literal: {text}"))?
}

/// A hexadecimal, octal or binary literal after `&`.
fn radix_literal(rest: &str) -> Option<Result<Value, String>> {
    let radix = match rest.chars().next()?.to_ascii_lowercase() {
        'h' => 16,
        'o' => 8,
        _ => 2,
    };
    let rest = &rest[1..];
    let split = rest
        .find(|c: char| !c.is_digit(radix))
        .unwrap_or(rest.len());
    let (digits, suffix) = rest.split_at(split);
    let bits = u128::from_str_radix(digits, radix).ok()?;
    let t = match integral_suffix(suffix)? {
        Some(t) => t,
        None if bits <= u128::from(u32::MAX) => Integral::Integer,
        None => Integral::Long,
    };
    reinterpret(bits, t).map(Ok)
}

/// `None` for an invalid literal or one of type Single or Decimal.
fn decimal_literal(text: &str) -> Option<Result<Value, String>> {
    let split = text
        .find(|c: char| !(c.is_ascii_digit() || ".eE+-".contains(c)))
        .unwrap_or(text.len());
    let (body, suffix) = text.split_at(split);
    let suffix = suffix.to_ascii_lowercase();
    if matches!(suffix.as_str(), "r" | "#") || body.contains(['.', 'e', 'E']) {
        let value: f64 = body.parse().ok()?;
        return (matches!(suffix.as_str(), "" | "r" | "#") && value.is_finite())
            .then_some(Ok(Value::Double(value)));
    }
    let value: i128 = body.parse().ok()?;
    Some(match integral_suffix(&suffix)? {
        Some(t) => t.checked(value),
        None if value <= i128::from(i32::MAX) => Ok(Value::Integral(value, Integral::Integer)),
        None => Integral::Long.checked(value),
    })
}

/// `Some(None)` for no suffix, `None` for an invalid one.
fn integral_suffix(suffix: &str) -> Option<Option<Integral>> {
    Some(Some(match suffix.to_ascii_lowercase().as_str() {
        "" => return Some(None),
        "s" => Integral::Short,
        "us" => Integral::UShort,
        "i" | "%" => Integral::Integer,
        "ui" => Integral::UInteger,
        "l" | "&" => Integral::Long,
        "ul" => Integral::ULong,
        _ => return None,
    }))
}

/// Hexadecimal, octal and binary literals give the bits of the value, so `&HFFFFFFFF` is -1.
fn reinterpret(bits: u128, t: Integral) -> Option<Value> {
    let unsigned = match t {
        Integral::Short | Integral::UShort => 16,
        Integral::Integer | Integral::UInteger => 32,
        Integral::Long | Integral::ULong => 64,
        Integral::SByte | Integral::Byte => 8,
    };
    if bits >= 1 << unsigned {
        return None;
    }
    let bits = bits as i128;
    let signed = matches!(
        t,
        Integral::Short | Integral::Integer | Integral::Long | Integral::SByte
    );
    let value = if signed && bits >= 1 << (unsigned - 1) {
        bits - (1 << unsigned)
    } else {
        bits
    };
    Some(Value::Integral(value, t))
}

/// Reserved words that cannot name a conditional constant without brackets.
pub(super) const RESERVED: &[&str] = &[
    "addhandler",
    "addressof",
    "alias",
    "and",
    "andalso",
    "as",
    "boolean",
    "byref",
    "byte",
    "byval",
    "call",
    "case",
    "catch",
    "cbool",
    "cbyte",
    "cchar",
    "cdate",
    "cdbl",
    "cdec",
    "char",
    "cint",
    "class",
    "clng",
    "cobj",
    "const",
    "continue",
    "csbyte",
    "cshort",
    "csng",
    "cstr",
    "ctype",
    "cuint",
    "culng",
    "cushort",
    "date",
    "decimal",
    "declare",
    "default",
    "delegate",
    "dim",
    "directcast",
    "do",
    "double",
    "each",
    "else",
    "elseif",
    "end",
    "endif",
    "enum",
    "erase",
    "error",
    "event",
    "exit",
    "false",
    "finally",
    "for",
    "friend",
    "function",
    "get",
    "gettype",
    "getxmlnamespace",
    "global",
    "gosub",
    "goto",
    "handles",
    "if",
    "implements",
    "imports",
    "in",
    "inherits",
    "integer",
    "interface",
    "is",
    "isnot",
    "let",
    "lib",
    "like",
    "long",
    "loop",
    "me",
    "mod",
    "module",
    "mustinherit",
    "mustoverride",
    "mybase",
    "myclass",
    "nameof",
    "namespace",
    "narrowing",
    "new",
    "next",
    "not",
    "nothing",
    "notinheritable",
    "notoverridable",
    "object",
    "of",
    "on",
    "operator",
    "option",
    "optional",
    "or",
    "orelse",
    "overloads",
    "overridable",
    "overrides",
    "paramarray",
    "partial",
    "private",
    "property",
    "protected",
    "public",
    "raiseevent",
    "readonly",
    "redim",
    "rem",
    "removehandler",
    "resume",
    "return",
    "sbyte",
    "select",
    "set",
    "shadows",
    "shared",
    "short",
    "single",
    "static",
    "step",
    "stop",
    "string",
    "structure",
    "sub",
    "synclock",
    "then",
    "throw",
    "to",
    "true",
    "try",
    "trycast",
    "typeof",
    "uinteger",
    "ulong",
    "ushort",
    "using",
    "variant",
    "wend",
    "when",
    "while",
    "widening",
    "with",
    "withevents",
    "writeonly",
    "xor",
];
