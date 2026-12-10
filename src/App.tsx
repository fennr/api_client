import {
  useEffect,
  useMemo,
  useRef,
  useState,
  type ChangeEvent,
  type PointerEvent as ReactPointerEvent,
  type KeyboardEvent as ReactKeyboardEvent,
} from 'react';
import { invoke } from '@tauri-apps/api/core';
import { type ApiConfig, type Config, type Source } from './types/config';
import { CredentialsDialog } from './components/CredentialsDialog';
import { RequestBodyEditor } from './components/RequestBodyEditor';
import { ResponseViewer } from './components/ResponseViewer';
import { useApi } from './hooks/useApi';
import { useCredentials } from './hooks/useCredentials';
import { ApiService } from './services/apiService';
import type { CredentialStatus } from './types/credentials';
import { DEFAULT_COMPANY_ID } from './constants/api';
import { bodyToText, inspectJson } from './utils/json';
import 'jsoneditor/dist/jsoneditor.css';
import './App.css';

const SELECTION_STORAGE_KEY = 'api_client:last-selection';
const SPLIT_MIN = 0.2;
const SPLIT_MAX = 0.78;
const SPLIT_STEP = 0.05;

interface StoredSelection {
  source: string | null;
  api: string | null;
  companyId: string | null;
}

function App() {
  const [sources, setSources] = useState<Source[]>([]);
  const [selectedSource, setSelectedSource] = useState<Source | null>(null);
  const [selectedApi, setSelectedApi] = useState<ApiConfig | null>(null);
  const [companyId, setCompanyId] = useState(DEFAULT_COMPANY_ID);
  const [requestBody, setRequestBody] = useState('');
  const [bodyOpen, setBodyOpen] = useState(false);
  const [response, setResponse] = useState<string | null>(null);
  const [responseError, setResponseError] = useState<string | null>(null);
  const [durationMs, setDurationMs] = useState<number | null>(null);
  const [configError, setConfigError] = useState<string | null>(null);
  const [configLoaded, setConfigLoaded] = useState(false);
  const [splitRatio, setSplitRatio] = useState(0.42);

  const [credentialsOpen, setCredentialsOpen] = useState(false);
  const bodyPreferenceRef = useRef(true);

  const workspaceRef = useRef<HTMLDivElement>(null);
  const draggingRef = useRef(false);

  const { makeRequest, requestInProgress } = useApi();
  const credentialSource =
    selectedSource && ApiService.isCredinformSource(selectedSource.name) ? selectedSource.name : null;
  const {
    status: credentialStatus,
    loading: credentialsLoading,
    save: saveCredentials,
    clear: clearCredentials,
  } = useCredentials(credentialSource);

  useEffect(() => {
    setCredentialsOpen(false);
  }, [credentialSource]);

  const inspection = useMemo(() => inspectJson(requestBody), [requestBody]);
  const needsCompanyId = Boolean(
    selectedSource && selectedApi && ApiService.needsCompanyId(selectedSource, selectedApi),
  );

  useEffect(() => {
    let cancelled = false;

    invoke<Config>('read_config')
      .then((config) => {
        if (cancelled) return;

        setSources(config.sources);
        setConfigLoaded(true);

        const stored = readStoredSelection();
        if (stored.companyId) setCompanyId(stored.companyId);

        const source = stored.source
          ? config.sources.find((item) => item.name === stored.source)
          : undefined;
        if (!source) return;

        setSelectedSource(source);
        const api = stored.api
          ? source.endpoints.find((item) => item.name === stored.api)
          : undefined;
        if (!api) return;

        setSelectedApi(api);
        const text = bodyToText(api.body);
        setRequestBody(text);
        setBodyOpen(text.trim().length > 0);
      })
      .catch((error: unknown) => {
        if (cancelled) return;
        // Не помечаем конфигурацию загруженной: иначе пустой выбор перезапишет
        // сохранённые Source/API до следующего успешного запуска.
        setConfigError(errorText(error));
      });

    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    if (!configLoaded) return;
    try {
      window.localStorage.setItem(
        SELECTION_STORAGE_KEY,
        JSON.stringify({
          source: selectedSource?.name ?? null,
          api: selectedApi?.name ?? null,
          companyId,
        } satisfies StoredSelection),
      );
    } catch {
      // Приватный режим или запрет хранилища не должны ломать работу.
    }
  }, [configLoaded, selectedSource, selectedApi, companyId]);

  const resetResult = () => {
    setResponse(null);
    setResponseError(null);
    setDurationMs(null);
  };

  const selectSource = (name: string) => {
    const source = sources.find((item) => item.name === name) ?? null;
    setSelectedSource(source);
    setSelectedApi(null);
    setRequestBody('');
    setBodyOpen(false);
    resetResult();
  };

  const selectApi = (api: ApiConfig) => {
    setSelectedApi(api);
    const text = bodyToText(api.body);
    setRequestBody(text);
    // Смена API не должна разворачивать тело, если пользователь его свернул.
    setBodyOpen(text.trim().length > 0 && bodyPreferenceRef.current);
    resetResult();
  };

  const toggleBody = () => {
    const next = !bodyOpen;
    bodyPreferenceRef.current = next;
    setBodyOpen(next);
  };

  const handleSourceChange = (event: ChangeEvent<HTMLSelectElement>) => {
    selectSource(event.target.value);
  };

  const handleApiChange = (event: ChangeEvent<HTMLSelectElement>) => {
    if (!selectedSource) return;

    const api = selectedSource.endpoints.find((item) => item.name === event.target.value);
    if (api) {
      selectApi(api);
      return;
    }

    setSelectedApi(null);
    setRequestBody('');
    setBodyOpen(false);
    resetResult();
  };

  const canSend =
    Boolean(selectedSource && selectedApi) &&
    inspection.kind !== 'invalid' &&
    (!needsCompanyId || companyId.trim().length > 0) &&
    !requestInProgress;

  const handleRequest = async () => {
    if (!canSend || !selectedSource || !selectedApi) return;

    if (credentialSource && credentialStatus && !credentialStatus.available) {
      setCredentialsOpen(true);
      return;
    }

    resetResult();
    const startedAt = performance.now();

    try {
      const text = await makeRequest({
        source: selectedSource,
        selectedApi,
        companyId,
        requestBody,
      });
      setResponse(text);
    } catch (error) {
      setResponseError(errorText(error));
    } finally {
      setDurationMs(performance.now() - startedAt);
    }
  };

  const sendRef = useRef(handleRequest);
  sendRef.current = handleRequest;
  const credentialsOpenRef = useRef(credentialsOpen);
  credentialsOpenRef.current = credentialsOpen;

  useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      if (credentialsOpenRef.current) return;
      if (event.key !== 'Enter' || !(event.metaKey || event.ctrlKey)) return;

      event.preventDefault();
      void sendRef.current();
    };

    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, []);

  const applySplitRatio = (ratio: number) => {
    setSplitRatio(Math.min(SPLIT_MAX, Math.max(SPLIT_MIN, ratio)));
  };

  const handleSplitterPointerDown = (event: ReactPointerEvent<HTMLDivElement>) => {
    event.preventDefault();
    draggingRef.current = true;
    event.currentTarget.setPointerCapture(event.pointerId);
    document.body.classList.add('is-resizing');
  };

  const handleSplitterPointerMove = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (!draggingRef.current) return;

    const rect = workspaceRef.current?.getBoundingClientRect();
    if (!rect || rect.height === 0) return;

    applySplitRatio((event.clientY - rect.top) / rect.height);
  };

  const endSplitDrag = (event: ReactPointerEvent<HTMLDivElement>) => {
    draggingRef.current = false;
    if (event.currentTarget.hasPointerCapture(event.pointerId)) {
      event.currentTarget.releasePointerCapture(event.pointerId);
    }
    document.body.classList.remove('is-resizing');
  };

  const handleSplitterKeyDown = (event: ReactKeyboardEvent<HTMLDivElement>) => {
    if (event.key === 'ArrowUp') {
      event.preventDefault();
      applySplitRatio(splitRatio - SPLIT_STEP);
    } else if (event.key === 'ArrowDown') {
      event.preventDefault();
      applySplitRatio(splitRatio + SPLIT_STEP);
    }
  };

  const credentialsMissing = Boolean(
    credentialSource && credentialStatus && !credentialStatus.available,
  );
  const credentialTone =
    credentialStatus === null
      ? 'is-loading'
      : !credentialStatus.available
        ? 'is-missing'
        : credentialStatus.origin === 'session'
          ? 'is-session'
          : 'is-ready';
  const credentialLabel = credentialsLoading
    ? 'Credentials…'
    : credentialStatus !== null && !credentialStatus.available
      ? 'Set credentials'
      : credentialStatus?.origin === 'session'
        ? 'Session only'
        : 'Credentials';

  const sendHint = describeSendHint({
    hasSource: Boolean(selectedSource),
    hasApi: Boolean(selectedApi),
    invalidJson: inspection.kind === 'invalid',
    missingCompanyId: needsCompanyId && companyId.trim().length === 0,
    credentialsMissing,
    pending: requestInProgress,
  });

  return (
    <main className="app">
      <h1 className="sr-only">API Client</h1>

      <header className="toolbar">
        <div className="toolbar-fields">
          <label className="field">
            <span className="field-label">Source</span>
            <select value={selectedSource?.name ?? ''} onChange={handleSourceChange}>
              <option value="">Choose source…</option>
              {sources.map((source) => (
                <option key={source.name} value={source.name}>
                  {source.name}
                </option>
              ))}
            </select>
          </label>

          <label className="field">
            <span className="field-label">API</span>
            <select
              value={selectedApi?.name ?? ''}
              onChange={handleApiChange}
              disabled={!selectedSource}
            >
              <option value="">{selectedSource ? 'Choose API…' : 'Choose a source first'}</option>
              {selectedSource?.endpoints.map((api) => (
                <option key={api.name} value={api.name}>
                  {api.name}
                </option>
              ))}
            </select>
          </label>

          {needsCompanyId && (
            <label className="field">
              <span className="field-label">Company ID</span>
              <input
                type="text"
                value={companyId}
                onChange={(event) => setCompanyId(event.target.value)}
                placeholder="Company ID"
                spellCheck={false}
                autoComplete="off"
              />
            </label>
          )}
        </div>

        <div className="toolbar-actions">
          {credentialSource && (
            <button
              type="button"
              className={`credentials-chip ${credentialTone}`}
              onClick={() => setCredentialsOpen(true)}
              title={describeCredentials(credentialStatus)}
            >
              <span className="chip-dot" aria-hidden="true" />
              {credentialLabel}
            </button>
          )}

          <button
            type="button"
            className="send-button"
            onClick={handleRequest}
            disabled={!canSend}
            title={sendHint}
          >
            {requestInProgress ? 'Sending…' : 'Send request'}
          </button>
        </div>
      </header>

      {configError && (
        <div className="banner" role="alert">
          <strong>Could not load config.yaml.</strong>
          <span className="banner-detail">{configError}</span>
        </div>
      )}

      <div className="workspace" ref={workspaceRef}>
        <RequestBodyEditor
          value={requestBody}
          onChange={setRequestBody}
          open={bodyOpen}
          onToggle={toggleBody}
          disabled={!selectedApi}
          style={bodyOpen ? { flexBasis: `${splitRatio * 100}%` } : undefined}
        />

        {bodyOpen && (
          <div
            className="splitter"
            role="separator"
            aria-orientation="horizontal"
            aria-label="Resize request and response panels"
            aria-valuemin={Math.round(SPLIT_MIN * 100)}
            aria-valuemax={Math.round(SPLIT_MAX * 100)}
            aria-valuenow={Math.round(splitRatio * 100)}
            tabIndex={0}
            onPointerDown={handleSplitterPointerDown}
            onPointerMove={handleSplitterPointerMove}
            onPointerUp={endSplitDrag}
            onPointerCancel={endSplitDrag}
            onKeyDown={handleSplitterKeyDown}
          >
            <span className="splitter-grip" aria-hidden="true" />
          </div>
        )}

        <ResponseViewer
          response={response}
          error={responseError}
          durationMs={durationMs}
          pending={requestInProgress}
        />
      </div>

      {credentialsOpen && credentialSource && (
        <CredentialsDialog
          source={credentialSource}
          status={credentialStatus}
          onSave={saveCredentials}
          onClear={clearCredentials}
          onClose={() => setCredentialsOpen(false)}
        />
      )}
    </main>
  );
}

