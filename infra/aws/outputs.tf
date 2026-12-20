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
    account_id                    = var.account_id
    region                        = local.region
    registry_repository           = aws_ecr_repository.api.repository_url
    migration_repository          = aws_ecr_repository.migration.repository_url
    deletion_worker_repository    = aws_ecr_repository.deletion_worker.repository_url
    ec2_instance_id               = aws_instance.api.id
    ecs_cluster                   = aws_ecs_cluster.main.name
    migration_task_definition     = aws_ecs_task_definition.migration.family
    migration_subnets             = local.app_subnets
    migration_security_group      = aws_security_group.tier["app"].id
    api_log_group                 = aws_cloudwatch_log_group.tasks["api"].name
    migration_log_group           = aws_cloudwatch_log_group.tasks["migration"].name
    deletion_worker_log_group     = aws_cloudwatch_log_group.deletion_worker.name
    runtime_ssm_parameter         = aws_ssm_parameter.runtime.name
    deletion_worker_ssm_parameter = aws_ssm_parameter.deletion_worker.name
    bucket                        = aws_s3_bucket.frontend.id
    exports_bucket                = aws_s3_bucket.exports.id
    distribution_id               = aws_cloudfront_distribution.site.id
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
