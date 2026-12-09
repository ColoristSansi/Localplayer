import { cn } from "@/lib/utils";
import { useId } from "react";

function hueOf(name: string): number {
  let h = 0;
  for (const c of name) h = (h * 31 + c.charCodeAt(0)) % 360;
  return h;
}

/** 无封面时使用的「封面风」品牌占位：按歌名取色相的渐变 + 黑胶同心环 + 音符字标 */
export function BrandCover({ name, className }: { name: string; className?: string }) {
  const hue = hueOf(name);
  const id = useId().replace(/[^a-zA-Z0-9]/g, "");
  return (
    <svg
      viewBox="0 0 100 100"
      preserveAspectRatio="xMidYMid meet"
      className={cn("block", className)}
      aria-hidden="true"
    >
      <defs>
        <radialGradient id={`bg${id}`} cx="50%" cy="32%" r="80%">
          <stop offset="0%" stopColor={`hsl(${hue} 30% 27%)`} />
          <stop offset="100%" stopColor={`hsl(${hue} 38% 8%)`} />
        </radialGradient>
      </defs>
      <rect width="100" height="100" rx="6" fill={`url(#bg${id})`} />
      <circle cx="50" cy="48" r="38" fill="none" stroke="rgba(255,255,255,0.07)" />
      <circle cx="50" cy="48" r="29" fill="none" stroke="rgba(255,255,255,0.05)" />
      <circle cx="50" cy="48" r="3" fill="rgba(255,255,255,0.10)" />
      <g fill="rgba(255,255,255,0.30)">
        <circle cx="40" cy="58" r="7" />
        <circle cx="62" cy="54" r="7" />
        <rect x="45.2" y="30" width="3" height="28" />
        <rect x="67.2" y="26" width="3" height="28" />
        <path d="M45.2 30 L70.2 25 L70.2 33 L45.2 38 Z" />
      </g>
      <text
        x="50"
        y="87"
        textAnchor="middle"
        fontSize="4.4"
        letterSpacing="1.6"
        fill="rgba(255,255,255,0.28)"
        style={{ fontFamily: "inherit" }}
      >
        LOCALPLAYER
      </text>
    </svg>
  );
}
