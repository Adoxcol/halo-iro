import React from 'react';

export const HaloEmblem: React.FC<{ size?: number; animated?: boolean }> = ({ size = 34, animated = false }) => (
  <svg
    width={size}
    height={size}
    viewBox="0 0 64 64"
    fill="none"
    xmlns="http://www.w3.org/2000/svg"
    aria-label="halo-iro emblem"
  >
    <defs>
      <linearGradient id="haloEmblemRing" x1="10" y1="10" x2="54" y2="54" gradientUnits="userSpaceOnUse">
        <stop offset="0%" stopColor="#636773" stopOpacity="0.9" />
        <stop offset="100%" stopColor="#8d93a1" stopOpacity="0.72" />
      </linearGradient>
    </defs>
    <path
      className={animated ? 'hi-emblem-ring' : undefined}
      pathLength={animated ? 100 : undefined}
      d="M 48.2 15.8 A 23 23 0 1 0 55 32"
      stroke="url(#haloEmblemRing)"
      strokeWidth="3"
      strokeLinecap="round"
    />
    <circle
      className={animated ? 'hi-emblem-mid' : undefined}
      cx="29"
      cy="34"
      r="10.5"
      fill="#D9DCE3"
      fillOpacity="0.78"
    />
    <circle
      className={animated ? 'hi-emblem-mid-accent' : undefined}
      cx="38.5"
      cy="25.5"
      r="5.5"
      fill="#EDEFF4"
      fillOpacity="0.92"
    />
    <circle
      className={animated ? 'hi-emblem-core' : undefined}
      cx="38.5"
      cy="25.5"
      r="2.2"
      fill="#525660"
      fillOpacity="0.85"
    />
  </svg>
);
