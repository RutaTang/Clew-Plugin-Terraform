use crate::config::Kind;
use crate::project::{join, Source};
use crate::support::{case, project};

#[test]
fn the_shop_is_three_modules() {
    let shop = case("shop");
    let dirs: Vec<&str> = shop.modules.iter().map(|m| m.dir.as_str()).collect();
    assert_eq!(dirs, ["", "modules/api", "modules/network"]);
    assert!(shop.modules.iter().all(|m| m.whole));
    let roots: Vec<&str> = shop.roots().iter().map(|m| m.dir.as_str()).collect();
    assert_eq!(roots, [""]);
    let root = shop.module("").unwrap();
    assert_eq!(shop.title(root), "shop");
    assert_eq!(root.of(Kind::Resource).count(), 12);
    assert_eq!(root.of(Kind::Data).count(), 1);
    assert_eq!(root.of(Kind::Variable).count(), 8);
    assert_eq!(root.of(Kind::Output).count(), 4);
    assert_eq!(root.of(Kind::Local).count(), 2);
    assert_eq!(root.of(Kind::Provider).count(), 2);
    assert!(root.find("provider.aws").is_some() && root.find("provider.aws.us").is_some());
    assert_eq!(root.version.as_deref(), Some(">= 1.6"));
    let required: Vec<(&str, &str, &str)> = root
        .required
        .iter()
        .map(|r| (r.name.as_str(), r.source.as_str(), r.version.as_str()))
        .collect();
    assert_eq!(
        required,
        [
            ("aws", "hashicorp/aws", "~> 5.40"),
            ("random", "hashicorp/random", "~> 3.6")
        ]
    );
    let backend = root.backend.as_ref().unwrap();
    assert_eq!(backend.kind, "s3");
    assert_eq!(
        backend.body.text("bucket").as_deref(),
        Some("shop-terraform-state")
    );
    assert_eq!(root.given.len(), 3);

    let source = |name: &str| shop.source(root, root.find(name).unwrap());
    assert_eq!(
        source("module.network"),
        Source::Local("modules/network".into())
    );
    assert_eq!(
        source("module.cdn"),
        Source::Registry("terraform-aws-modules/cloudfront/aws".into())
    );
    let callers = shop.callers("modules/api");
    assert_eq!(callers.len(), 1);
    assert_eq!(callers[0].1.address, "module.api");
    assert_eq!(
        shop.around("modules/api/src/index.js").unwrap().dir,
        "modules/api"
    );
    assert_eq!(shop.around("README.md").unwrap().dir, "");
}

#[test]
fn what_a_thing_uses() {
    let shop = case("shop");
    let root = shop.module("").unwrap();
    let uses = |address: &str| {
        let thing = root.find(address).unwrap();
        let used = root.used_by(thing, false);
        let said = used
            .iter()
            .map(|(to, via)| format!("{to} by {}", via.join(", ")));
        said.collect::<Vec<_>>()
    };
    // Through its locals, to what they stand for.
    assert_eq!(
        uses("aws_s3_bucket.uploads"),
        [
            "random_id.suffix by bucket",
            "var.environment by bucket",
            "var.project by bucket"
        ]
    );
    assert_eq!(
        uses("aws_db_instance.main"),
        [
            "aws_db_subnet_group.main by db_subnet_group_name",
            "aws_security_group.database by vpc_security_group_ids",
            "var.environment by identifier, skip_final_snapshot",
            "var.project by identifier",
        ]
    );
    assert_eq!(
        uses("aws_s3_bucket_policy.logs"),
        [
            "aws_s3_bucket.logs by bucket",
            "data.aws_iam_policy_document.logs by policy"
        ]
    );
    // A module's output, by its name.
    let api = root.find("output.api_url").unwrap();
    assert_eq!(api.uses[0].to, "module.api");
    assert_eq!(api.uses[0].output.as_deref(), Some("url"));
    // Who uses a thing, and on which lines.
    let users = root.users("aws_s3_bucket.uploads");
    let who: Vec<&str> = users
        .iter()
        .map(|(thing, _)| thing.address.as_str())
        .collect();
    assert_eq!(
        who,
        [
            "module.api",
            "module.cdn",
            "output.uploads_bucket",
            "aws_s3_bucket_acl.uploads",
            "aws_s3_bucket_versioning.uploads"
        ]
    );
    // The provider a thing is of.
    assert_eq!(root.find("aws_db_instance.main").unwrap().provider(), "aws");
    // Nothing in the network is said to use what `count` and the like are.
    let network = shop.module("modules/network").unwrap();
    let subnet = network.find("aws_subnet.public").unwrap();
    assert!(subnet.uses.iter().all(|u| !u.missing), "{:?}", subnet.uses);
    assert!(subnet.several().is_some());
}

