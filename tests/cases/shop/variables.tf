variable "project" {
  description = "What everything is named after."
  type        = string
  default     = "shop"
}

variable "environment" {
  description = "prod, staging or dev."
  type        = string
}

variable "region" {
  type    = string
  default = "eu-west-1"
}

variable "cidr_block" {
  type    = string
  default = "10.20.0.0/16"
}

variable "zones" {
  type    = list(string)
  default = ["eu-west-1a", "eu-west-1b"]
}

variable "domain" {
  type = string
}

variable "db_password" {
  type      = string
  sensitive = true
}

variable "office_cidr" {
  description = "No longer used."
  type        = string
  default     = "203.0.113.0/24"
}
