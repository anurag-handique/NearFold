import json, sys
for k, v in json.load(open(sys.argv[1], encoding="utf-8")).items():
    r = v.get("result") if isinstance(v, dict) else None
    print("##", k, v.get("seconds") if isinstance(v, dict) else "")
    if isinstance(v, dict) and "statements" in v: print("  ", v["state"], v.get("why"), [s["text"] for s in v["statements"]])
    elif r and r.get("kind") == "summary": print("   read", r["read"], "of", r["total"], "held back", r["heldBack"]); [print("  -", p["text"]) for p in r["points"]]
    else: print("  ", json.dumps(r or v, ensure_ascii=False)[:600])
