import { useEffect, useRef, type FC } from 'react';
import JSONEditor, { type JSONEditorMode } from 'jsoneditor';
import type { JsonEditorProps } from '../types/types';

/**
 * Обёртка над jsoneditor: создаёт редактор один раз, синхронизирует внешние
 * данные и переключает режим без потери содержимого. Рост контейнера
 * (перетаскивание сплита, разворот панели) пробрасывает в Ace.
 */
export const JsonEditor: FC<JsonEditorProps> = ({
  data,
  onChange,
  options = {},
  readOnly = false,
  mode,
  className,
}) => {
  const containerRef = useRef<HTMLDivElement>(null);
  const editorRef = useRef<JSONEditor | null>(null);
  const syncedTextRef = useRef(data);
  const onChangeRef = useRef(onChange);
  const modeRef = useRef(mode);

  onChangeRef.current = onChange;
  modeRef.current = mode;

  useEffect(() => {
    const container = containerRef.current;
    if (!container || editorRef.current) return;

    const initialText = data;
    const editor = new JSONEditor(container, {
      mode: modeRef.current ?? (readOnly ? 'view' : 'code'),
      mainMenuBar: false,
      navigationBar: false,
      statusBar: false,
      search: false,
      showErrorTable: false,
      onEditable: readOnly ? () => false : undefined,
      onChange: () => {
        const current = editorRef.current;
        if (!current || !onChangeRef.current) return;
        const text = current.getText();
        syncedTextRef.current = text;
        onChangeRef.current(text);
      },
      ...options,
    } as ConstructorParameters<typeof JSONEditor>[1]);

    editorRef.current = editor;
    applyText(editor, initialText);
    styleAceEditor(editor);

    const observer = new ResizeObserver(() => {
      editorRef.current?.aceEditor?.resize();
    });
    observer.observe(container);

    return () => {
      observer.disconnect();
      editor.destroy();
      editorRef.current = null;
    };
    // Редактор создаётся один раз; начальные опции фиксируются на монтировании.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    const editor = editorRef.current;
    if (!editor || data === syncedTextRef.current) return;

    syncedTextRef.current = data;
    applyText(editor, data);
  }, [data]);

  useEffect(() => {
    const editor = editorRef.current;
    if (!editor || !mode || editor.getMode() === mode) return;
    editor.setMode(mode as JSONEditorMode);
    styleAceEditor(editor);
  }, [mode]);

  return <div ref={containerRef} className={className} />;
};

/** Убирает подсветку активной строки: она спорит с плотной раскладкой панелей. */
function styleAceEditor(editor: JSONEditor): void {
  editor.aceEditor?.setHighlightActiveLine(false);
  // В компактной панели стрелки сворачивания только шумят: глубина видна по отступам.
  editor.aceEditor?.setShowFoldWidgets(false);
}

/**
 * Записывает текст в редактор: в текстовых режимах сохраняет исходное
 * форматирование и невалидный JSON, в древовидных — только валидные данные.
 */
function applyText(editor: JSONEditor, text: string): void {
  const currentMode = editor.getMode();

  if (!text.trim()) {
    // jsoneditor по умолчанию показывает "{}"; для пустого тела оставляем поле пустым,
    // чтобы отображаемое совпадало с отправляемым.
    if (currentMode === 'code' || currentMode === 'text') editor.updateText('');
    return;
  }

  if (currentMode === 'code' || currentMode === 'text') {
    editor.updateText(text);
    return;
  }

  try {
    editor.set(JSON.parse(text));
  } catch {
    // Невалидный текст в древовидном режиме показать нельзя — оставляем прежний.
  }
}
