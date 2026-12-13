# Rebuild Wonderwilds in a fresh AWS account

This stack provisions a restricted staging site in Sydney. It creates the VPC,
private endpoints, ECS execution roles, internal ALB and VPC origin, Aurora,
frontend bucket, CloudFront distribution, WAF allowlist, ACM certificates,
Route 53 hosted zone and GitHub OIDC deployment role. The release script builds
the images, runs the numbered migrations in the VPC, starts the ECS service
and publishes the frontend.

A rebuild starts with an empty database. To recover progress after losing an
account, keep and test a restorable database backup outside that account.
Terraform also needs access to a new AWS account, authority over the parent
DNS zone, and a copy of the source repository. Hosted sign-in additionally
needs access to the WorkOS project or a new WorkOS configuration.

## 1. Set the target account and tester IPs

Use Terraform 1.11+, AWS CLI v2, Docker with Buildx, Node 24, npm, jq and curl.
Sign in with a role authorized to provision the stack in the **new** AWS
account. The AWS provider and release script both check the configured account
ID. Run all commands from the repository root.

```sh
aws sts get-caller-identity
cp infra/aws/example.tfvars.example infra/aws/terraform.tfvars
```

Edit `infra/aws/terraform.tfvars`. Set the new account ID, the desired site
hostname, and your tester IPs as CIDRs such as a public IPv4 address followed
by `/32`. CloudFront blocks everyone outside that list. The stack runs one API
task and one Aurora writer by default. Aurora, the ALB, and the interface VPC
endpoints incur charges even when idle.

## 2. Set up Terraform state

The main stack defaults to local state. For shared operation, first create the
separate private, versioned S3 state bucket and configure locking. Set
`ACCOUNT_ID` to the same account ID you put in `terraform.tfvars`.

```sh
terraform -chdir=infra/aws/state init
terraform -chdir=infra/aws/state apply -var="account_id=$ACCOUNT_ID"
STATE_BUCKET=$(terraform -chdir=infra/aws/state output -raw bucket)
cat > infra/aws/backend_override.tf <<BACKEND
terraform {
  backend "s3" {
    bucket       = "$STATE_BUCKET"
    key          = "wonderwilds/staging.tfstate"
    region       = "ap-southeast-2"
    encrypt      = true
    use_lockfile = true
  }
}
BACKEND
```

If you already applied the main stack with local state, use
`terraform -chdir=infra/aws init -migrate-state` after adding the backend file.
Keep a protected copy of the small state stack's local state outside the
account. Keep Terraform state, plans and local configuration out of Git.
Leave the GitHub publishing role without access to the state bucket.

## 3. Delegate DNS, then provision AWS

```sh
terraform -chdir=infra/aws init
terraform -chdir=infra/aws apply -target=aws_route53_zone.site
terraform -chdir=infra/aws output -json dns_name_servers
```

In the parent DNS zone, delegate the site hostname to the four returned
nameservers. For `wonderwilds.tallstreet.com` with Cloudflare managing
`tallstreet.com`, add four NS records named `wonderwilds` in Cloudflare. Remove an
old conflicting A, AAAA or CNAME record only as part of the intended cutover.
If using the same hostname as a still-active distribution, separately move the
CloudFront alternate domain name or use a different hostname for the recovery
test. Terraform cannot claim a hostname that another distribution still owns.

The targeted apply is only the bootstrap step that gives you the delegation
values. After the parent DNS delegation is active, run the full apply:

```sh
terraform -chdir=infra/aws plan
terraform -chdir=infra/aws apply
```

This requests certificates for the same hostname in Sydney and US East
(N. Virginia), validates both through the delegated zone, and sets up the S3 and
private API origins. The API service is created during release once its image
exists. The ALB accepts HTTPS on 443 from the CloudFront origin-facing managed
prefix list. The private ALB-to-ECS hop is HTTP on 3001. Aurora requires
verified PostgreSQL TLS. There is no general internet egress by default.

## 4. Release the first version

From a clean checkout of the commit you want to deploy:

```sh
bash infra/aws/release.sh
```

The script builds Linux x86-64 images and pushes them to separate repositories.
It runs the migration task in private subnets and stops if the task fails. That
task alone can read the Aurora master secret. It creates the restricted
PostgreSQL runtime user, applies the normal checksummed migrations, grants the
initial schema permissions, and opens a TLS-verified connection with the runtime
credential. The API task receives only the runtime secret and any configured
WorkOS key.

The script then applies the ECS release, records the chosen image tag in
`zz-release.auto.tfvars.json`, uploads the frontend, invalidates CloudFront,
and checks the homepage and unauthenticated story API. Run it from an allowlisted
network. Preserve the active image tag alongside the state or set
`api_image_tag` explicitly when using another operator checkout. Terraform protects the ECS service against accidental removal if the image
tag is missing. Use the ALB target group
and the API and migration CloudWatch log groups to diagnose a failed release.

## 5. Reconnect GitHub Actions and hosted sign-in

Print the new GitHub Actions settings and enter them as repository variables,
or set `configure_github_variables = true` and authenticate the Terraform GitHub
provider before applying. If an `AWS_ROLE_TO_ASSUME` repository secret still
points at the old account, remove or update it because the workflow gives that
secret precedence. For a repository using immutable OIDC subjects, set
`github_oidc_subject` to the exact subject for its `main` branch.

```sh
terraform -chdir=infra/aws output -json github_actions_variables
```

The existing GitHub workflow publishes the frontend and pushes the API image.
Use the release script from the desired commit to apply migrations and update
ECS. GitHub's publishing role cannot push the migration image or launch its task.

For hosted sign-in, create a Sydney Secrets Manager secret holding the WorkOS
API key and set `workos_api_key_secret_arn` and `workos_client_id`. Register
`https://<your-hostname>/api/v1/auth/callback` in WorkOS. The stack then creates
NAT egress for HTTPS from ECS in both AZs. Use a secret encrypted with the AWS
managed Secrets Manager key, or also grant the API execution role decrypt access
to your customer-managed key. Without WorkOS configured, the stack supports
infrastructure checks and anonymous API responses. Keep the allowlist in place
for synthetic staging and test hosted sign-in separately before using real data.
