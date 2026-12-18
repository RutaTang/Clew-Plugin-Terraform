//! What is worth a look first: what is open to anyone, secrets written out,
//! policies that allow everything, and names that are not there. Only what
//! is written out is judged: a value Terraform works out as it runs is not
//! guessed at.

use std::collections::BTreeSet;

use crate::config::{Kind, Module, Place, Thing};
use crate::hcl::{self, Body, Value};
use crate::kinds::{self, Part};
use crate::project::{Project, Source};
use crate::tfjson;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum What {
    Open,
    Secret,
    Everything,
    Missing,
    Arguments,
}

impl What {
    pub const ALL: [What; 5] = [
        What::Open,
        What::Secret,
        What::Everything,
        What::Missing,
        What::Arguments,
    ];

    /// The icon of its rows, one of those Clew draws.
    pub fn icon(self) -> &'static str {
        match self {
            What::Open => "globe",
            What::Secret => "key",
            What::Everything => "lock",
            What::Missing => "question",
            What::Arguments => "warning",
        }
    }

    /// What `n` of them are called together.
    pub fn several(self, n: usize) -> String {
        match self {
            What::Open => format!("{n} Open to Anyone"),
            What::Secret => format!("{n} Secrets Written Out"),
            What::Everything => format!("{n} Allow Everything"),
            What::Missing => format!("{n} Names Not Declared"),
            What::Arguments => format!("{n} Module Calls Do Not Fit"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Finding {
    pub what: What,
    /// Open now, or a secret anyone with the files has: in red.
    pub grave: bool,
    pub title: String,
    pub detail: String,
    pub at: Place,
    /// The folder of the module it is in.
    pub dir: String,
    /// The address of the thing it is of, where it is of one.
    pub of: String,
}

/// A finding before it is said whose it is.
struct Found {
    what: What,
    grave: bool,
    title: String,
    detail: String,
    line: u32,
}

pub fn find(project: &Project) -> Vec<Finding> {
    let mut out = Vec::new();
    for module in &project.modules {
        for thing in &module.things {
            let mut found = Vec::new();
            match thing.kind {
                Kind::Resource => {
                    open(thing, &mut found);
                    policies(thing, &mut found);
                    access(thing, &mut found);
                }
                Kind::Data if thing.of == "aws_iam_policy_document" => {
                    document(thing, &mut found);
                }
                Kind::Call => handed(thing, &mut found),
                _ => {}
            }
            written(thing, &mut found);
            out.extend(found.into_iter().map(|f| Finding {
                what: f.what,
                grave: f.grave,
                title: f.title,
                detail: f.detail,
                at: Place {
                    path: thing.at.path.clone(),
                    line: f.line,
                },
                dir: module.dir.clone(),
                of: thing.address.clone(),
            }));
        }
        for given in &module.given {
            let mut secrets = Vec::new();
            secret(&given.name, &hcl::value(&given.attr.expr), "", &mut secrets);
            let file = given.at.path.rsplit('/').next().unwrap_or(&given.at.path);
            out.extend(secrets.into_iter().map(|(name, key)| Finding {
                what: What::Secret,
                grave: true,
                title: format!("{file} has {} written out", said(key)),
                detail: name,
                at: given.at.clone(),
                dir: module.dir.clone(),
                of: String::new(),
            }));
        }
        if module.whole {
            missing(project, module, &mut out);
        }
    }
    out.sort_by(|a, b| {
        let key = |f: &Finding| (!f.grave, f.what, f.at.clone());
        key(a).cmp(&key(b))
    });
    out
}

// -- open to anyone -----------------------------------------------------------

/// A block's arguments as an object, its blocks as lists in it: a rule,
/// whichever way it is written.
fn object(body: &Body) -> Value {
    let mut pairs: Vec<(String, Value)> = body
        .attrs
        .iter()
        .map(|a| (a.name.clone(), hcl::value(&a.expr)))
        .collect();
    for block in &body.blocks {
        let inner = object(&block.body);
        match pairs.iter_mut().find(|(name, _)| *name == block.kind) {
            Some((_, Value::List(list))) => list.push(inner),
            _ => pairs.push((block.kind.clone(), Value::List(vec![inner]))),
        }
    }
    Value::Object(pairs)
}

/// The rules of `body` called `name`, each with its line: written as
/// blocks, as blocks a `dynamic` makes, or as a list of objects.
fn rules(body: &Body, name: &str) -> Vec<(Value, u32)> {
    let mut out = Vec::new();
    for block in &body.blocks {
        if block.kind == name {
            out.push((object(&block.body), block.line));
        } else if block.kind == "dynamic" && block.labels.first().is_some_and(|l| l == name) {
            let made = block.body.blocks("content");
            out.extend(made.map(|content| (object(&content.body), block.line)));
        }
    }
    if let Some(attr) = body.attr(name) {
        let listed = hcl::value(&attr.expr);
        let objects = listed
            .list()
            .into_iter()
            .filter(|v| matches!(v, Value::Object(_)));
        out.extend(objects.map(|v| (v.clone(), attr.line)));
    }
    out
}

/// The texts written out in `rule`'s `name`: one, or a list of them.
fn texts<'a>(rule: &'a Value, name: &str) -> Vec<&'a str> {
    let values = rule.get(name).map(Value::list).unwrap_or_default();
    values.into_iter().filter_map(Value::text).collect()
}

fn text<'a>(rule: &'a Value, name: &str) -> Option<&'a str> {
    rule.get(name).and_then(Value::text)
}

