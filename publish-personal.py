"""Prepare signed Hb2cpcDesk downloads locally. No network access."""
import argparse
import base64
import hashlib
import json
from pathlib import Path
import re
import shutil
import subprocess
import tempfile


ROOT = Path(__file__).resolve().parent
RES = ROOT / "res/personal"
KEY = Path.home() / ".hb2cpcdesk/update-ed25519.pem"


def openssl(*args):
    exe = shutil.which("openssl")
    if not exe and (git := shutil.which("git")):
        exe = Path(git).resolve().parents[1] / "mingw64/bin/openssl.exe"
    if not exe:
        raise SystemExit("OpenSSL 3 is required")
    return subprocess.check_output([exe, *args])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("package", type=Path, help="Newly built Windows x64 EXE or Linux x64 DEB")
    parser.add_argument("--notes", required=True, help="Release notes")
    args = parser.parse_args()
    version_file = RES / "version.txt"
    version = version_file.read_text().strip()
    if not re.fullmatch(r"(?:0|[1-9][0-9]{0,8})(?:\.(?:0|[1-9][0-9]{0,8})){1,2}", version):
        parser.error("Invalid version in res/personal/version.txt")
    ext = args.package.suffix.lower()
    if ext not in (".exe", ".deb"):
        parser.error("Expected an EXE or DEB")
    platform = "windows-x64" if ext == ".exe" else "linux-x64"
    # Installed copies update with the installer, the single-file EXE with a new single-file EXE.
    if ext == ".exe" and args.package.stem.lower().endswith("-setup"):
        platform += "-setup"
    if args.package.stat().st_mtime < version_file.stat().st_mtime:
        parser.error("Rebuild the package after changing version.txt")
    if not 0 < args.package.stat().st_size <= 128 * 1024 * 1024:
        parser.error("Invalid package size")
    if not 0 < len(args.notes.strip()) <= 500:
        parser.error("Release notes must contain 1 to 500 characters")
    public = openssl("pkey", "-in", KEY, "-pubout", "-outform", "DER")
    if public != bytes.fromhex("302a300506032b6570032100") + base64.b64decode((RES / "update.pub").read_text()):
        parser.error("Signing key does not match the client")

    data = args.package.read_bytes()
    payload = json.dumps(dict(version=version, platform=platform, notes=args.notes.strip(),
                              size=len(data), sha256=hashlib.sha256(data).hexdigest()), ensure_ascii=False)
    output = ROOT / "build/publish/hb2cpcdesk" / platform
    output.mkdir(parents=True, exist_ok=True)
    package = output / f"Hb2cpcDesk-{version}-{platform}{ext}"
    if package.exists() and package.read_bytes() != data:
        parser.error("Package changed. Increment version.txt and rebuild before publishing.")
    with tempfile.TemporaryDirectory(dir=output) as tmp:
        source = Path(tmp) / "payload.json"
        source.write_bytes(payload.encode())
        signature = openssl("pkeyutl", "-sign", "-rawin", "-inkey", KEY, "-in", source)
        manifest = Path(tmp) / "latest.json"
        manifest.write_bytes(json.dumps(dict(payload=payload, signature=base64.b64encode(signature).decode()),
                                        ensure_ascii=False).encode())
        if not package.exists():
            staged = Path(tmp) / package.name
            staged.write_bytes(data)
            staged.replace(package)
        manifest.replace(output / "latest.json")
    print(f"Upload first: {package}\nUpload last:  {output / 'latest.json'}")


if __name__ == "__main__":
    main()
