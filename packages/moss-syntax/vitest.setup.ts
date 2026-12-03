import { beforeEach, vi } from "vitest";

// CodeMirror's first parse stops after 20 ms by the clock. Held, it stops at
// its character limit only, so a loaded machine parses what an idle one does.
beforeEach(() => {
  vi.spyOn(Date, "now").mockReturnValue(0);
});
