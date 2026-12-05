import { BackLink } from "@/features/auth/back-link";
import { RegisterForm } from "@/features/auth/register-form";

export default function Page() {
  return (
    <>
      <BackLink />
      <h1 className="text-[28px] leading-9 font-semibold">Create account</h1>
      <RegisterForm />
    </>
  );
}
