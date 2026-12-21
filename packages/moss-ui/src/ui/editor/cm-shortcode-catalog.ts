/**
 * The shortcode catalog: what the insert menu (`/` and the margin `+`) and the
 * fence completion offer, how each entry is presented (localized strings), and the
 * one template-insertion path they all share. Data, with one function; the
 * completion flow that reads it is `cm-completion.ts`.
 */

import { snippet, startCompletion } from '@codemirror/autocomplete';
import type { EditorView } from '@codemirror/view';
import { getLocale } from "../i18n/index";
import type { AppLocale } from "../i18n/index";
import { beginPending } from './cm/pending-insert';
import type { ExtKind } from '@symbiosis-lab/moss-syntax';
import { SHORTCODES } from '@symbiosis-lab/moss-syntax';

/** Chips that open the file picker instead of inserting a bare template. */
export type MediaPickKind = 'media' | 'gallery' | 'hero';

// ---------------------------------------------------------------------------
// Slash-menu / fence-autocomplete localised strings
// Keys are added to UiStringMap by the orchestrator; strings live here so
// the catalog can be built at call time (after locale is known), not at
// module-load time.
// ---------------------------------------------------------------------------

export type SlashKey =
  | 'slash.grid.label'
  | 'slash.grid.detail'
  | 'slash.grid.per_line_hint'
  | 'slash.grid.wide_hint'
  | 'slash.grid.scroll_hint'
  | 'slash.grid.label_hint'
  | 'slash.grid.collage_hint'
  | 'slash.grid.rows_hint'
  | 'slash.hero.label'
  | 'slash.hero.detail'
  | 'slash.hero.image_hint'
  | 'slash.hero.wide_hint'
  | 'slash.hero.alt_hint'
  | 'slash.hero.caption_hint'
  | 'slash.hero.header_hint'
  | 'slash.hero.mobile_hint'
  | 'slash.hero.align_hint'
  | 'slash.hero.panel_hint'
  | 'slash.hero.fade_hint'
  | 'slash.hero.max_height_hint'
  | 'slash.hero.dark_hint'
  | 'slash.hero.from_hint'
  | 'slash.gallery.label'
  | 'slash.gallery.detail'
  | 'slash.gallery.per_line_hint'
  | 'slash.buttons.label'
  | 'slash.buttons.detail'
  | 'slash.subscribe.label'
  | 'slash.subscribe.detail'
  | 'slash.subscribe.button_hint'
  | 'slash.subscribe.placeholder_hint'
  | 'slash.recent.label'
  | 'slash.recent.detail'
  | 'slash.recent.count_hint'
  | 'slash.recent.since_hint'
  | 'slash.recent.last_hint'
  | 'slash.form.label'
  | 'slash.form.detail'
  | 'slash.form.next_hint'
  | 'slash.form.button_hint'
  | 'slash.h1.label'
  | 'slash.h2.label'
  | 'slash.h3.label'
  | 'slash.ul.label'
  | 'slash.task.label'
  | 'slash.ol.label'
  | 'slash.bq.label'
  | 'slash.callout.label'
  | 'slash.code.label'
  | 'slash.math.label'
  | 'slash.imath.label'
  | 'slash.hr.label'
  | 'slash.page.label'
  | 'slash.media.label'
  | 'slash.part.label'
  | 'slash.folderpages.label'
  | 'slash.latest.label'
  | 'slash.cell.label'
  | 'slash.button.label';

/** The ONE table for the shortcode names the menu and the fence completion show. Exported for the untranslated-
 * leakage guard (`i18n/no-untranslated-leakage.test.ts`), which used to see
 * only `UI_STRINGS` — so the six block-name labels sat untranslated here while
 * the guard reported a clean sweep. */
