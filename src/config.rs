//! A module: a folder's Terraform files read as one — what it makes, what it
//! takes and gives, and what each thing in it refers to.

use std::collections::{BTreeMap, BTreeSet};

use crate::hcl::{self, Attr, Block, Body, Tok, Value};

/// A line of a file of the project.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    pub path: String,
    pub line: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Resource,
    Data,
    Call,
    Variable,
    Output,
    Local,
    Provider,
}

/// Something a module declares.
#[derive(Debug, Clone)]
pub struct Thing {
    pub kind: Kind,
    /// The type of a resource or a data source (`aws_s3_bucket`); a
    /// provider's name.
    pub of: String,
    /// Its name; a provider's alias, if it has one.
    pub name: String,
    /// What it is called where it is used: `aws_s3_bucket.logs`,
    /// `data.aws_ami.ubuntu`, `module.vpc`, `var.region`, `local.tags`.
    /// An output and a provider are called nothing in code: theirs are
    /// `output.name` and `provider.aws`.
    pub address: String,
    pub at: Place,
    pub body: Body,
    /// What its arguments refer to.
    pub uses: Vec<Use>,
}

/// A name in an argument, and what of the module it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Use {
    /// The address of what is used.
    pub to: String,
    /// The argument it is used in: `role`, `ingress.cidr_blocks`.
    pub via: String,
    pub line: u32,
    /// Which of a module's outputs: `module.vpc.vpc_id` names `vpc_id`.
    pub output: Option<String>,
    /// Nothing of the module is called that.
    pub missing: bool,
}

/// A provider the module asks for, in `required_providers`.
#[derive(Debug, Clone, PartialEq)]
pub struct Required {
    pub name: String,
    /// `hashicorp/aws`; empty where it is not said.
    pub source: String,
    /// `~> 5.0`; empty where it is not said.
    pub version: String,
    pub at: Place,
}

/// Where the state is kept.
#[derive(Debug, Clone)]
pub struct Backend {
    /// `s3`, `oss`, `remote`; `cloud` for a `cloud` block.
    pub kind: String,
    pub body: Body,
}

/// A variable's value, set in a `.tfvars` file.
#[derive(Debug, Clone)]
pub struct Given {
    pub name: String,
    pub attr: Attr,
    pub at: Place,
}

#[derive(Debug, Clone, Default)]
pub struct Module {
    /// Its folder, from the project's root: empty for the root itself.
    pub dir: String,
    pub files: Vec<String>,
    pub things: Vec<Thing>,
    by_address: BTreeMap<String, usize>,
    pub required: Vec<Required>,
    /// The Terraform it asks for: `>= 1.5`.
    pub version: Option<String>,
    pub backend: Option<Backend>,
    pub given: Vec<Given>,
    /// Every file of it was read whole: what is not declared in it is not
    /// declared.
    pub whole: bool,
}

/// The names Terraform gives meaning itself: nothing a module declares.
const BUILT_IN: [&str; 5] = ["each", "count", "self", "path", "terraform"];

/// Whether `path` is a file of Terraform's language (OpenTofu's too), and
/// whether it is written as JSON.
pub fn language(path: &str) -> Option<bool> {
    let name = path.rsplit('/').next().unwrap_or(path);
    if name.ends_with(".tf.json") || name.ends_with(".tofu.json") {
        Some(true)
    } else if name.ends_with(".tf") || name.ends_with(".tofu") {
        Some(false)
    } else {
        None
    }
}

/// Whether `path` is a file of variables' values, and whether it is JSON.
pub fn values(path: &str) -> Option<bool> {
    let name = path.rsplit('/').next().unwrap_or(path);
    if name.ends_with(".tfvars.json") {
        Some(true)
    } else if name.ends_with(".tfvars") {
        Some(false)
    } else {
        None
    }
}

/// The folder of `path`: empty for a file of the root.
pub fn folder(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(folder, _)| folder)
}

