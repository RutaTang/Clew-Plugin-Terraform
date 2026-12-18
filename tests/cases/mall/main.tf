terraform {
  required_providers {
    alicloud = {
      source  = "aliyun/alicloud"
      version = ">= 1.220.0"
    }
  }

  backend "oss" {
    bucket = "mall-terraform-state"
    prefix = "prod"
    region = "cn-hangzhou"
  }
}

provider "alicloud" {
  region = var.region
}

variable "region" {
  type    = string
  default = "cn-hangzhou"
}

variable "name" {
  type    = string
  default = "mall"
}

variable "web_count" {
  type    = number
  default = 2
}

data "alicloud_zones" "available" {
  available_resource_creation = "VSwitch"
}

data "alicloud_images" "ubuntu" {
  name_regex = "^ubuntu_22_04_x64"
  owners     = "system"
}

resource "alicloud_vpc" "main" {
  vpc_name   = var.name
  cidr_block = "172.16.0.0/16"
}

resource "alicloud_vswitch" "web" {
  vpc_id     = alicloud_vpc.main.id
  cidr_block = "172.16.1.0/24"
  zone_id    = data.alicloud_zones.available.zones[0].id
}

resource "alicloud_security_group" "web" {
  security_group_name = "${var.name}-web"
  vpc_id              = alicloud_vpc.main.id
}

resource "alicloud_security_group_rule" "http" {
  type              = "ingress"
  ip_protocol       = "tcp"
  port_range        = "80/80"
  security_group_id = alicloud_security_group.web.id
  cidr_ip           = "0.0.0.0/0"
}

resource "alicloud_security_group_rule" "https" {
  type              = "ingress"
  ip_protocol       = "tcp"
  port_range        = "443/443"
  security_group_id = alicloud_security_group.web.id
  cidr_ip           = "0.0.0.0/0"
}

resource "alicloud_security_group_rule" "ssh" {
  type              = "ingress"
  ip_protocol       = "tcp"
  port_range        = "22/22"
  security_group_id = alicloud_security_group.web.id
  cidr_ip           = "0.0.0.0/0"
}

resource "alicloud_instance" "web" {
  count = var.web_count

  instance_name        = "${var.name}-web-${count.index}"
  image_id             = data.alicloud_images.ubuntu.images[0].id
  instance_type        = "ecs.g7.large"
  vswitch_id           = alicloud_vswitch.web.id
  security_groups      = [alicloud_security_group.web.id]
  system_disk_category = "cloud_essd"
  password             = "Mall@2024!"
  user_data            = file("${path.module}/scripts/bootstrap.sh")
}

resource "alicloud_slb_load_balancer" "web" {
  load_balancer_name = "${var.name}-web"
  address_type       = "internet"
  vswitch_id         = alicloud_vswitch.web.id
}

resource "alicloud_slb_backend_server" "web" {
  load_balancer_id = alicloud_slb_load_balancer.web.id

  dynamic "backend_servers" {
    for_each = alicloud_instance.web
    content {
      server_id = backend_servers.value.id
      weight    = 100
    }
  }
}

resource "alicloud_oss_bucket" "assets" {
  bucket = "${var.name}-assets"
  acl    = "public-read"
}

resource "alicloud_db_instance" "orders" {
  engine           = "MySQL"
  engine_version   = "8.0"
  instance_type    = "rds.mysql.s2.large"
  instance_storage = 100
  vswitch_id       = alicloud_vswitch.web.id
  security_ips     = ["0.0.0.0/0"]
}

resource "alicloud_ram_role" "notify" {
  name     = "${var.name}-notify"
  document = <<-EOF
    {
      "Version": "1",
      "Statement": [
        {
          "Effect": "Allow",
          "Action": "sts:AssumeRole",
          "Principal": { "Service": ["fc.aliyuncs.com"] }
        }
      ]
    }
  EOF
}

resource "alicloud_ram_role_policy_attachment" "notify" {
  role_name   = alicloud_ram_role.notify.name
  policy_name = "AdministratorAccess"
  policy_type = "System"
}

resource "alicloud_fc_service" "mall" {
  name = var.name
  role = alicloud_ram_role.notify.arn
}

resource "alicloud_fc_function" "notify" {
  service  = alicloud_fc_service.mall.name
  name     = "notify"
  runtime  = "python3.10"
  handler  = "notify.main.handler"
  filename = "${path.module}/functions/notify.zip"

  environment_variables = {
    ORDERS_HOST = alicloud_db_instance.orders.connection_string
    QUEUE       = alicloud_mns_queue.orders.name
  }
}

resource "alicloud_mns_queue" "orders" {
  name = "${var.name}-orders"
}

resource "alicloud_log_project" "mall" {
  project_name = var.name
}

output "address" {
  value = alicloud_slb_load_balancer.web.address
}

output "assets" {
  value = alicloud_oss_bucket.assets.extranet_endpoint
}