fn number(rule: &Value, name: &str) -> Option<u32> {
    match rule.get(name)? {
        Value::Num(n) | Value::Str(n) => n.trim().parse().ok(),
        _ => None,
    }
}

/// Whether any of `rule`'s `names` lets every address in.
fn anyone(rule: &Value, names: &[&str]) -> bool {
    let every = ["0.0.0.0/0", "::/0"];
    names
        .iter()
        .any(|name| texts(rule, name).iter().any(|t| every.contains(t)))
}

/// How much a rule opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Reach {
    Every,
    Ports(u32, u32),
    /// Worked out as Terraform runs.
    Unknown,
}

fn ports(from: Option<u32>, to: Option<u32>) -> Reach {
    match (from, to) {
        (Some(from), Some(to)) if from <= 1 && to >= 65535 => Reach::Every,
        (Some(from), Some(to)) => Reach::Ports(from.min(to), from.max(to)),
        _ => Reach::Unknown,
    }
}

/// `1-1024`, `22/22`, `80`, `*`, `ALL`, `-1/-1`: ports as the clouds write
/// them.
fn span(written: &str) -> Reach {
    let written = written.trim();
    if ["*", "-1/-1", "-1", "ALL", "all", "1/65535", "0/65535"].contains(&written) {
        return Reach::Every;
    }
    let sign = if written.contains('/') { '/' } else { '-' };
    let (from, to) = written.split_once(sign).unwrap_or((written, written));
    ports(from.trim().parse().ok(), to.trim().parse().ok())
}

/// The ports whose service nobody means to leave open.
const SENSITIVE: [(u32, &str); 17] = [
    (22, "SSH"),
    (23, "Telnet"),
    (445, "SMB"),
    (1433, "SQL Server"),
    (1521, "Oracle"),
    (2375, "Docker"),
    (2379, "etcd"),
    (3306, "MySQL"),
    (3389, "Remote Desktop"),
    (5432, "PostgreSQL"),
    (5900, "VNC"),
    (5984, "CouchDB"),
    (6379, "Redis"),
    (9042, "Cassandra"),
    (9200, "Elasticsearch"),
    (11211, "Memcached"),
    (27017, "MongoDB"),
];

/// How many ports are named before the rest are counted.
const NAMED: usize = 5;

/// What `reaches` open, in words, and whether that is grave.
fn reach(mut reaches: Vec<Reach>) -> (String, bool) {
    reaches.sort();
    reaches.dedup();
    if reaches.contains(&Reach::Every) {
        return ("Every port".into(), true);
    }
    let spans = reaches.iter().filter_map(|r| match r {
        Reach::Ports(from, to) => Some((*from, *to)),
        _ => None,
    });
    let spans: Vec<(u32, u32)> = spans.collect();
    let known = |(from, to): &(u32, u32)| {
        let within = SENSITIVE
            .iter()
            .find(|(port, _)| from <= port && port <= to);
        within.map(|(_, name)| *name)
    };
    let grave = spans.iter().any(|span| known(span).is_some());
    let one = |(from, to): &(u32, u32)| match from == to {
        true => from.to_string(),
        false => format!("{from}–{to}"),
    };
    let words = match spans.as_slice() {
        [] => "Any address".to_string(),
        [span] if span.0 == span.1 => match known(span) {
            Some(name) => format!("Port {}, {name}", span.0),
            None => format!("Port {}", span.0),
        },
        spans => {
            let named: Vec<String> = spans.iter().take(NAMED).map(one).collect();
            match spans.len() - named.len() {
                0 => format!("Ports {}", named.join(", ")),
                more => format!("Ports {} and {more} more", named.join(", ")),
            }
        }
    };
    (words, grave)
}