impl Thing {
    fn new(kind: Kind, of: &str, name: &str, path: &str, block: &Block) -> Thing {
        let address = match kind {
            Kind::Resource => format!("{of}.{name}"),
            Kind::Data => format!("data.{of}.{name}"),
            Kind::Call => format!("module.{name}"),
            Kind::Variable => format!("var.{name}"),
            Kind::Output => format!("output.{name}"),
            Kind::Local => format!("local.{name}"),
            Kind::Provider if name.is_empty() => format!("provider.{of}"),
            Kind::Provider => format!("provider.{of}.{name}"),
        };
        Thing {
            kind,
            of: of.to_string(),
            name: name.to_string(),
            address,
            at: Place {
                path: path.to_string(),
                line: block.line,
            },
            body: block.body.clone(),
            uses: Vec::new(),
        }
    }

    /// The argument that makes several of it, and which: `count` or
    /// `for_each`.
    pub fn several(&self) -> Option<&Attr> {
        let body = &self.body;
        body.attr("count").or_else(|| body.attr("for_each"))
    }

    /// The provider it is of: the one it names, else the one its type
    /// begins with.
    pub fn provider(&self) -> String {
        if let Some(named) = self.body.attr("provider") {
            let parts: Vec<&str> = named.expr.iter().filter_map(|t| t.ident()).collect();
            if !parts.is_empty() {
                return parts.join(".");
            }
        }
        self.of.split('_').next().unwrap_or(&self.of).to_string()
    }
}

impl Module {
    /// The module of `dir`, of its files and their text. `json` reads the
    /// ones written as JSON.
    pub fn read(
        dir: &str,
        files: &[(String, String)],
        json: impl Fn(&str) -> Option<hcl::File>,
    ) -> Module {
        let mut module = Module {
            dir: dir.to_string(),
            whole: true,
            ..Module::default()
        };
        for (path, text) in files {
            let written = |as_json: bool| match as_json {
                true => json(text).unwrap_or_default(),
                false => hcl::parse(text),
            };
            if let Some(as_json) = values(path) {
                let file = written(as_json);
                module.given.extend(file.body.attrs.into_iter().map(|attr| {
                    let (name, line) = (attr.name.clone(), attr.line);
                    let path = path.clone();
                    let at = Place { path, line };
                    Given { name, attr, at }
                }));
                continue;
            }
            let Some(as_json) = language(path) else {
                continue;
            };
            let file = written(as_json);
            module.whole &= file.whole;
            module.files.push(path.clone());
            for block in &file.body.blocks {
                module.declare(path, block);
            }
        }
        module.resolve();
        module
    }

    fn add(&mut self, thing: Thing) {
        // Declared twice (an override file does): the first stands.
        if !self.by_address.contains_key(&thing.address) {
            self.by_address
                .insert(thing.address.clone(), self.things.len());
            self.things.push(thing);
        }
    }

