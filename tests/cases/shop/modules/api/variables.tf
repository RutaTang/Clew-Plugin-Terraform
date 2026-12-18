variable "name" {
  type = string
}

variable "vpc_id" {
  type = string
}

variable "subnet_ids" {
  type = list(string)
}

variable "orders_arn" {
  type = string
}

variable "uploads" {
  type = string
}

variable "database" {
  type = string
}

variable "log_days" {
  type    = number
  default = 30
}

variable "stage" {
  type = string
}
