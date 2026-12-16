import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useLayoutEffect,
  useMemo,
  useState,
  type ReactNode,
} from "react";
import { MotionConfig, useReducedMotion as useSystemReducedMotion } from "motion/react";

/** 减少动效设置键（localStorage），默认关闭；与系统 prefers-reduced-motion 任一生效即减少 */
export const REDUCE_MOTION_KEY = "localplayer.reduceMotion";

const SYSTEM_REDUCED_QUERY = "(prefers-reduced-motion: reduce)";

interface MotionPreference {
  /** 设置里的「减少动效」开关状态 */
  reduceMotion: boolean;
  setReduceMotion: (on: boolean) => void;
  /** 系统偏好与设置开关任一命中后的实际状态 */
  reduced: boolean;
}

const MotionPreferenceContext = createContext<MotionPreference | null>(null);

export function MotionProvider({ children }: { children: ReactNode }) {
  // motion 15 的 useReducedMotion 只取初始值、不订阅后续变化；用其初值并自行监听 matchMedia 变化
  const motionReduced = useSystemReducedMotion();
  const [systemReduced, setSystemReduced] = useState(
    () => motionReduced ?? window.matchMedia(SYSTEM_REDUCED_QUERY).matches,
  );
  const [reduceMotion, setReduceMotionState] = useState(
    () => localStorage.getItem(REDUCE_MOTION_KEY) === "1",
  );
  const reduced = systemReduced || reduceMotion;

  useEffect(() => {
    const query = window.matchMedia(SYSTEM_REDUCED_QUERY);
    const sync = () => setSystemReduced(query.matches);
    sync();
    query.addEventListener("change", sync);
    return () => query.removeEventListener("change", sync);
  }, []);

  useLayoutEffect(() => {
    document.documentElement.dataset.reduceMotion = reduced ? "1" : "0";
  }, [reduced]);

  const setReduceMotion = useCallback((on: boolean) => {
    localStorage.setItem(REDUCE_MOTION_KEY, on ? "1" : "0");
    setReduceMotionState(on);
  }, []);

  const value = useMemo(
    () => ({ reduceMotion, setReduceMotion, reduced }),
    [reduceMotion, setReduceMotion, reduced],
  );

  return (
    <MotionPreferenceContext.Provider value={value}>
      <MotionConfig reducedMotion={reduced ? "always" : "never"}>{children}</MotionConfig>
    </MotionPreferenceContext.Provider>
  );
}

export function useMotionPreference(): MotionPreference {
  const ctx = useContext(MotionPreferenceContext);
  if (!ctx) throw new Error("useMotionPreference 必须在 MotionProvider 内使用");
  return ctx;
}
