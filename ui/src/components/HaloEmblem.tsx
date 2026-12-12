import React from 'react';

export const HaloEmblem: React.FC<{ size?: number }> = ({ size = 34 }) => (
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
        <stop offset="0%" stopColor="#6E6882" stopOpacity="0.88" />
        <stop offset="100%" stopColor="#7B93A6" stopOpacity="0.72" />
      </linearGradient>
    </defs>
    <path
      d="M 48.2 15.8 A 23 23 0 1 0 55 32"
      stroke="url(#haloEmblemRing)"
      strokeWidth="3"
      strokeLinecap="round"
    />
    <circle cx="29" cy="34" r="10.5" fill="#E6E1F2" fillOpacity="0.82" />
    <circle cx="38.5" cy="25.5" r="5.5" fill="#F3E2E8" fillOpacity="0.92" />
    <circle cx="38.5" cy="25.5" r="2.2" fill="#555069" fillOpacity="0.8" />
  </svg>
);
