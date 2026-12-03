import { VerifyEmailForm } from "@/features/auth/link-forms";

export default function Page() {
  return (
    <>
      <h1 className="text-[28px] leading-9 font-semibold">Confirm email</h1>
      <VerifyEmailForm />
    </>
  );
}
