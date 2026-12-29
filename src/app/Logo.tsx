/** The Overlook mark: an amber lens around a branch (same as the app icon). */
export function Logo({ size = "2.25rem" }: { size?: string }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 1024 1024"
      aria-hidden
      focusable="false"
      className="logo"
    >
      <rect x="40" y="40" width="944" height="944" rx="220" fill="#0e121e" />
      <circle cx="512" cy="512" r="268" fill="none" stroke="#ffb224" strokeWidth="64" />
      <path
        d="M450 370 V655 M450 640 Q450 450 585 430"
        fill="none"
        stroke="#f4f0e6"
        strokeWidth="44"
        strokeLinecap="round"
      />
      <circle cx="450" cy="370" r="44" fill="#f4f0e6" />
      <circle cx="450" cy="655" r="44" fill="#f4f0e6" />
      <circle cx="592" cy="428" r="50" fill="#ffb224" />
    </svg>
  );
}
