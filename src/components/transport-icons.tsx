// 锐角播放控制图标：斜接尖角 + 方端，替代 lucide 圆头风格（自绘 SVG，无新依赖）
import type { SVGProps } from "react";

type P = SVGProps<SVGSVGElement>;

const stroke = {
  fill: "none",
  stroke: "currentColor",
  strokeWidth: 2,
  strokeLinecap: "square",
  strokeLinejoin: "miter",
} as const;

export function IconPlay(props: P) {
  return (
    <svg viewBox="0 0 24 24" fill="currentColor" {...props}>
      <polygon points="6 4 20 12 6 20" />
    </svg>
  );
}

export function IconPause(props: P) {
  return (
    <svg viewBox="0 0 24 24" fill="currentColor" {...props}>
      <rect x="5.5" y="4" width="4.5" height="16" />
      <rect x="14" y="4" width="4.5" height="16" />
    </svg>
  );
}

export function IconSkipBack(props: P) {
  return (
    <svg viewBox="0 0 24 24" fill="currentColor" {...props}>
      <rect x="4" y="4" width="2.5" height="16" />
      <polygon points="20 4 7.5 12 20 20" />
    </svg>
  );
}

export function IconSkipForward(props: P) {
  return (
    <svg viewBox="0 0 24 24" fill="currentColor" {...props}>
      <rect x="17.5" y="4" width="2.5" height="16" />
      <polygon points="4 4 16.5 12 4 20" />
    </svg>
  );
}

export function IconShuffle(props: P) {
  return (
    <svg viewBox="0 0 24 24" {...stroke} {...props}>
      <path d="M3 7h4l10 10h4" />
      <path d="M17 13.5 21 17l-4 3.5" />
      <path d="M3 17h4l10-10h4" />
      <path d="M17 3.5 21 7l-4 3.5" />
    </svg>
  );
}

export function IconRepeat(props: P) {
  return (
    <svg viewBox="0 0 24 24" {...stroke} {...props}>
      <path d="M4 16V8h12" />
      <path d="M16 4l4 4-4 4" />
      <path d="M20 8v8H8" />
      <path d="M8 20l-4-4 4-4" />
    </svg>
  );
}

export function IconRepeat1(props: P) {
  return (
    <svg viewBox="0 0 24 24" {...stroke} {...props}>
      <path d="M4 16V8h12" />
      <path d="M16 4l4 4-4 4" />
      <path d="M20 8v8H8" />
      <path d="M8 20l-4-4 4-4" />
      <path d="M11 14V10l1.5-1" />
    </svg>
  );
}

export function IconVolume(props: P) {
  return (
    <svg viewBox="0 0 24 24" {...stroke} {...props}>
      <path d="M4 9h4l5-4v14l-5-4H4z" />
      <path d="M16.5 9 19 12l-2.5 3" />
      <path d="M19 6.5 22.5 12 19 17.5" />
    </svg>
  );
}

export function IconVolumeX(props: P) {
  return (
    <svg viewBox="0 0 24 24" {...stroke} {...props}>
      <path d="M4 9h4l5-4v14l-5-4H4z" />
      <path d="M16.5 9 22 15" />
      <path d="M22 9l-5.5 6" />
    </svg>
  );
}
