export type CredentialOrigin = 'keyring' | 'session' | 'config';

export interface CredentialStatus {
  available: boolean;
  origin: CredentialOrigin | null;
  keyring_available: boolean;
  warning: string | null;
}

export interface SaveCredentialsResult {
  persistent: boolean;
  warning: string | null;
}