/// What an AWS rule opens: nothing, for one of pings alone.
fn aws(rule: &Value) -> Option<Reach> {
    let protocol = text(rule, "protocol").or_else(|| text(rule, "ip_protocol"));
    match protocol.map(str::to_ascii_lowercase).as_deref() {
        Some("-1" | "all") => Some(Reach::Every),
        Some("icmp" | "icmpv6" | "1" | "58") => None,
        _ => Some(ports(number(rule, "from_port"), number(rule, "to_port"))),
    }
}

/// What an Azure rule opens to anyone.
fn azure(rule: &Value) -> Vec<Reach> {
    let is =
        |name: &str, want: &str| text(rule, name).is_some_and(|t| t.eq_ignore_ascii_case(want));
    let from = text(rule, "source_address_prefix").unwrap_or("");
    let every = ["*", "0.0.0.0/0", "internet", "any"];
    if !is("direction", "Inbound")
        || !is("access", "Allow")
        || !every.contains(&from.to_ascii_lowercase().as_str())
    {
        return Vec::new();
    }
    let mut written = texts(rule, "destination_port_ranges");
    written.extend(text(rule, "destination_port_range"));
    match written.is_empty() {
        true => vec![Reach::Unknown],
        false => written.into_iter().map(span).collect(),
    }
}

/// The rules in `value`, an argument called `name`, that let anyone in: an
/// object with every address in it, said to be for what comes in by its
/// `type` or by the argument it is in.
fn inbound(name: &str, value: &Value, reaches: &mut Vec<Reach>) {
    match value {
        Value::List(values) => values.iter().for_each(|v| inbound(name, v, reaches)),
        Value::Object(pairs) => {
            let ranges = ["cidr_blocks", "ipv6_cidr_blocks", "cidr_ipv4", "cidr_ipv6"];
            let comes_in = match text(value, "type") {
                Some(kind) => kind == "ingress",
                None => name.contains("ingress"),
            };
            if comes_in && anyone(value, &ranges) {
                reaches.extend(aws(value));
            }
            pairs
                .iter()
                .for_each(|(_, inner)| inbound(name, inner, reaches));
        }
        _ => {}
    }
}

/// The rules open to anyone that a module call hands its module, as the
/// modules of security groups and clusters take them: what the module
/// makes of them is not seen, but the rule is written here.
fn handed(call: &Thing, out: &mut Vec<Found>) {
    let mut reaches = Vec::new();
    let mut line = None;
    for attr in &call.body.attrs {
        let before = reaches.len();
        inbound(&attr.name, &hcl::value(&attr.expr), &mut reaches);
        if reaches.len() > before {
            line.get_or_insert(attr.line);
        }
    }
    if let Some(line) = line {
        let (detail, grave) = reach(reaches);
        out.push(Found {
            what: What::Open,
            grave,
            title: format!("{} sets a rule open to anyone", call.address),
            detail,
            line,
        });
    }
}

