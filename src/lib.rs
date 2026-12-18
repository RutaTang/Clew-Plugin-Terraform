//! Terraform in Clew: what a project makes, what uses what, and what is
//! worth a look first.
//!
//! [`hcl`] reads Terraform's language and [`tfjson`] its JSON form,
//! [`config`] makes a module of a folder's files, [`project`] puts the
//! modules together, [`kinds`] says what part a resource plays, [`checks`]
//! finds what is open or likely wrong, [`links`] the files a thing reads,
//! [`map`] says what uses what, and [`page`] shows it.

mod checks;
mod config;
mod hcl;
mod kinds;
mod links;
mod map;
mod page;
mod project;
mod tfjson;

use clew_plugin_sdk::{host, Graph, Invocation, Outcome, Plugin, View};

use crate::config::Module;
use crate::project::Project;

struct Terraform;

/// What a project that has none is told.
const NONE: &str = "No Terraform Files";

/// Under what the plugin keeps which module the sidebar shows: the file
/// that was open, a line end, and the module's folder.
const SHOWN: &str = "shown";

/// Keep that the sidebar shows the module in `dir` while `file` is open.
fn show(file: &str, dir: &str) {
    let _ = host::save(SHOWN, format!("{file}\n{dir}").as_bytes());
}

/// The module the sidebar shows: the one last asked for while this file was
/// open, else the one the file is of, else the one shown last.
fn shown<'a>(project: &'a Project, file: &str) -> Option<&'a Module> {
    let kept = host::load(SHOWN).and_then(|kept| String::from_utf8(kept).ok());
    let kept = kept.as_deref().and_then(|kept| kept.split_once('\n'));
    let last = kept.and_then(|(_, dir)| project.module(dir));
    let module = match kept {
        Some((of, _)) if of == file && last.is_some() => last,
        _ if file.is_empty() => last,
        _ => project.around(file).or(last),
    };
    let module = module.or_else(|| project.roots().first().copied());
    let module = module.or_else(|| project.modules.first())?;
    if kept != Some((file, module.dir.as_str())) {
        show(file, &module.dir);
    }
    Some(module)
}

impl Plugin for Terraform {
    /// The page of the whole project, or the one a row opens.
    fn run(command: &str, context: Invocation) -> Result<Outcome, String> {
        let input = context.input.unwrap_or_default();
        let project = Project::read(&page::Open);
        if project.modules.is_empty() {
            return Err(NONE.into());
        }
        if command == "overview" {
            return Ok(Outcome::Show(page::overview(&project)));
        }
        if command == "findings" {
            return Ok(Outcome::Show(page::findings(&project, &input)));
        }
        let gone = || "No longer in this project".to_string();
        let (module, what) = page::named(&project, &input).ok_or_else(gone)?;
        // The sidebar goes where the page went.
        show(&context.file.unwrap_or_default(), &module.dir);
        let view = match command {
            "module" => Some(page::module(&project, module)),
            "kind" => page::kind(&project, module, &what),
            "thing" => page::thing(&project, module, &what),
            other => return Err(format!("no command {other}")),
        };
        view.map(Outcome::Show).ok_or_else(gone)
    }

    fn view(_view: &str, context: Invocation) -> Result<View, String> {
        let project = Project::read(&page::Open);
        let file = context.file.unwrap_or_default();
        match shown(&project, &file) {
            Some(module) => Ok(page::sidebar(&project, module)),
            None => Err(NONE.into()),
        }
    }

    fn graph(_graph: &str) -> Result<Graph, String> {
        let project = Project::read(&page::Open);
        match project.modules.is_empty() {
            true => Err(NONE.into()),
            false => Ok(page::graph(&project)),
        }
    }
}

clew_plugin_sdk::export!(Terraform);
