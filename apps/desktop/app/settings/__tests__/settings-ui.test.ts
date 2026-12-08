/**
 * Unit tests for settings-ui utility functions.
 *
 * These factory functions wrap design system primitives to provide
 * consistent element creation across all settings sections.
 */

import { describe, it, test, expect } from 'vitest';
import { createInfoRow, createFormField, createStatusIndicator, createSettingRow } from '../settings-ui';

describe('settings-ui', () => {
  describe('createInfoRow', () => {
    it('returns a .moss-field--inline container', () => {
      const row = createInfoRow('Label', 'Value');
      expect(row.classList.contains('moss-field')).toBe(true);
      expect(row.classList.contains('moss-field--inline')).toBe(true);
    });

    it('contains a .moss-label span with the given label text', () => {
      const row = createInfoRow('Site URL', 'https://example.com');
      const label = row.querySelector('.moss-label');
      expect(label).not.toBeNull();
      expect(label?.tagName.toLowerCase()).toBe('span');
      expect(label?.textContent).toBe('Site URL');
    });

    it('wraps a string value in a .moss-field-body span', () => {
      const row = createInfoRow('Folder', '/Users/test/site');
      const children = Array.from(row.children);
      expect(children.length).toBe(2);
      expect(children[1].textContent).toBe('/Users/test/site');
      expect(children[1].classList.contains('moss-field-body')).toBe(true);
    });

    it('makes the provided HTMLElement the .moss-field-body', () => {
      const link = document.createElement('a');
      link.href = 'https://example.com';
      link.textContent = 'example.com';

      const row = createInfoRow('URL', link);
      expect(row.contains(link)).toBe(true);
      expect(link.classList.contains('moss-field-body')).toBe(true);
    });
  });

  describe('createFormField', () => {
    it('returns a .moss-field container', () => {
      const input = document.createElement('input');
      const field = createFormField('Site name', input);
      expect(field.classList.contains('moss-field')).toBe(true);
    });

    it('does not have .moss-field--inline class', () => {
      const input = document.createElement('input');
      const field = createFormField('Site name', input);
      expect(field.classList.contains('moss-field--inline')).toBe(false);
    });

    it('contains a <label> with .moss-label class', () => {
      const input = document.createElement('input');
      const field = createFormField('Site name', input);
      const label = field.querySelector('label.moss-label');
      expect(label).not.toBeNull();
      expect(label?.textContent).toBe('Site name');
    });

    it('contains the provided input element', () => {
      const input = document.createElement('input');
      input.type = 'text';
      const field = createFormField('Name', input);
      expect(field.contains(input)).toBe(true);
    });

    it('adds .moss-input class to the input element', () => {
      const input = document.createElement('input');
      const field = createFormField('Name', input);
      const inputEl = field.querySelector('input');
      expect(inputEl?.classList.contains('moss-input')).toBe(true);
    });

    it('adds .moss-input to a plain select element (no existing class)', () => {
      const select = document.createElement('select');
      const field = createFormField('Generator', select);
      expect(field.contains(select)).toBe(true);
      expect(select.classList.contains('moss-input')).toBe(true);
    });

    it('does not add .moss-input when element already has a class', () => {
      const select = document.createElement('select');
      select.className = 'moss-toggle';
      createFormField('Branch', select);
      expect(select.classList.contains('moss-input')).toBe(false);
      expect(select.classList.contains('moss-toggle')).toBe(true);
    });
  });

  describe('createStatusIndicator', () => {
    it('returns an element with .moss-status-indicator class', () => {
      const dot = createStatusIndicator(true);
      expect(dot.classList.contains('moss-status-indicator')).toBe(true);
    });

    it('adds .moss-status-active when active is true', () => {
      const dot = createStatusIndicator(true);
      expect(dot.classList.contains('moss-status-active')).toBe(true);
    });

    it('does not add .moss-status-active when active is false', () => {
      const dot = createStatusIndicator(false);
      expect(dot.classList.contains('moss-status-active')).toBe(false);
    });

    it('returns a <span> element', () => {
      const dot = createStatusIndicator(true);
      expect(dot.tagName.toLowerCase()).toBe('span');
    });
  });
});

describe("createSettingRow", () => {
  test("renders label, description, and control in the setting-row grammar", () => {
    const control = document.createElement("select");
    const row = createSettingRow("Language", "Changing the language restarts moss.", control);
    expect(row.className).toBe("moss-setting-row");
    expect(row.querySelector(".moss-setting-row__label")?.textContent).toBe("Language");
    expect(row.querySelector(".moss-setting-row__description")?.textContent).toBe(
      "Changing the language restarts moss.",
    );
    expect(row.lastElementChild).toBe(control);
  });

  test("omits the description element when not given", () => {
    const row = createSettingRow("Usage data", undefined, document.createElement("div"));
    expect(row.querySelector(".moss-setting-row__description")).toBeNull();
  });
});
