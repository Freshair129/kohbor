import type { ReactNode } from "react";
import { useExitMotion } from "./exitMotion";

/** Content that rises in, and fades out when its key changes or it is removed. */
export function Presence({ children, className = "setup-enter" }: { children: ReactNode; className?: string }) {
  const ref = useExitMotion<HTMLDivElement>();
  return <div ref={ref} className={className}>{children}</div>;
}
