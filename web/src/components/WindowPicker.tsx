import { WINDOWS } from '../useStream';

const LABEL: Record<number, string> = { 60: '1 min', 300: '5 min', 900: '15 min' };

export function windowLabel(seconds: number): string {
  return LABEL[seconds] ?? `${seconds} s`;
}

/** Botones de 1 / 5 / 15 min, grandes para el táctil (≥ 64 px de ancho). */
export function WindowPicker({ value, onChange }: { value: number; onChange: (s: number) => void }) {
  return (
    <span class="seg" role="group" aria-label="Ventana del gráfico">
      {WINDOWS.map((w) => (
        <button
          type="button"
          key={w}
          class={w === value ? 'on' : ''}
          aria-pressed={w === value}
          onClick={(e) => {
            e.stopPropagation();
            onChange(w);
          }}
        >
          {LABEL[w]}
        </button>
      ))}
    </span>
  );
}
