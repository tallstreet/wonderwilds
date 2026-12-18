resource "aws_s3_bucket" "exports" {
  bucket = "${var.name}-exports-${var.account_id}-${local.region}"
}

resource "aws_s3_bucket_public_access_block" "exports" {
  bucket                  = aws_s3_bucket.exports.id
  block_public_acls       = true
  block_public_policy     = true
  ignore_public_acls      = true
  restrict_public_buckets = true
}

resource "aws_s3_bucket_ownership_controls" "exports" {
  bucket = aws_s3_bucket.exports.id
  rule {
    object_ownership = "BucketOwnerEnforced"
  }
}

resource "aws_s3_bucket_server_side_encryption_configuration" "exports" {
  bucket = aws_s3_bucket.exports.id
  rule {
    apply_server_side_encryption_by_default {
      sse_algorithm = "AES256"
    }
  }
}

# Versioning is intentionally left disabled so DeleteObject permanently removes
# exported profile files rather than retaining noncurrent versions.
resource "aws_s3_bucket_policy" "exports" {
  bucket = aws_s3_bucket.exports.id
  policy = jsonencode({
    Version = "2012-10-17"
    Statement = [{
      Sid       = "DenyInsecureTransport"
      Effect    = "Deny"
      Principal = "*"
      Action    = "s3:*"
      Resource = [
        aws_s3_bucket.exports.arn,
        "${aws_s3_bucket.exports.arn}/*",
      ]
      Condition = {
        Bool = { "aws:SecureTransport" = "false" }
      }
    }]
  })
}

resource "aws_ecr_repository" "deletion_worker" {
  name                 = "${var.name}-deletion-worker"
  image_tag_mutability = "MUTABLE"

  image_scanning_configuration {
    scan_on_push = true
  }
}

resource "aws_cloudwatch_log_group" "deletion_worker" {
  name              = "/ecs/${var.name}/deletion-worker"
  retention_in_days = 30
}

resource "aws_iam_role" "deletion_worker_execution" {
  name = "${var.name}-deletion-worker-execution"
  assume_role_policy = jsonencode({
    Version = "2012-10-17"
    Statement = [{
      Effect    = "Allow"
      Principal = { Service = "ecs-tasks.amazonaws.com" }
      Action    = "sts:AssumeRole"
      Condition = { StringEquals = { "aws:SourceAccount" = var.account_id } }
    }]
  })
}

resource "aws_iam_role_policy" "deletion_worker_execution" {
  role = aws_iam_role.deletion_worker_execution.name
  policy = jsonencode({
    Version = "2012-10-17"
    Statement = [
      {
        Effect   = "Allow"
        Action   = "ecr:GetAuthorizationToken"
        Resource = "*"
      },
      {
        Effect   = "Allow"
        Action   = ["ecr:BatchCheckLayerAvailability", "ecr:BatchGetImage", "ecr:GetDownloadUrlForLayer"]
        Resource = aws_ecr_repository.deletion_worker.arn
      },
      {
        Effect   = "Allow"
        Action   = ["logs:CreateLogStream", "logs:PutLogEvents"]
        Resource = "${aws_cloudwatch_log_group.deletion_worker.arn}:*"
      },
    ]
  })
}

resource "aws_iam_role" "deletion_worker" {
  name = "${var.name}-deletion-worker"
  assume_role_policy = jsonencode({
    Version = "2012-10-17"
    Statement = [{
      Effect    = "Allow"
      Principal = { Service = "ecs-tasks.amazonaws.com" }
      Action    = "sts:AssumeRole"
      Condition = { StringEquals = { "aws:SourceAccount" = var.account_id } }
    }]
  })
}

resource "aws_iam_role_policy" "deletion_worker" {
  role = aws_iam_role.deletion_worker.name
  policy = jsonencode({
    Version = "2012-10-17"
    Statement = [
      {
        Effect   = "Allow"
        Action   = "secretsmanager:GetSecretValue"
        Resource = aws_secretsmanager_secret.deletion_worker.arn
      },
      {
        Effect   = "Allow"
        Action   = "s3:DeleteObject"
        Resource = "${aws_s3_bucket.exports.arn}/*"
      },
    ]
  })
}

