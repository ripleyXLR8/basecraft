"""Appends to LICENSE the licence texts of the crates BaseCraft is built with.
The release workflow runs it before packaging; not to be committed."""
import json, subprocess
from pathlib import Path

NAMES = ("licen", "copying", "notice", "copyright", "unlicense", "ofl", "ufl")
meta = json.loads(subprocess.check_output(["cargo", "metadata", "--format-version", "1", "--locked"]))
texts, missing = {}, []
for p in sorted(meta["packages"], key=lambda p: (p["name"], p["version"])):
    if p["source"] is None:
        continue
    name = f'{p["name"]} {p["version"]} ({p["license"] or p["license_file"]})'
    root = Path(p["manifest_path"]).parent
    files = [f for d in (root, root / "fonts") if d.is_dir() for f in sorted(d.iterdir())
             if f.is_file() and f.name.lower().startswith(NAMES)]
    # Font licences are named after the font (egui's default fonts).
    files += sorted((root / "fonts").glob("*.txt")) if (root / "fonts").is_dir() else []
    for f in dict.fromkeys(files):
        texts.setdefault(f.read_text("utf-8", "replace").strip().replace("\r\n", "\n"), []).append(name)
    if not files:
        missing.append(f'{name} {p["repository"] or ""}'.strip())
assert len(texts) > 50, "licence files not found"
out = ["", "", "=" * 78, "BaseCraft is built with the following third-party crates.", "=" * 78]
for text, names in texts.items():
    out += ["", "-" * 78, *dict.fromkeys(names), "-" * 78, text]
out += ["", "-" * 78, "Crates whose package holds no licence file (licence and source):", "-" * 78, *missing, ""]
with open("LICENSE", "a", encoding="utf-8", newline="\n") as f:
    f.write("\n".join(out))
print(len(texts), "texts,", len(missing), "crates without one")
