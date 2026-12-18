//! Terraform's language, as far as reading a project needs it: the blocks of
//! a file, their labels and arguments, and the names an argument's value
//! refers to. Nothing is worked out: a value is what is written.

use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Ident(String),
    Num(String),
    /// A quoted string or a heredoc, in its parts.
    Str(Vec<Part>),
    Punct(&'static str),
    Newline,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Part {
    Lit(String),
    /// What stands between `${` and `}`, or `%{` and `}`: read, and as it
    /// is written.
    Code(Vec<Token>, String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub tok: Tok,
    pub line: u32,
    /// Where it is in the file's text, in bytes.
    pub start: usize,
    pub end: usize,
}

impl Token {
    pub fn is(&self, punct: &str) -> bool {
        matches!(self.tok, Tok::Punct(p) if p == punct)
    }

    pub fn ident(&self) -> Option<&str> {
        match &self.tok {
            Tok::Ident(name) => Some(name),
            _ => None,
        }
    }
}

/// How deep `${` may stand in `${`, and blocks in blocks: deeper, a file is
/// not read further in.
const DEEPEST: usize = 48;

const PUNCT: [&str; 28] = [
    "...", "=>", "==", "!=", "<=", ">=", "&&", "||", "{", "}", "[", "]", "(", ")", "=", ",", ".",
    ":", "?", "+", "-", "*", "/", "%", "<", ">", "!", "~",
];

struct Lexer<'a> {
    text: &'a str,
    at: usize,
    line: u32,
    depth: usize,
}

impl Lexer<'_> {
    fn rest(&self) -> &str {
        &self.text[self.at..]
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.at += c.len_utf8();
        if c == '\n' {
            self.line += 1;
        }
        Some(c)
    }

    fn skip(&mut self, chars: usize) {
        for _ in 0..chars {
            self.bump();
        }
    }

    /// The tokens up to the end, or, `inside` a template's code, up to the
    /// `}` that closes it.
    fn tokens(&mut self, inside: bool) -> Vec<Token> {
        let mut out = Vec::new();
        let mut open = 0usize;
        while let Some(c) = self.peek() {
            let (start, line) = (self.at, self.line);
            let tok = match c {
                '\n' => {
                    self.bump();
                    Tok::Newline
                }
                c if c.is_whitespace() || c == '\u{feff}' => {
                    self.bump();
                    continue;
                }
                '#' => {
                    self.to_line_end();
                    continue;
                }
                '/' if self.rest().starts_with("//") => {
                    self.to_line_end();
                    continue;
                }
                '/' if self.rest().starts_with("/*") => {
                    self.skip(2);
                    while !self.rest().is_empty() && !self.rest().starts_with("*/") {
                        self.bump();
                    }
                    self.skip(2);
                    continue;
                }
                '"' => {
                    self.bump();
                    Tok::Str(self.template(None))
                }
                '<' if self.heredoc_ahead() => self.heredoc(),
                c if c.is_ascii_digit() => Tok::Num(self.number()),
                c if c.is_alphabetic() || c == '_' => Tok::Ident(self.ident()),
                '}' if inside && open == 0 => {
                    self.bump();
                    return out;
                }
                _ => match PUNCT.iter().find(|p| self.rest().starts_with(**p)) {
                    Some(punct) => {
                        self.skip(punct.len());
                        match *punct {
                            "{" => open += 1,
                            "}" => open = open.saturating_sub(1),
                            _ => {}
                        }
                        Tok::Punct(punct)
                    }
                    // Nothing of the language: passed over.
                    None => {
                        self.bump();
                        continue;
                    }
                },
            };
            out.push(Token {
                tok,
                line,
                start,
                end: self.at,
            });
        }
        out
    }

    fn to_line_end(&mut self) {
        while self.peek().is_some_and(|c| c != '\n') {
            self.bump();
        }
    }

    fn ident(&mut self) -> String {
        let start = self.at;
        while self
            .peek()
            .is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '-')
        {
            self.bump();
        }
        self.text[start..self.at].to_string()
    }

    fn number(&mut self) -> String {
        let start = self.at;
        let digits = |lexer: &mut Self| {
            while lexer.peek().is_some_and(|c| c.is_ascii_digit()) {
                lexer.bump();
            }
        };
        digits(self);
        let mut after = self.rest().chars();
        if after.next() == Some('.') && after.next().is_some_and(|c| c.is_ascii_digit()) {
            self.bump();
            digits(self);
        }
        let mut after = self.rest().chars();
        if matches!(after.next(), Some('e' | 'E')) {
            let sign = matches!(after.clone().next(), Some('+' | '-'));
            if sign {
                after.next();
            }
            if after.next().is_some_and(|c| c.is_ascii_digit()) {
                self.skip(1 + sign as usize);
                digits(self);
            }
        }
        self.text[start..self.at].to_string()
    }

    fn heredoc_ahead(&self) -> bool {
        let Some(after) = self.rest().strip_prefix("<<") else {
            return false;
        };
        let after = after.strip_prefix('-').unwrap_or(after);
        after
            .chars()
            .next()
            .is_some_and(|c| c.is_alphabetic() || c == '_')
    }

    /// A heredoc: the lines up to the one that is its marker alone.
    fn heredoc(&mut self) -> Tok {
        self.skip(2);
        if self.peek() == Some('-') {
            self.bump();
        }
        let marker = self.ident();
        self.to_line_end();
        self.bump();
        Tok::Str(self.template(Some(&marker)))
    }

    /// The parts of a string: one in quotes, whose opening quote is past,
    /// or a heredoc's lines up to its `marker`.
    fn template(&mut self, marker: Option<&str>) -> Vec<Part> {
        let mut parts = Vec::new();
        let mut lit = String::new();
        let mut line_start = true;
        loop {
            if let (Some(marker), true) = (marker, line_start) {
                let line = self.rest().split('\n').next().unwrap_or("");
                if line.trim() == marker {
                    // Its line's end stays: it ends the argument.
                    self.skip(line.trim_end_matches('\r').chars().count());
                    break;
                }
            }
            line_start = false;
            let Some(c) = self.peek() else { break };
            match c {
                '"' if marker.is_none() => {
                    self.bump();
                    break;
                }
                // Never closed: its line ends it.
                '\n' if marker.is_none() => break,
                '\n' => {
                    self.bump();
                    lit.push('\n');
                    line_start = true;
                }
                '\\' if marker.is_none() => {
                    self.bump();
                    match self.bump() {
                        Some('n') => lit.push('\n'),
                        Some('t') => lit.push('\t'),
                        Some('r') => lit.push('\r'),
                        Some('u') => lit.extend(self.escaped(4)),
                        Some('U') => lit.extend(self.escaped(8)),
                        Some(other) => lit.push(other),
                        None => {}
                    }
                }
                '$' | '%'
                    if self.rest()[1..].starts_with(c) && self.rest()[2..].starts_with('{') =>
                {
                    // `$${` is `${` itself, not code.
                    self.skip(3);
                    lit.push(c);
                    lit.push('{');
                }
                '$' | '%' if self.rest()[1..].starts_with('{') && self.depth < DEEPEST => {
                    self.skip(2);
                    if !lit.is_empty() {
                        parts.push(Part::Lit(std::mem::take(&mut lit)));
                    }
                    let start = self.at;
                    self.depth += 1;
                    let tokens = self.tokens(true);
                    self.depth -= 1;
                    let end = match self.text[..self.at].ends_with('}') {
                        true => self.at - 1,
                        false => self.at,
                    };
                    let written = self.text[start..end.max(start)].trim().to_string();
                    parts.push(Part::Code(tokens, written));
                }
                c => {
                    self.bump();
                    lit.push(c);
                }
            }
        }
        if !lit.is_empty() || parts.is_empty() {
            parts.push(Part::Lit(lit));
        }
        parts
    }

    fn escaped(&mut self, digits: usize) -> Option<char> {
        let hex = self.rest().get(..digits)?;
        let c = char::from_u32(u32::from_str_radix(hex, 16).ok()?)?;
        self.skip(digits);
        Some(c)
    }
}