export const SLASH_STRINGS: Record<AppLocale, Record<SlashKey, string>> = {
  en: {
    'slash.grid.label': 'Grid',
    'slash.grid.detail': 'Multi-column layout for text and images',
    'slash.grid.per_line_hint': 'How many cards fit along one line',
    'slash.grid.wide_hint': 'width token: body | wide | page | screen',
    'slash.grid.scroll_hint': 'Keep cards on one line; readers scroll sideways',
    'slash.grid.label_hint': 'Name for the scrolling row (screen readers)',
    'slash.grid.collage_hint': 'The first picture large, the others beside it',
    'slash.grid.rows_hint': 'equal: every row as tall as the tallest',
    'slash.hero.label': 'Hero',
    'slash.hero.detail': 'Full-width banner with image and text',
    'slash.hero.image_hint': 'path to image file',
    'slash.hero.wide_hint': 'width token: body | wide | page | screen',
    'slash.hero.alt_hint': 'Describes the picture for screen readers',
    'slash.hero.caption_hint': 'Caption shown below the picture, never over it',
    'slash.hero.header_hint': 'over: lay the site header over the picture',
    'slash.hero.mobile_hint': 'overlay: keep the words on the picture on phones',
    'slash.hero.align_hint': 'end: put the words at the other side',
    'slash.hero.panel_hint': 'auto | none | always: a panel behind the words',
    'slash.hero.fade_hint': 'top: fade the picture into the page at its top',
    'slash.hero.max_height_hint': 'height cap: px, rem, vw or clamp()',
    'slash.hero.dark_hint': 'picture shown in dark mode',
    'slash.hero.from_hint': 'folder listing whose first page fills the hero',
    'slash.gallery.label': 'Gallery',
    'slash.gallery.detail': 'Photo grid',
    'slash.gallery.per_line_hint': 'How many photos fit along one line',
    'slash.buttons.label': 'Buttons',
    'slash.buttons.detail': 'Call-to-action button group',
    'slash.subscribe.label': 'Subscribe',
    'slash.subscribe.detail': 'Email signup form',
    'slash.subscribe.button_hint': 'button label text',
    'slash.subscribe.placeholder_hint': 'input placeholder',
    'slash.recent.label': 'Recent',
    'slash.recent.detail': 'List of recent posts',
    'slash.recent.count_hint': 'maximum posts (default 10)',
    'slash.recent.since_hint': 'posts on/after date (YYYY-MM-DD)',
    'slash.recent.last_hint': 'relative window: week | month | Nd',
    'slash.form.label': 'Form',
    'slash.form.detail': 'Request form, one field per line',
    'slash.form.next_hint': 'page shown after sending',
    'slash.form.button_hint': 'button label text',
    'slash.h1.label': 'Large heading',
    'slash.h2.label': 'Heading',
    'slash.h3.label': 'Small heading',
    'slash.ul.label': 'List',
    'slash.task.label': 'Task',
    'slash.ol.label': 'Numbered List',
    'slash.bq.label': 'Quote',
    'slash.callout.label': 'Callout',
    'slash.code.label': 'Code Block',
    'slash.math.label': 'Math Block',
    'slash.imath.label': 'Inline Math',
    'slash.hr.label': 'Divider',
    'slash.page.label': "Page or folder",
    'slash.media.label': "Picture or file",
    'slash.part.label': "Part of a page",
    'slash.folderpages.label': "A folder's pages",
    'slash.latest.label': "Latest from a folder",
    'slash.cell.label': "Cell",
    'slash.button.label': "Button",
  },
  de: {
    'slash.grid.label': 'Raster',
    'slash.grid.detail': 'Mehrspaltiges Layout für Text und Bilder',
    'slash.grid.per_line_hint': 'Wie viele Karten in eine Zeile passen',
    'slash.grid.wide_hint': 'Breitenwert: body | wide | page | screen',
    'slash.grid.scroll_hint': 'Karten in einer Zeile halten; Lesende scrollen seitlich',
    'slash.grid.label_hint': 'Name der scrollenden Zeile (für Screenreader)',
    'slash.grid.collage_hint': 'Das erste Bild groß, die anderen daneben',
    'slash.grid.rows_hint': 'equal: jede Reihe so hoch wie die höchste',
    'slash.hero.label': 'Bildbanner',
    'slash.hero.detail': 'Banner in voller Breite mit Bild und Text',
    'slash.hero.image_hint': 'Pfad zur Bilddatei',
    'slash.hero.wide_hint': 'Breitenwert: body | wide | page | screen',
    'slash.hero.alt_hint': 'Beschreibt das Bild für Screenreader',
    'slash.hero.caption_hint': 'Bildunterschrift unter dem Bild, nie darüber',
    'slash.hero.header_hint': 'over: den Seitenkopf über das Bild legen',
    'slash.hero.mobile_hint': 'overlay: den Text auf dem Handy auf dem Bild lassen',
    'slash.hero.align_hint': 'end: den Text auf die andere Seite setzen',
    'slash.hero.panel_hint': 'auto | none | always: eine Fläche hinter dem Text',
    'slash.hero.fade_hint': 'top: das Bild oben in die Seite ausblenden',
    'slash.hero.max_height_hint': 'Höhengrenze: px, rem, vw oder clamp()',
    'slash.hero.dark_hint': 'Bild im dunklen Modus',
    'slash.hero.from_hint': 'Ordnerliste, deren erste Seite das Banner füllt',
    'slash.gallery.label': 'Galerie',
    'slash.gallery.detail': 'Galerie als Bilderraster',
    'slash.gallery.per_line_hint': 'Wie viele Fotos in eine Zeile passen',
    'slash.buttons.label': 'Buttons',
    'slash.buttons.detail': 'Gruppe von Handlungsaufforderungs-Buttons',
    'slash.subscribe.label': 'Abonnieren',
    'slash.subscribe.detail': 'Formular zur E-Mail-Anmeldung',
    'slash.subscribe.button_hint': 'Beschriftung des Buttons',
    'slash.subscribe.placeholder_hint': 'Platzhalter im Eingabefeld',
    'slash.recent.label': 'Neueste Beiträge',
    'slash.recent.detail': 'Liste der neuesten Beiträge',
    'slash.recent.count_hint': 'Höchstzahl der Beiträge (Standard 10)',
    'slash.recent.since_hint': 'Beiträge ab diesem Datum (JJJJ-MM-TT)',
    'slash.recent.last_hint': 'Relativer Zeitraum: week | month | Nd',
    'slash.form.label': 'Formular',
    'slash.form.detail': 'Anfrageformular, ein Feld pro Zeile',
    'slash.form.next_hint': 'Seite nach dem Absenden',
    'slash.form.button_hint': 'Beschriftung des Buttons',
    'slash.h1.label': 'Große Überschrift',
    'slash.h2.label': 'Überschrift',
    'slash.h3.label': 'Kleine Überschrift',
    'slash.ul.label': 'Liste',
    'slash.task.label': 'Aufgabe',
    'slash.ol.label': 'Nummerierte Liste',
    'slash.bq.label': 'Zitat',
    'slash.callout.label': 'Hinweisbox',
    'slash.code.label': 'Codeblock',
    'slash.math.label': 'Formelblock',
    'slash.imath.label': 'Formel im Text',
    'slash.hr.label': 'Trennlinie',
    'slash.page.label': "Seite oder Ordner",
    'slash.media.label': "Bild oder Datei",
    'slash.part.label': "Teil einer Seite",
    'slash.folderpages.label': "Seiten eines Ordners",
    'slash.latest.label': "Neueste aus einem Ordner",
    'slash.cell.label': "Zelle",
    'slash.button.label': "Schaltfläche",
  },
  'zh-hans': {
    'slash.grid.label': '网格',
    'slash.grid.detail': '多列文字与图片布局',
    'slash.grid.per_line_hint': '一行放几张卡片',
    'slash.grid.wide_hint': '宽度模式：body | wide | page | screen',
    'slash.grid.scroll_hint': '让卡片排成一行，读者左右滑动查看',
    'slash.grid.label_hint': '这一行的名称（供屏幕阅读器使用）',
    'slash.grid.collage_hint': '第一张图放大，其余排在旁边',
    'slash.grid.rows_hint': 'equal：每一排都和最高的一排一样高',
    'slash.hero.label': '首图横幅',
    'slash.hero.detail': '带图片和文字的全宽横幅',
    'slash.hero.image_hint': '图片文件路径',
    'slash.hero.wide_hint': '宽度模式：body | wide | page | screen',
    'slash.hero.alt_hint': '为读屏软件描述这张图',
    'slash.hero.caption_hint': '显示在图片下方的说明，不压在图上',
    'slash.hero.header_hint': 'over：网站页头叠在图片上',
    'slash.hero.mobile_hint': 'overlay：手机上文字仍叠在图片上',
    'slash.hero.align_hint': 'end：文字放到另一侧',
    'slash.hero.panel_hint': 'auto | none | always：文字背后的底板',
    'slash.hero.fade_hint': 'top：让图片顶部淡入页面',
    'slash.hero.max_height_hint': '高度上限：px、rem、vw 或 clamp()',
    'slash.hero.dark_hint': '深色模式下显示的图片',
    'slash.hero.from_hint': '以其第一页填充横幅的文件夹列表',
    'slash.gallery.label': '相册',
    'slash.gallery.detail': '图片网格相册',
    'slash.gallery.per_line_hint': '一行放几张照片',
    'slash.buttons.label': '按钮组',
    'slash.buttons.detail': '行动号召按钮组',
    'slash.subscribe.label': '订阅',
    'slash.subscribe.detail': '邮件订阅表单',
    'slash.subscribe.button_hint': '按钮文字',
    'slash.subscribe.placeholder_hint': '输入框占位文字',
    'slash.recent.label': '最新文章',
    'slash.recent.detail': '最新文章列表',
    'slash.recent.count_hint': '最多显示文章数（默认 10）',
    'slash.recent.since_hint': '显示此日期及之后的文章（YYYY-MM-DD）',
    'slash.recent.last_hint': '相对时间范围：week | month | Nd',
    'slash.form.label': '表单',
    'slash.form.detail': '申请表单，每行一个字段',
    'slash.form.next_hint': '提交后显示的页面',
    'slash.form.button_hint': '按钮文字',
    'slash.h1.label': '大标题',
    'slash.h2.label': '标题',
    'slash.h3.label': '小标题',
    'slash.ul.label': '列表',
    'slash.task.label': '任务',
    'slash.ol.label': '编号列表',
    'slash.bq.label': '引用',
    'slash.callout.label': '标注',
    'slash.code.label': '代码块',
    'slash.math.label': '公式块',
    'slash.imath.label': '行内公式',
    'slash.hr.label': '分隔线',
    'slash.page.label': "页面或文件夹",
    'slash.media.label': "图片或文件",
    'slash.part.label': "页面的一部分",
    'slash.folderpages.label': "文件夹中的页面",
    'slash.latest.label': "文件夹的最新内容",
    'slash.cell.label': "单元格",
    'slash.button.label': "按钮",
  },
  'zh-hant': {
    'slash.grid.label': '網格',
    'slash.grid.detail': '多欄文字與圖片佈局',
    'slash.grid.per_line_hint': '一行放幾張卡片',
    'slash.grid.wide_hint': '寬度模式：body | wide | page | screen',
    'slash.grid.scroll_hint': '讓卡片排成一行，讀者左右滑動查看',
    'slash.grid.label_hint': '這一行的名稱（供螢幕閱讀器使用）',
    'slash.grid.collage_hint': '第一張圖放大，其餘排在旁邊',
    'slash.grid.rows_hint': 'equal：每一排都和最高的一排一樣高',
    'slash.hero.label': '首圖橫幅',
    'slash.hero.detail': '帶圖片和文字的全寬橫幅',
    'slash.hero.image_hint': '圖片檔案路徑',
    'slash.hero.wide_hint': '寬度模式：body | wide | page | screen',
    'slash.hero.alt_hint': '為讀屏軟體描述這張圖',
    'slash.hero.caption_hint': '顯示在圖片下方的說明，不壓在圖上',
    'slash.hero.header_hint': 'over：網站頁首疊在圖片上',
    'slash.hero.mobile_hint': 'overlay：手機上文字仍疊在圖片上',
    'slash.hero.align_hint': 'end：文字放到另一側',
    'slash.hero.panel_hint': 'auto | none | always：文字背後的底板',
    'slash.hero.fade_hint': 'top：讓圖片頂部淡入頁面',
    'slash.hero.max_height_hint': '高度上限：px、rem、vw 或 clamp()',
    'slash.hero.dark_hint': '深色模式下顯示的圖片',
    'slash.hero.from_hint': '以其第一頁填充橫幅的資料夾列表',
    'slash.gallery.label': '相簿',
    'slash.gallery.detail': '圖片網格相簿',
    'slash.gallery.per_line_hint': '一行放幾張照片',
    'slash.buttons.label': '按鈕組',
    'slash.buttons.detail': '行動呼籲按鈕組',
    'slash.subscribe.label': '訂閱',
    'slash.subscribe.detail': '電子郵件訂閱表單',
    'slash.subscribe.button_hint': '按鈕文字',
    'slash.subscribe.placeholder_hint': '輸入框佔位文字',
    'slash.recent.label': '最新文章',
    'slash.recent.detail': '最新文章列表',
    'slash.recent.count_hint': '最多顯示文章數（預設 10）',
    'slash.recent.since_hint': '顯示此日期及之後的文章（YYYY-MM-DD）',
    'slash.recent.last_hint': '相對時間範圍：week | month | Nd',
    'slash.form.label': '表單',
    'slash.form.detail': '申請表單，每行一個欄位',
    'slash.form.next_hint': '送出後顯示的頁面',
    'slash.form.button_hint': '按鈕文字',
    'slash.h1.label': '大標題',
    'slash.h2.label': '標題',
    'slash.h3.label': '小標題',
    'slash.ul.label': '列表',
    'slash.task.label': '任務',
    'slash.ol.label': '編號列表',
    'slash.bq.label': '引用',
    'slash.callout.label': '標註',
    'slash.code.label': '代碼塊',
    'slash.math.label': '公式塊',
    'slash.imath.label': '行內公式',
    'slash.hr.label': '分隔線',
    'slash.page.label': "頁面或資料夾",
    'slash.media.label': "圖片或檔案",
    'slash.part.label': "頁面的一部分",
    'slash.folderpages.label': "資料夾中的頁面",
    'slash.latest.label': "資料夾的最新內容",
    'slash.cell.label': "儲存格",
    'slash.button.label': "按鈕",
  },
};

