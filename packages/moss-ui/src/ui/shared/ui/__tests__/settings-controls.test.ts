import { describe, it, expect } from "vitest";
import { drawSiteSettings, translateFields, type SettingTable } from "../site-settings-form";
import { drawFieldInput, type SiteSettingField as SettingField, type SettingValue } from "../setting-field-input";

const CURRENCY: SettingField = {
  key: "currency",
  type: "string",
  label: "Currency",
  format: "currency",
  options: [
    { value: "usd", label: "USD" },
    { value: "jpy", label: "JPY" },
  ],
};

const SERVICES: SettingField = {
  key: "services",
  type: "map",
  label: "Services",
  add_label: "Add service",
  key_pattern: "^[a-z0-9-]{1,40}$",
  key_from: "name",
  order_in: "order",
  summary: ["per_hour", "hours", "deposit.percent", "price"],
  items: {
    key: "",
    type: "object",
    fields: [
      { key: "name", type: "string", label: "Name" },
      { key: "charge", type: "string", label: "Charge", default: "hourly", options: [{ value: "hourly", label: "Per hour" }, { value: "fixed", label: "Fixed" }] },
      { key: "per_hour", type: "number", label: "Rate", format: "money", scale: 100, unit: "an hour", when: { charge: "hourly" } },
      {
        key: "hours",
        type: "object",
        label: "Hours",
        fields: [
          { key: "min", type: "number", label: "From", unit: "hours", default: 1 },
          { key: "max", type: "number", label: "To", unit: "hours", default: 4 },
        ],
      },
      { key: "minutes", type: "number", label: "Length", unit: "minutes", suggest: [{ value: 30 }, { value: 60, label: "1 hour" }] },
      { key: "price", type: "number", label: "Price", format: "money", scale: 100, when: { charge: "fixed" } },
      { key: "deposit", type: "object", label: "Deposit", optional: true, fields: [{ key: "percent", type: "number", label: "Share", unit: "%", default: 50 }] },
      { key: "fields", type: "map", label: "Questions", names_in: "labels", key_pattern: "^[a-z][a-z0-9_]{0,39}$", items: { key: "", type: "string", default: "optional", options: [{ value: "required", label: "Required" }, { value: "optional", label: "Optional" }] } },
      { key: "labels", type: "map", label: "Wording", key_pattern: "^[a-z][a-z0-9_]{0,39}$", items: { key: "", type: "string" } },
    ],
  },
};

let writes: [string[], SettingValue | null][];
let adds: unknown[];
let box: HTMLElement;

function draw(fields: SettingField[], values: SettingTable, host = true) {
  writes = [];
  adds = [];
  box = document.createElement("div");
  document.body.replaceChildren(box);
  drawSiteSettings(box, fields, values, {
    write: async (changes) => {
      writes.push(...changes);
      return true;
    },
    add: host
      ? async (path, name, entry) => {
          adds.push([path, name, structuredClone(entry)]);
          return `${name.toLowerCase()}-id`;
        }
      : undefined,
    actions: [{ id: "connect", label: "Connect" }],
    run: async () => {},
  });
}

const flush = () => new Promise((r) => setTimeout(r, 5));
const find = <T extends HTMLElement = HTMLElement>(css: string) => box.querySelector<T>(css)!;
const head = (id: string) => find(`[data-entry="services:${id}"] > .moss-disclosure__head`);
const at = (path: string) => find(`[data-path="${path}"]`);
const commit = async (el: HTMLInputElement, value: string) => {
  el.value = value;
  el.dispatchEvent(new Event("blur"));
  await flush();
};
const choose = async (el: HTMLSelectElement, value: string) => {
  el.value = value;
  el.dispatchEvent(new Event("change"));
  await flush();
};
const WALK = { name: "Walk", per_hour: 4000, hours: { min: 2, max: 6 }, deposit: { percent: 50 } };

