//! Custom result quantities (#336): user-defined derived quantities of
//! the study's saved results.
//!
//! A custom quantity is a name and an expression over the built-in
//! quantities available at the chosen saved time (a saved result field by
//! name, e.g. `U`; a vector quantity reads as its magnitude). The
//! expression is evaluated per cell over the loaded results; its units
//! follow the expression's dimensions, kept as OpenFOAM's SI exponent
//! vectors (kg m s K mol A cd).
//!
//! The expression grammar, loosest binding first:
//!
//! ```text
//! expr    := term (('+' | '-') term)*
//! term    := unary (('*' | '/') unary)*
//! unary   := '-' unary | power
//! power   := primary ('^' whole-number-exponent)?
//! primary := number | quantity | '(' expr ')'
//! ```
//!
//! `^` takes a whole-number exponent from 0 to 32 (`U^2` is U × U).
//! Numbers are decimal (`0.5`, `2`, `1e-3`); quantities are named as the
//! saved fields are: a letter, then letters, digits or `_`.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The largest whole-number exponent `^` takes (#336).
pub const MAX_EXPONENT: u32 = 32;

/// A user-defined result quantity (#336): a name and an expression over
/// the built-in quantities.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomQuantity {
    /// The name the quantity choices show; unique among the built-in and
    /// the custom quantities of the session.
    pub name: String,
    /// The expression, over the built-in quantities' names.
    pub expression: String,
}

/// One parsed expression node (#336).
#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    /// A decimal number, e.g. `0.5`.
    Number(f64),
    /// A built-in quantity by name, e.g. `U`.
    Quantity(String),
    /// `-e`.
    Negate(Box<Expr>),
    /// `a + b`.
    Add(Box<Expr>, Box<Expr>),
    /// `a - b`.
    Subtract(Box<Expr>, Box<Expr>),
    /// `a * b`.
    Multiply(Box<Expr>, Box<Expr>),
    /// `a / b`.
    Divide(Box<Expr>, Box<Expr>),
    /// `a^n`, `n` a whole number from 0 to [`MAX_EXPONENT`].
    Power(Box<Expr>, u32),
}

impl Expr {
    /// The quantities the expression reads, in order of first use and
    /// without repeats (#336).
    pub fn quantities(&self) -> Vec<String> {
        let mut found = Vec::new();
        collect_quantities(self, &mut found);
        found
    }
}

fn collect_quantities(expr: &Expr, found: &mut Vec<String>) {
    match expr {
        Expr::Number(_) => {}
        Expr::Quantity(name) => {
            if !found.contains(name) {
                found.push(name.clone());
            }
        }
        Expr::Negate(e) | Expr::Power(e, _) => collect_quantities(e, found),
        Expr::Add(a, b) | Expr::Subtract(a, b) | Expr::Multiply(a, b) | Expr::Divide(a, b) => {
            collect_quantities(a, found);
            collect_quantities(b, found);
        }
    }
}

/// One token of an expression (#336).
#[derive(Clone, Debug, PartialEq)]
enum Token {
    Number(f64),
    Name(String),
    Add,
    Subtract,
    Multiply,
    Divide,
    Power,
    Open,
    Close,
}

impl Token {
    /// What an error message calls this token (#336).
    fn describe(&self) -> &'static str {
        match self {
            Token::Number(_) => "a number",
            Token::Name(_) => "a name",
            Token::Add => "`+`",
            Token::Subtract => "`-`",
            Token::Multiply => "`*`",
            Token::Divide => "`/`",
            Token::Power => "`^`",
            Token::Open => "`(`",
            Token::Close => "`)`",
        }
    }
}

