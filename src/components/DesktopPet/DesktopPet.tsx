import { useCallback, useEffect, useRef, useState, type MouseEvent } from "react";
import type { CharacterHandle } from "../Character/BaymaxCharacter";
import { ErrorBoundary } from "../Character/ErrorBoundary";
import { PetScene } from "../Character/PetScene";
import { PlaceholderPet } from "../Character/PlaceholderPet";
import { useHitRegions } from "../../hooks/useHitRegions";
import { usePetPointer } from "../../hooks/usePetPointer";
import { onPetEvent, PetEvent } from "../../services/petEvents";
import { dismissGlance, showPetMenu } from "../../services/windowService";
import { describeModelError } from "../../three/loaders/modelErrors";
import type { ArmourState } from "../../three/transformations/ArmourController";
import "./DesktopPet.css";

const REACTION_MS = 520;
const NOTICE_MS = 2600;
const ERROR_NOTICE_MS = 9000;

/** Frames per second: relaxed while idle, smooth while armour pieces are flying. */
const IDLE_FPS = 30;
const TRANSFORM_FPS = 60;
/** Asleep, nothing moves quickly, so drawing can slow right down. */
const SLEEP_FPS = 15;

/**
 * The whole desktop pet window: a transparent stage with the character on it.
 *
 * How Baymax is controlled:
 * - click          a small hop (which also wakes him)
 * - double-click   armour on / off
 * - drag           move him
 * - right-click    his menu: chat, screen time & AI usage, armour, wave,
 *                  sleep, size, show, hide, exit
 * - point at him   after 3 seconds a small bubble shows today's screen time
 *                  and token counts (shown by the desktop shell, which
 *                  watches the cursor; see click_through.rs)
 * The same menu is on his system tray icon. The assistant (chat window) can
 * also ask him to wave, sleep, change armour or change size.
 *
 * If WebGL fails, a simple fallback figure takes the character's place so
 * the pet stays visible, draggable and reachable.
 */
