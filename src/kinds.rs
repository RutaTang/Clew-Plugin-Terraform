//! What a resource's type says of it: what part of a system it is, what it
//! is called in words, and whose it is.

/// What part of a system a resource is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    Compute,
    Function,
    Storage,
    Database,
    Network,
    Identity,
    Security,
    Messaging,
    Monitoring,
    Other,
}

impl Part {
    pub const ALL: [Part; 10] = [
        Part::Network,
        Part::Compute,
        Part::Function,
        Part::Storage,
        Part::Database,
        Part::Messaging,
        Part::Identity,
        Part::Security,
        Part::Monitoring,
        Part::Other,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Part::Compute => "Compute",
            Part::Function => "Functions",
            Part::Storage => "Storage",
            Part::Database => "Databases",
            Part::Network => "Network",
            Part::Identity => "Identity",
            Part::Security => "Security",
            Part::Messaging => "Messaging",
            Part::Monitoring => "Monitoring",
            Part::Other => "Other",
        }
    }

    /// The icon its things wear, one of those Clew draws.
    pub fn icon(self) -> &'static str {
        match self {
            Part::Compute => "server",
            Part::Function => "function",
            Part::Storage => "bucket",
            Part::Database => "database",
            Part::Network => "globe",
            Part::Identity => "users",
            Part::Security => "shield",
            Part::Messaging => "bell",
            Part::Monitoring => "chart",
            Part::Other => "cloud",
        }
    }
}

/// The words of a type that tell its part, the first that is in it: each
/// stands in the type whole, between its `_`s.
const SIGNS: &[(Part, &[&str])] = &[
    (
        Part::Identity,
        &[
            "iam",
            "ram",
            "service_account",
            "role_assignment",
            "role_definition",
            "user_assigned_identity",
            "cognito",
            "organizations",
            "identitystore",
            "ssoadmin",
            "azuread",
            "resource_manager",
        ],
    ),
    (
        Part::Security,
        &[
            "security_group",
            "network_security",
            "network_acl",
            "firewall",
            "kms",
            "secretsmanager",
            "secret_manager",
            "secret",
            "key_vault",
            "key_pair",
            "acm",
            "acmpca",
            "certificate",
            "waf",
            "wafv2",
            "wafregional",
            "shield",
            "guardduty",
            "securityhub",
            "inspector",
            "macie",
            "tls",
            "cas",
            "bastionhost",
        ],
    ),
    (
        Part::Function,
        &[
            "lambda",
            "fc",
            "fcv2",
            "fcv3",
            "cloudfunctions",
            "cloudfunctions2",
            "function_app",
            "sfn",
            "workflows",
            "fnf",
        ],
    ),
    (
        Part::Storage,
        &[
            "s3",
            "s3control",
            "oss",
            "storage",
            "efs",
            "ebs",
            "fsx",
            "glacier",
            "nas",
            "disk",
            "volume",
            "ecr",
            "ecrpublic",
            "cr",
            "registry",
            "backup",
            "filestore",
            "snapshot",
        ],
    ),
    (
        Part::Database,
        &[
            "db",
            "rds",
            "dynamodb",
            "elasticache",
            "redshift",
            "docdb",
            "neptune",
            "opensearch",
            "elasticsearch",
            "memorydb",
            "timestreamwrite",
            "keyspaces",
            "kvstore",
            "polardb",
            "mongodb",
            "ots",
            "hbase",
            "gpdb",
            "clickhouse",
            "sql",
            "mssql",
            "mysql",
            "postgresql",
            "mariadb",
            "cosmosdb",
            "redis",
            "memcache",
            "spanner",
            "bigtable",
            "bigquery",
            "firestore",
            "datastore",
            "athena",
            "database",
        ],
    ),
    (
        Part::Messaging,
        &[
            "sqs",
            "sns",
            "ses",
            "sesv2",
            "kinesis",
            "msk",
            "mq",
            "cloudwatch_event",
            "eventbridge",
            "event_bridge",
            "scheduler",
            "pipes",
            "mns",
            "message_service",
            "alikafka",
            "ons",
            "rocketmq",
            "amqp",
            "pubsub",
            "servicebus",
            "eventhub",
            "eventgrid",
            "cloud_scheduler",
            "cloud_tasks",
        ],
    ),
    (
        Part::Monitoring,
        &[
            "cloudwatch",
            "cloudtrail",
            "xray",
            "log",
            "logs",
            "logging",
            "sls",
            "cms",
            "arms",
            "actiontrail",
            "monitoring",
            "monitor",
            "application_insights",
            "log_analytics",
            "budgets",
            "config",
            "datadog",
            "grafana",
            "newrelic",
            "pagerduty",
        ],
    ),
    (
        Part::Network,
        &[
            "vpc",
            "subnet",
            "subnetwork",
            "vswitch",
            "route",
            "route53",
            "route53domains",
            "nat",
            "snat",
            "forward",
            "internet_gateway",
            "egress_only_internet_gateway",
            "eip",
            "lb",
            "alb",
            "nlb",
            "slb",
            "elb",
            "cloudfront",
            "cdn",
            "dcdn",
            "api_gateway",
            "apigatewayv2",
            "appsync",
            "dns",
            "alidns",
            "pvtz",
            "network",
            "network_interface",
            "vpn",
            "ec2_transit_gateway",
            "transit_gateway",
            "cen",
            "globalaccelerator",
            "ga",
            "dx",
            "express_connect",
            "public_ip",
            "virtual_network",
            "address",
            "global_address",
            "router",
            "forwarding_rule",
            "global_forwarding_rule",
            "url_map",
            "backend_service",
            "target_http_proxy",
            "target_https_proxy",
            "customer_gateway",
            "appmesh",
            "service_discovery",
            "front_door",
            "application_gateway",
            "private_endpoint",
            "private_dns",
            "cloudflare",
        ],
    ),
    (
        Part::Compute,
        &[
            "instance",
            "ami",
            "ec2",
            "ecs",
            "eks",
            "autoscaling",
            "launch_template",
            "launch_configuration",
            "batch",
            "emr",
            "sagemaker",
            "lightsail",
            "apprunner",
            "elastic_beanstalk",
            "ess",
            "cs",
            "eci",
            "sae",
            "container",
            "kubernetes",
            "helm",
            "virtual_machine",
            "virtual_machine_scale_set",
            "cloud_run",
            "cloud_run_v2",
            "app_service",
            "service_plan",
            "linux_web_app",
            "windows_web_app",
            "app_engine",
            "docker",
            "droplet",
        ],
    ),
];

