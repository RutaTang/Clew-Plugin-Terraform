//! What Clew shows: the sidebar's view of the module being read, the page
//! of a module and of each thing in it, and the graph of it all.

use std::collections::{BTreeMap, BTreeSet};

use clew_plugin_sdk::{
    project as clew, Action, Cell, Diagram, DiagramCard, Graph, Item, Level, Row, Stat, Table, View,
};

use crate::checks::{self, Finding, What};
use crate::config::{Kind, Module, Place, Thing};
use crate::hcl::{self, Attr, Value};
use crate::kinds::{self, Part};
use crate::links;
use crate::map::{self, Card, Map};
use crate::project::{Files, Project, Source};

/// The open project, as Clew gives it.
pub struct Open;

impl Files for Open {
    fn paths(&self) -> Vec<String> {
        clew::files()
    }

    fn read(&self, path: &str) -> Option<String> {
        clew::read(path).ok()
    }

    fn name(&self) -> String {
        clew::info().name
    }
}

/// What a row's press runs: `command`, told the module and what of it.
pub fn open(command: &str, module: &Module, what: &str) -> Action {
    Action::new(command).input(format!("{}\n{what}", module.dir))
}

/// The module and the thing that a row's action names.
pub fn named<'a>(project: &'a Project, input: &str) -> Option<(&'a Module, String)> {
    let (dir, what) = input.split_once('\n').unwrap_or((input, ""));
    Some((project.module(dir)?, what.to_string()))
}

fn at(item: Item, place: &Place) -> Item {
    item.at(&place.path, place.line)
}

/// The longest that a value, a line's words and a list of names are said.
const VALUE: usize = 90;
const LINE: usize = 28;
const NAMES: usize = 60;

/// `words` on one line, cut where they are longer than `longest`.
pub fn cut(words: &str, longest: usize) -> String {
    let one: Vec<&str> = words.split_whitespace().collect();
    let one = one.join(" ");
    match one.char_indices().nth(longest) {
        Some((end, _)) => format!("{}…", one[..end].trim_end_matches([',', ' '])),
        None => one,
    }
}

// -- what things are called and wear ------------------------------------------

/// The icon of what a thing is: a resource's by the part it plays.
fn icon(thing: &Thing) -> &'static str {
    match thing.kind {
        Kind::Resource => kinds::part(&thing.of).icon(),
        Kind::Data => "eye",
        Kind::Call => "code",
        Kind::Variable => "pencil",
        Kind::Output => "plug",
        Kind::Local => "filter",
        Kind::Provider => "cloud",
    }
}

/// What a thing is called under a heading that says what kind it is.
fn short(thing: &Thing) -> &str {
    match thing.kind {
        Kind::Resource => &thing.address,
        Kind::Data => thing
            .address
            .strip_prefix("data.")
            .unwrap_or(&thing.address),
        _ => &thing.name,
    }
}

/// What a finding of a thing is said as, in the label at its row's end.
fn mark(what: What) -> &'static str {
    match what {
        What::Open => "Open to Anyone",
        What::Secret => "Secret Written Out",
        What::Everything => "Allows Everything",
        What::Missing => "Uses a Name Not Declared",
        What::Arguments => "Does Not Fit Its Module",
    }
}

/// The finding of `thing` that matters most, if it has one.
fn worst<'a>(project: &'a Project, module: &Module, thing: &Thing) -> Option<&'a Finding> {
    let of = project
        .findings
        .iter()
        .filter(|f| f.dir == module.dir && f.of == thing.address);
    of.min_by_key(|f| (!f.grave, f.what))
}

fn matters(grave: bool) -> Level {
    match grave {
        true => Level::Error,
        false => Level::Warning,
    }
}

/// The row of `thing`, which opens its page: with its icon, and at its end
/// the mark of what is worth a look in it.
fn row(project: &Project, module: &Module, thing: &Thing, title: &str) -> Item {
    let item = Item::new(title).action(open("thing", module, &thing.address));
    let item = item.icon(icon(thing));
    match worst(project, module, thing) {
        Some(finding) => item
            .tag(mark(finding.what))
            .tag_icon(finding.what.icon())
            .level(matters(finding.grave)),
        None => item,
    }
}

/// The row of `thing` where there is little width: its name, and under it
/// what it is, in words.
fn narrow_row(project: &Project, module: &Module, thing: &Thing) -> Item {
    let item = row(project, module, thing, &thing.name);
    match thing.kind {
        Kind::Resource | Kind::Data => item.detail(kinds::words(&thing.of)),
        Kind::Call => match project.source(module, thing) {
            Source::Unknown => item,
            Source::Registry(from) | Source::Elsewhere(from) => item.detail(last_of(&from)),
            // The module the project is: by the name the project has.
            Source::Local(dir) => {
                let called = project
                    .module(&dir)
                    .map_or(dir.clone(), |m| project.title(m));
                item.detail(called)
            }
            Source::Absent(dir) => item.detail(dir),
        },
        _ => item,
    }
}

/// The things of `module` of one `kind`, by their names.
fn sorted(module: &Module, kind: Kind) -> Vec<&Thing> {
    let mut things: Vec<&Thing> = module.of(kind).collect();
    things.sort_by(|a, b| (&a.of, &a.name).cmp(&(&b.of, &b.name)));
    things
}

/// A module's row, which opens its page.
fn module_row(project: &Project, module: &Module) -> Item {
    let made = module.of(Kind::Resource).count();
    let item = Item::new(project.title(module))
        .icon("code")
        .action(open("module", module, ""));
    match made {
        0 => item,
        made => item.tag(made.to_string()),
    }
}

// -- the sidebar --------------------------------------------------------------

