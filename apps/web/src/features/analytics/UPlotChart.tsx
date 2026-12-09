import { useEffect, useRef } from "react";
import uPlot from "uplot";
import "uplot/dist/uPlot.min.css";

export interface UPlotChartProps {
  data: uPlot.AlignedData;
  options: uPlot.Options;
  ariaLabel: string;
  resetKey?: string;
  testId?: string;
  height?: number;
}

export function UPlotChart({
  data,
  options,
  ariaLabel,
  resetKey,
  testId,
  height,
}: UPlotChartProps) {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const plotRef = useRef<uPlot | null>(null);

  useEffect(() => {
    const container = containerRef.current;
    if (!container) return;

    plotRef.current?.destroy();
    plotRef.current = null;
    container.replaceChildren();

    if (data.length === 0) return;

    const resolvedHeight = height ?? options.height;
    const measureWidth = () =>
      Math.max(220, Math.min((container.clientWidth || 720) - 18, 1280));

    try {
      plotRef.current = new uPlot(
        {
          ...options,
          height: resolvedHeight,
          width: measureWidth(),
        },
        data,
        container,
      );
    } catch {
      container.replaceChildren();
    }

    let observer: ResizeObserver | null = null;
    if (typeof ResizeObserver !== "undefined" && plotRef.current) {
      observer = new ResizeObserver(() => {
        if (!plotRef.current || !container) return;
        const nextWidth = measureWidth();
        if (nextWidth > 0) {
          plotRef.current.setSize({ width: nextWidth, height: resolvedHeight });
        }
      });
      observer.observe(container);
    }

    return () => {
      observer?.disconnect();
      plotRef.current?.destroy();
      plotRef.current = null;
    };
  }, [data, height, options, resetKey]);

  return (
    <div
      ref={containerRef}
      role="img"
      aria-label={ariaLabel}
      data-testid={testId}
      className="w-full overflow-hidden rounded-xl border border-[var(--pc-border)] bg-[var(--pc-chart-bg)] p-2"
      style={{ minHeight: (height ?? options.height) + 16 }}
    />
  );
}
