import type { ButtonHTMLAttributes } from "react";

const STYLES = {
  primary: "bg-accent text-on-accent",
  quiet: "border border-border bg-surface",
  danger: "border border-danger text-danger",
};

type Props = ButtonHTMLAttributes<HTMLButtonElement> & { look?: keyof typeof STYLES };

export function Button({ look = "primary", type = "button", ...button }: Props) {
  return (
    <button
      {...button}
      type={type}
      className={`rounded-control px-4 py-2 font-medium disabled:cursor-not-allowed disabled:opacity-45 ${STYLES[look]}`}
    />
  );
}
