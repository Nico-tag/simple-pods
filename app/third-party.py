#!/usr/bin/env python3
"""Writes THIRD-PARTY.txt: every library inside the program, with its licence text. The licences ask
for that when the program is given to others. Run it before a release, with cargo and `npm install`
done: python3 third-party.py"""

import hashlib, json, pathlib, re, subprocess

here = pathlib.Path(__file__).parent
TARGETS = ["aarch64-pc-windows-msvc", "x86_64-pc-windows-msvc"]


def run(*a):
    return subprocess.run(a, cwd=here, capture_output=True, text=True, check=True).stdout


def texts(folder, start=""):
    names = [f for f in sorted(folder.iterdir()) if re.match(rf"(?i){start}(licen[sc]e|copying|unlicense|notice|copyright)", f.name)]
    return [f.read_text("utf8", "replace").strip() for f in names if f.is_file()]


def standard(name, licence, authors):
    """For the few packages that forgot to include their text."""
    who = "Copyright (c) " + (", ".join(re.sub(r" <.*?>", "", a) for a in authors) or f"the authors of {name}")
    if licence == "MIT":
        mit = "Permission is hereby granted" + (here / "ui/node_modules/@tauri-apps/api/LICENSE-MIT").read_text("utf8").split("Permission is hereby granted")[1]
        return [f"MIT License\n\n{who}\n\n{mit.strip()}"]
    return []


parts = {}
for target in TARGETS:
    known = {(p["name"], p["version"]): p for p in json.loads(run("cargo", "metadata", "--format-version", "1", "--filter-platform", target))["packages"]}
    tree = run("cargo", "tree", "--workspace", "-e", "normal", "--target", target, "--prefix", "none", "-f", "{p}")
    for line in filter(str.strip, tree.splitlines()):
        name, version = line.split()[:2]
        p = known[name, version[1:]]
        # Without a source it is our own.
        if p["source"]:
            found = texts(pathlib.Path(p["manifest_path"]).parent)
            parts[name, version[1:]] = (p["license"] or "see its text", p["repository"] or "", found or standard(name, p["license"], p["authors"]))

# The same licence and the same project as another package that has the text.
for name, twin in [("alloc-stdlib", "alloc-no-stdlib"), ("selectors", "cssparser")]:
    text = next(t for (n, _), (_, _, t) in parts.items() if n == twin)
    for key in [k for k in parts if k[0] == name and not parts[k][2]]:
        parts[key] = (*parts[key][:2], text)

api = here / "ui/node_modules/@tauri-apps/api"
info = json.loads((api / "package.json").read_text())
parts[info["name"], info["version"]] = (info["license"], "https://github.com/tauri-apps/tauri", texts(api))
# Microsoft's loader for WebView2 is linked into the program. Text from the package
# Microsoft.Web.WebView2 1.0.3800.47, whose files are the ones that webview2-com-sys contains.
parts["WebView2Loader", "1.0.3800.47"] = ("BSD-3-Clause", "https://www.nuget.org/packages/Microsoft.Web.WebView2", texts(here / "ui/public/licenses", "WebView2-"))
parts["Inter (typeface)", "4"] = ("OFL-1.1", "https://github.com/rsms/inter", [(here / "ui/public/licenses/Inter-OFL.txt").read_text("utf8").strip()])

numbers, order, without = {}, [], []
lines = []
for (name, version), (licence, home, found) in sorted(parts.items(), key=lambda p: p[0][0].lower()):
    which = []
    for t in found:
        key = hashlib.sha256(re.sub(r"\s+", " ", t).encode()).digest()
        if key not in numbers:
            numbers[key] = len(numbers) + 1
            order.append(t)
        which.append(numbers[key])
    if not which:
        without.append(f"{name} {version}")
    lines.append(f"{name} {version}  |  {licence}  |  {home}  |  " + (", ".join(f"text {n}" for n in which) or "no text in the package"))

out = [
    "Libraries inside this program, their licences and where they come from.",
    "Libraries under MPL-2.0 are used unchanged; their source is at the address given.",
    "",
    *lines,
]
for n, t in enumerate(order, 1):
    out += ["", "=" * 100, f"text {n}", "=" * 100, "", t]
(here / "THIRD-PARTY.txt").write_text("\n".join(out) + "\n", "utf8")
print(f"{len(parts)} libraries, {len(order)} texts; without a text of their own: {', '.join(without) or 'none'}")
