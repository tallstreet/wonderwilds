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
read_output() { jq -er "$1" <<< "$outputs"; }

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
registry=${repository%%/*}
cluster=$(read_output '.ecs_cluster')
bucket=$(read_output '.bucket')
distribution=$(read_output '.distribution_id')
site_url=$(tf output -raw site_url)

aws ecr get-login-password | docker login --username AWS --password-stdin "$registry"
docker buildx build --platform linux/amd64 --push --tag "$repository:$commit" .
docker buildx build --platform linux/amd64 --push --file infra/aws/migration.Dockerfile \
  --tag "$migration_repository:bootstrap" .

network=$(read_output '{awsvpcConfiguration: {subnets: .migration_subnets, securityGroups: [.migration_sg], assignPublicIp: "DISABLED"}}')
task_response=$(aws ecs run-task --cluster "$cluster" --launch-type FARGATE \
  --task-definition "$(read_output '.migration_task')" --network-configuration "$network")
if ! task=$(jq -er '.tasks[0].taskArn' <<< "$task_response"); then
  jq '.failures' <<< "$task_response" >&2
  exit 1
fi

printf 'Waiting for database migrations in %s\n' "$task"
aws ecs wait tasks-stopped --cluster "$cluster" --tasks "$task"
result=$(aws ecs describe-tasks --cluster "$cluster" --tasks "$task")
if ! jq -e '.tasks[0].containers[] | select(.name == "migration" and .exitCode == 0)' \
  <<< "$result" > /dev/null; then
  jq '.tasks[0] | {stoppedReason, containers: [.containers[] | {name, exitCode, reason}]}' <<< "$result" >&2
  printf 'See CloudWatch Logs group %s\n' "$(read_output '.migration_log_group')" >&2
  exit 1
fi

tf apply -var="api_image_tag=$commit"
outputs=$(tf output -json release)
expected_task=$(read_output '.api_task_definition')
service=$(read_output '.api_service')
deployment=$(aws ecs describe-services --cluster "$cluster" --services "$service")
if ! jq -e --arg task "$expected_task" '
  .services[0].deployments | any(
    .status == "PRIMARY" and .taskDefinition == $task and .rolloutState == "COMPLETED"
  )
' <<< "$deployment" > /dev/null; then
  echo "The ECS service did not complete deployment of $expected_task." >&2
  exit 1
fi

release_vars=$(mktemp "$infra_dir/.release.XXXXXX")
jq -n --arg tag "$commit" '{api_image_tag: $tag}' > "$release_vars"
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
