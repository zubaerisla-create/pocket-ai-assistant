import { BackLink } from "@/features/auth/back-link";
import { ForgotPasswordForm } from "@/features/auth/link-forms";

export default function Page() {
  return (
    <>
      <BackLink />
      <h1 className="text-[28px] leading-9 font-semibold">Forgot password</h1>
      <ForgotPasswordForm />
    </>
  );
}