/// Splits `text` into tokens (#336); the error names the first character
/// that is not part of the grammar and where it is.
fn tokenize(text: &str) -> Result<Vec<(Token, usize)>, String> {
    let bytes: Vec<char> = text.chars().collect();
    let mut tokens = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let c = bytes[at];
        if c.is_whitespace() {
            at += 1;
            continue;
        }
        let token = match c {
            '+' => Token::Add,
            '-' => Token::Subtract,
            '*' => Token::Multiply,
            '/' => Token::Divide,
            '^' => Token::Power,
            '(' => Token::Open,
            ')' => Token::Close,
            c if c.is_ascii_alphabetic() => {
                let start = at;
                while at < bytes.len() && (bytes[at].is_ascii_alphanumeric() || bytes[at] == '_') {
                    at += 1;
                }
                let name: String = bytes[start..at].iter().collect();
                tokens.push((Token::Name(name), start));
                continue;
            }
            c if c.is_ascii_digit()
                || (c == '.' && bytes.get(at + 1).is_some_and(|n| n.is_ascii_digit())) =>
            {
                let start = at;
                let mut dots = 0;
                while at < bytes.len() && (bytes[at].is_ascii_digit() || bytes[at] == '.') {
                    if bytes[at] == '.' {
                        dots += 1;
                        if dots > 1 {
                            return Err(format!(
                                "unexpected `.` in the number at character {}",
                                start + 1
                            ));
                        }
                    }
                    at += 1;
                }
                // An exponent: `e` or `E`, an optional sign, digits.
                if bytes.get(at).is_some_and(|n| *n == 'e' || *n == 'E') {
                    let mut end = at + 1;
                    if bytes.get(end).is_some_and(|n| *n == '+' || *n == '-') {
                        end += 1;
                    }
                    if bytes.get(end).is_some_and(|n| n.is_ascii_digit()) {
                        while bytes.get(end).is_some_and(|n| n.is_ascii_digit()) {
                            end += 1;
                        }
                        at = end;
                    }
                }
                let text: String = bytes[start..at].iter().collect();
                match text.parse::<f64>() {
                    Ok(n) if n.is_finite() => {
                        tokens.push((Token::Number(n), start));
                        continue;
                    }
                    _ => {
                        return Err(format!(
                            "`{text}` is not a number at character {}",
                            start + 1
                        ))
                    }
                }
            }
            c => {
                return Err(format!("unexpected `{c}` at character {}", at + 1));
            }
        };
        tokens.push((token, at));
        at += 1;
    }
    Ok(tokens)
}

/// An expression parser over its tokens (#336).
struct Parser {
    tokens: Vec<(Token, usize)>,
    at: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.at).map(|(t, _)| t)
    }

    fn position(&self) -> usize {
        self.tokens
            .get(self.at)
            .map(|(_, i)| *i + 1)
            .unwrap_or_else(|| self.tokens.last().map(|(_, i)| *i + 1).unwrap_or(0))
    }

    fn next(&mut self) -> Option<Token> {
        let token = self.tokens.get(self.at).map(|(t, _)| t.clone());
        if token.is_some() {
            self.at += 1;
        }
        token
    }

    fn expect(&mut self, token: Token, what: &str) -> Result<(), String> {
        if self.peek() == Some(&token) {
            self.at += 1;
            Ok(())
        } else {
            Err(format!("expected {what} at character {}", self.position()))
        }
    }
    fn expr(&mut self) -> Result<Expr, String> {
        let mut left = self.term()?;
        while matches!(self.peek(), Some(Token::Add) | Some(Token::Subtract)) {
            let subtract = self.next().unwrap() == Token::Subtract;
            let right = self.term()?;
            left = if subtract {
                Expr::Subtract(Box::new(left), Box::new(right))
            } else {
                Expr::Add(Box::new(left), Box::new(right))
            };
        }
        Ok(left)
    }

    fn term(&mut self) -> Result<Expr, String> {
        let mut left = self.unary()?;
        while matches!(self.peek(), Some(Token::Multiply) | Some(Token::Divide)) {
            let divide = self.next().unwrap() == Token::Divide;
            let right = self.unary()?;
            left = if divide {
                Expr::Divide(Box::new(left), Box::new(right))
            } else {
                Expr::Multiply(Box::new(left), Box::new(right))
            };
        }
        Ok(left)
    }

    fn unary(&mut self) -> Result<Expr, String> {
        if self.peek() == Some(&Token::Subtract) {
            self.at += 1;
            return Ok(Expr::Negate(Box::new(self.unary()?)));
        }
        if self.peek() == Some(&Token::Add) {
            self.at += 1;
            return self.unary();
        }
        self.power()
    }

    fn power(&mut self) -> Result<Expr, String> {
        let base = self.primary()?;
        if self.peek() == Some(&Token::Power) {
            self.at += 1;
            let exponent = match self.next() {
                Some(Token::Number(n)) if n.fract() == 0.0 && (0.0..=(MAX_EXPONENT as f64)).contains(&n) => {
                    n as u32
                }
                Some(Token::Name(name)) => {
                    return Err(format!(
                        "`{name}` is not a whole-number exponent at character {}",
                        self.position()
                    ))
                }
                _ => {
                    return Err(format!(
                        "expected a whole-number exponent from 0 to {MAX_EXPONENT} after `^` at character {}",
                        self.position()
                    ))
                }
            };
            return Ok(Expr::Power(Box::new(base), exponent));
        }
        Ok(base)
    }

    fn primary(&mut self) -> Result<Expr, String> {
        match self.next() {
            Some(Token::Number(n)) => Ok(Expr::Number(n)),
            Some(Token::Name(name)) => Ok(Expr::Quantity(name)),
            Some(Token::Open) => {
                let inner = self.expr()?;
                self.expect(Token::Close, "`)`")?;
                Ok(inner)
            }
            Some(Token::Close) => Err(format!("unexpected `)` at character {}", self.position())),
            Some(token) => Err(format!(
                "unexpected {} at character {}",
                token.describe(),
                self.position()
            )),
            None => Err(format!(
                "the expression ends at character {}",
                self.position()
            )),
        }
    }
}

