resource "aws_ecr_repository" "api" {
  name                 = var.ecr_repository_name
  image_tag_mutability = "MUTABLE"

  image_scanning_configuration {
    scan_on_push = true
  }
}

resource "aws_ecr_repository" "migration" {
  name = "${var.name}-migration"

  image_scanning_configuration {
    scan_on_push = true
  }
}

resource "aws_cloudwatch_log_group" "tasks" {
  for_each          = toset(["api", "migration"])
  name              = "/ecs/${var.name}/${each.key}"
  retention_in_days = 30
}

resource "aws_ecs_cluster" "main" {
  name = var.name
}

resource "aws_lb" "api" {
  name               = "${var.name}-alb"
  internal           = true
  load_balancer_type = "application"
  subnets            = local.alb_subnets
  security_groups    = [aws_security_group.tier["alb"].id]
}

resource "aws_lb_target_group" "api" {
  name        = "${var.name}-api"
  vpc_id      = aws_vpc.main.id
  target_type = "ip"
  port        = local.api_port
  protocol    = "HTTP"

  health_check {
    path    = "/healthz"
    matcher = "200"
  }
}

resource "aws_lb_listener" "api" {
  load_balancer_arn = aws_lb.api.arn
  port              = 443
  protocol          = "HTTPS"
  certificate_arn   = local.parallel_site ? aws_acm_certificate_validation.parallel_origin[0].certificate_arn : aws_acm_certificate_validation.origin.certificate_arn
  ssl_policy        = "ELBSecurityPolicy-TLS13-1-2-2021-06"

  default_action {
    type             = "forward"
    target_group_arn = aws_lb_target_group.api.arn
  }
}

locals {
  task_logs = {
    for name, group in aws_cloudwatch_log_group.tasks : name => {
      logDriver = "awslogs"
      options = {
        awslogs-group         = group.name
        awslogs-region        = local.region
        awslogs-stream-prefix = name
      }
    }
  }
}

resource "aws_ecs_task_definition" "migration" {
  family                   = "${var.name}-migration"
  network_mode             = "awsvpc"
  requires_compatibilities = ["FARGATE"]
  cpu                      = 256
  memory                   = 512
  execution_role_arn       = aws_iam_role.execution["migration"].arn

  runtime_platform {
    operating_system_family = "LINUX"
    cpu_architecture        = "X86_64"
  }

  container_definitions = jsonencode([{
    name             = "migration"
    image            = "${aws_ecr_repository.migration.repository_url}:bootstrap"
    essential        = true
    logConfiguration = local.task_logs.migration
    environment = [
      { name = "DB_NAME", value = local.database_name },
      { name = "DB_HOST", value = aws_rds_cluster.main.endpoint },
      { name = "DB_CREATE_IF_MISSING", value = tostring(var.aurora_express_bootstrap) },
    ]
    secrets = [
      { name = "DB_MASTER", valueFrom = aws_rds_cluster.main.master_user_secret[0].secret_arn },
      { name = "DB_RUNTIME", valueFrom = aws_secretsmanager_secret.runtime.arn },
      { name = "DB_DELETION_WORKER", valueFrom = aws_secretsmanager_secret.deletion_worker.arn },
    ]
  }])

  depends_on = [
    aws_iam_role_policy.execution,
    aws_secretsmanager_secret_version.runtime,
    aws_secretsmanager_secret_version.deletion_worker,
  ]
}

resource "aws_ecs_task_definition" "api" {
  count                    = var.api_image_tag == null ? 0 : 1
  family                   = "${var.name}-api"
  network_mode             = "awsvpc"
  requires_compatibilities = ["FARGATE"]
  cpu                      = 512
  memory                   = 1024
  execution_role_arn       = aws_iam_role.execution["api"].arn
  task_role_arn            = aws_iam_role.task_api.arn

  runtime_platform {
    operating_system_family = "LINUX"
    cpu_architecture        = "X86_64"
  }

  container_definitions = jsonencode([{
    name             = "api"
    image            = "${aws_ecr_repository.api.repository_url}:${var.api_image_tag}"
    essential        = true
    portMappings     = [{ containerPort = local.api_port, protocol = "tcp" }]
    logConfiguration = local.task_logs.api
    environment = concat([
      { name = "WONDERWILDS_BIND_ADDR", value = "0.0.0.0" },
      { name = "WONDERWILDS_PORT", value = tostring(local.api_port) },
      { name = "WONDERWILDS_ORIGIN", value = local.site_url },
      { name = "WONDERWILDS_PG_CA_CERT", value = "/etc/ssl/certs/rds-global-bundle.pem" },
      { name = "AWS_REGION", value = local.region },
      { name = "WONDERWILDS_PRESENCE_SNS_TOPIC_ARN", value = aws_sns_topic.presence.arn },
      ], local.workos_enabled ? [
      { name = "WORKOS_CLIENT_ID", value = var.workos_client_id },
    ] : [])
    secrets = concat([
      { name = "WONDERWILDS_DATABASE_SECRET", valueFrom = aws_secretsmanager_secret.runtime.arn },
      ], local.workos_enabled ? [
      {
        name = "WORKOS_API_KEY"
        valueFrom = var.workos_api_key_secret_json_key == null ? var.workos_api_key_secret_arn : (
          "${var.workos_api_key_secret_arn}:${var.workos_api_key_secret_json_key}::"
        )
      },
    ] : [])
  }])
}

resource "aws_ecs_service" "api" {
  count                             = var.api_image_tag == null ? 0 : 1
  name                              = "${var.name}-api"
  cluster                           = aws_ecs_cluster.main.arn
  task_definition                   = aws_ecs_task_definition.api[0].arn
  launch_type                       = "FARGATE"
  desired_count                     = 1
  health_check_grace_period_seconds = 30
  wait_for_steady_state             = true

  deployment_circuit_breaker {
    enable   = true
    rollback = true
  }

  network_configuration {
    subnets          = local.ecs_subnets
    security_groups  = [aws_security_group.tier["ecs"].id]
    assign_public_ip = false
  }

  load_balancer {
    target_group_arn = aws_lb_target_group.api.arn
    container_name   = "api"
    container_port   = local.api_port
  }

  lifecycle {
    prevent_destroy = true
  }

  depends_on = [
    aws_lb_listener.api,
    aws_iam_role_policy.execution,
    aws_iam_role_policy.task_api,
    aws_secretsmanager_secret_version.runtime,
    aws_vpc_endpoint.interface,
    aws_vpc_endpoint.s3,
    aws_route.workos,
  ]
}
