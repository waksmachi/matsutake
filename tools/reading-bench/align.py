"""Match each JKYB-Parakeet row to the JMdict written form around its tagged kanji.

usage: python3 -I align.py content.db common_kanji_source.jsonl out.jsonl
"""
import json, sqlite3, sys, unicodedata, collections

db, src, out = sys.argv[1:4]
con = sqlite3.connect(f"file:{db}?mode=ro", uri=True)

def kata(s):
    return "".join(chr(ord(c) + 0x60) if "\u3041" <= c <= "\u3096" else c for c in s)

def is_kana(c):
    return "\u3040" <= c <= "\u30ff"

VOW = {}
for row, v in [("アカガサザタダナハバパマヤャラワァ", "ア"), ("イキギシジチヂニヒビピミリィ", "イ"),
               ("ウクグスズツヅヌフブプムユュルゥ", "ウ"), ("エケゲセゼテデネヘベペメレェ", "エ"),
               ("オコゴソゾトドノホボポモヨョロヲォ", "オ")]:
    for c in row: VOW[c] = v
FOLD = str.maketrans("ヂヅヲヰヱ", "ジズオイエ")

def norm(s):
    """The reading normalization of the JKYB-Parakeet evaluator, roughly."""
    s = kata(unicodedata.normalize("NFKC", s)).translate(FOLD)
    o = []
    for c in s:
        prev = VOW.get(o[-1]) if o else None
        if c == "ー" and prev: c = prev
        elif c == "ウ" and prev == "オ": c = "オ"
        elif c == "イ" and prev == "エ": c = "エ"
        o.append(c)
    return "".join(o)

wf = collections.defaultdict(list)          # text -> [(wf_id, word_id)]
for i, w, t in con.execute("select id, word_id, text from written_form"):
    wf[t].append((i, w))
stems = collections.defaultdict(list)       # stem of an inflecting form -> [text]
for t in wf:
    if is_kana(t[-1]) and not all(is_kana(c) for c in t):
        k = max(i for i, c in enumerate(t) if not is_kana(c)) + 1
        stems[t[:k]].append(t)
INFLECTING = """adj-i adj-ix adj-ku adj-shiku aux-adj aux-v v-unspec v1 v1-s vk vn vr vs-c vs-i vs-s vz""".split()
inflecting = {w for (w,) in con.execute(
    "select distinct s.word_id from sense s join sense_tag st on st.sense_id = s.id join tag t on t.id = st.tag_id "
    "where t.category = 'pos' and (t.name in (%s) or t.name glob 'v[245]*')" % ",".join("?" * len(INFLECTING)), INFLECTING)}
readings = collections.defaultdict(list)    # word_id -> [(reading_id, text)]
for i, w, t in con.execute("select id, word_id, text from reading order by word_id, position"):
    readings[w].append((i, t))
furi = collections.defaultdict(list)        # (wf_id, reading_id) -> [(start, length, kana)]
for f, r, s, l, k in con.execute("select written_form_id, reading_id, start, length, kana from furigana order by position"):
    furi[(f, r)].append((s, l, k))
restr = collections.defaultdict(set)        # reading_id -> written forms it is restricted to
try:
    for r, t in con.execute("select reading_id, written_form_id from reading_restriction"):
        restr[r].add(t)
except sqlite3.Error:
    pass

VOICE = {}
for a_, b_ in zip("カキクケコサシスセソタチツテトハヒフヘホハヒフヘホ", "ガギグゲゴザジズゼゾダヂヅデドバビブベボパピプペポ"):
    VOICE.setdefault(a_, []).append(b_)

def voice(c):
    return VOICE.get(c, [])

def char_kana(text, parts):
    """Kana of each character of a written form; a run of 1 part is given to its first char."""
    ks = [kata(c) if is_kana(c) else None for c in text]
    span = list(range(len(text)))
    for s, l, k in parts:
        ks[s] = kata(k)
        for j in range(s + 1, s + l):
            ks[j] = ""
            span[j] = s
    return ks, span