describe("an entry of a list", () => {
  it("rests as its name and the members its manifest prints, each in its own unit", () => {
    draw([CURRENCY, SERVICES], { currency: "usd", services: { walk: { ...WALK } } });
    expect(head("walk").getAttribute("aria-expanded")).toBe("false");
    expect(head("walk").textContent).toBe("Walk$40 an hour · 2–6 hours · Deposit 50%");
    expect(find('[data-entry="services:walk"] input')).toBeNull();
  });

  it("opens one at a time, and an edit keeps it open and refreshes its line", async () => {
    draw([CURRENCY, SERVICES], { currency: "usd", services: { walk: { ...WALK }, call: { name: "Call" } } });
    head("walk").click();
    head("call").click();
    expect(head("walk").getAttribute("aria-expanded")).toBe("false");
    head("walk").click();
    await commit(at("services/walk/name").querySelector("input")!, "Long walk");
    expect(head("walk").textContent).toContain("Long walk");
    expect(head("walk").getAttribute("aria-expanded")).toBe("true");
  });

  it("says closed what is wrong inside, and stops when it is put right", async () => {
    const field: SettingField = { ...SERVICES, items: { key: "", type: "object", fields: [{ key: "name", type: "string", label: "Name", pattern: "^[A-Z]", pattern_message: "Start with a capital." }] }, summary: [] };
    draw([field], { services: { walk: { name: "walk" } } });
    const problem = () => find('[data-entry="services:walk"] .moss-disclosure__problem');
    expect(problem().hidden).toBe(false);
    expect(problem().textContent).toBe("Start with a capital.");
    head("walk").click();
    expect(problem().hidden).toBe(true);
    await commit(at("services/walk/name").querySelector("input")!, "Walk");
    head("walk").click();
    expect(problem().hidden).toBe(true);
    head("walk").click();
    await commit(at("services/walk/name").querySelector("input")!, "low");
    head("walk").click();
    expect(problem().textContent).toBe("Start with a capital.");
  });

  it("is added by its name, in one call the host answers with the id", async () => {
    const values: SettingTable = { services: { walk: { name: "Walk" } }, order: ["walk"] };
    draw([SERVICES], values);
    head("walk").click();
    find('[data-action="add"]').click();
    await commit(find<HTMLInputElement>(".moss-site-settings-add input"), "Tour");
    expect(adds).toEqual([[["services"], "Tour", { charge: "hourly", hours: { min: 1, max: 4 } }]]);
    expect(writes).toEqual([]);
    expect(head("tour-id").textContent).toContain("Tour");
    expect(head("tour-id").getAttribute("aria-expanded")).toBe("true");
    expect(head("walk").getAttribute("aria-expanded")).toBe("false");
    expect(at("services/tour-id/charge").contains(document.activeElement)).toBe(true);
    expect(values.order).toEqual(["walk", "tour-id"]);
  });

  it("is added by a typed id where the host cannot make one", () => {
    draw([SERVICES], { services: {} }, false);
    expect(find(".moss-site-settings-add input")).not.toBeNull();
  });

  it("is moved by writing the order beside its map, keeping the button's focus", async () => {
    draw([SERVICES], { services: { a: { name: "A" }, b: { name: "B" }, c: { name: "C" } }, order: ["c", "a"] });
    const order = () => [...box.querySelectorAll<HTMLElement>("[data-entry]")].map((e) => e.dataset.entry!.split(":")[1]);
    expect(order()).toEqual(["c", "a", "b"]);
    head("a").click();
    const up = () => find<HTMLButtonElement>('[data-entry="services:a"] [data-action="move_up"]');
    up().focus();
    up().click();
    await flush();
    expect(writes).toEqual([[["order"], ["a", "c", "b"]]]);
    expect(order()).toEqual(["a", "c", "b"]);
    expect(up().disabled).toBe(true);
    expect(head("a").getAttribute("aria-expanded")).toBe("true");
  });
});

describe("questions, kept in two maps", () => {
  const open = () => {
    draw([SERVICES], { services: { walk: { ...WALK, fields: { meet: "required", allergies: "optional" }, labels: { meet: "Where shall we meet?" } } } });
    head("walk").click();
    at("services/walk/fields").querySelector<HTMLElement>(".moss-disclosure__head")!.click();
  };
  const questions = () => [...box.querySelectorAll<HTMLElement>(".moss-setting-named")];

  it("are one folded list of a question and whether it is required, with no second list", () => {
    open();
    expect(at("services/walk/fields").querySelector(".moss-disclosure__head")!.textContent).toBe("Questions2");
    expect(find('[data-path="services/walk/labels"]')).toBeNull();
    expect(questions().map((q) => q.querySelector("input")!.value)).toEqual(["Where shall we meet?", "allergies"]);
  });

  it("save their wording beside them, under the same id", async () => {
    open();
    await commit(questions()[1]!.querySelector("input")!, "Any allergies?");
    await choose(questions()[1]!.querySelector("select")!, "required");
    expect(writes).toEqual([
      [["services", "walk", "labels", "allergies"], "Any allergies?"],
      [["services", "walk", "fields", "allergies"], "required"],
    ]);
  });

  it("are added by their wording", async () => {
    open();
    const list = at("services/walk/fields");
    list.querySelector<HTMLElement>('[data-action="add"]')!.click();
    await commit(list.querySelector<HTMLInputElement>(".moss-site-settings-add input")!, "Name");
    expect(adds).toEqual([[["services", "walk", "fields"], "Name", "optional"]]);
    expect(questions()[2]!.querySelector("input")!.value).toBe("Name");
    expect(list.querySelector(".moss-disclosure__summary")!.textContent).toBe("3");
  });
});

