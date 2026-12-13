data "aws_availability_zones" "available" {
  state = "available"
}

data "aws_prefix_list" "s3" {
  name = "com.amazonaws.${local.region}.s3"
}

data "aws_ec2_managed_prefix_list" "cloudfront" {
  name = "com.amazonaws.global.cloudfront.origin-facing"
}

locals {
  zones = {
    a = data.aws_availability_zones.available.names[0]
    b = data.aws_availability_zones.available.names[1]
  }
  private_networks = merge({
    alb-a = [local.zones.a, "10.40.0.0/24"]
    alb-b = [local.zones.b, "10.40.1.0/24"]
    ecs-a = [local.zones.a, "10.40.10.0/24"]
    ecs-b = [local.zones.b, "10.40.11.0/24"]
    db-a  = [local.zones.a, "10.40.20.0/24"]
    db-b  = [local.zones.b, "10.40.21.0/24"]
    }, var.aurora_express_bootstrap ? {
    for index, zone in slice(data.aws_availability_zones.available.names, 2, length(data.aws_availability_zones.available.names)) :
    "db-extra-${zone}" => [zone, "10.40.${22 + index}.0/24"]
  } : {})
  alb_subnets = [for key in ["alb-a", "alb-b"] : aws_subnet.private[key].id]
  ecs_subnets = [for key in ["ecs-a", "ecs-b"] : aws_subnet.private[key].id]
  db_subnets  = [for key, subnet in aws_subnet.private : subnet.id if startswith(key, "db-")]
}

resource "aws_vpc" "main" {
  cidr_block           = "10.40.0.0/16"
  enable_dns_support   = true
  enable_dns_hostnames = true
  tags                 = { Name = var.name }
}

resource "aws_internet_gateway" "main" {
  vpc_id = aws_vpc.main.id
}

resource "aws_subnet" "private" {
  for_each                = local.private_networks
  vpc_id                  = aws_vpc.main.id
  availability_zone       = each.value[0]
  cidr_block              = each.value[1]
  map_public_ip_on_launch = false
  tags                    = { Name = "${var.name}-${each.key}" }
}

resource "aws_route_table" "private" {
  for_each = toset(["alb", "ecs-a", "ecs-b", "db"])
  vpc_id   = aws_vpc.main.id
  tags     = { Name = "${var.name}-${each.key}" }
}

resource "aws_route_table_association" "private" {
  for_each       = aws_subnet.private
  subnet_id      = each.value.id
  route_table_id = aws_route_table.private[startswith(each.key, "ecs-") ? each.key : split("-", each.key)[0]].id
}

resource "aws_security_group" "tier" {
  for_each    = toset(["alb", "ecs", "db", "migration", "deletion_worker", "endpoints"])
  name        = "${var.name}-${each.key}"
  description = "Wonderwilds ${each.key} traffic"
  vpc_id      = aws_vpc.main.id
}

resource "aws_vpc_security_group_ingress_rule" "cloudfront" {
  security_group_id = aws_security_group.tier["alb"].id
  prefix_list_id    = data.aws_ec2_managed_prefix_list.cloudfront.id
  ip_protocol       = "tcp"
  from_port         = 443
  to_port           = 443
}

locals {
  private_flows = {
    alb_to_api                   = { source = "alb", target = "ecs", port = local.api_port }
    api_to_db                    = { source = "ecs", target = "db", port = 5432 }
    migrations_to_db             = { source = "migration", target = "db", port = 5432 }
    deletion_worker_to_db        = { source = "deletion_worker", target = "db", port = 5432 }
    api_to_endpoints             = { source = "ecs", target = "endpoints", port = 443 }
    migration_to_endpoints       = { source = "migration", target = "endpoints", port = 443 }
    deletion_worker_to_endpoints = { source = "deletion_worker", target = "endpoints", port = 443 }
  }
}

resource "aws_vpc_security_group_ingress_rule" "private" {
  for_each                     = local.private_flows
  security_group_id            = aws_security_group.tier[each.value.target].id
  referenced_security_group_id = aws_security_group.tier[each.value.source].id
  ip_protocol                  = "tcp"
  from_port                    = each.value.port
  to_port                      = each.value.port
}

resource "aws_vpc_security_group_egress_rule" "private" {
  for_each                     = local.private_flows
  security_group_id            = aws_security_group.tier[each.value.source].id
  referenced_security_group_id = aws_security_group.tier[each.value.target].id
  ip_protocol                  = "tcp"
  from_port                    = each.value.port
  to_port                      = each.value.port
}

resource "aws_vpc_security_group_egress_rule" "s3" {
  for_each          = toset(["ecs", "migration", "deletion_worker"])
  security_group_id = aws_security_group.tier[each.key].id
  prefix_list_id    = data.aws_prefix_list.s3.id
  ip_protocol       = "tcp"
  from_port         = 443
  to_port           = 443
}

resource "aws_vpc_endpoint" "interface" {
  for_each            = toset(["ecr.api", "ecr.dkr", "logs", "secretsmanager", "sns"])
  vpc_id              = aws_vpc.main.id
  service_name        = "com.amazonaws.${local.region}.${each.key}"
  vpc_endpoint_type   = "Interface"
  subnet_ids          = local.ecs_subnets
  private_dns_enabled = true
  security_group_ids  = [aws_security_group.tier["endpoints"].id]
}

resource "aws_vpc_endpoint" "s3" {
  vpc_id            = aws_vpc.main.id
  service_name      = "com.amazonaws.${local.region}.s3"
  vpc_endpoint_type = "Gateway"
  route_table_ids   = [aws_route_table.private["ecs-a"].id, aws_route_table.private["ecs-b"].id]
}

resource "aws_subnet" "nat" {
  for_each          = local.workos_enabled ? local.zones : {}
  vpc_id            = aws_vpc.main.id
  availability_zone = each.value
  cidr_block        = each.key == "a" ? "10.40.30.0/24" : "10.40.31.0/24"
}

resource "aws_route_table" "nat" {
  count  = local.workos_enabled ? 1 : 0
  vpc_id = aws_vpc.main.id
  route {
    cidr_block = "0.0.0.0/0"
    gateway_id = aws_internet_gateway.main.id
  }
}

resource "aws_route_table_association" "nat" {
  for_each       = aws_subnet.nat
  subnet_id      = each.value.id
  route_table_id = aws_route_table.nat[0].id
}

resource "aws_eip" "nat" {
  for_each = aws_subnet.nat
  domain   = "vpc"
}

resource "aws_nat_gateway" "workos" {
  for_each      = aws_subnet.nat
  allocation_id = aws_eip.nat[each.key].id
  subnet_id     = each.value.id
  depends_on    = [aws_route_table_association.nat]
}

resource "aws_route" "workos" {
  for_each               = aws_nat_gateway.workos
  route_table_id         = aws_route_table.private["ecs-${each.key}"].id
  destination_cidr_block = "0.0.0.0/0"
  nat_gateway_id         = each.value.id
}

resource "aws_vpc_security_group_egress_rule" "workos" {
  count             = local.workos_enabled ? 1 : 0
  security_group_id = aws_security_group.tier["ecs"].id
  cidr_ipv4         = "0.0.0.0/0"
  ip_protocol       = "tcp"
  from_port         = 443
  to_port           = 443
}