/// The view in the sidebar: what is in the module `shown`, to look up
/// beside the code, and the project's other modules after it.
pub fn sidebar(project: &Project, shown: &Module) -> View {
    let mut view = View::new("Terraform");
    view = view.items(vec![module_row(project, shown)]);
    let resources = sorted(shown, Kind::Resource);
    for part in Part::ALL {
        let of = resources.iter().filter(|t| kinds::part(&t.of) == part);
        let items: Vec<Item> = of.map(|t| narrow_row(project, shown, t)).collect();
        if !items.is_empty() {
            view = view.heading(part.title()).items(items);
        }
    }
    for (title, kind) in [
        ("Data Sources", Kind::Data),
        ("Module Calls", Kind::Call),
        ("Variables", Kind::Variable),
        ("Outputs", Kind::Output),
        ("Locals", Kind::Local),
    ] {
        let things = sorted(shown, kind);
        let items: Vec<Item> = things
            .into_iter()
            .map(|t| narrow_row(project, shown, t))
            .collect();
        if !items.is_empty() {
            view = view.heading(title).items(items);
        }
    }
    let others = project.modules.iter().filter(|m| m.dir != shown.dir);
    let others: Vec<Item> = others.map(|m| module_row(project, m)).collect();
    if !others.is_empty() {
        view = view.heading("Modules").items(others);
    }
    view
}

// -- what is worth a look -----------------------------------------------------

/// From how many on, findings of one kind are one row; and how many rows
/// they have before the rest of the page. The rest are on a page of their
/// own.
const TOGETHER: usize = 4;
const FIRST: usize = 5;

/// A finding, which opens where it is.
fn finding(finding: &Finding) -> Item {
    let item = Item::new(&finding.title)
        .icon(finding.what.icon())
        .detail(&finding.detail)
        .level(matters(finding.grave));
    at(item, &finding.at)
}

/// What is worth a look, in few rows: what is open now before the rest.
/// `within` is the folder of the module they are of, or none for all.
fn first(found: &[&Finding], within: Option<&str>) -> Vec<Item> {
    let mut rows: Vec<(bool, Item)> = Vec::new();
    for what in What::ALL {
        let of: Vec<&&Finding> = found.iter().filter(|f| f.what == what).collect();
        if of.len() < TOGETHER {
            rows.extend(of.iter().map(|f| (f.grave, finding(f))));
            continue;
        }
        let mut names: Vec<&str> = of
            .iter()
            .map(|f| match f.of.as_str() {
                "" => f.at.path.rsplit('/').next().unwrap_or(&f.at.path),
                of => of,
            })
            .collect();
        names.dedup();
        let grave = of.iter().any(|f| f.grave);
        let said = what.several(of.len());
        let input = format!("{}\n{said}", within.unwrap_or("*"));
        let item = Item::new(&said)
            .icon(what.icon())
            .detail(cut(&names.join(", "), NAMES))
            .action(Action::new("findings").input(input));
        rows.push((grave, item.level(matters(grave))));
    }
    rows.sort_by_key(|(grave, _)| !grave);
    let more = rows.len() > FIRST;
    let mut items: Vec<Item> = rows.into_iter().take(FIRST).map(|(_, i)| i).collect();
    if more {
        let input = format!("{}\n", within.unwrap_or("*"));
        let all = Item::new(format!("Show All {}", found.len()));
        items.push(all.action(Action::new("findings").input(input)));
    }
    items
}

/// The findings of the module in `within`, or of every one for `*`.
fn found<'a>(project: &'a Project, within: &str) -> Vec<&'a Finding> {
    let all = project.findings.iter();
    all.filter(|f| within == "*" || f.dir == within).collect()
}

/// The page of the findings: of the kind a row said (`title`), or every
/// one, by its kind.
pub fn findings(project: &Project, input: &str) -> View {
    let (within, title) = input.split_once('\n').unwrap_or(("*", ""));
    let every = found(project, within);
    let kinds = What::ALL.into_iter().filter_map(|what| {
        let of: Vec<&&Finding> = every.iter().filter(|f| f.what == what).collect();
        (!of.is_empty()).then(|| (what.several(of.len()), of))
    });
    let kinds: Vec<(String, Vec<&&Finding>)> = kinds.collect();
    let rows = |of: &[&&Finding]| -> Vec<Item> { of.iter().map(|f| finding(f)).collect() };
    if let Some((said, of)) = kinds.iter().find(|(said, _)| said == title) {
        return View::new(said).items(rows(of));
    }
    let mut view = View::new("Look At First");
    for (said, of) in &kinds {
        if kinds.len() > 1 {
            view = view.heading(said);
        }
        view = view.items(rows(of));
    }
    view
}

// -- what uses what -----------------------------------------------------------

/// How many cards a diagram has at the most; and how many groups, which
/// is what Clew draws of them, leaving the rest out with their cards.
const MOST: usize = 120;
const GROUPS: usize = 16;

/// What heads the cards of a group. Cards that are things say their names
/// and stand under their sort; cards that are sorts say it and stand under
/// the part they play.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Among {
    Made(Part, String),
    Part(Part),
    /// All that is made, where the parts are too many to head each.
    All,
    Data(String),
    Looked,
    Calls,
}

impl Among {
    fn of(card: &Card, coarse: bool) -> Among {
        let first = card.things[0];
        match (first.kind, card.whole) {
            (Kind::Call, _) => Among::Calls,
            (Kind::Data, false) => Among::Data(first.of.clone()),
            (Kind::Data, true) => Among::Looked,
            (_, false) => Among::Made(kinds::part(&first.of), first.of.clone()),
            (_, true) if coarse => Among::All,
            (_, true) => Among::Part(kinds::part(&first.of)),
        }
    }

    fn title(&self) -> String {
        match self {
            Among::Made(_, of) | Among::Data(of) => kinds::words(of),
            Among::Part(part) => part.title().into(),
            Among::All => "Resources".into(),
            Among::Looked => "Data Sources".into(),
            Among::Calls => "Module Calls".into(),
        }
    }

