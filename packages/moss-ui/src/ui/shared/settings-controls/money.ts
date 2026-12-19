/**
 * money.ts — an amount kept in a currency's smallest unit. Decimals come from
 * the platform's currency table, the one a published page formats with, so a
 * form and a page never disagree about what is stored.
 */

import { localeTag } from "../../i18n/index";

function format(currency: string, options: Intl.NumberFormatOptions = {}): Intl.NumberFormat | null {
  try {
    return new Intl.NumberFormat(localeTag(), { style: "currency", currency, ...options });
  } catch {
    return null;
  }
}

/** The decimals an amount in `currency` is written with, or `null` for a code that is not one. */
export function currencyDecimals(currency: string): number | null {
  return format(currency)?.resolvedOptions().maximumFractionDigits ?? null;
}

/** The currency's symbol and the side of the number it stands on. */
export function currencySymbol(currency: string): { symbol: string; after: boolean } {
  const parts = format(currency)?.formatToParts(1) ?? [];
  const at = parts.findIndex((p) => p.type === "currency");
  return { symbol: parts[at]?.value ?? currency.toUpperCase(), after: at > parts.findIndex((p) => p.type === "integer") };
}

/** A stored amount as a reader writes it, its decimals left off when they are zero. */
export function formatMoney(minor: number, currency: string): string {
  const unit = 10 ** (currencyDecimals(currency) ?? 2);
  const whole = Number.isInteger(minor / unit);
  return format(currency, whole ? { minimumFractionDigits: 0, maximumFractionDigits: 0 } : {})?.format(minor / unit) ?? `${minor / unit}`;
}
