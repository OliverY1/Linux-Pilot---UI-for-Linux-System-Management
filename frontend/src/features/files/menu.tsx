import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { createPortal } from "react-dom";

export interface MenuItem {
  label: string;
  icon?: ReactNode;
  shortcut?: string;
  disabled?: boolean;
  danger?: boolean;
  onSelect: () => void;
}
/** `null` draws a separator. */
export type MenuEntry = MenuItem | null;

/**
 * A context menu at a screen position. It takes focus, moves with the arrow
 * keys, Home and End, runs an item with Enter or Space, and closes on Escape,
 * Tab, scrolling or a click elsewhere, returning focus to where it was.
 */
export function ContextMenu({
  x,
  y,
  label,
  items,
  onClose,
}: {
  x: number;
  y: number;
  label: string;
  items: MenuEntry[];
  onClose: () => void;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const [position, setPosition] = useState({ left: x, top: y });
  const enabled = items
    .map((item, i) => (item && !item.disabled ? i : -1))
    .filter((i) => i >= 0);
  const [active, setActive] = useState(enabled[0] ?? -1);

  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const { width, height } = el.getBoundingClientRect();
    setPosition({
      left: Math.max(4, Math.min(x, window.innerWidth - width - 4)),
      top: Math.max(4, Math.min(y, window.innerHeight - height - 4)),
    });
  }, [x, y]);
  useEffect(() => {
    const previous = document.activeElement as HTMLElement | null;
    ref.current?.focus({ preventScroll: true });
    const close = (event: Event) => {
      if (!ref.current?.contains(event.target as Node)) onClose();
    };
    const closeNow = () => onClose();
    window.addEventListener("mousedown", close, true);
    window.addEventListener("resize", closeNow);
    window.addEventListener("blur", closeNow);
    document.addEventListener("scroll", closeNow, true);
    return () => {
      window.removeEventListener("mousedown", close, true);
      window.removeEventListener("resize", closeNow);
      window.removeEventListener("blur", closeNow);
      document.removeEventListener("scroll", closeNow, true);
      previous?.focus({ preventScroll: true });
    };
  }, [onClose]);
  useEffect(() => {
    if (active >= 0)
      ref.current
        ?.querySelector<HTMLElement>(`[data-index="${active}"]`)
        ?.focus({ preventScroll: true });
  }, [active]);

  function run(item: MenuItem) {
    if (item.disabled) return;
    onClose();
    item.onSelect();
  }
  function move(step: number) {
    if (!enabled.length) return;
    const at = enabled.indexOf(active);
    setActive(enabled[(at + step + enabled.length) % enabled.length]);
  }
  return createPortal(
    <div
      ref={ref}
      className="fm-menu"
      role="menu"
      aria-label={label}
      tabIndex={-1}
      style={position}
      onContextMenu={(e) => e.preventDefault()}
      onKeyDown={(e) => {
        if (e.key === "ArrowDown") move(1);
        else if (e.key === "ArrowUp") move(-1);
        else if (e.key === "Home") setActive(enabled[0] ?? -1);
        else if (e.key === "End") setActive(enabled.at(-1) ?? -1);
        else if (e.key === "Escape" || e.key === "Tab") onClose();
        else return;
        e.preventDefault();
        e.stopPropagation();
      }}
    >
      {items.map((item, i) =>
        item ? (
          <button
            key={item.label}
            type="button"
            role="menuitem"
            data-index={i}
            tabIndex={i === active ? 0 : -1}
            disabled={item.disabled}
            className={item.danger ? "danger" : undefined}
            onMouseEnter={() => !item.disabled && setActive(i)}
            onClick={() => run(item)}
          >
            <span className="fm-menu-icon">{item.icon}</span>
            <span>{item.label}</span>
            {item.shortcut && <kbd>{item.shortcut}</kbd>}
          </button>
        ) : (
          <div key={`separator-${i}`} role="separator" />
        ),
      )}
    </div>,
    document.body,
  );
}
