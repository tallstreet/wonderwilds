terraform {
  required_version = ">= 1.8.0"

  required_providers {
    heroku = {
      source  = "heroku/heroku"
      version = "~> 5.3"
    }
  }
}

provider "heroku" {
  # Configure authentication via HEROKU_API_KEY and HEROKU_EMAIL environment
  # variables (or `heroku login` netrc credentials). Never commit API keys.
}
