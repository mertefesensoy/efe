//! Reading text as a value: `parse_<type>(s)` (decision 108; decision 120,
//! D5).
//!
//! A `parse_*` accepts exactly what `str(x)` writes for its type, plus an
//! optional leading `+` on a number, and nothing else: no spaces, no `_`, no
//! `0x`. So `parse_t(str(x)) == x` for every value `x` of type `t` (a NaN
//! reads back as a NaN). The grammar, by type:
//!
//! ```text
//! integer = [+-] digit+
//! float   = [+-] digit+ ["." digit+] [("e" | "E") [+-] digit+]
//!         | [+-] "inf" | "NaN"
//! bool    = "true" | "false"
//! ```
//!
//! A float is read as a literal of its type is: its exact decimal, rounded
//! once to the type (decision 257), so text and literals agree. The text may
//! come from outside, and reading it takes time linear in its length whatever
//! it says. Text outside the grammar, or a value the type can't hold, is an
//! error naming both.

use efe_check::decimal::Rounded;
use efe_parser::{Dtype, ElemType};

use crate::error::Fail;
use crate::value::{Data, Tensor, int_range, is_float, largest_finite};

/// `text` read as a scalar of element type `to`.
///
/// # Errors
///
/// Text outside `to`'s grammar, or a value `to` can't hold.
pub fn parse(text: &str, to: ElemType) -> Result<Tensor, Fail> {
    let d = match to {
        ElemType::Bool => {
            return match text {
                "true" => Ok(Tensor::bool(true)),
                "false" => Ok(Tensor::bool(false)),
                _ => Err(unreadable(text, to)),
            };
        }
        ElemType::Num(d) => d,
    };
    if is_float(d) {
        return parse_float(text, d);
    }
    // One sign at most: behind the first, a second one is no digit.
    let unsigned = text.strip_prefix(['+', '-']).unwrap_or(text);
    if unsigned.is_empty() || !unsigned.bytes().all(|b| b.is_ascii_digit()) {
        return Err(unreadable(text, to));
    }
    let (lo, hi) = int_range(d);
    match text.parse::<i128>() {
        Ok(v) if (lo..=hi).contains(&v) => Data::from_i128(d, &[v])
            .map(Tensor::scalar)
            .map_err(|_| out_of_range(text, d)),
        _ => Err(out_of_range(text, d)),
    }
}

fn parse_float(text: &str, d: Dtype) -> Result<Tensor, Fail> {
    if !float_grammar(text) {
        return Err(unreadable(text, ElemType::Num(d)));
    }
    let special = match text.trim_start_matches(['+', '-']) {
        "inf" if d == Dtype::F8E4M3 => {
            return Err(Fail::new(format!(
                "{} doesn't fit `f8e4m3`, which has no infinity",
                quoted(text)
            )));
        }
        "inf" if text.starts_with('-') => Some(f64::NEG_INFINITY),
        "inf" => Some(f64::INFINITY),
        "NaN" => Some(f64::NAN),
        _ => None,
    };
    if let Some(x) = special {
        return Ok(Tensor::scalar(Data::from_f64(d, vec![x])));
    }
    decimal(text, d).ok_or_else(|| {
        Fail::new(format!(
            "{} doesn't fit `{}`, whose largest finite value is {}",
            quoted(text),
            d.as_str(),
            largest_finite(d)
        ))
    })
}

/// The decimal `text`, a literal's or one in the float grammar, rounded once
/// to float type `d`; `None` when it is past `d`'s largest finite value.
pub(crate) fn decimal(text: &str, d: Dtype) -> Option<Tensor> {
    let bits = match efe_check::decimal::round(text, d) {
        Some(Rounded::Bits(bits)) => bits,
        Some(Rounded::TooLarge) => return None,
        // Not a decimal: the lexer and `float_grammar` let none through.
        None => return Some(Tensor::scalar(Data::from_f64(d, vec![f64::NAN]))),
    };
    // Each pattern has the type's width: nothing is cut off.
    let mark = Default::default();
    Some(match d {
        Dtype::F32 => Tensor::F32(f32::from_bits(bits as u32), mark),
        Dtype::Bf16 => Tensor::Bf16(bits as u16, mark),
        Dtype::F16 => Tensor::F16(bits as u16, mark),
        Dtype::F8E4M3 => Tensor::F8E4M3(bits as u8, mark),
        Dtype::F8E5M2 => Tensor::F8E5M2(bits as u8, mark),
        _ => Tensor::F64(f64::from_bits(bits), mark),
    })
}

