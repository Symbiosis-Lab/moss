// A queued pass can be a no-op before the previous generation has ever been shown.
export function pageCount({ code, log }, previous) {
  if (code !== 0) return;
  const match = log.match(/Built (\d+) pages?\b/);
  if (match) return Number(match[1]);
  if (/^Unchanged since the last build\.$/m.test(log)) return previous;
}
