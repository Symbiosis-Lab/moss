import { describe, expect, it } from 'vitest';
import { UI_STRINGS, type AppLocale } from '../ui-strings';

// The app and the documentation use one word for each thing: setting,
// Publishing, home page, starter folder, template. These are the words they replaced.
const REPLACED: Partial<Record<AppLocale, RegExp>> = {
  en: /\b(property|properties|starters?(?! folder)|home file|remove field)\b|Deployment/i,
  de: /Eigenschaft|Bereitstellung|Start(seiten)?datei|Feld entfernen/i,
  'zh-hans': /属性|范例|主页/,
  // 範例街道 is the sample street address.
  'zh-hant': /屬性|範例(?!街道)|發布/,
};

describe('one word per thing', () => {
  for (const [locale, replaced] of Object.entries(REPLACED) as [AppLocale, RegExp][]) {
    it(`${locale} uses none of the replaced words`, () => {
      const old = Object.entries(UI_STRINGS[locale]).filter(([, value]) => replaced.test(value));
      expect(old).toEqual([]);
    });
  }

  // A template is a page to start new pages from; a ready-made site is a starter folder.
  it.each(Object.keys(UI_STRINGS) as AppLocale[])('%s calls no starter folder a template', (locale) => {
    const starter = Object.entries(UI_STRINGS[locale]).filter(([key]) => /starter|card_example/.test(key));
    expect(starter.length).toBeGreaterThan(0);
    expect(starter.filter(([, value]) => /template|vorlage|模板|範本/i.test(value))).toEqual([]);
  });
});
