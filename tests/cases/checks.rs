use crate::checks::{secret_name, What};
use crate::support::{case, project};

fn said(project: &crate::project::Project) -> Vec<String> {
    let said = project.findings.iter().map(|f| {
        let mark = if f.grave { "!" } else { " " };
        format!(
            "{mark} {} | {} | {}:{}",
            f.title, f.detail, f.at.path, f.at.line
        )
    });
    said.collect()
}

/// The findings of one file of Terraform.
fn found(text: &str) -> Vec<String> {
    let project = project(&[("main.tf", text)]);
    let said = project
        .findings
        .iter()
        .map(|f| format!("{} | {}", f.title, f.detail));
    said.collect()
}

#[test]
fn the_shop() {
    let shop = case("shop");
    assert_eq!(
        said(&shop),
        [
            "! aws_security_group.database is open to anyone | Port 5432, PostgreSQL | database.tf:10",
            "! aws_db_instance.main can be reached from the internet | publicly_accessible is on | database.tf:36",
            "! aws_s3_bucket_acl.uploads lets anyone read | acl is public-read | storage.tf:11",
            "! aws_db_instance.main has a secret written out | password | database.tf:33",
            "! aws_lambda_function.orders has a secret written out | environment.variables.STRIPE_API_KEY | modules/api/main.tf:63",
            "! prod.tfvars has a secret written out | db_password | prod.tfvars:3",
            "  aws_iam_role_policy.orders allows everything | Every action on every resource | modules/api/main.tf:24",
            "  module.api sets stage_name | modules/api takes nothing called that | main.tf:53",
            "  module.api does not set stage | modules/api needs it | main.tf:53",
        ]
    );
    assert_eq!(shop.findings[0].of, "aws_security_group.database");
    assert_eq!(shop.findings[4].dir, "modules/api");
}

#[test]
fn the_mall() {
    assert_eq!(
        said(&case("mall")),
        [
            "! alicloud_security_group_rule.ssh is open to anyone | Port 22, SSH | main.tf:76",
            "! alicloud_oss_bucket.assets lets anyone read | acl is public-read | main.tf:117",
            "! alicloud_db_instance.orders is open to anyone | security_ips has 0.0.0.0/0 | main.tf:126",
            "! alicloud_instance.web has a secret written out | password | main.tf:93",
            "  alicloud_security_group_rule.http is open to anyone | Port 80 | main.tf:60",
            "  alicloud_security_group_rule.https is open to anyone | Port 443 | main.tf:68",
            "  alicloud_ram_role_policy_attachment.notify gives full access | AdministratorAccess | main.tf:147",
        ]
    );
}

