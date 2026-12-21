import { memo } from "react";
import type { PointerLike } from "../../hooks/usePetPointer";
import "./PlaceholderPet.css";

interface PlaceholderPetProps {
  /** Plays the short "happy bounce" reaction while true. */
  reacting: boolean;
  onPointerDown: (event: PointerLike) => void;
}

/**
 * Fallback figure, shown only when the real 3D model cannot be displayed
 * (missing or damaged GLB file, or no WebGL).
 *
 * It keeps the pet visible and draggable so the user can still reach the
 * tray and settings instead of facing an empty, invisible window.
 */
export const PlaceholderPet = memo(function PlaceholderPet({
  reacting,
  onPointerDown,
}: PlaceholderPetProps) {
  return (
    <svg
      className="placeholder-pet"
      viewBox="0 0 220 280"
      role="img"
      aria-label="Desktop pet placeholder"
    >
      <defs>
        <radialGradient id="pet-skin" cx="38%" cy="28%" r="80%">
          <stop offset="0%" stopColor="#ffffff" />
          <stop offset="62%" stopColor="#f1f3f6" />
          <stop offset="100%" stopColor="#cfd5de" />
        </radialGradient>
        <radialGradient id="pet-ground" cx="50%" cy="50%" r="50%">
          <stop offset="0%" stopColor="rgba(15, 20, 30, 0.32)" />
          <stop offset="100%" stopColor="rgba(15, 20, 30, 0)" />
        </radialGradient>
      </defs>

      {/* Soft contact shadow so the pet reads as standing on the desktop. */}
      <ellipse className="placeholder-pet__ground" cx="110" cy="262" rx="74" ry="11" fill="url(#pet-ground)" />

      {/* Only the painted figure reacts to the mouse — not the empty space around it. */}
      <g
        className={reacting ? "placeholder-pet__figure is-reacting" : "placeholder-pet__figure"}
        onPointerDown={onPointerDown}
      >
        <g className="placeholder-pet__breath" fill="url(#pet-skin)" stroke="#b9c0cb" strokeWidth="1.5">
          {/* legs */}
          <ellipse cx="84" cy="232" rx="25" ry="30" />
          <ellipse cx="136" cy="232" rx="25" ry="30" />
          {/* arms */}
          <ellipse cx="38" cy="150" rx="19" ry="48" transform="rotate(12 38 150)" />
          <ellipse cx="182" cy="150" rx="19" ry="48" transform="rotate(-12 182 150)" />
          {/* body */}
          <ellipse cx="110" cy="152" rx="66" ry="80" />
          {/* head */}
          <ellipse cx="110" cy="54" rx="40" ry="31" />
        </g>
        <g className="placeholder-pet__face" fill="#1c2330">
          <circle cx="96" cy="54" r="4.5" />
          <circle cx="124" cy="54" r="4.5" />
        </g>
      </g>
    </svg>
  );
});
