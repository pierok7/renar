import type { ImportColumnMapping } from "../types/money";

export type ImportPeriodKind =
  | "all"
  | "monthly"
  | "quarterly"
  | "semiannual"
  | "annual"
  | "custom";

export interface PeriodRange {
  date_from: string | null;
  date_to: string | null;
}

export const IMPORT_PERIOD_OPTIONS: { value: ImportPeriodKind; label: string }[] = [
  { value: "all", label: "Tutto il periodo" },
  { value: "monthly", label: "Mensile" },
  { value: "quarterly", label: "Trimestrale" },
  { value: "semiannual", label: "Semestrale" },
  { value: "annual", label: "Annuale" },
  { value: "custom", label: "Personalizzato" },
];

const DATE_CANDIDATES = [
  "data operazione",
  "data valuta",
  "data contabile",
  "data",
  "date",
  "valuta",
];

const PAYEE_CANDIDATES = [
  "beneficiario",
  "descrizione",
  "causale",
  "payee",
  "movimento",
  "esercente",
];

const INCOME_CANDIDATES = [
  "entrate",
  "entrata",
  "avere",
  "accrediti",
  "accredito",
  "credit",
  "income",
];

const EXPENSE_CANDIDATES = [
  "uscite",
  "uscita",
  "dare",
  "addebiti",
  "addebito",
  "debit",
  "expense",
];

const NOTES_CANDIDATES = ["note", "notes", "dettagli", "dettaglio"];

const CATEGORY_CANDIDATES = ["categoria", "category"];

function findHeaderIndex(
  normalizedHeaders: string[],
  candidates: string[],
  excluded: Set<number> = new Set()
): number {
  for (const cand of candidates) {
    const exact = normalizedHeaders.findIndex(
      (h, i) => !excluded.has(i) && h === cand
    );
    if (exact !== -1) return exact;
  }
  for (const cand of candidates) {
    const partial = normalizedHeaders.findIndex(
      (h, i) => !excluded.has(i) && h.includes(cand)
    );
    if (partial !== -1) return partial;
  }
  return -1;
}

/**
 * Rileva automaticamente gli indici delle colonne a partire dalle intestazioni.
 * Non assegna una colonna generica "importo" per evitare ambiguità tra entrate e uscite.
 */
export function detectImportColumns(headers: string[]): ImportColumnMapping {
  const normalized = headers.map((h) => h.toLowerCase().trim());
  const used = new Set<number>();

  const dateIdx = findHeaderIndex(normalized, DATE_CANDIDATES, used);
  const dateCol = dateIdx >= 0 ? dateIdx : 0;
  if (headers.length > 0) used.add(dateCol);

  const payeeIdx = findHeaderIndex(normalized, PAYEE_CANDIDATES, used);
  const payeeCol =
    payeeIdx >= 0 ? payeeIdx : Math.min(1, Math.max(0, headers.length - 1));
  if (headers.length > 1) used.add(payeeCol);

  const incomeIdx = findHeaderIndex(normalized, INCOME_CANDIDATES, used);
  if (incomeIdx >= 0) used.add(incomeIdx);

  const expenseIdx = findHeaderIndex(normalized, EXPENSE_CANDIDATES, used);
  if (expenseIdx >= 0) used.add(expenseIdx);

  const notesIdx = findHeaderIndex(normalized, NOTES_CANDIDATES, used);
  if (notesIdx >= 0) used.add(notesIdx);

  const categoryIdx = findHeaderIndex(normalized, CATEGORY_CANDIDATES, used);

  return {
    date_col: dateCol,
    payee_col: payeeCol,
    income_col: incomeIdx >= 0 ? incomeIdx : null,
    expense_col: expenseIdx >= 0 ? expenseIdx : null,
    notes_col: notesIdx >= 0 ? notesIdx : null,
    category_col: categoryIdx >= 0 ? categoryIdx : null,
  };
}

/**
 * Verifica che il mapping delle colonne sia valido prima dell'invio al backend.
 * Restituisce null se valido, altrimenti un messaggio di errore in italiano.
 */
export function validateImportMapping(
  mapping: ImportColumnMapping
): string | null {
  if (mapping.date_col < 0) {
    return "Seleziona la colonna Data.";
  }
  if (mapping.payee_col < 0) {
    return "Seleziona la colonna Beneficiario.";
  }
  if (mapping.income_col == null && mapping.expense_col == null) {
    return "Seleziona almeno una colonna tra Entrate e Uscite.";
  }
  if (
    mapping.income_col != null &&
    mapping.expense_col != null &&
    mapping.income_col === mapping.expense_col
  ) {
    return "La colonna Entrate e la colonna Uscite non possono coincidere.";
  }
  return null;
}

