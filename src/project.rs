//! A project's Terraform: every module in it, and which calls which.

use std::collections::{BTreeMap, BTreeSet};

use crate::checks::{self, Finding};
use crate::config::{self, Kind, Module, Thing};
use crate::hcl::Value;
use crate::tfjson;

/// The project's files, as Clew gives them, or a test does.
pub trait Files {
    /// Every file, from the project's root, `/` between folders.
    fn paths(&self) -> Vec<String>;
    fn read(&self, path: &str) -> Option<String>;
    /// The project folder's name.
    fn name(&self) -> String;
}

/// Where a module that is called comes from.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Source {
    /// A folder of the project.
    Local(String),
    /// A folder the project does not have.
    Absent(String),
    /// A registry's: `terraform-aws-modules/vpc/aws`.
    Registry(String),
    /// Somewhere else: a git repository, an archive.
    Elsewhere(String),
    /// Worked out as Terraform runs, or not said.
    Unknown,
}

impl Source {
    /// It, as it is written.
    pub fn written(&self) -> &str {
        match self {
            Source::Local(at) | Source::Absent(at) => at,
            Source::Registry(at) | Source::Elsewhere(at) => at,
            Source::Unknown => "",
        }
    }
}

pub struct Project {
    pub name: String,
    /// By their folders.
    pub modules: Vec<Module>,
    /// Every file of the project.
    pub paths: BTreeSet<String>,
    pub findings: Vec<Finding>,
}

/// The folders whose files are not the project's own: what Terraform and
/// others download.
const NOT_OWN: [&str; 5] = [
    ".terraform",
    ".terragrunt-cache",
    "node_modules",
    ".git",
    "cdktf.out",
];

/// How many files of Terraform are read at the most.
const MOST: usize = 6000;

impl Project {
    pub fn read(files: &impl Files) -> Project {
        let paths: BTreeSet<String> = files.paths().into_iter().collect();
        let own = |path: &&String| !path.split('/').any(|part| NOT_OWN.contains(&part));
        let wanted =
            |path: &&String| config::language(path).is_some() || config::values(path).is_some();
        let mut folders: BTreeMap<&str, Vec<&String>> = BTreeMap::new();
        for path in paths.iter().filter(own).filter(wanted).take(MOST) {
            folders.entry(config::folder(path)).or_default().push(path);
        }
        let mut modules = Vec::new();
        for (folder, paths) in folders {
            // Values alone are no module.
            if !paths.iter().any(|p| config::language(p).is_some()) {
                continue;
            }
            let texts = paths.iter().filter_map(|path| {
                let text = files.read(path)?;
                Some(((*path).clone(), text))
            });
            let texts: Vec<(String, String)> = texts.collect();
            let mut module = Module::read(folder, &texts, tfjson::read);
            // A file that could not be read is one not read whole.
            module.whole &= texts.len() == paths.len();
            if !module.things.is_empty() || module.backend.is_some() || !module.required.is_empty()
            {
                modules.push(module);
            }
        }
        let mut project = Project {
            name: files.name(),
            modules,
            paths,
            findings: Vec::new(),
        };
        project.findings = checks::find(&project);
        project
    }

    pub fn module(&self, dir: &str) -> Option<&Module> {
        self.modules.iter().find(|m| m.dir == dir)
    }

    /// What a module is known by: its folder, or the project's name for
    /// the root's.
    pub fn title(&self, module: &Module) -> String {
        match module.dir.as_str() {
            "" => self.name.clone(),
            dir => dir.to_string(),
        }
    }

    /// The module the file `path` is of: the nearest folder around it that
    /// is one.
    pub fn around(&self, path: &str) -> Option<&Module> {
        let mut folder = config::folder(path);
        loop {
            if let Some(module) = self.module(folder) {
                return Some(module);
            }
            if folder.is_empty() {
                return None;
            }
            folder = config::folder(folder);
        }
    }

    /// Where the module that `call` of `module` calls comes from.
    pub fn source(&self, module: &Module, call: &Thing) -> Source {
        let Some(Value::Str(source)) = call.body.value("source") else {
            return Source::Unknown;
        };
        if source.starts_with("./") || source.starts_with("../") || source == "." || source == ".."
        {
            return match join(&module.dir, &source) {
                Some(dir) if self.module(&dir).is_some() => Source::Local(dir),
                Some(dir) => Source::Absent(dir),
                None => Source::Absent(source),
            };
        }
        // A registry's are `namespace/name/provider`, with its host before
        // them or a folder after `//`.
        let address = source.split("//").next().unwrap_or(&source);
        let parts: Vec<&str> = address.split('/').collect();
        let plain = |part: &&str| {
            !part.is_empty() && !part.contains(':') && !part.contains('@') && !part.contains('?')
        };
        let registry = match parts.as_slice() {
            [_, _, _] => !parts[0].contains('.'),
            [host, _, _, _] => host.contains('.'),
            _ => false,
        };
        match registry && parts.iter().all(plain) && !source.contains("::") {
            true => Source::Registry(source),
            false => Source::Elsewhere(source),
        }
    }

    /// The calls of the module in `dir`: each with the module it is in.
    pub fn callers(&self, dir: &str) -> Vec<(&Module, &Thing)> {
        let mut out = Vec::new();
        for module in &self.modules {
            for call in module.of(Kind::Call) {
                if self.source(module, call) == Source::Local(dir.to_string()) {
                    out.push((module, call));
                }
            }
        }
        out
    }

    /// The modules nothing of the project calls: what Terraform is run in.
    pub fn roots(&self) -> Vec<&Module> {
        let called: BTreeSet<String> = self
            .modules
            .iter()
            .flat_map(|module| {
                module
                    .of(Kind::Call)
                    .filter_map(|call| match self.source(module, call) {
                        Source::Local(dir) => Some(dir),
                        _ => None,
                    })
            })
            .collect();
        let roots = self.modules.iter().filter(|m| !called.contains(&m.dir));
        roots.collect()
    }

    /// Whether the project has a file or a folder at `path`.
    pub fn has(&self, path: &str) -> Option<bool> {
        if self.paths.contains(path) {
            return Some(false);
        }
        let under = format!("{path}/");
        let mut after = self.paths.range(under.clone()..);
        after
            .next()
            .is_some_and(|p| p.starts_with(&under))
            .then_some(true)
    }
}

/// The folder `to` names from the folder `dir`: `../vpc` from `envs/prod`
/// is `envs/vpc`. Nothing where it leaves the project.
pub fn join(dir: &str, to: &str) -> Option<String> {
    let mut parts: Vec<&str> = dir.split('/').filter(|p| !p.is_empty()).collect();
    for part in to.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    Some(parts.join("/"))
}
