import type { ReactNode } from "react";
import { Link, useInRouterContext } from "react-router-dom";

export interface SafeLinkProps {
  to: string;
  className?: string;
  children: ReactNode;
  "data-testid"?: string;
  "aria-label"?: string;
}

export function SafeLink({
  to,
  className,
  children,
  "data-testid": testId,
  "aria-label": ariaLabel,
}: SafeLinkProps) {
  const inRouter = useInRouterContext();
  if (inRouter) {
    return (
      <Link
        to={to}
        className={className}
        data-testid={testId}
        aria-label={ariaLabel}
      >
        {children}
      </Link>
    );
  }
  return (
    <a
      href={to}
      className={className}
      data-testid={testId}
      aria-label={ariaLabel}
    >
      {children}
    </a>
  );
}
