export type Level = number;

export const PanicLevel: Level = 0;
export const FatalLevel: Level = 1;
export const ErrorLevel: Level = 2;
export const WarnLevel: Level = 3;
export const InfoLevel: Level = 4;
export const DebugLevel: Level = 5;
export const TraceLevel: Level = 6;

const NAMES = ["panic", "fatal", "error", "warning", "info", "debug", "trace"];

export const AllLevels: Level[] = NAMES.map((_, i) => i);

export function LevelName(level: Level): string {
  return NAMES[level] ?? "unknown";
}

export function ParseLevel(text: string): Level {
  const wanted = text.toLowerCase();
  const level = NAMES.indexOf(wanted === "warn" ? "warning" : wanted);
  if (level < 0) throw new Error(`unknown log level "${text}"`);
  return level;
}
