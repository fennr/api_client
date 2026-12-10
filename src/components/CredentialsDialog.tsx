import { useEffect, useRef, useState, type FormEvent, type FC } from 'react';
import type { CredentialStatus, SaveCredentialsResult } from '../types/credentials';

interface CredentialsDialogProps {
  source: string;
  status: CredentialStatus | null;
  onSave: (username: string, password: string, remember: boolean) => Promise<SaveCredentialsResult>;
  onClear: () => Promise<void>;
  onClose: () => void;
}

/**
 * Ввод учётных данных источника. Пароль передаётся в Rust и обратно
 * не читается; постоянное хранение выполняет системный keychain.
 */
export const CredentialsDialog: FC<CredentialsDialogProps> = ({
  source,
  status,
  onSave,
  onClear,
  onClose,
}) => {
  const [username, setUsername] = useState('');
  const [password, setPassword] = useState('');
  const [remember, setRemember] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const usernameRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    usernameRef.current?.focus();
  }, []);

  useEffect(() => {
    // Esc в диалоге не должен одновременно сворачивать развёрнутый Response.
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key !== 'Escape') return;

      event.stopImmediatePropagation();
      if (!busy) onClose();
    };

    window.addEventListener('keydown', handleKeyDown, true);
    return () => window.removeEventListener('keydown', handleKeyDown, true);
  }, [busy, onClose]);

  const handleSubmit = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    const trimmedUsername = username.trim();

    if (!trimmedUsername || !password) {
      setError('Enter username and password.');
      return;
    }

    setBusy(true);
    setError(null);
    setNotice(null);

    try {
      const result = await onSave(trimmedUsername, password, remember);
      setPassword('');

      if (result.warning) {
        setNotice(result.warning);
      } else {
        onClose();
      }
    } catch (submitError) {
      setError(errorText(submitError));
    } finally {
      setBusy(false);
    }
  };

  const handleClear = async () => {
    setBusy(true);
    setError(null);
    setNotice(null);

    try {
      await onClear();
      onClose();
    } catch (clearError) {
      setError(errorText(clearError));
    } finally {
      setBusy(false);
    }
  };

  const keyringUnavailable = status !== null && !status.keyring_available;

  return (
    <div
      className="dialog-backdrop"
      onPointerDown={(event) => {
        if (event.target === event.currentTarget && !busy) onClose();
      }}
    >
      <form
        className="dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby="credentials-title"
        onSubmit={handleSubmit}
      >
        <header className="dialog-header">
          <h2 className="dialog-title" id="credentials-title">
            {source} credentials
          </h2>
          <button type="button" className="ghost-button" onClick={onClose} disabled={busy}>
            Close
          </button>
        </header>

        <div className="dialog-body">
          <p className="dialog-status">{describeStatus(status)}</p>
          {status?.warning && <p className="dialog-warning">{status.warning}</p>}
          {notice && <p className="dialog-warning">{notice}</p>}
          {error && (
            <p className="dialog-error" role="alert">
              {error}
            </p>
          )}

          <label className="field">
            <span className="field-label">Username</span>
            <input
              ref={usernameRef}
              type="text"
              value={username}
              onChange={(event) => setUsername(event.target.value)}
              autoComplete="off"
              spellCheck={false}
              disabled={busy}
            />
          </label>

          <label className="field">
            <span className="field-label">Password</span>
            <input
              type="password"
              value={password}
              onChange={(event) => setPassword(event.target.value)}
              autoComplete="off"
              disabled={busy}
            />
          </label>

          <label className="checkbox-row">
            <input
              type="checkbox"
              checked={remember}
              onChange={(event) => setRemember(event.target.checked)}
              disabled={busy}
            />
            Remember on this computer
          </label>

          {keyringUnavailable && (
            <p className="dialog-hint">
              System keychain is unavailable. Credentials will be kept for this session only.
            </p>
          )}
        </div>

        <footer className="dialog-actions">
          {status?.available && (
            <button
              type="button"
              className="ghost-button danger-text"
              onClick={handleClear}
              disabled={busy}
            >
              Clear saved
            </button>
          )}
          <span className="dialog-actions-spacer" />
          <button type="button" className="ghost-button" onClick={onClose} disabled={busy}>
            Cancel
          </button>
          <button type="submit" className="primary-button" disabled={busy}>
            {busy ? 'Saving…' : 'Save'}
          </button>
        </footer>
      </form>
    </div>
  );
};

/** Человеческая формулировка текущего состояния учётных данных. */
function describeStatus(status: CredentialStatus | null): string {
  if (status === null) return 'Checking saved credentials…';
  if (!status.available) return 'No credentials saved.';

  switch (status.origin) {
    case 'keyring':
      return 'Saved in the system keychain.';
    case 'session':
      return 'Stored for this session only.';
    case 'config':
      return 'Using credentials from config.yaml. Saving here overrides them.';
    default:
      return 'Credentials are set.';
  }
}

/** Приводит ошибку invoke к тексту. */
function errorText(error: unknown): string {
  if (error instanceof Error) return error.message;
  return String(error);
}
