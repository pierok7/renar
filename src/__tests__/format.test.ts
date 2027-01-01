import { describe, expect, it } from "vitest";
import {
  centsToInputString,
  formatCents,
  formatCurrency,
  formatDateIt,
  parseAmountToCents,
} from "../utils/format";

describe("formatCents", () => {
  it("formats positive, zero, and negative EUR amounts with Italian separators", () => {
    expect(formatCents(0)).toBe("€ 0,00");
    expect(formatCents(5)).toBe("€ 0,05");
    expect(formatCents(1250)).toBe("€ 12,50");
    expect(formatCents(123456)).toBe("€ 1.234,56");
    expect(formatCents(100000000)).toBe("€ 1.000.000,00");
    expect(formatCents(-123456)).toBe("-€ 1.234,56");
  });

  it("supports different currencies", () => {
    expect(formatCents(2500, "USD")).toBe("$ 25,00");
    expect(formatCents(2500, "GBP")).toBe("£ 25,00");
    expect(formatCents(2500, "CHF")).toBe("CHF 25,00");
  });
});

describe("formatCurrency", () => {
  it("formats EUR, USD, GBP, and CHF amounts including negatives and thousands", () => {
    expect(formatCurrency(123456, "EUR")).toBe("€ 1.234,56");
    expect(formatCurrency(-98765, "USD")).toBe("-$ 987,65");
    expect(formatCurrency(500000, "GBP")).toBe("£ 5.000,00");
    expect(formatCurrency(4250, "CHF")).toBe("CHF 42,50");
    expect(formatCurrency(0)).toBe("€ 0,00");
  });
});

describe("parseAmountToCents", () => {
  it("parses comma decimal inputs accurately without floating point drift", () => {
    expect(parseAmountToCents("12,50")).toBe(1250);
    expect(parseAmountToCents("19,99")).toBe(1999);
    expect(parseAmountToCents("0,01")).toBe(1);
    expect(parseAmountToCents("1.234,56")).toBe(123456);
    expect(parseAmountToCents("1.000.000,05")).toBe(100000005);
  });

  it("parses dot decimal and US thousands inputs", () => {
    expect(parseAmountToCents("12.50")).toBe(1250);
    expect(parseAmountToCents("12.5")).toBe(1250);
    expect(parseAmountToCents("1,234.56")).toBe(123456);
    expect(parseAmountToCents("100")).toBe(10000);
    expect(parseAmountToCents("1.234")).toBe(123400);
  });

  it("handles signs, whitespace, and currency symbols", () => {
    expect(parseAmountToCents(" -45,30 ")).toBe(-4530);
    expect(parseAmountToCents("+100,00")).toBe(10000);
    expect(parseAmountToCents("€ 1.234,56")).toBe(123456);
    expect(parseAmountToCents("-€ 10,00")).toBe(-1000);
    expect(parseAmountToCents("-0,00")).toBe(0);
  });

  it("rejects invalid inputs", () => {
    expect(parseAmountToCents("")).toBeNull();
    expect(parseAmountToCents("   ")).toBeNull();
    expect(parseAmountToCents("abc")).toBeNull();
    expect(parseAmountToCents("12,345")).toBeNull();
    expect(parseAmountToCents("12,34,56")).toBeNull();
    expect(parseAmountToCents("12.3456")).toBeNull();
  });
});

describe("centsToInputString and formatDateIt", () => {
  it("converts cents back to editable Italian decimal string", () => {
    expect(centsToInputString(1250)).toBe("12,50");
    expect(centsToInputString(-505)).toBe("-5,05");
  });

  it("formats ISO dates as DD/MM/YYYY", () => {
    expect(formatDateIt("2026-12-07")).toBe("07/12/2026");
    expect(formatDateIt("")).toBe("");
  });
});
