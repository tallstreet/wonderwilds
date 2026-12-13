resource "aws_db_subnet_group" "main" {
  name       = var.name
  subnet_ids = local.db_subnets
}

resource "aws_rds_cluster_parameter_group" "main" {
  name   = "${var.name}-postgres17"
  family = "aurora-postgresql17"

  parameter {
    name  = "rds.force_ssl"
    value = "1"
  }
}

resource "aws_rds_cluster" "main" {
  cluster_identifier              = var.name
  engine                          = "aurora-postgresql"
  engine_version                  = var.aurora_engine_version
  engine_mode                     = "provisioned"
  database_name                   = local.database_name
  master_username                 = "ww_admin"
  manage_master_user_password     = true
  db_subnet_group_name            = aws_db_subnet_group.main.name
  db_cluster_parameter_group_name = aws_rds_cluster_parameter_group.main.name
  vpc_security_group_ids          = [aws_security_group.tier["db"].id]
  storage_encrypted               = true
  backup_retention_period         = 7
  deletion_protection             = true
  final_snapshot_identifier       = "${var.name}-final"

  serverlessv2_scaling_configuration {
    min_capacity = 0.5
    max_capacity = 4
  }

  lifecycle {
    prevent_destroy = true
  }
}

resource "aws_rds_cluster_instance" "writer" {
  identifier           = "${var.name}-writer"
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
