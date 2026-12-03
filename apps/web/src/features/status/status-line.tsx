export function StatusLine({ ready }: { ready: boolean }) {
  return (
    <p role="status" className="flex items-center gap-2">
      <span aria-hidden className={`size-2 rounded-full ${ready ? "bg-accent" : "bg-danger"}`} />
      {ready ? "API and database are running" : "API or database is not reachable"}
    </p>
  );
}
