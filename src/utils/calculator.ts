export interface CalcState {
  display: string;
  prev: number | null;
  op: string | null;
  resetNext: boolean;
}

export const INITIAL_CALC_STATE: CalcState = {
  display: "0",
  prev: null,
  op: null,
  resetNext: false,
};

export function parseCalcValue(s: string): number {
  const n = Number.parseFloat(s.replace(",", "."));
  return Number.isFinite(n) ? n : 0;
}

export function formatCalcValue(n: number): string {
  if (!Number.isFinite(n)) return "Errore";
  if (n === 0) return "0";
  const abs = Math.abs(n);
  if (abs >= 1e12 || abs < 1e-6) {
    const exp = n.toExponential(6).replace(/\.?0+(e[+-]\d+)$/i, "$1");
    return exp.replace(".", ",");
  }
  const rounded = Math.round(n * 1e8) / 1e8;
  if (!Number.isFinite(rounded) || rounded === 0) return "0";
  return String(rounded).replace(".", ",");
}

export function computeCalcOp(a: number, b: number, op: string): number {
  switch (op) {
    case "+":
      return a + b;
    case "-":
      return a - b;
    case "*":
      return a * b;
    case "/":
      return b === 0 ? Number.NaN : a / b;
    default:
      return b;
  }
}

export function calcInputDigit(state: CalcState, digit: string): CalcState {
  if (state.display === "Errore") {
    return { display: digit, prev: null, op: null, resetNext: false };
  }
  if (state.resetNext) {
    return { ...state, display: digit, resetNext: false };
  }
  return {
    ...state,
    display: state.display === "0" ? digit : state.display + digit,
  };
}

export function calcInputDecimal(state: CalcState): CalcState {
  if (state.display === "Errore") {
    return { display: "0,", prev: null, op: null, resetNext: false };
  }
  if (state.resetNext) {
    return { ...state, display: "0,", resetNext: false };
  }
  if (!state.display.includes(",")) {
    return { ...state, display: state.display + "," };
  }
  return state;
}

export function calcClear(): CalcState {
  return INITIAL_CALC_STATE;
}

export function calcBackspace(state: CalcState): CalcState {
  if (state.display === "Errore") {
    return INITIAL_CALC_STATE;
  }
  if (state.resetNext) {
    return { ...state, display: "0", resetNext: false };
  }
  if (state.display.length <= 1) {
    return { ...state, display: "0" };
  }
  const next = state.display.slice(0, -1);
  if (next === "" || next === "-" || next === "+") {
    return { ...state, display: "0" };
  }
  return { ...state, display: next };
}

export function calcSelectOp(state: CalcState, nextOp: string): CalcState {
  if (state.display === "Errore") {
    return INITIAL_CALC_STATE;
  }
  const current = parseCalcValue(state.display);
  if (state.prev !== null && state.op && !state.resetNext) {
    const result = computeCalcOp(state.prev, current, state.op);
    if (!Number.isFinite(result)) {
      return { display: "Errore", prev: null, op: null, resetNext: true };
    }
    return {
      display: formatCalcValue(result),
      prev: result,
      op: nextOp,
      resetNext: true,
    };
  }
  return {
    ...state,
    prev: current,
    op: nextOp,
    resetNext: true,
  };
}

export function calcEquals(state: CalcState): CalcState {
  if (state.display === "Errore") {
    return INITIAL_CALC_STATE;
  }
  if (state.prev === null || !state.op) return state;
  const current = parseCalcValue(state.display);
  const result = computeCalcOp(state.prev, current, state.op);
  return {
    display: formatCalcValue(result),
    prev: null,
    op: null,
    resetNext: true,
  };
}

export function calcPercent(state: CalcState): CalcState {
  if (state.display === "Errore") {
    return INITIAL_CALC_STATE;
  }
  const current = parseCalcValue(state.display);
  const val = state.prev !== null ? (state.prev * current) / 100 : current / 100;
  if (!Number.isFinite(val)) {
    return { display: "Errore", prev: null, op: null, resetNext: true };
  }
  return {
    ...state,
    display: formatCalcValue(val),
    resetNext: true,
  };
}
