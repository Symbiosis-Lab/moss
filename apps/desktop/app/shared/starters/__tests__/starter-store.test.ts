import { describe, expect, it, vi } from "vitest";
import { connectStarterStore, createStarterStore, progressOf, type StarterStateRow } from "../starter-store";

const row = (id: string, rev: number, kind: "poster" | "ready" = "ready"): StarterStateRow => ({ id, rev, state: { kind } });

describe("createStarterStore", () => {
  it("a starter with no row is a poster", () => {
    expect(createStarterStore().stateOf("essays")).toEqual({ kind: "poster" });
  });

  it("applies a row only when its rev is newer than the one held", () => {
    const store = createStarterStore();
    expect(store.apply(row("essays", 5))).toBe(true);
    expect(store.apply(row("essays", 4, "poster"))).toBe(false); // older
    expect(store.apply(row("essays", 5, "poster"))).toBe(false); // same
    expect(store.stateOf("essays")).toEqual({ kind: "ready" });
    expect(store.apply(row("essays", 6, "poster"))).toBe(true);
    expect(store.stateOf("essays")).toEqual({ kind: "poster" });
  });

  it("revs are compared per starter: one starter's rev does not shadow another's", () => {
    const store = createStarterStore();
    store.apply(row("essays", 9));
    expect(store.apply(row("vertical", 1))).toBe(true);
  });

  it("tells subscribers only about applied rows, and stops after unsubscribe", () => {
    const store = createStarterStore();
    const heard = vi.fn();
    const off = store.subscribe(heard);
    store.apply(row("essays", 2));
    store.apply(row("essays", 1));
    expect(heard).toHaveBeenCalledTimes(1);
    off();
    store.apply(row("essays", 3));
    expect(heard).toHaveBeenCalledTimes(1);
  });
});

describe("connectStarterStore", () => {
  it("seeds from starter_states, and keeps a live row that arrived before the seed answered if it is newer", async () => {
    const store = createStarterStore();
    let live!: (r: StarterStateRow) => void;
    let answer!: (v: unknown) => void;
    const seed = new Promise((r) => { answer = r; });
    const connecting = connectStarterStore(store, {
      starterStates: () => seed as never,
      onState: async (h) => { live = h; return () => {}; },
    });
    await vi.waitFor(() => expect(live).toBeDefined());
    live(row("essays", 8)); // broadcast while the seed is still in flight
    answer({ status: "ok", data: [row("essays", 7, "poster"), row("vertical", 3)] });
    await connecting;
    expect(store.stateOf("essays")).toEqual({ kind: "ready" }); // the seed's older copy lost
    expect(store.stateOf("vertical")).toEqual({ kind: "ready" });
  });

  it("a failed seed leaves live rows working", async () => {
    const store = createStarterStore();
    let live!: (r: StarterStateRow) => void;
    await connectStarterStore(store, {
      starterStates: async () => ({ status: "error", error: "no" }),
      onState: async (h) => { live = h; return () => {}; },
    });
    live(row("essays", 1));
    expect(store.stateOf("essays")).toEqual({ kind: "ready" });
  });
});

describe("progressOf", () => {
  it("is a whole percentage, Preparing once every byte is in, and 0% while the length is unknown", () => {
    expect(progressOf({ done: 1, total: 3 })).toEqual({ percent: 33, preparing: false });
    expect(progressOf({ done: 5, total: 4 })).toEqual({ percent: 100, preparing: true });
    expect(progressOf({ done: 7, total: 0 })).toEqual({ percent: 0, preparing: false });
  });
});
