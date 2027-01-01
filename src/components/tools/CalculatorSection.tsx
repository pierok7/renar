import { useState } from "react";
import { Calculator, Check, Copy, Delete } from "lucide-react";
import {
  calcBackspace,
  calcClear,
  calcEquals,
  calcInputDecimal,
  calcInputDigit,
  calcPercent,
  calcSelectOp,
  formatCalcValue,
  INITIAL_CALC_STATE,
} from "../../utils/calculator";

interface CalculatorSectionProps {
  onError: (msg: string) => void;
}

export function CalculatorSection({ onError }: CalculatorSectionProps) {
  const [calc, setCalc] = useState(INITIAL_CALC_STATE);
  const [calcCopied, setCalcCopied] = useState(false);

  const calcCopyResult = async () => {
    try {
      await navigator.clipboard.writeText(calc.display);
      setCalcCopied(true);
      window.setTimeout(() => setCalcCopied(false), 1800);
    } catch {
      onError("Impossibile copiare negli appunti.");
    }
  };

  return (
    <div
      className="card"
      tabIndex={0}
      onKeyDown={(e) => {
        if (e.key >= "0" && e.key <= "9") setCalc((s) => calcInputDigit(s, e.key));
        else if (e.key === "," || e.key === ".") setCalc((s) => calcInputDecimal(s));
        else if (e.key === "+" || e.key === "-" || e.key === "*" || e.key === "/") {
          setCalc((s) => calcSelectOp(s, e.key));
        } else if (e.key === "%") setCalc((s) => calcPercent(s));
        else if (e.key === "Enter" || e.key === "=") {
          e.preventDefault();
          setCalc((s) => calcEquals(s));
        } else if (e.key === "Backspace") setCalc((s) => calcBackspace(s));
        else if (e.key === "Escape") setCalc(calcClear());
      }}
    >
      <div className="card-header">
        <span className="card-title">
          <Calculator size={16} />
          Calcolatrice Rapida
        </span>
        <button
          type="button"
          className="btn btn-sm"
          onClick={calcCopyResult}
          title="Copia risultato negli appunti"
        >
          {calcCopied ? <Check size={13} /> : <Copy size={13} />}
          {calcCopied ? "Copiato" : "Copia"}
        </button>
      </div>
      <div className="card-body stack-sm">
        <div className="calc-display num">
          <div className="calc-expr">
            {calc.prev !== null && calc.op
              ? `${formatCalcValue(calc.prev)} ${calc.op}`
              : "\u00A0"}
          </div>
          <div className="calc-value">{calc.display}</div>
        </div>
        <div className="calc-grid">
          <button type="button" className="calc-btn calc-btn-fn" onClick={() => setCalc(calcClear())}>
            C
          </button>
          <button
            type="button"
            className="calc-btn calc-btn-fn"
            onClick={() => setCalc((s) => calcBackspace(s))}
            title="Cancella"
          >
            <Delete size={15} />
          </button>
          <button
            type="button"
            className="calc-btn calc-btn-fn"
            onClick={() => setCalc((s) => calcPercent(s))}
          >
            %
          </button>
          <button
            type="button"
            className="calc-btn calc-btn-op"
            onClick={() => setCalc((s) => calcSelectOp(s, "/"))}
          >
            ÷
          </button>

          {["7", "8", "9"].map((d) => (
            <button
              key={d}
              type="button"
              className="calc-btn"
              onClick={() => setCalc((s) => calcInputDigit(s, d))}
            >
              {d}
            </button>
          ))}
          <button
            type="button"
            className="calc-btn calc-btn-op"
            onClick={() => setCalc((s) => calcSelectOp(s, "*"))}
          >
            ×
          </button>

          {["4", "5", "6"].map((d) => (
            <button
              key={d}
              type="button"
              className="calc-btn"
              onClick={() => setCalc((s) => calcInputDigit(s, d))}
            >
              {d}
            </button>
          ))}
          <button
            type="button"
            className="calc-btn calc-btn-op"
            onClick={() => setCalc((s) => calcSelectOp(s, "-"))}
          >
            −
          </button>

          {["1", "2", "3"].map((d) => (
            <button
              key={d}
              type="button"
              className="calc-btn"
              onClick={() => setCalc((s) => calcInputDigit(s, d))}
            >
              {d}
            </button>
          ))}
          <button
            type="button"
            className="calc-btn calc-btn-op"
            onClick={() => setCalc((s) => calcSelectOp(s, "+"))}
          >
            +
          </button>

          <button
            type="button"
            className="calc-btn"
            style={{ gridColumn: "span 2" }}
            onClick={() => setCalc((s) => calcInputDigit(s, "0"))}
          >
            0
          </button>
          <button
            type="button"
            className="calc-btn"
            onClick={() => setCalc((s) => calcInputDecimal(s))}
          >
            ,
          </button>
          <button
            type="button"
            className="calc-btn calc-btn-eq"
            onClick={() => setCalc((s) => calcEquals(s))}
          >
            =
          </button>
        </div>
      </div>
    </div>
  );
}
