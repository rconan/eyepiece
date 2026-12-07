# Running roman-vs-gmt on AWS Batch

No custom container image: the release binary and `run.sh` are staged on S3 and run
on the stock `public.ecr.aws/ubuntu/ubuntu:22.04` image (the binary needs glibc ≥ 2.35).

1. `cargo build --release --example roman-vs-gmt`
2. upload `target/release/examples/roman-vs-gmt` and `run.sh` to `$S3_PREFIX/bin/`
3. register `job-definition.json` (us-west-2) and submit it to a CPU queue
4. results land in `$S3_PREFIX/results/<job id>/`; copy them to `../data/` and run `render.py`
