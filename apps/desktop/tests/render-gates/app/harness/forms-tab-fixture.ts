/**
 * Fixture for the Forms tab prototype: a bilingual site's subscribe form as its two
 * editions publish it (訂閱.md, en/subscribe.md), with invented readers at
 * example.com. No real subscriber data.
 */
export type Delivery = 'sent' | 'waiting' | 'failed';
export interface Answer { value: string[] }
export interface Response { id: string; at: string; answers: Answer[]; delivery: Delivery; subscriber?: string }

const ZH_SOURCE = `:::subscribe {button="訂閱"}
- 您的姓名 * {autocomplete=name}
- 電子郵件 * {type=email}
- 最想種哪些植物 *
  - [ ] 番茄
  - [ ] 薄荷
  - [ ] 鼠尾草
  - [ ] 多肉植物
  - [ ] 香草
  - [ ] 蕨類
  - [ ] 球根花卉
  - [ ] 蔬菜
  - [ ] 果樹
  - [ ] 其他
    - 從哪裡
- 給園丁的留言 {type=textarea}
:::`;

export const FORMS = [
  {
    id: 'zh', name: '訂閱', page: '訂閱.md', total: 46, provider: 'SendGrid', list: '潮汐 newsletter',
    file: '訂閱 responses 2026-11-22.csv', sent30: 31, waiting30: 1,
    questions: ['您的姓名', '電子郵件', '最想種哪些植物', '給園丁的留言'],
    fields: [['您的姓名', 'first_name'], ['電子郵件', 'email'], ['最想種哪些植物', 'favorite_plants (custom field)'], ['給園丁的留言', '']] as [string, string][],
    source: ZH_SOURCE,
  },
  {
    id: 'en', name: 'Subscribe', page: 'en/subscribe.md', total: 9, provider: 'SendGrid', list: '潮汐 newsletter',
    file: 'Subscribe responses 2026-11-22.csv', sent30: 6, waiting30: 0,
    questions: ['Your name', 'Email', 'Which plants do you grow?', "A note for the gardener"],
    fields: [] as [string, string][], source: '',
  },
  {
    id: 'contact', name: '聯絡我們', page: '聯絡.md', total: 3, provider: '', list: '',
    file: '聯絡我們 responses 2026-11-22.csv', sent30: 0, waiting30: 0,
    questions: ['您的姓名', '電子郵件', '您的留言'],
    fields: [] as [string, string][], source: '',
  },
];

const a = (...v: string[]): Answer => ({ value: v });
export const RESPONSES: Record<string, Response[]> = {
  zh: [
    { id: 'r1', at: '2026-11-22T02:42:00Z', delivery: 'waiting', answers: [a('林小雨'), a('xiaoyu.lin@example.com'), a('薄荷'), a()] },
    { id: 'r2', at: '2026-11-21T14:05:00Z', delivery: 'sent', subscriber: 'Confirmed', answers: [a('陳以安'), a('yian.chen@example.com'), a('香草', '蔬菜'), a('院子朝北，想知道明年春天的種子包什麼時候開放預訂。')] },
    { id: 'r3', at: '2026-11-21T09:31:00Z', delivery: 'failed', subscriber: 'Confirmed', answers: [a('Mei Wong'), a('mei.wong@example.com'), a('香草', '其他：苔蘚'), a()] },
    { id: 'r4', at: '2026-11-20T23:18:00Z', delivery: 'sent', subscriber: 'Confirmed', answers: [a('張家豪'), a('jiahao.zhang@example.com'), a('番茄'), a('想參加播種工作坊')] },
    { id: 'r5', at: '2026-11-20T11:47:00Z', delivery: 'failed', subscriber: 'Confirmed', answers: [a('王思齊'), a('siqi.wang@example.com'), a('球根花卉'), a()] },
    { id: 'r6', at: '2026-11-19T16:22:00Z', delivery: 'sent', subscriber: 'Unsubscribed', answers: [a('Daniel Ho'), a('daniel.ho@example.com'), a('鼠尾草', '果樹'), a('Keep going!')] },
    { id: 'r7', at: '2026-11-18T08:09:00Z', delivery: 'sent', subscriber: 'Confirmed', answers: [a('李禾苗'), a('hemiao.li@example.com'), a('多肉植物'), a()] },
    { id: 'r8', at: '2026-11-17T13:55:00Z', delivery: 'sent', subscriber: 'Confirmed', answers: [a('周可欣'), a('kexin.zhou@example.com'), a('蔬菜'), a('去年的番茄種得很好，很期待新的目錄。')] },
    { id: 'r9', at: '2026-11-15T20:40:00Z', delivery: 'sent', subscriber: 'Confirmed', answers: [a('黃柏翰'), a('bohan.huang@example.com'), a('薄荷', '番茄'), a()] },
    { id: 'r10', at: '2026-11-14T05:12:00Z', delivery: 'sent', subscriber: 'Confirmed', answers: [a('吳佳玲'), a('jialing.wu@example.com'), a('香草'), a()] },
  ],
  en: [],
  contact: [
    { id: 'c1', at: '2026-11-21T18:20:00Z', delivery: 'sent', answers: [a('周宇'), a('yu.zhou@example.com'), a('想問種子交換的時間。')] },
    { id: 'c2', at: '2026-11-20T08:02:00Z', delivery: 'sent', answers: [a('Ana Lee'), a('ana.lee@example.com'), a('Do you ship seeds abroad?')] },
    { id: 'c3', at: '2026-11-18T12:47:00Z', delivery: 'sent', answers: [a('許安'), a('an.hsu@example.com'), a('謝謝。')] },
  ],
};

/** The export as the file is written: UTF-8 with a BOM, CRLF, one column per question in form order. */
export function csvFor(formId: string): string {
  const f = FORMS.find((x) => x.id === formId)!;
  const cell = (s: string) => {
    const safe = /^[=+\-@\t\r]/.test(s) ? `'${s}` : s;
    return /[",\r\n]/.test(safe) ? `"${safe.replace(/"/g, '""')}"` : safe;
  };
  const local = (iso: string) => new Date(Date.parse(iso) + 8 * 3600e3).toISOString().slice(0, 16).replace('T', ' ');
  const words: Record<Delivery, string> = { sent: 'Sent', waiting: 'Waiting for confirmation', failed: 'Not sent' };
  const head = ['Received (UTC+8)', 'Page', ...f.questions, `${f.provider} delivery`];
  const rows = RESPONSES[formId].map((r) => [local(r.at), f.page, ...r.answers.map((x) => x.value.join('; ')), words[r.delivery]]);
  return '﻿' + [head, ...rows].map((r) => r.map(cell).join(',')).join('\r\n') + '\r\n';
}
