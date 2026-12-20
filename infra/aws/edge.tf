resource "aws_route53_zone" "site" {
  name = var.domain_name
}

resource "aws_acm_certificate" "viewer" {
  provider          = aws.edge
  domain_name       = var.domain_name
  validation_method = "DNS"

  lifecycle {
    create_before_destroy = true
  }
}

resource "aws_route53_record" "certificate" {
  zone_id = aws_route53_zone.site.zone_id
  name    = one(aws_acm_certificate.viewer.domain_validation_options).resource_record_name
  type    = one(aws_acm_certificate.viewer.domain_validation_options).resource_record_type
  records = [one(aws_acm_certificate.viewer.domain_validation_options).resource_record_value]
  ttl     = 60
}

resource "aws_acm_certificate_validation" "viewer" {
  provider                = aws.edge
  certificate_arn         = aws_acm_certificate.viewer.arn
  validation_record_fqdns = [aws_route53_record.certificate.fqdn]
}

resource "aws_route53_zone" "parallel" {
  count = local.parallel_site ? 1 : 0
  name  = var.parallel_domain_name
}

resource "aws_acm_certificate" "parallel_viewer" {
  count             = local.parallel_site ? 1 : 0
  provider          = aws.edge
  domain_name       = var.parallel_domain_name
  validation_method = "DNS"

  lifecycle {
    create_before_destroy = true
  }
}

resource "aws_route53_record" "parallel_certificate" {
  count   = local.parallel_site ? 1 : 0
  zone_id = aws_route53_zone.parallel[0].zone_id
  name    = one(aws_acm_certificate.parallel_viewer[0].domain_validation_options).resource_record_name
  type    = one(aws_acm_certificate.parallel_viewer[0].domain_validation_options).resource_record_type
  records = [one(aws_acm_certificate.parallel_viewer[0].domain_validation_options).resource_record_value]
  ttl     = 60
}

resource "aws_acm_certificate_validation" "parallel_viewer" {
  count                   = local.parallel_site ? 1 : 0
  provider                = aws.edge
  certificate_arn         = aws_acm_certificate.parallel_viewer[0].arn
  validation_record_fqdns = [aws_route53_record.parallel_certificate[0].fqdn]
}

resource "aws_s3_bucket" "frontend" {
  bucket = "${var.name}-web-${var.account_id}-${local.region}"
}

resource "aws_s3_bucket_public_access_block" "frontend" {
  bucket                  = aws_s3_bucket.frontend.id
  block_public_acls       = true
  block_public_policy     = true
  ignore_public_acls      = true
  restrict_public_buckets = true
}

resource "aws_s3_bucket_ownership_controls" "frontend" {
  bucket = aws_s3_bucket.frontend.id
  rule {
    object_ownership = "BucketOwnerEnforced"
  }
}

resource "aws_s3_bucket_versioning" "frontend" {
  bucket = aws_s3_bucket.frontend.id
  versioning_configuration {
    status = "Enabled"
  }
}

resource "aws_s3_bucket_lifecycle_configuration" "frontend" {
  bucket = aws_s3_bucket.frontend.id

  rule {
    id     = "expire-old-versions"
    status = "Enabled"

    filter {}

    noncurrent_version_expiration {
      noncurrent_days           = 30
      newer_noncurrent_versions = 3
    }

    abort_incomplete_multipart_upload {
      days_after_initiation = 7
    }
  }

  depends_on = [aws_s3_bucket_versioning.frontend]
}

resource "aws_cloudfront_origin_access_control" "frontend" {
  name                              = "${var.name}-s3"
  origin_access_control_origin_type = "s3"
  signing_behavior                  = "always"
  signing_protocol                  = "sigv4"
}

resource "aws_cloudfront_vpc_origin" "api" {
  vpc_origin_endpoint_config {
    name                   = "${var.name}-api"
    arn                    = aws_instance.api.arn
    http_port              = local.api_port
    https_port             = 443
    origin_protocol_policy = "http-only"

    origin_ssl_protocols {
      items    = ["TLSv1.2"]
      quantity = 1
    }
  }

  depends_on = [
    aws_internet_gateway.main,
    aws_vpc_security_group_ingress_rule.cloudfront,
  ]
}

data "aws_cloudfront_cache_policy" "disabled" {
  name = "Managed-CachingDisabled"
}

data "aws_cloudfront_origin_request_policy" "api" {
  name = "Managed-AllViewer"
}

resource "aws_cloudfront_cache_policy" "frontend" {
  name        = "${var.name}-frontend"
  min_ttl     = 0
  default_ttl = 0
  max_ttl     = 31536000

  parameters_in_cache_key_and_forwarded_to_origin {
    enable_accept_encoding_gzip   = true
    enable_accept_encoding_brotli = true
    cookies_config {
      cookie_behavior = "none"
    }
    headers_config {
      header_behavior = "none"
    }
    query_strings_config {
      query_string_behavior = "none"
    }
  }
}

resource "aws_wafv2_ip_set" "testers" {
  count              = length(var.staging_ipv4_cidrs) > 0 ? 1 : 0
  provider           = aws.edge
  name               = "${var.name}-testers"
  scope              = "CLOUDFRONT"
  ip_address_version = "IPV4"
  addresses          = var.staging_ipv4_cidrs
}

