import argparse
import hashlib
import mmap
from pathlib import Path

import brotli


def check_package(bundle: Path, executable: Path, blob_path: Path, entrypoint: str = 'rustdesk.exe') -> int:
    blob = blob_path.read_bytes()
    if blob[:8] != b'rustdesk':
        raise ValueError('Invalid portable package header')
    offset = 8
    entries = set()
    while blob[offset:offset + 8] != b'rustdesk':
        size = int.from_bytes(blob[offset:offset + 4], 'big')
        offset += 4
        name = blob[offset:offset + size].decode().replace('\\', '/').removeprefix('./')
        offset += size
        if not name or Path(name).is_absolute() or '..' in Path(name).parts or name in entries:
            raise ValueError(f'Invalid portable package path: {name}')
        size = int.from_bytes(blob[offset:offset + 4], 'big')
        offset += 4
        content = brotli.decompress(blob[offset:offset + size])
        offset += size
        checksum = blob[offset:offset + 32].decode()
        offset += 32
        if hashlib.md5(content).hexdigest() != checksum or (bundle / name).read_bytes() != content:
            raise ValueError(f'Portable package contents differ: {name}')
        entries.add(name)
    if blob[offset + 8:].decode().replace('\\', '/') != f'./{entrypoint}' or entrypoint not in entries:
        raise ValueError('Unexpected portable entrypoint')
    files = {p.relative_to(bundle).as_posix() for p in bundle.rglob('*') if p.is_file()}
    if entries != files:
        raise ValueError('Portable package file list differs from the staged bundle')
    with executable.open('rb') as file, mmap.mmap(file.fileno(), 0, access=mmap.ACCESS_READ) as data:
        if data.find(blob) < 0:
            raise ValueError('Portable executable does not contain the staged package')
    return len(entries)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description='Verify single-file contents before deleting old personal builds')
    parser.add_argument('bundle', type=Path)
    parser.add_argument('executable', type=Path)
    parser.add_argument('blob', type=Path)
    parser.add_argument('--entrypoint', default='rustdesk.exe')
    args = parser.parse_args()
    print(f'Verified {check_package(args.bundle, args.executable, args.blob, args.entrypoint)} portable files')
