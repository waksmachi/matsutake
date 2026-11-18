"""Download the subtitle files of a Jimaku entry (https://jimaku.cc).

usage (from tools/bundler):
  .venv/bin/python -m bundler.jimaku ENTRY_ID MATCH [--out DIR] [--env PATH]

Downloads only the files whose names match the regular expression MATCH; an entry often holds
the same episodes several times over. Needs JIMAKU_API_KEY in the .env of the repository.
Files land in sources/jimaku/ENTRY_ID/,
with entry.json and files.json beside them; files already there with the right size are skipped.
"""
import argparse
import json
import os
import re
import time
import urllib.parse
import urllib.request

API = "https://jimaku.cc/api"
HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
REPO = os.path.abspath(os.path.join(HERE, "..", ".."))


def key(env):
    for line in open(env):
        k, _, v = line.strip().partition("=")
        if k == "JIMAKU_API_KEY" and v:
            return v.strip().strip('"').strip("'")
    raise SystemExit(f"no JIMAKU_API_KEY in {env}")


class Client:
    def __init__(self, api_key):
        self.headers = {"Authorization": api_key, "User-Agent": "matsutake-bundler"}

    def get(self, url):
        while True:
            req = urllib.request.Request(url, headers=self.headers)
            try:
                with urllib.request.urlopen(req, timeout=60) as r:
                    body = r.read()
                    if r.headers.get("x-ratelimit-remaining") == "0":
                        time.sleep(float(r.headers.get("x-ratelimit-reset-after") or 1) + 0.5)
                    return body
            except urllib.error.HTTPError as e:
                if e.code != 429:
                    raise
                wait = float(e.headers.get("x-ratelimit-reset-after") or e.headers.get("retry-after") or 5)
                print(f"rate limited; waiting {wait:.0f}s")
                time.sleep(wait + 0.5)

    def json(self, path):
        return json.loads(self.get(API + path))


def fetch(entry, out, client, match):
    os.makedirs(out, exist_ok=True)
    meta = client.json(f"/entries/{entry}")
    files = client.json(f"/entries/{entry}/files")
    json.dump(meta, open(os.path.join(out, "entry.json"), "w"), ensure_ascii=False, indent=1)
    json.dump(files, open(os.path.join(out, "files.json"), "w"), ensure_ascii=False, indent=1)
    wanted = [f for f in files if re.search(match, f["name"])]
    print(f"{len(wanted)} of {len(files)} files match {match!r}:")
    for f in wanted:
        print("  " + f["name"])
    got = skipped = 0
    for f in wanted:
        name = os.path.basename(f["name"])
        dest = os.path.join(out, name)
        if os.path.exists(dest) and os.path.getsize(dest) == f["size"]:
            skipped += 1
            continue
        parts = urllib.parse.urlsplit(f["url"])
        url = urllib.parse.urlunsplit(parts._replace(path=urllib.parse.quote(urllib.parse.unquote(parts.path))))
        data = client.get(url)
        open(dest, "wb").write(data)
        got += 1
        if len(data) != f["size"]:
            print(f"size differs: {name} ({len(data)} bytes, listed {f['size']})")
    print(f"{meta['name']}: {got} downloaded, {skipped} already there, in {out}")


def main(argv=None):
    ap = argparse.ArgumentParser(prog="bundler.jimaku")
    ap.add_argument("entry", type=int)
    ap.add_argument("match", help="a regular expression the file names to download must match")
    ap.add_argument("--out")
    ap.add_argument("--env", default=os.path.join(REPO, ".env"))
    a = ap.parse_args(argv)
    fetch(a.entry, a.out or os.path.join(HERE, "sources", "jimaku", str(a.entry)), Client(key(a.env)), a.match)


if __name__ == "__main__":
    main()
