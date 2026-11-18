"""Read every JKYB-Parakeet sentence with Sudachi (full dictionary, mode C)."""
import json, sys
from sudachipy import Dictionary, SplitMode

src, out = sys.argv[1], sys.argv[2]
tok = Dictionary(dict="full").create()
with open(src) as f, open(out, "w") as g:
    for line in f:
        row = json.loads(line)
        parts = []
        for m in tok.tokenize(row["text"], SplitMode.C):
            pos = m.part_of_speech()
            r = m.reading_form()
            if pos[0] == "助詞" and m.surface() == "は":
                r = "ワ"
            elif pos[0] == "助詞" and m.surface() == "へ":
                r = "エ"
            elif pos[0] in ("補助記号", "空白"):
                r = m.surface()
            parts.append(r)
        g.write(json.dumps({"key": row["key"], "yomi": "".join(parts)}, ensure_ascii=False) + "\n")
