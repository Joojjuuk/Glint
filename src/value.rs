//! Reading the text of a value of the .glint format, according to the expected type.

use crate::schema::Type;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Num(f64),
    Bool(bool),
    Text(String),
    Color([u8; 3]),
    V3([f64; 3]),
    V2([f64; 2]),
    Range(f64, f64),
    /// Points [time, value, envelope].
    SeqNum(Vec<[f64; 3]>),
    /// Points (time, color).
    SeqColor(Vec<(f64, [u8; 3])>),
    Enum(String),
}

const ERR_NUM: &str = "expected number, e.g.: 3, -0.2 or 0.001";
const ERR_COLOR: &str = "expected color #RRGGBB, e.g.: #7fd4ff";
const ERR_SEQ_NUM: &str = "expected [t:v, t:v~e, ...] or a number, e.g.: [0:3, 0.4:6~1, 1:7]";
const ERR_SEQ_COLOR: &str = "expected [t:#RRGGBB, ...] or a color, e.g.: [0:#FFFFFF, 1:#B48CFF]";

/// Reads `s` (with possible spaces at the ends) as a value of type `ty`.
pub fn parse(ty: &Type, s: &str) -> Result<Value, String> {
    let s = s.trim();
    match ty {
        Type::Number => num(s).map(Value::Num).ok_or_else(|| ERR_NUM.into()),
        Type::Integer => s
            .parse::<i64>()
            .map(|n| Value::Num(n as f64))
            .map_err(|_| "expected integer, e.g.: 4".into()),
        Type::Bool => match s {
            "true" => Ok(Value::Bool(true)),
            "false" => Ok(Value::Bool(false)),
            _ => Err("expected true or false".into()),
        },
        Type::Text => quotes(s)
            .map(|t| Value::Text(t.into()))
            .ok_or_else(|| "expected text in double quotes, e.g.: \"abc\"".into()),
        Type::Content => match quotes(s) {
            Some(t) => Ok(Value::Text(t.into())),
            None if s.starts_with("rbxassetid://") => Ok(Value::Text(s.into())),
            None => Err("expected rbxassetid://ID or text in quotes".into()),
        },
        Type::Color3 => color(s).map(Value::Color).ok_or_else(|| ERR_COLOR.into()),
        Type::Vector3 => match tuple(s).as_deref() {
            Some(&[x, y, z]) => Ok(Value::V3([x, y, z])),
            _ => Err("expected (x, y, z), e.g.: (0, 2.5, -4.5)".into()),
        },
        Type::Vector2 => match tuple(s).as_deref() {
            Some(&[x, y]) => Ok(Value::V2([x, y])),
            _ => Err("expected (x, y), e.g.: (15, 120)".into()),
        },
        Type::NumberRange => range(s),
        Type::NumberSequence => seq_num(s),
        Type::ColorSequence => seq_color(s),
        Type::Enum(_) => {
            if ident(s) {
                Ok(Value::Enum(s.into()))
            } else {
                Err("expected item name (a letter followed by letters or digits), e.g.: Grid4x4".into())
            }
        }
        Type::Other(n) => Err(format!("type {n} is not accepted in .glint yet")),
    }
}

fn num(s: &str) -> Option<f64> {
    s.trim().parse::<f64>().ok().filter(|v| v.is_finite())
}

fn quotes(s: &str) -> Option<&str> {
    s.strip_prefix('"')?.strip_suffix('"')
}

/// `#RRGGBB`, with 6 hexadecimal digits in any case.
fn color(s: &str) -> Option<[u8; 3]> {
    let h = s.trim().strip_prefix('#')?;
    if h.len() != 6 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    Some([channel(0)?, channel(2)?, channel(4)?])
}

/// `(a, b, ...)` with numbers separated by commas.
fn tuple(s: &str) -> Option<Vec<f64>> {
    let inner = s.strip_prefix('(')?.strip_suffix(')')?;
    inner.split(',').map(num).collect()
}

fn ident(s: &str) -> bool {
    let mut c = s.chars();
    c.next().is_some_and(|c| c.is_ascii_alphabetic()) && c.all(|c| c.is_ascii_alphanumeric())
}

