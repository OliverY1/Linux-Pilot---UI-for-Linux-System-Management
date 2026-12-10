import { useState, type FormEvent } from "react";
import { Radar, LockKeyhole, ArrowRight, Server } from "lucide-react";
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
              Your Linux account, your sudo rights
            </span>
          </div>
        </div>
        <small>Native Linux administration · No cloud services</small>
      </section>
      <section className="auth-form">
        <div className="auth-card">
          <span className="badge good">LINUXPILOT / LOCAL ACCESS</span>
          <h2>Sign in</h2>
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
              <ArrowRight size={16} />
            </Button>
          </form>
          <p className="auth-foot">
            <LockKeyhole size={14} />
            Checked by PAM on this server. Root cannot sign in.
          </p>
        </div>
      </section>
    </div>
  );
}