    fn declare(&mut self, path: &str, block: &Block) {
        let label = |n: usize| block.labels.get(n).map(String::as_str);
        let place = |line: u32| Place {
            path: path.to_string(),
            line,
        };
        match (block.kind.as_str(), label(0), label(1)) {
            ("resource", Some(of), Some(name)) => {
                self.add(Thing::new(Kind::Resource, of, name, path, block));
            }
            ("data", Some(of), Some(name)) => {
                self.add(Thing::new(Kind::Data, of, name, path, block));
            }
            ("ephemeral", Some(of), Some(name)) => {
                let mut thing = Thing::new(Kind::Data, of, name, path, block);
                thing.address = format!("ephemeral.{of}.{name}");
                self.add(thing);
            }
            ("module", Some(name), _) => self.add(Thing::new(Kind::Call, "", name, path, block)),
            ("variable", Some(name), _) => {
                self.add(Thing::new(Kind::Variable, "", name, path, block));
            }
            ("output", Some(name), _) => self.add(Thing::new(Kind::Output, "", name, path, block)),
            ("provider", Some(of), _) => {
                let alias = block.body.text("alias").unwrap_or_default();
                self.add(Thing::new(Kind::Provider, of, &alias, path, block));
            }
            ("locals", _, _) => {
                for attr in &block.body.attrs {
                    let end = attr.expr.last().map_or(attr.line, |t| t.line);
                    let one = Block {
                        kind: "locals".into(),
                        labels: Vec::new(),
                        line: attr.line,
                        end,
                        body: Body {
                            attrs: vec![attr.clone()],
                            blocks: Vec::new(),
                        },
                    };
                    self.add(Thing::new(Kind::Local, "", &attr.name, path, &one));
                }
            }
            ("terraform", _, _) => {
                if let Some(version) = block.body.text("required_version") {
                    self.version = Some(version);
                }
                for required in block.body.blocks("required_providers") {
                    for attr in &required.body.attrs {
                        let (source, version) = match hcl::value(&attr.expr) {
                            // The old way: its version alone.
                            Value::Str(version) => (String::new(), version),
                            value => {
                                let said = |key: &str| {
                                    let text = value.get(key).and_then(Value::text);
                                    text.unwrap_or_default().to_string()
                                };
                                (said("source"), said("version"))
                            }
                        };
                        self.required.push(Required {
                            name: attr.name.clone(),
                            source,
                            version,
                            at: place(attr.line),
                        });
                    }
                }
                let kept = block
                    .body
                    .blocks
                    .iter()
                    .find_map(|b| match b.kind.as_str() {
                        "backend" => Some((b.labels.first().cloned().unwrap_or_default(), b)),
                        "cloud" => Some(("cloud".to_string(), b)),
                        _ => None,
                    });
                if let Some((kind, block)) = kept {
                    self.backend = Some(Backend {
                        kind,
                        body: block.body.clone(),
                    });
                }
            }
            _ => {}
        }
    }

    /// The names of the providers the module's things are of.
    pub fn providers(&self) -> BTreeSet<String> {
        let mut names: BTreeSet<String> = self.required.iter().map(|r| r.name.clone()).collect();
        for thing in &self.things {
            match thing.kind {
                Kind::Resource | Kind::Data => {
                    names.insert(thing.provider().split('.').next().unwrap_or("").into());
                }
                Kind::Provider => {
                    names.insert(thing.of.clone());
                }
                _ => {}
            }
        }
        names.remove("");
        names
    }

    /// Say of every name in every argument what of the module it is.
    fn resolve(&mut self) {
        let providers = self.providers();
        for n in 0..self.things.len() {
            let thing = &self.things[n];
            // A variable's checks speak of itself alone.
            if thing.kind == Kind::Variable {
                continue;
            }
            let mut named = Vec::new();
            let mut made = BTreeSet::new();
            names(&thing.body, "", &mut named, &mut made);
            let mut uses = Vec::new();
            for (via, name) in named {
                let root = name.parts[0].as_str();
                if made.contains(root) || BUILT_IN.contains(&root) {
                    continue;
                }
                let part = |n: usize| name.parts.get(n).map(String::as_str);
                // A thing's provider, and the ones a call hands down.
                let provider = ["provider", "providers"].contains(&via.as_str())
                    || via.starts_with("providers.");
                let (to, output, known) = match (root, part(1), part(2)) {
                    _ if provider => (format!("provider.{}", name.parts.join(".")), None, true),
                    ("var" | "local", Some(of), _) => (format!("{root}.{of}"), None, true),
                    ("module", Some(of), output) => {
                        (format!("module.{of}"), output.map(String::from), true)
                    }
                    ("data" | "ephemeral", Some(of), Some(name)) => {
                        (format!("{root}.{of}.{name}"), None, true)
                    }
                    ("data" | "ephemeral" | "var" | "local" | "module", _, _) => continue,
                    (of, Some(name), _) => {
                        // A resource's type begins with its provider's name.
                        let begins = of.split_once('_').map(|(provider, _)| provider);
                        let typed = begins.is_some_and(|p| providers.contains(p));
                        (format!("{of}.{name}"), None, typed)
                    }
                    _ => continue,
                };
                let missing = !self.by_address.contains_key(&to);
                // What is not a name of Terraform's at all: an object's
                // field, a name some function gives.
                if missing && !known {
                    continue;
                }
                if to == thing.address {
                    continue;
                }
                uses.push(Use {
                    to,
                    via,
                    line: name.line,
                    output,
                    missing,
                });
            }
            self.things[n].uses = uses;
        }
    }

