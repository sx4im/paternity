import { AllLevels, DebugLevel, ErrorLevel, FatalLevel, InfoLevel, Level, PanicLevel, TraceLevel, WarnLevel } from "../levels";
import { Entry, Hook } from "../logger";

export const LOG_EMERG = 0, LOG_ALERT = 1, LOG_CRIT = 2, LOG_ERR = 3, LOG_WARNING = 4,
  LOG_NOTICE = 5, LOG_INFO = 6, LOG_DEBUG = 7;
export const LOG_USER = 1 << 3, LOG_DAEMON = 3 << 3, LOG_LOCAL0 = 16 << 3;

const SEVERITY: Record<Level, number> = {
  [PanicLevel]: LOG_CRIT,
  [FatalLevel]: LOG_CRIT,
  [ErrorLevel]: LOG_ERR,
  [WarnLevel]: LOG_WARNING,
  [InfoLevel]: LOG_INFO,
  [DebugLevel]: LOG_DEBUG,
  [TraceLevel]: LOG_DEBUG,
};

export class SyslogHook implements Hook {
  constructor(private send: (packet: string) => void, private facility: number, private tag: string) {}

  Levels(): Level[] {
    return AllLevels;
  }

  Fire(entry: Entry): void {
    const line = String(entry.Logger.Formatter.Format(entry)).trimEnd();
    const priority = this.facility | SEVERITY[entry.Level];
    this.send(`<${priority}>${entry.Time.toISOString()} ${require("os").hostname()} ${this.tag}[${process.pid}]: ${line}\n`);
  }
}

/** network is "udp" or "tcp"; address is "host:port". The facility is taken from priority. */
export function NewSyslogHook(network: string, address: string, priority: number, tag: string): SyslogHook {
  const at = address.lastIndexOf(":");
  const host = address.slice(0, at);
  const port = Number(address.slice(at + 1));
  if (at < 0 || !Number.isInteger(port)) throw new Error(`syslog address must be host:port, got "${address}"`);
  const report = (error: unknown) => {
    if (error) process.stderr.write(`logrus: syslog: ${error}\n`);
  };
  let send: (packet: string) => void;
  if (network === "udp") {
    const socket = require("dgram").createSocket("udp4");
    socket.on("error", report);
    socket.unref();
    send = (packet) => socket.send(packet, port, host, report);
  } else if (network === "tcp") {
    const socket = require("net").connect(port, host);
    socket.on("error", report);
    socket.unref();
    send = (packet) => socket.write(packet);
  } else {
    throw new Error(`unsupported syslog network "${network}"`);
  }
  return new SyslogHook(send, priority & ~7, tag || "node");
}
