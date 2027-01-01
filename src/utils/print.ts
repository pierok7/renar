import { extractErrorMessage } from "./format";

function isThenable(value: unknown): value is PromiseLike<unknown> {
  return (
    value !== null &&
    (typeof value === "object" || typeof value === "function") &&
    "then" in value &&
    typeof (value as PromiseLike<unknown>).then === "function"
  );
}

function reportPrintError(err: unknown, onError?: (msg: string) => void): void {
  if (!onError) return;
  const detail = extractErrorMessage(err);
  onError(`Impossibile avviare la stampa: ${detail}`);
}

/**
 * Triggers printing for the current view across macOS WKWebView (where Tauri's
 * window.print() returns a Promise via plugin:webview|print), Windows WebView2,
 * and standard browsers (where window.print() returns void).
 */
export function printCurrentView(onError?: (msg: string) => void): void {
  try {
    const result: unknown = window.print();
    if (isThenable(result)) {
      Promise.resolve(result).catch((err: unknown) => {
        reportPrintError(err, onError);
      });
    }
  } catch (err: unknown) {
    reportPrintError(err, onError);
  }
}
