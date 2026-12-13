//! Constant values, conversions and unary operators of Visual Basic conditional compilation.
//! Values whose result the selector does not model exactly (Single, Decimal, Date, Object and
//! conversions of numbers and Booleans to or from strings) are errors.

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Value {
    Nothing,
    Boolean(bool),
    Integral(i128, Integral),
    Double(f64),
    Char(char),
    String(String),
}

/// Integral types, ordered by `bits`, then signed before unsigned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Integral {
    SByte,
    Byte,
    Short,
    UShort,
    Integer,
    UInteger,
    Long,
    ULong,
}

impl Integral {
    pub(super) fn bits(self) -> u32 {
        match self {
            Self::SByte | Self::Byte => 8,
            Self::Short | Self::UShort => 16,
            Self::Integer | Self::UInteger => 32,
            Self::Long | Self::ULong => 64,
        }
    }

    pub(super) fn signed(self) -> bool {
        matches!(self, Self::SByte | Self::Short | Self::Integer | Self::Long)
    }

    fn with(bits: u32, signed: bool) -> Result<Self, String> {
        Ok(match (bits, signed) {
            (8, true) => Self::SByte,
            (8, false) => Self::Byte,
            (16, true) => Self::Short,
            (16, false) => Self::UShort,
            (32, true) => Self::Integer,
            (32, false) => Self::UInteger,
            (64, true) => Self::Long,
            (64, false) => Self::ULong,
            _ => return Err(UNSUPPORTED_DECIMAL.into()),
        })
    }

    pub(super) fn range(self) -> (i128, i128) {
        let bits = self.bits();
        if self.signed() {
            (-(1 << (bits - 1)), (1 << (bits - 1)) - 1)
        } else {
            (0, (1 << bits) - 1)
        }
    }

    pub(super) fn checked(self, value: i128) -> Result<Value, String> {
        let (min, max) = self.range();
        if value < min || value > max {
            return Err("Constant expression overflow".into());
        }
        Ok(Value::Integral(value, self))
    }

    /// The type of an operation on two integral operands.
    pub(super) fn promote(self, other: Self) -> Result<Self, String> {
        if self.signed() == other.signed() {
            return Ok(if self.bits() >= other.bits() {
                self
            } else {
                other
            });
        }
        let (signed, unsigned) = if self.signed() {
            (self, other)
        } else {
            (other, self)
        };
        if signed.bits() > unsigned.bits() {
            Ok(signed)
        } else {
            Self::with(unsigned.bits() * 2, true)
        }
    }
}

const UNSUPPORTED_DECIMAL: &str = "Decimal values are not supported in conditional compilation";

/// Target types of conversions.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Type {
    Boolean,
    Integral(Integral),
    Double,
    Char,
    String,
    Object,
}

impl Type {
    pub(super) fn named(name: &str) -> Result<Self, String> {
        Ok(match name {
            "boolean" => Self::Boolean,
            "sbyte" => Self::Integral(Integral::SByte),
            "byte" => Self::Integral(Integral::Byte),
            "short" => Self::Integral(Integral::Short),
            "ushort" => Self::Integral(Integral::UShort),
            "integer" => Self::Integral(Integral::Integer),
            "uinteger" => Self::Integral(Integral::UInteger),
            "long" => Self::Integral(Integral::Long),
            "ulong" => Self::Integral(Integral::ULong),
            "double" => Self::Double,
            "char" => Self::Char,
            "string" => Self::String,
            "object" => Self::Object,
            _ => return Err(format!("Unsupported conversion target type: {name}")),
        })
    }

    /// The target of a `CBool`-style conversion function, if `name` is one.
    // code-gauge-allow functionNcss -- one lookup table of the conversion functions
    pub(super) fn of_function(name: &str) -> Option<Result<Self, String>> {
        Some(Ok(match name {
            "cbool" => Self::Boolean,
            "csbyte" => Self::Integral(Integral::SByte),
            "cbyte" => Self::Integral(Integral::Byte),
            "cshort" => Self::Integral(Integral::Short),
            "cushort" => Self::Integral(Integral::UShort),
            "cint" => Self::Integral(Integral::Integer),
            "cuint" => Self::Integral(Integral::UInteger),
            "clng" => Self::Integral(Integral::Long),
            "culng" => Self::Integral(Integral::ULong),
            "cdbl" => Self::Double,
            "cchar" => Self::Char,
            "cstr" => Self::String,
            "cobj" => Self::Object,
            "csng" | "cdec" | "cdate" => {
                return Some(Err(format!("Unsupported conversion: {name}")));
            }
            _ => return None,
        }))
    }
}

/// Bounds every string value, so neither `#Const A = A & A` (doubling per line) nor copies of a
/// long literal (`#Const B = A` per line) make memory grow faster than the input.
const MAX_STRING: usize = 1024;

impl Value {
    pub(super) fn string(text: String) -> Result<Self, String> {
        if text.len() > MAX_STRING {
            return Err(format!(
                "Conditional compilation strings longer than {MAX_STRING} bytes are not supported"
            ));
        }
        Ok(Self::String(text))
    }

    pub(super) fn type_of(&self) -> Option<Type> {
        Some(match self {
            Self::Nothing => return None,
            Self::Boolean(_) => Type::Boolean,
            Self::Integral(_, t) => Type::Integral(*t),
            Self::Double(_) => Type::Double,
            Self::Char(_) => Type::Char,
            Self::String(_) => Type::String,
        })
    }

