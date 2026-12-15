"""Generate VIce Appearance, Statistics, World or Completion practice fixtures."""

import argparse
from importlib import import_module
from pathlib import Path


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("example", choices=("appearance", "stats", "world", "completion"))
    parser.add_argument("output_directory", type=Path)
    parser.add_argument("--print-oracle-digests", action="store_true")
    args = parser.parse_args()
    example = import_module(f"{args.example}_example")
    args.output_directory.mkdir(parents=True, exist_ok=True)
    (args.output_directory / f"{args.example}-story.jsav").write_bytes(example.fixture())
    if args.print_oracle_digests:
        for name, digest in example.oracle_digests():
            print(f"{name} {digest}")


if __name__ == "__main__":
    main()
