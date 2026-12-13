locals {
  aurora_cluster_identifier = coalesce(var.aurora_cluster_identifier, var.name)
  aurora_master_username    = var.aurora_express_bootstrap ? "wwadmin" : "ww_admin"
}

resource "aws_db_subnet_group" "main" {
  name       = var.name
  subnet_ids = local.db_subnets
}

resource "aws_rds_cluster_parameter_group" "main" {
  name   = "${var.name}-postgres17"
  family = "aurora-postgresql17"

  parameter {
    name         = "rds.force_ssl"
    value        = "1"
    apply_method = "pending-reboot"
  }
}

resource "aws_rds_cluster" "main" {
  cluster_identifier              = local.aurora_cluster_identifier
  engine                          = "aurora-postgresql"
  engine_version                  = var.aurora_engine_version
  engine_mode                     = "provisioned"
  database_name                   = var.aurora_express_bootstrap ? null : local.database_name
  master_username                 = local.aurora_master_username
  manage_master_user_password     = true
  db_subnet_group_name            = aws_db_subnet_group.main.name
  db_cluster_parameter_group_name = aws_rds_cluster_parameter_group.main.name
  vpc_security_group_ids          = [aws_security_group.tier["db"].id]
  # Express uses AWS-owned encryption, which RDS reports as sse-rds separately,
  # and enables IAM database authentication by default.
  storage_encrypted                   = var.aurora_express_bootstrap ? null : true
  iam_database_authentication_enabled = var.aurora_express_bootstrap ? true : null
  backup_retention_period             = var.aurora_backup_retention_days
  deletion_protection                 = true
  final_snapshot_identifier           = "${local.aurora_cluster_identifier}-final"
  tags                                = var.aurora_express_bootstrap ? { WonderwildsBootstrap = "express" } : null

  serverlessv2_scaling_configuration {
    min_capacity = 0.5
    max_capacity = 4
  }

  lifecycle {
    prevent_destroy = true

    precondition {
      condition     = !var.aurora_express_bootstrap || var.aurora_express_writer_identifier != null
      error_message = "Bootstrap Aurora Express with infra/aws/bootstrap-aurora-express.sh before the full apply."
    }
  }
}

resource "aws_rds_cluster_instance" "writer" {
  identifier           = coalesce(var.aurora_express_writer_identifier, "${local.aurora_cluster_identifier}-writer")
  cluster_identifier   = aws_rds_cluster.main.id
  engine               = aws_rds_cluster.main.engine
  instance_class       = "db.serverless"
  db_subnet_group_name = aws_db_subnet_group.main.name
  publicly_accessible  = false
}

resource "aws_secretsmanager_secret" "runtime" {
  name = "${var.name}/database-runtime"
}

ephemeral "random_password" "runtime" {
  length  = 40
  special = false
}

resource "aws_secretsmanager_secret_version" "runtime" {
  secret_id = aws_secretsmanager_secret.runtime.id
  secret_string_wo = jsonencode({
    engine   = "postgres"
    host     = aws_rds_cluster.main.endpoint
    port     = 5432
    dbname   = local.database_name
    username = local.runtime_user
    password = ephemeral.random_password.runtime.result
  })
  secret_string_wo_version = 1
}

resource "aws_secretsmanager_secret" "deletion_worker" {
  name = "${var.name}/database-deletion-worker"
}

ephemeral "random_password" "deletion_worker" {
  length  = 40
  special = false
}

resource "aws_secretsmanager_secret_version" "deletion_worker" {
  secret_id = aws_secretsmanager_secret.deletion_worker.id
  secret_string_wo = jsonencode({
    engine   = "postgres"
    host     = aws_rds_cluster.main.endpoint
    port     = 5432
    dbname   = local.database_name
    username = local.deletion_worker_user
    password = ephemeral.random_password.deletion_worker.result
  })
  secret_string_wo_version = 1
}