#[test]
fn the_mall_is_read() {
    let mall = case("mall");
    let [module] = mall.modules.as_slice() else {
        panic!();
    };
    assert!(module.whole);
    assert_eq!(module.of(Kind::Resource).count(), 17);
    assert_eq!(module.of(Kind::Data).count(), 2);
    assert_eq!(module.backend.as_ref().unwrap().kind, "oss");
    assert_eq!(module.required[0].source, "aliyun/alicloud");
    // What a `dynamic` block names is no resource of the module's.
    let servers = module.find("alicloud_slb_backend_server.web").unwrap();
    let used: Vec<&str> = servers.uses.iter().map(|u| u.to.as_str()).collect();
    assert_eq!(
        used,
        ["alicloud_slb_load_balancer.web", "alicloud_instance.web"]
    );
    assert_eq!(servers.uses[1].via, "backend_servers");
    assert!(module
        .things
        .iter()
        .all(|t| t.uses.iter().all(|u| !u.missing)));
}

#[test]
fn modules_are_found_by_their_sources() {
    let project = project(&[
        ("envs/prod/main.tf", "module \"a\" { source = \"../../modules/a\" }\nmodule \"b\" { source = \"../../modules/gone\" }\nmodule \"c\" { source = \"git::https://example.com/x.git//sub?ref=v1\" }\nmodule \"d\" { source = \"app.terraform.io/acme/vpc/aws\" }\nmodule \"e\" { source = var.where }\nmodule \"f\" { source = \"../../../outside\" }\nmodule \"g\" { source = \"github.com/acme/mod\" }\n"),
        ("modules/a/main.tf", "resource \"null_resource\" \"x\" {}\n"),
        ("modules/a/.terraform/modules/x/main.tf", "resource \"null_resource\" \"y\" {}\n"),
        ("notes/values.tfvars", "a = 1\n"),
    ]);
    let dirs: Vec<&str> = project.modules.iter().map(|m| m.dir.as_str()).collect();
    assert_eq!(dirs, ["envs/prod", "modules/a"]);
    let prod = project.module("envs/prod").unwrap();
    let source = |name: &str| project.source(prod, prod.find(name).unwrap());
    assert_eq!(source("module.a"), Source::Local("modules/a".into()));
    assert_eq!(source("module.b"), Source::Absent("modules/gone".into()));
    assert!(matches!(source("module.c"), Source::Elsewhere(_)));
    assert!(matches!(source("module.d"), Source::Registry(_)));
    assert_eq!(source("module.e"), Source::Unknown);
    assert!(matches!(source("module.f"), Source::Absent(_)));
    assert!(matches!(source("module.g"), Source::Elsewhere(_)));
    assert_eq!(join("a/b", "../c").as_deref(), Some("a/c"));
    assert_eq!(join("", "./x/").as_deref(), Some("x"));
    assert_eq!(join("a", "../..").as_deref(), None);
    assert_eq!(project.has("modules/a"), Some(true));
    assert_eq!(project.has("modules/a/main.tf"), Some(false));
    assert_eq!(project.has("modules"), Some(true));
    assert_eq!(project.has("modul"), None);
}

