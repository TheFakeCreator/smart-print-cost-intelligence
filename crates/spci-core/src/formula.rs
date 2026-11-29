use std::collections::HashMap;
use thiserror::Error;

const MAX_AST_DEPTH: usize = 32;
const MAX_TOKENS: usize = 256;

#[derive(Debug, Error, PartialEq)]
pub enum FormulaError {
    #[error("Unexpected token '{0}' at position {1}")]
    UnexpectedToken(String, usize),
    #[error("Unexpected end of expression")]
    UnexpectedEof,
    #[error("Unknown variable '{0}'")]
    UnknownVariable(String),
    #[error("Unknown function '{0}' or wrong arity")]
    InvalidFunction(String),
    #[error("Division by zero")]
    DivisionByZero,
    #[error("Expression exceeds maximum nesting depth ({MAX_AST_DEPTH})")]
    MaxDepthExceeded,
    #[error("Expression exceeds maximum token limit ({MAX_TOKENS})")]
    MaxTokensExceeded,
    #[error("Result is non-finite (NaN or Infinity)")]
    NonFiniteResult,
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(f64),
    Ident(String),
    Plus,
    Minus,
    Star,
    Slash,
    LParen,
    RParen,
    Comma,
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
    And,
    Or,
}

fn tokenize(input: &str) -> Result<Vec<(Token, usize)>, FormulaError> {
    let bytes = input.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();

    while i < bytes.len() {
        if out.len() >= MAX_TOKENS {
            return Err(FormulaError::MaxTokensExceeded);
        }
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b.is_ascii_digit() || b == b'.' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
            }
            let num: f64 = input[start..i]
                .parse()
                .map_err(|_| FormulaError::UnexpectedToken(input[start..i].to_string(), start))?;
            out.push((Token::Number(num), start));
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            out.push((Token::Ident(input[start..i].to_string()), start));
            continue;
        }

        let two = if i + 1 < bytes.len() {
            Some(&input[i..i + 2])
        } else {
            None
        };
        if let Some(op) = two {
            let tok = match op {
                "<=" => Some(Token::Le),
                ">=" => Some(Token::Ge),
                "==" => Some(Token::Eq),
                "!=" => Some(Token::Ne),
                "&&" => Some(Token::And),
                "||" => Some(Token::Or),
                _ => None,
            };
            if let Some(t) = tok {
                out.push((t, i));
                i += 2;
                continue;
            }
        }

        let tok = match b {
            b'+' => Token::Plus,
            b'-' => Token::Minus,
            b'*' => Token::Star,
            b'/' => Token::Slash,
            b'(' => Token::LParen,
            b')' => Token::RParen,
            b',' => Token::Comma,
            b'<' => Token::Lt,
            b'>' => Token::Gt,
            other => {
                return Err(FormulaError::UnexpectedToken(
                    (other as char).to_string(),
                    i,
                ))
            }
        };
        out.push((tok, i));
        i += 1;
    }

    Ok(out)
}

#[derive(Debug, Clone)]
pub enum Expr {
    Num(f64),
    Var(String),
    Neg(Box<Expr>),
    BinOp {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    Call {
        name: String,
        args: Vec<Expr>,
    },
}

#[derive(Debug, Clone, Copy)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
    And,
    Or,
}