/**
 * Resolve a slash-menu string for the current locale, with en fallback.
 * Exported so cm-slash-menu.ts can resolve label/detail at render time.
 */
export function ts(key: SlashKey): string {
  const locale = getLocale();
  return SLASH_STRINGS[locale]?.[key] ?? SLASH_STRINGS.en[key];
}

export interface ShortcodeSpec {
  kind: 'shortcode';
  name: string;
  labelKey: SlashKey;
  detailKey: SlashKey;
  /**
   * CM6 snippet template (@codemirror/autocomplete `snippet()` syntax):
   * `${n:placeholder}` fields are tab stops — the first is selected on
   * insert, Tab/Shift-Tab navigate, Escape ends the snippet. This is the
   * ONE insertion grammar for both the fence autocomplete and the slash
   * menu (applyShortcodeTemplate).
   */
  template: string;
  /**
   * `assetKinds` on an attr entry marks it as an asset-search attribute: when
   * the cursor is in that attr's VALUE (not its name), the completion source
   * dispatches an RPC asset search scoped to these `ExtKind`s instead of
   * offering no completions (the default for attrs without `assetKinds`,
   * e.g. `per-line=`/`count=`/`button=`).
   */
  attrs: { name: string; hintKey: SlashKey; assetKinds?: ExtKind[]; flag?: boolean }[];
  /**
   * When set, cursor positions inside this shortcode's BODY (between the
   * open fence and its close `:::`) that land on an asset-path span dispatch
   * an RPC asset search scoped to these kinds. Only `gallery` sets this today
   * — its body grammar is `path` / `![alt](path)`, optionally suffixed with
   * `|attrs` (see `parseGalleryBodyLine`).
   */
  bodyAssetKinds?: ExtKind[];
}