    fn icon(&self) -> &'static str {
        match self {
            Among::Made(part, _) | Among::Part(part) => part.icon(),
            Among::All => "cloud",
            Among::Data(_) | Among::Looked => "eye",
            Among::Calls => "code",
        }
    }
}

/// What a thing is counted among on the graph: the part it plays.
fn part_title(thing: &Thing) -> &'static str {
    match thing.kind {
        Kind::Data => "Data Sources",
        Kind::Call => "Module Calls",
        _ => kinds::part(&thing.of).title(),
    }
}

/// What of `things` is most worth a look, if anything.
fn worst_of<'a>(project: &'a Project, module: &Module, things: &[&Thing]) -> Option<&'a Finding> {
    let found = things.iter().filter_map(|t| worst(project, module, t));
    found.min_by_key(|f| (!f.grave, f.what))
}

/// How many groups the cards of `map` stand in.
fn groups(map: &Map, coarse: bool) -> usize {
    let heads = map.cards.iter().map(|c| (c.column, Among::of(c, coarse)));
    heads.collect::<BTreeSet<_>>().len()
}

/// What uses what in `module`, or about those of its things in `about`,
/// in few enough groups to be drawn whole: its cards are sorts where they
/// would not be otherwise; and whether even the parts are too many to head.
fn mapped<'a>(module: &'a Module, about: &[&'a Thing]) -> (Map<'a>, bool) {
    let make = |together: bool| match about {
        [] => Map::of(module, together),
        about => Map::about(module, about, together),
    };
    let map = make(false);
    if groups(&map, false) <= GROUPS {
        return (map, false);
    }
    let map = make(true);
    let coarse = groups(&map, false) > GROUPS;
    (map, coarse)
}

/// What a card says: a thing its name, a sort itself and how many it is.
fn said(card: &Card) -> String {
    let first = card.things[0];
    match (card.whole, card.things.len()) {
        (true, 1) if first.kind != Kind::Call => kinds::words(&first.of),
        (_, 1) => first.name.clone(),
        (_, many) => kinds::several(&kinds::words(&first.of), many),
    }
}

/// What uses what, as Clew draws it: a card of one thing leads to its
/// page, a card of several to the page of their sort.
fn drawn(project: &Project, module: &Module, about: &[&Thing]) -> Option<Diagram> {
    let (map, coarse) = mapped(module, about);
    if map.lines.is_empty() {
        return None;
    }
    let mut joined = vec![0usize; map.cards.len()];
    for (from, to, _) in &map.lines {
        joined[*from] += 1;
        joined[*to] += 1;
    }
    // More than can be read: the ones joined to the most others stay.
    let mut kept: Vec<usize> = (0..map.cards.len()).collect();
    kept.sort_by_key(|n| (Some(*n) != map.about, std::cmp::Reverse(joined[*n])));
    kept.truncate(MOST);
    let mut heads: BTreeMap<(u32, Among), Vec<(String, usize)>> = BTreeMap::new();
    for n in kept {
        let card = &map.cards[n];
        let head = (card.column, Among::of(card, coarse));
        heads.entry(head).or_default().push((said(card), n));
    }
    let mut diagram = Diagram::new();
    // Where each card of the map is on the diagram, if it is.
    let mut places: Vec<Option<u32>> = vec![None; map.cards.len()];
    for ((column, among), mut cards) in heads {
        let group = diagram.group(among.title(), among.icon(), column);
        cards.sort();
        for (title, n) in cards {
            let things = &map.cards[n].things;
            let card = DiagramCard::new(group, title);
            let card = match things.as_slice() {
                [one] => card.action(open("thing", module, &one.address)),
                all => card.action(open("kind", module, &map::sort(all[0]))),
            };
            let card = match worst_of(project, module, things) {
                Some(finding) => card
                    .tag(mark(finding.what), finding.what.icon())
                    .level(matters(finding.grave)),
                None => card,
            };
            places[n] = Some(diagram.card(card));
        }
    }
    if let Some(about) = map.about.and_then(|about| places[about]) {
        diagram.about(about);
    }
    for (from, to, via) in &map.lines {
        if let (Some(from), Some(to)) = (places[*from], places[*to]) {
            diagram.line(from, to, cut(via, LINE));
        }
    }
    Some(diagram)
}

/// `view` with what uses what under a heading, where anything does: in
/// `module`, or about those of its things in `about`.
fn connected(view: View, project: &Project, module: &Module, about: &[&Thing]) -> View {
    match drawn(project, module, about) {
        Some(diagram) => view.heading("Connections").diagram(diagram),
        None => view,
    }
}

/// What a module from elsewhere is called for short: the end of where it
/// is from, `cloudfront/aws` of `terraform-aws-modules/cloudfront/aws`.
fn last_of(source: &str) -> String {
    let source = source.split('?').next().unwrap_or(source);
    let source = source.trim_end_matches('/').trim_end_matches(".git");
    let mut parts: Vec<&str> = source.split('/').filter(|p| !p.is_empty()).collect();
    // The host it is fetched from says nothing of it: `github.com`, or a
    // registry of one's own.
    if parts.len() > 1 && parts[0].contains('.') {
        parts.remove(0);
    }
    match parts.as_slice() {
        // A registry's: who made it is left out.
        [_, name, provider] if !source.contains(':') => format!("{name}/{provider}"),
        [.., last] => last.to_string(),
        [] => source.to_string(),
    }
}

/// How long a folder is said on a card: of a longer one, its end, which is
/// what tells it from its neighbours.
const FOLDER: usize = 22;