/// `text` as a string of Terraform's, its `${…}` read: one that came from
/// elsewhere than a file of its language, where nothing is escaped.
pub fn template(text: &str, line: u32) -> Tok {
    let mut lexer = Lexer {
        text,
        at: 0,
        line,
        depth: 0,
    };
    Tok::Str(lexer.template(Some("\u{0}")))
}

pub fn lex(text: &str) -> Vec<Token> {
    let mut lexer = Lexer {
        text,
        at: 0,
        line: 1,
        depth: 0,
    };
    lexer.tokens(false)
}

// -- blocks -------------------------------------------------------------------

/// What stands between a block's braces, or in a file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Body {
    pub attrs: Vec<Attr>,
    pub blocks: Vec<Block>,
}

/// An argument: `name = value`.
#[derive(Debug, Clone, PartialEq)]
pub struct Attr {
    pub name: String,
    pub line: u32,
    /// Its value, read.
    pub expr: Vec<Token>,
    /// Its value, as it is written.
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    /// `resource`, `variable`, `ingress`, …
    pub kind: String,
    pub labels: Vec<String>,
    pub line: u32,
    /// The line of its closing brace.
    pub end: u32,
    pub body: Body,
}

impl Body {
    pub fn attr(&self, name: &str) -> Option<&Attr> {
        self.attrs.iter().find(|a| a.name == name)
    }

