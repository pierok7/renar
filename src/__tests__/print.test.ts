import { afterEach, describe, expect, it, vi } from "vitest";
import { printCurrentView } from "../utils/print";

const flushMicrotasks = () => new Promise<void>((resolve) => setTimeout(resolve, 0));

describe("printCurrentView", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it("does not call onError when window.print returns undefined synchronously", () => {
    const printMock = vi.fn(() => undefined);
    vi.stubGlobal("window", { print: printMock });
    const onError = vi.fn();

    printCurrentView(onError);

    expect(printMock).toHaveBeenCalledTimes(1);
    expect(onError).not.toHaveBeenCalled();
  });

  it("does not call onError when window.print returns a resolved Promise", async () => {
    const printMock = vi.fn(() => Promise.resolve());
    vi.stubGlobal("window", { print: printMock });
    const onError = vi.fn();

    printCurrentView(onError);
    await flushMicrotasks();

    expect(printMock).toHaveBeenCalledTimes(1);
    expect(onError).not.toHaveBeenCalled();
  });

  it("calls onError when window.print returns a rejected Promise with an Error", async () => {
    const printMock = vi.fn(() => Promise.reject(new Error("WKWebView print denied")));
    vi.stubGlobal("window", { print: printMock });
    const onError = vi.fn();

    printCurrentView(onError);
    await flushMicrotasks();

    expect(printMock).toHaveBeenCalledTimes(1);
    expect(onError).toHaveBeenCalledTimes(1);
    expect(onError).toHaveBeenCalledWith("Impossibile avviare la stampa: WKWebView print denied");
  });

  it("calls onError with a fallback string when window.print rejects with a non-Error value", async () => {
    const printMock = vi.fn(() => Promise.reject({ code: 500 }));
    vi.stubGlobal("window", { print: printMock });
    const onError = vi.fn();

    printCurrentView(onError);
    await flushMicrotasks();

    expect(printMock).toHaveBeenCalledTimes(1);
    expect(onError).toHaveBeenCalledTimes(1);
    expect(typeof onError.mock.calls[0][0]).toBe("string");
    expect(onError.mock.calls[0][0]).toContain("Impossibile avviare la stampa:");
  });

  it("calls onError without crashing when window.print throws synchronously", () => {
    const printMock = vi.fn(() => {
      throw new Error("Print dialog unavailable");
    });
    vi.stubGlobal("window", { print: printMock });
    const onError = vi.fn();

    expect(() => printCurrentView(onError)).not.toThrow();
    expect(printMock).toHaveBeenCalledTimes(1);
    expect(onError).toHaveBeenCalledTimes(1);
    expect(onError).toHaveBeenCalledWith("Impossibile avviare la stampa: Print dialog unavailable");
  });

  it("does not throw when onError is omitted and window.print fails", async () => {
    const printMock = vi.fn(() => Promise.reject(new Error("Silent failure")));
    vi.stubGlobal("window", { print: printMock });

    expect(() => printCurrentView()).not.toThrow();
    await flushMicrotasks();
    expect(printMock).toHaveBeenCalledTimes(1);
  });
});