/** Подсказка, которая объясняет, почему Send недоступен. */
function describeSendHint(state: {
  hasSource: boolean;
  hasApi: boolean;
  invalidJson: boolean;
  missingCompanyId: boolean;
  credentialsMissing: boolean;
  pending: boolean;
}): string {
  if (state.pending) return 'A request is already in progress';
  if (!state.hasSource) return 'Choose a source first';
  if (!state.hasApi) return 'Choose an API first';
  if (state.missingCompanyId) return 'Enter a company ID';
  if (state.credentialsMissing) return 'Set Credinform credentials first';
  if (state.invalidJson) return 'Fix the JSON in the request body';
  return 'Send request (Cmd/Ctrl+Enter)';
}

/** Подсказка к чипу учётных данных. */
function describeCredentials(status: CredentialStatus | null): string {
  if (status === null) return 'Credinform credentials';
  if (!status.available) return 'Set Credinform credentials';

  switch (status.origin) {
    case 'keyring':
      return 'Saved in the system keychain. Click to change.';
    case 'session':
      return 'Stored for this session only. Click to change.';
    case 'config':
      return 'Using credentials from config.yaml. Click to store them in the keychain.';
    default:
      return 'Credinform credentials';
  }
}

/** Приводит ошибку любого происхождения к тексту для панели ответа. */
function errorText(error: unknown): string {
  if (error instanceof Error) return error.message;
  return String(error);
}

/** Читает последний выбор; повреждённое или недоступное хранилище не мешает запуску. */
function readStoredSelection(): Partial<StoredSelection> {
  try {
    const raw = window.localStorage.getItem(SELECTION_STORAGE_KEY);
    if (!raw) return {};

    const parsed: unknown = JSON.parse(raw);
    if (typeof parsed !== 'object' || parsed === null) return {};

    const record = parsed as Record<string, unknown>;
    return {
      source: typeof record.source === 'string' ? record.source : null,
      api: typeof record.api === 'string' ? record.api : null,
      companyId: typeof record.companyId === 'string' ? record.companyId : null,
    };
  } catch {
    return {};
  }
}

export default App;
