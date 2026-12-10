import { forwardRef, useEffect, useImperativeHandle, useRef, type RefObject } from 'react';
import JSONEditor, { type JSONEditorMode } from 'jsoneditor';
import type { JsonEditorHandle, JsonEditorProps } from '../types/types';

/**
 * Обёртка над jsoneditor: создаёт редактор один раз, синхронизирует внешние
 * данные и переключает режим без потери содержимого. Рост контейнера
 * (перетаскивание сплита, разворот панели) пробрасывает в Ace.
 */
export const JsonEditor = forwardRef<JsonEditorHandle, JsonEditorProps>(function JsonEditor(
  { data, onChange, options = {}, readOnly = false, mode, autoExpandAll = false, className },
  ref,
) {
  const containerRef = useRef<HTMLDivElement>(null);
  const editorRef = useRef<JSONEditor | null>(null);
  const syncedTextRef = useRef(data);
  const onChangeRef = useRef(onChange);
  const modeRef = useRef(mode);

  onChangeRef.current = onChange;
  modeRef.current = mode;

  useImperativeHandle(
    ref,
    () => ({
      expandAll: () => runTreeAction(editorRef, (editor) => editor.expandAll()),
      collapseAll: () => runTreeAction(editorRef, (editor) => editor.collapseAll()),
    }),
    [],
  );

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
    if (autoExpandAll) expandTree(editor);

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

    if (autoExpandAll) expandTree(editor);
  }, [data, autoExpandAll]);

  useEffect(() => {
    const editor = editorRef.current;
    if (!editor || !mode || editor.getMode() === mode) return;
    editor.setMode(mode as JSONEditorMode);
    styleAceEditor(editor);

    if (autoExpandAll && mode === 'tree') expandTree(editor);
  }, [mode, autoExpandAll]);

  return <div ref={containerRef} className={className} />;
});

/** Разворачивает все узлы; вызов безопасен и в недревовидных режимах. */
function expandTree(editor: JSONEditor): void {
  try {
    editor.expandAll();
  } catch {
    // expandAll доступен только в древовидных режимах.
  }
}

/** Выполняет действие дерева, если редактор в подходящем режиме. */
function runTreeAction(
  editorRef: RefObject<JSONEditor | null>,
  action: (editor: JSONEditor) => void,
): void {
  const editor = editorRef.current;
  if (!editor) return;

  try {
    action(editor);
  } catch {
    // expandAll/collapseAll доступны только в древовидных режимах.
  }
}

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