#[test]
fn terraform_as_json() {
    let project = project(&[(
        "main.tf.json",
        r#"{
  "//": "made by a tool",
  "terraform": {
    "required_providers": { "aws": { "source": "hashicorp/aws", "version": "~> 5.0" } },
    "backend": { "s3": { "bucket": "state" } }
  },
  "variable": { "name": { "default": "x" } },
  "locals": { "full": "${var.name}-app" },
  "provider": { "aws": [{ "region": "eu-west-1" }, { "alias": "us", "region": "us-east-1" }] },
  "resource": {
    "aws_s3_bucket": {
      "logs": { "bucket": "${local.full}-logs" }
    },
    "aws_security_group": {
      "web": {
        "ingress": [{ "from_port": 22, "to_port": 22, "protocol": "tcp", "cidr_blocks": ["0.0.0.0/0"] }]
      }
    }
  },
  "data": { "aws_caller_identity": { "me": {} } },
  "module": { "vpc": { "source": "./vpc", "bucket": "${aws_s3_bucket.logs.id}" } },
  "output": { "bucket": { "value": "${aws_s3_bucket.logs.arn}" } }
}"#,
    )]);
    let [module] = project.modules.as_slice() else {
        panic!();
    };
    assert!(module.whole);
    let addresses: Vec<&str> = module.things.iter().map(|t| t.address.as_str()).collect();
    assert_eq!(
        addresses,
        [
            "var.name",
            "local.full",
            "provider.aws",
            "provider.aws.us",
            "aws_s3_bucket.logs",
            "aws_security_group.web",
            "data.aws_caller_identity.me",
            "module.vpc",
            "output.bucket"
        ]
    );
    assert_eq!(module.required[0].version, "~> 5.0");
    assert_eq!(module.backend.as_ref().unwrap().kind, "s3");
    let bucket = module.find("aws_s3_bucket.logs").unwrap();
    assert_eq!(bucket.at.line, 12);
    assert_eq!(bucket.uses[0].to, "local.full");
    assert_eq!(
        module.find("output.bucket").unwrap().uses[0].to,
        "aws_s3_bucket.logs"
    );
    // Its rules are judged as the others' are.
    assert_eq!(project.findings.len(), 1, "{:?}", project.findings);
    assert_eq!(
        project.findings[0].title,
        "aws_security_group.web is open to anyone"
    );
    assert_eq!(project.findings[0].detail, "Port 22, SSH");
    // JSON that is none leaves its module not read whole.
    let broken = self::project(&[
        ("a.tf.json", "{ \"resource\": "),
        ("b.tf", "locals { a = var.b }\n"),
    ]);
    assert!(!broken.modules[0].whole);
    assert!(broken.findings.is_empty());
}

/// A real folder read, and what was made of it said: ignored, and passing
/// with nothing set. `TF_SWEEP` names the folder.
///
///     TF_SWEEP=~/code/infra cargo test --manifest-path tests/Cargo.toml by_hand -- --ignored --nocapture
#[test]
#[ignore = "reads the folder TF_SWEEP names"]
fn by_hand_sweep_a_real_folder() {
    let Some(folder) = std::env::var_os("TF_SWEEP") else {
        return;
    };
    let began = std::time::Instant::now();
    let project = crate::project::Project::read(&crate::support::Disk(folder.into()));
    let took = began.elapsed();
    let things: usize = project.modules.iter().map(|m| m.things.len()).sum();
    let uses: usize = project
        .modules
        .iter()
        .flat_map(|m| &m.things)
        .map(|t| t.uses.len())
        .sum();
    println!(
        "{} modules, {} roots, {things} things, {uses} uses, {} findings, in {took:?}",
        project.modules.len(),
        project.roots().len(),
        project.findings.len()
    );
    for kind in [
        Kind::Resource,
        Kind::Data,
        Kind::Call,
        Kind::Variable,
        Kind::Output,
        Kind::Local,
        Kind::Provider,
    ] {
        println!(
            "  {kind:?}: {}",
            project
                .modules
                .iter()
                .map(|m| m.of(kind).count())
                .sum::<usize>()
        );
    }
    for module in project.modules.iter().filter(|m| !m.whole) {
        println!("  NOT WHOLE: {}", module.dir);
    }
    let mut by: std::collections::BTreeMap<String, usize> = Default::default();
    for finding in &project.findings {
        *by.entry(format!("{:?}", finding.what)).or_default() += 1;
    }
    println!("  {by:?}");
    if let Ok(dir) = std::env::var("TF_SWEEP_MAP") {
        let module = project.module(&dir).expect("the module");
        let map = crate::map::Map::of(module, false);
        for (n, card) in map.cards.iter().enumerate() {
            let first = card.things[0];
            println!(
                "  card {n}: {} x{} column {}",
                crate::map::sort(first),
                card.things.len(),
                card.column
            );
        }
        for (from, to, via) in &map.lines {
            println!("  line {from} -> {to} ({via})");
        }
    }
    if std::env::var_os("TF_SWEEP_ALL").is_some() {
        for f in &project.findings {
            println!("  {} | {} | {}:{}", f.title, f.detail, f.at.path, f.at.line);
        }
    }
}

