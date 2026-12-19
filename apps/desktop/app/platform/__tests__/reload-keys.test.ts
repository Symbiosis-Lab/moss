import { readFileSync } from 'node:fs';
import { beforeAll, describe, expect, it } from 'vitest';
import { isReloadKey } from '../reload-keys';

const KEYS: [string, KeyboardEventInit, boolean][] = [
  ['Ctrl+R', { key: 'r', ctrlKey: true }, true],
  ['Cmd+R', { key: 'r', metaKey: true }, true],
  ['Ctrl+Shift+R', { key: 'R', ctrlKey: true, shiftKey: true }, true],
  ['F5', { key: 'F5' }, true],
  ['Ctrl+F5', { key: 'F5', ctrlKey: true }, true],
  ['r', { key: 'r' }, false],
  ['Ctrl+E', { key: 'e', ctrlKey: true }, false],
  ['Ctrl+Alt+R', { key: 'r', ctrlKey: true, altKey: true }, false],
];

const keydown = (init: KeyboardEventInit) =>
  new KeyboardEvent('keydown', { ...init, bubbles: true, cancelable: true });

describe('isReloadKey', () => {
  it.each(KEYS)('%s → %s', (_, init, reload) => {
    expect(isReloadKey(keydown(init))).toBe(reload);
  });
});

// The browser-panel's init script (plugins/commands.rs) cannot import the
// module above, so it repeats the rule; this keeps the two on the same keys.
describe('RELOAD_KEYS_SCRIPT', () => {
  beforeAll(() => {
    const rust = readFileSync('../../crates/moss-desktop/src/plugins/commands.rs', 'utf8');
    const script = /RELOAD_KEYS_SCRIPT: &str = r#"([\s\S]*?)"#;/.exec(rust)?.[1];
    expect(script).toBeDefined();
    new Function(script!)();
  });

  it.each(KEYS)('%s → %s', (_, init, reload) => {
    const event = keydown(init);
    document.body.dispatchEvent(event);
    expect(event.defaultPrevented).toBe(reload);
  });
});
