#!/usr/bin/env bash
# Create the Free plan Aurora cluster, verify its network, then adopt it in Terraform.
set -euo pipefail
umask 077

infra_dir=$(cd "$(dirname "$0")" && pwd)
tf() { terraform -chdir="$infra_dir" "$@"; }

config=$(tf output -json aurora_bootstrap)
setting() { jq -er "$1" <<< "$config"; }
if ! jq -e '.enabled' <<< "$config" > /dev/null; then
  echo "Enable aurora_express_bootstrap and apply the database network resources first." >&2
  exit 1
fi

AWS_REGION=$(setting '.region')
export AWS_REGION AWS_DEFAULT_REGION="$AWS_REGION"
export AWS_PAGER=''
if [[ "$(aws sts get-caller-identity --query Account --output text)" != "$(setting '.account_id')" ]]; then
  echo "The active AWS identity is in a different account from the Terraform stack." >&2
  exit 1
fi

cluster_id=$(setting '.cluster_id')
network_group=$(setting '.subnet_group')
security_group=$(setting '.security_group')
parameter_group=$(setting '.parameter_group')
master_user=$(setting '.master_user')

describe_cluster() {
  aws rds describe-db-clusters --db-cluster-identifier "$cluster_id" \
    --query 'DBClusters[0]' --output json
}

error_file=$(mktemp)
trap 'rm -f "$error_file"' EXIT
if cluster=$(describe_cluster 2>"$error_file"); then
  if ! jq -e 'any(.TagList[]?; .Key == "WonderwildsBootstrap" and .Value == "express")' \
    <<< "$cluster" > /dev/null; then
    printf 'Aurora cluster %s already exists and was not created by this bootstrap. Set aurora_cluster_identifier to an unused name and reapply the targeted network plan to refresh Terraform outputs.
' "$cluster_id" >&2
    exit 1
  fi
else
  if ! grep -Eq '\(DBClusterNotFound(Fault)?\)' "$error_file"; then
    cat "$error_file" >&2
    exit 1
  fi

  default_version=$(aws rds describe-db-engine-versions --engine aurora-postgresql \
    --default-only --query 'DBEngineVersions[0].EngineVersion' --output text)
  if [[ "$default_version" != 17.* ]]; then
    printf 'Aurora reports PostgreSQL %s as the default. This stack expects PostgreSQL 17.\n' "$default_version" >&2
    exit 1
  fi

  aws rds create-db-cluster --db-cluster-identifier "$cluster_id" \
    --engine aurora-postgresql --with-express-configuration \
    --enable-vpc-networking --no-enable-internet-access-gateway \
    --db-subnet-group-name "$network_group" --vpc-security-group-ids "$security_group" \
    --network-type IPV4 --master-username "$master_user" \
    --serverless-v2-scaling-configuration MinCapacity=0,MaxCapacity=4,SecondsUntilAutoPause=300 \
    --tags Key=WonderwildsBootstrap,Value=express > /dev/null
fi

aws rds wait db-cluster-available --db-cluster-identifier "$cluster_id"
cluster=$(describe_cluster)
if ! jq -e --arg group "$network_group" --arg sg "$security_group" \
  --arg user "$master_user" '
  .Status == "available" and
  .VPCNetworkingEnabled == true and .InternetAccessGatewayEnabled == false and
  .StorageEncryptionType == "sse-rds" and
  .Engine == "aurora-postgresql" and (.EngineVersion | startswith("17.")) and
  .MasterUsername == $user and
  .DBSubnetGroup == $group and
  ([.VpcSecurityGroups[].VpcSecurityGroupId] == [$sg]) and
  any(.TagList[]?; .Key == "WonderwildsBootstrap" and .Value == "express")
' <<< "$cluster" > /dev/null; then
  printf 'Aurora cluster %s did not match the expected Express configuration. Expected subnet group %s and security group %s.
' "$cluster_id" "$network_group" "$security_group" >&2
  jq '{Status, VPCNetworkingEnabled, InternetAccessGatewayEnabled, Engine, EngineVersion, StorageEncryptionType, DatabaseName, MasterUsername, DBSubnetGroup, VpcSecurityGroups}' <<< "$cluster" >&2
  echo "Check RDS events before importing it." >&2
  exit 1
fi

writer=$(jq -er '.DBClusterMembers[] | select(.IsClusterWriter) | .DBInstanceIdentifier' <<< "$cluster")
aws rds wait db-instance-available --db-instance-identifier "$writer"
if ! aws rds describe-db-instances --db-instance-identifier "$writer" \
  --query 'DBInstances[0]' --output json | jq -e --arg cluster "$cluster_id" '
  .DBClusterIdentifier == $cluster and .PubliclyAccessible == false
' > /dev/null; then
  echo "The Express writer is not confirmed private. Check its public-access setting before importing it." >&2
  exit 1
fi

if ! jq -e --arg parameters "$parameter_group" '
  .DeletionProtection == true and .DBClusterParameterGroup == $parameters and
  .MasterUserSecret.SecretStatus == "active"
' <<< "$cluster" > /dev/null; then
  aws rds modify-db-cluster --db-cluster-identifier "$cluster_id" \
    --db-cluster-parameter-group-name "$parameter_group" --deletion-protection \
    --master-user-authentication-type password --manage-master-user-password \
    --apply-immediately > /dev/null

  for attempt in {1..60}; do
    cluster=$(describe_cluster)
    if jq -e --arg parameters "$parameter_group" '
      .Status == "available" and .DeletionProtection == true and
      .DBClusterParameterGroup == $parameters and .MasterUserSecret.SecretStatus == "active"
    ' <<< "$cluster" > /dev/null; then
      break
    fi
    if [[ "$attempt" == 60 ]]; then
      echo "Aurora is still applying its parameter group or managed credentials. Re-run this script after RDS finishes." >&2
      exit 1
    fi
    sleep 10
  done
fi

version=$(jq -er '.EngineVersion' <<< "$cluster")
jq -n --arg writer "$writer" --arg version "$version" \
  '{aurora_express_writer_identifier: $writer, aurora_engine_version: $version}' \
  > "$infra_dir/zz-aurora-express.auto.tfvars.json"

import_if_needed() {
  local address=$1 id=$2
  local tracked
  tracked=$(tf state list)
  if ! grep -Fxq "$address" <<< "$tracked"; then
    tf import "$address" "$id"
  elif [[ "$(tf state list -id="$id" "$address")" != "$address" ]]; then
    printf '%s already tracks a different resource. Review Terraform state before retrying.\n' "$address" >&2
    exit 1
  fi
}

import_if_needed aws_rds_cluster.main "$cluster_id"
import_if_needed aws_rds_cluster_instance.writer "$writer"
printf 'Imported private Aurora Express cluster %s and writer %s. Review a full Terraform plan next.\n' "$cluster_id" "$writer"