    pub fn find(&self, address: &str) -> Option<&Thing> {
        self.by_address.get(address).map(|n| &self.things[*n])
    }

    pub fn of(&self, kind: Kind) -> impl Iterator<Item = &Thing> {
        self.things.iter().filter(move |t| t.kind == kind)
    }

    /// What `thing` uses, each with the arguments it is used in. What a
    /// local stands for is used through it: the local itself is left out
    /// unless `locals`.
    pub fn used_by<'a>(
        &'a self,
        thing: &'a Thing,
        locals: bool,
    ) -> BTreeMap<&'a str, Vec<&'a str>> {
        let mut out: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for used in &thing.uses {
            if used.missing {
                continue;
            }
            let mut seen = BTreeSet::new();
            let mut ends = Vec::new();
            self.through(&used.to, locals, &mut seen, &mut ends);
            for end in ends {
                if end == thing.address {
                    continue;
                }
                let via = out.entry(end).or_default();
                let argument = used.via.split('.').next().unwrap_or(&used.via);
                if !via.contains(&argument) {
                    via.push(argument);
                }
            }
        }
        out
    }

    /// `address`, or what it stands for where it is a local.
    fn through<'a>(
        &'a self,
        address: &str,
        locals: bool,
        seen: &mut BTreeSet<&'a str>,
        out: &mut Vec<&'a str>,
    ) {
        let Some(thing) = self.find(address) else {
            return;
        };
        if !seen.insert(&thing.address) {
            return;
        }
        if thing.kind != Kind::Local {
            out.push(&thing.address);
            return;
        }
        if locals {
            out.push(&thing.address);
        }
        for used in &thing.uses {
            self.through(&used.to, locals, seen, out);
        }
    }

    /// The things that use `address`, each with the lines it does so on.
    pub fn users(&self, address: &str) -> Vec<(&Thing, Vec<&Use>)> {
        let users = self.things.iter().filter_map(|thing| {
            let uses: Vec<&Use> = thing.uses.iter().filter(|u| u.to == address).collect();
            (!uses.is_empty()).then_some((thing, uses))
        });
        users.collect()
    }
}

/// The names in `body`'s arguments, each with the argument it is in, and
/// the names its `dynamic` blocks make.
fn names(
    body: &Body,
    within: &str,
    out: &mut Vec<(String, hcl::Ref)>,
    made: &mut BTreeSet<String>,
) {
    let inside = |name: &str| match within {
        "" => name.to_string(),
        within => format!("{within}.{name}"),
    };
    for attr in &body.attrs {
        let via = inside(&attr.name);
        out.extend(hcl::refs(&attr.expr).into_iter().map(|r| (via.clone(), r)));
    }
    for block in &body.blocks {
        if block.kind != "dynamic" {
            names(&block.body, &inside(&block.kind), out, made);
            continue;
        }
        // `dynamic "ingress"` makes one `ingress` for each of what it goes
        // through, and names each by its label, or as `iterator` says.
        let label = block.labels.first().cloned().unwrap_or_default();
        let named = block
            .body
            .attr("iterator")
            .and_then(|a| match a.expr.as_slice() {
                [one] => match &one.tok {
                    Tok::Ident(name) => Some(name.clone()),
                    _ => None,
                },
                _ => None,
            });
        made.insert(named.unwrap_or_else(|| label.clone()));
        let via = inside(&label);
        if let Some(each) = block.body.attr("for_each") {
            out.extend(hcl::refs(&each.expr).into_iter().map(|r| (via.clone(), r)));
        }
        for content in block.body.blocks("content") {
            names(&content.body, &via, out, made);
        }
    }
}