    /// What `name` is set to, where that is written out.
    pub fn value(&self, name: &str) -> Option<Value> {
        self.attr(name).map(|a| value(&a.expr))
    }

    /// The text `name` is set to, where it is a plain string.
    pub fn text(&self, name: &str) -> Option<String> {
        match self.value(name)? {
            Value::Str(text) => Some(text),
            _ => None,
        }
    }

    pub fn blocks<'a>(&'a self, kind: &'a str) -> impl Iterator<Item = &'a Block> {
        self.blocks.iter().filter(move |b| b.kind == kind)
    }
}

/// A file, read.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct File {
    pub body: Body,
    /// All of it was understood. Where not, what is not declared in it may
    /// only not have been read.
    pub whole: bool,
}

struct Parser<'a> {
    text: &'a str,
    tokens: Vec<Token>,
    at: usize,
    whole: bool,
}

impl Parser<'_> {
    fn here(&self) -> Option<&Token> {
        self.tokens.get(self.at)
    }

    fn is(&self, punct: &str) -> bool {
        self.here().is_some_and(|t| t.is(punct))
    }

    /// Past the rest of the line: what could not be read. What follows
    /// it is read again, so that one bad line loses one line.
    fn lost(&mut self) {
        self.whole = false;
        while self.here().is_some_and(|t| t.tok != Tok::Newline) {
            self.at += 1;
        }
    }

    /// A body: to the file's end, or, `inner`, past the brace that closes
    /// it. With it, the line it ends on.
    fn body(&mut self, inner: bool, depth: usize) -> (Body, u32) {
        let mut body = Body::default();
        loop {
            while self.here().is_some_and(|t| t.tok == Tok::Newline) {
                self.at += 1;
            }
            let Some(token) = self.here() else {
                self.whole &= !inner;
                let last = self.tokens.last().map_or(1, |t| t.line);
                return (body, last);
            };
            let line = token.line;
            match &token.tok {
                Tok::Punct("}") if inner => {
                    self.at += 1;
                    return (body, line);
                }
                Tok::Ident(name) => {
                    let name = name.clone();
                    self.at += 1;
                    if self.is("=") {
                        self.at += 1;
                        let expr = self.expr();
                        let text = match (expr.first(), expr.last()) {
                            (Some(first), Some(last)) => self.text[first.start..last.end].into(),
                            _ => String::new(),
                        };
                        body.attrs.push(Attr {
                            name,
                            line,
                            expr,
                            text,
                        });
                        continue;
                    }
                    let mut labels = Vec::new();
                    while let Some(token) = self.here() {
                        match &token.tok {
                            Tok::Ident(label) => labels.push(label.clone()),
                            Tok::Str(parts) => labels.push(literal(parts).unwrap_or_default()),
                            _ => break,
                        }
                        self.at += 1;
                    }
                    if !self.is("{") || depth >= DEEPEST {
                        self.lost();
                        continue;
                    }
                    self.at += 1;
                    let (inner_body, end) = self.body(true, depth + 1);
                    body.blocks.push(Block {
                        kind: name,
                        labels,
                        line,
                        end,
                        body: inner_body,
                    });
                }
                // A brace that closes nothing, or no name: passed over.
                _ => self.lost(),
            }
        }
    }

    /// An argument's value: up to its line's end, or the brace that closes
    /// the block it is in. Lines end nothing within brackets.
    fn expr(&mut self) -> Vec<Token> {
        let start = self.at;
        let mut open = 0usize;
        while let Some(token) = self.here() {
            match &token.tok {
                Tok::Newline if open == 0 => break,
                Tok::Punct("{" | "[" | "(") => open += 1,
                Tok::Punct("}" | "]" | ")") if open == 0 => break,
                Tok::Punct("}" | "]" | ")") => open -= 1,
                _ => {}
            }
            self.at += 1;
        }
        self.whole &= open == 0;
        self.tokens[start..self.at].to_vec()
    }
}

