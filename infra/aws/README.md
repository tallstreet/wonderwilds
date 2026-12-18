# Rebuild Wonderwilds in a fresh AWS account

This stack provisions a staging site in Sydney. It creates the VPC,
an S3 gateway endpoint, ECS execution roles, internal ALB and VPC origin, Aurora,
frontend and private exports buckets, a scheduled ECS Fargate worker for
`wonderwilds.deletion_outbox`, CloudFront distribution, WAF web ACL, ACM
certificates, Route 53 hosted zone and GitHub OIDC deployment role. The release
script builds the images, runs the numbered migrations in the VPC, starts the
ECS service and deletion worker schedule, and publishes the frontend.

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

Edit `infra/aws/terraform.tfvars`. Set the new account ID, the desired site
hostname. Viewer access is public by default. If you need an IP allowlist,
set `staging_ipv4_cidrs` to specific IPv4 CIDRs such as tester IPs with `/32`.
The stack runs one API
task and one Aurora writer by default. Aurora and the ALB incur charges even
when idle; ECS tasks use direct HTTPS egress via the internet gateway so no
NAT gateways or interface VPC endpoints are provisioned.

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
prefix list. The private ALB-to-ECS hop is HTTP on 3001. ECS tasks run with
assigned public IPv4 addresses for outbound HTTPS (AWS APIs and WorkOS) while
security groups reject all inbound traffic except ALB-to-API on 3001. Aurora
remains in private subnets and requires verified PostgreSQL TLS.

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
terraform -chdir=infra/aws apply -target='aws_route53_zone.parallel[0]'
terraform -chdir=infra/aws output -json dns_name_servers
```

Delegate only the parallel hostname to those nameservers in the parent DNS
zone. Then review a fresh full plan and apply it against the same state. If
WorkOS is enabled, also register the callback on the parallel hostname. Leave
the live GitHub Actions variables pointed at the live site during this test.

### Return a partial rebuild to the live hostname

If the parallel distribution was never created, unset `parallel_domain_name`
and keep the API ECR repository already shown in Terraform state. The next
plan should remove the parallel hosted zone and certificates and create the
distribution with `domain_name`. Remove the parallel hostname's parent NS
delegation if you added one.

Before creating a distribution with the live hostname, free that exact
alternate domain name on the old CloudFront distribution. Removing the alias
before the new distribution is ready creates an outage. Once the new
distribution is deployed, update the alias in the publicly delegated Route 53
zone, or copy any needed records and delegate to the Terraform-managed zone.
Do not delete a zone while public DNS still delegates to it. Retire the old
distribution and backend only after verifying the cutover.

## 4. Release the first version

From a clean checkout of the commit you want to deploy:

```sh
bash infra/aws/release.sh
```

The script builds Linux x86-64 images and pushes them to separate repositories.
It runs the migration task on Fargate and stops if the task fails. That
task alone can read the Aurora master secret. It creates the restricted
PostgreSQL runtime user, applies the normal checksummed migrations, grants the
initial schema permissions, and opens a TLS-verified connection with the runtime
credential. The API task receives only the runtime secret and any configured
WorkOS key.

The script then applies the ECS release and polls for up to five minutes until
the exact task revision is primary and completed. It prints recent ECS events if
the rollout fails or times out. After the rollout succeeds, it records the image
tag in `zz-release.auto.tfvars.json`, uploads the frontend, invalidates
CloudFront, and checks the homepage and unauthenticated story API. If you configured an IP
allowlist, run it from an allowed network. Preserve the active image tags alongside the state or set
`api_image_tag` and `deletion_worker_image_tag` explicitly when using another operator checkout. Terraform protects the ECS service, deletion worker, and its schedule against accidental removal if an image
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
API key and set `workos_api_key_secret_arn` and `workos_client_id`. For a
key/value secret, set `workos_api_key_secret_json_key = "WORKOS_API_KEY"` (or
the field name in your secret) so ECS injects the key value. Then register
`https://<your-hostname>/api/v1/auth/callback` in WorkOS. ECS tasks already
have outbound HTTPS egress via the internet gateway, so enabling WorkOS adds
no NAT gateways. Use a secret encrypted with the AWS
managed Secrets Manager key, or also grant the API execution role decrypt access
to your customer-managed key. Without WorkOS configured, the stack supports
infrastructure checks and anonymous API responses. Use synthetic staging data
and test hosted sign-in separately before using real data.
