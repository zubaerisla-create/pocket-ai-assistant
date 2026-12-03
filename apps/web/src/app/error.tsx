"use client";

export default function ErrorPage({ reset }: { error: Error; reset: () => void }) {
  return (
    <main className="mx-auto flex min-h-dvh max-w-[720px] flex-col items-start justify-center gap-4 px-6">
      <h1 className="text-[28px] leading-9 font-semibold">Something went wrong</h1>
      <button onClick={reset} className="rounded-control bg-accent px-4 py-2 text-on-accent">
        Try again
      </button>
    </main>
  );
}
