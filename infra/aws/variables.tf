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

variable "staging_ipv4_cidrs" {
  description = "Public IPv4 CIDRs permitted to access CloudFront. Use /32 for individual tester IPs."
  type        = set(string)
  validation {
    condition = length(var.staging_ipv4_cidrs) > 0 && alltrue([
      for cidr in var.staging_ipv4_cidrs : can(cidrnetmask(cidr)) && !endswith(cidr, "/0")
    ])
    error_message = "Set at least one specific IPv4 CIDR. A /0 is not allowed."
  }
}

variable "api_image_tag" {
  description = "Existing ECR tag to run. Leave null for initial provisioning, then use the release script."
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
  description = "Optional WorkOS client ID. Provide together with the WorkOS API key secret ARN."
  type        = string
  default     = null
}

variable "workos_api_key_secret_arn" {
  description = "Optional ARN of a Sydney Secrets Manager secret containing the plain WorkOS API key."
  type        = string
  default     = null

  validation {
    condition     = (var.workos_client_id == null) == (var.workos_api_key_secret_arn == null)
    error_message = "Set both WorkOS inputs or leave both unset."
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
