import { useEffect, useRef, useState, type FC } from 'react';
import { copyText } from '../utils/clipboard';

interface CopyButtonProps {
  text: string;
  label?: string;
  disabled?: boolean;
  title?: string;
}

/** Кнопка копирования с коротким подтверждением вместо отдельного уведомления. */
export const CopyButton: FC<CopyButtonProps> = ({ text, label = 'Copy', disabled = false, title }) => {
  const [state, setState] = useState<'idle' | 'copied' | 'failed'>('idle');
  const timerRef = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      if (timerRef.current !== null) window.clearTimeout(timerRef.current);
    };
  }, []);

  const handleClick = async () => {
    const succeeded = await copyText(text);
    setState(succeeded ? 'copied' : 'failed');

    if (timerRef.current !== null) window.clearTimeout(timerRef.current);
    timerRef.current = window.setTimeout(() => setState('idle'), 1600);
  };

  const labelText = state === 'copied' ? 'Copied' : state === 'failed' ? 'Copy failed' : label;

  return (
    <button
      type="button"
      className="ghost-button"
      onClick={handleClick}
      disabled={disabled}
      title={title ?? `Copy ${label.toLowerCase()}`}
    >
      {labelText}
    </button>
  );
};
