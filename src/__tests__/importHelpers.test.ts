import { describe, expect, it } from "vitest";
import {
  classifyPeriodKind,
  computePeriodRange,
  countRowsByPeriod,
  detectImportColumns,
  formatDelimiterLabel,
  formatImportFormatLabel,
  formatPeriodKindLabel,
  normalizePeriodKind,
  parsePreviewDateToIso,
  validateImportMapping,
} from "../utils/importHelpers";

describe("detectImportColumns", () => {
  it("rileva intestazioni italiane Entrate/Uscite", () => {
    const headers = ["Data Operazione", "Descrizione", "Entrate", "Uscite", "Note"];
    expect(detectImportColumns(headers)).toEqual({
      date_col: 0,
      payee_col: 1,
      income_col: 2,
      expense_col: 3,
      notes_col: 4,
      category_col: null,
    });
  });

  it("rileva varianti bancarie Dare/Avere e Categoria", () => {
    const headers = ["Valuta", "Causale", "Dare", "Avere", "Categoria"];
    expect(detectImportColumns(headers)).toEqual({
      date_col: 0,
      payee_col: 1,
      income_col: 3,
      expense_col: 2,
      notes_col: null,
      category_col: 4,
    });
  });

  it("rileva Accrediti/Addebiti e varianti inglesi Credit/Debit/Income/Expense", () => {
    expect(
      detectImportColumns(["Data", "Beneficiario", "Accrediti", "Addebiti"])
    ).toMatchObject({ income_col: 2, expense_col: 3 });

    expect(
      detectImportColumns(["Date", "Payee", "Income", "Expense", "Details"])
    ).toMatchObject({ date_col: 0, payee_col: 1, income_col: 2, expense_col: 3 });

    expect(
      detectImportColumns(["Date", "Payee", "Credit", "Debit"])
    ).toMatchObject({ income_col: 2, expense_col: 3 });
  });

  it("lascia income_col e expense_col null se non presenti", () => {
    const headers = ["Data", "Descrizione", "Importo Generico"];
    const detected = detectImportColumns(headers);
    expect(detected.income_col).toBeNull();
    expect(detected.expense_col).toBeNull();
  });
});

describe("validateImportMapping", () => {
  it("accetta mapping con entrambe o almeno una tra entrate e uscite", () => {
    expect(
      validateImportMapping({
        date_col: 0,
        payee_col: 1,
        income_col: 2,
        expense_col: 3,
        notes_col: null,
        category_col: null,
      })
    ).toBeNull();

    expect(
      validateImportMapping({
        date_col: 0,
        payee_col: 1,
        income_col: 2,
        expense_col: null,
        notes_col: null,
        category_col: null,
      })
    ).toBeNull();

    expect(
      validateImportMapping({
        date_col: 0,
        payee_col: 1,
        income_col: null,
        expense_col: 3,
        notes_col: null,
        category_col: null,
      })
    ).toBeNull();
  });

  it("rifiuta mapping senza entrate né uscite o con colonne coincidenti", () => {
    expect(
      validateImportMapping({
        date_col: 0,
        payee_col: 1,
        income_col: null,
        expense_col: null,
        notes_col: null,
        category_col: null,
      })
    ).toBeTruthy();

    expect(
      validateImportMapping({
        date_col: 0,
        payee_col: 1,
        income_col: 2,
        expense_col: 2,
        notes_col: null,
        category_col: null,
      })
    ).toBeTruthy();
  });
});

