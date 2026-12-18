//! The files of the project a thing reads: a function's code, a template,
//! a script. Only what is in the project is said: a path that leads
//! nowhere here is left out.

use crate::config::{Kind, Module, Thing};
use crate::hcl::{self, Body, Part, Tok, Value};
use crate::project::{join, Files, Project};

/// A file or a folder of the project that a thing reads.
#[derive(Debug, Clone, PartialEq)]
pub struct Read {
    pub path: String,
    /// The line to open it at: 0 for the file as a whole.
    pub line: u32,
    /// The argument that names it.
    pub via: String,
    pub folder: bool,
}

/// The functions that read the file they are given first.
const READERS: [&str; 10] = [
    "file",
    "templatefile",
    "filebase64",
    "filemd5",
    "filesha1",
    "filesha256",
    "filesha512",
    "filebase64sha256",
    "filebase64sha512",
    "fileexists",
];

/// The arguments that name a file or a folder beside the module.
const PATHS: [&str; 6] = [
    "filename",
    "source",
    "source_dir",
    "source_file",
    "template",
    "script",
];

/// The path a string names from its module's folder: one that begins at
/// `path.module`, or at `./` or `../`.
fn beside(parts: &[Part]) -> Option<String> {
    match parts {
        [Part::Code(_, code), Part::Lit(rest)] => {
            let from = ["path.module", "path.root", "path.cwd"].contains(&code.as_str());
            (from && rest.starts_with('/')).then(|| rest[1..].to_string())
        }
        [Part::Lit(text)] => {
            (text.starts_with("./") || text.starts_with("../")).then(|| text.clone())
        }
        _ => None,
    }
}

/// The paths `body`'s arguments name, each with its argument.
fn named(body: &Body, call: bool, out: &mut Vec<(String, String)>) {
    for attr in &body.attrs {
        // A call's source is the module it calls, not a file it reads.
        if call && attr.name == "source" {
            continue;
        }
        let mut strings = Vec::new();
        hcl::strings(&attr.expr, &mut strings);
        let found = strings.into_iter().filter_map(|(parts, _)| beside(parts));
        out.extend(found.map(|path| (path, attr.name.clone())));
        let mut calls = Vec::new();
        hcl::calls(&attr.expr, &mut calls);
        for (name, given) in calls {
            if let (true, Value::Str(path)) = (READERS.contains(&name), hcl::value(given)) {
                out.push((path, attr.name.clone()));
            }
        }
        if let (true, [one]) = (PATHS.contains(&attr.name.as_str()), attr.expr.as_slice()) {
            if let Tok::Str(parts) = &one.tok {
                out.extend(hcl::literal(parts).map(|path| (path, attr.name.clone())));
            }
        }
    }
    for block in &body.blocks {
        named(&block.body, false, out);
    }
}

/// What of the project `thing` reads itself.
fn own(project: &Project, module: &Module, thing: &Thing) -> Vec<Read> {
    let mut paths = Vec::new();
    named(&thing.body, thing.kind == Kind::Call, &mut paths);
    let mut out: Vec<Read> = Vec::new();
    for (path, via) in paths {
        let Some(path) = join(&module.dir, &path) else {
            continue;
        };
        let Some(folder) = project.has(&path) else {
            continue;
        };
        if !out.iter().any(|read| read.path == path) {
            out.push(Read {
                path,
                line: 0,
                via,
                folder,
            });
        }
    }
    out
}

/// What of the project `thing` reads: itself, and through the data it
/// uses (an archive made of a folder). A function's handler is found in
/// what it reads, and said with its line.
pub fn reads(project: &Project, module: &Module, thing: &Thing, files: &impl Files) -> Vec<Read> {
    let mut out = own(project, module, thing);
    for used in &thing.uses {
        let data = module.find(&used.to).filter(|t| t.kind == Kind::Data);
        for read in data.map(|d| own(project, module, d)).unwrap_or_default() {
            if !out.iter().any(|r| r.path == read.path) {
                out.push(Read {
                    via: used.via.clone(),
                    ..read
                });
            }
        }
    }
    if let Some(handler) = handler(project, module, thing, &out, files) {
        out.retain(|read| read.path != handler.path);
        out.insert(0, handler);
    }
    out
}

/// What a handler's file may end in.
const CODE: [&str; 7] = ["js", "mjs", "cjs", "ts", "py", "rb", "go"];

/// The file and line of the function a `handler` argument names:
/// `index.handler` is `handler` in `index.js`, `app.main.run` is `run` in
/// `app/main.py`. Looked for in the folders `read`, else under the module.
fn handler(
    project: &Project,
    module: &Module,
    thing: &Thing,
    read: &[Read],
    files: &impl Files,
) -> Option<Read> {
    let named = thing.body.text("handler")?;
    let (file, function) = named.rsplit_once('.')?;
    if file.is_empty() || file.contains([':', '/', ' ']) {
        return None;
    }
    let file = file.replace('.', "/");
    let ends = |path: &str| {
        CODE.iter().any(|end| {
            let wanted = format!("{file}.{end}");
            path == wanted || path.ends_with(&format!("/{wanted}"))
        })
    };
    let under = |folder: &str| {
        let prefix = match folder {
            "" => String::new(),
            folder => format!("{folder}/"),
        };
        let found = project.paths.range(prefix.clone()..);
        let found = found.take_while(move |p| p.starts_with(&prefix));
        found.filter(|p| ends(p)).cloned().collect::<Vec<String>>()
    };
    let folders = read.iter().filter(|r| r.folder);
    let mut found: Vec<String> = folders.flat_map(|r| under(&r.path)).collect();
    if found.is_empty() {
        found = under(&module.dir);
    }
    // Several that could be it: none is said to be.
    let [path] = found.as_slice() else {
        return None;
    };
    let text = files.read(path).unwrap_or_default();
    Some(Read {
        path: path.clone(),
        line: defined(&text, function),
        via: "handler".into(),
        folder: false,
    })
}

/// The line `function` is made on in `text`: the first that names it and
/// makes something. 0 where none does.
fn defined(text: &str, function: &str) -> u32 {
    let makes = |line: &str| {
        let Some(at) = line.find(function) else {
            return false;
        };
        let before = line[..at].chars().next_back();
        let after = line[at + function.len()..].chars().next();
        let whole = |c: Option<char>| !c.is_some_and(|c| c.is_alphanumeric() || c == '_');
        let signs = [
            "def ",
            "function ",
            "exports.",
            "export ",
            "const ",
            "func ",
            "let ",
        ];
        whole(before) && whole(after) && signs.iter().any(|sign| line[..at].contains(sign))
    };
    let line = text.lines().position(makes);
    line.map_or(0, |n| n as u32 + 1)
}
