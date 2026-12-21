# Limits

[Français](limits.fr.md)

What limits Studio and the Runtime today, measured, and whether each limit can be raised. Every
figure comes from [`scripts/measure-limits.sh`](../scripts/measure-limits.sh), which CI runs on the
demo installation made from the images, right after the performance check
([performance.md](performance.md)), on GitHub's `ubuntu-latest` runner (4 vCPU, 16 GB). The job
prints the results in its log and keeps them as `limits.json` in its `performance` artifact. The
figures below come from the CI runs of 21 December 2026 on an AMD EPYC 7763 and an Intel Xeon
6975P-C; where the two differ, both are given. Fieldkit's limits are
in [its own repository](https://github.com/youmssi/fieldkit/blob/develop/docs/limits.md), and the
authoring assistant's accuracy per model in [authoring-accuracy.md](authoring-accuracy.md).

Reproduce on your own server, on a demo installation (`DONKA_INSTALL_DIR=<dir>
scripts/check-install.sh <studio tag> <runtime tag> demo`, then `scripts/check-performance.sh
<dir>`):

```bash
scripts/measure-limits.sh <dir>
```

## Measured

| Limit | Studio | Runtime |
| --- | --- | --- |
| Image, as `docker image ls` shows it | 242 MB | 189 MB |
| Start, from `docker compose start` to `/ready` | 0.9 to 1.1 s | 0.9 to 1.0 s |
| Memory at rest, after a start | 21 MiB | 356 MiB, with every staging release loaded |
| Memory at 100 decisions a second | 113 MiB | 159 MiB |
| Memory after the performance check's maximum load | 173 to 174 MiB | 2,475 to 3,393 MiB, kept until restarted |
| Latency and throughput | [performance.md](performance.md) | [performance.md](performance.md): p95 under 10 ms at 100/s, 2,000 to 6,000 a second at most |

PostgreSQL used 247 to 295 MiB at rest and 328 MiB at 100 decisions a second.

**The largest decision.** A first-hit decision table over one input, whose input matches only the
last rule (the worst case): saved in Studio, released, deployed to staging, then called on the
Runtime at 20 a second for 10 s.

| Rules | Saved size | Studio's simulator, one request | Deployed to served | Runtime p95 | Runtime memory |
| --- | --- | --- | --- | --- | --- |
| 1,000 | 0.1 MB | 11 ms | 4.6 s | 3.4 ms | 155 MiB |
| 10,000 | 1.1 MB | 32 ms | 1.2 s | 8.6 ms | 161 MiB |
| 50,000 | 5.9 MB | 171 ms | 2.6 s | 36.7 ms | 186 MiB |
| 100,000 | 11.9 MB | 363 ms | 5.6 s | 87.2 ms | 242 MiB |

No request failed at any size.

## What each limit means, and whether it can be raised

- **Decision size.** Latency grows with the rules a request goes through: the 20 ms p95 target
  holds at 10,000 rules in one table (8.6 ms) and not at 50,000 (36.7 ms), and a decision of
  100,000 still answers in under 0.1 s. The next ceiling is Studio's request body limit of 16 MB:
  the 100,000-rule table is 11.9 MB. Real
  policies stay far below: the largest table in the packs has 11 rules. A larger table can
  be split by a first table that routes to smaller ones, which keeps each request's path short;
  the body limit is one constant in `apps/app/src/lib.rs` if a bank ever needs more.
- **Memory after peak load.** After minutes at the Runtime's maximum throughput (about 3,000
  requests a second), it keeps 2.5 to 3.4 GB until restarted, against 160 MiB at the target rate.
  The memory is freed by the program but not returned to the system by the default allocator. This
  can be improved: an allocator that returns memory (mimalloc or jemalloc) is the usual remedy, to
  be measured with this script; meanwhile, give the Runtime's container a memory limit with room
  above the target load, or restart it after a load test.
- **Memory at rest and under the target load.** Studio needs about 120 MiB under load and the
  Runtime under 200 MiB plus its releases; there is little to gain.
- **Start time.** About one second for each, so restarts, upgrades and scaling are not a concern.
- **Image size.** 242 MB for Studio (the web app, the API, `donka-admin` and its tools) and 189 MB
  for the Runtime. Both are already distroless-style images; a few tens of megabytes could come
  from dropping debug symbols, without effect on start or memory.
- **Latency, throughput and the decision log.** Measured and gated in [performance.md](performance.md).
  The decision-log feed keeps up at the target rate; beyond the Runtime's queue, records are
  dropped and counted, never decisions.