/// Parses an expression over the built-in quantities (#336). The error
/// says what was unexpected and where (1-based character positions).
pub fn parse(text: &str) -> Result<Expr, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("the expression is empty".into());
    }
    let tokens = tokenize(text)?;
    if tokens.is_empty() {
        return Err("the expression is empty".into());
    }
    let mut parser = Parser { tokens, at: 0 };
    let expr = parser.expr()?;
    if parser.at < parser.tokens.len() {
        return Err(format!(
            "unexpected input after the expression at character {}",
            parser.position()
        ));
    }
    Ok(expr)
}

/// Checks a custom quantity's name (#336): after trimming, it is not
/// empty, at most 64 characters, and holds no path separators. The clash
/// with the built-in and other custom quantities is the caller's check.
pub fn check_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("name the custom quantity".into());
    }
    if name.chars().count() > 64 {
        return Err("a custom quantity's name is at most 64 characters".into());
    }
    if name.contains('/') || name.contains('\\') {
        return Err("a custom quantity's name holds no path separators".into());
    }
    Ok(name.to_owned())
}

/// One operand of an expression: a built-in quantity's SI dimensions
/// (kg m s K mol A cd exponents) and its per-cell values (#336).
pub struct Operand<'a> {
    pub dimensions: [f64; 7],
    pub values: &'a [f64],
}

/// Evaluates an expression per cell over its operands (#336): the
/// result's values and its SI dimensions. `cells` is the number of cells
/// a number alone repeats over (a saved result's cell count). The error
/// says what the expression cannot compute: a quantity that is not among
/// the operands, quantities with a different number of cells, a division
/// by zero, zero to the power zero, or a value that is not a number.
pub fn evaluate(
    expr: &Expr,
    operands: &BTreeMap<&str, Operand>,
    cells: usize,
) -> Result<(Vec<f64>, [f64; 7]), String> {
    if cells == 0 {
        return Err("the model has no cells to evaluate".into());
    }
    for (name, operand) in operands {
        if operand.values.len() != cells {
            return Err(format!(
                "quantity `{name}` has {} values but the model has {cells} cells",
                operand.values.len()
            ));
        }
    }
    let values = eval(expr, operands, cells)?;
    let dimensions = dims(expr, operands)?;
    if !values.iter().all(|v| v.is_finite()) {
        return Err("the expression gives a value that is not a number".into());
    }
    Ok((values, dimensions))
}

/// Evaluates one node's values (#336).
fn eval(expr: &Expr, operands: &BTreeMap<&str, Operand>, cells: usize) -> Result<Vec<f64>, String> {
    match expr {
        Expr::Number(n) => Ok(vec![*n; cells]),
        Expr::Quantity(name) => match operands.get(name.as_str()) {
            Some(operand) => Ok(operand.values.to_vec()),
            None => Err(format!(
                "`{name}` is not a saved result quantity at this time"
            )),
        },
        Expr::Negate(e) => Ok(eval(e, operands, cells)?.into_iter().map(|v| -v).collect()),
        Expr::Add(a, b) => combine(
            eval(a, operands, cells)?,
            eval(b, operands, cells)?,
            |x, y| x + y,
        ),
        Expr::Subtract(a, b) => combine(
            eval(a, operands, cells)?,
            eval(b, operands, cells)?,
            |x, y| x - y,
        ),
        Expr::Multiply(a, b) => combine(
            eval(a, operands, cells)?,
            eval(b, operands, cells)?,
            |x, y| x * y,
        ),
        Expr::Divide(a, b) => {
            let (x, y) = (eval(a, operands, cells)?, eval(b, operands, cells)?);
            if y.contains(&0.0) {
                return Err("the expression divides by zero".into());
            }
            combine(x, y, |x, y| x / y)
        }
        Expr::Power(base, n) => {
            let x = eval(base, operands, cells)?;
            if *n == 0 {
                if x.contains(&0.0) {
                    return Err("zero to the power zero is not a number".into());
                }
                return Ok(vec![1.0; cells]);
            }
            Ok(x.into_iter().map(|v| v.powi(*n as i32)).collect())
        }
    }
}

