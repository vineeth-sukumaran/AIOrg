/** The OmniForge mark: a V with its first level drawn across it. */
export function Mark() {
  return (
    <svg viewBox="0 0 32 32" aria-hidden="true">
      <rect width="32" height="32" rx="6" fill="var(--teal)" />
      <path
        d="M8 9 L16 24 L24 9"
        fill="none"
        stroke="var(--paper)"
        strokeWidth="3"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <path d="M12.5 9 H19.5" stroke="var(--amber)" strokeWidth="2" strokeLinecap="round" />
    </svg>
  );
}