/// True if `text` is in the float grammar above.
fn float_grammar(text: &str) -> bool {
    if text == "NaN" {
        return true;
    }
    let body = text.strip_prefix(['+', '-']).unwrap_or(text);
    if body == "inf" {
        return true;
    }
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let (mantissa, exponent) = match body.find(['e', 'E']) {
        Some(i) => (&body[..i], Some(&body[i + 1..])),
        None => (body, None),
    };
    let mantissa_ok = match mantissa.split_once('.') {
        Some((whole, frac)) => digits(whole) && digits(frac),
        None => digits(mantissa),
    };
    let exponent_ok = exponent.is_none_or(|e| digits(e.strip_prefix(['+', '-']).unwrap_or(e)));
    mantissa_ok && exponent_ok
}

/// `"text"` as messages show it: escaped, and cut after 40 characters.
fn quoted(text: &str) -> String {
    let shown: String = text.chars().take(40).collect();
    let more = if text.chars().count() > 40 { "…" } else { "" };
    format!("\"{}{more}\"", efe_lexer::escape(&shown))
}

fn unreadable(text: &str, to: ElemType) -> Fail {
    let fail = Fail::new(format!("can't read {} as `{}`", quoted(text), to.as_str()));
    match to {
        ElemType::Bool => fail.hint("a `bool` is `true` or `false`"),
        ElemType::Num(d) if is_float(d) => {
            fail.hint("write a decimal number, as `str` does: `-1.5`, `3e-4`, `inf`, `NaN`")
        }
        ElemType::Num(_) => fail.hint("write decimal digits, as `str` does: `-42`"),
    }
}

fn out_of_range(text: &str, d: Dtype) -> Fail {
    let (lo, hi) = int_range(d);
    Fail::new(format!(
        "{} doesn't fit `{}`, which holds {lo} to {hi}",
        quoted(text),
        d.as_str()
    ))
}

#[cfg(test)]
mod tests {
    use super::parse;
    use crate::format::elem_text;
    use crate::value::{Data, Tensor};
    use efe_parser::{Dtype, ElemType};

    fn round_trip(data: Data) {
        let text = elem_text(&data, 0);
        let d = Tensor::scalar(data.clone()).dtype();
        let back = parse(&text, d).unwrap_or_else(|e| panic!("{text:?} as {d:?}: {}", e.message));
        let nan = |x: &Data| x.f64_at(0).is_nan();
        if matches!(d, ElemType::Num(t) if crate::value::is_float(t)) && nan(&data) {
            assert!(nan(&back.data()), "{text}");
        } else {
            assert_eq!(*back.data(), data, "{text}");
        }
    }

    #[test]
    fn every_8_and_16_bit_value_reads_back_from_its_text() {
        for v in 0..=u8::MAX {
            round_trip(Data::U8(vec![v]));
            round_trip(Data::I8(vec![v as i8]));
            round_trip(Data::F8E4M3(vec![v]));
            round_trip(Data::F8E5M2(vec![v]));
        }
        for v in -8..=7 {
            round_trip(Data::I4(vec![v]));
        }
        for v in 0..=u16::MAX {
            round_trip(Data::U16(vec![v]));
            round_trip(Data::I16(vec![v as i16]));
            round_trip(Data::F16(vec![v]));
            round_trip(Data::Bf16(vec![v]));
        }
    }

    /// Text from outside can't make reading it expensive or wrong
    /// (decision 257): `efe_check::decimal` tests the values, this the errors
    /// and what they show.
    #[test]
    fn extreme_text_is_read_or_refused() {
        let million = 1_000_000;
        for d in [
            Dtype::F64,
            Dtype::F32,
            Dtype::Bf16,
            Dtype::F16,
            Dtype::F8E5M2,
            Dtype::F8E4M3,
        ] {
            let read = |text: &str| parse(text, ElemType::Num(d));
            let zero = |text: &str| {
                let x = read(text).expect("reads").f64_at(0);
                assert!(x == 0.0, "{d:?}: {x}");
            };
            zero("1e-1000000000");
            zero("0e1000000000");
            zero(&format!("0.{}7", "0".repeat(million)));
            let one = format!("0.{}1e{}", "0".repeat(million), million + 1);
            assert_eq!(read(&one).expect("reads").f64_at(0), 1.0);
            for text in ["1e1000000000".to_owned(), "7".repeat(million)] {
                let e = read(&text).expect_err("too large");
                assert!(e.message.contains("largest finite value"), "{}", e.message);
                assert!(e.message.len() < 200, "{}", e.message);
            }
        }
    }