/**
 * Block command spec — plain dispatch insertion (no snippet tab stops).
 * apply() receives the absolute doc offsets of the "/" and the end of the
 * typed query so it can clean them up, then inserts the block syntax.
 */
export interface BlockCommandSpec {
  kind: 'block';
  name: string;
  labelKey: SlashKey;
  apply(view: EditorView, triggerFrom: number, triggerTo: number): void;
}

export type SlashCommandSpec = ShortcodeSpec | BlockCommandSpec;

/** A list item directly below a new list item is its sibling, not lazy text. */
const LIST_ITEM = /^\s*(?:[-*+]|\d+[.)])\s/;

/**
 * Replace the /query with a line prefix at the line's start, caret after it.
 * A container prefix (quote, callout, list) would take in a text line right
 * below it as lazy continuation, so a blank line goes between unless that line
 * is one `joins` matches.
 */
function applyLinePrefix(
  view: EditorView,
  triggerFrom: number,
  triggerTo: number,
  prefix: string,
  container?: { joins?: RegExp },
): void {
  const { doc } = view.state;
  const line = doc.lineAt(triggerFrom);
  const below = line.number < doc.lines ? doc.line(line.number + 1).text : '';
  const apart = container && below.trim() !== '' && !container.joins?.test(below);
  view.dispatch({
    changes: [
      { from: line.from, to: triggerTo, insert: prefix + line.text.slice(0, triggerFrom - line.from) },
      ...(apart ? [{ from: line.to, insert: '\n' }] : []),
    ],
    selection: { anchor: line.from + prefix.length },
  });
}

