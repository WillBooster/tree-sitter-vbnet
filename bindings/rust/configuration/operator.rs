//! Binary operators and `If` of Visual Basic conditional compilation, following the compiler's
//! constant evaluation: a `Nothing` operand takes the other operand's type, and strings compare ordinally.

use super::value::{Integral, Type, Value, wrap};
use std::cmp::Ordering;

pub(super) fn binary(operator: &str, left: &Value, right: &Value) -> Result<Value, String> {
    match operator {
        "&" => concatenate(left, right),
        "andalso" => Ok(Value::Boolean(left.truth()? && right.truth()?)),
        "orelse" => Ok(Value::Boolean(left.truth()? || right.truth()?)),
        "=" | "<>" | "<" | ">" | "<=" | ">=" => compare(operator, left, right),
        "and" | "or" | "xor" => logical(operator, left, right),
        "<<" | ">>" => shift(operator, left, right),
        "+" if is_text(left)
            && is_text(right)
            && (left, right) != (&Value::Nothing, &Value::Nothing) =>
        {
            concatenate(left, right)
        }
        "/" | "^" => {
            let (a, b) = (double(left)?, double(right)?);
            if operator == "/" && b == 0.0 {
                return Err(DIVISION_BY_ZERO.into());
            }
            finite(if operator == "/" { a / b } else { a.powf(b) })
        }
        _ => arithmetic(operator, left, right),
    }
}

/// Bounds the bytes of a concatenation, since `#Const A = A & A` doubles a string on every line.
const MAX_STRING: usize = 1024;

fn concatenate(left: &Value, right: &Value) -> Result<Value, String> {
    let (left, right) = (text(left)?, text(right)?);
    if left.len() + right.len() > MAX_STRING {
        return Err(format!(
            "Conditional compilation strings longer than {MAX_STRING} bytes are not supported"
        ));
    }
    Ok(Value::String(left + &right))
}

fn is_text(value: &Value) -> bool {
    matches!(value, Value::String(_) | Value::Char(_) | Value::Nothing)
}

fn text(value: &Value) -> Result<String, String> {
    match value {
        Value::Nothing => Ok(String::new()),
        Value::String(s) => Ok(s.clone()),
        Value::Char(c) => Ok(c.to_string()),
        _ => Err(format!(
            "Converting {} to String is not supported in conditional compilation",
            value.describe()
        )),
    }
}

fn double(value: &Value) -> Result<f64, String> {
    match value.convert(Type::Double)? {
        Value::Double(d) => Ok(d),
        _ => unreachable!(),
    }
}

fn finite(d: f64) -> Result<Value, String> {
    if d.is_finite() {
        Ok(Value::Double(d))
    } else {
        Err("Constant expression overflow".into())
    }
}

/// The common numeric type of a binary arithmetic, comparison or logical operation.
fn numeric(left: &Value, right: &Value) -> Result<Type, String> {
    let kind = |value: &Value| match value {
        Value::Nothing => Ok(None),
        Value::Boolean(_) => Ok(Some(Type::Boolean)),
        Value::Integral(_, t) => Ok(Some(Type::Integral(*t))),
        Value::Double(_) => Ok(Some(Type::Double)),
        _ => Err(format!(
            "Numeric operators are not defined for {} in conditional compilation",
            value.describe()
        )),
    };
    let integral = |t: Type| match t {
        Type::Integral(t) => t,
        _ => Integral::SByte,
    };
    Ok(match (kind(left)?, kind(right)?) {
        (None, None) => Type::Integral(Integral::Integer),
        (Some(t), None) | (None, Some(t)) => t,
        (Some(Type::Double), _) | (_, Some(Type::Double)) => Type::Double,
        (Some(Type::Boolean), Some(Type::Boolean)) => Type::Boolean,
        (Some(a), Some(b)) => Type::Integral(integral(a).promote(integral(b))?),
    })
}

fn integral_operands(t: Integral, left: &Value, right: &Value) -> Result<(i128, i128), String> {
    match (
        left.convert(Type::Integral(t))?,
        right.convert(Type::Integral(t))?,
    ) {
        (Value::Integral(a, _), Value::Integral(b, _)) => Ok((a, b)),
        _ => unreachable!(),
    }
}

/// `+`, `-`, `*`, `\\` and `Mod`.
fn arithmetic(operator: &str, left: &Value, right: &Value) -> Result<Value, String> {
    let t = match numeric(left, right)? {
        Type::Boolean => Integral::Short,
        Type::Double if operator == "\\" => Integral::Long,
        Type::Double => return floating(operator, double(left)?, double(right)?),
        Type::Integral(t) => t,
        _ => unreachable!(),
    };
    let (a, b) = integral_operands(t, left, right)?;
    if matches!(operator, "\\" | "mod") && b == 0 {
        return Err(DIVISION_BY_ZERO.into());
    }
    // A product of two 64-bit operands can exceed i128.
    let product = || a.checked_mul(b).ok_or("Constant expression overflow");
    t.checked(match operator {
        "+" => a + b,
        "-" => a - b,
        "*" => product()?,
        "\\" => a / b,
        "mod" => a % b,
        _ => unreachable!(),
    })
}

