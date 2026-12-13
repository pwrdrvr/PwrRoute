# Local CPU checkout & Rust parallelism

Rust builds, `cargo xtask lint` (clippy + `cargo-deny` + `cargo-about`), full
test suites, and packaging can each saturate every core on a machine and burn
several GiB of RAM across parallel `rustc` workers, Rayon thread pools, Tokio
test runtimes, and linkers. When several agents share one workstation, uncapped
parallelism slows every thread down and risks OOM restarts.

PwrAgent Resources (`resource_checkout_*`) provides advisory CPU reservations
so heavy work queues cleanly instead of overcommitting the host.

**If `resource_checkout_*` tools are unavailable** (outside PwrAgent), skip the
reservation steps and still apply the local parallelism caps below (default
`4` CPUs on a shared machine).

## Automatic enforcement in `cargo xtask`

Outside CI (`CI` unset, `"0"`, or `"false"`), `cargo xtask` automatically
resolves your local CPU budget and populates any unset variable among
`CARGO_BUILD_JOBS`, `RUST_TEST_THREADS`, `RAYON_NUM_THREADS`, and
`TOKIO_WORKER_THREADS` for every child process it spawns — including
`cargo-about` and `cargo-deny`, which embed Rayon and ignore `CARGO_BUILD_JOBS`.

