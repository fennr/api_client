import { useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { type RequestParams } from '../types/types';
import { ApiService } from '../services/apiService';

export const useApi = () => {
  const [requestInProgress, setRequestInProgress] = useState(false);

  const makeRequest = async ({
    source,
    selectedApi,
    companyId,
    requestBody,
  }: RequestParams): Promise<string> => {
    setRequestInProgress(true);
    try {
      // Пустое тело означает запрос без тела: Rust-транспорт не добавляет JSON.
      const bodyJson: unknown = requestBody.trim() ? JSON.parse(requestBody) : null;
      const updatedApi = { ...selectedApi };

      if (ApiService.isCredinformSource(source.name)) {
        if (ApiService.needsCompanyId(source, selectedApi)) {
          const base = isPlainObject(bodyJson) ? bodyJson : {};
          updatedApi.body = {
            ...base,
            companyId,
            language: 'Russian',
          };
        } else {
          updatedApi.body = bodyJson;
        }

        return await invoke<string>('make_credinform_request', {
          source: source.name,
          api: updatedApi,
        });
      }

      updatedApi.body = bodyJson;
      return await invoke<string>('make_request', {
        source: source.name,
        api: updatedApi,
      });
    } finally {
      setRequestInProgress(false);
    }
  };

  return { makeRequest, requestInProgress };
};

/** Проверяет, что значение — обычный объект, который можно расширить полями. */
function isPlainObject(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}
