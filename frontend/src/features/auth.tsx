import { useState, type FormEvent } from "react";
import { Radar, LockKeyhole, ArrowRight, Server } from "lucide-react";
import { mutate } from "../services/api";
import { Button } from "../components/ui/button";
import { Notice } from "../components/common";
export function AuthPage({
  setup,
  onSuccess,
}: {
  setup: boolean;
  onSuccess: () => void;
}) {
  const [error, setError] = useState(""),
    [busy, setBusy] = useState(false);
  async function submit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    const form = new FormData(e.currentTarget);
    setBusy(true);
    setError("");
    try {
      await mutate(setup ? "/auth/setup" : "/auth/login", {
        username: form.get("username"),
        password: form.get("password"),
        ...(setup
          ? { setup_token: String(form.get("token") ?? "").trim() }
          : {}),
      });
      onSuccess();
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBusy(false);
    }
  }
  return (
    <div className="auth-layout">
      <section className="auth-story">
        <div className="brand">
          <Radar size={30} />
          Linux<span>Pilot</span>
        </div>
        <div>
          <div className="eyebrow">YOUR SERVER. YOUR CONTROL.</div>
          <h1>
            A clear view.
            <br />A steady hand.
          </h1>
          <p>
            Understand your Linux server, manage everyday operations, and keep
            access under your control.
          </p>
          <div className="auth-points">
            <span>
              <Server size={18} />
              Runs on your own machine
            </span>
            <span>
              <LockKeyhole size={18} />
              Independent privilege controls
            </span>
          </div>
        </div>
        <small>Native Linux administration · No cloud services</small>
      </section>
      <section className="auth-form">
        <div className="auth-card">
          <span className="badge good">LINUXPILOT / LOCAL ACCESS</span>
          <h2>{setup ? "Prepare your cockpit" : "Welcome back"}</h2>
          <p className="muted">
            {setup
              ? "Create the first application administrator. Linux system accounts stay separate."
              : "Sign in to your server administration workspace."}
          </p>
          {error && <Notice kind="error">{error}</Notice>}
          <form onSubmit={submit}>
            {setup && (
              <label>
                Initial setup token
                <input
                  aria-label="Initial setup token"
                  name="token"
                  type="password"
                  required
                  autoComplete="off"
                />
                <small>
                  Installed package: /var/lib/linuxpilot/setup-token. Source
                  run: data_dir/setup-token (default: var/setup-token). Copy
                  only the token from the running installation; this is not your
                  Linux password. The token is removed after setup.
                </small>
              </label>
            )}
            <label>
              Username
              <input
                name="username"
                required
                maxLength={32}
                pattern="[a-z][a-z0-9_\-]{0,31}"
                autoComplete="username"
                autoFocus={!setup}
              />
            </label>
            <label>
              Password
              <input
                aria-label="Password"
                name="password"
                type="password"
                required
                minLength={setup ? 12 : 1}
                maxLength={256}
                autoComplete={setup ? "new-password" : "current-password"}
              />
              {setup && (
                <small>At least 12 bytes. Use a unique passphrase.</small>
              )}
            </label>
            <Button disabled={busy} type="submit">
              {busy
                ? "Connecting…"
                : setup
                  ? "Create administrator"
                  : "Sign in"}
              <ArrowRight size={16} />
            </Button>
          </form>
          <p className="auth-foot">
            <LockKeyhole size={14} />
            Protected sessions. Everything stays on this server.
          </p>
        </div>
      </section>
    </div>
  );
}
