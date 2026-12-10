/**
 * Копирует текст в буфер обмена. Возвращает false, если оба способа недоступны:
 * современный Clipboard API и устаревший execCommand для webview без него.
 */
export async function copyText(text: string): Promise<boolean> {
  try {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch {
    // Падаем в запасной вариант ниже.
  }

  return copyWithExecCommand(text);
}

/** Запасной путь копирования через скрытую textarea. */
function copyWithExecCommand(text: string): boolean {
  const area = document.createElement('textarea');
  area.value = text;
  area.setAttribute('readonly', '');
  area.style.position = 'fixed';
  area.style.opacity = '0';
  document.body.appendChild(area);
  area.select();

  try {
    return document.execCommand('copy');
  } catch {
    return false;
  } finally {
    document.body.removeChild(area);
  }
}
