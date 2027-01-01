import type {
  AccountType,
  CategoryKind,
  RecurringFrequency,
  TransactionStatus,
} from "../types/money";

export const SUPPORTED_CURRENCIES: { code: string; label: string }[] = [
  { code: "EUR", label: "EUR (€)" },
  { code: "USD", label: "USD ($)" },
  { code: "GBP", label: "GBP (£)" },
  { code: "CHF", label: "CHF" },
];

const CURRENCY_SYMBOLS: Record<string, string> = {
  EUR: "€",
  USD: "$",
  GBP: "£",
  CHF: "CHF",
};

/**
 * Formats an integer amount in cents into an Italian-locale currency string.
 * Example: formatCurrency(123456, "EUR") -> "€ 1.234,56"
 */
export function formatCents(cents: number, currency = "EUR"): string {
  const safeCents = Number.isFinite(cents) ? Math.trunc(cents) : 0;
  const isNegative = safeCents < 0;
  const absCents = Math.abs(safeCents);

  const whole = Math.floor(absCents / 100);
  const frac = absCents % 100;

  const wholeStr = whole.toString().replace(/\B(?=(\d{3})+(?!\d))/g, ".");
  const fracStr = frac.toString().padStart(2, "0");

  const code = (currency || "EUR").toUpperCase();
  const symbol = CURRENCY_SYMBOLS[code] ?? code;

  return `${isNegative ? "-" : ""}${symbol} ${wholeStr},${fracStr}`;
}

/**
 * Alias semantico multi-valuta per formatCents.
 */
export function formatCurrency(cents: number, currency = "EUR"): string {
  return formatCents(cents, currency);
}

/**
 * Parses a user-entered monetary string into integer cents without floating-point errors.
 * Supports Italian ("1.234,56", "12,50") and standard ("1234.56", "12.5") formats,
 * optional currency symbols (€, $, £, CHF) and leading +/- signs.
 * Returns null if the input is empty or invalid.
 */
export function parseAmountToCents(input: string): number | null {
  if (typeof input !== "string") return null;
  let raw = input.trim();
  if (!raw) return null;

  // Strip currency symbols and spaces
  raw = raw.replace(/[€$£\s]/g, "").replace(/CHF/gi, "");
  if (!raw) return null;

  let sign = 1;
  if (raw.startsWith("-")) {
    sign = -1;
    raw = raw.slice(1);
  } else if (raw.startsWith("+")) {
    raw = raw.slice(1);
  }

  if (!raw || !/^[0-9.,]+$/.test(raw)) {
    return null;
  }

  const hasComma = raw.includes(",");
  const hasDot = raw.includes(".");

  let integerPart = "";
  let decimalPart = "";

  if (hasComma && hasDot) {
    const lastComma = raw.lastIndexOf(",");
    const lastDot = raw.lastIndexOf(".");
    if (lastComma > lastDot) {
      // Italian format: 1.234,56
      const parts = raw.split(",");
      if (parts.length !== 2) return null;
      integerPart = parts[0].replace(/\./g, "");
      decimalPart = parts[1];
    } else {
      // US format: 1,234.56
      const parts = raw.split(".");
      if (parts.length !== 2) return null;
      integerPart = parts[0].replace(/,/g, "");
      decimalPart = parts[1];
    }
  } else if (hasComma) {
    const parts = raw.split(",");
    if (parts.length > 2) return null;
    integerPart = parts[0];
    decimalPart = parts[1] ?? "";
  } else if (hasDot) {
    const parts = raw.split(".");
    if (parts.length === 2) {
      // Ambiguous: "1.234" (thousands) vs "12.50" (decimal)
      // If exactly 3 digits after dot and length of first part <= 3 and no leading zero like 0.123,
      // treat 1-2 decimal digits as decimal, >2 or 3 digits: check standard convention.
      // Wait: in Italian/general input, "12.50" -> decimal, "1.234" could be 1.234 (1234) or 1.23?
      // Rule: if parts[1].length <= 2, decimal; if parts[1].length === 3 && parts[0].length >= 1 && parts[0] !== "0", thousands;
      // otherwise reject >2 decimals unless trailing zeros? Actually let's handle <=2 decimals as decimal, 3 digits with non-zero integer as thousands, or truncate/round?
      // Better: if parts[1].length <= 2 -> decimal. If parts[1].length === 3 and integer !== "0" -> thousands separator.
      if (parts[1].length <= 2) {
        integerPart = parts[0];
        decimalPart = parts[1];
      } else if (parts[1].length === 3 && parts[0] !== "0" && parts[0].length <= 3) {
        integerPart = parts[0] + parts[1];
        decimalPart = "";
      } else {
        return null;
      }
    } else {
      // Multiple dots: 1.234.567 (thousands separators)
      for (let i = 1; i < parts.length; i++) {
        if (parts[i].length !== 3) return null;
      }
      integerPart = parts.join("");
      decimalPart = "";
    }
  } else {
    integerPart = raw;
  }

  if (!/^\d+$/.test(integerPart) && !(integerPart === "" && /^\d+$/.test(decimalPart))) {
    return null;
  }
  if (decimalPart !== "" && !/^\d+$/.test(decimalPart)) {
    return null;
  }
  if (decimalPart.length > 2) {
    return null;
  }

  const wholeNum = integerPart === "" ? 0 : Number.parseInt(integerPart, 10);
  const fracNum =
    decimalPart === ""
      ? 0
      : Number.parseInt(decimalPart.padEnd(2, "0"), 10);

  if (!Number.isSafeInteger(wholeNum) || !Number.isSafeInteger(fracNum)) {
    return null;
  }

  const total = wholeNum * 100 + fracNum;
  if (!Number.isSafeInteger(total)) return null;

  return total === 0 ? 0 : sign * total;
}

