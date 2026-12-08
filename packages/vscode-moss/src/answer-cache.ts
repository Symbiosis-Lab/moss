/** One pending or settled answer per key; a rejected answer is dropped so the next `get` asks again, and `forget` drops the named keys. */
export function answerCache<T>(): { get(key: string, ask: () => Promise<T>): Promise<T>; forget(keys: Iterable<string>): void; keys(): string[] } {
  const answers = new Map<string, Promise<T>>();
  return {
    get(key, ask) {
      let found = answers.get(key);
      if (!found) {
        const asked = found = ask();
        answers.set(key, asked);
        asked.catch(() => { if (answers.get(key) === asked) answers.delete(key); });
      }
      return found;
    },
    forget(keys) {
      for (const key of keys) answers.delete(key);
    },
    keys: () => [...answers.keys()],
  };
}
