const handlers: Array<() => void> = [];

export function RegisterExitHandler(handler: () => void): void {
  handlers.push(handler);
}

export function Exit(code: number): void {
  for (const handler of handlers) {
    try {
      handler();
    } catch (error) {
      process.stderr.write(`logrus: exit handler failed: ${error}\n`);
    }
  }
  process.exit(code);
}
