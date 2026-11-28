/** Flecha de bajada/subida de red: mismo trazo que el icono de Apagar. */
export function NetArrow({ dir, label }: { dir: 'down' | 'up'; label?: string }) {
  return (
    <svg class={`arrow ${dir}`} viewBox="0 0 16 16" aria-label={label} aria-hidden={label ? undefined : 'true'} role={label ? 'img' : undefined}>
      {dir === 'down' ? <path d="M8 2.5v10M3.5 8.5 8 13l4.5-4.5" /> : <path d="M8 13.5v-10M3.5 7.5 8 3l4.5 4.5" />}
    </svg>
  );
}
