use crate::kinds::{part, provider, words, Part};

#[test]
fn a_type_is_said_in_words() {
    for (of, said) in [
        ("aws_s3_bucket_policy", "S3 Bucket Policy"),
        ("aws_db_instance", "DB Instance"),
        ("aws_apigatewayv2_api", "API Gateway V2 API"),
        ("aws_cloudwatch_metric_alarm", "CloudWatch Metric Alarm"),
        ("alicloud_vswitch", "vSwitch"),
        ("alicloud_oss_bucket", "OSS Bucket"),
        ("google_compute_firewall", "Compute Firewall"),
        ("azurerm_storage_account", "Storage Account"),
        // A type of no cloud keeps whose it is: "ID" alone says nothing.
        ("random_id", "Random ID"),
        ("archive_file", "Archive File"),
        ("null_resource", "Null Resource"),
        ("tls_private_key", "TLS Private Key"),
        ("kubernetes_deployment", "Kubernetes Deployment"),
        ("terraform_data", "Terraform Data"),
        ("http", "HTTP"),
    ] {
        assert_eq!(words(of), said, "{of}");
    }
}

#[test]
fn a_provider_is_said_as_whose_it_is() {
    assert_eq!(provider("alicloud"), "Alibaba Cloud");
    assert_eq!(provider("aws"), "AWS");
    assert_eq!(provider("google-beta"), "Google Cloud");
    assert_eq!(provider("random"), "Random");
}

#[test]
fn a_resource_plays_the_part_its_type_says() {
    for (of, plays) in [
        ("aws_s3_bucket", Part::Storage),
        ("aws_backup_vault", Part::Storage),
        ("aws_lambda_function", Part::Function),
        ("alicloud_fc_function", Part::Function),
        ("aws_instance", Part::Compute),
        ("alicloud_instance", Part::Compute),
        ("aws_db_instance", Part::Database),
        ("aws_dynamodb_table", Part::Database),
        ("aws_vpc", Part::Network),
        ("alicloud_vswitch", Part::Network),
        ("aws_iam_role", Part::Identity),
        ("alicloud_ram_role", Part::Identity),
        ("aws_security_group", Part::Security),
        ("aws_kms_key", Part::Security),
        ("aws_sns_topic", Part::Messaging),
        ("alicloud_mns_queue", Part::Messaging),
        ("aws_cloudwatch_metric_alarm", Part::Monitoring),
        ("random_id", Part::Other),
    ] {
        assert!(part(of) == plays, "{of}");
    }
}

#[test]
fn several_of_a_kind() {
    use crate::kinds::several;
    assert_eq!(several("Route Table", 6), "6 Route Tables");
    assert_eq!(several("IAM Policy", 2), "2 IAM Policies");
    assert_eq!(several("NAT Gateway", 3), "3 NAT Gateways");
    assert_eq!(several("Network ACL", 7), "7 Network ACLs");
    assert_eq!(several("VPC Dhcp Options", 2), "2 VPC Dhcp Options");
    assert_eq!(several("Compute Address", 4), "4 Compute Addresses");
    assert_eq!(several("Managed Prefix", 2), "2 Managed Prefixes");
    assert_eq!(several("Subnet", 13), "13 Subnets");
}