fn combine(x: Vec<f64>, y: Vec<f64>, op: fn(f64, f64) -> f64) -> Result<Vec<f64>, String> {
    Ok(x.into_iter().zip(y).map(|(x, y)| op(x, y)).collect())
}

/// One node's SI dimensions (#336): a number is dimensionless, a
/// quantity's are its operand's, `+` and `-` need matching dimensions,
/// `*` adds and `/` subtracts the exponent vectors, `^` scales them.
fn dims(expr: &Expr, operands: &BTreeMap<&str, Operand>) -> Result<[f64; 7], String> {
    match expr {
        Expr::Number(_) => Ok([0.0; 7]),
        Expr::Quantity(name) => match operands.get(name.as_str()) {
            Some(operand) => Ok(operand.dimensions),
            None => Err(format!(
                "`{name}` is not a saved result quantity at this time"
            )),
        },
        Expr::Negate(e) => dims(e, operands),
        Expr::Power(e, n) => Ok(zip(dims(e, operands)?, [0.0; 7], |d, _| d * *n as f64)),
        Expr::Add(a, b) | Expr::Subtract(a, b) => {
            let (da, db) = (dims(a, operands)?, dims(b, operands)?);
            if da != db {
                return Err(format!(
                    "the expression combines {} with {} — the quantities have different dimensions",
                    crate::fields::units(&da),
                    crate::fields::units(&db)
                ));
            }
            Ok(da)
        }
        Expr::Multiply(a, b) => Ok(zip(dims(a, operands)?, dims(b, operands)?, |x, y| x + y)),
        Expr::Divide(a, b) => Ok(zip(dims(a, operands)?, dims(b, operands)?, |x, y| x - y)),
    }
}

