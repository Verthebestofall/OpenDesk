/** Honest marker for features that are not built yet. */
export function NotYet({ phase, children }: { phase: string; children: React.ReactNode }) {
  return (
    <div className="notyet">
      <span className="badge">Planned · {phase}</span>
      <span>{children}</span>
    </div>
  );
}