pub fn parse(text: &str) -> File {
    let mut parser = Parser {
        text,
        tokens: lex(text),
        at: 0,
        whole: true,
    };
    let (body, _) = parser.body(false, 0);
    File {
        body,
        whole: parser.whole,
    }
}

// -- values -------------------------------------------------------------------

/// What an argument is set to, where that is written out.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Str(String),
    /// A string with `${…}` in it, as it is written.
    Template(String),
    Num(String),
    Bool(bool),
    Null,
    List(Vec<Value>),
    Object(Vec<(String, Value)>),
    /// What Terraform works out as it runs.
    Other,
}

impl Value {
    pub fn text(&self) -> Option<&str> {
        match self {
            Value::Str(text) => Some(text),
            _ => None,
        }
    }

    /// A list's values; a single value is a list of itself, as Terraform
    /// takes one where it expects several.
    pub fn list(&self) -> Vec<&Value> {
        match self {
            Value::List(values) => values.iter().collect(),
            Value::Null | Value::Other => Vec::new(),
            one => vec![one],
        }
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Object(pairs) => pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn is_true(&self) -> bool {
        matches!(self, Value::Bool(true)) || self.text() == Some("true")
    }
}

/// The text of a string with no code in it.
pub fn literal(parts: &[Part]) -> Option<String> {
    match parts {
        [Part::Lit(text)] => Some(text.clone()),
        _ => None,
    }
}

/// A string as it is written, its code between `${` and `}`.
fn written(parts: &[Part]) -> String {
    let mut out = String::new();
    for part in parts {
        match part {
            Part::Lit(text) => out.push_str(text),
            Part::Code(_, code) => {
                out.push_str("${");
                out.push_str(code);
                out.push('}');
            }
        }
    }
    out
}

/// `tokens` without the line ends around them.
fn trimmed(tokens: &[Token]) -> &[Token] {
    let line_end = |t: &Token| t.tok == Tok::Newline;
    let start = tokens.iter().position(|t| !line_end(t));
    let end = tokens.iter().rposition(|t| !line_end(t));
    match (start, end) {
        (Some(start), Some(end)) => &tokens[start..=end],
        _ => &[],
    }
}

/// Where the bracket that opens at `tokens[at]` closes.
pub fn closes(tokens: &[Token], at: usize) -> Option<usize> {
    if !matches!(tokens.get(at)?.tok, Tok::Punct("{" | "[" | "(")) {
        return None;
    }
    let mut open = 0usize;
    for (n, token) in tokens.iter().enumerate().skip(at) {
        match &token.tok {
            Tok::Punct("{" | "[" | "(") => open += 1,
            Tok::Punct("}" | "]" | ")") => {
                open = open.checked_sub(1)?;
                if open == 0 {
                    return Some(n);
                }
            }
            _ => {}
        }
    }
    None
}

/// `tokens` at each of `ends` that stands in no bracket.
fn split<'a>(tokens: &'a [Token], ends: &[Tok]) -> Vec<&'a [Token]> {
    let mut out = Vec::new();
    let (mut open, mut start) = (0usize, 0usize);
    for (n, token) in tokens.iter().enumerate() {
        match &token.tok {
            Tok::Punct("{" | "[" | "(") => open += 1,
            Tok::Punct("}" | "]" | ")") => open = open.saturating_sub(1),
            tok if open == 0 && ends.contains(tok) => {
                out.push(&tokens[start..n]);
                start = n + 1;
            }
            _ => {}
        }
    }
    out.push(&tokens[start..]);
    out.into_iter()
        .map(trimmed)
        .filter(|part| !part.is_empty())
        .collect()
}

