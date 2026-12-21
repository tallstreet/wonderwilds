# Rebuild Wonderwilds in a fresh AWS account

This stack provisions a staging site in Sydney. It creates the VPC,
an S3 gateway endpoint, a `t4g.micro` ARM64 EC2 instance (managed via SSM with
Docker and a daily systemd timer for `wonderwilds.deletion_outbox`), CloudFront
VPC Origin, Aurora PostgreSQL Serverless v2 (with auto-pause to 0 ACU), SSM
Parameter Store `SecureString` credentials, frontend and private exports
buckets (with lifecycle policies), ECR repositories (with lifecycle policies),
CloudFront distribution, WAFv2 web ACL (per-IP rate limit on guest sign-up,
plus an IP allowlist when `staging_ipv4_cidrs` is non-empty), ACM viewer certificate, Route 53 hosted
zone, and GitHub OIDC deployment role. The release script builds ARM64 images,
runs the numbered migrations as a one-off ECS Fargate task, rolls out the API
container, updates the daily deletion worker image, and publishes the frontend.

A rebuild starts with an empty database. To recover progress after losing an
account, keep and test a restorable database backup outside that account.
Terraform also needs access to a new AWS account, authority over the parent
DNS zone, and a copy of the source repository. Hosted sign-in additionally
needs access to the WorkOS project or a new WorkOS configuration.

## 1. Set the target account and hostname

Use Terraform 1.11+, AWS CLI v2, Docker with Buildx, Node 24, npm, jq and curl.
Sign in with a role authorized to provision the stack in the **new** AWS
account. The AWS provider and release script both check the configured account
ID. Run all commands from the repository root.

```sh
aws sts get-caller-identity
cp infra/aws/example.tfvars.example infra/aws/terraform.tfvars
```

Edit `infra/aws/terraform.tfvars`. Set the new account ID and the desired site
hostname. Viewer access is public by default; the WAFv2 Web ACL only rate
limits `POST /api/v1/auth/anonymous` per viewer IP (`guest_signup_rate_limit`
per 5 minutes). If
you need an IP allowlist, set `staging_ipv4_cidrs` to specific IPv4 CIDRs such
as tester IPs with `/32`. The stack runs a single `t4g.micro` ARM64 EC2 host
and one Aurora Serverless v2 writer that auto-pauses to 0 ACU after 5 minutes
idle (adjustable via `aurora_auto_pause_seconds`). No ALB, NAT gateways, or
interface VPC endpoints are provisioned.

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

## 3. Configure Cloudflare DNS, then provision AWS

```sh
terraform -chdir=infra/aws init
terraform -chdir=infra/aws apply -target=aws_acm_certificate.viewer
terraform -chdir=infra/aws output -json acm_validation_record
```

In Cloudflare, add the returned ACM validation CNAME with **Proxy status = DNS only (grey cloud)** so AWS ACM can validate and auto-renew the certificate. If you previously delegated the subdomain to Route 53, remove those NS records in Cloudflare before adding the CNAMEs.

Once the validation CNAME is active in Cloudflare, run the full apply and point the site hostname at CloudFront:

```sh
terraform -chdir=infra/aws plan
terraform -chdir=infra/aws apply
terraform -chdir=infra/aws output -json site_dns_record
```

Add the returned `site_dns_record` CNAME in Cloudflare with **Proxy status = DNS only (grey cloud)** (CloudFront already provides CDN, WAF, and TLS; proxying through Cloudflare requires SSL mode **Full (strict)** and masks the client IP from CloudFront WAF). If using the same hostname as a still-active distribution, separately move the CloudFront alternate domain name or use `parallel_domain_name` for the recovery test. Terraform cannot claim a hostname that another distribution still owns.

This requests a CloudFront viewer certificate in US East (N. Virginia),
validates it through Cloudflare DNS, and sets up the S3 and EC2 VPC
origins. CloudFront VPC Origin connects privately to the EC2 instance on HTTP
port 3001; security groups reject all inbound traffic except CloudFront on 3001
(no SSH port is open — administration and releases use AWS Systems Manager).
The EC2 instance uses its public IPv4 address for outbound HTTPS (ECR, SSM,
Secrets Manager, CloudWatch Logs, SNS, WorkOS). Aurora remains in private
subnets and requires verified PostgreSQL TLS.

Containers never receive the EC2 instance role: the instance metadata hop
limit is 1, so only host processes can reach IMDS. A host-only service
(`wonderwilds-credential-endpoint`, on `169.254.170.2`) gives the API container
a bearer token and short-lived credentials for its own role through the AWS SDK
container credentials provider; that role can only publish to the presence SNS
topic. Each deletion-worker run receives a one-hour session for a role that can
only read its database parameter and delete export objects. The instance role cannot read the Aurora master
secret or the deletion-worker parameter. Only the ECS execution role of the
one-off migration task can read the master secret.

### Bootstrap Aurora on the AWS Free plan

The Free plan requires Aurora Express. The pinned AWS Terraform provider does
not expose that create option. Set `aurora_express_bootstrap = true` and
`aurora_backup_retention_days = 1` in `terraform.tfvars`, then run these commands
from the repository root before the full apply:

```sh
terraform -chdir=infra/aws apply \
  -target=aws_db_subnet_group.main \
  -target=aws_rds_cluster_parameter_group.main \
  -target='aws_security_group.tier["db"]'
bash infra/aws/bootstrap-aurora-express.sh
terraform -chdir=infra/aws plan
terraform -chdir=infra/aws apply
```