describe("money", () => {
  const rate = () => at("services/walk/per_hour").querySelector("input")!;

  it("in a currency with no decimals is stored as typed", async () => {
    draw([CURRENCY, SERVICES], { currency: "jpy", services: { walk: { ...WALK, per_hour: 3000 } } });
    head("walk").click();
    expect(rate().value).toBe("3000");
    await commit(rate(), "4000");
    expect(writes).toEqual([[["services", "walk", "per_hour"], 4000]]);
  });

  it("follows a new currency without rewriting what is stored", async () => {
    draw([CURRENCY, SERVICES], { currency: "usd", services: { walk: { ...WALK } } });
    head("walk").click();
    expect(rate().value).toBe("40.00");
    await choose(at("currency").querySelector("select")!, "jpy");
    expect(rate().value).toBe("4000");
    expect(writes).toEqual([[["currency"], "jpy"]]);
  });

  it("is kept in the case the manifest declares its options in", async () => {
    draw([{ ...CURRENCY, options: [{ value: "USD", label: "USD" }, { value: "JPY", label: "JPY" }] }], { currency: "USD" });
    await choose(at("currency").querySelector("select")!, "JPY");
    expect(writes).toEqual([[["currency"], "JPY"]]);
  });

  it("is its manifest's scale until a currency is chosen", () => {
    draw([CURRENCY, SERVICES], { services: { walk: { ...WALK } } });
    head("walk").click();
    expect(rate().value).toBe("40.00");
    expect(at("services/walk/per_hour").textContent).not.toContain("$");
  });
});

describe("a stored value outside the choices", () => {
  it("is shown, and survives saving another field", async () => {
    const values: SettingTable = { currency: "isk", zone: "Mars/Olympus", kind: "odd", every: 45, note: "" };
    const fields: SettingField[] = [
      CURRENCY,
      { key: "zone", type: "string", label: "Zone", format: "timezone" },
      { key: "kind", type: "string", label: "Kind", options: [{ value: "a", label: "A" }, { value: "b", label: "B" }] },
      { key: "more", type: "string", label: "More", when: { kind: "a" } },
      { key: "every", type: "number", label: "Every", unit: "minutes", suggest: [{ value: 30 }, { value: 60 }] },
      { key: "note", type: "string", label: "Note" },
    ];
    draw(fields, values);
    for (const key of ["currency", "zone", "kind", "every"]) expect(at(key).querySelector("select")!.value).toBe(String(values[key]));
    await commit(at("note").querySelector("input")!, "Hello");
    expect(writes).toEqual([[["note"], "Hello"]]);
    expect(values).toMatchObject({ currency: "isk", zone: "Mars/Olympus", kind: "odd", every: 45 });
  });

  it("is the same currency whatever its case", () => {
    draw([CURRENCY], { currency: "USD" });
    const select = at("currency").querySelector("select")!;
    expect(select.value).toBe("USD");
    expect([...select.options].length).toBe(2);
  });
});

describe("a number with suggestions", () => {
  const field: SettingField = { key: "every", type: "number", label: "Every", unit: "minutes", suggest: [{ value: 30 }, { value: 60 }, { value: 120, label: "2 hours" }] };

  it("says nothing is chosen until one is, and stores a number", async () => {
    draw([field], {});
    const select = at("every").querySelector("select")!;
    expect([...select.options].map((o) => o.textContent)).toEqual(["Choose…", "30 minutes", "60 minutes", "2 hours", "Other…"]);
    await choose(select, "120");
    expect(writes).toEqual([[["every"], 120]]);
  });

  it("turns into the input under Other", async () => {
    draw([field], { every: 30 });
    await choose(at("every").querySelector("select")!, "other");
    const input = at("every").querySelector("input")!;
    expect(input.value).toBe("30");
    await commit(input, "45");
    expect(writes).toEqual([[["every"], 45]]);
  });
});