fn floating(operator: &str, a: f64, b: f64) -> Result<Value, String> {
    if operator == "mod" && b == 0.0 {
        return Err(DIVISION_BY_ZERO.into());
    }
    finite(match operator {
        "+" => a + b,
        "-" => a - b,
        "*" => a * b,
        _ => a % b,
    })
}

const DIVISION_BY_ZERO: &str = "Division by zero in a constant expression";

fn logical(operator: &str, left: &Value, right: &Value) -> Result<Value, String> {
    let t = match numeric(left, right)? {
        Type::Boolean => {
            let (a, b) = (left.truth()?, right.truth()?);
            return Ok(Value::Boolean(match operator {
                "and" => a && b,
                "or" => a || b,
                _ => a != b,
            }));
        }
        Type::Integral(t) => t,
        _ => {
            return Err(
                "Logical operators on Double are not supported in conditional compilation".into(),
            );
        }
    };
    let (a, b) = integral_operands(t, left, right)?;
    Ok(Value::Integral(
        wrap(
            match operator {
                "and" => a & b,
                "or" => a | b,
                _ => a ^ b,
            },
            t,
        ),
        t,
    ))
}

fn shift(operator: &str, left: &Value, right: &Value) -> Result<Value, String> {
    let t = match left {
        Value::Nothing => Integral::Integer,
        Value::Boolean(_) => Integral::Short,
        Value::Integral(_, t) => *t,
        _ => {
            return Err(format!(
                "Shift operators are not defined for {}",
                left.describe()
            ));
        }
    };
    let (Value::Integral(n, _), Value::Integral(count, _)) = (
        left.convert(Type::Integral(t))?,
        right.convert(Type::Integral(Integral::Integer))?,
    ) else {
        unreachable!()
    };
    let count = count & i128::from(t.bits() - 1);
    Ok(Value::Integral(
        if operator == "<<" {
            wrap(n << count, t)
        } else {
            n >> count
        },
        t,
    ))
}

fn compare(operator: &str, left: &Value, right: &Value) -> Result<Value, String> {
    let ordering = match (left, right) {
        (Value::Char(a), Value::Char(b)) => a.cmp(b),
        (Value::String(_) | Value::Char(_), _) | (_, Value::String(_) | Value::Char(_)) => {
            if !(is_text(left) && is_text(right)) {
                return Err("Comparing a string with another type is not supported in conditional compilation".into());
            }
            // Option Compare Text does not apply to conditional compilation.
            text(left)?.encode_utf16().cmp(text(right)?.encode_utf16())
        }
        _ => numeric_ordering(left, right)?,
    };
    Ok(Value::Boolean(match operator {
        "=" => ordering == Ordering::Equal,
        "<>" => ordering != Ordering::Equal,
        "<" => ordering == Ordering::Less,
        ">" => ordering == Ordering::Greater,
        "<=" => ordering != Ordering::Greater,
        _ => ordering != Ordering::Less,
    }))
}

/// Booleans compare as numbers, so `True < False`.
fn numeric_ordering(left: &Value, right: &Value) -> Result<Ordering, String> {
    let t = match numeric(left, right)? {
        Type::Double => {
            return double(left)?
                .partial_cmp(&double(right)?)
                .ok_or_else(|| "Invalid comparison".into());
        }
        Type::Integral(t) => t,
        _ => Integral::Short,
    };
    let (a, b) = integral_operands(t, left, right)?;
    Ok(a.cmp(&b))
}

/// The result of `If(condition, whenTrue, whenFalse)`, converted to the type both branches widen to.
pub(super) fn choose(chosen: &Value, other: &Value) -> Result<Value, String> {
    let (Some(a), Some(b)) = (chosen.type_of(), other.type_of()) else {
        return match other.type_of() {
            Some(t) => chosen.convert(t),
            None => Ok(chosen.clone()),
        };
    };
    if a == b || widens(b, a) {
        Ok(chosen.clone())
    } else if widens(a, b) {
        chosen.convert(b)
    } else {
        Err("The branches of If have no common type".into())
    }
}

fn widens(from: Type, to: Type) -> bool {
    match (from, to) {
        (Type::Integral(a), Type::Integral(b)) => {
            let ((amin, amax), (bmin, bmax)) = (a.range(), b.range());
            bmin <= amin && amax <= bmax
        }
        (Type::Integral(_), Type::Double) | (Type::Char, Type::String) => true,
        _ => false,
    }
}
