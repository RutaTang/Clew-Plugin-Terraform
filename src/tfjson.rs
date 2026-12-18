//! Terraform written as JSON (`.tf.json`), read into the same blocks and
//! arguments as the rest; and JSON itself, for a policy written as text.

use crate::hcl::{self, Attr, Block, Body, File, Tok, Token, Value};

/// A JSON value, with the line of each of an object's keys.
#[derive(Debug, Clone, PartialEq)]
enum Json {
    Null,
    Bool(bool),
    Num(String),
    Str(String),
    List(Vec<Json>),
    Object(Vec<(String, Json, u32)>),
}

/// How deep values may be in each other.
const DEEPEST: usize = 64;

struct Reader<'a> {
    text: &'a str,
    at: usize,
    line: u32,
    depth: usize,
}

impl Reader<'_> {
    fn peek(&self) -> Option<char> {
        self.text[self.at..].chars().next()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.at += c.len_utf8();
        if c == '\n' {
            self.line += 1;
        }
        Some(c)
    }

    fn space(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.bump();
        }
    }

    fn take(&mut self, word: &str) -> Option<()> {
        self.text[self.at..].starts_with(word).then(|| {
            self.at += word.len();
        })
    }

    fn value(&mut self) -> Option<Json> {
        self.space();
        match self.peek()? {
            'n' => self.take("null").map(|_| Json::Null),
            't' => self.take("true").map(|_| Json::Bool(true)),
            'f' => self.take("false").map(|_| Json::Bool(false)),
            '"' => self.string().map(Json::Str),
            '[' => {
                self.bump();
                self.depth += 1;
                if self.depth > DEEPEST {
                    return None;
                }
                let mut items = Vec::new();
                loop {
                    self.space();
                    if self.peek()? == ']' {
                        self.bump();
                        break;
                    }
                    items.push(self.value()?);
                    self.space();
                    match self.bump()? {
                        ',' => {}
                        ']' => break,
                        _ => return None,
                    }
                }
                self.depth -= 1;
                Some(Json::List(items))
            }
            '{' => {
                self.bump();
                self.depth += 1;
                if self.depth > DEEPEST {
                    return None;
                }
                let mut pairs = Vec::new();
                loop {
                    self.space();
                    if self.peek()? == '}' {
                        self.bump();
                        break;
                    }
                    let line = self.line;
                    let key = self.string()?;
                    self.space();
                    if self.bump()? != ':' {
                        return None;
                    }
                    pairs.push((key, self.value()?, line));
                    self.space();
                    match self.bump()? {
                        ',' => {}
                        '}' => break,
                        _ => return None,
                    }
                }
                self.depth -= 1;
                Some(Json::Object(pairs))
            }
            c if c == '-' || c.is_ascii_digit() => {
                let start = self.at;
                while self
                    .peek()
                    .is_some_and(|c| c.is_ascii_digit() || "+-.eE".contains(c))
                {
                    self.bump();
                }
                Some(Json::Num(self.text[start..self.at].to_string()))
            }
            _ => None,
        }
    }

    fn string(&mut self) -> Option<String> {
        if self.bump()? != '"' {
            return None;
        }
        let mut out = String::new();
        loop {
            match self.bump()? {
                '"' => return Some(out),
                '\\' => match self.bump()? {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    'r' => out.push('\r'),
                    'b' => out.push('\u{8}'),
                    'f' => out.push('\u{c}'),
                    'u' => {
                        let hex = self.text.get(self.at..self.at + 4)?;
                        let code = u32::from_str_radix(hex, 16).ok()?;
                        self.at += 4;
                        // Half of a pair stands for nothing alone.
                        out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                    }
                    other => out.push(other),
                },
                c => out.push(c),
            }
        }
    }
}

fn json(text: &str) -> Option<Json> {
    let mut reader = Reader {
        text: text.trim_start_matches('\u{feff}'),
        at: 0,
        line: 1,
        depth: 0,
    };
    let value = reader.value()?;
    reader.space();
    (reader.at == reader.text.len()).then_some(value)
}

fn plain(json: &Json) -> Value {
    match json {
        Json::Null => Value::Null,
        Json::Bool(b) => Value::Bool(*b),
        Json::Num(n) => Value::Num(n.clone()),
        Json::Str(s) => Value::Str(s.clone()),
        Json::List(items) => Value::List(items.iter().map(plain).collect()),
        Json::Object(pairs) => Value::Object(
            pairs
                .iter()
                .map(|(k, v, _)| (k.clone(), plain(v)))
                .collect(),
        ),
    }
}

/// `text` as a value, where it is JSON: a policy written out as text.
pub fn value(text: &str) -> Option<Value> {
    json(text).as_ref().map(plain)
}

