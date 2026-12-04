import { describe, expect, it, vi } from "vitest";
import { mergeTypes, propertyType, registerMossPropertyTypes } from "../src/property-types";
import { initializeCore, MossSite } from "../src/core";
import { siteSchema } from "../src/schema";

const schema = (fields: Record<string, string>) => ({
  fields: new Map(Object.entries(fields).map(([name, widget]) => [name, { name, widget, type: "", description: "", group: "" }])),
});

function mockPlugin(options: {
  typesJson?: string;
  registerPropertyType?: (name: string, type: string) => void;
}) {
  const write = vi.fn();
  const setType = vi.fn();
  const exists = vi.fn(async () => options.typesJson !== undefined);
  const read = vi.fn(async () => options.typesJson ?? "");
  const plugin = {
    app: {
      vault: { configDir: ".obsidian", adapter: { exists, read, write } },
      metadataTypeManager: { setType },
    },
    ...(options.registerPropertyType ? { registerPropertyType: options.registerPropertyType } : {}),
  };
  return { plugin, write, setType, exists, read };
}

describe("propertyType", () => {
  it("maps widgets to Obsidian types", () => {
    expect(propertyType({ name: "draft", widget: "checkbox" })).toBe("checkbox");
    expect(propertyType({ name: "date", widget: "date-picker" })).toBe("date");
    expect(propertyType({ name: "weight", widget: "number-input" })).toBe("number");
    expect(propertyType({ name: "syndicate", widget: "tag-input" })).toBe("multitext");
    expect(propertyType({ name: "tags", widget: "tag-input" })).toBe("tags");
    expect(propertyType({ name: "title", widget: "text-input" })).toBe("text");
    expect(propertyType({ name: "x" })).toBe("text");
  });
});

describe("mergeTypes", () => {
  it("never overwrites a type the person set, and leaves text fields out", () => {
    const { types, added } = mergeTypes({ draft: "text", Date: "datetime" }, schema({ draft: "checkbox", date: "date-picker", order: "number-input", title: "text-input" }));
    expect(types).toEqual({ draft: "text", Date: "datetime", order: "number" });
    expect(added).toEqual(["order"]);
  });

  it("types the real moss schema", () => {
    initializeCore();
    const { types } = mergeTypes({}, siteSchema(new MossSite(JSON.stringify({ files: [], lang: "en" }))));
    expect(types).toMatchObject({ draft: "checkbox", syndicate: "multitext", order: "number" });
    expect(types.title).toBeUndefined();
  });
});

describe("registerMossPropertyTypes", () => {
  it("registers non-text types via Plugin.registerPropertyType on Obsidian 1.16+ without writing types.json", async () => {
    const registerPropertyType = vi.fn();
    const { plugin, write, setType } = mockPlugin({ registerPropertyType });
    const result = await registerMossPropertyTypes(
      plugin as never,
      schema({ draft: "checkbox", date: "date-picker", title: "text-input", tags: "tag-input" }),
    );
    expect(result).toEqual({ status: "registered", added: ["draft", "date", "tags"] });
    expect(registerPropertyType.mock.calls).toEqual([
      ["draft", "checkbox"],
      ["date", "date"],
      ["tags", "tags"],
    ]);
    expect(write).not.toHaveBeenCalled();
    expect(setType).not.toHaveBeenCalled();
  });

  it("never registers over or modifies types already present in a person's types.json", async () => {
    const registerPropertyType = vi.fn();
    const { plugin, write, setType } = mockPlugin({
      typesJson: JSON.stringify({ types: { draft: "text", Date: "datetime" } }),
      registerPropertyType,
    });
    const result = await registerMossPropertyTypes(
      plugin as never,
      schema({ draft: "checkbox", date: "date-picker", order: "number-input" }),
    );
    expect(result).toEqual({ status: "registered", added: ["order"] });
    expect(registerPropertyType.mock.calls).toEqual([["order", "number"]]);
    expect(write).not.toHaveBeenCalled();
    expect(setType).not.toHaveBeenCalled();
  });

  it("does not re-register fields already tracked in the session set", async () => {
    const registerPropertyType = vi.fn();
    const { plugin } = mockPlugin({ registerPropertyType });
    const tracked = new Set<string>();
    const fields = schema({ draft: "checkbox", date: "date-picker" });
    expect(await registerMossPropertyTypes(plugin as never, fields, tracked)).toEqual({
      status: "registered",
      added: ["draft", "date"],
    });
    expect(await registerMossPropertyTypes(plugin as never, fields, tracked)).toEqual({
      status: "registered",
      added: [],
    });
    expect(registerPropertyType).toHaveBeenCalledTimes(2);
  });

  it("leaves an unreadable types.json untouched and registers nothing", async () => {
    for (const text of ["{ not json", "null", "[]", '{"types": []}']) {
      const registerPropertyType = vi.fn();
      const { plugin, write, setType } = mockPlugin({ typesJson: text, registerPropertyType });
      expect(await registerMossPropertyTypes(plugin as never, schema({ draft: "checkbox" }))).toEqual({
        status: "unreadable",
        path: ".obsidian/types.json",
      });
      expect(registerPropertyType).not.toHaveBeenCalled();
      expect(write).not.toHaveBeenCalled();
      expect(setType).not.toHaveBeenCalled();
    }
  });

  it("is a no-op on Obsidian versions without registerPropertyType, writing nothing and calling no private API", async () => {
    const { plugin, write, setType, exists, read } = mockPlugin({
      typesJson: JSON.stringify({ types: { draft: "text" } }),
    });
    const result = await registerMossPropertyTypes(
      plugin as never,
      schema({ draft: "checkbox", date: "date-picker" }),
    );
    expect(result).toEqual({ status: "unsupported" });
    expect(write).not.toHaveBeenCalled();
    expect(setType).not.toHaveBeenCalled();
    expect(exists).not.toHaveBeenCalled();
    expect(read).not.toHaveBeenCalled();
  });
});
