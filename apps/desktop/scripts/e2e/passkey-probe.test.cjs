const { verdict } = require("./passkey-probe.cjs");

const clean = { publicKeyCredential: "undefined" };

test("both surfaces report and see no passkey API: pass", () => {
  expect(verdict({ panel: clean, popup: clean }).code).toBe(0);
});

test("a surface offered a passkey: fail", () => {
  expect(verdict({ panel: clean, popup: { publicKeyCredential: "function" } }).code).toBe(1);
});

test("a surface that never reports is not a pass", () => {
  expect(verdict({ panel: clean }).code).not.toBe(0);
});