/// A JSON value as the tokens Terraform's own language would have for it,
/// all on `line`: its strings are templates there too.
fn tokens(json: &Json, line: u32, out: &mut Vec<Token>) {
    let mut push = |tok: Tok| {
        out.push(Token {
            tok,
            line,
            start: 0,
            end: 0,
        })
    };
    match json {
        Json::Null => push(Tok::Ident("null".into())),
        Json::Bool(b) => push(Tok::Ident(b.to_string())),
        Json::Num(n) => match n.strip_prefix('-') {
            Some(rest) => {
                push(Tok::Punct("-"));
                push(Tok::Num(rest.to_string()));
            }
            None => push(Tok::Num(n.clone())),
        },
        Json::Str(s) => push(hcl::template(s, line)),
        Json::List(items) => {
            push(Tok::Punct("["));
            for (n, item) in items.iter().enumerate() {
                if n > 0 {
                    out.push(Token {
                        tok: Tok::Punct(","),
                        line,
                        start: 0,
                        end: 0,
                    });
                }
                tokens(item, line, out);
            }
            out.push(Token {
                tok: Tok::Punct("]"),
                line,
                start: 0,
                end: 0,
            });
        }
        Json::Object(pairs) => {
            push(Tok::Punct("{"));
            for (n, (key, value, at)) in pairs.iter().enumerate() {
                let mut one = |tok: Tok| {
                    out.push(Token {
                        tok,
                        line: *at,
                        start: 0,
                        end: 0,
                    })
                };
                if n > 0 {
                    one(Tok::Punct(","));
                }
                one(Tok::Str(vec![hcl::Part::Lit(key.clone())]));
                one(Tok::Punct("="));
                tokens(value, *at, out);
            }
            out.push(Token {
                tok: Tok::Punct("}"),
                line,
                start: 0,
                end: 0,
            });
        }
    }
}

/// A JSON value as it is shown.
fn shown(json: &Json) -> String {
    match json {
        Json::Null => "null".into(),
        Json::Bool(b) => b.to_string(),
        Json::Num(n) => n.clone(),
        Json::Str(s) => format!("\"{s}\""),
        Json::List(items) => {
            let items: Vec<String> = items.iter().map(shown).collect();
            format!("[{}]", items.join(", "))
        }
        Json::Object(pairs) => {
            let pairs = pairs.iter().map(|(k, v, _)| format!("{k} = {}", shown(v)));
            format!("{{ {} }}", pairs.collect::<Vec<_>>().join(", "))
        }
    }
}

fn attr(name: &str, value: &Json, line: u32) -> Attr {
    let mut expr = Vec::new();
    tokens(value, line, &mut expr);
    Attr {
        name: name.to_string(),
        line,
        expr,
        text: shown(value),
    }
}

/// An object's pairs as a body's arguments; those of `nested`, as blocks
/// with that many labels.
fn body(pairs: &[(String, Json, u32)], nested: &[(&str, usize)]) -> Body {
    let mut out = Body::default();
    for (key, value, line) in pairs {
        match nested.iter().find(|(kind, _)| kind == key) {
            Some((kind, labels)) => blocks(kind, *labels, value, &[], *line, &mut out.blocks),
            // A note, as JSON has no comments.
            None if key == "//" => {}
            None => out.attrs.push(attr(key, value, *line)),
        }
    }
    out
}

/// The blocks of `kind` that `value` holds: an object for each label, and
/// a list wherever several are meant.
fn blocks(
    kind: &str,
    labels: usize,
    value: &Json,
    named: &[String],
    line: u32,
    out: &mut Vec<Block>,
) {
    match value {
        Json::List(items) => {
            for item in items {
                blocks(kind, labels, item, named, line, out);
            }
        }
        Json::Object(pairs) if labels > 0 => {
            for (label, value, line) in pairs {
                let mut named = named.to_vec();
                named.push(label.clone());
                blocks(kind, labels - 1, value, &named, *line, out);
            }
        }
        Json::Object(pairs) => {
            let nested: &[(&str, usize)] = match kind {
                "terraform" => &[("required_providers", 0), ("backend", 1), ("cloud", 0)],
                _ => &[],
            };
            let last = pairs.iter().map(|(_, _, line)| *line).max();
            out.push(Block {
                kind: kind.to_string(),
                labels: named.to_vec(),
                line,
                end: last.unwrap_or(line).max(line),
                body: body(pairs, nested),
            });
        }
        _ => {}
    }
}

/// A file of Terraform written as JSON, or of variables' values.
pub fn read(text: &str) -> Option<File> {
    let Json::Object(pairs) = json(text)? else {
        return None;
    };
    let top = [
        ("resource", 2),
        ("data", 2),
        ("ephemeral", 2),
        ("module", 1),
        ("variable", 1),
        ("output", 1),
        ("provider", 1),
        ("locals", 0),
        ("terraform", 0),
    ];
    Some(File {
        body: body(&pairs, &top),
        whole: true,
    })
}