/** A block command that inserts a tab-stop template through the one snippet path. */
function snippetBlock(name: string, labelKey: SlashKey, template: string): BlockCommandSpec {
  return {
    kind: 'block', name, labelKey,
    apply(view, triggerFrom, triggerTo) { snippet(template)(view, { label: name }, triggerFrom, triggerTo); },
  };
}

export const BLOCK_COMMAND_CATALOG: BlockCommandSpec[] = [
  {
    kind: 'block', name: 'h1', labelKey: 'slash.h1.label',
    apply(view, triggerFrom, triggerTo) { applyLinePrefix(view, triggerFrom, triggerTo, '# '); },
  },
  {
    kind: 'block', name: 'h2', labelKey: 'slash.h2.label',
    apply(view, triggerFrom, triggerTo) { applyLinePrefix(view, triggerFrom, triggerTo, '## '); },
  },
  {
    kind: 'block', name: 'h3', labelKey: 'slash.h3.label',
    apply(view, triggerFrom, triggerTo) { applyLinePrefix(view, triggerFrom, triggerTo, '### '); },
  },
  {
    kind: 'block', name: 'ul', labelKey: 'slash.ul.label',
    apply(view, triggerFrom, triggerTo) { applyLinePrefix(view, triggerFrom, triggerTo, '- ', { joins: LIST_ITEM }); },
  },
  {
    kind: 'block', name: 'task', labelKey: 'slash.task.label',
    apply(view, triggerFrom, triggerTo) { applyLinePrefix(view, triggerFrom, triggerTo, '- [ ] ', { joins: LIST_ITEM }); },
  },
  {
    kind: 'block', name: 'ol', labelKey: 'slash.ol.label',
    apply(view, triggerFrom, triggerTo) { applyLinePrefix(view, triggerFrom, triggerTo, '1. ', { joins: LIST_ITEM }); },
  },
  {
    kind: 'block', name: 'bq', labelKey: 'slash.bq.label',
    apply(view, triggerFrom, triggerTo) { applyLinePrefix(view, triggerFrom, triggerTo, '> ', {}); },
  },
  {
    // `> [!type]` callouts (cm-callout.ts) rendered but were reachable only by
    // prior Obsidian knowledge — an inventory gap. The line-prefix insert lands
    // the cursor after "> [!note] ", ready for the callout text; the type word
    // is plain text the author can retype (tip/warning/…).
    kind: 'block', name: 'callout', labelKey: 'slash.callout.label',
    apply(view, triggerFrom, triggerTo) { applyLinePrefix(view, triggerFrom, triggerTo, '> [!note] ', {}); },
  },
  {
    kind: 'block', name: 'code', labelKey: 'slash.code.label',
    apply(view, triggerFrom, triggerTo) {
      const insert = '```\n\n```';
      view.dispatch({
        changes: { from: triggerFrom, to: triggerTo, insert },
        // Cursor lands on the blank middle line (offset +4 from triggerFrom)
        selection: { anchor: triggerFrom + 4 },
      });
    },
  },
  {
    kind: 'block', name: 'math', labelKey: 'slash.math.label',
    apply(view, triggerFrom, triggerTo) {
      // Display math, mirroring the code-fence insert: `$$` / blank line / `$$`
      // with the cursor on the middle line. Highlight-only in the editor — the
      // preview typesets it.
      const insert = '$$\n\n$$';
      view.dispatch({
        changes: { from: triggerFrom, to: triggerTo, insert },
        // Cursor lands on the blank middle line (offset +3 from triggerFrom)
        selection: { anchor: triggerFrom + 3 },
      });
    },
  },
  {
    kind: 'block', name: 'imath', labelKey: 'slash.imath.label',
    apply(view, triggerFrom, triggerTo) {
      // Inline math: `$$` with the cursor between the dollars → typing yields
      // `$x$`. NOTE the empty pair alone parses as an (empty) DisplayMath until
      // a character lands between — harmless for a transient caret state.
      const insert = '$$';
      view.dispatch({
        changes: { from: triggerFrom, to: triggerTo, insert },
        selection: { anchor: triggerFrom + 1 },
      });
    },
  },
  {
    kind: 'block', name: 'hr', labelKey: 'slash.hr.label',
    apply(view, triggerFrom, _triggerTo) {
      const line = view.state.doc.lineAt(triggerFrom);
      // Replace the current line content with "---".
      // After the change, cursor goes to the next line (line.from + 3 + 1 if there
      // is a trailing newline, i.e. line.to < doc.length; else end of doc).
      const hasNextLine = line.to < view.state.doc.length;
      view.dispatch({
        changes: { from: line.from, to: line.to, insert: '---' },
        selection: { anchor: hasNextLine ? line.from + 4 : line.from + 3 },
      });
    },
  },
  {
    // The picture or file picker is the host's (cm/media-insert.ts); without one the caret lands in the destination, where the completion writes the path from the page.
    kind: 'block', name: 'media', labelKey: 'slash.media.label',
    apply(view, triggerFrom, triggerTo) {
      view.dispatch({
        changes: { from: triggerFrom, to: triggerTo, insert: '![]()' },
        selection: { anchor: triggerFrom + 4 },
      });
    },
  },
  {
    // A pending `![[▍]]` listed by the same site search typing `![[` opens (cm-completion.ts).
    kind: 'block', name: 'page', labelKey: 'slash.page.label',
    apply(view, triggerFrom, triggerTo) {
      beginPending(view, triggerFrom, triggerTo, '![[', ']]');
      startCompletion(view);
    },
  },
  snippetBlock('part', 'slash.part.label', '![[${1:Page}#${2:Heading}]]'),
  snippetBlock('folderpages', 'slash.folderpages.label', '![[${1:Folder}/]]'),
  // Offered only on a folder's own page (MENU_META.ownpages.within): the page's own folder.
  snippetBlock('ownpages', 'slash.folderpages.label', '![[./]]'),
  snippetBlock('latest', 'slash.latest.label', '![[${1:News}/|limit:3]]'),
  // Offered only inside `:::buttons` (MENU_META.button.within): a new button is a link line.
  snippetBlock('button', 'slash.button.label', '[${1:Get started}](${2:/})'),
  {
    // Offered only inside a `:::grid` (MENU_META.cell.within): a new cell is a `+++` line.
    kind: 'block', name: 'cell', labelKey: 'slash.cell.label',
    apply(view, triggerFrom, triggerTo) {
      const line = view.state.doc.lineAt(triggerFrom);
      const lead = view.state.sliceDoc(line.from, triggerFrom).trim() === '' ? '' : '\n';
      const insert = `${lead}+++\n`;
      view.dispatch({
        changes: { from: triggerFrom, to: triggerTo, insert },
        selection: { anchor: triggerFrom + insert.length },
      });
    },
  },
];

