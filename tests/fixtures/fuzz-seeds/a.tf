terraform {
  required_version = ">= 1.5" # why
  required_providers { aws = { source = "hashicorp/aws", version = "~> 5.0" } }
}
/* block */
variable "names" {
  type = list(object({ name = string, size = optional(number, 3) }))
  default = [{name="a",size=1}, { name = "b" }]
  validation {
    condition = alltrue([for n in var.names : length(n.name) > 0 && n.size != 2])
    error_message = "bad ${var.names[0].name}"
  }
}
locals {
  a = var.x ? "yes" : "no" // tail
  long_name = { for k, v in var.map : k => upper(v)... if v != null }
  heredoc = <<-EOT
    hello ${var.name}
      %{ for x in var.list ~}
      ${x}
      %{ endfor ~}
  EOT
  raw = <<EOF
text
EOF
  splat = aws_instance.web[*].id
  math = (1 + 2) * -3 % 4 >= 5 || !true
  text = "a\n\"b\" $${literal} %%{literal}"
}
resource "aws_instance" "web" {
  count=2
  ami           = data.aws_ami.x.id
  tags = {
    Name = "x"
    "quoted key" = 1
    (var.key) = true
  }

  dynamic "ebs_block_device" {
    for_each = var.disks
    content { size = ebs_block_device.value["size"] }
  }
  lifecycle { ignore_changes = [ami, tags] }
}
output "o" { value = merge(local.a, { b = 1 },) }