fn zip(a: [f64; 7], b: [f64; 7], op: impl Fn(f64, f64) -> f64) -> [f64; 7] {
    std::array::from_fn(|i| op(a[i], b[i]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn operands<'a>(list: &[(&'a str, [f64; 7], &'a [f64])]) -> BTreeMap<&'a str, Operand<'a>> {
        list.iter()
            .map(|(name, d, v)| {
                (
                    *name,
                    Operand {
                        dimensions: *d,
                        values: v,
                    },
                )
            })
            .collect()
    }

    const VELOCITY: [f64; 7] = [0.0, 1.0, -1.0, 0.0, 0.0, 0.0, 0.0];
    const PRESSURE: [f64; 7] = [1.0, -1.0, -2.0, 0.0, 0.0, 0.0, 0.0];

    #[test]
    fn precedence_follows_the_grammar() {
        // 1 + 2 * 3 parses as 1 + (2 * 3).
        assert_eq!(
            parse("1 + 2 * 3").unwrap(),
            Expr::Add(
                Box::new(Expr::Number(1.0)),
                Box::new(Expr::Multiply(
                    Box::new(Expr::Number(2.0)),
                    Box::new(Expr::Number(3.0))
                )),
            )
        );
        // A unary minus binds looser than `*` but tighter than `+`.
        assert_eq!(
            parse("-U * 2 + 1").unwrap(),
            Expr::Add(
                Box::new(Expr::Multiply(
                    Box::new(Expr::Negate(Box::new(Expr::Quantity("U".into())))),
                    Box::new(Expr::Number(2.0)),
                )),
                Box::new(Expr::Number(1.0)),
            )
        );
        // `^` binds tightest: 0.5 * rho * U^2 is (0.5 * rho) * (U^2).
        let expr = parse("0.5 * rho * U^2").unwrap();
        assert_eq!(
            expr,
            Expr::Multiply(
                Box::new(Expr::Multiply(
                    Box::new(Expr::Number(0.5)),
                    Box::new(Expr::Quantity("rho".into())),
                )),
                Box::new(Expr::Power(Box::new(Expr::Quantity("U".into())), 2)),
            )
        );
        // Parentheses group.
        assert_eq!(parse("(1 + 2) * 3").unwrap(), {
            Expr::Multiply(
                Box::new(Expr::Add(
                    Box::new(Expr::Number(1.0)),
                    Box::new(Expr::Number(2.0)),
                )),
                Box::new(Expr::Number(3.0)),
            )
        });
    }

    #[test]
    fn numbers_and_names_read_as_written() {
        assert_eq!(parse("0.5").unwrap(), Expr::Number(0.5));
        assert_eq!(parse(".5").unwrap(), Expr::Number(0.5));
        assert_eq!(parse("1e-3").unwrap(), Expr::Number(1e-3));
        assert_eq!(parse("2E+3").unwrap(), Expr::Number(2000.0));
        assert_eq!(parse("U_x2").unwrap(), Expr::Quantity("U_x2".into()));
        assert_eq!(
            parse("U ^ 2").unwrap(),
            Expr::Power(Box::new(Expr::Quantity("U".into())), 2)
        );
    }

    #[test]
    fn quantities_lists_every_name_once_in_order() {
        let names = parse("U * p + U - T").unwrap().quantities();
        assert_eq!(names, vec!["U".to_owned(), "p".to_owned(), "T".to_owned()]);
        assert!(parse("2 + 3").unwrap().quantities().is_empty());
    }

    #[test]
    fn a_broken_expression_says_what_and_where() {
        assert_eq!(parse("").unwrap_err(), "the expression is empty");
        assert!(parse("(1 + 2").unwrap_err().contains("expected `)`"));
        assert!(parse("1 +").unwrap_err().contains("the expression ends"));
        assert!(parse("U @ 2").unwrap_err().contains("unexpected"));
        assert!(parse("1..2").unwrap_err().contains("number"));
        assert!(parse("U^2.5")
            .unwrap_err()
            .contains("whole-number exponent"));
        assert!(parse("U^-1").unwrap_err().contains("whole-number exponent"));
        assert!(parse("U^33").unwrap_err().contains("whole-number exponent"));
        assert!(parse("1 + ) 2").unwrap_err().contains("unexpected `)`"));
    }

    #[test]
    fn names_are_checked() {
        assert_eq!(check_name("  Speed squared ").unwrap(), "Speed squared");
        assert!(check_name("   ").unwrap_err().contains("name"));
        assert!(check_name(&"a".repeat(65)).unwrap_err().contains("64"));
        assert!(check_name("a/b").unwrap_err().contains("path separators"));
    }

    #[test]
    fn evaluation_combines_values_and_dimensions() {
        // Dynamic pressure: 0.5 * rho * U^2 over a 3-cell model.
        let rho = [1.0, 2.0, 3.0];
        let u = [2.0, 0.0, 4.0];
        let operands = operands(&[
            ("rho", [1.0, -3.0, 0.0, 0.0, 0.0, 0.0, 0.0], &rho),
            ("U", VELOCITY, &u),
        ]);
        let (values, dimensions) =
            evaluate(&parse("0.5 * rho * U^2").unwrap(), &operands, 3).unwrap();
        assert_eq!(values, [2.0, 0.0, 24.0]);
        assert_eq!(dimensions, PRESSURE);
        // A number alone repeats over the cells.
        let empty: BTreeMap<&str, Operand> = BTreeMap::new();
        let (values, dimensions) = evaluate(&parse("2").unwrap(), &empty, 2).unwrap();
        assert_eq!(values, [2.0, 2.0]);
        assert_eq!(dimensions, [0.0; 7]);
    }

    #[test]
    fn evaluation_refuses_what_it_cannot_compute() {
        let v = [1.0, 2.0];
        let ops = operands(&[("U", VELOCITY, &v)]);
        // An unknown quantity.
        let err = evaluate(&parse("U + T").unwrap(), &ops, 2).unwrap_err();
        assert!(err.contains("`T`"), "{err}");
        // Different dimensions cannot be added.
        let err = evaluate(&parse("U + 1").unwrap(), &ops, 2).unwrap_err();
        assert!(err.contains("different dimensions"), "{err}");
        // A division by zero.
        let err = evaluate(&parse("U / (U - 2)").unwrap(), &ops, 2).unwrap_err();
        assert!(err.contains("divides by zero"), "{err}");
        // Zero to the power zero.
        let err = evaluate(&parse("(U - 2)^0").unwrap(), &ops, 2).unwrap_err();
        assert!(err.contains("zero to the power zero"), "{err}");
        // A quantity of the wrong length.
        let short = [1.0];
        let ops = operands(&[("U", VELOCITY, &short)]);
        let err = evaluate(&parse("U * 2").unwrap(), &ops, 2).unwrap_err();
        assert!(err.contains("1 values"), "{err}");
        // No cells at all.
        let ops = operands(&[("U", VELOCITY, &[])]);
        assert!(evaluate(&parse("U").unwrap(), &ops, 0).is_err());
        // Division: dimensions subtract.
        let ops = operands(&[("p", PRESSURE, &[2.0, 4.0]), ("U", VELOCITY, &v)]);
        let (_, dimensions) = evaluate(&parse("p / U").unwrap(), &ops, 2).unwrap();
        assert_eq!(dimensions, [1.0, -2.0, -1.0, 0.0, 0.0, 0.0, 0.0]);
    }
}
