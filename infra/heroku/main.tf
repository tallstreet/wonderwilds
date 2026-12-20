locals {
  origin = var.custom_domain != null ? "https://${var.custom_domain}" : "https://${heroku_app.main.name}.herokuapp.com"

  workos_enabled = var.workos_client_id != null && var.workos_api_key != null

  base_config_vars = merge(
    {
      WONDERWILDS_ORIGIN              = local.origin
      WONDERWILDS_TRUST_FORWARDED_FOR = "1"
    },
    var.pg_ca_cert_path != null ? {
      WONDERWILDS_PG_CA_CERT = var.pg_ca_cert_path
    } : {},
    local.workos_enabled ? {
      WORKOS_CLIENT_ID    = var.workos_client_id
      WORKOS_REDIRECT_URI = "${local.origin}/api/v1/auth/callback"
      WORKOS_PROVIDER     = var.workos_provider
      WORKOS_API_BASE     = var.workos_api_base
    } : {},
    var.extra_config_vars,
  )

  sensitive_config_vars = merge(
    local.workos_enabled ? {
      WORKOS_API_KEY = var.workos_api_key
    } : {},
    var.extra_sensitive_config_vars,
  )
}

resource "heroku_app" "main" {
  name   = var.app_name
  region = var.region
  stack  = "container"
  acm    = var.custom_domain != null ? var.acm_enabled : false

  lifecycle {
    precondition {
      condition     = (var.workos_client_id == null) == (var.workos_api_key == null)
      error_message = "Set both workos_client_id and workos_api_key together, or leave both null."
    }
  }
}

resource "heroku_addon" "postgres" {
  app_id = heroku_app.main.id
  plan   = var.postgres_plan
}

resource "heroku_domain" "custom" {
  count    = var.custom_domain != null ? 1 : 0
  app_id   = heroku_app.main.id
  hostname = var.custom_domain
}

resource "heroku_app_config_association" "main" {
  app_id         = heroku_app.main.id
  vars           = local.base_config_vars
  sensitive_vars = local.sensitive_config_vars

  depends_on = [heroku_addon.postgres]
}

resource "heroku_formation" "web" {
  count    = var.manage_formation ? 1 : 0
  app_id   = heroku_app.main.id
  type     = "web"
  size     = var.dyno_size
  quantity = var.dyno_quantity

  depends_on = [heroku_app_config_association.main]
}
