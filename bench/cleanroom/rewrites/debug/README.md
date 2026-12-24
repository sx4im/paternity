# debug (Go)

```go
log := debug.New("auth")
log.Printf("booting %o", name)
log.Extend("sign").Printf("hello") // auth:sign

debug.Enable("worker:*,-worker:b") // replaces the DEBUG variable
previous := debug.Disable()
debug.Enable(previous)
```

- A debugger is used through `Printf`; `Enabled()` and `SetEnabled(bool)` read and force its state.
- `d.Log = func(line string) {...}` redirects one namespace; `debug.SetLog(fn)` overrides all.
- Verbs: `%O %o %s %d %j %%`. Add others in `debug.Formatters` before logging starts.
- Environment: `DEBUG`, `DEBUG_HIDE_DATE`, `DEBUG_COLORS`, `DEBUG_DEPTH`, `DEBUG_SHOW_HIDDEN`
  (shows unexported struct fields). 256 colors are used when `COLORTERM` is set or `TERM`
  contains `256color`.

Browser support does not apply to Go.