pub fn value(expr: &[Token]) -> Value {
    value_in(expr, 0)
}

fn value_in(expr: &[Token], depth: usize) -> Value {
    let expr = trimmed(expr);
    let (Some(first), Some(last)) = (expr.first(), expr.last()) else {
        return Value::Other;
    };
    if let [one] = expr {
        return match &one.tok {
            Tok::Str(parts) => match literal(parts) {
                Some(text) => Value::Str(text),
                None => Value::Template(written(parts)),
            },
            Tok::Num(n) => Value::Num(n.clone()),
            Tok::Ident(word) => match word.as_str() {
                "true" => Value::Bool(true),
                "false" => Value::Bool(false),
                "null" => Value::Null,
                _ => Value::Other,
            },
            _ => Value::Other,
        };
    }
    if let [minus, number] = expr {
        if let (true, Tok::Num(n)) = (minus.is("-"), &number.tok) {
            return Value::Num(format!("-{n}"));
        }
    }
    // One pair of brackets around it all, and not a `for`.
    let around = closes(expr, 0) == Some(expr.len() - 1) && depth < DEEPEST;
    let inner = &expr[1..expr.len() - 1];
    let loops = trimmed(inner).first().and_then(Token::ident) == Some("for");
    if !around || loops {
        return Value::Other;
    }
    let comma = Tok::Punct(",");
    if first.is("[") && last.is("]") {
        let items = split(inner, std::slice::from_ref(&comma));
        return Value::List(items.into_iter().map(|i| value_in(i, depth + 1)).collect());
    }
    if first.is("{") && last.is("}") {
        let mut pairs = Vec::new();
        for item in split(inner, &[comma, Tok::Newline]) {
            let key = match &item[0].tok {
                Tok::Ident(name) => name.clone(),
                Tok::Str(parts) => written(parts),
                _ => continue,
            };
            match item.get(1) {
                Some(sign) if sign.is("=") || sign.is(":") => {
                    pairs.push((key, value_in(&item[2..], depth + 1)));
                }
                _ => continue,
            }
        }
        return Value::Object(pairs);
    }
    Value::Other
}

// -- names --------------------------------------------------------------------

/// A name a value refers to, in its parts: `aws_s3_bucket.logs.arn` is
/// `aws_s3_bucket`, `logs`, `arn`. What is in brackets is left out.
#[derive(Debug, Clone, PartialEq)]
pub struct Ref {
    pub parts: Vec<String>,
    pub line: u32,
}

/// The names `expr` refers to, but those a `for` in it makes.
pub fn refs(expr: &[Token]) -> Vec<Ref> {
    let mut made = BTreeSet::new();
    loops(expr, true, &mut made);
    let mut out = Vec::new();
    names(expr, &made, &mut out);
    out
}

