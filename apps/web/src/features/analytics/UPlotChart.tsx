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
    try {
      plotRef.current = new uPlot(
        {
          ...options,
          height: height ?? options.height,
          width: Math.max(
            280,
            Math.min(container.clientWidth || 720, 1120),
          ),
        },
        data,
        container,
      );
    } catch {
      container.replaceChildren();
    }

    return () => {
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
      className="w-full overflow-hidden"
      style={{ minHeight: height ?? options.height }}
    />
  );
}