Express chooses its writer's AZ, so this mode adds isolated database subnets
for the remaining Sydney AZs. The helper requests VPC networking and waits
for AWS to confirm the internet access gateway is off and the writer is
private. AWS starts Express creation on an IAM-authenticated internet access
gateway before it moves the empty cluster into the VPC. If that move fails,
the helper stops before importing the database or configuring its password.
An account on a paid plan can use full Aurora provisioning if it requires
private networking throughout creation.

The helper checks that AWS reports storage encryption as `sse-rds` for the
Express cluster. Terraform leaves the older `storage_encrypted` argument unset
for Express because forcing it to true would request replacing this imported
cluster.
Once private, the helper enables managed master credentials and deletion
protection and imports the cluster and its AWS-created writer into the
current Terraform state. It records the actual PostgreSQL 17 version and writer
name in `zz-aurora-express.auto.tfvars.json`. Preserve that file with the
environment inputs for future applies. The helper can resume a cluster it
created earlier and stops if it finds an unrelated cluster with the same name.
For a new database in an account that already has a cluster named
`wonderwilds`, set `aurora_cluster_identifier = "wonderwilds-rebuild"`
before the targeted apply. If you already ran that apply, repeat it so the
bootstrap output contains the new identifier. Express creates the cluster
without an application database. During the first release, the private
migration task connects to `postgres`, creates `wonderwilds` if it is absent,
and then applies the schema migrations in `wonderwilds`.

### Resume a partial apply beside the live site

If the live deployment already owns the ECR name and CloudFront hostname,
use an unused `ecr_repository_name` and a separate
`parallel_domain_name`. Keep `domain_name` as originally applied so Terraform
retains that zone and certificate validation record.

```sh
terraform -chdir=infra/aws apply -target='aws_acm_certificate.parallel_viewer[0]'
terraform -chdir=infra/aws output -json acm_validation_record
```

Add the validation CNAME for the parallel hostname in Cloudflare (DNS only). Then review a fresh full plan and apply it against the same state, and add the returned `site_dns_record` CNAME in Cloudflare. If
WorkOS is enabled, also register the callback on the parallel hostname. Leave
the live GitHub Actions variables pointed at the live site during this test.

### Return a partial rebuild to the live hostname

If the parallel distribution was never created, unset `parallel_domain_name`
and keep the API ECR repository already shown in Terraform state. The next
plan should remove the parallel certificate and create the
distribution with `domain_name`. Remove the parallel hostname's Cloudflare
CNAME records if you added them.

Before creating a distribution with the live hostname, free that exact
alternate domain name on the old CloudFront distribution. Removing the alias
before the new distribution is ready creates an outage. Once the new
distribution is deployed, update the CNAME in Cloudflare to point to the new
CloudFront domain name, and retire the old distribution and backend only after
verifying the cutover.

## 4. Release the first version

From a clean checkout of the commit you want to deploy:

```sh
bash infra/aws/release.sh
```

The script builds Linux ARM64 images and pushes them to separate ECR
repositories (each with a lifecycle policy keeping the 5 most recent images).
It runs the migration container as a one-off Fargate task in the app subnets
and stops if migrations fail. ECS injects the master secret into that task, so
the master password is never on the EC2 instance. Migrations create the restricted PostgreSQL
runtime and deletion-worker users, apply the numbered migrations, grant schema
permissions, and verify TLS connections.

The script then pulls and restarts the `wonderwilds-api` container on the EC2
host (waiting for `/healthz` to return 200), updates the daily deletion-worker
image tag (`wonderwilds-deletion-worker.timer`), records the image tags in
`zz-release.auto.tfvars.json`, uploads the frontend, invalidates CloudFront,
and checks the homepage and unauthenticated story API. If you configured an IP
allowlist, run it from an allowed network. Use the `/wonderwilds/api`,
`/wonderwilds/migration`, and `/wonderwilds/deletion-worker` CloudWatch log
groups (14-day retention) to diagnose a failed release.

Before restarting the API, the script re-runs the instance's current user data
through SSM, so host scripts and the credential endpoint follow Terraform
without replacing the instance (CloudFront's VPC origin is bound to it). When
`terraform apply` changes user data, AWS stops and starts the instance in place
to update it; run the release script afterwards to restore the API container.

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

The existing GitHub workflow publishes the frontend and pushes the ARM64 API
image. Use the release script from the desired commit to apply migrations and
restart the API container on EC2. GitHub's publishing role cannot push the
migration image, run ECS tasks, or run SSM commands on EC2.

For hosted sign-in, store the WorkOS API key in a Sydney SSM Parameter Store
`SecureString` parameter (no monthly fee) and set `workos_client_id` and
`workos_api_key_ssm_parameter_name` (or continue using a Sydney Secrets Manager
secret via `workos_api_key_secret_arn` and optional
`workos_api_key_secret_json_key`). Then register
`https://<your-hostname>/api/v1/auth/callback` in WorkOS. If you enable WorkOS
after initial EC2 creation, replace the instance (`terraform apply
-replace=aws_instance.api`) or update `/etc/wonderwilds/config.env` and re-run
`wonderwilds-run-api`. Without WorkOS configured, the stack supports
infrastructure checks and anonymous API responses. Use synthetic staging data
and test hosted sign-in separately before using real data.