stats = collections.Counter()
with open(src) as f, open(out, "w") as g:
    for line in f:
        r = json.loads(line)
        text, tt, ty = r["text"], r["tagged_text"], r["tagged_yomi"]
        s = tt.index("<"); e = tt.index(">") - 1
        left, rest = ty.split("<", 1); tag_y, right = rest.split(">", 1)
        natural = {norm(x) for x in r["readings"]["natural"]}
        marginal = {norm(x) for x in r["readings"]["marginal"]}
        multi = len(natural) > 1
        cands = []   # (o, matched_len, full_text, kind)
        for o in range(max(0, s - 10), s + 1):
            for n in range(e - o, min(len(text) - o, 16) + 1):
                sub = text[o:o + n]
                if sub in wf: cands.append((o, n, sub, "full"))
                for t in stems.get(sub, ()):
                    k = 0
                    while k < len(t) and o + k < len(text) and text[o + k] == t[k]: k += 1
                    if k >= len(t) - 1 and k < len(t): cands.append((o, k, t, "stem"))
        items = []
        for o, n, t, kind in cands:
            for wf_id, word in wf[t]:
                if kind == "stem" and word not in inflecting: continue   # only inflecting words lose their last kana
                for rid, rtext in readings[word]:
                    if restr.get(rid) and wf_id not in restr[rid]: continue
                    parts = furi.get((wf_id, rid))
                    if parts is None:
                        if o == s and len(t) == e - o: parts = [(0, len(t), rtext)]   # whole word, no furigana
                        else: continue
                    ks, span = char_kana(t, parts)
                    a, b = s - o, e - o
                    if span[a] != a or (b < len(t) and span[b] != b): continue   # a part crosses the tag
                    lk = norm("".join(ks[:a])); tk = norm("".join(ks[a:b])); rk = norm("".join(ks[b:n]))
                    lraw = "".join(ks[:a]); rraw = "".join(ks[b:n])
                    ctx = (norm(left) == norm(left[:max(0, len(left) - len(lraw))] + lraw)
                           and norm(tag_y + right) == norm(tag_y + rraw + right[len(rraw):]))
                    nat = tk in natural
                    voiced = False
                    if not nat and a == 0 and o > 0 and tk and voice(tk[0]):
                        nat = voiced = any(norm(v + tk[1:]) in natural for v in voice(tk[0]))
                    items.append(dict(word_id=word, form=t, reading=rtext, start=o, length=n,
                                      kind=kind + ("+rendaku" if voiced else ""),
                                      tag_kana=tk, natural=nat, marginal=tk in marginal, context=ctx or voiced))
        gold = [x for x in items if x["natural"] and (x["context"] or multi)]
        if gold:
            best = max((x["length"], x["kind"] == "full") for x in gold)
            chosen = [x for x in gold if (x["length"], x["kind"] == "full") == best]
            o, n = chosen[0]["start"], chosen[0]["length"]
            forms = {x["form"] for x in chosen}
            pool = [x for x in items if x["start"] == o and x["length"] == n]
            forms = {x["form"] for x in pool}
            words = sorted({x["word_id"] for x in pool})
            gold_pairs = sorted({(x["word_id"], x["reading"]) for x in pool if x["natural"] and (x["context"] or multi)})
            stats["matched"] += 1
            stats["multi_entry"] += len(words) > 1
            n_read = len({norm(x["reading"]) for x in pool})
            stats["ambiguous_reading"] += n_read > 1
            stats["kind_" + chosen[0]["kind"]] += 1
            g.write(json.dumps(dict(key=r["key"], category=r["reading_category"], span=[o, o + n],
                                    surface=text[o:o + n], forms=sorted(forms), candidate_words=words,
                                    candidates=sorted({(x["word_id"], x["reading"]) for x in pool}),
                                    gold=gold_pairs, n_readings=n_read), ensure_ascii=False) + "\n")
        else:
            stats["unmatched"] += 1
            stats["unmatched_" + r["reading_category"]] += 1
            stats["unmatched_any_item"] += bool(items)
            g.write(json.dumps(dict(key=r["key"], category=r["reading_category"], unmatched=True,
                                    tagged=tt, tag_yomi=tag_y,
                                    tried=[(x["form"], x["reading"], x["tag_kana"], x["context"]) for x in items][:8]),
                               ensure_ascii=False) + "\n")
for k, v in sorted(stats.items()): print(f"{k:24} {v}")