/// What of `thing` is open to anyone.
fn open(thing: &Thing, out: &mut Vec<Found>) {
    let body = &thing.body;
    let whole = object(body);
    let is = |name: &str, want: &str| text(&whole, name) == Some(want);
    let mut reaches = Vec::new();
    let mut line = None;
    let mut opened = |reach: Option<Reach>, at: u32| {
        if let Some(reach) = reach {
            reaches.push(reach);
            line.get_or_insert(at);
        }
    };
    let top = thing.at.line;
    match thing.of.as_str() {
        "aws_security_group" | "aws_default_security_group" => {
            for (rule, at) in rules(body, "ingress") {
                if anyone(&rule, &["cidr_blocks", "ipv6_cidr_blocks"]) {
                    opened(aws(&rule), at);
                }
            }
        }
        "aws_security_group_rule" => {
            if is("type", "ingress") && anyone(&whole, &["cidr_blocks", "ipv6_cidr_blocks"]) {
                opened(aws(&whole), top);
            }
        }
        "aws_vpc_security_group_ingress_rule" => {
            if anyone(&whole, &["cidr_ipv4", "cidr_ipv6"]) {
                opened(aws(&whole), top);
            }
        }
        "alicloud_security_group_rule" | "tencentcloud_security_group_rule" => {
            let dropped = is("policy", "drop") || is("policy", "DROP");
            if is("type", "ingress") && !dropped && anyone(&whole, &["cidr_ip", "ipv6_cidr_ip"]) {
                let all =
                    text(&whole, "ip_protocol").is_some_and(|p| p.eq_ignore_ascii_case("all"));
                let reach = match (all, text(&whole, "port_range")) {
                    (true, _) => Reach::Every,
                    (_, Some(written)) => span(written),
                    _ => Reach::Unknown,
                };
                opened(Some(reach), top);
            }
        }
        "google_compute_firewall" => {
            if !is("direction", "EGRESS") && anyone(&whole, &["source_ranges"]) {
                for (allow, at) in rules(body, "allow") {
                    let written = texts(&allow, "ports");
                    if text(&allow, "protocol") == Some("icmp") {
                        continue;
                    }
                    match written.is_empty() {
                        true => opened(Some(Reach::Every), at),
                        false => written.into_iter().for_each(|p| opened(Some(span(p)), at)),
                    }
                }
            }
        }
        "azurerm_network_security_rule" => {
            azure(&whole).into_iter().for_each(|r| opened(Some(r), top));
        }
        "azurerm_network_security_group" => {
            for (rule, at) in rules(body, "security_rule") {
                azure(&rule).into_iter().for_each(|r| opened(Some(r), at));
            }
        }
        "huaweicloud_networking_secgroup_rule" | "openstack_networking_secgroup_rule_v2" => {
            if is("direction", "ingress") && anyone(&whole, &["remote_ip_prefix"]) {
                let (from, to) = ("port_range_min", "port_range_max");
                let reach = match (number(&whole, from), number(&whole, to)) {
                    (None, None) => Reach::Every,
                    (from, to) => ports(from, to),
                };
                opened(Some(reach), top);
            }
        }
        _ => {}
    }
    if !reaches.is_empty() {
        let (detail, grave) = reach(reaches);
        out.push(Found {
            what: What::Open,
            grave,
            title: format!("{} is open to anyone", thing.address),
            detail,
            line: line.unwrap_or(top),
        });
    }

    let at = |name: &str| body.attr(name).map_or(top, |a| a.line);
    let mut found = |grave: bool, does: &str, detail: String, line: u32| {
        out.push(Found {
            what: What::Open,
            grave,
            title: format!("{} {does}", thing.address),
            detail,
            line,
        });
    };
    // Files anyone may read.
    if kinds::part(&thing.of) == Part::Storage {
        let does = match text(&whole, "acl") {
            Some("public-read" | "authenticated-read") => Some("lets anyone read"),
            Some("public-read-write") => Some("lets anyone read and write"),
            _ => None,
        };
        if let Some(does) = does {
            let acl = text(&whole, "acl").unwrap_or_default();
            found(true, does, format!("acl is {acl}"), at("acl"));
        }
        if let Some(kind @ ("blob" | "container")) = text(&whole, "container_access_type") {
            let detail = format!("container_access_type is {kind}");
            found(
                true,
                "lets anyone read",
                detail,
                at("container_access_type"),
            );
        }
    }
    if thing.of.starts_with("google_") {
        let everyone = ["allUsers", "allAuthenticatedUsers"];
        for name in ["member", "members", "entity"] {
            let who = texts(&whole, name);
            if let Some(who) = who.into_iter().find(|w| everyone.contains(w)) {
                let grave = kinds::part(&thing.of.replace("_iam_", "_")) == Part::Storage;
                found(grave, "lets anyone in", who.to_string(), at(name));
            }
        }
    }
    // Databases and the like anyone may reach.
    if whole.get("publicly_accessible").is_some_and(Value::is_true) {
        let detail = "publicly_accessible is on".to_string();
        found(
            true,
            "can be reached from the internet",
            detail,
            at("publicly_accessible"),
        );
    }
    for name in ["security_ips", "security_ip_list"] {
        if thing.of.starts_with("alicloud_") && anyone(&whole, &[name]) {
            found(
                true,
                "is open to anyone",
                format!("{name} has 0.0.0.0/0"),
                at(name),
            );
        }
    }
    if thing.of == "google_sql_database_instance" {
        let networks = body
            .blocks("settings")
            .flat_map(|s| s.body.blocks("ip_configuration"))
            .flat_map(|c| rules(&c.body, "authorized_networks"));
        for (network, line) in networks {
            if anyone(&network, &["value"]) {
                let detail = "authorized_networks has 0.0.0.0/0".to_string();
                found(true, "is open to anyone", detail, line);
            }
        }
    }
    if thing.of.starts_with("azurerm_")
        && thing.of.ends_with("_firewall_rule")
        && is("start_ip_address", "0.0.0.0")
        && is("end_ip_address", "255.255.255.255")
    {
        found(true, "is open to anyone", "Every address".into(), top);
    }
    // Functions anyone may call.
    if thing.of == "aws_lambda_function_url" && is("authorization_type", "NONE") {
        let detail = "authorization_type is NONE".to_string();
        found(false, "answers anyone", detail, at("authorization_type"));
    }
    if thing.of == "aws_lambda_permission" && is("principal", "*") {
        found(
            false,
            "lets anyone call it",
            "principal is *".into(),
            at("principal"),
        );
    }
}

