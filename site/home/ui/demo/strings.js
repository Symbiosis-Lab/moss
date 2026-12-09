// A marker's own UI strings, per locale, and the window's (app-window.html bundles this file). Nothing else writes this map — scene text
// (the sample Markdown a scene types) lives in scenes/*.json, not here.

const STRINGS = {
  en: {
    play: 'Play',
    stop: 'Stop',
    frame: 'Interactive moss editor demonstration',
    error: 'The interactive editor could not load',
    window: 'Interactive moss window: the editor and the page preview',
    previewFrame: 'Page preview',
    previewElsewhere: 'This link leaves the sample folder. On your site it opens as usual.',
    onlyInApp: 'Only in the moss app',
  },
  'zh-hant': {
    play: '播放',
    stop: '停止',
    frame: '青苔編輯器互動示範',
    error: '無法載入互動編輯器',
    window: '青苔視窗互動示範：編輯器與頁面預覽',
    previewFrame: '頁面預覽',
    previewElsewhere: '這個連結通往範例資料夾之外。在你的網站上會照常打開。',
    onlyInApp: '僅在青苔應用中',
  },
  'zh-hans': {
    play: '播放',
    stop: '停止',
    frame: '青苔编辑器交互演示',
    error: '无法加载交互编辑器',
    window: '青苔窗口交互演示：编辑器与页面预览',
    previewFrame: '页面预览',
    previewElsewhere: '这个链接通往示例文件夹之外。在你的网站上会照常打开。',
    onlyInApp: '仅在青苔应用中',
  },
};

/** Looks up `key` for `locale`, falling back to `en`. */
export function string(locale, key) {
  return STRINGS[locale]?.[key] ?? STRINGS.en[key] ?? '';
}