/// `a..b` (negatives accepted) or a single number, which becomes `a..a`.
fn range(s: &str) -> Result<Value, String> {
    let (a, b) = match s.split_once("..") {
        Some((a, b)) => (num(a), num(b)),
        None => (num(s), num(s)),
    };
    match (a, b) {
        (Some(a), Some(b)) if a <= b => Ok(Value::Range(a, b)),
        (Some(_), Some(_)) => Err("minimum greater than maximum (use a..b with a <= b)".into()),
        _ => Err("expected a..b or a number, e.g.: -250..-100".into()),
    }
}

fn seq_num(s: &str) -> Result<Value, String> {
    let points: Vec<[f64; 3]> = match s.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
        Some(inner) => inner.split(',').map(point_num).collect::<Result<_, _>>()?,
        None => {
            let v = num(s).ok_or(ERR_SEQ_NUM)?;
            vec![[0., v, 0.], [1., v, 0.]]
        }
    };
    let times: Vec<f64> = points.iter().map(|p| p[0]).collect();
    validate_times(&times)?;
    if points.iter().any(|p| p[2] < 0.) {
        return Err("envelope cannot be negative".into());
    }
    Ok(Value::SeqNum(points))
}

fn point_num(item: &str) -> Result<[f64; 3], String> {
    let (t, rest) = item.split_once(':').ok_or(ERR_SEQ_NUM)?;
    let (v, e) = match rest.split_once('~') {
        Some((v, e)) => (v, num(e).ok_or(ERR_SEQ_NUM)?),
        None => (rest, 0.),
    };
    Ok([num(t).ok_or(ERR_SEQ_NUM)?, num(v).ok_or(ERR_SEQ_NUM)?, e])
}

fn seq_color(s: &str) -> Result<Value, String> {
    let points: Vec<(f64, [u8; 3])> = match s.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
        Some(inner) => inner.split(',').map(point_color).collect::<Result<_, _>>()?,
        None => {
            let c = color(s).ok_or(ERR_SEQ_COLOR)?;
            vec![(0., c), (1., c)]
        }
    };
    let times: Vec<f64> = points.iter().map(|p| p.0).collect();
    validate_times(&times)?;
    Ok(Value::SeqColor(points))
}

fn point_color(item: &str) -> Result<(f64, [u8; 3]), String> {
    let (t, c) = item.split_once(':').ok_or(ERR_SEQ_COLOR)?;
    Ok((num(t).ok_or(ERR_SEQ_COLOR)?, color(c).ok_or(ERR_SEQ_COLOR)?))
}