// -- policies -----------------------------------------------------------------

/// The policy an argument holds, where it is written out: as JSON in a
/// string, or as what `jsonencode` is given.
fn policy(attr: &hcl::Attr) -> Option<Value> {
    match hcl::value(&attr.expr) {
        Value::Str(text) | Value::Template(text) => tfjson::value(&text),
        _ => {
            let mut calls = Vec::new();
            hcl::calls(&attr.expr, &mut calls);
            let (_, given) = calls.into_iter().find(|(name, _)| *name == "jsonencode")?;
            Some(hcl::value(given))
        }
    }
}

/// Whether `statement`'s `name` has `*` among what it lists, or alone.
fn starred(statement: &Value, name: &str) -> bool {
    texts(statement, name).contains(&"*")
}

/// What the policies written in `thing` let through.
fn policies(thing: &Thing, out: &mut Vec<Found>) {
    let named = [
        "policy",
        "assume_role_policy",
        "policy_document",
        "access_policies",
        "access_policy",
    ];
    for attr in thing
        .body
        .attrs
        .iter()
        .filter(|a| named.contains(&a.name.as_str()))
    {
        let Some(policy) = policy(attr) else { continue };
        let statements = policy.get("Statement").map(Value::list).unwrap_or_default();
        for statement in statements {
            if text(statement, "Effect") == Some("Deny") {
                continue;
            }
            let principal = statement.get("Principal");
            let everyone = principal
                .is_some_and(|p| p.text() == Some("*") || starred(p, "AWS") || starred(p, "RAM"));
            if everyone && statement.get("Condition").is_none() {
                let does = match attr.name.as_str() {
                    "assume_role_policy" => "can be assumed by anyone",
                    _ => "lets anyone in",
                };
                out.push(Found {
                    what: What::Open,
                    grave: true,
                    title: format!("{} {does}", thing.address),
                    detail: "Its policy allows every principal".into(),
                    line: attr.line,
                });
                break;
            }
            if principal.is_none() && starred(statement, "Action") && starred(statement, "Resource")
            {
                out.push(Found {
                    what: What::Everything,
                    grave: false,
                    title: format!("{} allows everything", thing.address),
                    detail: "Every action on every resource".into(),
                    line: attr.line,
                });
                break;
            }
        }
    }
}

/// The statements of an `aws_iam_policy_document`.
fn document(thing: &Thing, out: &mut Vec<Found>) {
    for (statement, line) in rules(&thing.body, "statement") {
        if text(&statement, "effect") == Some("Deny") {
            continue;
        }
        let principals = statement
            .get("principals")
            .map(Value::list)
            .unwrap_or_default();
        let everyone = principals.iter().any(|p| starred(p, "identifiers"));
        if everyone && statement.get("condition").is_none() {
            out.push(Found {
                what: What::Open,
                grave: true,
                title: format!("{} lets anyone in", thing.address),
                detail: "A statement allows every principal".into(),
                line,
            });
            return;
        }
        if principals.is_empty()
            && starred(&statement, "actions")
            && starred(&statement, "resources")
        {
            out.push(Found {
                what: What::Everything,
                grave: false,
                title: format!("{} allows everything", thing.address),
                detail: "Every action on every resource".into(),
                line,
            });
            return;
        }
    }
}

