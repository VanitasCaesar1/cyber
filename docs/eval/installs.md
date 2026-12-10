# Installs on the maintainer's machine

Cyber 1.0's reports (Goal 1's coverage, Goal 8's repeat rate, the Scorecard) are measured on the maintainer's own machine, so what runs there changes only at the install points the [1.0 plan](../plan-1.0.md#install-points) names. Each install is recorded here when it happens: the point, the date, the commit of `main`, and anything that went differently from the plan. Nothing reaches that machine between install points.

Each install of code is the same two commands, from a clean checkout of the commit (C, D and W change settings, not code, and are recorded the same way; a 1.0.x install that brings `stats scorecard` before W gets its own row). At W, the notes record the counting commit, the `main` commit of the build installed that day, as scorecard.md's rule requires:

```sh
cargo install --path crates/hippo --locked
hippo hooks install --all   # cargo installs only `hippo`, the real binary
```

| Point | Date | Commit | Notes |
|---|---|---|---|
| I0 | | | |
| I1 | | | |
| C | | | |
| D | | | |
| W | | | |
