//! Unit tests of `src/shared/poly/src/lib.rs`; compiled into that module as its `tests` child.

use super::*;

fn evaluate(formula: &str) -> f64 {
    let mut poly = Poly::new();
    assert!(poly.analyze(formula), "{formula} should parse");
    poly.eval()
}

struct Fixed(f64);

impl PolyRandom for Fixed {
    fn unit(&mut self) -> f64 {
        self.0
    }
}

#[test]
fn arithmetic_follows_the_usual_precedence() {
    assert_eq!(evaluate("1 + 2 * 3"), 7.0);
    assert_eq!(evaluate("(1 + 2) * 3"), 9.0);
    assert_eq!(evaluate("10 / 4"), 2.5);
    assert_eq!(evaluate("10 % 4"), 2.0);
    assert_eq!(evaluate("1.5 + 0.25"), 1.75);
}

#[test]
fn power_is_left_associative_like_the_original() {
    assert_eq!(evaluate("2 ^ 3 ^ 2"), 64.0);
}

#[test]
fn a_leading_sign_is_allowed_but_not_after_an_operator() {
    assert_eq!(evaluate("-5 + 2"), -3.0);
    assert_eq!(evaluate("(-5) * 2"), -10.0);
    assert_eq!(evaluate("max(-1, -2)"), -1.0);
    let mut poly = Poly::new();
    assert!(!poly.analyze("2 * -3"));
}

#[test]
fn variables_are_set_by_name() {
    let mut poly = Poly::new();
    assert!(poly.analyze("lvp * 2 + alv"));
    assert!(poly.set_var("lvp", 5.0));
    assert!(poly.set_var("alv", 1.0));
    assert!(!poly.set_var("unknown", 1.0));
    assert_eq!(poly.eval(), 11.0);
    assert_eq!(poly.get_var("lvp"), 5.0);
    assert_eq!(poly.get_var("unknown"), 0.0);
}

#[test]
fn builtin_names_work() {
    assert!((evaluate("pi") - std::f64::consts::PI).abs() < 1e-12);
    assert_eq!(evaluate("sqrt(16) + abs(-2) + floor(2.9) + sign(-7)"), 4.0 + 2.0 + 2.0 - 1.0);
    assert_eq!(evaluate("min(3, 4) + max(3, 4)"), 7.0);
    assert_eq!(evaluate("log(2, 8)"), 3.0);
    assert_eq!(evaluate("mod(7, 4)"), 3.0);
}

#[test]
fn impossible_operations_make_the_whole_result_zero() {
    assert_eq!(evaluate("5 + 1 / 0"), 0.0);
    assert_eq!(evaluate("5 + 3 % 0"), 0.0);
    assert_eq!(evaluate("5 + sqrt(0 - 4)"), 0.0);
    assert_eq!(evaluate("5 + ln(0)"), 0.0);
    assert_eq!(evaluate("5 + log(1, 8)"), 0.0);
}

#[test]
fn empty_and_broken_formulas_are_unusable() {
    let mut empty = Poly::new();
    assert!(empty.analyze(""), "empty text counts as success");
    assert_eq!(empty.eval(), 0.0);
    assert!(!empty.set_var("x", 1.0), "but the formula cannot be used");

    for broken in ["1 +* 2", "()", "sqrt(4", "max(1)", "1 2", "$"] {
        let mut poly = Poly::new();
        assert!(!poly.analyze(broken), "{broken} should not parse");
        assert_eq!(poly.eval(), 0.0);
    }
    // An operand missing at the end is accepted but evaluates to 0 (instead of garbage).
    let mut open = Poly::new();
    assert!(open.analyze("1 +"));
    assert_eq!(open.eval(), 0.0);
}

#[test]
fn random_functions_use_the_given_source() {
    let mut poly = Poly::new();
    assert!(poly.analyze("irandom(1, 6)"));
    // 1 + 0.0 * 6 = 1, 1 + 0.999 * 6 = 6 (inclusive range).
    assert_eq!(poly.eval_with(&mut Fixed(0.0)), 1.0);
    assert_eq!(poly.eval_with(&mut Fixed(0.99)), 6.0);
    let mut float = Poly::new();
    assert!(float.analyze("frandom(2, 4)"));
    assert_eq!(float.eval_with(&mut Fixed(0.5)), 3.0);
}

#[test]
fn a_stray_closing_bracket_after_the_formula_is_ignored() {
    assert_eq!(evaluate("1 + 2) + 5"), 3.0);
}
