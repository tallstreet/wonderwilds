locals {
  ecr_lifecycle_policy = jsonencode({
    rules = [
      {
        rulePriority = 1
        description  = "Expire untagged images after 1 day"
        selection = {
          tagStatus   = "untagged"
          countType   = "sinceImagePushed"
          countUnit   = "days"
          countNumber = 1
        }
        action = { type = "expire" }
      },
      {
        rulePriority = 2
        description  = "Keep only the 5 most recent images"
        selection = {
          tagStatus   = "any"
          countType   = "imageCountMoreThan"
          countNumber = 5
        }
        action = { type = "expire" }
      },
    ]
  })
}

resource "aws_ecr_repository" "api" {
  name                 = var.ecr_repository_name
  image_tag_mutability = "MUTABLE"

  image_scanning_configuration {
    scan_on_push = true
  }
}

resource "aws_ecr_lifecycle_policy" "api" {
  repository = aws_ecr_repository.api.name
  policy     = local.ecr_lifecycle_policy
}

resource "aws_ecr_repository" "migration" {
  name = "${var.name}-migration"

  image_scanning_configuration {
    scan_on_push = true
  }
}

resource "aws_ecr_lifecycle_policy" "migration" {
  repository = aws_ecr_repository.migration.name
  policy     = local.ecr_lifecycle_policy
}

resource "aws_cloudwatch_log_group" "tasks" {
  for_each          = toset(["api", "migration"])
  name              = "/${var.name}/${each.key}"
  retention_in_days = local.log_retention_days
}

data "aws_ssm_parameter" "al2023_arm64" {
  name = "/aws/service/ami-amazon-linux-latest/al2023-ami-kernel-default-arm64"
}

resource "aws_instance" "api" {
  ami                         = data.aws_ssm_parameter.al2023_arm64.value
  instance_type               = var.ec2_instance_type
  subnet_id                   = local.app_subnets[0]
  vpc_security_group_ids      = [aws_security_group.tier["app"].id]
  associate_public_ip_address = true
  iam_instance_profile        = aws_iam_instance_profile.ec2.name
  user_data_replace_on_change = false

  metadata_options {
    http_endpoint               = "enabled"
    http_tokens                 = "required"
    http_put_response_hop_limit = 2
  }

  root_block_device {
    volume_type = "gp3"
    volume_size = 20
    encrypted   = true
  }

  user_data = templatefile("${path.module}/ec2-userdata.sh.tftpl", {
    region                    = local.region
    api_port                  = local.api_port
    site_url                  = local.site_url
    db_host                   = aws_rds_cluster.main.endpoint
    db_name                   = local.database_name
    db_create_if_missing      = tostring(var.aurora_express_bootstrap)
    api_repo                  = aws_ecr_repository.api.repository_url
    migration_repo            = aws_ecr_repository.migration.repository_url
    deletion_worker_repo      = aws_ecr_repository.deletion_worker.repository_url
    api_log_group             = aws_cloudwatch_log_group.tasks["api"].name
    migration_log_group       = aws_cloudwatch_log_group.tasks["migration"].name
    deletion_worker_log_group = aws_cloudwatch_log_group.deletion_worker.name
    runtime_ssm_param         = aws_ssm_parameter.runtime.name
    deletion_worker_ssm_param = aws_ssm_parameter.deletion_worker.name
    master_secret_arn         = aws_rds_cluster.main.master_user_secret[0].secret_arn
    presence_sns_topic_arn    = aws_sns_topic.presence.arn
    exports_bucket            = aws_s3_bucket.exports.id
    workos_client_id          = var.workos_client_id != null ? var.workos_client_id : ""
    workos_ssm_param          = var.workos_api_key_ssm_parameter_name != null ? var.workos_api_key_ssm_parameter_name : ""
    workos_secret_arn         = var.workos_api_key_secret_arn != null ? var.workos_api_key_secret_arn : ""
    workos_secret_json_key    = var.workos_api_key_secret_json_key != null ? var.workos_api_key_secret_json_key : ""
  })

  tags = {
    Name = "${var.name}-api"
  }

  lifecycle {
    ignore_changes = [ami]
  }

  depends_on = [
    aws_iam_role_policy.ec2,
    aws_iam_role_policy_attachment.ec2_ssm,
    aws_ssm_parameter.runtime,
    aws_ssm_parameter.deletion_worker,
    aws_vpc_endpoint.s3,
    aws_route.app_egress,
  ]
}
