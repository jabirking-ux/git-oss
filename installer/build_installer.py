"""Build git-oss-setup.exe using Simple-Installer (https://github.com/igorir3/Simple-Installer)."""

from pathlib import Path
import hashlib
import os
import shutil
import struct
import subprocess
import tarfile
import zstandard as zstd

ROOT = Path(__file__).resolve().parent.parent
INSTALLER_DIR = Path(__file__).resolve().parent
SIMPLE_INSTALLER_DIR = INSTALLER_DIR / "Simple-Installer"
DIST_DIR = INSTALLER_DIR / "dist"
ASSETS_DIR = INSTALLER_DIR / "assets"

# 1. Build git-oss release binary
subprocess.run(["cargo", "build", "--release", "--bin", "git-oss"], cwd=ROOT, check=True)

# 2. Stage distribution files
if DIST_DIR.exists():
    shutil.rmtree(DIST_DIR)
DIST_DIR.mkdir(parents=True)
shutil.copyfile(ROOT / "target" / "release" / "git-oss.exe", DIST_DIR / "git-oss.exe")
for doc in ["README.md", "LICENSE-MIT", "LICENSE-APACHE"]:
    shutil.copyfile(ROOT / doc, DIST_DIR / doc)

# 3. Create payload.tar.zst and manifest.txt
ASSETS_DIR.mkdir(parents=True, exist_ok=True)
archive_path = ASSETS_DIR / "payload.tar.zst"
manifest_path = ASSETS_DIR / "manifest.txt"

files = sorted(p for p in DIST_DIR.rglob("*") if p.is_file() and not p.is_symlink())
with manifest_path.open("w", encoding="utf-8", newline="\n") as manifest:
    with archive_path.open("wb") as output:
        compressor = zstd.ZstdCompressor(level=12)
        with compressor.stream_writer(output) as compressed:
            with tarfile.open(fileobj=compressed, mode="w|") as archive:
                for file in files:
                    relative = file.relative_to(DIST_DIR).as_posix()
                    hasher = hashlib.sha256()
                    with file.open("rb") as source:
                        for chunk in iter(lambda: source.read(65536), b""):
                            hasher.update(chunk)
                    manifest.write(f"{hasher.hexdigest()}\t{relative}\n")
                    archive.add(file, arcname=relative, recursive=False)

# 4. Build Simple-Installer with APP_NAME=GPT oss
env = os.environ.copy()
env["APP_NAME"] = "GPT oss"
subprocess.run(["cargo", "build", "--release"], cwd=SIMPLE_INSTALLER_DIR, env=env, check=True)

# 5. Assemble git-oss-setup.exe
exe = SIMPLE_INSTALLER_DIR / "target" / "release" / "Simple-Installer.exe"
output_exe = INSTALLER_DIR / "git-oss-setup.exe"
shutil.copyfile(exe, output_exe)

with output_exe.open("ab") as dst:
    with archive_path.open("rb") as src:
        shutil.copyfileobj(src, dst, length=1024 * 1024)
    manifest_data = manifest_path.read_bytes()
    dst.write(manifest_data)
    dst.write(struct.pack("<QQ8s", archive_path.stat().st_size, len(manifest_data), b"RUSTINST"))

print(f"Built {output_exe}")