/// The ready-made policies and roles that allow everything.
fn access(thing: &Thing, out: &mut Vec<Found>) {
    let body = &thing.body;
    let given = |name: &'static str| body.text(name).map(|text| (name, text));
    let full = [
        given("policy_arn").filter(|(_, arn)| arn.ends_with(":policy/AdministratorAccess")),
        given("policy_name").filter(|(_, name)| {
            thing.of.starts_with("alicloud_ram_") && name == "AdministratorAccess"
        }),
        given("role").filter(|(_, role)| thing.of.starts_with("google_") && role == "roles/owner"),
        given("role_definition_name").filter(|(_, role)| role == "Owner"),
    ];
    if let Some((name, role)) = full.into_iter().flatten().next() {
        let role = role.rsplit('/').next().unwrap_or(&role).to_string();
        out.push(Found {
            what: What::Everything,
            grave: false,
            title: format!("{} gives full access", thing.address),
            detail: role,
            line: body.attr(name).map_or(thing.at.line, |a| a.line),
        });
    }
}

// -- secrets ------------------------------------------------------------------

/// Whether an argument called `name` holds a secret.
pub fn secret_name(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let whole = [
        "password",
        "passwd",
        "secret",
        "token",
        "secret_key",
        "access_key",
        "api_key",
        "apikey",
        "private_key",
        "client_secret",
        "auth_token",
        "secret_string",
        "secret_access_key",
        "access_key_secret",
        "connection_string",
    ];
    let ends = [
        "_password",
        "_passwd",
        "_secret",
        "_token",
        "_api_key",
        "_apikey",
        "_secret_key",
        "_private_key",
        "_access_key",
    ];
    whole.contains(&name.as_str()) || ends.iter().any(|end| name.ends_with(end))
}

/// Whether `text` is a secret itself, not a stand-in for one or the name
/// of where one is kept.
fn real(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let stands_in = [
        "changeme",
        "change_me",
        "change-me",
        "example",
        "placeholder",
        "dummy",
        "replace",
        "your",
        "todo",
        "xxxx",
        "****",
        "redacted",
        "<",
    ];
    let named = ["arn:", "/", "$", "projects/", "vault:"];
    text.trim().len() >= 3
        && !stands_in.iter().any(|s| lower.contains(s))
        && !named.iter().any(|n| text.starts_with(n))
}

/// Whether `text` has an access key's ID in it: AWS's begin `AKIA`,
/// Alibaba Cloud's `LTAI`.
fn key_id(text: &str) -> bool {
    let tail = |sign: &str, least: usize| {
        text.match_indices(sign).any(|(at, _)| {
            let after = text[at + sign.len()..].chars();
            after.take_while(char::is_ascii_alphanumeric).count() >= least
        })
    };
    tail("AKIA", 16) || tail("LTAI", 12)
}

/// The secrets written out in `value`, the argument `name`: each by its
/// name from `within` on, and whether it is an access key.
fn secret(name: &str, value: &Value, within: &str, out: &mut Vec<(String, bool)>) {
    let path = match within {
        "" => name.to_string(),
        within => format!("{within}.{name}"),
    };
    match value {
        Value::Str(text) if key_id(text) => out.push((path, true)),
        Value::Str(text) if secret_name(name) && real(text) => out.push((path, false)),
        Value::Object(pairs) => {
            for (key, value) in pairs {
                secret(key, value, &path, out);
            }
        }
        Value::List(items) => {
            for item in items.iter().filter(|i| matches!(i, Value::Object(_))) {
                secret(name, item, within, out);
            }
        }
        _ => {}
    }
}

/// Whether `value`, the argument `name`, has a secret written out in it.
pub fn holds_secret(name: &str, value: &Value) -> bool {
    let mut found = Vec::new();
    secret(name, value, "", &mut found);
    !found.is_empty()
}

fn said(key: bool) -> &'static str {
    match key {
        true => "an access key",
        false => "a secret",
    }
}

