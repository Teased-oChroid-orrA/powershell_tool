#!/usr/bin/env python3
"""The WebView2 Fixed Version runtime the Windows release ships beside app-tui.exe (pin: webview2-runtime.json).

    fetch --out DIR   download the pinned cab from Microsoft, check its SHA-256, expand it into DIR (Windows only)
    versions          the versions Microsoft's download page offers today
    pin VERSION       download VERSION and write its size and SHA-256 into the pin (review the diff)

The runtime's licence (licenses/webview2-runtime-LICENSE.txt) requires the runtime to come from Microsoft and forbids
handing out its download addresses, so none is stored or printed here: the address is looked up on Microsoft's page.
Running `fetch` or `pin` downloads the runtime under that licence. Standard library only.
"""
import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
import urllib.request
from pathlib import Path

PIN = Path(__file__).with_name("webview2-runtime.json")
PAGE = "https://developer.microsoft.com/en-us/microsoft-edge/webview2/"
CAB = re.compile(
    r"https://msedge\.sf\.dl\.delivery\.mp\.microsoft\.com/filestreamingservice/files/[0-9a-fA-F-]+/"
    r"Microsoft\.WebView2\.FixedVersionRuntime\.([0-9]+(?:\.[0-9]+){3})\.(x64|x86|arm64)\.cab"
)


def folder_name(version, arch):
    return f"Microsoft.WebView2.FixedVersionRuntime.{version}.{arch}"


def offered(page):
    """{(version, arch): address} from the download page's text."""
    return {(m.group(1), m.group(2)): m.group(0) for m in CAB.finditer(page.replace("\\u002F", "/"))}


def open_url(url):
    return urllib.request.urlopen(urllib.request.Request(url, headers={"User-Agent": "toolbench-release"}), timeout=120)


def page_offers():
    with open_url(PAGE) as reply:
        found = offered(reply.read().decode("utf-8", "replace"))
    if not found:
        sys.exit("Microsoft's WebView2 download page lists no Fixed Version cab. Its layout may have changed.")
    return found


def address(version, arch):
    found = page_offers()
    if (version, arch) not in found:
        versions = ", ".join(sorted({v for v, a in found if a == arch}))
        sys.exit(f"Microsoft no longer offers {version} ({arch}). Offered: {versions}. Update the pin (docs/webview2-runtime.md).")
    return found[version, arch]


def download(version, arch, to):
    """Write the cab to `to`; return (size, sha256)."""
    digest, size = hashlib.sha256(), 0
    with open_url(address(version, arch)) as reply, open(to, "wb") as out:
        while chunk := reply.read(1 << 20):
            out.write(chunk)
            digest.update(chunk)
            size += len(chunk)
    return size, digest.hexdigest()


def check(pin, size, sha256):
    if (size, sha256) != (pin["size"], pin["sha256"].lower()):
        sys.exit(f"The download does not match the pin.\n  pinned: {pin['size']} bytes, sha256 {pin['sha256'] or '(none)'}\n  got:    {size} bytes, sha256 {sha256}")


def fetch(out):
    if os.name != "nt":
        sys.exit("fetch expands a .cab with Windows' expand.exe; run it on Windows.")
    pin = json.loads(PIN.read_text())
    out.mkdir(parents=True, exist_ok=True)
    folder = out / folder_name(pin["version"], pin["arch"])
    if folder.exists():
        sys.exit(f"{folder} already exists.")
    with tempfile.TemporaryDirectory() as work:
        cab = Path(work) / f"{folder.name}.cab"
        check(pin, *download(pin["version"], pin["arch"], cab))
        # expand.exe, not Explorer or tar: Microsoft warns that other tools may not keep the folder structure.
        tool = Path(os.environ["SystemRoot"]) / "System32" / "expand.exe"
        done = subprocess.run([str(tool), "-F:*", str(cab), str(out)], capture_output=True, text=True, errors="replace")
        if done.returncode != 0:
            sys.exit(f"expand.exe failed ({done.returncode}): {(done.stdout + done.stderr)[-2000:]}")
    if not (folder / "msedgewebview2.exe").is_file():
        sys.exit(f"The cab did not expand to {folder.name}\\msedgewebview2.exe.")
    files = [p for p in folder.rglob("*") if p.is_file()]
    print(f"{folder.name}: {len(files)} files, {sum(p.stat().st_size for p in files)} bytes expanded, cab {pin['size']} bytes")


def versions():
    for version, arch in sorted(page_offers()):
        print(version, arch)


def repin(version):
    pin = json.loads(PIN.read_text())
    with tempfile.TemporaryDirectory() as work:
        size, sha256 = download(version, pin["arch"], Path(work) / "runtime.cab")
    PIN.write_text(json.dumps({**pin, "version": version, "size": size, "sha256": sha256}, indent=2) + "\n")
    print(f"pinned {version}: {size} bytes, sha256 {sha256}")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("fetch").add_argument("--out", type=Path, required=True)
    commands.add_parser("versions")
    commands.add_parser("pin").add_argument("version")
    args = parser.parse_args()
    if args.command == "fetch":
        fetch(args.out)
    elif args.command == "versions":
        versions()
    else:
        repin(args.version)


if __name__ == "__main__":
    main()
