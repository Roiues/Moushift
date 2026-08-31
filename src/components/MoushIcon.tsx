interface MoushIconProps {
  className?: string;
}

/**
 * Simple placeholder brand icon: a round-faced mouse with closed happy eyes.
 * Fills with `currentColor` so it inherits the accent color from its wrapper.
 */
export function MoushIcon({ className = "h-8 w-8" }: MoushIconProps) {
  return (
    <svg viewBox="0 0 48 48" className={className} aria-hidden="true">
      <g fill="currentColor">
        <circle cx="14" cy="13" r="8.5" />
        <circle cx="34" cy="13" r="8.5" />
        <rect x="9" y="16" width="30" height="27" rx="13" />
      </g>
      <g fill="#ffffff" opacity="0.45">
        <circle cx="14.5" cy="14.5" r="4" />
        <circle cx="33.5" cy="14.5" r="4" />
      </g>
      <g
        stroke="#ffffff"
        strokeWidth="1.8"
        fill="none"
        strokeLinecap="round"
      >
        <path d="M18.2 28 q2.4 -3.2 4.8 0" />
        <path d="M25 28 q2.4 -3.2 4.8 0" />
        <path d="M10 31 H4.5" opacity="0.5" />
        <path d="M10.5 34 H5.5" opacity="0.5" />
        <path d="M38 31 H43.5" opacity="0.5" />
        <path d="M37.5 34 H42.5" opacity="0.5" />
      </g>
      <circle cx="24" cy="35.5" r="2" fill="#ffffff" />
      <path
        d="M24 37.5 v1.6"
        stroke="#ffffff"
        strokeWidth="1.4"
        strokeLinecap="round"
      />
    </svg>
  );
}
