# Writes pc-test/questions.json: every third question, as the exact requests used in the cloud test (answer-first JSON).
# usage: python3 make_pc_test.py
import json, os
os.environ["FMT"] = "json2"
import qa, score

HERE = os.path.dirname(os.path.abspath(__file__))
verdict = {}
for model in ("gemma4-e2b", "qwen3.5-4b"):
    for line in open(f"{HERE}/../results/answers/json2-{model}.jsonl"):
        row = json.loads(line)
        verdict[model, row["id"]] = score.judge("json2-" + model, row)
out = []
for q in qa.Q[::3]:
    _, user = qa.prompt(q)
    body = {"messages": [{"role": "system", "content": qa.SYS}, {"role": "user", "content": user}],
            "temperature": 0, "seed": 1, "max_tokens": 400, "chat_template_kwargs": {"enable_thinking": False},
            "cache_prompt": False, "response_format": {"type": "json_schema", "json_schema": {"name": "a", "schema": qa.SCHEMA}}}
    out.append({"id": q["id"], "kind": q["k"] if q["gold"] else "none", "gold": q["gold"], "must": q["must"], "bad": q.get("bad", []),
                "cloud": {m: verdict[m, q["id"]] for m in ("gemma4-e2b", "qwen3.5-4b")}, "body": json.dumps(body, ensure_ascii=False)})
json.dump({"says_no": score.SAYS_NO.pattern, "questions": out}, open(f"{HERE}/../pc-test/questions.json", "w"), ensure_ascii=False, indent=1)
print(len(out), "questions")