/**
 * App-side presentation overlay for the generated catalog: which authorable
 * shortcodes appear in the slash menu (in this order), their i18n keys, and
 * `bodyAssetKinds` (an editor-search concern, not yet in the artifact).
 * STRUCTURE — attr lists, asset kinds, templates — comes from
 * the generated catalog in `@symbiosis-lab/moss-syntax` (Rust SSOT); only presentation lives here.
 * `cm-completion.test.ts` asserts this overlay covers every
 * authorable catalog entry and names every generated attr.
 */
const SHORTCODE_PRESENTATION: Record<
  string,
  {
    labelKey: SlashKey;
    detailKey: SlashKey;
    attrHints: Record<string, SlashKey>;
    bodyAssetKinds?: ExtKind[];
  }
> = {
  grid: {
    labelKey: 'slash.grid.label', detailKey: 'slash.grid.detail',
    attrHints: {
      'per-line': 'slash.grid.per_line_hint',
      wide: 'slash.grid.wide_hint',
      page: 'slash.grid.wide_hint',
      screen: 'slash.grid.wide_hint',
      scroll: 'slash.grid.scroll_hint',
      collage: 'slash.grid.collage_hint',
      rows: 'slash.grid.rows_hint',
      label: 'slash.grid.label_hint',
    },
  },
  hero: {
    labelKey: 'slash.hero.label', detailKey: 'slash.hero.detail',
    attrHints: {
      image: 'slash.hero.image_hint',
      wide: 'slash.hero.wide_hint',
      page: 'slash.hero.wide_hint',
      screen: 'slash.hero.wide_hint',
      alt: 'slash.hero.alt_hint',
      caption: 'slash.hero.caption_hint',
      header: 'slash.hero.header_hint',
      mobile: 'slash.hero.mobile_hint',
      align: 'slash.hero.align_hint',
      panel: 'slash.hero.panel_hint',
      fade: 'slash.hero.fade_hint',
      'max-height': 'slash.hero.max_height_hint',
      dark: 'slash.hero.dark_hint',
      from: 'slash.hero.from_hint',
    },
  },
  gallery: {
    labelKey: 'slash.gallery.label', detailKey: 'slash.gallery.detail',
    attrHints: {
      'per-line': 'slash.gallery.per_line_hint',
      wide: 'slash.grid.wide_hint',
      page: 'slash.grid.wide_hint',
      screen: 'slash.grid.wide_hint',
    },
    bodyAssetKinds: ['Image'],
  },
  buttons: {
    labelKey: 'slash.buttons.label', detailKey: 'slash.buttons.detail',
    attrHints: {},
  },
  subscribe: {
    labelKey: 'slash.subscribe.label', detailKey: 'slash.subscribe.detail',
    attrHints: {
      button: 'slash.subscribe.button_hint',
      placeholder: 'slash.subscribe.placeholder_hint',
    },
  },
  recent: {
    labelKey: 'slash.recent.label', detailKey: 'slash.recent.detail',
    attrHints: {
      count: 'slash.recent.count_hint',
      since: 'slash.recent.since_hint',
      last: 'slash.recent.last_hint',
    },
  },
  form: {
    labelKey: 'slash.form.label', detailKey: 'slash.form.detail',
    attrHints: {
      next: 'slash.form.next_hint',
      button: 'slash.form.button_hint',
    },
  },
};

