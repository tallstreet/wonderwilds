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
  region          = "ap-southeast-2"
  site_url        = "https://${var.domain_name}"
  database_name   = "wonderwilds"
  runtime_user    = "ww_demo_runtime"
  api_port        = 3001
  repository_name = "wonderwilds-api"
  workos_enabled  = var.workos_api_key_secret_arn != null && var.workos_client_id != null
}
