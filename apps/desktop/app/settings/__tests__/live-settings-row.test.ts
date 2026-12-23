import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createLiveSettingsRow, type Keep, type LiveStatus } from "../live-settings-row";
import { setLocale, t } from "@symbiosis-lab/moss-ui/ui/i18n/index";

const FIELDS = [
  { key: "timezone", label: "Time zone" },
  { key: "open", label: "Opening hours", fields: [{ key: "mon", label: "Monday" }, { key: "tue", label: "Tuesday" }] },
];

function row(answers: (LiveStatus | null)[]) {
  const asked: (Keep | null)[] = [];
  const adopted = vi.fn();
  const made = createLiveSettingsRow({
    fields: FIELDS,
    status: async (keep) => { asked.push(keep); return answers.length > 1 ? answers.shift()! : answers[0]!; },
    reason: (key) => `because ${key}`,
    adopted,
  });
  document.body.replaceChildren(made.element);
  return { ...made, asked, adopted, said: () => made.element.querySelector('[role="status"]')!.textContent };
}

describe("the live settings row", () => {
  beforeEach(() => { vi.useFakeTimers(); setLocale("en"); });
  afterEach(() => vi.useRealTimers());

  it("is absent when there is nothing to send", async () => {
    const r = row([null]);
    await r.refresh();
    expect(r.element.hidden).toBe(true);
  });

  it("says why a change waits, and turns live by itself once it is sent", async () => {
    const r = row([{ state: "pending", reason: "offline" }, { state: "live" }]);
    await r.refresh();
    expect(r.said()).toBe("Saved, not live yet. because offline");
    await vi.advanceTimersByTimeAsync(30_000);
    expect(r.said()).toBe(t("live_settings.live"));
    await vi.advanceTimersByTimeAsync(300_000);
    expect(r.asked).toHaveLength(2);
  });

  it("stops saying a save is live while the service is slow to answer", async () => {
    let answer!: (now: LiveStatus) => void;
    const slow = new Promise<LiveStatus>((ok) => { answer = ok; });
    const answers = [Promise.resolve<LiveStatus>({ state: "live" }), slow];
    const { element, refresh } = createLiveSettingsRow({ fields: FIELDS, status: () => answers.shift()!, reason: String, adopted: vi.fn() });
    const said = () => element.querySelector('[role="status"]')!.textContent;
    await refresh();
    const saved = refresh();
    await vi.advanceTimersByTimeAsync(500);
    expect(said()).toBe(t("live_settings.live"));
    await vi.advanceTimersByTimeAsync(1_000);
    expect(said()).toBe(t("live_settings.pending"));
    answer({ state: "live" });
    await saved;
    await vi.advanceTimersByTimeAsync(5_000);
    expect(said()).toBe(t("live_settings.live"));
  });

  it("does not keep asking about a reason only the person can settle", async () => {
    const r = row([{ state: "pending", reason: "not_owner" }]);
    await r.refresh();
    await vi.advanceTimersByTimeAsync(300_000);
    expect(r.asked).toHaveLength(1);
  });

  it("shows the error when asking failed, and does not ask again as if a service were down", async () => {
    const status = vi.fn(async (): Promise<LiveStatus | null> => { throw new Error("config.toml line 3 cannot be read"); });
    const { element, refresh } = createLiveSettingsRow({ fields: FIELDS, status, reason: (key) => key, adopted: vi.fn() });
    document.body.replaceChildren(element);
    await refresh();
    expect(element.hidden).toBe(false);
    expect(element.textContent).toBe("config.toml line 3 cannot be read");
    await vi.advanceTimersByTimeAsync(300_000);
    expect(status).toHaveBeenCalledOnce();
  });

  it("names the field that was not accepted in the plugin's own words", async () => {
    const r = row([{ state: "refused", field: "open.mon", detail: "booking.open.mon: windows" }]);
    await r.refresh();
    expect(r.said()).toContain("Opening hours, Monday");
  });

  it("shows both copies where they differ and sends the person's choice", async () => {
    const conflict: LiveStatus = {
      state: "conflict", hash: "h2",
      folder: { timezone: "America/New_York", open: { tue: ["10:00-12:00"], mon: ["09:00-14:30"] }, start_every: 30 },
      service: { timezone: "Europe/Berlin", open: { mon: ["10:00-16:00"] }, start_every: 30 },
    };
    const r = row([conflict, { state: "live" }]);
    await r.refresh();
    const [here, there] = [...r.element.querySelectorAll("dl")].map((l) => l.textContent);
    expect(here).toBe("Time zoneAmerica/New_YorkOpening hoursMonday 09:00-14:30; Tuesday 10:00-12:00");
    expect(there).toBe("Time zoneEurope/BerlinOpening hoursMonday 10:00-16:00");
    r.element.querySelector<HTMLButtonElement>('[data-action="keep-service"]')!.click();
    await vi.advanceTimersByTimeAsync(0);
    expect(r.asked.at(-1)).toEqual({ keep: "service", hash: "h2" });
    expect(r.adopted).toHaveBeenCalledOnce();
    expect(r.said()).toBe(t("live_settings.live"));
    expect(r.element.querySelector("button")).toBeNull();
  });
});
