# Installs on the maintainer's machine

hippo 1.0's readings (Goal 1's coverage, Goal 8's repeat rate, Goal 11's memory) are measured on the maintainer's own machine, so what runs there changes only at the install points the [1.0 plan](../plan-1.0.md#install-points) names. Each install is recorded here when it happens: the point, the date, the commit of `main`, and anything that went differently from the plan. Nothing reaches that machine between install points.

Each install is the same two commands, from a clean checkout of the commit:

```sh
cargo install --path crates/hippo --locked
hippo hooks install --all
```

| Point | Date | Commit | Notes |
|---|---|---|---|
| I0 | | | |
| I1 | | | |
| I2 | | | |
| I3 | | | |