#[test]
fn rules_open_to_anyone() {
    // Every way AWS has of writing one.
    assert_eq!(
        found(
            "resource \"aws_security_group\" \"a\" {\n  ingress {\n    from_port = 80\n    to_port = 80\n    protocol = \"tcp\"\n    cidr_blocks = [\"0.0.0.0/0\"]\n  }\n  ingress {\n    from_port = 443\n    to_port = 443\n    protocol = \"tcp\"\n    ipv6_cidr_blocks = [\"::/0\"]\n  }\n  ingress {\n    from_port = 22\n    to_port = 22\n    protocol = \"tcp\"\n    cidr_blocks = [\"10.0.0.0/8\"]\n  }\n  ingress {\n    protocol = \"icmp\"\n    from_port = -1\n    to_port = -1\n    cidr_blocks = [\"0.0.0.0/0\"]\n  }\n}\n"
        ),
        ["aws_security_group.a is open to anyone | Ports 80, 443"]
    );
    assert_eq!(
        found("resource \"aws_security_group\" \"a\" {\n  ingress = [{ from_port = 0, to_port = 65535, protocol = \"tcp\", cidr_blocks = [\"0.0.0.0/0\"] }]\n}\n"),
        ["aws_security_group.a is open to anyone | Every port"]
    );
    assert_eq!(
        found("resource \"aws_security_group\" \"a\" {\n  dynamic \"ingress\" {\n    for_each = var.ports\n    content {\n      from_port = ingress.value\n      to_port = ingress.value\n      protocol = \"tcp\"\n      cidr_blocks = [\"0.0.0.0/0\"]\n    }\n  }\n}\nvariable \"ports\" {}\n"),
        ["aws_security_group.a is open to anyone | Any address"]
    );
    assert_eq!(
        found("resource \"aws_security_group_rule\" \"a\" {\n  type = \"ingress\"\n  protocol = \"-1\"\n  from_port = 0\n  to_port = 0\n  cidr_blocks = [\"0.0.0.0/0\"]\n}\nresource \"aws_security_group_rule\" \"out\" {\n  type = \"egress\"\n  protocol = \"-1\"\n  cidr_blocks = [\"0.0.0.0/0\"]\n}\n"),
        ["aws_security_group_rule.a is open to anyone | Every port"]
    );
    assert_eq!(
        found("resource \"aws_vpc_security_group_ingress_rule\" \"a\" {\n  cidr_ipv4 = \"0.0.0.0/0\"\n  from_port = 3000\n  to_port = 3400\n  ip_protocol = \"tcp\"\n}\n"),
        ["aws_vpc_security_group_ingress_rule.a is open to anyone | Ports 3000–3400"]
    );
    // A value worked out as Terraform runs opens nothing that is known.
    assert!(found("resource \"aws_security_group_rule\" \"a\" {\n  type = \"ingress\"\n  cidr_blocks = var.allowed\n}\nvariable \"allowed\" {}\n").is_empty());
    // The other clouds'.
    assert_eq!(
        found("resource \"alicloud_security_group_rule\" \"a\" {\n  type = \"ingress\"\n  ip_protocol = \"all\"\n  port_range = \"-1/-1\"\n  cidr_ip = \"0.0.0.0/0\"\n}\nresource \"alicloud_security_group_rule\" \"b\" {\n  type = \"ingress\"\n  policy = \"drop\"\n  port_range = \"22/22\"\n  cidr_ip = \"0.0.0.0/0\"\n}\n"),
        ["alicloud_security_group_rule.a is open to anyone | Every port"]
    );
    assert_eq!(
        found("resource \"google_compute_firewall\" \"a\" {\n  source_ranges = [\"0.0.0.0/0\"]\n  allow {\n    protocol = \"tcp\"\n    ports = [\"22\", \"8000-9000\"]\n  }\n}\nresource \"google_compute_firewall\" \"out\" {\n  direction = \"EGRESS\"\n  source_ranges = [\"0.0.0.0/0\"]\n  allow {\n    protocol = \"all\"\n  }\n}\n"),
        ["google_compute_firewall.a is open to anyone | Ports 22, 8000–9000"]
    );
    assert_eq!(
        found("resource \"azurerm_network_security_group\" \"a\" {\n  security_rule {\n    direction = \"Inbound\"\n    access = \"Allow\"\n    source_address_prefix = \"*\"\n    destination_port_range = \"3389\"\n  }\n  security_rule {\n    direction = \"Inbound\"\n    access = \"Deny\"\n    source_address_prefix = \"*\"\n    destination_port_range = \"*\"\n  }\n}\n"),
        ["azurerm_network_security_group.a is open to anyone | Port 3389, Remote Desktop"]
    );
}

#[test]
fn storage_and_databases_open_to_anyone() {
    assert_eq!(
        found("resource \"aws_s3_bucket\" \"a\" {\n  acl = \"public-read-write\"\n}\nresource \"aws_s3_bucket\" \"b\" {\n  acl = \"private\"\n}\n"),
        ["aws_s3_bucket.a lets anyone read and write | acl is public-read-write"]
    );
    assert_eq!(
        found("resource \"google_storage_bucket_iam_member\" \"a\" {\n  role = \"roles/storage.objectViewer\"\n  member = \"allUsers\"\n}\n"),
        ["google_storage_bucket_iam_member.a lets anyone in | allUsers"]
    );
    assert_eq!(
        found("resource \"azurerm_storage_container\" \"a\" {\n  container_access_type = \"blob\"\n}\n"),
        ["azurerm_storage_container.a lets anyone read | container_access_type is blob"]
    );
    assert_eq!(
        found("resource \"google_sql_database_instance\" \"a\" {\n  settings {\n    ip_configuration {\n      authorized_networks {\n        value = \"0.0.0.0/0\"\n      }\n    }\n  }\n}\n"),
        ["google_sql_database_instance.a is open to anyone | authorized_networks has 0.0.0.0/0"]
    );
    assert_eq!(
        found("resource \"azurerm_mssql_firewall_rule\" \"a\" {\n  start_ip_address = \"0.0.0.0\"\n  end_ip_address = \"255.255.255.255\"\n}\n"),
        ["azurerm_mssql_firewall_rule.a is open to anyone | Every address"]
    );
    assert_eq!(
        found("resource \"aws_lambda_function_url\" \"a\" {\n  authorization_type = \"NONE\"\n}\n"),
        ["aws_lambda_function_url.a answers anyone | authorization_type is NONE"]
    );
}

