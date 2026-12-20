locals {
  ec2_ssm_parameters = concat(
    [aws_ssm_parameter.runtime.arn],
    var.workos_api_key_ssm_parameter_name != null ? [
      "arn:aws:ssm:${local.region}:${var.account_id}:parameter/${trimprefix(var.workos_api_key_ssm_parameter_name, "/")}"
    ] : []
  )
  ec2_secretsmanager_arns = var.workos_api_key_secret_arn != null ? [var.workos_api_key_secret_arn] : []
  ec2_ssm_kms_statement = {
    Effect   = "Allow"
    Action   = "kms:Decrypt"
    Resource = "*"
    Condition = {
      StringEquals = {
        "kms:ViaService" = "ssm.${local.region}.amazonaws.com"
      }
    }
  }
}

resource "aws_iam_role" "ec2" {
  name = "${var.name}-ec2"
  assume_role_policy = jsonencode({
    Version = "2012-10-17"
    Statement = [{
      Effect    = "Allow"
      Principal = { Service = "ec2.amazonaws.com" }
      Action    = "sts:AssumeRole"
    }]
  })
}

resource "aws_iam_role_policy_attachment" "ec2_ssm" {
  role       = aws_iam_role.ec2.name
  policy_arn = "arn:aws:iam::aws:policy/AmazonSSMManagedInstanceCore"
}

# The host only pulls images, ships logs and reads the API's runtime secrets.
# Containers cannot reach IMDS (hop limit 1); they receive narrow
# assumed-role credentials from the host credential endpoint instead.
resource "aws_iam_role_policy" "ec2" {
  role = aws_iam_role.ec2.name
  policy = jsonencode({
    Version = "2012-10-17"
    Statement = concat([
      {
        Effect   = "Allow"
        Action   = "ecr:GetAuthorizationToken"
        Resource = "*"
      },
      {
        Effect = "Allow"
        Action = [
          "ecr:BatchCheckLayerAvailability",
          "ecr:BatchGetImage",
          "ecr:GetDownloadUrlForLayer",
        ]
        Resource = [
          aws_ecr_repository.api.arn,
          aws_ecr_repository.deletion_worker.arn,
        ]
      },
      {
        Effect = "Allow"
        Action = ["logs:CreateLogStream", "logs:PutLogEvents"]
        Resource = [
          "${aws_cloudwatch_log_group.tasks["api"].arn}:*",
          "${aws_cloudwatch_log_group.deletion_worker.arn}:*",
        ]
      },
      {
        Effect   = "Allow"
        Action   = "ssm:GetParameter"
        Resource = local.ec2_ssm_parameters
      },
      local.ec2_ssm_kms_statement,
      {
        Effect = "Allow"
        Action = "sts:AssumeRole"
        Resource = [
          aws_iam_role.api_container.arn,
          aws_iam_role.deletion_worker_container.arn,
        ]
      },
      # AmazonSSMManagedInstanceCore allows ssm:GetParameter on every parameter.
      {
        Effect   = "Deny"
        Action   = ["ssm:GetParameter", "ssm:GetParameters"]
        Resource = aws_ssm_parameter.deletion_worker.arn
      },
      {
        Effect   = "Deny"
        Action   = "secretsmanager:GetSecretValue"
        Resource = aws_rds_cluster.main.master_user_secret[0].secret_arn
      },
      ], length(local.ec2_secretsmanager_arns) > 0 ? [
      {
        Effect   = "Allow"
        Action   = "secretsmanager:GetSecretValue"
        Resource = local.ec2_secretsmanager_arns
      },
    ] : [])
  })
}

locals {
  ec2_role_trust_policy = jsonencode({
    Version = "2012-10-17"
    Statement = [{
      Effect    = "Allow"
      Principal = { AWS = aws_iam_role.ec2.arn }
      Action    = "sts:AssumeRole"
    }]
  })
}

resource "aws_iam_role" "api_container" {
  name               = "${var.name}-api-container"
  assume_role_policy = local.ec2_role_trust_policy
}

resource "aws_iam_role_policy" "api_container" {
  role = aws_iam_role.api_container.name
  policy = jsonencode({
    Version = "2012-10-17"
    Statement = [{
      Effect   = "Allow"
      Action   = "sns:Publish"
      Resource = aws_sns_topic.presence.arn
    }]
  })
}

resource "aws_iam_role" "deletion_worker_container" {
  name               = "${var.name}-deletion-worker-container"
  assume_role_policy = local.ec2_role_trust_policy
}

resource "aws_iam_role_policy" "deletion_worker_container" {
  role = aws_iam_role.deletion_worker_container.name
  policy = jsonencode({
    Version = "2012-10-17"
    Statement = [
      {
        Effect   = "Allow"
        Action   = "ssm:GetParameter"
        Resource = aws_ssm_parameter.deletion_worker.arn
      },
      local.ec2_ssm_kms_statement,
      {
        Effect   = "Allow"
        Action   = "s3:DeleteObject"
        Resource = "${aws_s3_bucket.exports.arn}/*"
      },
    ]
  })
}

