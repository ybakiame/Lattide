"""Package a locked Windows x64 build from a checkout, without user state."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
from zipfile import ZIP_DEFLATED, ZipFile

TARGET = "x86_64-pc-windows-msvc"
PROGRAMS = {"lattide", "lattidectl", "lattide-settings", "lattide-ext", "lattide-tsx"}


def notices(packages):
    """Group identical license texts. Include build and test dependencies conservatively."""
    index, texts = [], {}
    for pkg in sorted(packages, key=lambda p: (p["name"], p["version"])):
        if not pkg["source"]:
            continue
        name = f'{pkg["name"]} {pkg["version"]}'
        index.append(f'{name}    {pkg["license"] or pkg["license_file"]}')
        root = Path(pkg["manifest_path"]).parent
        paths = [p for p in root.iterdir() if p.is_file() and
                 p.name.lower().startswith(("license", "licence", "copying", "notice"))]
        if pkg["license_file"]:
            paths.append(root / pkg["license_file"])
        if pkg["name"] in ("quickjs-jit-sys", "rquickjs-sys"):
            paths.append(root / "quickjs/LICENSE")
        if pkg["name"] == "quickjs-jit-sys":
            paths.append(root / "vendor/wasi-libc/NOTICE.md")
        for path in sorted(set(paths)):
            body = path.read_text(encoding="utf-8-sig").strip()
            texts.setdefault(body, []).append(f"{name} ({path.name})")
    parts = ["Cargo dependency inventory (including build and test dependencies)",
             "\n".join(index), Path("tools/third-party-notices.txt").read_text(encoding="utf-8")]
    for body, sources in texts.items():
        parts.extend(("\n".join(sources), body))
    return "\n\n".join(parts) + "\n"


def release_notes(version):
    changelog = Path("CHANGELOG.md").read_text(encoding="utf-8")
    title, _, body = changelog.split("\n## ", 1)[1].partition("\n")
    if title != version:
        raise ValueError("The first changelog entry must match the release version")
    base = f"https://github.com/ybakiame/Lattide/blob/v{version}/"
    return re.sub(r"\]\((?!https?://)", "](" + base, body.split("\n## ", 1)[0].strip()) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("version")
    parser.add_argument("--bin", type=Path, default=Path("target") / TARGET / "release")
    parser.add_argument("--out", type=Path, default=Path("dist"))
    args = parser.parse_args()
    if not re.fullmatch(r"\d+\.\d+\.\d+(-rc\.[1-9]\d*)?", args.version):
        parser.error("Expected X.Y.Z or X.Y.Z-rc.N")
    meta = json.loads(subprocess.check_output([
        "cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", TARGET
    ]))
    members = [p for p in meta["packages"] if p["id"] in meta["workspace_members"]]
    if {p["version"] for p in members} != {args.version}:
        parser.error("Release version does not match workspace members")
    bins = {t["name"] for p in members for t in p["targets"] if "bin" in t["kind"]}
    if bins != PROGRAMS:
        parser.error(f"Review the distribution manifest for {bins}")
    notes = release_notes(args.version)
    args.out.mkdir(parents=True, exist_ok=True)
    archive = args.out / f"Lattide-{args.version}-windows-x64.zip"
    with ZipFile(archive, "w", ZIP_DEFLATED, compresslevel=9) as bundle:
        for name in sorted(PROGRAMS):
            bundle.write(args.bin / f"{name}.exe", f"{name}.exe")
        bundle.write("LICENSE")
        bundle.write("vendor/nsh-ui/LICENSE", "licenses/nsh-ui-LICENSE")
        bundle.write("vendor/nsh-ui/NOTICE", "licenses/nsh-ui-NOTICE")
        bundle.write("docs/widgets/licenses.md", "licenses/QuickJS.md")
        bundle.writestr("licenses/third-party.txt", notices(meta["packages"]))
        readme = Path("tools/portable-readme.txt").read_text(encoding="utf-8")
        bundle.writestr("README.txt", readme.replace("@VERSION@", args.version))
        bundle.write("docs/widgets/focus.toml", "examples/focus.toml")
        examples = subprocess.check_output([
            "git", "ls-files", "-z", "--", "docs/widgets/pulse", "tools/extension/examples"
        ]).decode().split("\0")
        for path in filter(None, examples):
            relative = path.removeprefix("docs/widgets/").removeprefix("tools/extension/examples/")
            bundle.write(path, "examples/" + relative)
    digest = hashlib.sha256(archive.read_bytes()).hexdigest()
    archive.with_suffix(".zip.sha256").write_text(
        f"{digest}  {archive.name}\n", encoding="ascii", newline="\n")
    (args.out / "release-notes.md").write_text(notes, encoding="utf-8")
    print(archive, digest)


if __name__ == "__main__":
    main()