/// The forms of the language that modules in use are written in: every
/// one is read, and none is taken for a name that is not there.
#[test]
fn the_forms_modules_are_written_in() {
    let idioms = case("idioms");
    let [module] = idioms.modules.as_slice() else {
        panic!();
    };
    assert!(module.whole);
    let addresses =
        |kind: Kind| -> Vec<&str> { module.of(kind).map(|t| t.address.as_str()).collect() };
    assert_eq!(
        addresses(Kind::Resource),
        [
            "aws_vpc.this",
            "aws_eip.nat",
            "aws_subnet.public",
            "aws_security_group.this",
            "aws_s3_bucket.this",
            "aws_s3_bucket_policy.this",
        ]
    );
    // The data source inside a `check` is the check's own.
    assert_eq!(
        addresses(Kind::Data),
        ["data.aws_availability_zones.available"]
    );
    assert_eq!(addresses(Kind::Call), ["module.eks"]);
    assert_eq!(addresses(Kind::Provider), ["provider.aws.replica"]);
    assert_eq!(module.of(Kind::Variable).count(), 12);
    assert_eq!(module.of(Kind::Local).count(), 8);
    assert_eq!(module.backend.as_ref().unwrap().kind, "s3");
    assert_eq!(module.version.as_deref(), Some(">= 1.3"));

    let uses = |address: &str| -> Vec<String> {
        let thing = module.find(address).unwrap();
        let used = module.used_by(thing, false);
        let said = used
            .into_iter()
            .map(|(to, via)| format!("{to} by {}", via.join(", ")));
        said.collect()
    };
    // `each`, `count` and a function's name are no things of the module.
    assert_eq!(
        uses("aws_subnet.public"),
        [
            "aws_vpc.this by vpc_id, depends_on",
            "var.azs by availability_zone",
            "var.name by tags",
            "var.subnets by for_each",
        ]
    );
    // What a `dynamic` block calls its turn is none either.
    assert_eq!(
        uses("aws_security_group.this"),
        [
            "aws_vpc.this by vpc_id",
            "var.ingress_rules by ingress",
            "var.name by name_prefix"
        ]
    );
    // A provider named for a thing, and `terraform` and `path`, which are
    // the language's own.
    assert_eq!(
        uses("aws_s3_bucket.this"),
        ["provider.aws.replica by provider", "var.name by bucket"]
    );
    // Through a local, into the JSON it writes.
    assert_eq!(
        uses("aws_s3_bucket_policy.this"),
        ["aws_s3_bucket.this by bucket, policy"]
    );
    assert_eq!(
        uses("module.eks"),
        [
            "aws_subnet.public by subnet_ids",
            "aws_vpc.this by vpc_id",
            "provider.aws.replica by providers",
            "var.name by cluster_name",
        ]
    );
    assert_eq!(uses("output.subnet_ids"), ["aws_subnet.public by value"]);
    // A template's `for` binds its own name; the zones come from the data.
    assert_eq!(
        uses("output.motd"),
        [
            "data.aws_availability_zones.available by value",
            "var.name by value"
        ]
    );
    assert!(module
        .things
        .iter()
        .all(|t| t.uses.iter().all(|u| !u.missing)));
    // Nothing here is open, a secret or allows everything; nothing is
    // said to be missing.
    assert_eq!(idioms.findings.len(), 0, "{:?}", idioms.findings);
}