export const SHORTCODE_CATALOG: ShortcodeSpec[] = Object.entries(SHORTCODE_PRESENTATION).map(
  ([name, pres]) => {
    const info = SHORTCODES.find((s) => s.name === name && s.authorable);
    if (!info) {
      // Presentation for a shortcode Rust no longer offers — regenerate the
      // artifact and prune the overlay (the test fails before this can ship).
      throw new Error(`SHORTCODE_PRESENTATION names unknown/hidden shortcode "${name}"`);
    }
    return {
      kind: 'shortcode' as const,
      name,
      labelKey: pres.labelKey,
      detailKey: pres.detailKey,
      template: info.canonicalTemplate,
      attrs: info.attrs.map((a) => ({
        name: a.name,
        // A generated attr the overlay doesn't hint would render an empty
        // hint; the totality test catches it before it ships.
        hintKey: pres.attrHints[a.name],
        // Kinds are emitted from Rust's `ExtKind` (`{:?}` of the same enum
        // the local `ExtKind` union mirrors), so the cast is sound.
        ...(a.assetKinds ? { assetKinds: [...a.assetKinds] as ExtKind[] } : {}),
        ...(a.flag ? { flag: true as const } : {}),
      })),
      ...(pres.bodyAssetKinds ? { bodyAssetKinds: pres.bodyAssetKinds } : {}),
    };
  },
);

/** How the one insert menu presents a catalog entry. */
export interface MenuMeta {
  /** Place on the first screen. */
  first?: number;
  /** In the bottom bar, so off the first screen where there is one. */
  inBar?: boolean;
  /** Extra words the filter matches besides the name and label. */
  aliases: readonly string[];
  /** The text the row writes, shown beside the highlighted row's name. */
  writes: string;
  /** Opens the host's picker (cm/media-insert.ts) instead of writing a template. */
  picker?: MediaPickKind;
  /** Offered only where the caret is, and then first: a `:::` block's body, or a folder's own page. */
  within?: 'grid' | 'buttons' | 'folder';
}

