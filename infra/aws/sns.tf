resource "aws_sns_topic" "presence" {
  name              = "${var.name}-presence"
  kms_master_key_id = "alias/aws/sns"
}
