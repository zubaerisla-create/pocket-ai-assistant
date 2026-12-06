"use client";

import type { Activity, SourceRef, Step } from "@assistant/api-client";
import { useId, useState } from "react";
import { CheckIcon, ChevronDownIcon } from "@/components/ui/icons";

/** What the assistant is doing, live. Closed, it shows one line; open, every step. */
export function ActivityPanel({ activity, running }: { activity: Activity; running: boolean }) {
  const [open, setOpen] = useState(false);
  const listId = useId();
  const steps = activity.steps;
  if (steps.length === 0) return null;
  const current = [...steps].reverse().find((step) => step.state === "running");
  // Closed, only what matters: what it is doing now, or where the answer came from.
  const searched = activity.sources.some((source) => source.url);
  const summary = current ? `${current.title}…` : running ? "Working…" : searched ? "Searched the web" : "Details";

  return (
    <div className="mb-3">
      <button
        type="button"
        aria-expanded={open}
        aria-controls={listId}
        onClick={() => setOpen(!open)}
        className="-ml-1 inline-flex max-w-full items-center gap-2 rounded-control px-1 py-0.5 text-sm text-muted hover:text-text"
      >
        {current ? <Spinner /> : <StateIcon state="done" />}
        <span className={`truncate ${current ? "motion-safe:animate-pulse" : ""}`}>{summary}</span>
        <ChevronDownIcon className={`size-4 shrink-0 transition-transform ${open ? "rotate-180" : ""}`} />
      </button>
      {open && (
        <ol id={listId} className="mt-2 ml-1 flex flex-col border-l border-border pl-4">
          {steps.map((step) => (
            <StepRow key={step.id} step={step} />
          ))}
        </ol>
      )}
    </div>
  );
}

function StepRow({ step }: { step: Step }) {
  const items = step.items ?? [];
  return (
    <li className="relative pb-3 text-sm last:pb-0">
      <span className="absolute top-0.5 -left-[25px] flex size-[18px] items-center justify-center rounded-full bg-bg">
        {step.state === "running" ? <Spinner /> : <StateIcon state={step.state} />}
      </span>
      <p className={step.state === "skipped" ? "text-muted" : "font-medium"}>{step.title}</p>
      {step.detail && <p className="text-muted break-words">{step.detail}</p>}
      {items.length > 0 && (
        <ul className="mt-1 flex max-h-48 flex-col gap-0.5 overflow-y-auto text-xs text-muted">
          {items.map((item, index) => (
            <li key={index} className="break-words">
              {item}
            </li>
          ))}
        </ul>
      )}
    </li>
  );
}

function Spinner() {
  return (
    <span
      aria-hidden="true"
      className="inline-block size-3.5 shrink-0 rounded-full border-2 border-border border-t-text motion-safe:animate-spin"
    />
  );
}

function StateIcon({ state }: { state: Step["state"] }) {
  if (state === "warning") {
    return (
      <span aria-label="Needs a look" className="inline-flex size-3.5 shrink-0 items-center justify-center text-xs font-bold text-danger">
        !
      </span>
    );
  }
  if (state === "skipped") {
    return <span aria-label="Skipped" className="inline-block h-0.5 w-2.5 shrink-0 rounded bg-muted" />;
  }
  return <CheckIcon className="size-3.5 shrink-0" />;
}

/** The numbered sources under an answer, closed until asked for. */
export function SourceList({ sources }: { sources: SourceRef[] }) {
  const [open, setOpen] = useState(false);
  const listId = useId();
  if (sources.length === 0) return null;
  return (
    <div className="pt-2">
      <button
        type="button"
        aria-expanded={open}
        aria-controls={listId}
        onClick={() => setOpen(!open)}
        className="-ml-1 inline-flex items-center gap-1 rounded-control px-1 py-0.5 text-sm text-muted hover:text-text"
      >
        {sources.length === 1 ? "1 source" : `${sources.length} sources`}
        <ChevronDownIcon className={`size-4 shrink-0 transition-transform ${open ? "rotate-180" : ""}`} />
      </button>
      {open && (
        <ol id={listId} className="mt-1.5 flex flex-wrap gap-1.5">
          {sources.map((source) => {
            const label = (
              <>
                <span className="font-medium text-text">{source.n}</span>
                <span className="truncate">{source.url ? source.site : source.title}</span>
                {source.published && <span className="shrink-0">· {source.published}</span>}
              </>
            );
            const chip =
              "inline-flex max-w-[260px] items-center gap-1.5 rounded-full border border-border px-2.5 py-1 text-xs text-muted";
            return (
              <li key={source.n} title={source.title}>
                {source.url ? (
                  <a href={source.url} target="_blank" rel="noopener noreferrer nofollow" className={`${chip} hover:bg-hover`}>
                    {label}
                  </a>
                ) : (
                  <span className={chip}>{label}</span>
                )}
              </li>
            );
          })}
  </ol>
      )}
    </div>
  );
}

/** Turns "[2]" into a link to source 2. Code is left alone. */
export function linkCitations(text: string, sources: SourceRef[]): string {
  if (sources.length === 0) return text;
  const urls = new Map(sources.filter((s) => s.url).map((s) => [s.n, s.url as string]));
  return text
    .split(/(```[\s\S]*?```|`[^`\n]*`)/)
    .map((part, index) =>
      index % 2 === 1
        ? part
        : part.replace(/\[(\d{1,2})\](?![(:])/g, (whole, n: string) => {
            const url = urls.get(Number(n));
            return url ? `[\\[${n}\\]](<${url}>)` : whole;
          }),
    )
    .join("");
}
