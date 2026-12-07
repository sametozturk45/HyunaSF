//! Number formatting in the style of C's `printf` (`%e`, `%g`), which Lua uses for `tostring` and `string.format`.

/// `%e`: `d.ddde+XX`.
pub fn format_exponent(number: f64, precision: usize, upper: bool) -> String {
    let text = format!("{number:.precision$e}");
    let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let formatted = format!("{mantissa}e{}{:02}", if exponent < 0 { '-' } else { '+' }, exponent.abs());
    if upper { formatted.to_uppercase() } else { formatted }
}

/// `%g`: the shorter of `%e` and `%f` with `precision` significant digits and trailing zeros removed.
/// `keep_zeros` is the `#` flag.
pub fn format_general(number: f64, precision: usize, keep_zeros: bool) -> String {
    let precision = precision.max(1);
    if number == 0.0 {
        return if keep_zeros { format!("{:.*}", precision - 1, 0.0) } else { "0".into() };
    }
    // The exponent after rounding to `precision` digits decides the style.
    let rounded = format!("{:.*e}", precision - 1, number);
    let exponent: i32 = rounded.split_once('e').and_then(|(_, exponent)| exponent.parse().ok()).unwrap_or(0);
    if exponent < -4 || exponent >= precision as i32 {
        let text = format_exponent(number, precision - 1, false);
        if keep_zeros {
            return text;
        }
        let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "+00"));
        format!("{}e{exponent}", strip_zeros(mantissa))
    } else {
        let decimals = (precision as i32 - 1 - exponent).max(0) as usize;
        let text = format!("{number:.decimals$}");
        if keep_zeros { text } else { strip_zeros(&text).to_string() }
    }
}

/// Drops trailing zeros after the decimal point (and the point itself when nothing is left).
fn strip_zeros(text: &str) -> &str {
    if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.') } else { text }
}

#[cfg(test)]
#[path = "../../../../tests/unit/shared/lua/format.rs"]
mod tests;