describe("classifyPeriodKind e computePeriodRange", () => {
  it("classifica correttamente tutti i preset calendario e confini inclusivi", () => {
    expect(classifyPeriodKind(null, null)).toBe("all");
    expect(classifyPeriodKind("2026-01-01", "2026-01-31")).toBe("monthly");
    expect(classifyPeriodKind("2024-02-01", "2024-02-29")).toBe("monthly");
    expect(classifyPeriodKind("2026-01-01", "2026-03-31")).toBe("quarterly");
    expect(classifyPeriodKind("2026-07-01", "2026-12-31")).toBe("semiannual");
    expect(classifyPeriodKind("2026-01-01", "2026-12-31")).toBe("annual");
    expect(classifyPeriodKind("2026-01-01", null)).toBe("custom");
    expect(classifyPeriodKind("2026-02-01", "2026-01-01")).toBe("custom");

    // Confini esatti a giorni inclusivi: days = floor((end - start) / 86_400_000) + 1
    // 35 giorni -> monthly, 36 giorni -> quarterly
    expect(classifyPeriodKind("2026-01-01", "2026-02-04")).toBe("monthly");
    expect(classifyPeriodKind("2026-01-01", "2026-02-05")).toBe("quarterly");
    // 105 giorni -> quarterly, 106 giorni -> semiannual
    expect(classifyPeriodKind("2026-01-01", "2026-04-15")).toBe("quarterly");
    expect(classifyPeriodKind("2026-01-01", "2026-04-16")).toBe("semiannual");
    // 200 giorni -> semiannual, 201 giorni -> annual
    expect(classifyPeriodKind("2026-01-01", "2026-07-19")).toBe("semiannual");
    expect(classifyPeriodKind("2026-01-01", "2026-07-20")).toBe("annual");
    // 375 giorni -> annual, 376 giorni -> custom
    expect(classifyPeriodKind("2026-01-01", "2027-01-10")).toBe("annual");
    expect(classifyPeriodKind("2026-01-01", "2027-01-11")).toBe("custom");
  });

  it("calcola gli intervalli data a partire da una data di riferimento", () => {
    expect(computePeriodRange("all", "2026-05-15")).toEqual({
      date_from: null,
      date_to: null,
    });
    expect(computePeriodRange("monthly", "2024-02-10")).toEqual({
      date_from: "2024-02-01",
      date_to: "2024-02-29",
    });
    expect(computePeriodRange("quarterly", "2026-05-15")).toEqual({
      date_from: "2026-04-01",
      date_to: "2026-06-30",
    });
    expect(computePeriodRange("semiannual", "2026-08-01")).toEqual({
      date_from: "2026-07-01",
      date_to: "2026-12-31",
    });
    expect(computePeriodRange("annual", "2026-03-20")).toEqual({
      date_from: "2026-01-01",
      date_to: "2026-12-31",
    });
  });

  it("normalizza e formatta label formato e periodo in italiano", () => {
    expect(normalizePeriodKind("mensile")).toBe("monthly");
    expect(normalizePeriodKind("TRIMESTRALE")).toBe("quarterly");
    expect(normalizePeriodKind("semiannual")).toBe("semiannual");
    expect(normalizePeriodKind("sconosciuto")).toBeNull();

    expect(formatImportFormatLabel("csv")).toBe("CSV");
    expect(formatImportFormatLabel("xls")).toBe("Excel (.xls)");
    expect(formatImportFormatLabel("xlsx")).toBe("Excel (.xlsx)");
    expect(formatImportFormatLabel("pdf")).toBe("PDF");

    expect(formatPeriodKindLabel("monthly")).toBe("Mensile");
    expect(formatPeriodKindLabel("quarterly")).toBe("Trimestrale");
    expect(formatPeriodKindLabel("semiannual")).toBe("Semestrale");
    expect(formatPeriodKindLabel("annual")).toBe("Annuale");
    expect(formatPeriodKindLabel("all")).toBe("Tutto il periodo");
    expect(formatPeriodKindLabel("custom")).toBe("Personalizzato");
    expect(formatDelimiterLabel(null)).toBe("Auto");
    expect(formatDelimiterLabel("\t")).toBe("\\t (tab)");
    expect(formatDelimiterLabel(";")).toBe(";");
  });
});

describe("parsePreviewDateToIso e countRowsByPeriod", () => {
  it("normalizza date ISO e italiane e scarta valori non validi", () => {
    expect(parsePreviewDateToIso("2026-03-15")).toBe("2026-03-15");
    expect(parsePreviewDateToIso("15/03/2026")).toBe("2026-03-15");
    expect(parsePreviewDateToIso("5-3-2026 10:30")).toBe("2026-03-05");
    expect(parsePreviewDateToIso("31/02/2026")).toBeNull();
    expect(parsePreviewDateToIso("n/a")).toBeNull();
    expect(parsePreviewDateToIso("")).toBeNull();
  });

  it("conta correttamente righe incluse, fuori periodo, escluse manualmente e date non leggibili", () => {
    const rows = [
      ["01/01/2026", "A"],
      ["15/01/2026", "B"],
      ["05/02/2026", "C"],
      ["20/01/2026", "D"],
      ["testo libero", "E"],
    ];

    expect(countRowsByPeriod(rows, 0, null, null)).toEqual({
      included: 5,
      outOfPeriod: 0,
      excludedManually: 0,
      unparseableDate: 0,
      total: 5,
    });

    const excluded = new Set<number>([3]);
    expect(
      countRowsByPeriod(rows, 0, "2026-01-01", "2026-01-31", excluded)
    ).toEqual({
      included: 2,
      outOfPeriod: 1,
      excludedManually: 1,
      unparseableDate: 1,
      total: 5,
    });
  });
});
