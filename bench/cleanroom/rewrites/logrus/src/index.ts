import { Entry, Fields, Hook, Logger, Output } from "./logger";
import { Formatter } from "./formatters";
import { Level } from "./levels";

export * from "./levels";
export * from "./formatters";
export * from "./logger";
export { RegisterExitHandler, Exit } from "./exit";

const std = new Logger();

export const StandardLogger = (): Logger => std;
export const SetOutput = (out: Output) => std.SetOutput(out);
export const SetFormatter = (formatter: Formatter) => std.SetFormatter(formatter);
export const SetLevel = (level: Level) => std.SetLevel(level);
export const GetLevel = (): Level => std.GetLevel();
export const SetReportCaller = (on: boolean) => std.SetReportCaller(on);
export const IsLevelEnabled = (level: Level) => std.IsLevelEnabled(level);
export const AddHook = (hook: Hook) => std.AddHook(hook);
export const WithField = (key: string, value: unknown): Entry => std.WithField(key, value);
export const WithFields = (fields: Fields): Entry => std.WithFields(fields);

export const Trace = std.Trace.bind(std), Debug = std.Debug.bind(std), Info = std.Info.bind(std),
  Print = std.Print.bind(std), Warn = std.Warn.bind(std), Warning = std.Warning.bind(std),
  Error = std.Error.bind(std), Fatal = std.Fatal.bind(std), Panic = std.Panic.bind(std);

export const Tracef = std.Tracef.bind(std), Debugf = std.Debugf.bind(std), Infof = std.Infof.bind(std),
  Printf = std.Printf.bind(std), Warnf = std.Warnf.bind(std), Warningf = std.Warningf.bind(std),
  Errorf = std.Errorf.bind(std), Fatalf = std.Fatalf.bind(std), Panicf = std.Panicf.bind(std);

export const Traceln = std.Traceln.bind(std), Debugln = std.Debugln.bind(std), Infoln = std.Infoln.bind(std),
  Println = std.Println.bind(std), Warnln = std.Warnln.bind(std), Warningln = std.Warningln.bind(std),
  Errorln = std.Errorln.bind(std), Fatalln = std.Fatalln.bind(std), Panicln = std.Panicln.bind(std);
