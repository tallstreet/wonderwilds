output "dns_name_servers" {
  value = local.parallel_site ? aws_route53_zone.parallel[0].name_servers : aws_route53_zone.site.name_servers
}

output "site_url" {
  value = local.site_url
}

output "presence_sns_topic_arn" {
  value = aws_sns_topic.presence.arn
}

output "exports_bucket" {
  value = aws_s3_bucket.exports.id
}

output "github_actions_variables" {
  value = local.github_variables
}

output "release" {
  value = {
    account_id                      = var.account_id
    region                          = local.region
    registry_repository             = aws_ecr_repository.api.repository_url
    migration_repository            = aws_ecr_repository.migration.repository_url
    deletion_worker_repository      = aws_ecr_repository.deletion_worker.repository_url
    api_task_definition             = try(aws_ecs_task_definition.api[0].arn, null)
    api_service                     = try(aws_ecs_service.api[0].name, null)
    deletion_worker_task_definition = try(aws_ecs_task_definition.deletion_worker[0].arn, null)
    deletion_worker_log_group       = aws_cloudwatch_log_group.deletion_worker.name
    ecs_cluster                     = aws_ecs_cluster.main.name
    migration_task                  = aws_ecs_task_definition.migration.arn
    migration_subnets               = local.ecs_subnets
    migration_sg                    = aws_security_group.tier["migration"].id
    migration_log_group             = aws_cloudwatch_log_group.tasks["migration"].name
    target_group                    = aws_lb_target_group.api.arn
    bucket                          = aws_s3_bucket.frontend.id
    exports_bucket                  = aws_s3_bucket.exports.id
    distribution_id                 = aws_cloudfront_distribution.site.id
  }
}

output "aurora_bootstrap" {
  value = {
    account_id      = var.account_id
    region          = local.region
    enabled         = var.aurora_express_bootstrap
    cluster_id      = local.aurora_cluster_identifier
    master_user     = local.aurora_master_username
    subnet_group    = aws_db_subnet_group.main.name
    parameter_group = aws_rds_cluster_parameter_group.main.name
    security_group  = aws_security_group.tier["db"].id
  }
}