/// The names the `for`s of `tokens` give what they go through.
fn loops(tokens: &[Token], first: bool, made: &mut BTreeSet<String>) {
    for (n, token) in tokens.iter().enumerate() {
        match &token.tok {
            Tok::Str(parts) => {
                for part in parts {
                    if let Part::Code(code, _) = part {
                        loops(code, true, made);
                    }
                }
            }
            Tok::Ident(word) if word == "for" => {
                let before = tokens[..n].iter().rev().find(|t| t.tok != Tok::Newline);
                let opens = match before {
                    Some(before) => before.is("[") || before.is("{") || before.is("~"),
                    None => first,
                };
                if !opens {
                    continue;
                }
                for token in &tokens[n + 1..] {
                    match token.ident() {
                        Some("in") => break,
                        Some(name) => {
                            made.insert(name.to_string());
                        }
                        None if token.is(",") => {}
                        None => break,
                    }
                }
            }
            _ => {}
        }
    }
}

fn names(tokens: &[Token], made: &BTreeSet<String>, out: &mut Vec<Ref>) {
    for (n, token) in tokens.iter().enumerate() {
        let name = match &token.tok {
            Tok::Str(parts) => {
                for part in parts {
                    if let Part::Code(code, _) = part {
                        names(code, made, out);
                    }
                }
                continue;
            }
            Tok::Ident(name) => name,
            _ => continue,
        };
        let before = n.checked_sub(1).map(|n| &tokens[n]);
        let after = tokens.get(n + 1);
        // Part of a name already taken, a function, or an object's key.
        let key_place = before.is_none_or(|b| b.is("{") || b.is(",") || b.tok == Tok::Newline);
        if before.is_some_and(|b| b.is("."))
            || after.is_some_and(|a| a.is("(") || a.is("="))
            || (after.is_some_and(|a| a.is(":")) && key_place)
            || made.contains(name)
        {
            continue;
        }
        let mut parts = vec![name.clone()];
        let mut at = n + 1;
        while let Some(token) = tokens.get(at) {
            if token.is(".") {
                match tokens.get(at + 1).map(|t| &t.tok) {
                    Some(Tok::Ident(part)) => parts.push(part.clone()),
                    // An index the old way, or every one of them.
                    Some(Tok::Num(_) | Tok::Punct("*")) => {}
                    _ => break,
                }
                at += 2;
            } else if token.is("[") {
                match closes(tokens, at) {
                    Some(end) => at = end + 1,
                    None => break,
                }
            } else {
                break;
            }
        }
        if parts.len() > 1 {
            out.push(Ref {
                parts,
                line: token.line,
            });
        }
    }
}

/// A function's calls in `tokens`, however deep: each with what it is given
/// first.
pub fn calls<'a>(tokens: &'a [Token], out: &mut Vec<(&'a str, &'a [Token])>) {
    for (n, token) in tokens.iter().enumerate() {
        match &token.tok {
            Tok::Str(parts) => {
                for part in parts {
                    if let Part::Code(code, _) = part {
                        calls(code, out);
                    }
                }
            }
            Tok::Ident(name) if tokens.get(n + 1).is_some_and(|t| t.is("(")) => {
                let Some(end) = closes(tokens, n + 1) else {
                    continue;
                };
                let given = split(&tokens[n + 2..end], &[Tok::Punct(",")]);
                out.push((name, given.first().copied().unwrap_or(&[])));
            }
            _ => {}
        }
    }
}

/// Every string in `tokens`, however deep, in its parts.
pub fn strings<'a>(tokens: &'a [Token], out: &mut Vec<(&'a [Part], u32)>) {
    for token in tokens {
        if let Tok::Str(parts) = &token.tok {
            out.push((parts, token.line));
            for part in parts {
                if let Part::Code(code, _) = part {
                    strings(code, out);
                }
            }
        }
    }
}
