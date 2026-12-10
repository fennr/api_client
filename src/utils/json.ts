/**
 * Разбор JSON из редактора запроса: значение, пустое состояние или ошибка
 * с человекочитаемым описанием и номером строки.
 */
export type JsonInspection =
  | { kind: 'empty' }
  | { kind: 'valid'; value: unknown }
  | { kind: 'invalid'; message: string; line: number | null };

/** Проверяет текст как JSON, не бросая исключение наружу. */
export function inspectJson(text: string): JsonInspection {
  if (!text.trim()) return { kind: 'empty' };

  try {
    return { kind: 'valid', value: JSON.parse(text) };
  } catch (error) {
    const rawMessage = error instanceof Error ? error.message : String(error);
    return {
      kind: 'invalid',
      message: humanizeMessage(rawMessage),
      line: findErrorLine(rawMessage, text),
    };
  }
}

/** Форматирует JSON с отступом в два пробела; null, если текст невалиден. */
export function formatJsonText(text: string): string | null {
  try {
    return JSON.stringify(JSON.parse(text), null, 2);
  } catch {
    return null;
  }
}

/** Преобразует тело эндпоинта в текст редактора, сохраняя пустое тело пустым. */
export function bodyToText(body: unknown): string {
  if (body === null || body === undefined) return '';
  return JSON.stringify(body, null, 2);
}

/** Убирает техническую часть сообщения парсера, оставляя суть ошибки. */
function humanizeMessage(message: string): string {
  return message
    .replace(/\s+in JSON at position.*$/i, '')
    .replace(/\s+at position \d+.*$/i, '')
    .replace(/^JSON\.parse:\s*/i, '')
    .trim();
}

/** Вычисляет номер строки ошибки по сообщению парсера. */
function findErrorLine(message: string, text: string): number | null {
  const explicitLine = /line (\d+)/i.exec(message);
  if (explicitLine) return Number(explicitLine[1]);

  const position = /position (\d+)/i.exec(message);
  if (!position) return null;

  const offset = Number(position[1]);
  if (!Number.isFinite(offset) || offset < 0 || offset > text.length) return null;
  return text.slice(0, offset).split('\n').length;
}
