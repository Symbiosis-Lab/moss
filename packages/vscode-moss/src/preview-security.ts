import path from 'node:path';
import sanitizeHtml, { type IOptions } from 'sanitize-html';
import * as vscode from 'vscode';
import { withinDirectory } from './edit-protocol.js';

const SAFE_DATA_IMAGE = /^data:image\/(?:png|jpeg|gif|webp|avif);base64,[a-z0-9+/]+=*$/i;
const TAGS = [
  'a', 'abbr', 'address', 'article', 'aside', 'audio', 'b', 'bdi', 'bdo', 'blockquote', 'br', 'caption',
  'cite', 'code', 'dd', 'del', 'details', 'dfn', 'div', 'dl', 'dt', 'em', 'figcaption', 'figure', 'footer',
  'h1', 'h2', 'h3', 'h4', 'h5', 'h6', 'header', 'hr', 'i', 'img', 'ins', 'kbd', 'li', 'main', 'mark',
  'ol', 'p', 'picture', 'pre', 'q', 's', 'samp', 'section', 'small', 'source', 'span', 'strong', 'sub',
  'summary', 'sup', 'table', 'tbody', 'td', 'tfoot', 'th', 'thead', 'time', 'tr', 'u', 'ul', 'var', 'video', 'wbr',
  'circle', 'clipPath', 'defs', 'ellipse', 'g', 'line', 'path', 'polygon', 'polyline', 'rect', 'svg', 'title',
];
const ATTRIBUTES = [
  'alt', 'class', 'colspan', 'controls', 'datetime', 'dir', 'height', 'href', 'id', 'lang', 'loop', 'muted',
  'open', 'poster', 'preload', 'rowspan', 'src', 'srcset', 'start', 'title', 'type', 'width',
];

export function sanitizeRenderedHtml(
  html: string,
  documentUri: vscode.Uri,
  webview: vscode.Webview,
): string {
  const base = documentUri.scheme === 'file' ? path.dirname(documentUri.fsPath) : undefined;
  const rewrite = (raw: string): string | undefined => {
    const value = raw.trim();
    if (!value || /[\u0000-\u001f\u007f]/.test(value)) return;
    if (SAFE_DATA_IMAGE.test(value)) return value;
    let url: URL;
    try { url = new URL(value, documentUri.scheme === 'file' ? documentUri.toString() : 'https://invalid.local/'); } catch { return; }
    if (url.protocol === 'https:' || url.protocol === 'http:') return value;
    if (url.protocol !== 'file:' || !base) return;
    let filePath: string;
    try { filePath = path.resolve(decodeURIComponent(url.pathname)); } catch { return; }
    if (!withinDirectory(base, filePath)) return;
    return webview.asWebviewUri(vscode.Uri.file(filePath)).toString();
  };
  const options: IOptions = {
    parser: { lowerCaseTags: false, lowerCaseAttributeNames: false },
    allowedTags: TAGS,
    allowedAttributes: {
      '*': ['class', 'dir', 'id', 'lang', 'title'],
      a: ['href', 'title'],
      audio: ['controls', 'loop', 'preload', 'src'],
      img: ['alt', 'height', 'src', 'srcset', 'title', 'width'],
      ol: ['start'],
      source: ['src', 'srcset', 'type'],
      table: ['class'],
      td: ['colspan', 'rowspan'],
      th: ['colspan', 'rowspan'],
      time: ['datetime'],
  video: ['controls', 'height', 'loop', 'muted', 'poster', 'preload', 'src', 'width'],
  svg: ['aria-hidden', 'aria-label', 'class', 'focusable', 'height', 'id', 'role', 'viewBox', 'width', 'xmlns'],
  g: ['class', 'fill', 'stroke', 'stroke-width', 'transform'],
  path: ['class', 'd', 'fill', 'fill-rule', 'stroke', 'stroke-linecap', 'stroke-linejoin', 'stroke-width', 'transform'],
  rect: ['class', 'fill', 'height', 'stroke', 'stroke-width', 'transform', 'width', 'x', 'y'],
  line: ['class', 'stroke', 'stroke-linecap', 'stroke-width', 'transform', 'x1', 'x2', 'y1', 'y2'],
  circle: ['class', 'cx', 'cy', 'fill', 'r', 'stroke', 'stroke-width'],
  ellipse: ['class', 'cx', 'cy', 'fill', 'rx', 'ry', 'stroke', 'stroke-width'],
  polygon: ['class', 'fill', 'points', 'stroke', 'stroke-width'],
  polyline: ['class', 'fill', 'points', 'stroke', 'stroke-width'],
  clipPath: ['id'],
    },
    allowedSchemes: ['http', 'https', 'mailto', 'tel', 'file', 'data', 'vscode-webview', 'vscode-webview-resource'],
    allowedSchemesByTag: { img: ['http', 'https', 'data', 'vscode-webview', 'vscode-webview-resource'], source: ['http', 'https', 'vscode-webview', 'vscode-webview-resource'], video: ['http', 'https', 'vscode-webview', 'vscode-webview-resource'], audio: ['http', 'https', 'vscode-webview', 'vscode-webview-resource'] },
    transformTags: {
      img: (_tag, attributes) => ({ tagName: 'img', attribs: { ...attributes, ...(attributes.src ? { src: rewrite(attributes.src) ?? '' } : {}), ...(attributes.srcset ? { srcset: safeSrcset(attributes.srcset, rewrite) } : {}) } }),
      source: (_tag, attributes) => ({ tagName: 'source', attribs: { ...attributes, ...(attributes.src ? { src: rewrite(attributes.src) ?? '' } : {}), ...(attributes.srcset ? { srcset: safeSrcset(attributes.srcset, rewrite) } : {}) } }),
      video: (_tag, attributes) => ({ tagName: 'video', attribs: { ...attributes, ...(attributes.src ? { src: rewrite(attributes.src) ?? '' } : {}), ...(attributes.poster ? { poster: rewrite(attributes.poster) ?? '' } : {}) } }),
      audio: (_tag, attributes) => ({ tagName: 'audio', attribs: { ...attributes, ...(attributes.src ? { src: rewrite(attributes.src) ?? '' } : {}) } }),
      svg: (_tag, attributes) => ({ tagName: 'svg', attribs: svgAttributes(attributes) }),
      g: (_tag, attributes) => ({ tagName: 'g', attribs: svgAttributes(attributes) }),
      path: (_tag, attributes) => ({ tagName: 'path', attribs: svgAttributes(attributes) }),
      rect: (_tag, attributes) => ({ tagName: 'rect', attribs: svgAttributes(attributes) }),
      line: (_tag, attributes) => ({ tagName: 'line', attribs: svgAttributes(attributes) }),
      circle: (_tag, attributes) => ({ tagName: 'circle', attribs: svgAttributes(attributes) }),
      ellipse: (_tag, attributes) => ({ tagName: 'ellipse', attribs: svgAttributes(attributes) }),
      polygon: (_tag, attributes) => ({ tagName: 'polygon', attribs: svgAttributes(attributes) }),
      polyline: (_tag, attributes) => ({ tagName: 'polyline', attribs: svgAttributes(attributes) }),
    },
  };
  return sanitizeHtml(html, options);
}