struct Parser<'a> {
    tokens: &'a [(Token, usize)],
    pos: usize,
    depth: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos).map(|(t, _)| t)
    }

    fn bump(&mut self) -> Option<&(Token, usize)> {
        let tok = self.tokens.get(self.pos);
        if tok.is_some() {
            self.pos += 1;
        }
        tok
    }

    fn enter(&mut self) -> Result<(), FormulaError> {
        self.depth += 1;
        if self.depth > MAX_AST_DEPTH {
            Err(FormulaError::MaxDepthExceeded)
        } else {
            Ok(())
        }
    }

    fn exit(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    fn parse_or(&mut self) -> Result<Expr, FormulaError> {
        self.enter()?;
        let mut lhs = self.parse_and()?;
        while matches!(self.peek(), Some(Token::Or)) {
            self.bump();
            let rhs = self.parse_and()?;
            lhs = Expr::BinOp {
                op: BinOp::Or,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        self.exit();
        Ok(lhs)
    }

    fn parse_and(&mut self) -> Result<Expr, FormulaError> {
        let mut lhs = self.parse_cmp()?;
        while matches!(self.peek(), Some(Token::And)) {
            self.bump();
            let rhs = self.parse_cmp()?;
            lhs = Expr::BinOp {
                op: BinOp::And,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_cmp(&mut self) -> Result<Expr, FormulaError> {
        let mut lhs = self.parse_add()?;
        while let Some(tok) = self.peek() {
            let op = match tok {
                Token::Lt => BinOp::Lt,
                Token::Le => BinOp::Le,
                Token::Gt => BinOp::Gt,
                Token::Ge => BinOp::Ge,
                Token::Eq => BinOp::Eq,
                Token::Ne => BinOp::Ne,
                _ => break,
            };
            self.bump();
            let rhs = self.parse_add()?;
            lhs = Expr::BinOp {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_add(&mut self) -> Result<Expr, FormulaError> {
        let mut lhs = self.parse_mul()?;
        while let Some(tok) = self.peek() {
            let op = match tok {
                Token::Plus => BinOp::Add,
                Token::Minus => BinOp::Sub,
                _ => break,
            };
            self.bump();
            let rhs = self.parse_mul()?;
            lhs = Expr::BinOp {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_mul(&mut self) -> Result<Expr, FormulaError> {
        let mut lhs = self.parse_unary()?;
        while let Some(tok) = self.peek() {
            let op = match tok {
                Token::Star => BinOp::Mul,
                Token::Slash => BinOp::Div,
                _ => break,
            };
            self.bump();
            let rhs = self.parse_unary()?;
            lhs = Expr::BinOp {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self) -> Result<Expr, FormulaError> {
        if matches!(self.peek(), Some(Token::Minus)) {
            self.bump();
            let inner = self.parse_unary()?;
            return Ok(Expr::Neg(Box::new(inner)));
        }
        self.parse_primary()
    }

    fn parse_primary(&mut self) -> Result<Expr, FormulaError> {
        let Some((tok, pos)) = self.bump().cloned() else {
            return Err(FormulaError::UnexpectedEof);
        };
        match tok {
            Token::Number(n) => Ok(Expr::Num(n)),
            Token::Ident(name) => {
                if matches!(self.peek(), Some(Token::LParen)) {
                    self.bump(); // '('
                    let mut args = Vec::new();
                    if !matches!(self.peek(), Some(Token::RParen)) {
                        loop {
                            args.push(self.parse_or()?);
                            if matches!(self.peek(), Some(Token::Comma)) {
                                self.bump();
                            } else {
                                break;
                            }
                        }
                    }
                    match self.bump() {
                        Some((Token::RParen, _)) => Ok(Expr::Call { name, args }),
                        Some((t, p)) => Err(FormulaError::UnexpectedToken(format!("{t:?}"), *p)),
                        None => Err(FormulaError::UnexpectedEof),
                    }
                } else {
                    Ok(Expr::Var(name))
                }
            }
            Token::LParen => {
                let inner = self.parse_or()?;
                match self.bump() {
                    Some((Token::RParen, _)) => Ok(inner),
                    Some((t, p)) => Err(FormulaError::UnexpectedToken(format!("{t:?}"), *p)),
                    None => Err(FormulaError::UnexpectedEof),
                }
            }
            other => Err(FormulaError::UnexpectedToken(format!("{other:?}"), pos)),
        }
    }
}

/// Parses and evaluates a sandboxed pricing formula against a read-only variable map.
pub fn evaluate_formula(expr_str: &str, vars: &HashMap<String, f64>) -> Result<f64, FormulaError> {
    let tokens = tokenize(expr_str)?;
    let mut parser = Parser {
        tokens: &tokens,
        pos: 0,
        depth: 0,
    };
    let ast = parser.parse_or()?;
    if let Some((tok, pos)) = parser.tokens.get(parser.pos) {
        return Err(FormulaError::UnexpectedToken(format!("{tok:?}"), *pos));
    }
    let val = eval_ast(&ast, vars)?;
    if !val.is_finite() {
        return Err(FormulaError::NonFiniteResult);
    }
    Ok(val)
}

fn eval_ast(ast: &Expr, vars: &HashMap<String, f64>) -> Result<f64, FormulaError> {
    match ast {
        Expr::Num(n) => Ok(*n),
        Expr::Var(name) => vars
            .get(name)
            .copied()
            .ok_or_else(|| FormulaError::UnknownVariable(name.clone())),
        Expr::Neg(inner) => Ok(-eval_ast(inner, vars)?),
        Expr::BinOp { op, lhs, rhs } => {
            let l = eval_ast(lhs, vars)?;
            let r = eval_ast(rhs, vars)?;
            let res = match op {
                BinOp::Add => l + r,
                BinOp::Sub => l - r,
                BinOp::Mul => l * r,
                BinOp::Div => {
                    if r.abs() < f64::EPSILON {
                        return Err(FormulaError::DivisionByZero);
                    }
                    l / r
                }
                BinOp::Lt => bool_num(l < r),
                BinOp::Le => bool_num(l <= r),
                BinOp::Gt => bool_num(l > r),
                BinOp::Ge => bool_num(l >= r),
                BinOp::Eq => bool_num((l - r).abs() < 1e-9),
                BinOp::Ne => bool_num((l - r).abs() >= 1e-9),
                BinOp::And => bool_num(l != 0.0 && r != 0.0),
                BinOp::Or => bool_num(l != 0.0 || r != 0.0),
            };
            Ok(res)
        }
        Expr::Call { name, args } => match (name.as_str(), args.as_slice()) {
            ("if", [cond, t_br, f_br]) => {
                if eval_ast(cond, vars)? != 0.0 {
                    eval_ast(t_br, vars)
                } else {
                    eval_ast(f_br, vars)
                }
            }
            ("min", [a, b]) => Ok(eval_ast(a, vars)?.min(eval_ast(b, vars)?)),
            ("max", [a, b]) => Ok(eval_ast(a, vars)?.max(eval_ast(b, vars)?)),
            ("ceil", [a]) => Ok(eval_ast(a, vars)?.ceil()),
            ("floor", [a]) => Ok(eval_ast(a, vars)?.floor()),
            ("round", [a]) => Ok(eval_ast(a, vars)?.round()),
            _ => Err(FormulaError::InvalidFunction(name.clone())),
        },
    }
}

fn bool_num(b: bool) -> f64 {
    if b { 1.0 } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_master_margin_formula_with_minimum_charge() {
        let mut vars = HashMap::new();
        vars.insert("B".into(), 10.0);
        vars.insert("m".into(), 0.20);
        vars.insert("tau".into(), 0.18);
        vars.insert("min_charge".into(), 5.0);

        let price = evaluate_formula("max(min_charge, (B / (1 - m)) * (1 + tau))", &vars).unwrap();
        assert!((price - 14.75).abs() < 1e-6);
    }

    #[test]
    fn evaluates_conditional_bulk_discount() {
        let mut vars = HashMap::new();
        vars.insert("B".into(), 100.0);
        vars.insert("pages".into(), 75.0);

        let price = evaluate_formula("if(pages > 50, B * 1.10, B * 1.25)", &vars).unwrap();
        assert!((price - 110.0).abs() < 1e-6);
    }

    #[test]
    fn rejects_division_by_zero_and_unknown_variables() {
        let vars = HashMap::new();
        assert_eq!(
            evaluate_formula("10 / 0", &vars).unwrap_err(),
            FormulaError::DivisionByZero
        );
        assert_eq!(
            evaluate_formula("B * 2", &vars).unwrap_err(),
            FormulaError::UnknownVariable("B".into())
        );
    }

    #[test]
    fn rejects_excessive_nesting_depth() {
        let vars = HashMap::new();
        let deep = "(".repeat(40) + "1" + &")".repeat(40);
        assert_eq!(
            evaluate_formula(&deep, &vars).unwrap_err(),
            FormulaError::MaxDepthExceeded
        );
    }
}
