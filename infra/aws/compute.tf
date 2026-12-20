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

resource "aws_ecs_cluster" "main" {
  name = var.name
}

# Migrations run as a one-off Fargate task so the Aurora master secret is never
# readable from the long-running EC2 instance or its containers.
resource "aws_ecs_task_definition" "migration" {
  family                   = "${var.name}-migration"
  network_mode             = "awsvpc"
  requires_compatibilities = ["FARGATE"]
  cpu                      = 256
  memory                   = 512
  execution_role_arn       = aws_iam_role.migration_execution.arn

  runtime_platform {
    operating_system_family = "LINUX"
    cpu_architecture        = "ARM64"
  }

  container_definitions = jsonencode([{
    name      = "migration"
    image     = "${aws_ecr_repository.migration.repository_url}:bootstrap"
    essential = true
    logConfiguration = {
      logDriver = "awslogs"
      options = {
        awslogs-group         = aws_cloudwatch_log_group.tasks["migration"].name
        awslogs-region        = local.region
        awslogs-stream-prefix = "migration"
      }
    }
    environment = [
      { name = "DB_NAME", value = local.database_name },
      { name = "DB_HOST", value = aws_rds_cluster.main.endpoint },
      { name = "DB_CREATE_IF_MISSING", value = tostring(var.aurora_express_bootstrap) },
    ]
    secrets = [
      { name = "DB_MASTER", valueFrom = aws_rds_cluster.main.master_user_secret[0].secret_arn },
      { name = "DB_RUNTIME", valueFrom = aws_ssm_parameter.runtime.arn },
      { name = "DB_DELETION_WORKER", valueFrom = aws_ssm_parameter.deletion_worker.arn },
    ]
  }])

  depends_on = [aws_iam_role_policy.migration_execution]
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
    http_put_response_hop_limit = 1
  }

  root_block_device {
    volume_type = "gp3"
    volume_size = 20
    encrypted   = true
  }

  # Gzipped to stay well under the 16 KB EC2 user data limit; cloud-init and
  # release.sh both decompress it.
  user_data_base64 = base64gzip(templatefile("${path.module}/ec2-userdata.sh.tftpl", {
    region                    = local.region
    api_port                  = local.api_port
    site_url                  = local.site_url
    db_host                   = aws_rds_cluster.main.endpoint
    db_name                   = local.database_name
    db_create_if_missing      = tostring(var.aurora_express_bootstrap)
    api_repo                  = aws_ecr_repository.api.repository_url
    deletion_worker_repo      = aws_ecr_repository.deletion_worker.repository_url
    api_log_group             = aws_cloudwatch_log_group.tasks["api"].name
    deletion_worker_log_group = aws_cloudwatch_log_group.deletion_worker.name
    runtime_ssm_param         = aws_ssm_parameter.runtime.name
    deletion_worker_ssm_param = aws_ssm_parameter.deletion_worker.name
    api_role_arn              = aws_iam_role.api_container.arn
    deletion_worker_role_arn  = aws_iam_role.deletion_worker_container.arn
    credential_endpoint_py    = file("${path.module}/credential_endpoint.py")
    presence_sns_topic_arn    = aws_sns_topic.presence.arn
    exports_bucket            = aws_s3_bucket.exports.id
    workos_client_id          = var.workos_client_id != null ? var.workos_client_id : ""
    workos_ssm_param          = var.workos_api_key_ssm_parameter_name != null ? var.workos_api_key_ssm_parameter_name : ""
    workos_secret_arn         = var.workos_api_key_secret_arn != null ? var.workos_api_key_secret_arn : ""
    workos_secret_json_key    = var.workos_api_key_secret_json_key != null ? var.workos_api_key_secret_json_key : ""
  }))

  tags = {
    Name = "${var.name}-api"
  }

  lifecycle {
    ignore_changes = [ami]
  }

  depends_on = [
    aws_iam_role_policy.ec2,
    aws_iam_role_policy_attachment.ec2_ssm,
    aws_iam_role_policy.api_container,
    aws_iam_role_policy.deletion_worker_container,
    aws_ssm_parameter.runtime,
    aws_ssm_parameter.deletion_worker,
    aws_vpc_endpoint.s3,
    aws_route.app_egress,
  ]
}