/// What part of a system a resource of type `of` is.
pub fn part(of: &str) -> Part {
    let words: Vec<&str> = of.split('_').collect();
    let has = |sign: &str| {
        let sign: Vec<&str> = sign.split('_').collect();
        words.windows(sign.len()).any(|run| run == sign.as_slice())
    };
    let found = SIGNS.iter().find(|(_, signs)| signs.iter().any(|s| has(s)));
    found.map_or(Part::Other, |(part, _)| *part)
}

/// The words written in capitals whole.
const SHORT: &[&str] = &[
    "acl", "acm", "alb", "ami", "api", "arn", "aws", "cdn", "cen", "cidr", "cpu", "cors", "db",
    "dns", "ebs", "ec2", "ecr", "ecs", "efs", "eip", "eks", "elb", "emr", "eni", "fc", "gpu",
    "http", "https", "iam", "id", "io", "ip", "kms", "lb", "mfa", "mq", "nas", "nat", "nlb",
    "oidc", "oss", "ots", "ram", "rds", "s3", "saml", "ses", "sfn", "sg", "slb", "sls", "sms",
    "sns", "sql", "sqs", "ssh", "ssl", "ssm", "sso", "tls", "ttl", "url", "vm", "vpc", "vpn",
    "waf", "wafv2", "acmpca", "cs", "ess", "ga", "msk", "mns", "nfs",
];

