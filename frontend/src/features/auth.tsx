import { useState, type FormEvent } from "react";
import { Radar } from "lucide-react";
import { mutate } from "../services/api";
import { Button } from "../components/ui/button";
import { Notice } from "../components/common";
import { prefersAdministrative, rememberAdministrative } from "../app/access";
export function AuthPage({
  helperAvailable = true,
  onSuccess,
}: {
  helperAvailable?: boolean;
  onSuccess: () => void;
}) {
  const [error, setError] = useState(""),
    [busy, setBusy] = useState(false);
  async function submit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    const form = new FormData(e.currentTarget);
    const administrative = form.get("administrative") === "on";
    setBusy(true);
    setError("");
    try {
      await mutate("/auth/login", {
        username: String(form.get("username") ?? "").trim(),
        password: form.get("password"),
        administrative,
      });
      rememberAdministrative(administrative);
      onSuccess();
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBusy(false);
    }
  }
  return (
    <div className="auth-layout">
      <div className="auth-card">
        <div className="brand">
          <Radar size={20} />
          LinuxPilot
        </div>
        <h1>Sign in</h1>
        <p className="muted">
          Use a Linux account on this server, as you would over SSH.
        </p>
        {!helperAvailable && (
          <Notice kind="error">
            Sign-in is unavailable: the LinuxPilot helper service is not
            running. Start it on the server with{" "}
            <code>sudo systemctl start linuxpilot-helper</code>.
          </Notice>
        )}
        {error && <Notice kind="error">{error}</Notice>}
        <form onSubmit={submit}>
          <label>
            User name
            <input
              name="username"
              required
              maxLength={32}
              pattern="[a-z][a-z0-9_\-]{0,31}"
              autoComplete="username"
              autoCapitalize="none"
              spellCheck={false}
              autoFocus
            />
          </label>
          <label>
            Password
            <input
              aria-label="Password"
              name="password"
              type="password"
              required
              maxLength={256}
              autoComplete="current-password"
            />
          </label>
          <label className="checkbox">
            <input
              type="checkbox"
              name="administrative"
              defaultChecked={prefersAdministrative()}
            />
            Use administrative access if this account is in the sudo group
          </label>
          <Button disabled={busy} type="submit">
            {busy ? "Signing in…" : "Sign in"}
          </Button>
        </form>
        <p className="auth-foot">
          Passwords are checked by PAM on this server. root cannot sign in.
        </p>
      </div>
    </div>
  );
}