# Only ECS uses this role to inject migration secrets into the one-off
# Fargate task; neither the EC2 host nor any container can assume it.
resource "aws_iam_role" "migration_execution" {
  name = "${var.name}-migration-execution"
  assume_role_policy = jsonencode({
    Version = "2012-10-17"
    Statement = [{
      Effect    = "Allow"
      Principal = { Service = "ecs-tasks.amazonaws.com" }
      Action    = "sts:AssumeRole"
      Condition = {
        StringEquals = { "aws:SourceAccount" = var.account_id }
      }
    }]
  })
}

resource "aws_iam_role_policy" "migration_execution" {
  role = aws_iam_role.migration_execution.name
  policy = jsonencode({
    Version = "2012-10-17"
    Statement = [
      {
        Effect   = "Allow"
        Action   = "ecr:GetAuthorizationToken"
        Resource = "*"
      },
      {
        Effect = "Allow"
        Action = [
          "ecr:BatchCheckLayerAvailability",
          "ecr:BatchGetImage",
          "ecr:GetDownloadUrlForLayer",
        ]
        Resource = aws_ecr_repository.migration.arn
      },
      {
        Effect   = "Allow"
        Action   = ["logs:CreateLogStream", "logs:PutLogEvents"]
        Resource = "${aws_cloudwatch_log_group.tasks["migration"].arn}:*"
      },
      {
        Effect   = "Allow"
        Action   = "secretsmanager:GetSecretValue"
        Resource = aws_rds_cluster.main.master_user_secret[0].secret_arn
      },
      {
        Effect = "Allow"
        Action = "ssm:GetParameters"
        Resource = [
          aws_ssm_parameter.runtime.arn,
          aws_ssm_parameter.deletion_worker.arn,
        ]
      },
      local.ec2_ssm_kms_statement,
    ]
  })
}

resource "aws_iam_instance_profile" "ec2" {
  name = "${var.name}-ec2"
  role = aws_iam_role.ec2.name
}

resource "aws_iam_openid_connect_provider" "github" {
  count          = var.github_oidc_provider_arn == null ? 1 : 0
  url            = "https://token.actions.githubusercontent.com"
  client_id_list = ["sts.amazonaws.com"]
}

resource "aws_iam_role" "github" {
  name = "${var.name}-github-deploy"
  assume_role_policy = jsonencode({
    Version = "2012-10-17"
    Statement = [{
      Effect = "Allow"
      Principal = {
        Federated = var.github_oidc_provider_arn != null ? var.github_oidc_provider_arn : aws_iam_openid_connect_provider.github[0].arn
      }
      Action = "sts:AssumeRoleWithWebIdentity"
      Condition = {
        StringEquals = {
          "token.actions.githubusercontent.com:aud" = "sts.amazonaws.com"
          "token.actions.githubusercontent.com:sub" = coalesce(var.github_oidc_subject, "repo:${var.github_owner}/${var.github_repository}:ref:refs/heads/main")
        }
      }
    }]
  })
}

resource "aws_iam_role_policy" "github" {
  role = aws_iam_role.github.name
  policy = jsonencode({
    Version = "2012-10-17"
    Statement = [
      {
        Effect   = "Allow"
        Action   = "s3:ListBucket"
        Resource = aws_s3_bucket.frontend.arn
      },
      {
        Effect   = "Allow"
        Action   = ["s3:PutObject", "s3:AbortMultipartUpload"]
        Resource = "${aws_s3_bucket.frontend.arn}/*"
      },
      {
        Effect   = "Allow"
        Action   = "ecr:GetAuthorizationToken"
        Resource = "*"
      },
      {
        Effect = "Allow"
        Action = [
          "ecr:BatchCheckLayerAvailability", "ecr:BatchGetImage", "ecr:CompleteLayerUpload",
          "ecr:InitiateLayerUpload", "ecr:PutImage", "ecr:UploadLayerPart"
        ]
        Resource = aws_ecr_repository.api.arn
      },
      {
        Effect   = "Allow"
        Action   = "cloudfront:CreateInvalidation"
        Resource = aws_cloudfront_distribution.site.arn
      }
    ]
  })
}

locals {
  github_variables = {
    AWS_REGION                 = local.region
    AWS_ROLE_TO_ASSUME         = aws_iam_role.github.arn
    S3_BUCKET                  = aws_s3_bucket.frontend.id
    ECR_REPOSITORY             = aws_ecr_repository.api.name
    CLOUDFRONT_DISTRIBUTION_ID = aws_cloudfront_distribution.site.id
  }
}

resource "github_actions_variable" "deployment" {
  for_each      = var.configure_github_variables ? toset(keys(local.github_variables)) : toset([])
  repository    = var.github_repository
  variable_name = each.key
  value         = local.github_variables[each.key]
}
