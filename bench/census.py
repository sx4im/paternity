"""Feeds package archives to `examples/census.rs` without unpacking them to disk.

usage: python3 -I bench/census.py ARCHIVES OUT [SHARE/SHARES] [LIMIT]

Archives are named ecosystem__name@version.tgz. Packages whose names start with the same
word count as one family, so forty @babel packages do not make a name look common.
Small apps from GitHub are named app__owner@repository.tgz. All of one owner are a family.
What generators put into a new project (templates.txt) is named tpl__name.tgz and counts eight times.
Packages listed in held-out.txt are left out.
"""
import os, re, struct, subprocess, sys, tarfile, zipfile, zlib

archives, out = sys.argv[1], sys.argv[2]
share, shares = map(int, (sys.argv[3] if len(sys.argv) > 3 else "0/1").split("/"))
limit = int(sys.argv[4]) if len(sys.argv) > 4 else 10**9
tool = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "target/release/examples/census")
LINES = 400
TEMPLATE = re.compile(r"\.(tt|tmpl|eex|ejs|hbs|j2|template)$|(?<=\.py)-tpl$")
SKIP = re.compile(r"\.(png|jpe?g|gif|svg|ico|pdf|zip|gz|tgz|bz2|xz|jar|exe|dll|so|a|lib|dylib|node|wasm|map|woff2?|ttf|otf|eot|mp[34]|webp|bin|dat|db|json|ya?ml|lock|csv|xml|snap)$", re.I)


def held_out():
    here = os.path.dirname(os.path.abspath(__file__))
    with open(os.path.join(here, "held-out.txt")) as f:
        names = [re.escape(x.strip()).replace(r"\*", ".*") for x in f if x.strip() and not x.startswith("#")]
    return re.compile(r"(?!tpl)[a-z]+__(%s)(@[^@]*)?\.(tgz|zip)" % "|".join(names), re.I)


def family(name):
    if name.startswith("app__"):
        return name.split("@")[0].lower()
    if name.startswith("tpl__"):
        return name
    name = re.sub(r"\.(tgz|zip)$", "", name.split("__", 1)[1]).lstrip("@").lower()
    return re.split(r"[-_.+@/]", name)[0]


def members(path):
    if path.endswith(".zip"):
        with zipfile.ZipFile(path) as z:
            for i in z.infolist():
                if not i.is_dir() and i.file_size <= 1_500_000 and not SKIP.search(i.filename):
                    yield i.filename, z.read(i)
        return
    with tarfile.open(path, "r|gz") as t:
        for m in t:
            if m.isfile() and m.size <= 1_500_000 and not SKIP.search(m.name):
                yield m.name, t.extractfile(m).read()


groups, hidden = {}, held_out()
for f in sorted(os.listdir(archives)):
    if not hidden.fullmatch(f):
        groups.setdefault(family(f), []).append(f)
mine = [g for g in sorted(groups) if zlib.crc32(g.encode()) % shares == share][:limit]
files = failed = 0
with open(out, "wb") as sink:
    child = subprocess.Popen([tool], stdin=subprocess.PIPE, stdout=sink)
    pipe = child.stdin
    for g in [g for g in mine for _ in range(8 if g.startswith("tpl__") else 1)]:
        pipe.write(b"G")
        for f in groups[g]:
            try:
                for name, data in members(os.path.join(archives, f)):
                    # What generators write is short, except for the settings of webpack. A long file in an app is
                    # often a copy of a library, and a library is no less rare because many copy it.
                    if f.startswith(("app__", "tpl__")) and data.count(b"\n") > LINES and ".config." not in name:
                        continue
                    # Drop the "package/" or "name-1.2/" that every archive starts with.
                    path = name.split("/", 1)[-1]
                    if g.startswith("tpl__"):
                        # `dist/templates/app/page.tsx.ejs` becomes `app/page.tsx` in the new project.
                        path = TEMPLATE.sub("", path.split("templates/")[-1])
                    path = path.encode("utf-8", "replace")
                    pipe.write(b"F" + struct.pack("<I", len(path)) + path + struct.pack("<I", len(data)) + data)
                    files += 1
            except (tarfile.TarError, zipfile.BadZipFile, EOFError, OSError, zlib.error) as e:
                failed += 1
                print("skipped", f, e, file=sys.stderr)
    pipe.write(b"Z")
    pipe.close()
    code = child.wait()
print(f"share {share}/{shares}: {len(mine)} families, {files} files, {failed} archives failed, exit {code}", file=sys.stderr)
sys.exit(code)