#[test]
fn policies() {
    // Written as JSON in a heredoc, with code in it.
    assert_eq!(
        found("resource \"aws_s3_bucket_policy\" \"a\" {\n  policy = <<EOT\n{\n  \"Statement\": [{ \"Effect\": \"Allow\", \"Principal\": \"*\", \"Action\": \"s3:GetObject\", \"Resource\": \"${aws_s3_bucket.b.arn}/*\" }]\n}\nEOT\n}\nresource \"aws_s3_bucket\" \"b\" {}\n"),
        ["aws_s3_bucket_policy.a lets anyone in | Its policy allows every principal"]
    );
    // A condition narrows it: not judged.
    assert!(found("resource \"aws_sns_topic_policy\" \"a\" {\n  policy = jsonencode({ Statement = [{ Effect = \"Allow\", Principal = { AWS = \"*\" }, Action = \"sns:Publish\", Resource = \"*\", Condition = { StringEquals = { \"aws:SourceAccount\" = \"1\" } } }] })\n}\n").is_empty());
    assert_eq!(
        found("resource \"aws_iam_role\" \"a\" {\n  assume_role_policy = jsonencode({ Statement = [{ Effect = \"Allow\", Principal = { AWS = \"*\" }, Action = \"sts:AssumeRole\" }] })\n}\n"),
        ["aws_iam_role.a can be assumed by anyone | Its policy allows every principal"]
    );
    assert_eq!(
        found("data \"aws_iam_policy_document\" \"a\" {\n  statement {\n    actions = [\"s3:*\"]\n    resources = [\"*\"]\n  }\n  statement {\n    actions = [\"*\"]\n    resources = [\"*\"]\n  }\n}\ndata \"aws_iam_policy_document\" \"b\" {\n  statement {\n    effect = \"Deny\"\n    actions = [\"*\"]\n    resources = [\"*\"]\n  }\n}\n"),
        ["data.aws_iam_policy_document.a allows everything | Every action on every resource"]
    );
    assert_eq!(
        found("data \"aws_iam_policy_document\" \"a\" {\n  statement {\n    actions = [\"s3:GetObject\"]\n    resources = [\"*\"]\n    principals {\n      type = \"*\"\n      identifiers = [\"*\"]\n    }\n  }\n}\n"),
        ["data.aws_iam_policy_document.a lets anyone in | A statement allows every principal"]
    );
    assert_eq!(
        found("resource \"aws_iam_role_policy_attachment\" \"a\" {\n  policy_arn = \"arn:aws:iam::aws:policy/AdministratorAccess\"\n}\nresource \"aws_iam_role_policy_attachment\" \"b\" {\n  policy_arn = \"arn:aws:iam::aws:policy/ReadOnlyAccess\"\n}\n"),
        ["aws_iam_role_policy_attachment.a gives full access | AdministratorAccess"]
    );
}

#[test]
fn secrets() {
    for (name, is) in [
        ("password", true),
        ("master_password", true),
        ("DB_PASSWORD", true),
        ("secret_key", true),
        ("client_secret", true),
        ("github_token", true),
        ("password_length", false),
        ("kms_key_id", false),
        ("hash_key", false),
        ("key_name", false),
        ("secret_name", false),
        ("public_key", false),
    ] {
        assert_eq!(secret_name(name), is, "{name}");
    }
    let key = format!("AK{}", "IAIOSFODNN7EXAMPLE");
    let text = format!(
        "provider \"aws\" {{\n  access_key = \"{key}\"\n  secret_key = var.secret\n}}\n\
         variable \"secret\" {{}}\n\
         variable \"api_token\" {{\n  default = \"tok-live-1234567890\"\n}}\n\
         variable \"other_token\" {{\n  default = \"\"\n}}\n\
         locals {{\n  admin_password = \"hunter2hunter2\"\n  note = \"password\"\n}}\n\
         resource \"aws_db_instance\" \"a\" {{\n  password = \"changeme\"\n}}\n\
         resource \"aws_db_instance\" \"b\" {{\n  password = \"<set me>\"\n}}\n\
         resource \"aws_db_instance\" \"c\" {{\n  password = random_password.c.result\n}}\n\
         resource \"random_password\" \"c\" {{}}\n\
         resource \"aws_ssm_parameter\" \"d\" {{\n  type = \"SecureString\"\n  value = \"p4ssw0rd-for-all\"\n}}\n\
         resource \"kubernetes_secret\" \"e\" {{\n  data = {{\n    password = \"hunter2hunter2\"\n    user = \"admin\"\n  }}\n}}\n\
         resource \"aws_secretsmanager_secret_version\" \"f\" {{\n  secret_string = \"arn:aws:secretsmanager:eu-west-1:1:secret:x\"\n}}\n"
    );
    assert_eq!(
        found(&text),
        [
            "provider.aws has an access key written out | access_key",
            "var.api_token has a secret written out | api_token",
            "local.admin_password has a secret written out | admin_password",
            "aws_ssm_parameter.d has a secret written out | value",
            "kubernetes_secret.e has a secret written out | data.password",
        ]
    );
}