export function centsToInputString(cents: number): string {
  const abs = Math.abs(Math.trunc(cents));
  const whole = Math.floor(abs / 100);
  const frac = (abs % 100).toString().padStart(2, "0");
  return `${cents < 0 ? "-" : ""}${whole},${frac}`;
}

export function formatDateIt(isoDate: string): string {
  if (!isoDate) return "";
  const match = /^(\d{4})-(\d{2})-(\d{2})/.exec(isoDate);
  if (!match) return isoDate;
  return `${match[3]}/${match[2]}/${match[1]}`;
}

export function todayIso(): string {
  const now = new Date();
  const y = now.getFullYear();
  const m = String(now.getMonth() + 1).padStart(2, "0");
  const d = String(now.getDate()).padStart(2, "0");
  return `${y}-${m}-${d}`;
}

export function currentMonthIso(): string {
  const now = new Date();
  const y = now.getFullYear();
  const m = String(now.getMonth() + 1).padStart(2, "0");
  return `${y}-${m}`;
}

export function monthStartIso(monthsBack = 0): string {
  const now = new Date();
  const d = new Date(now.getFullYear(), now.getMonth() - monthsBack, 1);
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, "0");
  return `${y}-${m}-01`;
}

export function formatMonthIt(ym: string): string {
  if (ym === "*") return "Ogni mese (Ricorrente)";
  const match = /^(\d{4})-(\d{2})$/.exec(ym);
  if (!match) return ym;
  const months = [
    "Gen",
    "Feb",
    "Mar",
    "Apr",
    "Mag",
    "Giu",
    "Lug",
    "Ago",
    "Set",
    "Ott",
    "Nov",
    "Dic",
  ];
  const idx = Number.parseInt(match[2], 10) - 1;
  return `${months[idx] ?? match[2]} ${match[1]}`;
}

export function extractErrorMessage(err: unknown): string {
  if (typeof err === "string") return err;
  if (err instanceof Error) return err.message;
  if (err && typeof err === "object" && "message" in err) {
    return String((err as { message: unknown }).message);
  }
  return "Si è verificato un errore imprevisto.";
}

export const ACCOUNT_TYPE_LABELS: Record<AccountType, string> = {
  checking: "Conto Corrente",
  savings: "Conto Risparmio",
  credit_card: "Carta di Credito",
  cash: "Contanti",
  investment: "Investimenti",
};

export const CATEGORY_KIND_LABELS: Record<CategoryKind, string> = {
  income: "Entrata",
  expense: "Uscita",
  transfer: "Giroconto",
};

export const STATUS_LABELS: Record<TransactionStatus, string> = {
  unverified: "Da verificare",
  verified: "Verificato",
  reconciled: "Riconciliato",
};

export const FREQUENCY_LABELS: Record<RecurringFrequency, string> = {
  weekly: "Settimanale",
  monthly: "Mensile",
  bimonthly: "Bimestrale",
  quarterly: "Trimestrale",
  yearly: "Annuale",
};
