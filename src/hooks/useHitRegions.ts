import { useEffect } from "react";
import { setHitRegions } from "../services/windowService";
import { characterRect } from "../three/camera";

/**
 * Keeps the desktop shell informed of where Baymax is inside the window, so
 * the mouse only "sees" him and clicks elsewhere reach the apps underneath.
 *
 * Re-reports on window resize and when the display scaling changes.
 */
export function useHitRegions(): void {
  useEffect(() => {
    const report = () => {
      void setHitRegions([characterRect(window.innerWidth, window.innerHeight)]);
    };

    report();
    window.addEventListener("resize", report);

    // devicePixelRatio changes when the window moves to a monitor with different scaling.
    let scaleQuery = window.matchMedia(`(resolution: ${window.devicePixelRatio}dppx)`);
    const onScaleChange = () => {
      scaleQuery.removeEventListener("change", onScaleChange);
      scaleQuery = window.matchMedia(`(resolution: ${window.devicePixelRatio}dppx)`);
      scaleQuery.addEventListener("change", onScaleChange);
      report();
    };
    scaleQuery.addEventListener("change", onScaleChange);

    return () => {
      window.removeEventListener("resize", report);
      scaleQuery.removeEventListener("change", onScaleChange);
    };
  }, []);
}
