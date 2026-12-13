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
  name              = "/aws/lambda/${var.name}-deletion-worker"
  retention_in_days = 30
}

resource "aws_iam_role" "deletion_worker" {
  name = "${var.name}-deletion-worker"
  assume_role_policy = jsonencode({
    Version = "2012-10-17"
    Statement = [{
      Effect    = "Allow"
      Principal = { Service = "lambda.amazonaws.com" }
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
        Effect = "Allow"
        Action = [
          "ec2:CreateNetworkInterface",
          "ec2:DescribeNetworkInterfaces",
          "ec2:DescribeSubnets",
          "ec2:DescribeSecurityGroups",
          "ec2:DescribeVpcs",
          "ec2:DeleteNetworkInterface",
          "ec2:AssignPrivateIpAddresses",
          "ec2:UnassignPrivateIpAddresses",
        ]
        Resource = "*"
      },
      {
        Effect   = "Allow"
        Action   = ["logs:CreateLogStream", "logs:PutLogEvents"]
        Resource = "${aws_cloudwatch_log_group.deletion_worker.arn}:*"
      },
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

resource "aws_lambda_function" "deletion_worker" {
  count         = var.deletion_worker_image_tag == null ? 0 : 1
  function_name = "${var.name}-deletion-worker"
  role          = aws_iam_role.deletion_worker.arn
  package_type  = "Image"
  image_uri     = "${aws_ecr_repository.deletion_worker.repository_url}:${var.deletion_worker_image_tag}"
  architectures = ["x86_64"]
  memory_size   = 256
  timeout       = 120

  vpc_config {
    subnet_ids         = local.ecs_subnets
    security_group_ids = [aws_security_group.tier["deletion_worker"].id]
  }

  logging_config {
    log_format = "Text"
    log_group  = aws_cloudwatch_log_group.deletion_worker.name
  }

  environment {
    variables = {
      DELETION_DB_SECRET_ARN = aws_secretsmanager_secret.deletion_worker.arn
      EXPORTS_BUCKET         = aws_s3_bucket.exports.id
      PGSSLROOTCERT          = "/etc/ssl/certs/rds-global-bundle.pem"
      BATCH_SIZE             = "100"
    }
  }

  lifecycle {
    prevent_destroy = true
  }

  depends_on = [
    aws_cloudwatch_log_group.deletion_worker,
    aws_iam_role_policy.deletion_worker,
    aws_secretsmanager_secret_version.deletion_worker,
    aws_vpc_endpoint.interface,
    aws_vpc_endpoint.s3,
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
    Statement = [{
      Effect   = "Allow"
      Action   = "lambda:InvokeFunction"
      Resource = aws_lambda_function.deletion_worker[0].arn
    }]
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
    arn      = aws_lambda_function.deletion_worker[0].arn
    role_arn = aws_iam_role.deletion_scheduler.arn

    retry_policy {
      maximum_retry_attempts = 0
    }
  }

  lifecycle {
    prevent_destroy = true
  }

  depends_on = [aws_iam_role_policy.deletion_scheduler]
}
