# Working on Kravo

The full rules are in [`AGENTS.md`](AGENTS.md), and the steps in [`docs/PLAN.md`](docs/PLAN.md). These decide what gets into `main`:

1. **Releases are big.** Kravo has no small releases.
   - **0.6.0** is published when the whole plan is done: every step of [the order](docs/PLAN.md#the-order) up to the release.
   - **From 0.7.0 on**, each release is a refactoring of a whole part of Kravo or a major improvement that its users notice at once. What it is, and how we know that it is finished, stands in `docs/PLAN.md` before the work begins.
   - Everything smaller waits in the open pull request for the next release.
2. **One pull request at a time**, to `main`. It stays a draft until its release is complete, and all work for that release goes into it. No other branches beside it.
3. **Tests run on GitHub**, on x86-64 and ARM64, after each push to the pull request. Nothing is merged while one is red, and no test is switched off to make it green. Before a merge the weekly random programs run too.
4. **Only the owner merges.** A push to `main` with a new version in `kravo.toml` that does not end in `-dev` publishes a release.