/** The menu's entries; an authorable shortcode absent here (`recent`) stays out of the menu. */
const MENU_META: Record<string, MenuMeta> = {
  media: { first: 0, writes: '![](…)', aliases: ['image', 'photo', 'img', 'video', 'audio', 'pdf', 'upload'], picker: 'media' },
  page: { first: 1, writes: '![[…]]', aliases: ['include', 'embed', 'transclude', 'link', 'folder'] },
  h2: { first: 2, inBar: true, writes: '## ', aliases: ['title', 'heading 2', 'heading'] },
  ul: { first: 3, writes: '- ', aliases: ['bullet', 'list', 'unordered'] },
  callout: { first: 4, writes: '> [!note]', aliases: ['note', 'aside', 'warning', 'tip'] },
  grid: { first: 5, writes: ':::grid', aliases: ['columns', 'spalten', '分栏', '分欄', 'raster', '网格', '網格', 'cards', 'list'] },
  buttons: { first: 6, writes: ':::buttons', aliases: ['button', 'link', 'call to action'] },
  part: { writes: '![[Page#Heading]]', aliases: ['include', 'embed', 'transclude', 'section'] },
  folderpages: { writes: '![[Folder/]]', aliases: ['include', 'embed', 'transclude', 'cards', 'list'] },
  ownpages: { writes: '![[./]]', aliases: ['include', 'embed', 'transclude', 'cards', 'list', 'folder'], within: 'folder' },
  latest: { writes: '![[News/|limit:3]]', aliases: ['include', 'embed', 'transclude', 'cards', 'list', 'recent', 'news', 'posts'] },
  h1: { writes: '# ', aliases: ['title', 'heading 1'] },
  h3: { writes: '### ', aliases: ['heading 3'] },
  task: { writes: '- [ ] ', aliases: ['todo', 'checkbox', 'checklist'] },
  ol: { writes: '1. ', aliases: ['ordered', 'list'] },
  bq: { writes: '> ', aliases: ['blockquote', 'quotation'] },
  code: { writes: '```', aliases: ['fence', 'snippet'] },
  math: { writes: '$$', aliases: ['equation', 'formula', 'latex'] },
  imath: { writes: '$…$', aliases: ['equation', 'formula', 'latex', 'inline'] },
  hr: { writes: '---', aliases: ['rule', 'line', 'separator', 'horizontal'] },
  gallery: { writes: ':::gallery', aliases: ['photos', 'images', 'grid'], picker: 'gallery' },
  hero: { writes: ':::hero', aliases: ['banner', 'cover', 'header'], picker: 'hero' },
  cell: { writes: '+++', aliases: ['column', 'divider'], within: 'grid' },
  button: { writes: '[…](…)', aliases: ['link', 'call to action'], within: 'buttons' },
  subscribe: { writes: ':::subscribe', aliases: ['email', 'newsletter', 'signup'] },
  form: { writes: ':::form', aliases: ['request', 'contact', 'input'] },
};

const ALL_SPECS: SlashCommandSpec[] = [...BLOCK_COMMAND_CATALOG, ...SHORTCODE_CATALOG];

/** The one catalog behind `/` and the margin `+`. */
export const SLASH_CATALOG: SlashCommandSpec[] = Object.keys(MENU_META).map((name) => {
  const spec = ALL_SPECS.find((s) => s.name === name);
  if (!spec) throw new Error(`menu entry "${name}" is not in the catalog`);
  return spec;
});

export const menuMeta = (spec: SlashCommandSpec): MenuMeta => MENU_META[spec.name];

/** A row's name in the current locale. */
export function specLabel(spec: SlashCommandSpec): string {
  return ts(spec.labelKey);
}

/**
 * THE one shortcode insertion path — both the fence autocomplete (here) and
 * the slash menu (cm-slash-menu.ts) route through this. Expands the spec's
 * tab-stop template via @codemirror/autocomplete `snippet()`: the first
 * placeholder is selected on insert, Tab/Shift-Tab navigate fields.
 *
 * `fencePrefix` prepends `:::` for call sites that replace a range NOT
 * already starting with the fence (the slash menu replaces `/query`).
 */
export function applyShortcodeTemplate(
  view: EditorView,
  spec: ShortcodeSpec,
  from: number,
  to: number,
  opts: { fencePrefix?: boolean } = {},
): void {
  const tpl = (opts.fencePrefix ? ':::' : '') + spec.template;
  // CM6 snippet only needs `label` for the annotation; use the raw name
  // (never translated) so snippet insertion is locale-independent.
  snippet(tpl)(view, { label: spec.name }, from, to);
}
