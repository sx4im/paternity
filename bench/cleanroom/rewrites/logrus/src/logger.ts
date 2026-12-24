import { Exit } from "./exit";
import { Formatter, TextFormatter } from "./formatters";
import { DebugLevel, ErrorLevel, FatalLevel, InfoLevel, Level, PanicLevel, TraceLevel, WarnLevel } from "./levels";
import { sprint, sprintf, sprintln } from "./sprintf";

export type Fields = Record<string, unknown>;

export interface Output {
  write(chunk: any): unknown;
}

export interface Hook {
  Levels(): Level[];
  Fire(entry: Entry): void;
}

export class PanicError extends Error {
  constructor(readonly entry: Entry) {
    super(entry.Message);
    this.name = "PanicError";
  }
}

/** The leveled logging methods shared by Logger and Entry. */
export abstract class LogMethods {
  protected abstract emit(level: Level, message: () => string): void;

  Log(level: Level, ...args: unknown[]) { this.emit(level, () => sprint(args)); }
  Logf(level: Level, format: string, ...args: unknown[]) { this.emit(level, () => sprintf(format, args)); }
  Logln(level: Level, ...args: unknown[]) { this.emit(level, () => sprintln(args)); }

  Trace(...args: unknown[]) { this.Log(TraceLevel, ...args); }
  Debug(...args: unknown[]) { this.Log(DebugLevel, ...args); }
  Info(...args: unknown[]) { this.Log(InfoLevel, ...args); }
  Print(...args: unknown[]) { this.Log(InfoLevel, ...args); }
  Warn(...args: unknown[]) { this.Log(WarnLevel, ...args); }
  Warning(...args: unknown[]) { this.Log(WarnLevel, ...args); }
  Error(...args: unknown[]) { this.Log(ErrorLevel, ...args); }
  Fatal(...args: unknown[]) { this.Log(FatalLevel, ...args); }
  Panic(...args: unknown[]) { this.Log(PanicLevel, ...args); }

  Tracef(f: string, ...args: unknown[]) { this.Logf(TraceLevel, f, ...args); }
  Debugf(f: string, ...args: unknown[]) { this.Logf(DebugLevel, f, ...args); }
  Infof(f: string, ...args: unknown[]) { this.Logf(InfoLevel, f, ...args); }
  Printf(f: string, ...args: unknown[]) { this.Logf(InfoLevel, f, ...args); }
  Warnf(f: string, ...args: unknown[]) { this.Logf(WarnLevel, f, ...args); }
  Warningf(f: string, ...args: unknown[]) { this.Logf(WarnLevel, f, ...args); }
  Errorf(f: string, ...args: unknown[]) { this.Logf(ErrorLevel, f, ...args); }
  Fatalf(f: string, ...args: unknown[]) { this.Logf(FatalLevel, f, ...args); }
  Panicf(f: string, ...args: unknown[]) { this.Logf(PanicLevel, f, ...args); }

  Traceln(...args: unknown[]) { this.Logln(TraceLevel, ...args); }
  Debugln(...args: unknown[]) { this.Logln(DebugLevel, ...args); }
  Infoln(...args: unknown[]) { this.Logln(InfoLevel, ...args); }
  Println(...args: unknown[]) { this.Logln(InfoLevel, ...args); }
  Warnln(...args: unknown[]) { this.Logln(WarnLevel, ...args); }
  Warningln(...args: unknown[]) { this.Logln(WarnLevel, ...args); }
  Errorln(...args: unknown[]) { this.Logln(ErrorLevel, ...args); }
  Fatalln(...args: unknown[]) { this.Logln(FatalLevel, ...args); }
  Panicln(...args: unknown[]) { this.Logln(PanicLevel, ...args); }
}

// Every compiled file of this library lives under this directory.
const HOME = __filename.replace(/[^\/\\]*$/, "");

function callerName(): string {
  const frames = (new Error().stack ?? "").split("\n").slice(1);
  const outside = frames.find((f) => !f.includes(HOME));
  if (!outside) return "";
  const named = /^\s*at (?:async )?(.+?) \(/.exec(outside);
  return named ? named[1] : outside.trim().replace(/^at /, "");
}

export class Entry extends LogMethods {
  Level: Level = InfoLevel;
  Message = "";
  Time = new Date();
  Caller = "";

  constructor(readonly Logger: Logger, readonly Data: Fields = {}) {
    super();
  }

  WithField(key: string, value: unknown): Entry {
    return this.WithFields({ [key]: value });
  }

  WithFields(fields: Fields): Entry {
    return new Entry(this.Logger, { ...this.Data, ...fields });
  }

  protected emit(level: Level, message: () => string): void {
    const logger = this.Logger;
    let record: Entry | undefined;
    if (logger.IsLevelEnabled(level)) {
      // A fresh copy per event, so hooks may change it without affecting this entry.
      record = new Entry(logger, { ...this.Data });
      record.Level = level;
      record.Message = message();
      if (logger.ReportCaller) record.Caller = callerName();
      logger.dispatch(record);
    }
    if (level === FatalLevel) Exit(1);
    if (level === PanicLevel) {
      if (!record) {
        record = new Entry(logger, { ...this.Data });
        record.Level = level;
        record.Message = message();
      }
      throw new PanicError(record);
    }
  }
}

export class Logger extends LogMethods {
  Out: Output = process.stderr;
  Formatter: Formatter = new TextFormatter();
  Level: Level = InfoLevel;
  ReportCaller = false;
  private hooks: Hook[] = [];

  SetOutput(out: Output) { this.Out = out; }
  SetFormatter(formatter: Formatter) { this.Formatter = formatter; }
  SetLevel(level: Level) { this.Level = level; }
  GetLevel(): Level { return this.Level; }
  SetReportCaller(on: boolean) { this.ReportCaller = on; }
  IsLevelEnabled(level: Level): boolean { return level <= this.Level; }
  AddHook(hook: Hook) { this.hooks.push(hook); }
  ReplaceHooks(hooks: Hook[]): Hook[] {
    const old = this.hooks;
    this.hooks = [...hooks];
    return old;
  }
  SetNoLock() {}

  WithField(key: string, value: unknown): Entry { return new Entry(this, { [key]: value }); }
  WithFields(fields: Fields): Entry { return new Entry(this, { ...fields }); }

  protected emit(level: Level, message: () => string): void {
    new Entry(this)["emit"](level, message);
  }

  /** Runs hooks, then formats and writes one event. */
  dispatch(entry: Entry): void {
    for (const hook of this.hooks) {
      if (!hook.Levels().includes(entry.Level)) continue;
      try {
        hook.Fire(entry);
      } catch (error) {
        process.stderr.write(`logrus: hook failed: ${error}\n`);
      }
    }
    try {
      this.Out.write(this.Formatter.Format(entry));
    } catch (error) {
      process.stderr.write(`logrus: could not write entry: ${error}\n`);
    }
  }

  /** A stream that logs each line written to it at info level. */
  Writer(): any {
    const { Writable } = require("stream");
    const { StringDecoder } = require("string_decoder");
    const decoder = new StringDecoder("utf8");
    let pending = "";
    const stream = new Writable({
      write: (chunk: any, _encoding: string, done: () => void) => {
        const lines = (pending + decoder.write(chunk)).split("\n");
        pending = lines.pop() as string;
        for (const line of lines) this.Info(line.replace(/\r$/, ""));
        done();
      },
      final: (done: () => void) => {
        pending += decoder.end();
        if (pending) this.Info(pending);
        pending = "";
        done();
      },
    });
    stream.Close = () => stream.end();
    return stream;
  }
}

export function New(): Logger {
  return new Logger();
}