/// The folder `dir` as a card says it: `…/eks-blue` of
/// `patterns/blue-green-upgrade/eks-blue`.
fn folder(dir: &str) -> String {
    if dir.chars().count() <= FOLDER {
        return dir.to_string();
    }
    let mut kept: Vec<&str> = Vec::new();
    let mut length = 2;
    for part in dir.rsplit('/') {
        length += part.chars().count() + 1;
        if length > FOLDER + 1 && !kept.is_empty() {
            break;
        }
        kept.insert(0, part);
    }
    format!("…/{}", kept.join("/"))
}

/// From how many cards on the diagram of which module calls which leaves
/// out what is called from elsewhere, which the table after it says; and
/// how many it has at the most.
const CROWD: usize = 24;
const CALLERS: usize = 60;

/// What the project's modules call from elsewhere: each with the versions
/// asked of it and how many modules call it, the most called first.
fn elsewhere(project: &Project) -> Option<Table> {
    let mut from: BTreeMap<String, (BTreeSet<String>, BTreeSet<&str>)> = BTreeMap::new();
    for module in &project.modules {
        for call in module.of(Kind::Call) {
            let source = match project.source(module, call) {
                Source::Registry(at) | Source::Elsewhere(at) => at,
                _ => continue,
            };
            let (versions, callers) = from.entry(source).or_default();
            versions.extend(call.body.text("version"));
            callers.insert(&module.dir);
        }
    }
    if from.is_empty() {
        return None;
    }
    let mut rows: Vec<(usize, String, String)> = from
        .into_iter()
        .map(|(source, (versions, callers))| {
            let versions: Vec<String> = versions.into_iter().collect();
            (callers.len(), source, versions.join(", "))
        })
        .collect();
    rows.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let mut grid = Table::new(["Source", "Version", "Called By"]);
    for (callers, source, versions) in rows {
        let cells = vec![
            Cell::new(source).icon("plug"),
            Cell::new(versions).quiet(),
            count_cell(callers),
        ];
        grid = grid.row(Row::new(cells));
    }
    Some(grid)
}

