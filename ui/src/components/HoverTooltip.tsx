import { useState, type ReactNode } from "react";

interface HoverTooltipProps {
  title?: string;
  content: string;
  tone?: "amber" | "emerald" | "cyan";
  children: ReactNode;
}

export function HoverTooltip({
  title,
  content,
  tone = "amber",
  children,
}: HoverTooltipProps) {
  const [open, setOpen] = useState(false);

  const borderColor =
    tone === "emerald"
      ? "rgba(16, 185, 129, 0.5)"
      : tone === "cyan"
      ? "rgba(6, 182, 212, 0.5)"
      : "rgba(245, 158, 11, 0.55)";

  const titleColor =
    tone === "emerald"
      ? "#34D399"
      : tone === "cyan"
      ? "#22D3EE"
      : "#FBBF24";

  return (
    <div
      className="relative inline-flex items-center"
      onMouseEnter={() => setOpen(true)}
      onMouseLeave={() => setOpen(false)}
      onFocus={() => setOpen(true)}
      onBlur={() => setOpen(false)}
    >
      {children}
      {open && content && (
        <div
          role="tooltip"
          className="absolute right-0 bottom-full mb-2 z-50 w-72 max-w-[80vw] p-3 rounded-xl border shadow-2xl pointer-events-none whitespace-normal text-left"
          style={{
            backgroundColor: "var(--bg-panel-elevated)",
            borderColor,
          }}
        >
          {title && (
            <div className="text-[11px] font-semibold mb-1" style={{ color: titleColor }}>
              {title}
            </div>
          )}
          <div className="text-[11px] leading-relaxed" style={{ color: "var(--text-primary)" }}>
            {content}
          </div>
        </div>
      )}
    </div>
  );
}
