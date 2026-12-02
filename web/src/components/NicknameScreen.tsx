import { ArrowRight, Sparkles } from "lucide-react";
import { type FormEvent, useState } from "react";

import { Avatar } from "./Avatar";
import { validateNickname } from "../lib/validation";

type NicknameScreenProps = {
  onSubmit: (nickname: string) => void;
};

export function NicknameScreen({ onSubmit }: NicknameScreenProps) {
  const [nickname, setNickname] = useState("");
  const [submitted, setSubmitted] = useState(false);
  const error = nickname ? validateNickname(nickname) : null;
  const showError = Boolean(error && (submitted || nickname.length > 0));

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setSubmitted(true);
    if (validateNickname(nickname)) return;
    onSubmit(nickname.trim());
  }

  return (
    <main className="welcome-screen">
      <div className="welcome-orbit welcome-orbit-one" />
      <div className="welcome-orbit welcome-orbit-two" />
      <section aria-labelledby="welcome-title" className="welcome-card">
        <div className="welcome-mark" aria-hidden="true">
          <Sparkles size={22} />
        </div>
        <p className="eyebrow">A quieter place to connect</p>
        <h1 id="welcome-title">Make room for good conversation.</h1>
        <p className="welcome-copy">
          Choose a name and step into your team’s shared space.
        </p>
        <div className="identity-preview">
          <Avatar nickname={nickname.trim() || "You"} size="lg" />
          <div>
            <span className="preview-label">Your chat identity</span>
            <strong>{nickname.trim() || "Your name"}</strong>
          </div>
          <span className="presence-dot" aria-label="Online" />
        </div>
        <form className="nickname-form" onSubmit={submit} noValidate>
          <label htmlFor="nickname">Display name</label>
          <input
            autoComplete="nickname"
            autoFocus
            aria-describedby={showError ? "nickname-error" : "nickname-hint"}
            aria-invalid={showError}
            id="nickname"
            maxLength={24}
            onChange={(event) => {
              setNickname(event.target.value);
              setSubmitted(false);
            }}
            placeholder="e.g. Alex Morgan"
            value={nickname}
          />
          {showError ? (
            <p className="field-error" id="nickname-error" role="alert">
              {error}
            </p>
          ) : (
            <p className="field-hint" id="nickname-hint">
              2–24 characters · letters, numbers, _ or -
            </p>
          )}
          <button className="button button-primary welcome-submit" type="submit">
            Enter RustChat <ArrowRight aria-hidden="true" size={17} />
          </button>
        </form>
        <p className="privacy-note">
          No account needed. Your name is only for this session.
        </p>
      </section>
    </main>
  );
}