describe("the times of a day", () => {
  const OPEN: SettingField = { key: "open", type: "object", label: "Opening hours", fields: [{ key: "mon", type: "array", label: "Monday", items: { key: "", type: "string", format: "time-range", pattern: "^\\d\\d:\\d\\d-\\d\\d:\\d\\d$" } }] };
  const day = () => at("open/mon");
  const sw = () => day().querySelector<HTMLElement>('[role="switch"]')!;

  it("are a switch and choices, with nothing to type", async () => {
    draw([OPEN], { open: { mon: [] } });
    expect(sw().getAttribute("aria-checked")).toBe("false");
    expect(day().querySelector("input")).toBeNull();
    sw().click();
    await flush();
    expect(writes).toEqual([[["open", "mon"], ["09:00-17:00"]]]);
    day().querySelector<HTMLElement>('[aria-label$="Add a time"]')!.click();
    await flush();
    expect(writes[1]).toEqual([["open", "mon"], ["09:00-17:00", "18:00-22:00"]]);
    await choose(day().querySelectorAll("select")[2]!, "18:30");
    expect(writes[2]).toEqual([["open", "mon"], ["09:00-17:00", "18:30-22:00"]]);
    day().querySelector<HTMLElement>('[aria-label$="Remove"]')!.click();
    await flush();
    expect(writes[3]).toEqual([["open", "mon"], ["18:30-22:00"]]);
    sw().click();
    await flush();
    expect(writes[4]).toEqual([["open", "mon"], []]);
  });

  it("refuse an end before its start, and keep the pair to be put right", async () => {
    draw([OPEN], { open: { mon: ["09:00-17:00"] } });
    await choose(day().querySelectorAll("select")[1]!, "08:00");
    expect(writes).toEqual([]);
    expect(day().textContent).toContain("The end must be after the start.");
    await choose(day().querySelectorAll("select")[0]!, "07:00");
    expect(writes).toEqual([[["open", "mon"], ["07:00-08:00"]]]);
  });

  it("keep another spelling as text", () => {
    draw([OPEN], { open: { mon: ["9-5"] } });
    expect(day().querySelector("input")!.value).toBe("9-5");
  });
});

describe("every control", () => {
  it("has an accessible name", () => {
    draw([CURRENCY, SERVICES, { key: "zone", type: "string", label: "Zone", format: "timezone" }, { key: "note", type: "string" }], { currency: "usd", services: { walk: { ...WALK, fields: { a: "optional" } } } });
    head("walk").click();
    at("services/walk/fields").querySelector<HTMLElement>(".moss-disclosure__head")!.click();
    const controls = [...box.querySelectorAll<HTMLElement>("input, select, [role=switch], [role=radiogroup]")];
    expect(controls.length).toBeGreaterThan(8);
    expect(controls.filter((c) => !c.getAttribute("aria-label")).map((c) => c.outerHTML)).toEqual([]);
  });

  it("is drawn the same outside a site's settings", () => {
    const among: SettingField[] = [CURRENCY, { key: "price", type: "number", label: "Price", format: "money" }];
    const price = drawFieldInput(among[1]!, 4000, { among, values: { currency: "jpy" } });
    expect(price.el.querySelector("input")!.value).toBe("4000");
    expect(price.value()).toBe(4000);
  });
});

describe("a folded field", () => {
  it("stands after the buttons, as its label and a count", () => {
    draw([{ key: "words", type: "object", label: "Wording", fold: true, fields: [{ key: "go", type: "string", label: "Go", placeholder: "Continue" }, { key: "back", type: "string", label: "Back" }] }, { key: "note", type: "string", label: "Note" }], { words: { go: "Next" } });
    const order = [...box.children].map((el) => (el as HTMLElement).dataset.field ?? el.className);
    expect(order).toEqual(["note", "moss-site-settings-actions", "words"]);
    expect(find('[data-field="words"] .moss-disclosure__head').textContent).toBe("Wording1");
    find('[data-field="words"] .moss-disclosure__head').click();
    expect(at("words/go").querySelector("input")!.value).toBe("Next");
  });
});

it("translates a suggestion's words", () => {
  const [field] = translateFields([{ key: "n", type: "number", suggest: [{ value: 60, label: "1 hour" }] }], { de: { "1 hour": "1 Stunde" } }, "de");
  expect(field!.suggest).toEqual([{ value: 60, label: "1 Stunde" }]);
});