function safeSrcset(value: string, rewrite: (raw: string) => string | undefined): string {
  return value.split(',').map((candidate) => {
    const [url, descriptor] = candidate.trim().split(/\s+/, 2);
    const safe = url && !url.startsWith('data:') ? rewrite(url) : undefined;
    return safe ? `${safe}${descriptor ? ` ${descriptor}` : ''}` : '';
  }).filter(Boolean).join(', ');
}

function svgAttributes(attributes: Record<string, string>): Record<string, string> {
  const safe = { ...attributes };
  for (const key of ['fill', 'stroke']) {
    if (safe[key] && !/^(?:none|currentColor|transparent|black|white|#[\da-f]{3,8}|rgba?\([\d.,%\s+-]+\)|hsla?\([\d.,%\s+-]+\))$/i.test(safe[key])) delete safe[key];
  }
  if (safe.transform && !/^(?:(?:matrix|translate|scale|rotate|skewX|skewY)\([\d.,\s+-]+\)\s*)+$/i.test(safe.transform)) delete safe.transform;
  return safe;
}

export function safeLinkTarget(raw: string, documentUri: vscode.Uri): vscode.Uri | 'external' | undefined {
  if (!raw || /[\u0000-\u001f\u007f]/.test(raw)) return;
  if (raw.startsWith('#')) return documentUri.with({ fragment: decodeURIComponent(raw.slice(1)) });
  let url: URL;
  try { url = new URL(raw, documentUri.toString()); } catch { return; }
  if (url.protocol === 'http:' || url.protocol === 'https:' || url.protocol === 'mailto:') return 'external';
  if (documentUri.scheme !== 'file' || url.protocol !== 'file:') return;
  try {
    const target = vscode.Uri.file(path.resolve(decodeURIComponent(url.pathname))).with({ query: url.search.slice(1), fragment: decodeURIComponent(url.hash.slice(1)) });
    return target;
  } catch { return; }
}