function parseIsoDateParts(
  iso: string | null | undefined
): { year: number; month: number; day: number } | null {
  if (!iso) return null;
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(iso.trim());
  if (!match) return null;
  const year = Number(match[1]);
  const month = Number(match[2]);
  const day = Number(match[3]);
  if (month < 1 || month > 12) return null;
  const maxDay = daysInMonth(year, month);
  if (day < 1 || day > maxDay) return null;
  return { year, month, day };
}

function daysInMonth(year: number, month: number): number {
  return new Date(Date.UTC(year, month, 0)).getUTCDate();
}

function formatIso(year: number, month: number, day: number): string {
  const y = String(year).padStart(4, "0");
  const m = String(month).padStart(2, "0");
  const d = String(day).padStart(2, "0");
  return `${y}-${m}-${d}`;
}

/**
 * Normalizza il tipo periodo eventualmente restituito dal backend (IT o EN).
 */
export function normalizePeriodKind(
  raw: string | null | undefined
): ImportPeriodKind | null {
  if (!raw) return null;
  const norm = raw.toLowerCase().trim();
  switch (norm) {
    case "all":
    case "tutto":
    case "full":
      return "all";
    case "monthly":
    case "mensile":
    case "month":
      return "monthly";
    case "quarterly":
    case "trimestrale":
    case "quarter":
      return "quarterly";
    case "semiannual":
    case "semi-annual":
    case "semestrale":
    case "semester":
      return "semiannual";
    case "annual":
    case "annuale":
    case "yearly":
    case "year":
      return "annual";
    case "custom":
    case "personalizzato":
      return "custom";
    default:
      return null;
  }
}

/**
 * Classifica un intervallo di date ISO (YYYY-MM-DD) in un preset periodo
 * usando la formula a giorni inclusivi condivisa col backend:
 *   days = Math.floor((endMs - startMs) / 86_400_000) + 1
 *   - <= 35: "monthly"
 *   - 36..=105: "quarterly"
 *   - 106..=200: "semiannual"
 *   - 201..=375: "annual"
 *   - altrimenti: "custom"
 */
export function classifyPeriodKind(
  dateFrom: string | null | undefined,
  dateTo: string | null | undefined
): ImportPeriodKind {
  const hasFrom = Boolean(dateFrom && dateFrom.trim());
  const hasTo = Boolean(dateTo && dateTo.trim());
  if (!hasFrom && !hasTo) return "all";
  if (!hasFrom || !hasTo) return "custom";

  const start = parseIsoDateParts(dateFrom);
  const end = parseIsoDateParts(dateTo);
  if (!start || !end) return "custom";

  const startMs = Date.UTC(start.year, start.month - 1, start.day);
  const endMs = Date.UTC(end.year, end.month - 1, end.day);
  if (endMs < startMs) return "custom";

  const days = Math.floor((endMs - startMs) / 86_400_000) + 1;
  if (days <= 35) return "monthly";
  if (days <= 105) return "quarterly";
  if (days <= 200) return "semiannual";
  if (days <= 375) return "annual";
  return "custom";
}

/**
 * Calcola le date inizio/fine per un preset periodo a partire da una data di riferimento.
 */
export function computePeriodRange(
  kind: ImportPeriodKind,
  referenceDateIso?: string | null
): PeriodRange {
  if (kind === "all") {
    return { date_from: null, date_to: null };
  }

  const fallback = new Date();
  const ref = parseIsoDateParts(referenceDateIso) ?? {
    year: fallback.getFullYear(),
    month: fallback.getMonth() + 1,
    day: fallback.getDate(),
  };

  switch (kind) {
    case "monthly": {
      return {
        date_from: formatIso(ref.year, ref.month, 1),
        date_to: formatIso(ref.year, ref.month, daysInMonth(ref.year, ref.month)),
      };
    }
    case "quarterly": {
      const qStartMonth = Math.floor((ref.month - 1) / 3) * 3 + 1;
      const qEndMonth = qStartMonth + 2;
      return {
        date_from: formatIso(ref.year, qStartMonth, 1),
        date_to: formatIso(ref.year, qEndMonth, daysInMonth(ref.year, qEndMonth)),
      };
    }
    case "semiannual": {
      const hStartMonth = ref.month <= 6 ? 1 : 7;
      const hEndMonth = hStartMonth + 5;
      return {
        date_from: formatIso(ref.year, hStartMonth, 1),
        date_to: formatIso(ref.year, hEndMonth, daysInMonth(ref.year, hEndMonth)),
      };
    }
    case "annual": {
      return {
        date_from: formatIso(ref.year, 1, 1),
        date_to: formatIso(ref.year, 12, 31),
      };
    }
    case "custom": {
      const iso = formatIso(ref.year, ref.month, ref.day);
      return { date_from: iso, date_to: iso };
    }
  }
}

