terraform {
  required_version = ">= 1.11.0"

  required_providers {
    aws = {
      source  = "hashicorp/aws"
      version = "~> 6.40"
    }
    random = {
      source  = "hashicorp/random"
      version = "~> 3.8"
    }
    github = {
      source  = "integrations/github"
      version = "~> 6.0"
    }
  }
}

provider "aws" {
  region              = local.region
  allowed_account_ids = [var.account_id]

  default_tags {
    tags = { Project = "wonderwilds", Environment = var.name }
  }
}

provider "aws" {
  alias               = "edge"
  region              = "us-east-1"
  allowed_account_ids = [var.account_id]
}

provider "github" {
  owner = var.github_owner
}

locals {
  region               = "ap-southeast-2"
  parallel_site        = var.parallel_domain_name != null
  site_hostname        = coalesce(var.parallel_domain_name, var.domain_name)
  site_url             = "https://${local.site_hostname}"
  database_name        = "wonderwilds"
  runtime_user         = "ww_demo_runtime"
  deletion_worker_user = "ww_deletion_worker"
  api_port             = 3001
  workos_enabled       = var.workos_client_id != null && (var.workos_api_key_ssm_parameter_name != null || var.workos_api_key_secret_arn != null)
  log_retention_days   = 14
}