resource "aws_wafv2_web_acl" "site" {
  provider = aws.edge
  name     = "${var.name}-edge"
  scope    = "CLOUDFRONT"

  default_action {
    dynamic "allow" {
      for_each = length(var.staging_ipv4_cidrs) > 0 ? [] : [1]
      content {}
    }
    dynamic "block" {
      for_each = length(var.staging_ipv4_cidrs) > 0 ? [1] : []
      content {}
    }
  }

  custom_response_body {
    key          = "rate-limited"
    content_type = "APPLICATION_JSON"
    content      = jsonencode({ schemaVersion = "1.0", code = "RATE_LIMITED", correlationId = "edge" })
  }

  # Guest sign-up creates a household per call; cap it per viewer IP at the edge.
  rule {
    name     = "limit-guest-signup"
    priority = 0
    action {
      block {
        custom_response {
          response_code            = 429
          custom_response_body_key = "rate-limited"
        }
      }
    }
    statement {
      rate_based_statement {
        limit                 = var.guest_signup_rate_limit
        evaluation_window_sec = 300
        aggregate_key_type    = "IP"
        scope_down_statement {
          and_statement {
            statement {
              byte_match_statement {
                search_string         = "/api/v1/auth/anonymous"
                positional_constraint = "EXACTLY"
                field_to_match {
                  uri_path {}
                }
                text_transformation {
                  priority = 0
                  type     = "NONE"
                }
              }
            }
            statement {
              byte_match_statement {
                search_string         = "POST"
                positional_constraint = "EXACTLY"
                field_to_match {
                  method {}
                }
                text_transformation {
                  priority = 0
                  type     = "NONE"
                }
              }
            }
          }
        }
      }
    }
    visibility_config {
      cloudwatch_metrics_enabled = true
      metric_name                = "limit-guest-signup"
      sampled_requests_enabled   = false
    }
  }

  dynamic "rule" {
    for_each = length(var.staging_ipv4_cidrs) > 0 ? [1] : []
    content {
      name     = "allow-testers"
      priority = 1
      action {
        allow {}
      }
      statement {
        ip_set_reference_statement {
          arn = aws_wafv2_ip_set.testers[0].arn
        }
      }
      visibility_config {
        cloudwatch_metrics_enabled = true
        metric_name                = "allow-testers"
        sampled_requests_enabled   = false
      }
    }
  }

  visibility_config {
    cloudwatch_metrics_enabled = true
    metric_name                = "${var.name}-edge"
    sampled_requests_enabled   = false
  }
}

resource "aws_cloudfront_distribution" "site" {
  enabled             = true
  aliases             = [local.site_hostname]
  default_root_object = "index.html"
  http_version        = "http2"
  web_acl_id          = aws_wafv2_web_acl.site.arn

  origin {
    domain_name              = aws_s3_bucket.frontend.bucket_regional_domain_name
    origin_id                = "frontend"
    origin_access_control_id = aws_cloudfront_origin_access_control.frontend.id
  }

  origin {
    domain_name = aws_instance.api.private_dns
    origin_id   = "api"
    vpc_origin_config {
      vpc_origin_id = aws_cloudfront_vpc_origin.api.id
    }
  }

  default_cache_behavior {
    target_origin_id       = "frontend"
    viewer_protocol_policy = "redirect-to-https"
    allowed_methods        = ["GET", "HEAD"]
    cached_methods         = ["GET", "HEAD"]
    cache_policy_id        = aws_cloudfront_cache_policy.frontend.id
    compress               = true
  }

  ordered_cache_behavior {
    path_pattern             = "/api/*"
    target_origin_id         = "api"
    viewer_protocol_policy   = "https-only"
    allowed_methods          = ["GET", "HEAD", "OPTIONS", "PUT", "POST", "PATCH", "DELETE"]
    cached_methods           = ["GET", "HEAD"]
    cache_policy_id          = data.aws_cloudfront_cache_policy.disabled.id
    origin_request_policy_id = data.aws_cloudfront_origin_request_policy.api.id
  }

  restrictions {
    geo_restriction {
      restriction_type = "none"
    }
  }

  viewer_certificate {
    acm_certificate_arn      = local.parallel_site ? aws_acm_certificate_validation.parallel_viewer[0].certificate_arn : aws_acm_certificate_validation.viewer.certificate_arn
    ssl_support_method       = "sni-only"
    minimum_protocol_version = "TLSv1.2_2021"
  }
}

resource "aws_s3_bucket_policy" "frontend" {
  bucket = aws_s3_bucket.frontend.id
  policy = jsonencode({
    Version = "2012-10-17"
    Statement = [{
      Effect    = "Allow"
      Principal = { Service = "cloudfront.amazonaws.com" }
      Action    = "s3:GetObject"
      Resource  = "${aws_s3_bucket.frontend.arn}/*"
      Condition = { StringEquals = { "AWS:SourceArn" = aws_cloudfront_distribution.site.arn } }
    }]
  })

  depends_on = [aws_s3_bucket_public_access_block.frontend]
}

resource "aws_route53_record" "site" {
  zone_id = local.parallel_site ? aws_route53_zone.parallel[0].zone_id : aws_route53_zone.site.zone_id
  name    = local.site_hostname
  type    = "A"
  alias {
    name                   = aws_cloudfront_distribution.site.domain_name
    zone_id                = aws_cloudfront_distribution.site.hosted_zone_id
    evaluate_target_health = false
  }
}
