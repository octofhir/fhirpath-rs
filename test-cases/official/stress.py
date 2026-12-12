"""Run the HL7 stress group with one heap-bounded test-coverage process per case."""
import argparse
import collections
import json
import os
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parent
TIMEOUT = 2
STATUS = {0: "passed", 10: "mismatch", 11: "error", 12: "skipped"}


def run_case(worker, version, name, max_items=None, max_string_bytes=None):
    command = [worker, "--official", version, "--stress-case", name]
    if max_items is not None:
        command += ["--max-items", str(max_items)]
    if max_string_bytes is not None:
        command += ["--max-string-bytes", str(max_string_bytes)]
    try:
        result = subprocess.run(
            command, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE,
            timeout=TIMEOUT,
            env={**os.environ, "TOKIO_WORKER_THREADS": "1", "FHIRPATH_TEST_TIMEOUT_MS": "10000"},
        )
    except subprocess.TimeoutExpired:
        return "timeout"
    if result.returncode == 11 and b"FP0064:" in result.stderr:
        return "item limit"
    if result.returncode == 11 and b"FP0065:" in result.stderr:
        return "string limit"
    if result.returncode in STATUS:
        return STATUS[result.returncode]
    if b"memory allocation of" in result.stderr:
        return "heap limit"
    if b"stack overflow" in result.stderr:
        return "stack overflow"
    if result.returncode == 1:
        raise RuntimeError(result.stderr.decode(errors="replace")[:500])
    return f"abnormal exit {result.returncode}"


def main(worker, cases=(), max_items=None, max_string_bytes=None):
    if sys.platform != "win32":
        import resource
        resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
    if cases:
        # Targeted runs are diagnostic only. Never overwrite full results.
        for version in ("r5", "r6"):
            for name in cases:
                outcome = run_case(worker, version, name, max_items, max_string_bytes)
                print(version, name, outcome, flush=True)
        return
    lines = [
        "# Isolated HL7 stress results", "",
        "Run `just test-official-stress` from the workspace root. Each case starts a",
        f"fresh debug worker with a 128 MiB Rust heap cap and a {TIMEOUT} s wall timeout",
        "including startup. The heap limit excludes stacks and native allocations.",
        "Timed out or aborted workers never count as passes. A mismatch indicates",
        "the ordinary test runner disagreed with the recorded expectation, even",
        "where HL7 also allows a different resource limit. These results are",
        "separate from the standard conformance run.", "",
    ]
    rows = {}
    for version in ("r5", "r6"):
        suite = json.loads((ROOT / version / "hacker.json").read_text())
        counts = collections.Counter()
        for test in suite["tests"]:
            name = test["name"]
            outcome = run_case(worker, version, name)
            rows.setdefault(name, {})[version] = outcome
            counts[outcome] += 1
            print(version, name, outcome, flush=True)
        lines += [f"## {version.upper()} ({sum(counts.values())} cases)", "",
                  f"Source `{suite['source']}`", ""]
        lines += [f"- {status} — {counts[status]}" for status in sorted(counts)]
        lines.append("")
    lines += ["## Individual results", "", "| Case | R5 | R6 |", "|---|---|---|"]
    for name, row in rows.items():
        lines.append(f"| `{name}` | {row.get('r5', '—')} | {row.get('r6', '—')} |")
    (ROOT / "STRESS.md").write_text("\n".join(lines) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("worker", type=Path)
    parser.add_argument("--case", dest="cases", action="append", default=[])
    parser.add_argument("--max-items", type=int)
    parser.add_argument("--max-string-bytes", type=int)
    args = parser.parse_args()
    if args.max_items is not None and (not args.cases or args.max_items < 0):
        parser.error("--max-items requires --case and a nonnegative limit")
    if args.max_string_bytes is not None and (not args.cases or args.max_string_bytes < 0):
        parser.error("--max-string-bytes requires --case and a nonnegative limit")
    main(args.worker.resolve(strict=True), args.cases, args.max_items, args.max_string_bytes)
