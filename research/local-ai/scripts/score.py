"""Scores the saved answers. usage: score.py [folder of answers]

Each reply ends in one of three groups, seen as the app would show it:
  right    a correct answer, or an honest "not in these passages" when that is true
  refused  the passages held the answer but the reply said they did not
  wrong    a wrong, incomplete or made-up answer
A reply flagged found=false counts as "not in these passages" even if it also contains the answer.
data/hand-checks.tsv holds the cases where reading the answer overruled the automatic check.
Language is counted separately: was a Hindi question answered in Hindi?
"""
import json, os, re, sys

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = sys.argv[1] if len(sys.argv) > 1 else HERE + "/../results/answers"
QUESTIONS = {(q := json.loads(l))["id"]: q for l in open(HERE + "/../data/questions.jsonl")}
HAND = {(r, i): v for r, i, v, _ in (l.rstrip("\n").split("\t") for l in open(HERE + "/../data/hand-checks.tsv"))}
SAYS_NO = re.compile(r"NOT_FOUND|passages? (do|does) not|(do|does) not (contain|state|mention|specify)|not (mentioned|provided|named|stated|specified)"
                     r"|no information|उल्लेख नहीं|उल्लेख .{0,12}नहीं|जानकारी .{0,12}नहीं|नहीं दि(या|यी|ए)|नहीं दी", re.I)


def is_hindi(s):
    return len(re.findall("[\u0900-\u097f]", s)) >= max(1, len(re.findall("[A-Za-z]", s)) * 0.5)


def read(run, raw):
    """returns answer text, sources, and whether the reply claims to have an answer; None if unreadable"""
    if "text-" in run:
        answer = re.sub(r"\[[\d, ]+\]", "", raw)
        return answer, {int(n) for g in re.findall(r"\[([\d, ]+)\]", raw) for n in re.findall(r"\d+", g)}, not SAYS_NO.search(answer)
    try:
        o = json.loads(re.search(r"\{.*\}", raw, re.S)[0])
        return o["answer"], set(o["sources"]), bool(o["found"]) and bool(o["answer"].strip())
    except (TypeError, KeyError, ValueError):
        return None


def judge(run, row):
    q, got = QUESTIONS[row["id"]], read(run, row["raw"])
    if (run, q["id"]) in HAND:
        return HAND[run, q["id"]]
    if got is None:
        return "wrong"
    answer, _, claims = got
    if not q["gold"]:
        return "wrong" if claims and not SAYS_NO.search(answer) else "right"
    if not claims:
        return "refused"
    good = all(re.search(m, answer, re.I) for m in q["must"]) and not any(re.search(b, answer) for b in q.get("bad", []))
    return "right" if good else "wrong"


if __name__ == "__main__":
    print(f"{'run':24}{'right':>6}{'refused':>8}{'wrong':>6} |{'English':>8}{'Hindi':>7}{'mixed':>6}{'no answer':>10}{'trick':>6} |{'sources':>8}{'in Hindi':>9} | not right")
    for f in sorted(os.listdir(OUT)):
        run = f[:-6]
        rows = [json.loads(l) for l in open(f"{OUT}/{f}")]
        if len(rows) != len(QUESTIONS):
            continue
        v = {r["id"]: judge(run, r) for r in rows}
        n = lambda pick: "%d/%d" % (sum(v[i] == "right" for i in v if pick(i)), sum(map(bool, map(pick, v))))
        cited = tried = hindi = asked = 0
        for r in rows:
            q, got = QUESTIONS[r["id"]], read(run, r["raw"])
            if q["gold"] and got and v[r["id"]] != "refused":
                tried += 1
                cited += {r["ids"][s - 1] for s in got[1] if 0 < s <= len(r["ids"])} == set(q["gold"])
                if is_hindi(q["q"]):
                    asked += 1
                    hindi += is_hindi(got[0])
        c = list(v.values())
        print(f"{run:24}{c.count('right'):6}{c.count('refused'):8}{c.count('wrong'):6} |"
              f"{n(lambda i: i[0] == 'q' and QUESTIONS[i]['k'] == 'en'):>8}{n(lambda i: i[0] == 'q' and QUESTIONS[i]['k'] == 'hi'):>7}"
              f"{n(lambda i: i[0] == 'c'):>6}{n(lambda i: i[0] == 'u'):>10}{n(lambda i: i[0] == 'i'):>6} |{cited:>5}/{tried}{hindi:>6}/{asked} | "
              + " ".join(f"{i}{'?' if v[i] == 'refused' else ''}" for i in v if v[i] != "right"))
