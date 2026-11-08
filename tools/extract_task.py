#!/usr/bin/env python3
"""Extract one task section from tasks/P*.md into a standalone file.

Interim helper until the orchestrator (task P0-13) exists.

Usage:
    python3 tools/extract_task.py P0-01            # writes .orchestrate/P0-01/task.md, prints its path
    python3 tools/extract_task.py P0-01 --print    # prints the section to stdout
"""
from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def find_section(task_id: str) -> str:
    phase = task_id.split("-")[0]
    path = ROOT / "tasks" / f"{phase}.md"
    if not path.exists():
        sys.exit(f"no task file {path}")
    text = path.read_text(encoding="utf-8")
    sections = re.split(r"(?m)^(?=### Task )", text)
    for sec in sections:
        if sec.startswith(f"### Task {task_id}:"):
            return sec.strip().removesuffix("---").strip() + "\n"
    sys.exit(f"task {task_id} not found in {path}")


def main() -> None:
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    task_id = sys.argv[1]
    section = find_section(task_id)
    if "--print" in sys.argv:
        sys.stdout.write(section)
        return
    out = ROOT / ".orchestrate" / task_id / "task.md"
    out.parent.mkdir(parents=True, exist_ok=True)
    preamble = (
        "Follow AGENTS.md. Implement exactly the task below. Modify only the files listed under "
        "'Target Files'. When done, all commands under 'Acceptance Criteria' must pass.\n\n"
    )
    out.write_text(preamble + section, encoding="utf-8")
    print(out.relative_to(ROOT))


if __name__ == "__main__":
    main()
