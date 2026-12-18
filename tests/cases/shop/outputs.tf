output "api_url" {
  description = "Where the API answers."
  value       = module.api.url
}

output "uploads_bucket" {
  value = aws_s3_bucket.uploads.bucket
}

output "database_address" {
  value     = aws_db_instance.main.address
  sensitive = true
}

output "cdn_domain" {
  value = module.cdn.cloudfront_distribution_domain_name
}