/// Which module calls which, and what they call from elsewhere.
fn calls(project: &Project) -> Option<Diagram> {
    let roots: BTreeSet<&str> = project.roots().iter().map(|m| m.dir.as_str()).collect();
    let mut lines: BTreeMap<(String, Source), Vec<&str>> = BTreeMap::new();
    for module in &project.modules {
        for call in module.of(Kind::Call) {
            let source = match project.source(module, call) {
                Source::Unknown | Source::Absent(_) => continue,
                source => source,
            };
            let named = lines.entry((module.dir.clone(), source)).or_default();
            named.push(&call.name);
        }
    }
    // Much of it: the modules of the project alone, and none of it where
    // even they are too many to read.
    let ends = |lines: &BTreeMap<(String, Source), Vec<&str>>| {
        let from = lines.keys().map(|(from, _)| Source::Local(from.clone()));
        let all: BTreeSet<Source> = from.chain(lines.keys().map(|(_, to)| to.clone())).collect();
        all.len()
    };
    if ends(&lines) > CROWD {
        lines.retain(|(_, to), _| matches!(to, Source::Local(_)));
        if ends(&lines) > CALLERS {
            return None;
        }
    }
    if lines.is_empty() {
        return None;
    }
    // A module stands right of every module that calls it.
    let mut columns: BTreeMap<&str, u32> = BTreeMap::new();
    for _ in 0..project.modules.len() {
        let mut moved = false;
        for (from, to) in lines.keys() {
            let Source::Local(to) = to else { continue };
            let after = columns.get(from.as_str()).copied().unwrap_or(0) + 1;
            if columns.get(to.as_str()).copied().unwrap_or(0) < after {
                columns.insert(to, after.min(2));
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    let last = columns.values().max().copied().unwrap_or(0) + 1;
    let mut diagram = Diagram::new();
    let mut groups: BTreeMap<(u32, &str), u32> = BTreeMap::new();
    let mut cards: BTreeMap<Source, u32> = BTreeMap::new();
    let mut card = |diagram: &mut Diagram, source: &Source| -> u32 {
        if let Some(card) = cards.get(source) {
            return *card;
        }
        let (column, title, icon) = match source {
            Source::Local(dir) if roots.contains(dir.as_str()) => (0, "Run From Here", "code"),
            Source::Local(dir) => (
                columns.get(dir.as_str()).copied().unwrap_or(0),
                "Modules",
                "code",
            ),
            Source::Registry(_) => (last, "From a Registry", "plug"),
            _ => (last, "From Elsewhere", "plug"),
        };
        let group = *groups
            .entry((column, title))
            .or_insert_with(|| diagram.group(title, icon, column));
        let made = match source {
            Source::Local(dir) => {
                let module = project.module(dir);
                let title = module.map_or(dir.clone(), |m| project.title(m));
                let card = DiagramCard::new(group, folder(&title));
                match module {
                    Some(module) => card.action(open("module", module, "")),
                    None => card,
                }
            }
            other => DiagramCard::new(group, last_of(other.written())),
        };
        let made = diagram.card(made);
        cards.insert(source.clone(), made);
        made
    };
    let mut joined = Vec::new();
    for ((from, to), names) in &lines {
        let from = card(&mut diagram, &Source::Local(from.clone()));
        let to = card(&mut diagram, to);
        joined.push((from, to, cut(&names.join(", "), LINE)));
    }
    for (from, to, names) in joined {
        diagram.line(from, to, names);
    }
    Some(diagram)
}

// -- pages --------------------------------------------------------------------

fn plural(n: usize, one: &str, many: &str) -> String {
    match n {
        1 => one.to_string(),
        _ => many.to_string(),
    }
}

/// How many of each kind of thing `modules` have: the first four there
/// are any of.
fn counted(modules: &[&Module], several: bool) -> Vec<Stat> {
    let sum = |kind: Kind| modules.iter().map(|m| m.of(kind).count()).sum::<usize>();
    let folders = if several { modules.len() } else { 0 };
    let kinds = [
        ("Module", "Modules", "code", folders),
        ("Resource", "Resources", "cloud", sum(Kind::Resource)),
        ("Data Source", "Data Sources", "eye", sum(Kind::Data)),
        (
            "Module Call",
            "Module Calls",
            "code",
            if several { 0 } else { sum(Kind::Call) },
        ),
        (
            "Variable",
            "Variables",
            "pencil",
            if several { 0 } else { sum(Kind::Variable) },
        ),
        (
            "Output",
            "Outputs",
            "plug",
            if several { 0 } else { sum(Kind::Output) },
        ),
    ];
    let some = kinds.into_iter().filter(|(_, _, _, n)| *n > 0);
    some.take(4)
        .map(|(one, many, icon, n)| Stat::new(n.to_string(), plural(n, one, many)).icon(icon))
        .collect()
}

/// A count under a heading that says what is counted: nothing for none.
fn count_cell(n: usize) -> Cell {
    match n {
        0 => Cell::new(""),
        n => Cell::new(n.to_string()),
    }
}

/// The file `path` by its name alone.
fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// What an argument is set to, as it is shown: on one line, and never a
/// secret that is written out.
fn shown(name: &str, attr: &Attr) -> String {
    match checks::holds_secret(name, &hcl::value(&attr.expr)) {
        true => "••••••••".into(),
        false => cut(&attr.text, VALUE),
    }
}

/// What a variable or an output says of itself in `name`, where that is
/// written out.
fn says(thing: &Thing, name: &str) -> Option<String> {
    let attr = thing.body.attr(name)?;
    Some(match hcl::value(&attr.expr) {
        Value::Str(text) => cut(&text, VALUE),
        _ => shown(&thing.name, attr),
    })
}

fn is_on(thing: &Thing, name: &str) -> bool {
    thing.body.value(name).is_some_and(|v| v.is_true())
}

fn yes(on: bool) -> Cell {
    match on {
        true => Cell::new("Yes").icon_only("check"),
        false => Cell::new(""),
    }
}

/// The page of all the project's Terraform: of its one module, or of what
/// its modules are and which calls which.
pub fn overview(project: &Project) -> View {
    if let [module] = project.modules.as_slice() {
        return module_page(project, module, "Terraform");
    }
    let mut view = View::new("Terraform");
    let all: Vec<&Module> = project.modules.iter().collect();
    view = view.stats(counted(&all, true));
    let worth = first(&found(project, "*"), None);
    if !worth.is_empty() {
        view = view.heading("Look At First").items(worth);
    }
    if let Some(diagram) = calls(project) {
        view = view.heading("Connections").diagram(diagram);
    }
    let mut grid = Table::new(["Name", "Resources", "Variables", "Outputs", "Called By"]);
    for module in &project.modules {
        let cells = vec![
            Cell::new(project.title(module)).icon("code"),
            count_cell(module.of(Kind::Resource).count()),
            count_cell(module.of(Kind::Variable).count()),
            count_cell(module.of(Kind::Output).count()),
            count_cell(project.callers(&module.dir).len()),
        ];
        grid = grid.row(Row::new(cells).action(open("module", module, "")));
    }
    view = view.heading("Modules").table(grid);
    if let Some(grid) = elsewhere(project) {
        view = view.heading("From Elsewhere").table(grid);
    }
    view
}

/// What is made or looked up, a row each: how much it uses and is used,
/// its file, and at the row's end the mark of what is worth a look in it.
fn listed(project: &Project, module: &Module, things: &[&Thing]) -> Table {
    let mut grid = Table::new(["Name", "Uses", "Used By", "File", ""]);
    for thing in things {
        let used = module.used_by(thing, false);
        let uses = used.keys().filter_map(|a| module.find(a));
        let uses = uses.filter(|t| map::drawn(t.kind)).count();
        let look = match worst(project, module, thing) {
            Some(finding) => Cell::new(mark(finding.what))
                .icon_only(finding.what.icon())
                .level(matters(finding.grave)),
            None => Cell::new(""),
        };
        let cells = vec![
            Cell::new(short(thing)).icon(icon(thing)),
            count_cell(uses),
            count_cell(users(module, thing).len()),
            Cell::new(file_name(&thing.at.path)).quiet(),
            look,
        ];
        grid = grid.row(Row::new(cells).action(open("thing", module, &thing.address)));
    }
    grid
}

/// The page of every thing of one sort in `module`, `aws_subnet` or
/// `data.aws_ami`: what is worth a look in them, all of them between what
/// uses them and what they use, and a row each.
pub fn kind(project: &Project, module: &Module, sort: &str) -> Option<View> {
    let things = module.things.iter().filter(|t| map::drawn(t.kind));
    let mut things: Vec<&Thing> = things.filter(|t| map::sort(t) == sort).collect();
    things.sort_by(|a, b| a.name.cmp(&b.name));
    let first = *things.first()?;
    let mut view = View::new(sort);

    let worth = project.findings.iter().filter(|f| f.dir == module.dir);
    let worth = worth.filter(|f| things.iter().any(|t| t.address == f.of));
    let worth: Vec<Item> = worth.map(finding).collect();
    if !worth.is_empty() {
        view = view.items(worth);
    }
    let provider = first.provider();
    let provider = kinds::provider(provider.split('.').next().unwrap_or(&provider));
    view = view.facts(vec![
        ("Kind".to_string(), kinds::words(&first.of)),
        ("Provider".to_string(), provider),
    ]);
    view = connected(view, project, module, &things);
    let title = match first.kind {
        Kind::Data => "Data Sources",
        _ => "Resources",
    };
    Some(view.heading(title).table(listed(project, module, &things)))
}

pub fn module(project: &Project, module: &Module) -> View {
    module_page(project, module, &project.title(module))
}

fn module_page(project: &Project, module: &Module, title: &str) -> View {
    let mut view = View::new(title);
    let stats = counted(&[module], false);
    if stats.len() > 1 {
        view = view.stats(stats);
    }
    let worth = first(&found(project, &module.dir), Some(&module.dir));
    if !worth.is_empty() {
        view = view.heading("Look At First").items(worth);
    }
    view = connected(view, project, module, &[]);

    for (title, kind) in [("Resources", Kind::Resource), ("Data Sources", Kind::Data)] {
        let things = sorted(module, kind);
        if things.is_empty() {
            continue;
        }
        view = view.heading(title).table(listed(project, module, &things));
    }

    let called = sorted(module, Kind::Call);
    if !called.is_empty() {
        let mut grid = Table::new(["Name", "Source", "Version"]);
        for call in called {
            let source = project.source(module, call);
            let from = match &source {
                Source::Local(dir) => project
                    .module(dir)
                    .map_or(dir.clone(), |m| project.title(m)),
                other => other.written().to_string(),
            };
            let cells = vec![
                Cell::new(&call.name).icon("code"),
                Cell::new(from),
                Cell::new(call.body.text("version").unwrap_or_default()).quiet(),
            ];
            grid = grid.row(Row::new(cells).action(open("thing", module, &call.address)));
        }
        view = view.heading("Module Calls").table(grid);
    }

    let variables = sorted(module, Kind::Variable);
    if !variables.is_empty() {
        let mut grid = Table::new(["Name", "Type", "Default", "Required", "Used By"]);
        for variable in variables {
            let default = says(variable, "default");
            let cells = vec![
                Cell::new(&variable.name),
                Cell::new(says(variable, "type").unwrap_or_default()).quiet(),
                Cell::new(default.clone().unwrap_or_default()),
                yes(default.is_none()),
                count_cell(module.users(&variable.address).len()),
            ];
            grid = grid.row(Row::new(cells).action(open("thing", module, &variable.address)));
        }
        view = view.heading("Variables").table(grid);
    }

    let outputs = sorted(module, Kind::Output);
    if !outputs.is_empty() {
        let mut grid = Table::new(["Name", "Value", "Sensitive"]);
        for output in outputs {
            let cells = vec![
                Cell::new(&output.name),
                Cell::new(says(output, "value").unwrap_or_default()).quiet(),
                yes(is_on(output, "sensitive")),
            ];
            grid = grid.row(Row::new(cells).action(open("thing", module, &output.address)));
        }
        view = view.heading("Outputs").table(grid);
    }

    view = providers(view, module);
    view = state(view, module);

    let callers = project.callers(&module.dir);
    if !callers.is_empty() {
        let rows = callers.into_iter().map(|(from, call)| {
            let item = Item::new(&call.address)
                .icon("code")
                .detail(project.title(from));
            at(item, &call.at)
        });
        view = view.heading("Called By").items(rows.collect());
    }
    view
}

/// `view` with the providers `module` asks for and sets up.
fn providers(view: View, module: &Module) -> View {
    let mut rows: BTreeMap<String, (String, String, String, Place)> = BTreeMap::new();
    for required in &module.required {
        let asked = (
            required.source.clone(),
            required.version.clone(),
            String::new(),
            required.at.clone(),
        );
        rows.insert(required.name.clone(), asked);
    }
    for provider in module.of(Kind::Provider) {
        let name = provider
            .address
            .strip_prefix("provider.")
            .unwrap_or(&provider.address);
        let (source, version) = match rows.get(&provider.of) {
            Some((source, version, _, _)) => (source.clone(), version.clone()),
            None => (
                String::new(),
                provider.body.text("version").unwrap_or_default(),
            ),
        };
        let region = says(provider, "region").unwrap_or_default();
        let set = (source, version, region, provider.at.clone());
        rows.insert(name.to_string(), set);
    }
    if rows.is_empty() {
        return view;
    }
    let mut grid = Table::new(["Name", "Source", "Version", "Region"]);
    for (name, (source, version, region, place)) in rows {
        let cells = vec![
            Cell::new(name),
            Cell::new(source).quiet(),
            Cell::new(version).quiet(),
            Cell::new(region).quiet(),
        ];
        grid = grid.row(Row::new(cells).at(&place.path, place.line));
    }
    view.heading("Providers").table(grid)
}

/// A name of Terraform's in words: `dynamodb_table` is "Dynamodb Table".
fn in_words(name: &str) -> String {
    kinds::in_words(name)
}

/// `view` with where `module`'s state is kept, and the Terraform it asks
/// for.
fn state(view: View, module: &Module) -> View {
    let mut facts: Vec<(String, String)> = Vec::new();
    if let Some(backend) = &module.backend {
        let kept = match backend.kind.as_str() {
            "s3" => "An S3 Bucket",
            "oss" => "An OSS Bucket",
            "gcs" => "A Google Cloud Storage Bucket",
            "azurerm" => "Azure Storage",
            "cos" => "A COS Bucket",
            "remote" | "cloud" => "HCP Terraform",
            "local" => "A File on This Computer",
            "pg" => "PostgreSQL",
            "consul" => "Consul",
            "kubernetes" => "A Kubernetes Secret",
            "http" => "A Web Address",
            other => other,
        };
        facts.push(("State Kept In".into(), kept.to_string()));
        for attr in &backend.body.attrs {
            if let Value::Str(text) = hcl::value(&attr.expr) {
                let text = match checks::secret_name(&attr.name) {
                    true => "••••••••".to_string(),
                    false => text,
                };
                facts.push((in_words(&attr.name), text));
            }
        }
        for workspaces in backend.body.blocks("workspaces") {
            if let Some(name) = workspaces.body.text("name") {
                facts.push(("Workspace".into(), name));
            }
        }
    }
    if let Some(version) = &module.version {
        facts.push(("Terraform".into(), version.clone()));
    }
    match facts.is_empty() {
        true => view,
        false => view.heading("Settings").facts(facts),
    }
}

/// The things of `module` that use `thing` and are cards of a diagram:
/// through the locals between them.
fn users<'a>(module: &'a Module, thing: &Thing) -> Vec<&'a Thing> {
    let drawn = module.things.iter().filter(|t| map::drawn(t.kind));
    drawn
        .filter(|user| {
            module
                .used_by(user, false)
                .contains_key(thing.address.as_str())
        })
        .collect()
}

/// What a thing is, in the words that head its place.
fn kind_words(thing: &Thing) -> &'static str {
    match thing.kind {
        Kind::Resource => "Resource",
        Kind::Data => "Data Source",
        Kind::Call => "Module Call",
        Kind::Variable => "Variable",
        Kind::Output => "Output",
        Kind::Local => "Local",
        Kind::Provider => "Provider",
    }
}