export function DesktopPet() {
  const [reacting, setReacting] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [sceneFailed, setSceneFailed] = useState(false);
  const [armourState, setArmourState] = useState<ArmourState>("normal");
  const [asleep, setAsleep] = useState(false);
  const characterRef = useRef<CharacterHandle>(null);
  const reactionTimer = useRef<number | undefined>(undefined);
  const noticeTimer = useRef<number | undefined>(undefined);
  /** True from asking for the menu until it has closed again. */
  const menuOpen = useRef(false);

  // Read by event handlers, which must always see the latest value.
  const asleepRef = useRef(false);
  const armourStateRef = useRef<ArmourState>("normal");

  useHitRegions();

  const showNotice = useCallback((message: string, duration = NOTICE_MS) => {
    window.clearTimeout(noticeTimer.current);
    setNotice(message);
    noticeTimer.current = window.setTimeout(() => setNotice(null), duration);
  }, []);

  /** A small "I felt that" bounce. */
  const bounce = useCallback(() => {
    characterRef.current?.hop();

    // Fallback figure: restart its CSS bounce even when clicked mid-bounce.
    window.clearTimeout(reactionTimer.current);
    setReacting(false);
    requestAnimationFrame(() => {
      setReacting(true);
      reactionTimer.current = window.setTimeout(() => setReacting(false), REACTION_MS);
    });
  }, []);

  const setSleeping = useCallback((sleeping: boolean) => {
    asleepRef.current = sleeping;
    setAsleep(sleeping);
    characterRef.current?.setSleeping(sleeping);
  }, []);

  /** Wakes him if he is asleep. Returns true if he was. */
  const wake = useCallback(() => {
    if (!asleepRef.current) return false;
    setSleeping(false);
    return true;
  }, [setSleeping]);

  const handleArmourState = useCallback((state: ArmourState) => {
    armourStateRef.current = state;
    setArmourState(state);
  }, []);

  const toggleArmour = useCallback(() => {
    wake();
    const result = characterRef.current?.toggleArmour() ?? "unavailable";
    if (result === "unavailable") {
      bounce();
      showNotice("Armour is not available");
    }
    // "busy": a transformation is already playing, so the request is ignored.
  }, [wake, bounce, showNotice]);

  const wave = useCallback(() => {
    wake();
    // Ignored mid-transformation (his arms are busy). The fallback figure
    // cannot wave, so it bounces instead.
    if (!characterRef.current) bounce();
    else characterRef.current.wave();
  }, [wake, bounce]);

  const toggleSleep = useCallback(() => {
    if (wake()) {
      bounce();
      return;
    }
    // He cannot nod off while armour pieces are flying around him.
    const state = armourStateRef.current;
    if (state === "assembling" || state === "disassembling") return;
    setSleeping(true);
  }, [wake, bounce, setSleeping]);

  /** Armour on or off, whichever was asked for. Does nothing if already so. */
  const setArmour = useCallback(
    (on: boolean) => {
      const state = armourStateRef.current;
      const isOn = state === "armoured" || state === "assembling";
      if (on !== isOn) toggleArmour();
    },
    [toggleArmour],
  );

  /** Asleep or awake, whichever was asked for. */
  const requestSleep = useCallback(
    (sleep: boolean) => {
      if (sleep !== asleepRef.current) toggleSleep();
    },
    [toggleSleep],
  );

  /**
   * Opens his menu, one at a time. The request only finishes when the menu
   * has closed, which is how the page knows it is open.
   */
  const openMenuNow = useCallback(() => {
    if (menuOpen.current) return;
    menuOpen.current = true;
    void showPetMenu().finally(() => {
      menuOpen.current = false;
    });
  }, []);

  /** One click: a friendly hop, which also wakes him. */
  const handleClick = useCallback(() => {
    wake();
    bounce();
  }, [wake, bounce]);

  const { onPointerDown: onPressForPointer } = usePetPointer({
    onClick: handleClick,
    onDoubleClick: toggleArmour,
  });

  /** Any press on Baymax puts the hover bubble away until the cursor leaves him. */
  const onPointerDown = useCallback(
    (event: Parameters<typeof onPressForPointer>[0]) => {
      void dismissGlance();
      onPressForPointer(event);
    },
    [onPressForPointer],
  );

  const handleSceneError = useCallback(
    (error: unknown) => showNotice(describeModelError(error), ERROR_NOTICE_MS),
    [showNotice],
  );

  const handleArmourModelError = useCallback(
    (error: unknown) => {
      console.error("[pet] armoured model failed to load", error);
      showNotice("Armour model missing or damaged", ERROR_NOTICE_MS);
    },
    [showNotice],
  );

  const handleContextLost = useCallback(() => {
    console.error("[pet] WebGL context lost");
    setSceneFailed(true);
    showNotice("3D graphics stopped. Restart Baymax", ERROR_NOTICE_MS);
  }, [showNotice]);

  // Choices made in the menu (right-click on Baymax, or his tray icon), and
  // actions asked for by the assistant. Values from outside are checked
  // before use: only a real true/false is acted on.
  useEffect(() => {
    const stops = [
      onPetEvent(PetEvent.ToggleArmour, toggleArmour),
      onPetEvent(PetEvent.Wave, wave),
      onPetEvent(PetEvent.ToggleSleep, toggleSleep),
      onPetEvent(PetEvent.SetArmour, (on) => typeof on === "boolean" && setArmour(on)),
      onPetEvent(PetEvent.SetSleeping, (sleep) => typeof sleep === "boolean" && requestSleep(sleep)),
      // A small nod when he answers in the chat window, unless he is asleep.
      onPetEvent(PetEvent.Replied, () => !asleepRef.current && bounce()),
    ];
    return () => stops.forEach((stop) => stop());
  }, [toggleArmour, wave, toggleSleep, setArmour, requestSleep, bounce]);

  // Development aid: lets actions be triggered without a mouse
  // (GET /__pet/<action> on the dev server, see vite.config.ts).
  useEffect(() => {
    const hot = import.meta.hot;
    if (!hot) return;
    const actions: Record<string, () => void> = {
      "pet:toggle-armour": toggleArmour,
      "pet:wave": wave,
      "pet:toggle-sleep": toggleSleep,
      "pet:click": handleClick,
    };
    for (const [name, action] of Object.entries(actions)) hot.on(name, action);
    return () => {
      for (const [name, action] of Object.entries(actions)) hot.off(name, action);
    };
  }, [toggleArmour, wave, toggleSleep, handleClick]);

  useEffect(
    () => () => {
      window.clearTimeout(reactionTimer.current);
      window.clearTimeout(noticeTimer.current);
    },
    [],
  );

  // Right-click opens Baymax's own menu at once; the browser's menu must never appear.
  const openMenu = useCallback(
    (event: MouseEvent) => {
      event.preventDefault();
      void dismissGlance();
      openMenuNow();
    },
    [openMenuNow],
  );

  const transforming = armourState === "assembling" || armourState === "disassembling";
  const fps = transforming ? TRANSFORM_FPS : asleep ? SLEEP_FPS : IDLE_FPS;

  const fallback = (
    <div className="desktop-pet__fallback">
      <PlaceholderPet reacting={reacting} onPointerDown={onPointerDown} />
    </div>
  );

  return (
    <main
      className="desktop-pet"
      data-armour={armourState}
      data-asleep={asleep}
      onContextMenu={openMenu}
    >
      <div className="desktop-pet__stage">
        {sceneFailed ? (
          fallback
        ) : (
          <ErrorBoundary fallback={fallback} onError={handleSceneError}>
            <PetScene
              characterRef={characterRef}
              fps={fps}
              onPointerDown={onPointerDown}
              onArmourStateChange={handleArmourState}
              onArmourModelError={handleArmourModelError}
              onContextLost={handleContextLost}
            />
          </ErrorBoundary>
        )}
      </div>
      {asleep && (
        <div className="desktop-pet__zzz" aria-hidden="true">
          <span>z</span>
          <span>z</span>
          <span>z</span>
        </div>
      )}
      <div className="desktop-pet__notice-slot" aria-live="polite">
        {notice && <span className="desktop-pet__notice">{notice}</span>}
      </div>
    </main>
  );
}
