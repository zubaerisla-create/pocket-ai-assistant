"use client";

import { memo } from "react";
import ReactMarkdown, { type Components } from "react-markdown";
import remarkGfm from "remark-gfm";

const COMPONENTS: Components = {
  a: ({ href, children }) => {
    // A source number such as [2], from linkCitations.
    const citation = typeof children === "string" && /^\[\d+\]$/.test(children);
    return (
      <a
        href={href}
        target="_blank"
        rel="noopener noreferrer nofollow"
        className={
          citation
            ? "mx-0.5 inline-flex h-[18px] min-w-[18px] items-center justify-center rounded-full bg-bubble px-1 align-[2px] text-[11px] font-medium text-muted no-underline hover:bg-hover hover:text-text"
            : "text-accent underline"
        }
      >
        {citation ? children.slice(1, -1) : children}
      </a>
    );
  },
  // A remote picture could send private text to a stranger's server.
  img: ({ alt }) => <span className="text-muted">[picture: {alt || "no description"}]</span>,
  table: ({ children }) => (
    <div className="overflow-x-auto">
      <table>{children}</table>
    </div>
  ),
};

/** AI text is not trusted. Raw HTML is never shown, only Markdown. */
export const Markdown = memo(function Markdown({ text }: { text: string }) {
  return (
    <div className="markdown">
      <ReactMarkdown remarkPlugins={[remarkGfm]} components={COMPONENTS}>
        {text}
      </ReactMarkdown>
    </div>
  );
});