/// The providers whose types say what they are without the provider's
/// name. Of any other the name is said: `random_id` is a "Random ID".
const CLOUDS: &[&str] = &[
    "aws",
    "awscc",
    "alicloud",
    "google",
    "azurerm",
    "azuread",
    "azapi",
    "tencentcloud",
    "huaweicloud",
    "oci",
    "digitalocean",
    "openstack",
    "ibm",
    "volcengine",
    "baiducloud",
];

/// A type in words: `aws_s3_bucket_policy` is "S3 Bucket Policy".
pub fn words(of: &str) -> String {
    match of.split_once('_') {
        Some((by, rest)) if CLOUDS.contains(&by) => in_words(rest),
        Some((by, rest)) if !by.is_empty() => format!("{} {}", provider(by), in_words(rest)),
        _ => in_words(of),
    }
}

/// So many of what `words` names: "6 Route Tables".
pub fn several(words: &str, count: usize) -> String {
    let last = words.rsplit(' ').next().unwrap_or(words);
    let lower = last.to_lowercase();
    let ends = |end: &str| lower.ends_with(end);
    let after_vowel = |end: usize| {
        let before = lower[..lower.len() - end].chars().next_back();
        before.is_some_and(|c| "aeiou".contains(c))
    };
    let many = match () {
        _ if ends("ss") || ends("x") || ends("ch") || ends("sh") => format!("{words}es"),
        // "Options", "Settings", and the short names that end so: "DNS".
        _ if ends("s") => words.to_string(),
        _ if last.ends_with('y') && !after_vowel(1) => {
            format!("{}ies", &words[..words.len() - 1])
        }
        _ => format!("{words}s"),
    };
    format!("{count} {many}")
}

/// A name written with `_` between its words, in words.
pub fn in_words(name: &str) -> String {
    let word = |word: &str| match word {
        word if SHORT.contains(&word) => word.to_uppercase(),
        "dynamodb" => "DynamoDB".into(),
        "cloudwatch" => "CloudWatch".into(),
        "cloudfront" => "CloudFront".into(),
        "cloudtrail" => "CloudTrail".into(),
        "elasticache" => "ElastiCache".into(),
        "apigatewayv2" => "API Gateway V2".into(),
        "secretsmanager" => "Secrets Manager".into(),
        "eventbridge" => "EventBridge".into(),
        "kvstore" => "KVStore".into(),
        "polardb" => "PolarDB".into(),
        "mongodb" => "MongoDB".into(),
        "postgresql" => "PostgreSQL".into(),
        "mysql" => "MySQL".into(),
        "mssql" => "SQL Server".into(),
        "cosmosdb" => "Cosmos DB".into(),
        "bigquery" => "BigQuery".into(),
        "pubsub" => "Pub/Sub".into(),
        "vswitch" => "vSwitch".into(),
        "ipv4" => "IPv4".into(),
        "ipv6" => "IPv6".into(),
        word => {
            let mut letters = word.chars();
            match letters.next() {
                Some(first) => first.to_uppercase().chain(letters).collect(),
                None => String::new(),
            }
        }
    };
    let said: Vec<String> = name
        .split('_')
        .filter(|w| !w.is_empty())
        .map(word)
        .collect();
    said.join(" ")
}

/// Whose a provider is, in words: `alicloud` is "Alibaba Cloud".
pub fn provider(name: &str) -> String {
    let known = match name {
        "aws" | "awscc" => "AWS",
        "alicloud" => "Alibaba Cloud",
        "google" | "google-beta" => "Google Cloud",
        "azurerm" | "azuread" | "azapi" | "azuredevops" => "Azure",
        "tencentcloud" => "Tencent Cloud",
        "huaweicloud" => "Huawei Cloud",
        "oci" => "Oracle Cloud",
        "digitalocean" => "DigitalOcean",
        "kubernetes" => "Kubernetes",
        "helm" => "Helm",
        "cloudflare" => "Cloudflare",
        "github" => "GitHub",
        "gitlab" => "GitLab",
        "datadog" => "Datadog",
        "vault" => "Vault",
        "docker" => "Docker",
        "tls" => "TLS",
        "http" => "HTTP",
        "tfe" => "HCP Terraform",
        _ => "",
    };
    match known {
        "" => in_words(name),
        known => known.to_string(),
    }
}
