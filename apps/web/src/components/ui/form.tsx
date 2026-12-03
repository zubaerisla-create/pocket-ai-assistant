import type { FormEventHandler, ReactNode } from "react";

type Props = {
  onSubmit: FormEventHandler<HTMLFormElement>;
  message?: string;
  children: ReactNode;
};

export function Form({ onSubmit, message, children }: Props) {
  return (
    // POST keeps passwords out of the address bar if scripts have not loaded.
    <form method="post" onSubmit={onSubmit} noValidate className="flex flex-col gap-4">
      {message && (
        <p role="alert" className="text-danger">
          {message}
        </p>
      )}
      {children}
    </form>
  );
}
