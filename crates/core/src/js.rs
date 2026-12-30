//! JSON и числа так, как их понимает прежняя игра: сервер и игра могут быть разных поколений,
//! поэтому и странные значения разбираются одинаково.

use serde_json::Value;

/// Число для JSON: целые — без «.0», бесконечность и NaN — null
pub fn num(v: f64) -> Value {
    if v.fract() == 0.0 && v.abs() < 9_007_199_254_740_992.0 {
        Value::from(v as i64)
    } else if v.is_finite() {
        Value::from(v)
    } else {
        Value::Null
    }
}

/// Number.isInteger
pub fn integer(v: &Value) -> Option<f64> {
    v.as_f64().filter(|n| n.is_finite() && n.fract() == 0.0)
}

/// Целое, которое помещается в i32
pub fn int32(v: &Value) -> Option<i32> {
    integer(v).filter(|n| n.abs() <= f64::from(i32::MAX)).map(|n| n as i32)
}

/// Number(v): строки, логические значения, null и массивы тоже превращаются в числа
pub fn number(v: &Value) -> f64 {
    match v {
        Value::Null => 0.0,
        Value::Bool(b) => f64::from(u8::from(*b)),
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) => parse(s),
        Value::Array(_) => parse(&string(v)),
        Value::Object(_) => f64::NAN,
    }
}

/// Пробелы и переводы строк по меркам JavaScript
pub fn is_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}'
    )
}

/// Number(строка)
pub fn parse(s: &str) -> f64 {
    let s = s.trim_matches(is_space);
    if s.is_empty() {
        return 0.0;
    }
    for (prefix, base) in [("0x", 16), ("0X", 16), ("0b", 2), ("0B", 2), ("0o", 8), ("0O", 8)] {
        if let Some(digits) = s.strip_prefix(prefix) {
            if digits.is_empty() {
                return f64::NAN;
            }
            return digits
                .chars()
                .try_fold(0.0, |n, c| Some(n * f64::from(base) + f64::from(c.to_digit(base)?)))
                .unwrap_or(f64::NAN);
        }
    }
    match s {
        "Infinity" | "+Infinity" => f64::INFINITY,
        "-Infinity" => f64::NEG_INFINITY,
        // Слова inf и nan понимает Rust, но не JavaScript
        _ if s.bytes().any(|b| b.is_ascii_alphabetic() && b != b'e' && b != b'E') => f64::NAN,
        _ => s.parse().unwrap_or(f64::NAN),
    }
}

/// String(v)
pub fn string(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => digits(n.as_f64().unwrap_or(f64::NAN)),
        Value::String(s) => s.clone(),
        Value::Array(a) => {
            let parts: Vec<String> = a.iter().map(|v| if v.is_null() { String::new() } else { string(v) }).collect();
            parts.join(",")
        }
        Value::Object(_) => "[object Object]".into(),
    }
}

/// Запись числа, как в JavaScript
pub fn digits(v: f64) -> String {
    if v.is_nan() {
        return "NaN".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "Infinity".into() } else { "-Infinity".into() };
    }
    if v == 0.0 {
        return "0".into();
    }
    if (1e-6..1e21).contains(&v.abs()) {
        return format!("{v}");
    }
    let s = format!("{v:e}");
    if s.contains("e-") { s } else { s.replace('e', "e+") }
}

/// v || другое: пустая строка, 0, false и null — ложь
pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|n| n != 0.0),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}
