variable "account_id" {
  description = "The target AWS account ID. Provider checks prevent applying to a different account."
  type        = string
  validation {
    condition     = can(regex("^[0-9]{12}$", var.account_id))
    error_message = "Set account_id to the 12-digit target AWS account ID."
  }
}

variable "name" {
  description = "Prefix for AWS resources in this environment."
  type        = string
  default     = "wonderwilds"
  validation {
    condition     = can(regex("^[a-z][a-z0-9-]{1,20}[a-z0-9]$", var.name))
    error_message = "Use 3–22 lowercase letters, numbers and hyphens, beginning with a letter."
  }
}

variable "domain_name" {
  description = "Dedicated subdomain delegated to the Route 53 zone created by this stack."
  type        = string
  default     = "wonderwilds.tallstreet.com"
}

variable "parallel_domain_name" {
  description = "A separately delegated hostname for resuming a partial apply without taking the live CloudFront alias."
  type        = string
  default     = null

  validation {
    condition     = var.parallel_domain_name == null || var.parallel_domain_name != var.domain_name
    error_message = "The parallel hostname must differ from domain_name."
  }
}

variable "ecr_repository_name" {
  description = "Name of the API image repository managed by this stack."
  type        = string
  default     = "wonderwilds-api"
}

variable "staging_ipv4_cidrs" {
  description = "Optional public IPv4 allowlist for CloudFront. An empty set allows viewers from any IP."
  type        = set(string)
  default     = []

  validation {
    condition = alltrue([
      for cidr in var.staging_ipv4_cidrs : can(cidrnetmask(cidr)) && !endswith(cidr, "/0")
    ])
    error_message = "If configured, use specific IPv4 CIDRs. A /0 is not allowed."
  }
}

variable "guest_signup_rate_limit" {
  description = "Maximum POST /api/v1/auth/anonymous requests per viewer IP in any 5-minute window before CloudFront WAF returns HTTP 429."
  type        = number
  default     = 30

  validation {
    condition     = var.guest_signup_rate_limit >= 10 && var.guest_signup_rate_limit <= 2000000000
    error_message = "guest_signup_rate_limit must be between 10 and 2,000,000,000 (AWS WAF rate-based rule bounds)."
  }
}

variable "ec2_instance_type" {
  description = "ARM64 EC2 instance type for the API, migration runner, and daily deletion worker."
  type        = string
  default     = "t4g.micro"
}

variable "api_image_tag" {
  description = "Optional ECR tag for the API image. Leave null for initial provisioning, then use the release script."
  type        = string
  default     = null
}

variable "deletion_worker_image_tag" {
  description = "Optional ECR tag for the daily deletion-outbox worker image. Leave null for initial provisioning, then use the release script."
  type        = string
  default     = null
}

variable "github_owner" {
  type    = string
  default = "tallstreet"
}

variable "github_repository" {
  type    = string
  default = "wonderwilds"
}

variable "github_oidc_provider_arn" {
  description = "Use an existing GitHub OIDC provider if this AWS account already has one."
  type        = string
  default     = null
}

variable "github_oidc_subject" {
  description = "Exact GitHub token subject for main when the repository uses immutable OIDC claims."
  type        = string
  default     = null
}

variable "configure_github_variables" {
  description = "Publish non-secret AWS outputs as GitHub repository variables. Requires GitHub provider credentials."
  type        = bool
  default     = false
}

variable "workos_client_id" {
  description = "Optional WorkOS client ID. Provide together with either workos_api_key_ssm_parameter_name or workos_api_key_secret_arn."
  type        = string
  default     = null
}

variable "workos_api_key_ssm_parameter_name" {
  description = "Optional Sydney SSM Parameter Store SecureString name containing the WorkOS API key (no monthly fee)."
  type        = string
  default     = null
}

variable "workos_api_key_secret_arn" {
  description = "Optional ARN of a Sydney Secrets Manager secret containing the WorkOS API key."
  type        = string
  default     = null

  validation {
    condition = var.workos_client_id == null ? (
      var.workos_api_key_ssm_parameter_name == null && var.workos_api_key_secret_arn == null
      ) : (
      (var.workos_api_key_ssm_parameter_name != null) != (var.workos_api_key_secret_arn != null)
    )
    error_message = "Set workos_client_id with exactly one of workos_api_key_ssm_parameter_name or workos_api_key_secret_arn, or leave all unset."
  }
}

variable "workos_api_key_secret_json_key" {
  description = "Optional JSON field containing the WorkOS API key. Leave unset for a plain-text secret."
  type        = string
  default     = null

  validation {
    condition = var.workos_api_key_secret_json_key == null ? true : (
      var.workos_api_key_secret_arn != null && can(regex("^[^:]+$", var.workos_api_key_secret_json_key))
    )
    error_message = "Specify a WorkOS secret ARN and a nonempty JSON field name without a colon."
  }
}

variable "aurora_cluster_identifier" {
  description = "Optional Aurora cluster identifier when the environment name belongs to an existing database."
  type        = string
  default     = null

  validation {
    condition = var.aurora_cluster_identifier == null ? true : (
      can(regex("^[a-z]([a-z0-9-]{0,61}[a-z0-9])?$", var.aurora_cluster_identifier)) &&
      !strcontains(var.aurora_cluster_identifier, "--")
    )
    error_message = "Use 1–63 lowercase letters, numbers, and hyphens, starting with a letter, with no trailing or consecutive hyphens."
  }
}

variable "aurora_backup_retention_days" {
  description = "Days of Aurora automated backups. Use 1 when the AWS account rejects longer retention."
  type        = number
  default     = 7

  validation {
    condition     = var.aurora_backup_retention_days >= 1 && var.aurora_backup_retention_days <= 35 && floor(var.aurora_backup_retention_days) == var.aurora_backup_retention_days
    error_message = "Set an integer backup retention period from 1 to 35 days."
  }
}

variable "aurora_engine_version" {
  description = "Aurora PostgreSQL 17 engine version offered for Serverless v2 in Sydney."
  type        = string
  default     = "17.11"

  validation {
    condition     = startswith(var.aurora_engine_version, "17.")
    error_message = "Select an Aurora PostgreSQL 17 minor version."
  }
}

variable "aurora_auto_pause_seconds" {
  description = "Idle seconds before Aurora Serverless v2 auto-pauses to 0 ACU (300 to 86400)."
  type        = number
  default     = 300

  validation {
    condition     = var.aurora_auto_pause_seconds >= 300 && var.aurora_auto_pause_seconds <= 86400 && floor(var.aurora_auto_pause_seconds) == var.aurora_auto_pause_seconds
    error_message = "Set an integer auto-pause timeout between 300 and 86400 seconds."
  }
}

variable "aurora_express_bootstrap" {
  description = "Prepare private database subnets in every AZ for the Free plan Aurora Express bootstrap."
  type        = bool
  default     = false
}

variable "aurora_express_writer_identifier" {
  description = "Writer instance ID generated by Aurora Express. Set by the bootstrap script after discovery."
  type        = string
  default     = null
}