/// The page of the thing at `address` in `module`.
pub fn thing(project: &Project, module: &Module, address: &str) -> Option<View> {
    let thing = module.find(address)?;
    let mut view = View::new(address);

    let worth = project.findings.iter();
    let worth = worth.filter(|f| f.dir == module.dir && f.of == thing.address);
    let worth: Vec<Item> = worth.map(finding).collect();
    if !worth.is_empty() {
        view = view.items(worth);
    }

    let mut facts: Vec<(String, String)> = Vec::new();
    let mut fact = |name: &str, value: Option<String>| {
        if let Some(value) = value.filter(|v| !v.is_empty()) {
            facts.push((name.to_string(), value));
        }
    };
    match thing.kind {
        Kind::Resource | Kind::Data => {
            fact("Kind", Some(kinds::words(&thing.of)));
            let provider = thing.provider();
            let whose = kinds::provider(provider.split('.').next().unwrap_or(&provider));
            fact(
                "Provider",
                Some(match provider.split_once('.') {
                    Some((_, alias)) => format!("{whose}, {alias}"),
                    None => whose,
                }),
            );
            if let Some(several) = thing.several() {
                fact(&in_words(&several.name), Some(cut(&several.text, VALUE)));
            }
        }
        Kind::Call => {
            let source = project.source(module, thing);
            fact("Source", Some(source.written().to_string()));
            fact("Version", thing.body.text("version"));
            if let Some(several) = thing.several() {
                fact(&in_words(&several.name), Some(cut(&several.text, VALUE)));
            }
        }
        Kind::Variable => {
            fact("Type", says(thing, "type"));
            fact("Default", says(thing, "default"));
            fact("Description", says(thing, "description"));
            fact(
                "Sensitive",
                is_on(thing, "sensitive").then(|| "Yes".to_string()),
            );
        }
        Kind::Output => {
            fact("Value", says(thing, "value"));
            fact("Description", says(thing, "description"));
            fact(
                "Sensitive",
                is_on(thing, "sensitive").then(|| "Yes".to_string()),
            );
        }
        Kind::Local => fact("Value", says(thing, &thing.name)),
        Kind::Provider => {
            fact("Provider", Some(kinds::provider(&thing.of)));
            fact("Alias", Some(thing.name.clone()));
            fact("Region", says(thing, "region"));
        }
    }
    if !facts.is_empty() {
        view = view.facts(facts);
    }

    if map::drawn(thing.kind) {
        view = connected(view, project, module, &[thing]);
    }

    // The module a call goes to, where the project has it.
    if let Source::Local(dir) = project.source(module, thing) {
        if let (Kind::Call, Some(called)) = (thing.kind, project.module(&dir)) {
            view = view
                .heading("Calls")
                .items(vec![module_row(project, called)]);
        }
    }

    let files = links::reads(project, module, thing, &Open);
    if !files.is_empty() {
        let rows = files.into_iter().map(|read| {
            let name = match read.folder {
                true => format!("{}/", read.path),
                false => file_name(&read.path).to_string(),
            };
            let item = Item::new(name).tag(&read.via);
            match read.folder {
                true => item,
                false => item.at(&read.path, read.line),
            }
        });
        view = view.heading("Reads").items(rows.collect());
    }

    if matches!(
        thing.kind,
        Kind::Resource | Kind::Data | Kind::Call | Kind::Provider
    ) {
        let mut grid = Table::new(["Argument", "Value"]);
        for attr in &thing.body.attrs {
            let cells = vec![Cell::new(&attr.name), Cell::new(shown(&attr.name, attr))];
            grid = grid.row(Row::new(cells).at(&thing.at.path, attr.line));
        }
        for block in &thing.body.blocks {
            let mut name = block.kind.clone();
            for label in &block.labels {
                name.push(' ');
                name.push_str(label);
            }
            let inside = block.body.attrs.iter().map(|a| match a.expr.len() {
                1 => format!("{} = {}", a.name, shown(&a.name, a)),
                _ => a.name.clone(),
            });
            let inside: Vec<String> = inside.collect();
            let cells = vec![
                Cell::new(name),
                Cell::new(cut(&inside.join(", "), VALUE)).quiet(),
            ];
            grid = grid.row(Row::new(cells).at(&thing.at.path, block.line));
        }
        if !grid.rows.is_empty() {
            view = view.heading("Arguments").table(grid);
        }
    }

    // Where a variable is given its value: by who calls its module, and in
    // the files of values beside it.
    if thing.kind == Kind::Variable {
        let mut rows = Vec::new();
        for (from, call) in project.callers(&module.dir) {
            if let Some(attr) = call.body.attr(&thing.name) {
                let item = Item::new(&call.address)
                    .icon("code")
                    .detail(shown(&thing.name, attr));
                rows.push(item.at(&call.at.path, attr.line).tag(project.title(from)));
            }
        }
        for given in module.given.iter().filter(|g| g.name == thing.name) {
            let item = Item::new(file_name(&given.at.path)).icon("pencil");
            let item = item.detail(shown(&given.name, &given.attr));
            rows.push(at(item, &given.at));
        }
        if !rows.is_empty() {
            view = view.heading("Set In").items(rows);
        }
    }

    let mut used: Vec<Item> = Vec::new();
    let mut seen = BTreeSet::new();
    for one in thing.uses.iter().filter(|u| !u.missing) {
        let Some(to) = module.find(&one.to) else {
            continue;
        };
        if !seen.insert(&to.address) {
            continue;
        }
        let item = row(project, module, to, &to.address);
        // What its mark is of is said on its own page.
        let item = Item {
            tag: Some(cut(&one.via, LINE)),
            tag_icon: None,
            level: None,
            ..item
        };
        used.push(item);
    }
    if !used.is_empty() {
        view = view.heading("Uses").items(used);
    }

    let mut by: Vec<Item> = Vec::new();
    for (user, uses) in module.users(&thing.address) {
        let first = uses[0];
        let item = Item::new(&user.address).at(&user.at.path, first.line);
        let item = item.icon(icon(user));
        let said = match &first.output {
            Some(output) => output.clone(),
            None => first.via.clone(),
        };
        by.push(item.tag(cut(&said, LINE)));
    }
    if !by.is_empty() {
        view = view.heading("Used By").items(by);
    }

    let made = at(Item::new(kind_words(thing)).icon(icon(thing)), &thing.at);
    Some(view.heading("Defined In").items(vec![made]))
}

