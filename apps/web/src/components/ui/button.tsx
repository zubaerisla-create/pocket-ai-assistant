import type { ButtonHTMLAttributes } from "react";

const STYLES = {
  primary: "rounded-control bg-accent font-medium text-on-accent",
  quiet: "rounded-control border border-border bg-surface font-medium",
  danger: "rounded-control border border-danger font-medium text-danger",
  menu: "w-full rounded-menu text-left text-sm hover:bg-hover",
};

type Props = ButtonHTMLAttributes<HTMLButtonElement> & { look?: keyof typeof STYLES };

export function Button({ look = "primary", type = "button", ...button }: Props) {
  return (
    <button
      {...button}
      type={type}
      className={`px-4 py-2 disabled:cursor-not-allowed disabled:opacity-45 ${STYLES[look]}`}
    />
  );
}
