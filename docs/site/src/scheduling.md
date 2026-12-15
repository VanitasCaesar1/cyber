# Scheduling

On macOS, `cyber schedule` installs two launchd jobs for the current user. There is no background process of Cyber's own: launchd starts the command, the command exits.

| Job label | Runs | When |
|---|---|---|
| `dev.cyber.ingest` | `cyber ingest` | Once when loaded, then every `ingest_interval_minutes` (10 by default) |
| `dev.cyber.dream` | `cyber dream` | Daily at `dream_at` (`03:30` by default). It does not run when loaded. |

Both jobs run at background priority, so they stay out of the way of the agents you are working with. On macOS the job files set `Nice` 10 and `ProcessType` `Background`, which also slows the job's disk and network use and, on Apple silicon, keeps it on the efficiency cores; the model command the dreaming job starts inherits this. A job in the background can take longer when the Mac is busy. Each model call is still stopped after 600 s, or after a runner's [`timeout_secs`](configuration.md).

A job file written by an older Cyber has no `ProcessType`. `cyber doctor` says so in the `launchd` row; run `cyber schedule install` once to rewrite it.

## Install

```sh
cyber schedule install
```

```text
installed /Users/you/Library/LaunchAgents/dev.cyber.ingest.plist
installed /Users/you/Library/LaunchAgents/dev.cyber.dream.plist
```

For each job, `install` writes `~/Library/LaunchAgents/<label>.plist`, unloads any earlier version, and loads the new one with `launchctl bootstrap gui/<your user id>`. Running it again is safe and is how you apply a changed `ingest_interval_minutes` or `dream_at`.

Other programs read these files. In each, the first `ProgramArguments` entry is the `cyber` binary, and `EnvironmentVariables.CYBER_HOME`, when present, is the home in use. Both keep their names and meaning across releases.

The jobs run the absolute path of the `cyber` binary that ran `install`, with the environment of the shell that ran it:

- `PATH` and `HOME`, always;
- `CYBER_HOME`, when it is set, set to the home in use, and `CLAUDE_CONFIG_DIR`, when it is set and not empty. launchd starts jobs with almost no environment. Without `CLAUDE_CONFIG_DIR`, the dreaming job's `claude` would use the default profile, which may not be signed in.

Output of both jobs, standard output and standard error, goes to `logs/<label>.log` in your home.

If you install from a shell where `claude` is not on `PATH`, dreaming cannot find it. Install from the shell where you normally run `claude`.

## Check

```sh
cyber schedule status
```

```text
dev.cyber.ingest: loaded
dev.cyber.dream: loaded
```

`status` says in words, for each job, whether launchd has it loaded: `loaded`, `loaded, but its last run exited with code 2` (the same reason `cyber doctor` gives), `installed but not loaded` (the file is in `~/Library/LaunchAgents` and launchd does not know the job), or `not installed`. `cyber doctor` has a `launchd` row that warns when either job's file is missing from `~/Library/LaunchAgents` or was written by an older Cyber, and is a problem when launchd cannot start a job.

## Uninstall

```sh
cyber schedule uninstall
```

Unloads both jobs and deletes their files. It prints `removed <path>` for each, or `<path> was not installed`.

## A nightly check

`cyber doctor` does not call the model unless you ask. A nightly check should run:

```sh
cyber doctor --model
```

It sends one word through `model_command` and reports a model that is signed out or unreachable. Its exit code is 1 on any problem. Without a schedule installed, a new setup passes `cyber doctor`: that row is `ok` and starts `not set up yet:`.

## The removable-volume prompt

If your workspace or your transcripts are on an external volume, macOS asks the first time a launchd job reads them: access to "files on a removable volume". Until someone answers, that run waits, and no other ingest starts, because ingest holds a lock. `cyber doctor` then reports a stale index and says a launchd job may be waiting on this prompt.

macOS stores the answer for the binary's path: a rebuilt `~/.cargo/bin/cyber` runs without asking again, but installing to a new path may ask again.

To get the prompt while you are at the Mac, run:

```sh
launchctl kickstart gui/$UID/dev.cyber.ingest
```

and click Allow.

## Other systems

On Linux and other systems, `cyber schedule install` writes nothing. It prints, for the same two jobs, a crontab block to add with `crontab -e` and a systemd user timer pair (a `.service` and a `.timer` for each job, to save under `~/.config/systemd/user/`), with the commands that enable the timers. Choose one. Both lower the jobs' priority: the systemd services get `Nice=10`, best-effort IO at its lowest priority and `CPUWeight=20`, and the cron lines run the job under `nice -n 10` (and `ionice -c2 -n7` on Linux, which is not on every system). On Linux these weigh the job against other processes in its own group, so they do less than macOS's background mode. The jobs use the same binary path, environment, interval, time and log files as on macOS, and `--job ingest` or `--job dream` prints one job only. With no workspace it prints both jobs: the night pass then drafts person and repository rules and dreams no notes.

`cyber schedule status` prints the commands that check cron and systemd, `crontab -l | grep cyber` and `systemctl --user list-timers 'cyber-*'`, because Cyber cannot see them. `cyber schedule uninstall` prints the commands that remove what you added. All three exit 0. Off macOS, `cyber doctor` cannot see cron or systemd either: an index older than three ingest intervals is a warning that names `cyber schedule`, not a problem.
