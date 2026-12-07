import { Component, type ErrorInfo, type ReactNode } from "react";
import { AlertTriangle, RotateCcw } from "lucide-react";
import { tr, type LocaleDict } from "../lib/i18n";

interface ErrorBoundaryProps {
  resetKey?: string;
  dict?: LocaleDict;
  accentColor?: string;
  children: ReactNode;
}

interface ErrorBoundaryState {
  hasError: boolean;
  message: string;
}

export class ErrorBoundary extends Component<
  ErrorBoundaryProps,
  ErrorBoundaryState
> {
  state: ErrorBoundaryState = {
    hasError: false,
    message: "",
  };

  static getDerivedStateFromError(error: Error): ErrorBoundaryState {
    return {
      hasError: true,
      message: error?.message || String(error),
    };
  }

  componentDidCatch(error: Error, info: ErrorInfo): void {
    console.error("[WinUtility DB ErrorBoundary]", error, info.componentStack);
  }

  componentDidUpdate(prevProps: ErrorBoundaryProps): void {
    if (prevProps.resetKey !== this.props.resetKey && this.state.hasError) {
      this.setState({ hasError: false, message: "" });
    }
  }

  render() {
    if (!this.state.hasError) {
      return this.props.children;
    }

    const { dict, accentColor = "#06B6D4" } = this.props;
    const crashedTitle = dict
      ? tr(dict, "errors.view_crashed_title", "Unexpected interface error")
      : "Unexpected interface error";
    const crashedDesc = dict
      ? tr(
          dict,
          "errors.view_crashed_desc",
          "An error occurred while rendering this section."
        )
      : "An error occurred while rendering this section.";
    const reloadLabel = dict
      ? tr(dict, "errors.reload_view", "Reload view")
      : "Reload view";

    return (
      <div
        className="p-6 rounded-2xl border max-w-2xl mx-auto my-8 space-y-4"
        style={{
          backgroundColor: "var(--bg-panel)",
          borderColor: "rgba(244, 63, 94, 0.45)",
        }}
      >
        <div className="flex items-start gap-3">
          <div className="p-2.5 rounded-xl bg-rose-500/15 text-rose-400 shrink-0">
            <AlertTriangle className="w-5 h-5" />
          </div>
          <div className="space-y-1 min-w-0">
            <h3 className="text-sm font-semibold">{crashedTitle}</h3>
            <p className="text-xs leading-relaxed" style={{ color: "var(--text-secondary)" }}>
              {crashedDesc}
            </p>
          </div>
        </div>

        {this.state.message && (
          <pre
            className="p-3 rounded-xl border text-[11px] font-mono-tech overflow-x-auto select-text"
            style={{
              backgroundColor: "var(--bg-inset)",
              borderColor: "var(--border-subtle)",
              color: "var(--tone-rose, #FB7185)",
            }}
          >
            {this.state.message}
          </pre>
        )}

        <div className="flex justify-end">
          <button
            onClick={() => this.setState({ hasError: false, message: "" })}
            className="px-4 py-2 rounded-xl border text-xs font-semibold flex items-center gap-2 cursor-pointer hover:bg-white/5"
            style={{ borderColor: accentColor, color: "var(--accent-ink)" }}
          >
            <RotateCcw className="w-3.5 h-3.5" />
            {reloadLabel}
          </button>
        </div>
      </div>
    );
  }
}
