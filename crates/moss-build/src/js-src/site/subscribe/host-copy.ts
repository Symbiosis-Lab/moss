/**
 * The words after the site's own host has taken the address; `{n}` is the
 * number the mailed link's page may ask for. Apart from `i18n.ts`, which other
 * bundles import.
 */

import type { Lang } from './i18n.js';

export const HOST_COPY: Record<Lang, { sent: string; signUpsPaused: string }> = {
  en: {
    sent: 'Check your email. If asked, tap {n}.',
    signUpsPaused: 'New sign-ups are paused right now. If you’re on the list, a link is on its way. If asked, tap {n}.',
  },
  de: {
    sent: 'Bitte prüfen Sie Ihre E-Mail. Falls gefragt, tippen Sie auf {n}.',
    signUpsPaused: 'Neue Abonnements sind gerade pausiert. Stehen Sie auf der Liste, kommt ein Link per E-Mail. Falls gefragt, tippen Sie auf {n}.',
  },
  'zh-hans': {
    sent: '请查收邮件。如需选数字，请点 {n}。',
    signUpsPaused: '暂停接受新订阅。已在名单上的读者会收到链接。如需选数字，请点 {n}。',
  },
  'zh-hant': {
    sent: '請查收郵件。如需選數字，請點 {n}。',
    signUpsPaused: '暫停接受新訂閱。已在名單上的讀者會收到連結。如需選數字，請點 {n}。',
  },
};
