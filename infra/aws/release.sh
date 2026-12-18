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

run_ssm_step "database migrations" "/usr/local/bin/wonderwilds-run-migrations"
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