#[test]
fn names_that_are_not_there() {
    let text = "resource \"aws_instance\" \"a\" {\n  ami = var.ami\n  subnet_id = aws_subnet.gone.id\n  tags = local.tags\n  user_data = data.template_file.gone.rendered\n  key_name = module.keys.name\n  count = var.ami == \"\" ? 0 : 1\n  provider = aws.west\n  lifecycle {\n    ignore_changes = [tags, ami.id]\n  }\n}\nresource \"aws_subnet\" \"here\" {\n  for_each = toset([\"a\"])\n  cidr_block = each.value.cidr\n  tags = { Name = \"${terraform.workspace}-${path.module}\" }\n}\noutput \"x\" {\n  value = [for i in aws_instance.a : i.private.ip]\n}\n";
    assert_eq!(
        found(text),
        [
            "var.ami is not declared | Used by aws_instance.a",
            "aws_subnet.gone is not declared | Used by aws_instance.a",
            "local.tags is not declared | Used by aws_instance.a",
            "data.template_file.gone is not declared | Used by aws_instance.a",
            "module.keys is not declared | Used by aws_instance.a",
        ]
    );
    // A module not read whole is not said to miss anything.
    assert!(found(
        "resource \"aws_instance\" \"a\" {\n  ami = var.ami\n}\nresource \"broken\" {\n"
    )
    .is_empty());
}

#[test]
fn calls_that_do_not_fit_their_module() {
    let project = project(&[
        (
            "main.tf",
            "module \"a\" {\n  source = \"./a\"\n  count = 1\n  name = \"x\"\n  extra = 1\n}\noutput \"o\" {\n  value = [module.a[0].id, module.a[0].gone]\n}\nmodule \"b\" {\n  source = \"./b\"\n  anything = 1\n}\n",
        ),
        (
            "a/main.tf",
            "variable \"name\" {}\nvariable \"size\" {}\nvariable \"zone\" {\n  default = \"a\"\n}\noutput \"id\" {\n  value = var.name\n}\n",
        ),
        // Not read whole: nothing is said of the call that goes there.
        ("b/main.tf", "variable \"x\" {}\nresource \"a\" {\n"),
    ]);
    let said: Vec<String> = project
        .findings
        .iter()
        .map(|f| format!("{} | {}", f.title, f.detail))
        .collect();
    assert_eq!(
        said,
        [
            "module.a has no output gone | Used by output.o",
            "module.a sets extra | a takes nothing called that",
            "module.a does not set size | a needs it",
        ]
    );
    assert!(project.findings.iter().all(|f| f.what != What::Open));
}

/// A rule written into a module call, as the modules of clusters and
/// security groups take them, is open as much as one in a resource.
#[test]
fn rules_handed_to_a_module() {
    let eks = r#"
module "eks" {
  source = "terraform-aws-modules/eks/aws"

  node_security_group_additional_rules = {
    ingress_game_udp = {
      description      = "Game server ports"
      protocol         = "udp"
      from_port        = 7000
      to_port          = 8000
      type             = "ingress"
      cidr_blocks      = ["0.0.0.0/0"]
      ipv6_cidr_blocks = ["::/0"]
    },
    ingress_webhook = {
      protocol                      = "tcp"
      from_port                     = 8081
      to_port                       = 8081
      type                          = "ingress"
      source_cluster_security_group = true
    }
    egress_all = {
      protocol    = "-1"
      from_port   = 0
      to_port     = 0
      type        = "egress"
      cidr_blocks = ["0.0.0.0/0"]
    }
  }
}
"#;
    assert_eq!(
        found(eks),
        ["module.eks sets a rule open to anyone | Ports 7000–8000"]
    );
    // By the argument's name, where a rule has no `type`; what goes out
    // is no way in.
    let group = r#"
module "ssh" {
  source = "terraform-aws-modules/security-group/aws"

  ingress_with_cidr_blocks = [
    { from_port = 22, to_port = 22, protocol = "tcp", cidr_blocks = "0.0.0.0/0" },
    { from_port = 443, to_port = 443, protocol = "tcp", cidr_blocks = "10.0.0.0/8" },
  ]
  egress_with_cidr_blocks = [
    { from_port = 0, to_port = 0, protocol = "-1", cidr_blocks = "0.0.0.0/0" },
  ]
}
"#;
    assert_eq!(
        found(group),
        ["module.ssh sets a rule open to anyone | Port 22, SSH"]
    );
    // An address that is worked out as Terraform runs is not judged.
    let quiet = r#"
module "web" {
  source = "terraform-aws-modules/security-group/aws"

  ingress_with_cidr_blocks = [
    { from_port = 22, to_port = 22, protocol = "tcp", cidr_blocks = var.office },
  ]
}
variable "office" {}
"#;
    assert_eq!(found(quiet), [] as [&str; 0]);
}
