import Link from "next/link";
import { BackIcon } from "@/components/ui/icons";

/** Back to the log-in page, from every page around it. */
export function BackLink({ href = "/login", label = "Back to log in" }: { href?: string; label?: string }) {
  return (
    <Link
      href={href}
      className="-ml-2 inline-flex w-fit items-center gap-1 rounded-control px-2 py-1 text-sm text-muted hover:bg-hover hover:text-text"
    >
      <BackIcon className="size-4" />
      {label}
    </Link>
  );
}
