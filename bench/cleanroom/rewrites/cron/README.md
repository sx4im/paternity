# cron

Run jobs on cron schedules.

```python
import cron

c = cron.New()
c.AddFunc("30 * * * *", job)
c.AddFunc("CRON_TZ=Asia/Tokyo 30 04 * * *", job)
c.AddFunc("@every 1h30m", job)
c.Start()
...
c.Stop().wait()   # waits for running jobs
```

- Specs have five fields; `cron.New(cron.WithSeconds())` adds a leading seconds field.
  `cron.NewParser(cron.SecondOptional | cron.Minute | ...)` builds other formats.
- Options: `WithLocation`, `WithSeconds`, `WithParser`, `WithChain`, `WithLogger`.
- Wrappers: `Recover`, `DelayIfStillRunning`, `SkipIfStillRunning`, `LogInvocations`, `OnCompletion`.
- Jobs are not recovered by default: an exception ends the job's thread and is reported by
  `threading.excepthook`.
- Times skipped by a daylight-saving change do not run. In a repeated hour, only schedules
  with a `*` hour field run twice.
