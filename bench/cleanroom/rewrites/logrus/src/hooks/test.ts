import { StandardLogger } from "../index";
import { AllLevels, Level } from "../levels";
import { Entry, Hook, Logger } from "../logger";

/** A hook that records every entry it sees. */
export class TestHook implements Hook {
  Entries: Entry[] = [];

  Levels(): Level[] {
    return AllLevels;
  }

  Fire(entry: Entry): void {
    this.Entries.push(entry);
  }

  LastEntry(): Entry | null {
    return this.Entries[this.Entries.length - 1] ?? null;
  }

  Reset(): void {
    this.Entries = [];
  }
}

export function NewLocal(logger: Logger): TestHook {
  const hook = new TestHook();
  logger.AddHook(hook);
  return hook;
}

export const NewGlobal = (): TestHook => NewLocal(StandardLogger());

export function NewNullLogger(): [Logger, TestHook] {
  const logger = new Logger();
  logger.SetOutput({ write: () => true });
  return [logger, NewLocal(logger)];
}