/// Sequence rules (docs NumberSequence.new, ColorSequence.new and
/// NumberSequenceKeypoint.new, 2026-12-07): from 2 to 20 points, first time 0,
/// last time 1 and times in non-decreasing order.
fn validate_times(times: &[f64]) -> Result<(), String> {
    if !(2..=20).contains(&times.len()) {
        return Err(format!("sequence needs 2 to 20 points, got {}", times.len()));
    }
    if times[0] != 0. {
        return Err("the first time of the sequence must be 0".into());
    }
    if times[times.len() - 1] != 1. {
        return Err("the last time of the sequence must be 1".into());
    }
    if times.windows(2).any(|w| w[1] < w[0]) {
        return Err("sequence times out of order (must be non-decreasing)".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::Type;

    fn ok(ty: Type, s: &str) -> Value {
        parse(&ty, s).unwrap_or_else(|e| panic!("{s:?} should be valid: {e}"))
    }

    fn err(ty: Type, s: &str) {
        assert!(parse(&ty, s).is_err(), "{s:?} should be an error");
    }

    #[test]
    fn number_and_integer() {
        assert_eq!(ok(Type::Number, " -0.2 "), Value::Num(-0.2));
        assert_eq!(ok(Type::Number, "3"), Value::Num(3.));
        err(Type::Number, "abc");
        assert_eq!(ok(Type::Integer, "4"), Value::Num(4.));
        err(Type::Integer, "1.5");
    }

    #[test]
    fn bool_text_content() {
        assert_eq!(ok(Type::Bool, "true"), Value::Bool(true));
        err(Type::Bool, "yes");
        assert_eq!(ok(Type::Text, "\"oi\""), Value::Text("oi".into()));
        err(Type::Text, "oi");
        assert_eq!(ok(Type::Content, "rbxassetid://0"), Value::Text("rbxassetid://0".into()));
        assert_eq!(ok(Type::Content, "\"x\""), Value::Text("x".into()));
        err(Type::Content, "anything");
    }

    #[test]
    fn color() {
        assert_eq!(ok(Type::Color3, "#7fd4ff"), Value::Color([0x7f, 0xd4, 0xff]));
        assert_eq!(ok(Type::Color3, "#FFFFFF"), Value::Color([255, 255, 255]));
        err(Type::Color3, "#GG0000");
        err(Type::Color3, "#FFF");
        err(Type::Color3, "FFFFFF");
    }

    #[test]
    fn vectors() {
        assert_eq!(ok(Type::Vector3, "(0, 2.5, -4.5)"), Value::V3([0., 2.5, -4.5]));
        err(Type::Vector3, "(1,2)");
        err(Type::Vector3, "(1,2,3,4)");
        assert_eq!(ok(Type::Vector2, "(15, 120)"), Value::V2([15., 120.]));
        err(Type::Vector2, "(1,2,3)");
    }

    #[test]
    fn range() {
        assert_eq!(ok(Type::NumberRange, "-250..-100"), Value::Range(-250., -100.));
        assert_eq!(ok(Type::NumberRange, "-360..360"), Value::Range(-360., 360.));
        assert_eq!(ok(Type::NumberRange, "0.3"), Value::Range(0.3, 0.3));
        err(Type::NumberRange, "5..2");
    }

    #[test]
    fn enum_and_other() {
        assert_eq!(ok(Type::Enum("X".into()), "Grid4x4"), Value::Enum("Grid4x4".into()));
        err(Type::Enum("X".into()), "4Grid");
        err(Type::Enum("X".into()), "Grid-4");
        assert_eq!(
            parse(&Type::Other("CFrame".into()), "x"),
            Err("type CFrame is not accepted in .glint yet".into())
        );
    }

    #[test]
    fn number_sequence() {
        assert_eq!(
            ok(Type::NumberSequence, "[0:3, 0.4:6~1, 1:7]"),
            Value::SeqNum(vec![[0., 3., 0.], [0.4, 6., 1.], [1., 7., 0.]])
        );
        assert_eq!(
            ok(Type::NumberSequence, "6"),
            Value::SeqNum(vec![[0., 6., 0.], [1., 6., 0.]])
        );
        err(Type::NumberSequence, "[0.1:1, 1:2]");
        err(Type::NumberSequence, "[0:1, 0.5:2, 0.4:3, 1:1]");
        err(Type::NumberSequence, "[0:1~-1, 1:1]");
        err(Type::NumberSequence, "[0:1]");
        err(Type::NumberSequence, "[0:1, 0.1:1, 0.2:1, 0.3:1, 0.4:1, 0.5:1, 0.6:1, 0.7:1, 0.8:1, 0.9:1, 1:1, 1:1, 1:1, 1:1, 1:1, 1:1, 1:1, 1:1, 1:1, 1:1, 1:1]");
        err(Type::NumberSequence, "[0:1, 0.5:2");
    }

    #[test]
    fn color_sequence() {
        assert_eq!(
            ok(Type::ColorSequence, "[0:#FFFFFF, 1:#B48CFF]"),
            Value::SeqColor(vec![(0., [255, 255, 255]), (1., [0xb4, 0x8c, 0xff])])
        );
        match ok(Type::ColorSequence, "#FFFFFF") {
            Value::SeqColor(p) => assert_eq!(p, vec![(0., [255, 255, 255]), (1., [255, 255, 255])]),
            v => panic!("got {v:?}"),
        }
        err(Type::ColorSequence, "[0.5:#FFFFFF, 1:#000000]");
        err(Type::ColorSequence, "[0:#FFFFFF, 1:#GG0000]");
        err(Type::ColorSequence, "[0:#FFFFFF]");
    }
}
