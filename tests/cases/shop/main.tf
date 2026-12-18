terraform {
  required_version = ">= 1.6"

  required_providers {
    aws = {
      source  = "hashicorp/aws"
      version = "~> 5.40"
    }
    random = {
      source  = "hashicorp/random"
      version = "~> 3.6"
    }
  }

  backend "s3" {
    bucket         = "shop-terraform-state"
    key            = "prod/terraform.tfstate"
    region         = "eu-west-1"
    dynamodb_table = "shop-terraform-locks"
  }
}

provider "aws" {
  region = var.region

  default_tags {
    tags = local.tags
  }
}

provider "aws" {
  alias  = "us"
  region = "us-east-1"
}

locals {
  name = "${var.project}-${var.environment}"

  tags = {
    Project     = var.project
    Environment = var.environment
  }
}

module "network" {
  source = "./modules/network"

  name       = local.name
  cidr_block = var.cidr_block
  zones      = var.zones
}

module "api" {
  source = "./modules/api"

  name        = local.name
  subnet_ids  = module.network.private_subnet_ids
  vpc_id      = module.network.vpc_id
  orders_arn  = aws_dynamodb_table.orders.arn
  uploads     = aws_s3_bucket.uploads.bucket
  database    = aws_db_instance.main.address
  log_days    = 14
  stage_name  = var.environment
}

module "cdn" {
  source  = "terraform-aws-modules/cloudfront/aws"
  version = "3.4.0"

  aliases = [var.domain]
  origin = {
    uploads = {
      domain_name = aws_s3_bucket.uploads.bucket_regional_domain_name
    }
  }
}
