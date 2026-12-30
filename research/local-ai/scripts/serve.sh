#!/bin/bash
# Starts llama-server for one model, runs the questions, records peak memory.
# usage: LAB=<folder> LLAMA_BIN=<folder> ./serve.sh <result name> <file inside $LAB/models> [question ids]
cd "$(dirname "$0")" || exit 1
export OUT=${OUT:-$PWD/../results/answers}; name=$1; model=$LAB/models/$2; port=${PORT:-8090}
"$LLAMA_BIN/llama-server" -m "$model" -c 4096 -np 1 -t 4 --port "$port" --host 127.0.0.1 --jinja \
  --reasoning-budget 0 -ngl 0 --cache-ram 0 --ctx-checkpoints 0 > "$LAB/$name.log" 2>&1 & pid=$!
start=$(date +%s.%N)
until curl -sf "http://127.0.0.1:$port/health" > /dev/null; do kill -0 $pid || exit 1; sleep .2; done
echo "loaded after $(echo "$(date +%s.%N) - $start" | bc) s"
python3 qa.py "$name" "$port" $3
grep -E 'VmHWM|RssAnon' /proc/$pid/status
kill $pid; wait $pid 2> /dev/null
