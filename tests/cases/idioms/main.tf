# What modules in use are written like: every form of the language that
# is common, in one file. Made up.
terraform {
  required_version = ">= 1.3"

  required_providers {
    aws = {
      source                = "hashicorp/aws"
      version               = ">= 5.0"
      configuration_aliases = [aws.replica]
    }
  }

  backend "s3" {
    bucket = "example-state"
    key    = "prod/terraform.tfstate"
    region = "us-east-1"
  }
}

provider "aws" {
  alias  = "replica"
  region = "eu-west-1"

  default_tags {
    tags = local.tags
  }

  assume_role {
    role_arn = "arn:aws:iam::${var.account}:role/deploy"
  }
}

data "aws_availability_zones" "available" {
  state = "available"
}

locals {
  azs        = slice(data.aws_availability_zones.available.names, 0, 3)
  create_vpc = var.create_vpc && !var.skip
  tags = merge(
    var.tags,
    { "Name" = var.name, "kubernetes.io/role/elb" = 1 },
  )
  nat_ips = var.reuse_nat_ips ? var.nat_ip_ids : try(aws_eip.nat[*].id, [])
  public  = { for k, v in var.subnets : k => v if v.public }
  upper   = [for s in var.azs : upper(s)]
  /* A template, with what it repeats. */
  motd = <<-EOT
    Welcome to ${var.name}.
    %{ for zone in local.azs ~}
    - ${zone}
    %{ endfor ~}
    A dollar: $${not_a_name} and 100%%.
  EOT
  policy = jsonencode({
    Version = "2012-10-17"
    Statement = [{
      Effect   = "Allow"
      Action   = ["s3:GetObject"]
      Resource = "${aws_s3_bucket.this[0].arn}/*"
    }]
  })
}

resource "aws_vpc" "this" {
  count = local.create_vpc ? 1 : 0

  cidr_block = var.use_ipam_pool ? null : var.cidr
  tags       = merge({ "Name" = var.name }, var.tags)

  lifecycle {
    create_before_destroy = true
    ignore_changes        = [tags["CreatedBy"], cidr_block]

    precondition {
      condition     = var.cidr != ""
      error_message = "The CIDR must be set."
    }
  }
}

resource "aws_eip" "nat" {
  count  = var.reuse_nat_ips ? 0 : length(local.azs)
  domain = "vpc"
}

resource "aws_subnet" "public" {
  for_each = local.public

  vpc_id            = aws_vpc.this[0].id
  cidr_block        = each.value.cidr
  availability_zone = length(regexall("^[a-z]{2}-", element(var.azs, 0))) > 0 ? element(var.azs, 0) : null
  tags              = { Name = format("%s-%s", var.name, each.key) }

  depends_on = [aws_vpc.this]
}

resource "aws_security_group" "this" {
  name_prefix = "${var.name}-"
  vpc_id      = one(aws_vpc.this[*].id)

  dynamic "ingress" {
    for_each = var.ingress_rules
    iterator = rule

    content {
      from_port   = rule.value.from
      to_port     = rule.value["to"]
      protocol    = "tcp"
      cidr_blocks = rule.value.cidrs
    }
  }

  timeouts {
    create = "10m"
  }
}

resource "aws_s3_bucket" "this" {
  count    = 1
  provider = aws.replica
  bucket   = "${var.name}-${terraform.workspace}-${path.module}"
}

resource "aws_s3_bucket_policy" "this" {
  bucket = aws_s3_bucket.this[0].id
  policy = local.policy
}

module "eks" {
  source  = "terraform-aws-modules/eks/aws"
  version = "~> 20.0"

  providers = {
    aws = aws.replica
  }

  cluster_name = "${var.name}-eks"
  subnet_ids   = [for s in aws_subnet.public : s.id]
  vpc_id       = aws_vpc.this[0].id

  eks_managed_node_groups = {
    default = { instance_types = ["m5.large"], min_size = 1 }
  }
}

moved {
  from = aws_subnet.old
  to   = aws_subnet.public
}

import {
  to = aws_vpc.this[0]
  id = "vpc-0123456789abcdef0"
}

removed {
  from = aws_instance.gone

  lifecycle {
    destroy = false
  }
}

check "health" {
  data "http" "this" {
    url = "https://example.com"
  }

  assert {
    condition     = data.http.this.status_code == 200
    error_message = "The site is down."
  }
}

output "subnet_ids" {
  description = "The public subnets, by their keys."
  value       = { for k, s in aws_subnet.public : k => s.id }
}

output "motd" {
  value = local.motd
}

variable "account" { type = string }
variable "name" { type = string }
variable "cidr" { default = "10.0.0.0/16" }
variable "create_vpc" { default = true }
variable "skip" { default = false }
variable "use_ipam_pool" { default = false }
variable "reuse_nat_ips" { default = false }
variable "nat_ip_ids" { default = [] }
variable "azs" { default = ["us-east-1a"] }
variable "tags" {
  type    = map(string)
  default = {}
}
variable "subnets" {
  type = map(object({
    cidr   = string
    public = optional(bool, false)
  }))
  default = {}
}
variable "ingress_rules" {
  type    = list(object({ from = number, to = number, cidrs = list(string) }))
  default = []

  validation {
    condition     = alltrue([for r in var.ingress_rules : r.from <= r.to])
    error_message = "A rule's first port must not be above its last."
  }

  nullable = false
}
