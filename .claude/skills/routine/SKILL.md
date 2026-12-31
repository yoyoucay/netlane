---
name: routine
description: Run the netlane work routine for one task, from checking state to an atomic commit and handoff. Use for any code or docs change in this repository.
---

Follow "Routine" in `AGENTS.md` from step 1 for this task: $ARGUMENTS

Without a task, take the first entry in `docs/roadmap.md` whose status in `feature_list.json` is `todo` and that this machine can verify.
Stop after one task. Report the output of `./init.sh` as it is, including failures.
