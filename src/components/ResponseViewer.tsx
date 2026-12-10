import { useEffect, useMemo, useState, type FC } from 'react';
import type { ResponseViewerProps } from '../types/types';
import { inspectJson } from '../utils/json';
import { CopyButton } from './CopyButton';
import { JsonEditor } from './JsonEditor';

/**
 * Панель ответа: заполняет весь остаток высоты, умеет разворачиваться на
 * весь экран (Esc — свернуть) и переключаться между деревом и кодом.
 */
export const ResponseViewer: FC<ResponseViewerProps> = ({
  response,
  error,
  durationMs,
  pending,
}) => {
  const [expanded, setExpanded] = useState(false);
  const [mode, setMode] = useState<'tree' | 'code'>('tree');

  useEffect(() => {
    if (!expanded) return;

    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') setExpanded(false);
    };

    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [expanded]);

  const inspection = useMemo(
    () => (response === null ? null : inspectJson(response)),
    [response],
  );

  const isJson = inspection?.kind === 'valid';
  const hasContent = Boolean(response) || Boolean(error);
  const meta = buildMeta(response, durationMs);

  return (
    <section className={`panel response-panel${expanded ? ' is-expanded' : ''}`}>
      <header className="panel-header">
        <span className="panel-title">Response</span>
        {meta && <span className="panel-meta">{meta}</span>}

        <div className="panel-actions">
          {isJson && (
            <div className="segmented" role="group" aria-label="Response view">
              <button
                type="button"
                className={mode === 'tree' ? 'is-active' : ''}
                onClick={() => setMode('tree')}
                aria-pressed={mode === 'tree'}
              >
                Tree
              </button>
              <button
                type="button"
                className={mode === 'code' ? 'is-active' : ''}
                onClick={() => setMode('code')}
                aria-pressed={mode === 'code'}
              >
                Code
              </button>
            </div>
          )}
          <CopyButton text={response ?? ''} disabled={!response} title="Copy response body" />
          <button
            type="button"
            className="ghost-button"
            onClick={() => setExpanded((value) => !value)}
            disabled={!hasContent}
            aria-pressed={expanded}
            title={expanded ? 'Restore panel size (Esc)' : 'Expand response to full screen'}
          >
            {expanded ? 'Collapse' : 'Expand'}
          </button>
        </div>
      </header>

      <div className="panel-body">
        {pending ? (
          <div className="panel-empty">
            <span className="spinner" aria-hidden="true" />
            Sending request…
          </div>
        ) : error ? (
          <div className="panel-error" role="alert">
            <p className="error-title">Request failed</p>
            <pre className="plain-response">{error}</pre>
          </div>
        ) : response === null ? (
          <div className="panel-empty">No response yet. Send a request to see the result.</div>
        ) : !response.trim() ? (
          <div className="panel-empty">The response body is empty.</div>
        ) : isJson ? (
          <div className="editor-frame">
            <JsonEditor
              data={response}
              mode={mode}
              readOnly
              className="editor-root"
              options={{ mode, onEditable: () => false }}
            />
          </div>
        ) : (
          <pre className="plain-response">{response}</pre>
        )}
      </div>
    </section>
  );
};

/** Длительность запроса и размер ответа для шапки панели. */
function buildMeta(response: string | null, durationMs: number | null): string | null {
  const parts: string[] = [];

  if (durationMs !== null) parts.push(`${Math.round(durationMs)} ms`);
  if (response !== null) parts.push(formatBytes(response));

  return parts.length > 0 ? parts.join(' · ') : null;
}

/** Размер текста в байтах в человекочитаемом виде. */
function formatBytes(text: string): string {
  const bytes = new TextEncoder().encode(text).length;

  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}
