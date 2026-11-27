import argparse
import os
import sys
import time


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--pid-file", required=True)
    parser.add_argument("--log-file", required=True)
    parser.add_argument("--exit-after", type=float, default=0)
    args = parser.parse_args()

    with open(args.pid_file, "w", encoding="utf-8") as handle:
        handle.write(str(os.getpid()))
        handle.flush()

    with open(args.log_file, "a", encoding="utf-8") as log:
        log.write(f"start pid={os.getpid()}\n")
        log.flush()

    if args.exit_after > 0:
        time.sleep(args.exit_after)
        with open(args.log_file, "a", encoding="utf-8") as log:
            log.write(f"exit-after pid={os.getpid()}\n")
        return 2

    # Keep running until the host writes "shutdown" or the process is killed.
    # EOF on stdin is intentionally ignored so the job-object test measures
    # process-tree kill behavior, not stdin closure.
    while True:
        line = sys.stdin.readline()
        if line.strip() == "shutdown":
            with open(args.log_file, "a", encoding="utf-8") as log:
                log.write(f"shutdown pid={os.getpid()}\n")
            return 0
        time.sleep(0.2)


if __name__ == "__main__":
    raise SystemExit(main())
