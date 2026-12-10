import { useCallback, useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import type { CredentialStatus, SaveCredentialsResult } from '../types/credentials';

/**
 * Статус и операции с учётными данными источника.
 *
 * Пароль не запрашивается обратно: команда отдаёт только состояние.
 */
export const useCredentials = (source: string | null) => {
  const [status, setStatus] = useState<CredentialStatus | null>(null);
  const [loading, setLoading] = useState(false);

  const refresh = useCallback(async () => {
    if (!source) {
      setStatus(null);
      setLoading(false);
      return;
    }

    setLoading(true);
    try {
      setStatus(await invoke<CredentialStatus>('get_credential_status', { source }));
    } catch {
      setStatus(null);
    } finally {
      setLoading(false);
    }
  }, [source]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const save = useCallback(
    async (username: string, password: string, remember: boolean) => {
      if (!source) throw new Error('No source selected');

      const result = await invoke<SaveCredentialsResult>('save_credentials', {
        source,
        username,
        password,
        remember,
      });
      await refresh();
      return result;
    },
    [source, refresh],
  );

  const clear = useCallback(async () => {
    if (!source) return;

    await invoke('clear_credentials', { source });
    await refresh();
  }, [source, refresh]);

  return { status, loading, refresh, save, clear };
};
