variable "app_name" {
  description = "Globally unique Heroku application name (lowercase letters, digits, hyphens)."
  type        = string

  validation {
    condition     = can(regex("^[a-z][a-z0-9-]{1,28}[a-z0-9]$", var.app_name))
    error_message = "app_name must be 3-30 characters, lowercase alphanumeric and hyphens, starting with a letter."
  }
}

variable "region" {
  description = "Heroku Common Runtime region (us or eu)."
  type        = string
  default     = "us"

  validation {
    condition     = contains(["us", "eu"], var.region)
    error_message = "region must be either 'us' or 'eu'."
  }
}

variable "postgres_plan" {
  description = "Heroku Postgres add-on plan (e.g. heroku-postgresql:essential-0, essential-1, standard-0)."
  type        = string
  default     = "heroku-postgresql:essential-0"

  validation {
    condition     = startswith(var.postgres_plan, "heroku-postgresql:")
    error_message = "postgres_plan must start with 'heroku-postgresql:'."
  }
}

variable "manage_formation" {
  description = "Set to true after the first container release (`bash infra/heroku/release.sh`) so Terraform manages dyno size and quantity."
  type        = bool
  default     = false
}

variable "dyno_size" {
  description = "Heroku web dyno size (eco, basic, standard-1x, standard-2x, performance-m, performance-l)."
  type        = string
  default     = "basic"

  validation {
    condition     = contains(["eco", "basic", "standard-1x", "standard-2x", "performance-m", "performance-l"], var.dyno_size)
    error_message = "Unsupported Heroku dyno size."
  }
}

variable "dyno_quantity" {
  description = "Number of web dynos to run when manage_formation is true."
  type        = number
  default     = 1

  validation {
    condition     = var.dyno_quantity >= 1 && var.dyno_quantity <= 10 && floor(var.dyno_quantity) == var.dyno_quantity
    error_message = "dyno_quantity must be an integer between 1 and 10."
  }
}

variable "custom_domain" {
  description = "Optional custom hostname (e.g. wonderwilds.tallstreet.com). When null, uses https://<app_name>.herokuapp.com."
  type        = string
  default     = null

  validation {
    condition     = var.custom_domain == null || can(regex("^[a-z0-9][a-z0-9.-]*\\.[a-z]{2,}$", var.custom_domain))
    error_message = "custom_domain must be a lowercase DNS hostname without scheme or path."
  }
}

variable "acm_enabled" {
  description = "Enable Heroku Automated Certificate Management (free Let's Encrypt TLS for custom domains; requires basic dyno or higher)."
  type        = bool
  default     = true
}

variable "pg_ca_cert_path" {
  description = "Optional CA bundle path for PostgreSQL TLS verification (WONDERWILDS_PG_CA_CERT). Defaults to the AWS RDS bundle shipped in the Heroku image; set null to use Mozilla WebPKI roots."
  type        = string
  default     = "/etc/ssl/certs/rds-global-bundle.pem"
}

variable "workos_client_id" {
  description = "Optional WorkOS AuthKit client ID. Must be set together with workos_api_key to enable WorkOS sign-in and anonymous account upgrades."
  type        = string
  default     = null

  validation {
    condition     = var.workos_client_id == null || length(trimspace(var.workos_client_id)) > 0
    error_message = "workos_client_id must be null or a non-empty string."
  }
}

variable "workos_api_key" {
  description = "Optional WorkOS API key (stored in Heroku sensitive_vars). Must be set together with workos_client_id."
  type        = string
  default     = null
  sensitive   = true

  validation {
    condition     = var.workos_api_key == null || length(trimspace(var.workos_api_key)) > 0
    error_message = "workos_api_key must be null or a non-empty string."
  }
}

variable "workos_provider" {
  description = "WorkOS AuthKit provider parameter."
  type        = string
  default     = "authkit"
}

variable "workos_api_base" {
  description = "WorkOS API base URL."
  type        = string
  default     = "https://api.workos.com"

  validation {
    condition     = startswith(var.workos_api_base, "https://")
    error_message = "workos_api_base must start with https://."
  }
}

variable "extra_config_vars" {
  description = "Optional additional non-sensitive Heroku config vars."
  type        = map(string)
  default     = {}
}

variable "extra_sensitive_config_vars" {
  description = "Optional additional sensitive Heroku config vars."
  type        = map(string)
  default     = {}
  sensitive   = true
}
