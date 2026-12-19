output "app_name" {
  description = "Heroku application name."
  value       = heroku_app.main.name
}

output "app_id" {
  description = "Heroku application UUID."
  value       = heroku_app.main.uuid
}

output "heroku_web_url" {
  description = "Default Heroku HTTPS URL for the application."
  value       = heroku_app.main.web_url
}

output "origin" {
  description = "Configured WONDERWILDS_ORIGIN URL."
  value       = local.origin
}

output "custom_domain_cname_target" {
  description = "DNS CNAME/ALIAS target to configure for custom_domain (null if no custom_domain is set)."
  value       = length(heroku_domain.custom) > 0 ? heroku_domain.custom[0].cname : null
}

output "postgres_addon_id" {
  description = "Heroku Postgres add-on ID."
  value       = heroku_addon.postgres.id
}

output "postgres_plan" {
  description = "Heroku Postgres add-on plan."
  value       = heroku_addon.postgres.plan
}

output "workos_redirect_uri" {
  description = "Redirect URI to register in WorkOS AuthKit when WorkOS is enabled."
  value       = local.workos_enabled ? "${local.origin}/api/v1/auth/callback" : null
}
