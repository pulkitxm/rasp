# The store
terraform {
  required_version = ">= 1.5"
  required_providers {
    aws = { source = "hashicorp/aws", version = "~> 5.0" }
  }
}

variable "names" {
  type        = map(object({ size = number, tags = optional(list(string), []) }))
  description = "The names" // by key
  default     = {}
}

locals {
  first = { for name, value in var.names : name => upper(value.tags[0]) if value.size > 1 }
  all   = [for v in values(var.names) : v.size]
  text  = <<-EOT
    many
      lines ${join(",", local.all)}
    %{ if length(local.all) > 0 ~}
    some
    %{ endif ~}
  EOT
}

resource "aws_instance" "web" {
  for_each = var.names
  ami = "ami-${each.key}"
  size = each.value.size >= 2 ? "large" : "small" /* by size */
  count = -1 + 2 * 3 % 4

  tags = merge(local.first, {
    Name = "web"
    "other-name" = null
  })

  dynamic "disk" {
    for_each = toset(each.value.tags)
    content {
      name = disk.value
      ids  = aws_disk.all[*].id
    }
  }

  lifecycle { create_before_destroy = true }
}

output "id" { value = aws_instance.web["a"].id }