/// The secrets written out in `thing`.
fn written(thing: &Thing, out: &mut Vec<Found>) {
    let mut secrets: Vec<(String, bool, u32)> = Vec::new();
    let mut of = |name: &str, attr: &hcl::Attr, within: &str| {
        let mut found = Vec::new();
        secret(name, &hcl::value(&attr.expr), within, &mut found);
        secrets.extend(found.into_iter().map(|(path, key)| (path, key, attr.line)));
    };
    match thing.kind {
        // A variable or an output is named for what it holds.
        Kind::Variable => {
            if let Some(default) = thing.body.attr("default") {
                of(&thing.name, default, "");
            }
        }
        Kind::Output => {
            if let Some(value) = thing.body.attr("value") {
                of(&thing.name, value, "");
            }
        }
        _ => {
            fn walk(body: &Body, within: &str, of: &mut dyn FnMut(&str, &hcl::Attr, &str)) {
                for attr in &body.attrs {
                    of(&attr.name, attr, within);
                }
                for block in &body.blocks {
                    let inner = match within {
                        "" => block.kind.clone(),
                        within => format!("{within}.{}", block.kind),
                    };
                    walk(&block.body, &inner, of);
                }
            }
            walk(&thing.body, "", &mut of);
            // A parameter kept secret, its value beside it.
            let secure = thing.body.text("type").as_deref() == Some("SecureString");
            if let (true, Some(Value::Str(text))) = (secure, thing.body.value("value")) {
                if real(&text) {
                    let line = thing.body.attr("value").map_or(thing.at.line, |a| a.line);
                    secrets.push(("value".into(), false, line));
                }
            }
        }
    }
    secrets.dedup_by(|a, b| a.0 == b.0);
    for (path, key, line) in secrets {
        out.push(Found {
            what: What::Secret,
            grave: true,
            title: format!("{} has {} written out", thing.address, said(key)),
            detail: path,
            line,
        });
    }
}

// -- names that are not there -------------------------------------------------

/// What a module's call says itself, not what it hands on.
const OF_THE_CALL: [&str; 6] = [
    "source",
    "version",
    "count",
    "for_each",
    "providers",
    "depends_on",
];

fn missing(project: &Project, module: &Module, out: &mut Vec<Finding>) {
    let mut told = BTreeSet::new();
    let mut tell = |what: What, title: String, detail: String, at: Place, of: &Thing| {
        if told.insert(title.clone()) {
            out.push(Finding {
                what,
                grave: false,
                title,
                detail,
                at,
                dir: module.dir.clone(),
                of: of.address.clone(),
            });
        }
    };
    for thing in &module.things {
        let place = |line: u32| Place {
            path: thing.at.path.clone(),
            line,
        };
        for used in &thing.uses {
            let by = format!("Used by {}", thing.address);
            // A provider may be handed down by whoever calls the module.
            if used.missing && !used.to.starts_with("provider.") {
                let title = format!("{} is not declared", used.to);
                tell(What::Missing, title, by, place(used.line), thing);
                continue;
            }
            let (Some(output), Some(call)) = (&used.output, module.find(&used.to)) else {
                continue;
            };
            let Source::Local(dir) = project.source(module, call) else {
                continue;
            };
            let called = project.module(&dir).filter(|m| m.whole);
            if called.is_some_and(|m| m.find(&format!("output.{output}")).is_none()) {
                let title = format!("{} has no output {output}", used.to);
                tell(What::Missing, title, by, place(used.line), thing);
            }
        }
        if thing.kind != Kind::Call {
            continue;
        }
        let Source::Local(dir) = project.source(module, thing) else {
            continue;
        };
        let Some(called) = project.module(&dir).filter(|m| m.whole) else {
            continue;
        };
        let given: Vec<&str> = thing.body.attrs.iter().map(|a| a.name.as_str()).collect();
        let taken: Vec<&Thing> = called.of(Kind::Variable).collect();
        let unknown: Vec<&str> = given
            .iter()
            .filter(|name| !OF_THE_CALL.contains(name))
            .filter(|name| !taken.iter().any(|v| v.name == **name))
            .copied()
            .collect();
        let needed: Vec<&str> = taken
            .iter()
            .filter(|v| v.body.attr("default").is_none() && !given.contains(&v.name.as_str()))
            .map(|v| v.name.as_str())
            .collect();
        let at = thing.at.clone();
        if !unknown.is_empty() {
            let title = format!("{} sets {}", thing.address, unknown.join(", "));
            let detail = format!("{dir} takes nothing called that");
            tell(What::Arguments, title, detail, at.clone(), thing);
        }
        if !needed.is_empty() {
            let title = format!("{} does not set {}", thing.address, needed.join(", "));
            tell(What::Arguments, title, format!("{dir} needs it"), at, thing);
        }
    }
}