// -- the graph ----------------------------------------------------------------

/// Every resource, data source and module called from elsewhere, and what
/// uses what: through the locals, variables and outputs between them, from
/// one module into another.
pub fn graph(project: &Project) -> Graph {
    let mut graph = Graph::new();
    let several = project.modules.len() > 1;
    let mut nodes: BTreeMap<(&str, &str), u32> = BTreeMap::new();
    // A call into a module of the project is no node: what is in the
    // module is.
    let local = |module: &Module, thing: &Thing| {
        thing.kind == Kind::Call && matches!(project.source(module, thing), Source::Local(_))
    };
    for module in &project.modules {
        for thing in module.things.iter().filter(|t| map::drawn(t.kind)) {
            if local(module, thing) {
                continue;
            }
            let kind = part_title(thing);
            let node = graph.node_at(kind, short(thing), &thing.at.path, thing.at.line);
            let mut detail = match thing.kind {
                Kind::Call => project.source(module, thing).written().to_string(),
                _ => kinds::words(&thing.of),
            };
            if several {
                detail = format!("{detail}, in {}", project.title(module));
            }
            graph.nodes[node as usize].detail = detail;
            nodes.insert((&module.dir, &thing.address), node);
        }
    }
    for module in &project.modules {
        for thing in module.things.iter().filter(|t| map::drawn(t.kind)) {
            let Some(from) = nodes.get(&(module.dir.as_str(), thing.address.as_str())) else {
                continue;
            };
            let mut told = BTreeSet::new();
            for used in thing.uses.iter().filter(|u| !u.missing) {
                let mut ends = Vec::new();
                let mut seen = BTreeSet::new();
                let named = (used.to.as_str(), used.output.as_deref());
                comes_to(project, module, named, 0, &mut seen, &mut ends);
                let via = used.via.split('.').next().unwrap_or(&used.via);
                for end in ends {
                    let Some(to) = nodes.get(&end) else { continue };
                    if to != from && told.insert(*to) {
                        graph.edge(*from, *to, cut(via, LINE));
                    }
                }
            }
        }
    }
    graph
}

