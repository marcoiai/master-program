#!/usr/bin/env bash
set -euo pipefail

PORT=1421

cd "$HOME/Projects/master-program"

if command -v lsof >/dev/null 2>&1; then
  pid="$(lsof -ti tcp:${PORT} || true)"
  if [[ -n "${pid}" ]]; then
    kill ${pid} || true
  fi
fi

nohup env \
  MASTER_PROGRAM_HOST=0.0.0.0 \
  MASTER_PROGRAM_NODE_ID=m5 \
  MASTER_PROGRAM_PORT=${PORT} \
  cargo run > /tmp/master-program-m5.log 2>&1 &

echo "master-program m5 listening on http://0.0.0.0:${PORT}"
