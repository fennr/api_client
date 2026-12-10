export type EditorMode = 'tree' | 'code' | 'view' | 'form' | 'text' | 'preview';

export interface JsonEditorHandle {
  expandAll: () => void;
  collapseAll: () => void;
}

export interface JsonEditorProps {
  data: string;
  onChange?: (value: string) => void;
  options?: Record<string, unknown>;
  readOnly?: boolean;
  mode?: EditorMode;
  autoExpandAll?: boolean;
  className?: string;
}

export interface ResponseViewerProps {
  /** Тело ответа или null, если запрос ещё не выполнялся. */
  response: string | null;
  /** Текст ошибки запроса или null. */
  error: string | null;
  /** Длительность запроса в миллисекундах или null. */
  durationMs: number | null;
  /** Идёт ли выполнение запроса. */
  pending: boolean;
}

export interface RequestParams {
  source: import('./config').Source;
  selectedApi: import('./config').ApiConfig;
  companyId?: string;
  requestBody: string;
}