Resolution order (matching PwrAgent's `machine-cpu-budgets` file contract):

1. Explicit `PWRAGENT_CPU_BUDGET=<N>` in the environment.
2. Active PwrAgent machine-CPU grant in
   `<pwragentRoot>/runtime/machine-cpu-budgets/*.json` (where `<pwragentRoot>`
   is `$PWRAGENT_HOME` or `~/.pwragent`), matched by `PWRAGENT_THREAD_ID` (and
   optional `PWRAGENT_BACKEND`) or by the deepest matching workspace path in
   `directories`.
3. Local fallback of **`4` CPUs** (capped at host logical CPUs).

Explicit per-variable overrides (`CARGO_BUILD_JOBS`, `RUST_TEST_THREADS`,
`RAYON_NUM_THREADS`, `TOKIO_WORKER_THREADS`) are always preserved. In CI,
automatic capping is disabled so CI runners use their full allocation.

Direct `cargo` invocations outside `xtask` do **not** read the grant file —
always pass the env vars below on direct `cargo` commands.

## When to check out

Reserve CPUs before builds, `cargo xtask lint`, `cargo xtask test`,
`cargo xtask bundle`, `cargo xtask e2e`, `cargo clippy`, `cargo test`,
`cargo about`, or benchmarks, and whenever the operator asks you to reserve.

Lightweight inspection (`git`, `gh`, `rg`, `cargo fmt --check`,
`cargo metadata`, reading files, editing docs) needs no checkout.

Run `resource_checkout_discover` on the host running the work:

- On a **counted** resource, cap each budget below at `sharing.capacity` and
  match command parallelism to your granted `units`.
- On an **exclusive** resource, request a checkout above 33% of logical CPUs,
  and always for benchmarks.

## Budgets

- **Focused checks & targeted tests (warm `target/`): `4` CPUs**
  (`min(4, capacity)`). Covers single-crate `cargo check`, `cargo clippy -p`,
  or filtered `cargo test -p` on an already built target directory. Keep a
  sequence of focused commands at `4` CPUs and run them sequentially.
- **Heavy workspace work: `min(8, max(1, capacity - 2))` CPUs** (**`8` CPUs**
  on an 18-core host; never grab `capacity - 2` = 16 of 18 on a shared box).
  Covers `cargo xtask lint`, `cargo xtask test`, `cargo xtask bundle`,
  `cargo xtask package-linux`, `cargo build --release`, full-workspace
  `clippy`/`test`, and the first cold build in a fresh worktree or after a
  `Cargo.lock` / toolchain change.
  - *Why 8 instead of 12–16 on an 18-core M5 Max:* measured uncontested runs
    show cold `cargo check` averages only ~7 busy cores even at 18 jobs (12 →
    18 jobs saves ~5% wall time while spiking RSS +19% and sys time +14%),
    `cargo-about` regresses in wall time past 12 threads while cutting total
    CPU time by 10–17% and peak RSS by 33–55% at 8–4 threads, and `cargo-deny`
    peaks at ~1 core. Capping heavy work at `8` lets two heavy threads (or one
    heavy + two focused threads) run concurrently with 2 spare cores for
    linkers and the OS.
- **Timed benchmarks: full `sharing.capacity`** (or exclusive checkout). Never
  run a benchmark alongside another build, test suite, or benchmark. Build the
  release binary inside the same checkout before timing, and do not cap the
  measured benchmark process itself.

## Capping Rust parallelism

Pass the granted CPU count `N` in the command environment (especially for
direct `cargo` commands outside `xtask`):

```bash
# Focused single-crate check/test on a warm target directory (N = 4):
N=4
RUSTC_WRAPPER=$(command -v sccache || true) \
CARGO_BUILD_JOBS=$N RUST_TEST_THREADS=$N RAYON_NUM_THREADS=$N TOKIO_WORKER_THREADS=$N \
  cargo test -p pwrroute-engine --locked

# Heavy workspace lint / test / release build (N = 8 on an 18-core host):
N=8
RUSTC_WRAPPER=$(command -v sccache || true) \
CARGO_BUILD_JOBS=$N RUST_TEST_THREADS=$N RAYON_NUM_THREADS=$N TOKIO_WORKER_THREADS=$N \
  cargo xtask lint
```

- **`CARGO_BUILD_JOBS=$N`** sets Cargo's jobserver token count, which also
  bounds `rustc` LLVM codegen, ThinLTO workers, and C/ObjC compilation via
  `cc`.
- **`RUST_TEST_THREADS=$N`** caps concurrent tests per test binary (including
  doctests).
- **`RAYON_NUM_THREADS=$N`** caps Rayon's global thread pool — critical for
  `cargo-about` and `cargo-deny`, which ignore `CARGO_BUILD_JOBS` and
  otherwise spin up one thread per logical core.
- **`TOKIO_WORKER_THREADS=$N`** caps multi-threaded Tokio test runtimes (such
  as `pwrroute-mcp` tests) so they do not multiply `N` test threads by all
  host cores.
- **Leave `codegen-units` and `RUSTFLAGS` alone.** Changing either alters every
  crate's Cargo fingerprint and forces full dependency recompilation. Do not
  use nightly `-Z threads`.
- **Use `RUSTC_WRAPPER=sccache`** when `sccache` is on `PATH` so compiled
  dependencies are shared across worktrees without sharing a mutable
  `CARGO_TARGET_DIR`.

## Worktree & build cache hygiene

- Reuse warm worktrees across consecutive tasks instead of creating a fresh
  worktree that recompiles the full dependency graph from scratch.
- Prefer `RUSTC_WRAPPER=sccache` over pointing concurrent parallel worktrees at
  one mutable `CARGO_TARGET_DIR` (Cargo's `.cargo-lock` serializes concurrent
  writers).
- Prune stale `target/` directories on idle worktrees so disk usage stays
  bounded.

## Reserving capacity

1. **Discover & request.** Call `resource_checkout_discover`, then request via
   `resource_checkout_action` (`kind: "request"`, `resourceId`, short
   `purpose`, honest `expectedDurationMs`, explicit `units: N`, unique
   `idempotencyKey`). On `backfill` pools, honest short estimates start sooner
   than inflated ones. In Code Mode, use `resource_checkout_acquire` and call
   its `releaseAction` in `finally`.
2. **One checkout per resource at a time.** Release an active grant before
   requesting a larger one; holding partial slots while queuing can stall the
   pool.
3. **Wait without polling.** If queued, call `resource_checkout_wait` with the
   same `resourceId`, `idempotencyKey`, and a concrete `continuation`, then end
   the turn. Never sleep, loop, or poll `resource_checkout_status`.
4. **Watch the deadline.** Check `deadlineAt` via `resource_checkout_status` on
   long runs. Extend with `kind: "extend"` (new `idempotencyKey`) before expiry
   if needed; if extension is rejected, stop the workload before `deadlineAt`.
5. **Always release — even on failure.** Immediately after the command exits,
   send `kind: "release"` with `resourceId`, `allocationId`, `generation`, and
   a separate `idempotencyKey`, and confirm `ended`. Inspect `endedCheckouts`
   and request fewer slots or release sooner next time if machine load stayed
   well below your grant.
