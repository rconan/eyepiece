#!/usr/bin/env bash
# AWS Batch entrypoint for the roman-vs-gmt eyepiece example.
# The job command installs awscli and fetches this script.
# Expects S3_PREFIX (e.g. s3://gmto.rconan/eyepiece/roman-vs-gmt) in the environment;
# the job role must be able to read $S3_PREFIX/bin/* and write $S3_PREFIX/results/*.
set -euo pipefail
cd "$(mktemp -d)"
aws s3 cp --only-show-errors "$S3_PREFIX/bin/roman-vs-gmt" .
chmod +x roman-vs-gmt
echo "running on $(nproc) cores"
time ./roman-vs-gmt
aws s3 cp --only-show-errors --recursive examples/roman-vs-gmt/data "$S3_PREFIX/results/${AWS_BATCH_JOB_ID}/"
echo "results: $S3_PREFIX/results/${AWS_BATCH_JOB_ID}/"
