#!/usr/bin/env bash
# Seed or update a provisioned Wonderwilds stack from the checked-out commit.
set -euo pipefail
umask 077

infra_dir=$(cd "$(dirname "$0")" && pwd)
repo_dir=$(cd "$infra_dir/../.." && pwd)
cd "$repo_dir"

if [[ -n "$(git status --porcelain)" ]]; then
  echo "Commit the intended release first so the image tag matches the source." >&2
  exit 1
fi

tf() { terraform -chdir="$infra_dir" "$@"; }
outputs=$(tf output -json release)
read_output() {
  local value
  if ! value=$(jq -er "$1" <<< "$outputs"); then
    printf "Missing Terraform output release%s. Run 'terraform -chdir=infra/aws apply' first.\n" "$1" >&2
    exit 1
  fi
  printf '%s\n' "$value"
}

export AWS_REGION
AWS_REGION=$(read_output '.region')
export AWS_PAGER=''
account=$(read_output '.account_id')
if [[ "$(aws sts get-caller-identity --query Account --output text)" != "$account" ]]; then
  echo "The active AWS identity is in a different account from the Terraform stack." >&2
  exit 1
fi

commit=$(git rev-parse HEAD)
repository=$(read_output '.registry_repository')
migration_repository=$(read_output '.migration_repository')
deletion_worker_repository=$(read_output '.deletion_worker_repository')
registry=${repository%%/*}
instance_id=$(read_output '.ec2_instance_id')
ecs_cluster=$(read_output '.ecs_cluster')
migration_task_definition=$(read_output '.migration_task_definition')
migration_log_group=$(read_output '.migration_log_group')
read_output '.migration_security_group' > /dev/null
read_output '.migration_subnets[0]' > /dev/null
migration_network=$(jq -c '{awsvpcConfiguration: {
  subnets: .migration_subnets,
  securityGroups: [.migration_security_group],
  assignPublicIp: "ENABLED"
}}' <<< "$outputs")
bucket=$(read_output '.bucket')
distribution=$(read_output '.distribution_id')
site_url=$(tf output -raw site_url)

aws ecr get-login-password | docker login --username AWS --password-stdin "$registry"
docker buildx build --platform linux/arm64 --push --tag "$repository:$commit" .
docker buildx build --platform linux/arm64 --push --file infra/aws/migration.Dockerfile \
  --tag "$migration_repository:bootstrap" .
docker buildx build --platform linux/arm64 --push \
  --file infra/aws/deletion-worker.Dockerfile \
  --tag "$deletion_worker_repository:$commit" .

run_ssm_step() {
  local label=$1
  local script=$2
  local params command_id status invocation

  params=$(jq -nc --arg cmd "$script" '{commands: [$cmd]}')
  command_id=$(aws ssm send-command \
    --instance-ids "$instance_id" \
    --document-name "AWS-RunShellScript" \
    --comment "Wonderwilds release: $label" \
    --parameters "$params" \
    --query 'Command.CommandId' \
    --output text)

  printf 'Waiting for %s on %s (SSM command %s)\n' "$label" "$instance_id" "$command_id"
  while true; do
    invocation=$(aws ssm get-command-invocation \
      --command-id "$command_id" \
      --instance-id "$instance_id" \
      --output json 2>/dev/null || echo '{"Status":"Pending"}')
    status=$(jq -r '.Status' <<< "$invocation")
    case "$status" in
      Success)
        return 0
        ;;
      Failed|Cancelled|TimedOut|Cancelling)
        printf '%s failed on %s (status: %s)\n' "$label" "$instance_id" "$status" >&2
        jq -r '.StandardOutputContent, .StandardErrorContent' <<< "$invocation" >&2
        return 1
        ;;
      *)
        sleep 3
        ;;
    esac
  done
}

# Migrations run as a one-off Fargate task so only ECS, not the EC2 host, can
# read the Aurora master secret.
run_migration_task() {
  local started task_arn task exit_code

  started=$(aws ecs run-task \
    --cluster "$ecs_cluster" \
    --task-definition "$migration_task_definition" \
    --launch-type FARGATE \
    --network-configuration "$migration_network" \
    --started-by wonderwilds-release \
    --output json)
  task_arn=$(jq -r '.tasks[0].taskArn // empty' <<< "$started")
  if [[ -z "$task_arn" ]]; then
    echo "Could not start the database migration task." >&2
    jq -r '.failures' <<< "$started" >&2
    return 1
  fi

  printf 'Waiting for database migrations (ECS task %s)\n' "$task_arn"
  while true; do
    task=$(aws ecs describe-tasks --cluster "$ecs_cluster" --tasks "$task_arn" \
      --query 'tasks[0]' --output json)
    if [[ "$(jq -r '.lastStatus' <<< "$task")" == STOPPED ]]; then
      break
    fi
    sleep 5
  done

  exit_code=$(jq -r '.containers[0].exitCode // empty' <<< "$task")
  if [[ "$exit_code" != 0 ]]; then
    printf 'Database migrations failed (exit code %s, reason: %s). See the %s log group.\n' \
      "${exit_code:-none}" "$(jq -r '.stoppedReason // "unknown"' <<< "$task")" \
      "$migration_log_group" >&2
    return 1
  fi
}

# Re-run the instance's current user data (idempotent) so host scripts and the
# credential endpoint stay in sync with Terraform without replacing the instance,
# which CloudFront's VPC origin is bound to.
apply_host_config='set -eu
token=$(curl -sf -X PUT http://169.254.169.254/latest/api/token -H "X-aws-ec2-metadata-token-ttl-seconds: 60")
curl -sf -H "X-aws-ec2-metadata-token: $token" -o /run/wonderwilds-user-data http://169.254.169.254/latest/user-data
trap "rm -f /run/wonderwilds-user-data" EXIT
zcat -f /run/wonderwilds-user-data | bash -s'

run_migration_task
run_ssm_step "host configuration" "$apply_host_config"
run_ssm_step "API rollout ($commit)" "/usr/local/bin/wonderwilds-run-api $commit"
run_ssm_step "deletion worker image update ($commit)" "/usr/local/bin/wonderwilds-run-deletion-worker --configure-only $commit"

release_vars=$(mktemp "$infra_dir/.release.XXXXXX")
jq -n --arg tag "$commit" '{api_image_tag: $tag, deletion_worker_image_tag: $tag}' > "$release_vars"
mv "$release_vars" "$infra_dir/zz-release.auto.tfvars.json"

(
  cd frontend
  npm ci
  npm run build -- --base ./
)
aws s3 sync frontend/dist/assets "s3://$bucket/assets" \
  --cache-control "public, max-age=31536000, immutable"
aws s3 sync frontend/dist "s3://$bucket" --exclude 'assets/*' \
  --cache-control "no-cache, no-store, must-revalidate"

invalidation=$(aws cloudfront create-invalidation --distribution-id "$distribution" --paths '/*' \
  --query 'Invalidation.Id' --output text)
aws cloudfront wait invalidation-completed --distribution-id "$distribution" --id "$invalidation"

curl --silent --show-error --fail --max-time 20 "$site_url/" > /dev/null
story_response=$(curl --silent --show-error --max-time 20 "$site_url/api/v1/story")
jq -e '.code == "UNAUTHENTICATED"' <<< "$story_response" > /dev/null
printf 'Published %s and verified frontend and anonymous API access at %s\n' "$commit" "$site_url"