export function formatImportFormatLabel(format: string): string {
  switch (format.toLowerCase().trim()) {
    case "csv":
      return "CSV";
    case "xls":
      return "Excel (.xls)";
    case "xlsx":
      return "Excel (.xlsx)";
    case "pdf":
      return "PDF";
    default:
      return format.toUpperCase();
  }
}

export function formatPeriodKindLabel(
  kind: string | null | undefined
): string {
  const normalized = normalizePeriodKind(kind);
  switch (normalized) {
    case "all":
      return "Tutto il periodo";
    case "monthly":
      return "Mensile";
    case "quarterly":
      return "Trimestrale";
    case "semiannual":
      return "Semestrale";
    case "annual":
      return "Annuale";
    case "custom":
      return "Personalizzato";
    default:
      return "Non specificato";
  }
}

export const CSV_DELIMITER_OPTIONS: { value: string; label: string }[] = [
  { value: "", label: "Auto" },
  { value: ";", label: "Punto e virgola (;)" },
  { value: ",", label: "Virgola (,)" },
  { value: "\t", label: "Tabulazione (\\t)" },
  { value: "|", label: "Pipe (|)" },
];

export function formatDelimiterLabel(delimiter: string | null | undefined): string {
  if (!delimiter) return "Auto";
  if (delimiter === "\t") return "\\t (tab)";
  return delimiter;
}

/**
 * Converte una stringa data di anteprima (ISO o italiana) in YYYY-MM-DD, oppure null.
 */
export function parsePreviewDateToIso(raw: string | null | undefined): string | null {
  if (!raw) return null;
  const trimmed = raw.trim();
  if (!trimmed) return null;

  const isoMatch = /^(\d{4})[-/](\d{1,2})[-/](\d{1,2})(?:[ T].*)?$/.exec(trimmed);
  if (isoMatch) {
    const year = Number(isoMatch[1]);
    const month = Number(isoMatch[2]);
    const day = Number(isoMatch[3]);
    if (month < 1 || month > 12 || day < 1 || day > daysInMonth(year, month)) {
      return null;
    }
    return formatIso(year, month, day);
  }

  const itMatch = /^(\d{1,2})[/.-](\d{1,2})[/.-](\d{4})(?:[ T].*)?$/.exec(trimmed);
  if (itMatch) {
    const day = Number(itMatch[1]);
    const month = Number(itMatch[2]);
    const year = Number(itMatch[3]);
    if (month < 1 || month > 12 || day < 1 || day > daysInMonth(year, month)) {
      return null;
    }
    return formatIso(year, month, day);
  }

  return null;
}

export interface PeriodRowCounts {
  included: number;
  outOfPeriod: number;
  excludedManually: number;
  unparseableDate: number;
  total: number;
}

/**
 * Conta le righe di anteprima incluse/escluse rispetto al periodo selezionato
 * e alle eventuali righe deselezionate manualmente (0-based).
 */
export function countRowsByPeriod(
  rows: string[][],
  dateCol: number,
  dateFrom: string | null | undefined,
  dateTo: string | null | undefined,
  excludedRows?: ReadonlySet<number>
): PeriodRowCounts {
  const from = dateFrom?.trim() || null;
  const to = dateTo?.trim() || null;
  const hasFilter = Boolean(from || to);

  let included = 0;
  let outOfPeriod = 0;
  let excludedManually = 0;
  let unparseableDate = 0;

  for (let i = 0; i < rows.length; i += 1) {
    if (excludedRows?.has(i)) {
      excludedManually += 1;
      continue;
    }
    if (!hasFilter) {
      included += 1;
      continue;
    }
    const rawDate = dateCol >= 0 ? rows[i]?.[dateCol] : undefined;
    const iso = parsePreviewDateToIso(rawDate);
    if (!iso) {
      unparseableDate += 1;
      continue;
    }
    if ((from && iso < from) || (to && iso > to)) {
      outOfPeriod += 1;
    } else {
      included += 1;
    }
  }

  return {
    included,
    outOfPeriod,
    excludedManually,
    unparseableDate,
    total: rows.length,
  };
}
