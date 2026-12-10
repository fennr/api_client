import { type CSSProperties, type FC } from 'react';
import { inspectJson, formatJsonText } from '../utils/json';
import { CopyButton } from './CopyButton';
import { JsonEditor } from './JsonEditor';

interface RequestBodyEditorProps {
  value: string;
  onChange: (value: string) => void;
  open: boolean;
  onToggle: () => void;
  /** API не выбран: редактировать нечего. */
  disabled: boolean;
  /** Высота панели, заданная сплитом. */
  style?: CSSProperties;
}

/**
 * Панель тела запроса: сворачиваемый заголовок с валидацией JSON и
 * действиями «Форматировать» и «Копировать», ниже — редактор кода.
 */
export const RequestBodyEditor: FC<RequestBodyEditorProps> = ({
  value,
  onChange,
  open,
  onToggle,
  disabled,
  style,
}) => {
  const inspection = inspectJson(value);
  const hasBody = value.trim().length > 0;

  const badge = describeInspection(inspection);
  const canFormat = !disabled && inspection.kind === 'valid';

  const handleFormat = () => {
    const formatted = formatJsonText(value);
    if (formatted !== null) onChange(formatted);
  };

  return (
    <section className={`panel request-panel${open ? '' : ' is-collapsed'}`} style={style}>
      <header className="panel-header">
        <button
          type="button"
          className="panel-toggle"
          onClick={onToggle}
          aria-expanded={open}
          aria-controls="request-body"
        >
          <Chevron open={open} />
          <span className="panel-title">Request body</span>
          <span className={`json-badge ${badge.tone}`} title={badge.title}>
            {badge.text}
          </span>
        </button>

        <div className="panel-actions">
          <button
            type="button"
            className="ghost-button"
            onClick={handleFormat}
            disabled={!canFormat}
            title="Format JSON with two-space indentation"
          >
            Format
          </button>
          <CopyButton text={value} disabled={disabled || !hasBody} title="Copy request body" />
        </div>
      </header>

      {open && (
        <div className="panel-body" id="request-body">
          {disabled ? (
            <div className="panel-empty">Select an API to edit its request body.</div>
          ) : (
            <div className="editor-frame">
              <JsonEditor
                data={value}
                onChange={onChange}
                className="editor-root"
                options={{ mode: 'code' }}
              />
            </div>
          )}
        </div>
      )}
    </section>
  );
};

/** Короткий индикатор состояния JSON с подробностью в подсказке. */
function describeInspection(
  inspection: ReturnType<typeof inspectJson>,
): { tone: string; text: string; title: string } {
  switch (inspection.kind) {
    case 'empty':
      return { tone: 'is-empty', text: 'No body', title: 'Request is sent without a body' };
    case 'valid':
      return { tone: 'is-valid', text: 'Valid JSON', title: 'JSON is valid' };
    case 'invalid':
      return {
        tone: 'is-invalid',
        text: inspection.line === null ? 'Invalid JSON' : `Line ${inspection.line}`,
        title: inspection.message,
      };
  }
}

const Chevron: FC<{ open: boolean }> = ({ open }) => (
  <svg
    className={`chevron${open ? ' is-open' : ''}`}
    width="12"
    height="12"
    viewBox="0 0 12 12"
    aria-hidden="true"
  >
    <path d="M4 2.5 8 6l-4 3.5" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" />
  </svg>
);
