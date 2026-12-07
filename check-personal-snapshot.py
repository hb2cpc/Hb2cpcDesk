import argparse
from pathlib import Path
import re


def check_snapshot(bundle: Path) -> str:
    snapshot = (bundle / 'data/app.so').read_bytes()
    # Dart snapshot headers contain magic, length, kind, and a 32-byte version.
    versions = set(re.findall(rb'\xf5\xf5\xdc\xdc.{16}([0-9a-f]{32})', snapshot, re.DOTALL))
    if len(versions) != 1:
        raise ValueError('Expected one Dart snapshot version in data/app.so')
    version = next(iter(versions))
    if version not in (bundle / 'flutter_windows.dll').read_bytes():
        raise ValueError(f'Dart snapshot {version.decode()} does not match flutter_windows.dll')
    return version.decode()


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description='Check the personal bundle Dart snapshot compatibility')
    parser.add_argument('bundle', type=Path)
    args = parser.parse_args()
    try:
        print(f'Dart snapshot matches the Flutter engine: {check_snapshot(args.bundle)}')
    except (OSError, ValueError) as error:
        parser.exit(1, f'{error}\n')
