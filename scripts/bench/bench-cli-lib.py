"""The command line of bench-report.py: strict, so --help and a typo never run the default."""

from __future__ import annotations

import argparse

FLAGS = {
    "--check": "fail when anything is stale",
    "--print": "print the results block",
    "--corpus": "print the corpus list",
    "--budgets": "print the budget table",
    "--gates": "print the cold page targets",
    "--regress": "refuse a regression",
    "--self-test": "run the self-test",
}


def parser() -> argparse.ArgumentParser:
    ap = argparse.ArgumentParser(prog="bench-report.py", description="Publish tests/bench/results.")
    one = ap.add_mutually_exclusive_group()
    for flag, text in FLAGS.items():
        one.add_argument(flag, action="store_true", help=text)
    one.add_argument("--normalize", metavar="F", help="rewrite one result file")
    ap.add_argument("--against", metavar="RUN", help="with --regress: the run to compare to")
    return ap
