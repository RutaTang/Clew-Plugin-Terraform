//! The plugin's reading of a project, tested on this computer: everything
//! but what Clew shows of it.
#![allow(dead_code)]

#[path = "../src/checks.rs"]
mod checks;
#[path = "../src/config.rs"]
mod config;
#[path = "../src/hcl.rs"]
mod hcl;
#[path = "../src/kinds.rs"]
mod kinds;
#[path = "../src/links.rs"]
mod links;
#[path = "../src/map.rs"]
mod map;
#[path = "../src/project.rs"]
mod project;
#[path = "../src/tfjson.rs"]
mod tfjson;

#[cfg(test)]
#[path = "cases/mod.rs"]
mod support;

#[cfg(test)]
#[path = "cases"]
mod tests {
    mod checks;
    mod hcl;
    mod kinds;
    mod links;
    mod map;
    mod project;
}