    #[test]
    fn wider_values_read_back_from_their_text() {
        let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut next = || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        let mut f32s = vec![
            0.0,
            -0.0,
            f32::MIN,
            f32::MAX,
            f32::MIN_POSITIVE,
            1e-45,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NAN,
            0.1,
            1e-7,
            1e16,
        ];
        let mut f64s = vec![
            0.0,
            -0.0,
            f64::MIN,
            f64::MAX,
            f64::MIN_POSITIVE,
            5e-324,
            f64::INFINITY,
            f64::NAN,
            0.1,
            1e-300,
        ];
        for _ in 0..20_000 {
            let bits = next();
            f32s.push(f32::from_bits(bits as u32));
            f64s.push(f64::from_bits(bits));
            round_trip(Data::I32(vec![bits as i32]));
            round_trip(Data::U32(vec![bits as u32]));
            round_trip(Data::I64(vec![bits as i64]));
            round_trip(Data::U64(vec![bits]));
        }
        for v in [i64::MIN, i64::MAX] {
            round_trip(Data::I64(vec![v]));
        }
        round_trip(Data::U64(vec![u64::MAX]));
        for v in f32s {
            round_trip(Data::F32(vec![v]));
        }
        for v in f64s {
            round_trip(Data::F64(vec![v]));
        }
        round_trip(Data::Bool(vec![true]));
        round_trip(Data::Bool(vec![false]));
    }

    #[test]
    fn errors_name_the_text_and_the_type() {
        let err = |text: &str, d: Dtype| parse(text, ElemType::Num(d)).unwrap_err().message;
        assert_eq!(err("12a", Dtype::I64), "can't read \"12a\" as `i64`");
        assert_eq!(
            err("300", Dtype::U8),
            "\"300\" doesn't fit `u8`, which holds 0 to 255"
        );
        assert_eq!(
            err("-1", Dtype::U8),
            "\"-1\" doesn't fit `u8`, which holds 0 to 255"
        );
        assert_eq!(
            err("8", Dtype::I4),
            "\"8\" doesn't fit `i4`, which holds -8 to 7"
        );
        assert_eq!(
            err("1e40", Dtype::F32),
            "\"1e40\" doesn't fit `f32`, whose largest finite value is 3.4028235e38"
        );
        assert_eq!(
            err("inf", Dtype::F8E4M3),
            "\"inf\" doesn't fit `f8e4m3`, which has no infinity"
        );
        assert_eq!(
            parse("True", ElemType::Bool).unwrap_err().message,
            "can't read \"True\" as `bool`"
        );
        // Only what `str` writes, and a leading `+`.
        for bad in [
            " 1", "1 ", "1_000", "0x10", "", "+", "-", "1.", ".5", "1e", "infinity", "nan", "Inf",
            "--1", "+-1", "1.5.2",
        ] {
            assert!(
                parse(bad, ElemType::Num(Dtype::F64)).is_err(),
                "{bad:?} as f64"
            );
        }
        for bad in [" 1", "1_000", "0x10", "1.0", "1e3", "", "+", "-"] {
            assert!(
                parse(bad, ElemType::Num(Dtype::I64)).is_err(),
                "{bad:?} as i64"
            );
        }
        assert_eq!(
            parse("+42", ElemType::Num(Dtype::I64)).unwrap().as_int(),
            Some(42)
        );
        assert_eq!(
            parse("+inf", ElemType::Num(Dtype::F16)).unwrap().as_f64(),
            Some(f64::INFINITY)
        );
        assert_eq!(
            parse("1E3", ElemType::Num(Dtype::F64)).unwrap().as_f64(),
            Some(1000.0)
        );
        // A long text is cut in the message.
        let long = "9".repeat(100);
        assert!(
            err(&long, Dtype::I64).contains("99…\""),
            "{}",
            err(&long, Dtype::I64)
        );
    }

    /// Two signs are outside the grammar for every whole type, also where the number wouldn't fit.
    #[test]
    fn a_whole_number_has_one_sign_at_most() {
        use Dtype::{I4, I8, I16, I32, I64, U8, U16, U32, U64};
        for d in [I4, I8, I16, I32, I64, U8, U16, U32, U64] {
            let read = |text: &str| parse(text, ElemType::Num(d));
            for bad in ["+-5", "+-0", "+-999", "-+5", "++5", "--5", "+-", "+-+5"] {
                let e = read(bad).unwrap_err();
                assert_eq!(
                    e.message,
                    format!("can't read \"{bad}\" as `{}`", d.as_str())
                );
                assert_eq!(
                    e.hint.as_deref(),
                    Some("write decimal digits, as `str` does: `-42`")
                );
            }
            assert_eq!(read("+5").unwrap().as_int(), Some(5));
            assert_eq!(read("-0").unwrap().as_int(), Some(0));
            let signed = matches!(d, I4 | I8 | I16 | I32 | I64);
            match read("-5") {
                Ok(v) => assert!(signed && v.as_int() == Some(-5), "{}", d.as_str()),
                Err(e) => assert!(
                    !signed && e.message.contains("doesn't fit"),
                    "{}",
                    e.message
                ),
            }
        }
    }
}
