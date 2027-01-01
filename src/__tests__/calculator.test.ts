import { describe, expect, it } from "vitest";
import {
  calcBackspace,
  calcEquals,
  calcInputDecimal,
  calcInputDigit,
  calcPercent,
  calcSelectOp,
  formatCalcValue,
  INITIAL_CALC_STATE,
  parseCalcValue,
} from "../utils/calculator";

describe("calculator edge cases (BASSO-8)", () => {
  it("produces Errore on division by zero and resets cleanly on calcSelectOp", () => {
    let state = INITIAL_CALC_STATE;
    state = calcInputDigit(state, "5");
    state = calcSelectOp(state, "/");
    state = calcInputDigit(state, "0");
    state = calcEquals(state);

    expect(state.display).toBe("Errore");

    // Selecting a new operator after Errore must reset prev/op/display instead of retaining Errore
    const afterOp = calcSelectOp(state, "+");
    expect(afterOp).toEqual(INITIAL_CALC_STATE);
  });

  it("resets cleanly on digit, decimal, equals, or percent after Errore", () => {
    const errState = { display: "Errore", prev: 10, op: "/", resetNext: true };

    expect(calcInputDigit(errState, "7")).toEqual({
      display: "7",
      prev: null,
      op: null,
      resetNext: false,
    });
    expect(calcInputDecimal(errState)).toEqual({
      display: "0,",
      prev: null,
      op: null,
      resetNext: false,
    });
    expect(calcEquals(errState)).toEqual(INITIAL_CALC_STATE);
    expect(calcPercent(errState)).toEqual(INITIAL_CALC_STATE);
  });

  it("resets chained operator to Errore with cleared prev/op on division by zero", () => {
    let state = INITIAL_CALC_STATE;
    state = calcInputDigit(state, "8");
    state = calcSelectOp(state, "/");
    state = calcInputDigit(state, "0");
    state = calcSelectOp(state, "+");

    expect(state).toEqual({
      display: "Errore",
      prev: null,
      op: null,
      resetNext: true,
    });
  });

  it("resets to 0 on backspace when removing the last digit after an isolated minus sign", () => {
    const negSingle = { display: "-5", prev: null, op: null, resetNext: false };
    expect(calcBackspace(negSingle).display).toBe("0");

    const isolatedMinus = { display: "-", prev: null, op: null, resetNext: false };
    expect(calcBackspace(isolatedMinus).display).toBe("0");

    const negMulti = { display: "-12", prev: null, op: null, resetNext: false };
    expect(calcBackspace(negMulti).display).toBe("-1");
  });

  it("formats extreme values and scientific notation safely without overflow or underflow to 0", () => {
    expect(formatCalcValue(1e15)).toBe("1e+15");
    expect(formatCalcValue(1.234567e13)).toBe("1,234567e+13");
    expect(formatCalcValue(1e-8)).toBe("1e-8");
    expect(formatCalcValue(-2.5e-7)).toBe("-2,5e-7");
    expect(formatCalcValue(-0)).toBe("0");
    expect(formatCalcValue(Number.POSITIVE_INFINITY)).toBe("Errore");
    expect(formatCalcValue(Number.NaN)).toBe("Errore");
    expect(parseCalcValue(formatCalcValue(1.25e14))).toBeCloseTo(1.25e14, -6);
  });
});
