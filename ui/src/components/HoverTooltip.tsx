import { useCallback, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";

interface HoverTooltipProps {
  title?: string;
  content: string;
  tone?: "amber" | "emerald" | "cyan";
  preferredPlacement?: "auto" | "top" | "bottom";
  children: ReactNode;
}

export function HoverTooltip({
  title,
  content,
  tone = "amber",
  preferredPlacement = "auto",
  children,
}: HoverTooltipProps) {
  const [open, setOpen] = useState(false);
  const triggerRef = useRef<HTMLDivElement>(null);
  const tooltipRef = useRef<HTMLDivElement>(null);
  const [coords, setCoords] = useState<{ top: number; left: number; ready: boolean }>({
    top: -9999,
    left: -9999,
    ready: false,
  });

  const borderColor =
    tone === "emerald"
      ? "rgba(16, 185, 129, 0.5)"
      : tone === "cyan"
      ? "rgba(6, 182, 212, 0.5)"
      : "rgba(245, 158, 11, 0.55)";

  const titleColor =
    tone === "emerald"
      ? "var(--tone-emerald, #34D399)"
      : tone === "cyan"
      ? "var(--tone-cyan, #22D3EE)"
      : "var(--tone-amber, #FBBF24)";

  const updatePosition = useCallback(() => {
    const triggerEl = triggerRef.current;
    if (!triggerEl) return;

    const rect = triggerEl.getBoundingClientRect();
    const tipEl = tooltipRef.current;
    const tipRect = tipEl?.getBoundingClientRect();
    const tipW = tipRect && tipRect.width > 0 ? tipRect.width : 288;
    const tipH = tipRect && tipRect.height > 0 ? tipRect.height : 88;
    const TOP_SAFE_MARGIN = 56;

    const placeBelow =
      preferredPlacement === "bottom" ||
      (preferredPlacement === "auto" &&
        rect.top < tipH + TOP_SAFE_MARGIN + 8 &&
        window.innerHeight - rect.bottom >= Math.min(tipH + 12, rect.top));

    const rawTop = placeBelow ? rect.bottom + 8 : rect.top - tipH - 8;
    const maxTop = Math.max(TOP_SAFE_MARGIN, window.innerHeight - tipH - 8);
    const top = Math.min(Math.max(TOP_SAFE_MARGIN, rawTop), maxTop);

    const rawLeft = rect.right - tipW;
    const maxLeft = Math.max(12, window.innerWidth - tipW - 12);
    const left = Math.min(Math.max(12, rawLeft), maxLeft);

    setCoords({ top, left, ready: Boolean(tipEl) });
  }, [preferredPlacement]);

  useLayoutEffect(() => {
    if (!open) {
      setCoords((prev) => (prev.ready ? { ...prev, ready: false } : prev));
      return;
    }
    updatePosition();
    const raf = window.requestAnimationFrame(updatePosition);
    return () => window.cancelAnimationFrame(raf);
  }, [open, content, title, updatePosition]);

  useEffect(() => {
    if (!open) return;
    const handleScrollOrResize = () => updatePosition();
    window.addEventListener("scroll", handleScrollOrResize, true);
    window.addEventListener("resize", handleScrollOrResize);
    return () => {
      window.removeEventListener("scroll", handleScrollOrResize, true);
      window.removeEventListener("resize", handleScrollOrResize);
    };
  }, [open, updatePosition]);

  return (
    <div
      ref={triggerRef}
      className="relative inline-flex items-center"
      onMouseEnter={() => setOpen(true)}
      onMouseLeave={() => setOpen(false)}
      onFocus={() => setOpen(true)}
      onBlur={() => setOpen(false)}
    >
      {children}
      {open &&
        content &&
        typeof document !== "undefined" &&
        createPortal(
          <div
            ref={tooltipRef}
            role="tooltip"
            className="w-72 max-w-[80vw] p-3 rounded-xl border shadow-2xl pointer-events-none whitespace-normal text-left"
            style={{
              position: "fixed",
              top: coords.top,
              left: coords.left,
              zIndex: 9999,
              opacity: coords.ready ? 1 : 0,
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
          </div>,
          document.body
        )}
    </div>
  );
}
