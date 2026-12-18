use crate::hcl::{self, Part, Tok, Value};

fn refs(expr: &str) -> Vec<String> {
    let file = hcl::parse(&format!("x = {expr}\n"));
    let attr = file.body.attr("x").expect("an argument");
    hcl::refs(&attr.expr)
        .into_iter()
        .map(|r| r.parts.join("."))
        .collect()
}

fn value(expr: &str) -> Value {
    let file = hcl::parse(&format!("x = {expr}\n"));
    hcl::value(&file.body.attr("x").expect("an argument").expr)
}

fn text(s: &str) -> Value {
    Value::Str(s.into())
}

#[test]
fn blocks_labels_and_arguments() {
    let file = hcl::parse(
        "# a comment\nresource \"aws_s3_bucket\" \"logs\" { // another\n  bucket = \"logs\"\n\n  \
         versioning {\n    enabled = true /* inline */\n  }\n}\n\nlocals { a = 1 }\n",
    );
    assert!(file.whole);
    let [bucket, locals] = file.body.blocks.as_slice() else {
        panic!("{:?}", file.body.blocks);
    };
    assert_eq!(bucket.kind, "resource");
    assert_eq!(bucket.labels, ["aws_s3_bucket", "logs"]);
    assert_eq!((bucket.line, bucket.end), (2, 8));
    assert_eq!(bucket.body.text("bucket").as_deref(), Some("logs"));
    assert_eq!(bucket.body.attr("bucket").unwrap().line, 3);
    let versioning = bucket.body.blocks("versioning").next().unwrap();
    assert_eq!(versioning.body.value("enabled"), Some(Value::Bool(true)));
    assert_eq!((versioning.line, versioning.end), (5, 7));
    // A block on one line.
    assert_eq!(locals.body.value("a"), Some(Value::Num("1".into())));
    assert_eq!((locals.line, locals.end), (10, 10));
}

#[test]
fn values_written_out() {
    assert_eq!(value("\"a\\\"b\\n\""), text("a\"b\n"));
    assert_eq!(value("-3"), Value::Num("-3".into()));
    assert_eq!(value("1.5e3"), Value::Num("1.5e3".into()));
    assert_eq!(value("null"), Value::Null);
    assert_eq!(value("var.x"), Value::Other);
    assert_eq!(
        value("[\"a\", \"b\",\n  \"c\",\n]"),
        Value::List(vec![text("a"), text("b"), text("c")])
    );
    assert_eq!(
        value("{\n  a = 1\n  \"b\" : [true]\n  c = { d = \"e\" }, f = var.g\n}"),
        Value::Object(vec![
            ("a".into(), Value::Num("1".into())),
            ("b".into(), Value::List(vec![Value::Bool(true)])),
            ("c".into(), Value::Object(vec![("d".into(), text("e"))])),
            ("f".into(), Value::Other),
        ])
    );
    // Code in a string: as it is written.
    assert_eq!(
        value("\"${var.a}-x\""),
        Value::Template("${var.a}-x".into())
    );
    // `$${` is no code.
    assert_eq!(value("\"$${a} %%{b}\""), text("${a} %{b}"));
    // Neither a list nor an object: worked out.
    assert_eq!(value("[for s in var.list : s.id]"), Value::Other);
    assert_eq!(value("{ for k, v in var.map : k => v }"), Value::Other);
    assert_eq!(value("[1][0]"), Value::Other);
    assert_eq!(value("concat([1], [2])"), Value::Other);
}

#[test]
fn heredocs() {
    let file = hcl::parse(
        "a = <<EOT\n{\n  \"x\": \"${var.x}\"\n}\nEOT\nb = <<-EOT\n    plain\n    EOT\nc = 1\n",
    );
    assert!(file.whole);
    assert_eq!(
        hcl::value(&file.body.attr("a").unwrap().expr),
        Value::Template("{\n  \"x\": \"${var.x}\"\n}\n".into())
    );
    assert_eq!(file.body.text("b").as_deref(), Some("    plain\n"));
    // What follows a heredoc is still read, on its own line.
    assert_eq!(file.body.attr("c").unwrap().line, 9);
    assert_eq!(
        refs("<<EOT\n${aws_s3_bucket.logs.arn}/*\nEOT"),
        ["aws_s3_bucket.logs.arn"]
    );
}