resource "aws_ecs_task_definition" "deletion_worker" {
  count                    = var.deletion_worker_image_tag == null ? 0 : 1
  family                   = "${var.name}-deletion-worker"
  network_mode             = "awsvpc"
  requires_compatibilities = ["FARGATE"]
  cpu                      = 256
  memory                   = 512
  execution_role_arn       = aws_iam_role.deletion_worker_execution.arn
  task_role_arn            = aws_iam_role.deletion_worker.arn

  runtime_platform {
    operating_system_family = "LINUX"
    cpu_architecture        = "X86_64"
  }

  container_definitions = jsonencode([{
    name      = "deletion-worker"
    image     = "${aws_ecr_repository.deletion_worker.repository_url}:${var.deletion_worker_image_tag}"
    essential = true
    logConfiguration = {
      logDriver = "awslogs"
      options = {
        awslogs-group         = aws_cloudwatch_log_group.deletion_worker.name
        awslogs-region        = local.region
        awslogs-stream-prefix = "deletion-worker"
      }
    }
    environment = [
      { name = "AWS_REGION", value = local.region },
      { name = "DELETION_DB_SECRET_ARN", value = aws_secretsmanager_secret.deletion_worker.arn },
      { name = "EXPORTS_BUCKET", value = aws_s3_bucket.exports.id },
      { name = "PGSSLROOTCERT", value = "/etc/ssl/certs/rds-global-bundle.pem" },
      { name = "BATCH_SIZE", value = "100" },
      { name = "TIME_BUDGET_SECONDS", value = "120" },
    ]
  }])

  depends_on = [
    aws_cloudwatch_log_group.deletion_worker,
    aws_iam_role_policy.deletion_worker_execution,
    aws_iam_role_policy.deletion_worker,
    aws_secretsmanager_secret_version.deletion_worker,
    aws_vpc_endpoint.s3,
    aws_route.ecs_egress,
  ]
}

resource "aws_iam_role" "deletion_scheduler" {
  name = "${var.name}-deletion-scheduler"
  assume_role_policy = jsonencode({
    Version = "2012-10-17"
    Statement = [{
      Effect    = "Allow"
      Principal = { Service = "scheduler.amazonaws.com" }
      Action    = "sts:AssumeRole"
      Condition = { StringEquals = { "aws:SourceAccount" = var.account_id } }
    }]
  })
}

resource "aws_iam_role_policy" "deletion_scheduler" {
  count = var.deletion_worker_image_tag == null ? 0 : 1
  role  = aws_iam_role.deletion_scheduler.name
  policy = jsonencode({
    Version = "2012-10-17"
    Statement = [
      {
        Effect   = "Allow"
        Action   = "ecs:RunTask"
        Resource = aws_ecs_task_definition.deletion_worker[0].arn
        Condition = {
          ArnEquals = {
            "ecs:cluster" = aws_ecs_cluster.main.arn
          }
        }
      },
      {
        Effect = "Allow"
        Action = "iam:PassRole"
        Resource = [
          aws_iam_role.deletion_worker_execution.arn,
          aws_iam_role.deletion_worker.arn,
        ]
        Condition = {
          StringEquals = {
            "iam:PassedToService" = "ecs-tasks.amazonaws.com"
          }
        }
      },
    ]
  })
}

resource "aws_scheduler_schedule" "deletion_outbox" {
  count               = var.deletion_worker_image_tag == null ? 0 : 1
  name                = "${var.name}-deletion-outbox"
  schedule_expression = "rate(15 minutes)"

  flexible_time_window {
    mode = "OFF"
  }

  target {
    arn      = aws_ecs_cluster.main.arn
    role_arn = aws_iam_role.deletion_scheduler.arn

    ecs_parameters {
      task_definition_arn = aws_ecs_task_definition.deletion_worker[0].arn
      launch_type         = "FARGATE"
      task_count          = 1

      network_configuration {
        subnets          = local.ecs_subnets
        security_groups  = [aws_security_group.tier["deletion_worker"].id]
        assign_public_ip = true
      }
    }

    retry_policy {
      maximum_retry_attempts = 0
    }
  }

  lifecycle {
    prevent_destroy = true
  }

  depends_on = [aws_iam_role_policy.deletion_scheduler]
}
