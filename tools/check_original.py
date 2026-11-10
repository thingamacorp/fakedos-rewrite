"""Fail closed before using the version-specific addresses in recovery tools."""
import hashlib
from pathlib import Path

EXPECTED="987ecefa4245af103b675a1567fed9868eb019b00d0b906acedac29ad38c00a0"


def check(path:Path):
    actual=hashlib.sha256(path.read_bytes()).hexdigest()
    if actual!=EXPECTED:
        raise ValueError(f"Unsupported FakeDOS executable SHA256 {actual}. Recovery addresses target {EXPECTED}; re-map addresses before proceeding.")


if __name__=="__main__":
    check(Path("research/local/fakedos-original/FakeDOS/FakeDOS.app/Contents/MacOS/FakeDOS"))
    print("Original executable fingerprint verified")
