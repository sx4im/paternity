# logrus (TypeScript, Node)

```ts
import * as logrus from "logrus";

logrus.SetFormatter(new logrus.JSONFormatter());
logrus.WithFields({ animal: "walrus", size: 10 }).Info("A walrus appears");

const logger = logrus.New();
logger.Out = process.stdout;
logger.SetLevel(logrus.DebugLevel);
```

Names follow the Go API. `Panic` throws `PanicError`; `Fatal` runs the exit handlers and calls
`process.exit(1)`. `logger.Writer()` returns a Node `Writable`. `SetNoLock` exists for
compatibility and does nothing, since JavaScript code does not run concurrently.

Hooks: `hooks/test` (`NewNullLogger`, `NewLocal`, `NewGlobal`) and `hooks/syslog`
(`NewSyslogHook` over `udp` or `tcp`; local Unix datagram sockets are not available in Node).