/// How many steps a value is followed at the most, through locals,
/// variables and outputs.
const FAR: usize = 24;

/// What a name used in `module` comes to, wherever that is: a local is
/// followed to what it is made of, a variable to what the module's callers
/// give it, a module's output into the module. `named` is the address, and
/// which output of a module. Each end is something made, looked up or
/// called from elsewhere: its module's folder and its address.
fn comes_to<'a>(
    project: &'a Project,
    module: &'a Module,
    named: (&str, Option<&str>),
    far: usize,
    seen: &mut BTreeSet<(&'a str, &'a str, Option<&'a str>)>,
    out: &mut Vec<(&'a str, &'a str)>,
) {
    let Some(to) = module.find(named.0) else {
        return;
    };
    match to.kind {
        Kind::Resource | Kind::Data => out.push((&module.dir, &to.address)),
        Kind::Local => {
            if far < FAR && seen.insert((&module.dir, &to.address, None)) {
                for used in to.uses.iter().filter(|u| !u.missing) {
                    let named = (used.to.as_str(), used.output.as_deref());
                    comes_to(project, module, named, far + 1, seen, out);
                }
            }
        }
        Kind::Variable => {
            if far >= FAR || !seen.insert((&module.dir, &to.address, None)) {
                return;
            }
            for (from, call) in project.callers(&module.dir) {
                let given = call
                    .uses
                    .iter()
                    .filter(|u| !u.missing && u.via.split('.').next() == Some(to.name.as_str()));
                for used in given {
                    let named = (used.to.as_str(), used.output.as_deref());
                    comes_to(project, from, named, far + 1, seen, out);
                }
            }
        }
        Kind::Call => {
            let Source::Local(dir) = project.source(module, to) else {
                out.push((&module.dir, &to.address));
                return;
            };
            let (Some(called), Some(output)) = (project.module(&dir), named.1) else {
                return;
            };
            let Some(output) = called.find(&format!("output.{output}")) else {
                return;
            };
            if far < FAR && seen.insert((&called.dir, &output.address, None)) {
                for used in output.uses.iter().filter(|u| !u.missing) {
                    let named = (used.to.as_str(), used.output.as_deref());
                    comes_to(project, called, named, far + 1, seen, out);
                }
            }
        }
        Kind::Output | Kind::Provider => {}
    }
}