#[test]
fn names_in_a_value() {
    assert_eq!(refs("aws_vpc.main.id"), ["aws_vpc.main.id"]);
    assert_eq!(
        refs("\"${var.name}-${local.env}\""),
        ["var.name", "local.env"]
    );
    assert_eq!(refs("aws_subnet.public[0].id"), ["aws_subnet.public.id"]);
    assert_eq!(refs("aws_subnet.public[*].id"), ["aws_subnet.public.id"]);
    assert_eq!(refs("aws_subnet.public.*.id"), ["aws_subnet.public.id"]);
    assert_eq!(refs("aws_instance.web.0.id"), ["aws_instance.web.id"]);
    assert_eq!(refs("var.zones[count.index]"), ["var.zones", "count.index"]);
    assert_eq!(
        refs("module.vpc.subnets[\"a\"].id"),
        ["module.vpc.subnets.id"]
    );
    assert_eq!(refs("data.aws_ami.ubuntu.id"), ["data.aws_ami.ubuntu.id"]);
    // A function is no name, what it is given is.
    assert_eq!(
        refs("merge(local.tags, { Name = var.name })"),
        ["local.tags", "var.name"]
    );
    assert_eq!(
        refs("length(var.zones) > 0 ? var.a : var.b"),
        ["var.zones", "var.a", "var.b"]
    );
    // An object's keys are no names.
    assert_eq!(
        refs("{ a = var.x, c : var.y, (var.k) = 1 }"),
        ["var.x", "var.y", "var.k"]
    );
    // What a `for` goes through is, what it calls each is not.
    assert_eq!(
        refs("[for s in aws_subnet.public : s.id if s.zone != var.skip]"),
        ["aws_subnet.public", "var.skip"]
    );
    assert_eq!(
        refs("{ for k, v in var.buckets : k => v.arn }"),
        ["var.buckets"]
    );
    assert_eq!(
        refs("\"%{ for ip in var.ips ~}${ip.address}\\n%{ endfor }\""),
        ["var.ips"]
    );
    // Strings in code in strings.
    assert_eq!(
        refs("\"${lookup(var.map, \"key\", local.fallback)}\""),
        ["var.map", "local.fallback"]
    );
    assert_eq!(refs("[aws_a.b, module.c]"), ["aws_a.b", "module.c"]);
}

#[test]
fn what_is_not_understood_is_passed_over() {
    // A brace never closed.
    let file = hcl::parse("resource \"a\" \"b\" {\n  x = 1\n");
    assert!(!file.whole);
    assert_eq!(file.body.blocks.len(), 1);
    // A line of nothing known, between two that are.
    let file = hcl::parse("a = 1\n}{ ??? \nb = 2\n");
    assert!(!file.whole);
    assert_eq!(file.body.attrs.len(), 2);
    // A string never closed ends with its line.
    let file = hcl::parse("a = \"open\nb = 2\n");
    assert_eq!(file.body.text("a").as_deref(), Some("open"));
    assert_eq!(file.body.value("b"), Some(Value::Num("2".into())));
    // Windows' line ends, and a mark before the first letter.
    let file = hcl::parse("\u{feff}a = 1\r\nb = <<EOT\r\nx\r\nEOT\r\nc = 3\r\n");
    assert!(file.whole);
    assert_eq!(file.body.attrs.len(), 3);
    assert_eq!(file.body.attr("c").unwrap().line, 5);
}

#[test]
fn deep_nesting_ends_without_a_crash() {
    let deep = "a {\n".repeat(5000) + &"}\n".repeat(5000);
    assert!(!hcl::parse(&deep).whole);
    let deep = format!("x = {}1{}\n", "[".repeat(5000), "]".repeat(5000));
    let file = hcl::parse(&deep);
    assert!(matches!(
        hcl::value(&file.body.attr("x").unwrap().expr),
        Value::List(_)
    ));
    assert!(hcl::refs(&file.body.attr("x").unwrap().expr).is_empty());
    let deep = format!("x = {}\n", "\"${".repeat(5000));
    hcl::parse(&deep);
}

#[test]
fn a_string_from_elsewhere_is_a_template_too() {
    let Tok::Str(parts) = hcl::template("${aws_vpc.main.id}/x \"y\"", 7) else {
        panic!();
    };
    let [Part::Code(code, written), Part::Lit(rest)] = parts.as_slice() else {
        panic!("{parts:?}");
    };
    assert_eq!(written, "aws_vpc.main.id");
    assert_eq!(code[0].line, 7);
    assert_eq!(rest, "/x \"y\"");
}

#[test]
fn functions_and_strings_are_found() {
    let file = hcl::parse("x = templatefile(\"${path.module}/a.tpl\", { b = file(\"c.txt\") })\n");
    let attr = file.body.attr("x").unwrap();
    let mut calls = Vec::new();
    hcl::calls(&attr.expr, &mut calls);
    let names: Vec<&str> = calls.iter().map(|(name, _)| *name).collect();
    assert_eq!(names, ["templatefile", "file"]);
    assert_eq!(hcl::value(calls[1].1), text("c.txt"));
    let mut strings = Vec::new();
    hcl::strings(&attr.expr, &mut strings);
    assert_eq!(strings.len(), 2);
}