    /// The value of an `#If` or `#ElseIf` condition.
    pub(super) fn truth(&self) -> Result<bool, String> {
        match self.convert(Type::Boolean)? {
            Self::Boolean(value) => Ok(value),
            _ => unreachable!(),
        }
    }

    // code-gauge-allow functionNcss -- each arm is one source and target type pair of the conversion table
    pub(super) fn convert(&self, target: Type) -> Result<Self, String> {
        match (self, target) {
            (_, Type::Object) => Err("Conversion to Object is not a constant expression".into()),
            (Self::Nothing, _) => Ok(default(target)),
            (value, target) if value.type_of() == Some(target) => Ok(value.clone()),
            (Self::Boolean(b), Type::Integral(t)) => {
                let max = t.range().1;
                Ok(Self::Integral(
                    if !*b {
                        0
                    } else if t.signed() {
                        -1
                    } else {
                        max
                    },
                    t,
                ))
            }
            (Self::Boolean(b), Type::Double) => Ok(Self::Double(if *b { -1.0 } else { 0.0 })),
            (Self::Integral(n, _), Type::Boolean) => Ok(Self::Boolean(*n != 0)),
            (Self::Double(d), Type::Boolean) => Ok(Self::Boolean(*d != 0.0)),
            (Self::Integral(n, _), Type::Integral(t)) => t.checked(*n),
            (Self::Integral(n, _), Type::Double) => Ok(Self::Double(*n as f64)),
            (Self::Double(d), Type::Integral(t)) => t.checked(round_half_even(*d)?),
            (Self::Char(c), Type::String) => Ok(Self::String(c.to_string())),
            (Self::String(s), Type::Char) => {
                let mut chars = s.chars();
                match (chars.next(), chars.next()) {
                    (Some(c), None) if c.len_utf16() == 1 => Ok(Self::Char(c)),
                    _ => Err(
                        "A Char must be one UTF-16 code unit from a one-character string".into(),
                    ),
                }
            }
            _ => Err(format!(
                "Cannot convert {} to {target:?} in conditional compilation",
                self.describe()
            )),
        }
    }

    pub(super) fn describe(&self) -> &'static str {
        match self {
            Self::Nothing => "Nothing",
            Self::Boolean(_) => "Boolean",
            Self::Integral(..) => "an integral value",
            Self::Double(_) => "Double",
            Self::Char(_) => "Char",
            Self::String(_) => "String",
        }
    }

    pub(super) fn direct_cast(&self, target: Type) -> Result<Self, String> {
        match self.type_of() {
            None => self.convert(target),
            Some(source) if source == target => Ok(self.clone()),
            _ => Err("DirectCast requires the operand to have the target type".into()),
        }
    }

    pub(super) fn negate(&self) -> Result<Self, String> {
        match self {
            Self::Double(d) => Ok(Self::Double(-d)),
            _ => {
                let (n, t) = self.unary_integral()?;
                t.checked(-n)
            }
        }
    }

    pub(super) fn plus(&self) -> Result<Self, String> {
        match self {
            Self::Nothing | Self::Double(_) => Ok(self.clone()),
            _ => {
                let (n, t) = self.unary_integral()?;
                t.checked(n)
            }
        }
    }

    pub(super) fn not(&self) -> Result<Self, String> {
        match self {
            Self::Boolean(b) => Ok(Self::Boolean(!b)),
            Self::Nothing => Ok(Self::Integral(-1, Integral::Integer)),
            Self::Integral(n, t) => Ok(Self::Integral(wrap(!n, *t), *t)),
            _ => Err(format!("Not is not defined for {}", self.describe())),
        }
    }

    /// Operand type of unary `-` and `+`: Boolean is Short, Byte widens to Short and UShort to Integer.
    fn unary_integral(&self) -> Result<(i128, Integral), String> {
        let t = match self {
            Self::Nothing => Integral::Integer,
            Self::Boolean(_) => Integral::Short,
            Self::Integral(_, t) if t.signed() => *t,
            Self::Integral(_, t) => Integral::with(t.bits() * 2, true)?,
            _ => {
                return Err(format!(
                    "Unary arithmetic is not defined for {}",
                    self.describe()
                ));
            }
        };
        match self.convert(Type::Integral(t))? {
            Self::Integral(n, t) => Ok((n, t)),
            _ => unreachable!(),
        }
    }
}

fn default(target: Type) -> Value {
    match target {
        Type::Boolean => Value::Boolean(false),
        Type::Integral(t) => Value::Integral(0, t),
        Type::Double => Value::Double(0.0),
        Type::Char => Value::Char('\0'),
        Type::String | Type::Object => Value::Nothing,
    }
}

fn round_half_even(d: f64) -> Result<i128, String> {
    if !d.is_finite() || d.abs() >= 1e20 {
        return Err("Constant expression overflow".into());
    }
    Ok(d.round_ties_even() as i128)
}

/// Keeps the low `bits` of `n` as a value of type `t`.
pub(super) fn wrap(n: i128, t: Integral) -> i128 {
    let bits = t.bits();
    let low = n & ((1i128 << bits) - 1);
    if t.signed() && low >= 1 << (bits - 1) {
        low - (1 << bits)
    } else {
        low
    }
}
