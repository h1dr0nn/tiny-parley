/** Every control in the app. Nothing here uses the browser's own popups, selects or tooltips. */
import { Fragment,
  type CSSProperties,
  type ReactNode,
  type RefObject,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { createPortal } from "react-dom";
import { Icon, type IconName } from "./icons";
import { isPhone } from "./api";
import { useStore } from "./store";

const cx = (...c: (string | false | null | undefined)[]) => c.filter(Boolean).join(" ");

/** Lets something that opened leave the same way: when it is removed, a copy of it fades out where it was. */
function useLeave(box: RefObject<HTMLElement | null>, there = true) {
  useLayoutEffect(() => {
    const el = box.current;
    if (!el || !there) return;
    return () => {
      if (matchMedia("(prefers-reduced-motion: reduce)").matches || !el.isConnected) return;
      const copy = el.cloneNode(true) as HTMLElement;
      const [from, to] = [el, copy].map((e) => [e, ...e.querySelectorAll<HTMLElement>("*")]);
      copy.classList.add("leaving");
      copy.inert = true;
      document.body.append(copy);
      from.forEach((e, i) => {
        if (e.scrollTop) to[i].scrollTop = e.scrollTop;
        if (e instanceof HTMLTextAreaElement || e instanceof HTMLInputElement) (to[i] as HTMLInputElement).value = e.value;
      });
      const time = { duration: 140, easing: "cubic-bezier(0.4, 0, 0.8, 0.4)", fill: "forwards" } as const;
      copy.animate({ opacity: 0 }, time).finished.finally(() => copy.remove());
      (copy.classList.contains("scrim") ? copy.firstElementChild : copy)?.animate({ scale: "0.97" }, time);
    };
  }, [there]);
}

export function Button(p: {
  children: ReactNode;
  onClick: () => void;
  kind?: "primary" | "danger" | "plain" | "link";
  big?: boolean;
  disabled?: boolean;
}) {
  return (
    <button type="button" className={cx("btn", p.kind, p.big && "big")} disabled={p.disabled} onClick={p.onClick}>
      {p.children}
    </button>
  );
}

/** Shows its label after a short hover, below the control or above when there is no room. */
export function Tip({ label, children }: { label: string; children: ReactNode }) {
  const [at, setAt] = useState<{ x: number; y: number; up: boolean } | null>(null);
  const timer = useRef(0);
  const box = useRef<HTMLSpanElement>(null);
  const show = () => {
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => {
      const r = box.current?.firstElementChild?.getBoundingClientRect();
      if (!r) return;
      const up = r.bottom + 40 > window.innerHeight;
      setAt({ x: Math.min(Math.max(r.left + r.width / 2, 60), window.innerWidth - 60), y: up ? r.top - 8 : r.bottom + 8, up });
    }, 600);
  };
  const hide = () => {
    window.clearTimeout(timer.current);
    setAt(null);
  };
  useEffect(() => () => window.clearTimeout(timer.current), []);
  return (
    <span className="tip-host" ref={box} onPointerEnter={show} onPointerLeave={hide} onPointerDown={hide}>
      {children}
      {at &&
        createPortal(
          <div className={cx("tip", at.up && "up")} style={{ left: at.x, top: at.y }}>
            {label}
          </div>,
          document.body,
        )}
    </span>
  );
}

export function IconButton(p: { icon: IconName | ReactNode; label: string; onClick: () => void; on?: boolean; disabled?: boolean }) {
  return (
    <Tip label={p.label}>
      <button type="button" className={cx("icon-btn", p.on && "on")} aria-label={p.label} disabled={p.disabled} onClick={p.onClick}>
        {typeof p.icon === "string" ? <Icon name={p.icon as IconName} /> : p.icon}
      </button>
    </Tip>
  );
}

export function Switch(p: { on: boolean; label: string; onChange: (on: boolean) => void }) {
  return (
    <button type="button" role="switch" aria-checked={p.on} aria-label={p.label} className="switch" onClick={() => p.onChange(!p.on)}>
      <span />
    </button>
  );
}

export function Segmented<T extends string>(p: { value: T; options: { value: T; label: ReactNode; /** For a label that is a picture. */ title?: string }[]; onChange: (v: T) => void; label: string }) {
  const box = useRef<HTMLDivElement>(null);
  const i = Math.max(0, p.options.findIndex((o) => o.value === p.value));
  const [pill, setPill] = useState<CSSProperties>({ opacity: 0 });
  useLayoutEffect(() => {
    const place = () => {
      const b = box.current?.querySelectorAll("button")[i];
      if (b) setPill({ width: b.offsetWidth, transform: `translateX(${b.offsetLeft}px)` });
    };
    place();
    const o = new ResizeObserver(place);
    if (box.current) o.observe(box.current);
    return () => o.disconnect();
  }, [i, p.options.length]);
  return (
    <div className="segmented" role="radiogroup" aria-label={p.label} ref={box}
      onKeyDown={(e) => {
        const d = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
        const next = p.options[i + d];
        if (d && next) {
          p.onChange(next.value);
          (box.current?.querySelectorAll("button")[i + d] as HTMLElement).focus();
        }
      }}
    >
      <span className="pill" style={pill} />
      {p.options.map((o) => (
        <button key={o.value} type="button" role="radio" aria-checked={o.value === p.value} aria-label={o.title} title={typeof o.label === "string" ? undefined : o.title} tabIndex={o.value === p.value ? 0 : -1}
          onClick={() => p.onChange(o.value)}>
          {o.label}
        </button>
      ))}
    </div>
  );
}

export function TextField(p: {
  value: string;
  onChange: (v: string) => void;
  onDone?: () => void;
  placeholder?: string;
  label: string;
  secret?: boolean;
  autoFocus?: boolean;
  className?: string;
}) {
  return (
    <input
      className={cx("field", p.className)}
      type={p.secret ? "password" : "text"}
      value={p.value}
      placeholder={p.placeholder}
      aria-label={p.label}
      spellCheck={false}
      autoComplete="off"
      autoFocus={p.autoFocus}
      onChange={(e) => p.onChange(e.target.value)}
      onBlur={p.onDone}
      onKeyDown={(e) => {
        if (e.key === "Enter" && !e.nativeEvent.isComposing) e.currentTarget.blur();
      }}
    />
  );
}

export function TextArea(p: { value: string; onChange: (v: string) => void; onDone?: () => void; placeholder?: string; label: string; rows: number; autoFocus?: boolean }) {
  return (
    <textarea className="field area" rows={p.rows} value={p.value} placeholder={p.placeholder} aria-label={p.label} spellCheck={false}
      autoFocus={p.autoFocus} onChange={(e) => p.onChange(e.target.value)} onBlur={p.onDone} />
  );
}

/** Floats next to `anchor`, inside the window, until something outside is pressed. */
export function Popover(p: { anchor: RefObject<HTMLElement | null>; onClose: () => void; children: ReactNode; align?: "start" | "end" | "side"; className?: string; role?: string }) {
  const box = useRef<HTMLDivElement>(null);
  const [style, setStyle] = useState<CSSProperties>({ opacity: 0 }); // not hidden: what is hidden cannot take the focus
  const close = useRef(p.onClose);
  close.current = p.onClose;
  useLeave(box);
  useLayoutEffect(() => {
    const place = () => {
      const a = p.anchor.current?.getBoundingClientRect();
      const b = box.current;
      if (!a || !b) return;
      const [w, h] = [b.offsetWidth, b.offsetHeight];
      if (p.align === "side") {
        const right = a.right + w <= window.innerWidth - 8;
        setStyle({ left: right ? a.right + 3 : a.left - w - 3, top: Math.max(8, Math.min(a.top - 5, window.innerHeight - h - 8)), transformOrigin: right ? "left top" : "right top" });
        return;
      }
      const x = p.align === "end" ? a.right - w : a.left;
      const below = a.bottom + 6 + h <= window.innerHeight - 8 || a.top < h;
      const y = below ? Math.min(a.bottom + 6, window.innerHeight - h - 8) : a.top - h - 6;
      setStyle({ left: Math.max(8, Math.min(x, window.innerWidth - w - 8)), top: Math.max(8, y), transformOrigin: below ? "top" : "bottom" });
    };
    place();
    const o = new ResizeObserver(place);
    if (box.current) o.observe(box.current);
    window.addEventListener("resize", place);
    return () => {
      o.disconnect();
      window.removeEventListener("resize", place);
    };
  }, [p.anchor, p.align]);
  useEffect(() => {
    const down = (e: PointerEvent) => {
      // what lies behind a phone's sheet is covered, and pressing the cover closes it
      if (isPhone) return;
      const t = e.target as Element;
      if (box.current?.contains(t) || p.anchor.current?.contains(t)) return;
      // a menu opened from inside this one is outside its element
      if (t.closest(".popover") && box.current && !t.closest(".popover")?.contains(box.current)) return;
      close.current();
    };
    const key = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.stopPropagation();
      close.current();
    };
    document.addEventListener("pointerdown", down, true);
    document.addEventListener("keydown", key, true);
    return () => {
      document.removeEventListener("pointerdown", down, true);
      document.removeEventListener("keydown", key, true);
    };
  }, [p.anchor]);
  return createPortal(
    <>
      {isPhone && <div className="sheet-cover" onClick={() => close.current()} />}
      <div ref={box} className={cx("popover", p.className)} style={style} role={p.role ?? "dialog"}>
        {p.children}
      </div>
    </>,
    document.body,
  );
}

export type Item =
  | { label: string; onClick: () => void; icon?: IconName; checked?: boolean; danger?: boolean; hint?: string; color?: string; disabled?: boolean }
  | { label: string; items: Item[]; icon?: IconName; hint?: string }
  /** Set right in the menu, which stays open. */
  | { label: string; control: ReactNode; icon: IconName }
  | { heading: string }
  | "line";

export function MenuList({ items, onClose, checks, onBack, quiet }: { items: Item[]; onClose: () => void; checks?: boolean; onBack?: () => void; quiet?: boolean }) {
  const box = useRef<HTMLDivElement>(null);
  const [sub, setSub] = useState<{ i: number; keys: boolean } | null>(null);
  const from = useRef<HTMLButtonElement>(null);
  const wait = useRef(0);
  useEffect(() => () => window.clearTimeout(wait.current), []);
  const hover = (i: number | null) => {
    window.clearTimeout(wait.current);
    // time to cross other items on the way into the submenu
    wait.current = window.setTimeout(() => setSub((s) => (s?.i === i ? s : i == null ? null : { i, keys: false })), 110);
  };
  useEffect(() => {
    if (quiet) return;
    // a submenu that a key opened goes on from its first item; otherwise nothing is chosen yet
    const plain = onBack ? box.current?.querySelector<HTMLElement>("[role=menuitem]") : box.current;
    const on = box.current?.querySelector<HTMLElement>("[role=menuitem][aria-checked=true]") ?? plain;
    on?.focus();
    on?.scrollIntoView({ block: "nearest" });
  }, []);
  const move = (d: number) => {
    const all = [...(box.current?.querySelectorAll<HTMLElement>("[role=menuitem]:not(:disabled), .menu-control button:not(:disabled, [tabindex='-1'])") ?? [])];
    const i = all.indexOf(document.activeElement as HTMLElement);
    all[i < 0 && d < 0 ? all.length - 1 : (i + d + all.length) % all.length]?.focus();
  };
  return (
    <div className={cx("menu", checks && "checks")} ref={box} tabIndex={-1}
      onKeyDown={(e) => {
        // a submenu is a child of this one for React, wherever it is drawn
        e.stopPropagation();
        if (e.key === "ArrowDown" || e.key === "ArrowUp") {
          e.preventDefault();
          setSub(null);
          move(e.key === "ArrowDown" ? 1 : -1);
        } else if (e.key === "ArrowLeft" && onBack) onBack();
        else if (e.key === "Tab") onClose();
      }}
    >
      {items.map((it, i) =>
        it === "line" ? (
          <hr key={i} />
        ) : "heading" in it ? (
          <div key={i} className="menu-heading">{it.heading}</div>
        ) : "control" in it ? (
          // what was under the pointer before is not any more
          <div key={i} className="menu-control" onPointerMove={() => { hover(null); if (document.activeElement?.role === "menuitem") box.current?.focus(); }}>
            <Icon name={it.icon} size={16} />
            <span className="grow">{it.label}</span>
            {it.control}
          </div>
        ) : "items" in it ? (
          <Fragment key={i}>
            <button ref={sub?.i === i ? from : undefined} type="button" role="menuitem" aria-haspopup="menu" aria-expanded={sub?.i === i}
              onPointerMove={(e) => { e.currentTarget.focus(); hover(i); }}
              onKeyDown={(e) => { if (e.key === "ArrowRight") setSub({ i, keys: true }); }}
              onClick={(e) => { window.clearTimeout(wait.current); setSub({ i, keys: e.detail === 0 }); }}
            >
              {it.icon && <Icon name={it.icon} size={16} />}
              <span className="grow">{it.label}</span>
              {it.hint && <span className="hint">{it.hint}</span>}
              <span className="into"><Icon name="chevron" size={13} /></span>
            </button>
            {sub?.i === i && (
              <Popover anchor={from} onClose={onClose} align="side" role="menu">
                <div onPointerEnter={() => window.clearTimeout(wait.current)}>
                  <MenuList items={it.items} onClose={onClose} quiet={!sub.keys} checks={it.items.some((x) => typeof x === "object" && "checked" in x && x.checked != null)}
                    onBack={() => { from.current?.focus(); setSub(null); }} />
                </div>
              </Popover>
            )}
          </Fragment>
        ) : (
          <button key={i} type="button" role="menuitem" aria-checked={it.checked} disabled={it.disabled} className={cx(it.danger && "danger")}
            onPointerMove={(e) => { e.currentTarget.focus(); hover(null); }}
            onClick={() => {
              onClose();
              it.onClick();
            }}
          >
            {checks && <span className="tick">{it.checked && <Icon name="check" size={14} />}</span>}
            {it.icon && <Icon name={it.icon} size={16} />}
            {it.color && <i className="dot" style={{ background: it.color }} />}
            <span className="grow">{it.label}</span>
            {it.hint && <span className="hint">{it.hint}</span>}
          </button>
        ),
      )}
    </div>
  );
}

/** A control that opens a menu. */
export function MenuButton(p: { label: string; items: Item[] | (() => Item[]); icon?: IconName; children?: ReactNode; align?: "start" | "end"; className?: string; onOpen?: () => void; disabled?: boolean; checks?: boolean }) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLButtonElement>(null);
  const close = () => {
    setOpen(false);
    ref.current?.focus({ preventScroll: true });
  };
  const button = (
    <button ref={ref} type="button" className={p.className ?? (p.icon ? cx("icon-btn", open && "on") : "btn")} aria-label={p.label} aria-haspopup="menu"
      aria-expanded={open} disabled={p.disabled}
      onClick={() => {
        if (!open) p.onOpen?.();
        setOpen(!open);
      }}
    >
      {p.icon ? <Icon name={p.icon} /> : p.children}
    </button>
  );
  return (
    <>
      {p.icon ? <Tip label={p.label}>{button}</Tip> : button}
      {open && (
        <Popover anchor={ref} onClose={close} align={p.align} role="menu">
          <MenuList items={typeof p.items === "function" ? p.items() : p.items} onClose={close} checks={p.checks} />
        </Popover>
      )}
    </>
  );
}

/** The menu of a right click, at the pointer. Goes inside what was clicked. */
export function ContextMenu(p: { at: { x: number; y: number }; items: Item[]; onClose: () => void }) {
  const point = useRef<HTMLSpanElement>(null);
  return (
    <>
      <span ref={point} style={{ position: "fixed", left: p.at.x, top: p.at.y - 6 }} />
      <Popover anchor={point} onClose={p.onClose} role="menu">
        <MenuList items={p.items} onClose={p.onClose} />
      </Popover>
    </>
  );
}

/** Pop-up button: shows the current choice, opens the list of choices. */
export function Select<T extends string>(p: { value: T; options: { value: T; label: string; hint?: string; disabled?: boolean }[]; onChange: (v: T) => void; label: string; placeholder?: string; onOpen?: () => void }) {
  const now = p.options.find((o) => o.value === p.value);
  return (
    <MenuButton checks label={p.label} align="end" className="select" onOpen={p.onOpen}
      items={() => p.options.map((o) => ({ label: o.label, hint: o.hint, disabled: o.disabled, checked: o.value === p.value, onClick: () => p.onChange(o.value) }))}>
      <span className={cx("grow", !now && !p.value && "placeholder")}>{now?.label ?? (p.value || p.placeholder)}</span>
      <Icon name="chevrons" size={14} />
    </MenuButton>
  );
}

export function Group({ title, hint, children }: { title?: string; hint?: ReactNode; children: ReactNode }) {
  return (
    <section className="group">
      {title && <h3>{title}</h3>}
      <div className="rows">{children}</div>
      {hint && <p className="group-hint">{hint}</p>}
    </section>
  );
}

export function Row(p: { label: ReactNode; hint?: ReactNode; icon?: IconName; children?: ReactNode; stacked?: boolean }) {
  return (
    <div className={cx("row", p.stacked && "stacked")}>
      {p.icon && <span className="row-icon"><Icon name={p.icon} size={17} /></span>}
      <div className="row-text">
        <div>{p.label}</div>
        {p.hint && <small>{p.hint}</small>}
      </div>
      {p.children}
    </div>
  );
}

/** Short facts on one line, parted by thin lines. */
export const Parts = ({ of }: { of: ReactNode[] }) => (
  <span className="parts">
    {of.map((part, i) => <span key={i}>{part}{" "}</span>)}
  </span>
);

/** A row that leads somewhere else. */
export const LinkRow = ({ label, icon = "external", onClick }: { label: string; icon?: IconName; onClick: () => void }) => (
  <button type="button" className="row link" onClick={onClick}>
    <span className="row-text">{label}</span>
    <Icon name={icon} size={15} />
  </button>
);

export function Progress({ value }: { value: number | null }) {
  return (
    <div className={cx("progress", value == null && "endless")} role="progressbar" aria-valuenow={value == null ? undefined : Math.round(value * 100)}>
      <span style={value == null ? undefined : { transform: `scaleX(${value})` }} />
    </div>
  );
}

export const Spinner = () => (
  <span className="spinner" aria-hidden="true">
    {Array.from({ length: 8 }, (_, i) => (
      <i key={i} style={{ transform: `rotate(${i * 45}deg)`, animationDelay: `${(i - 8) / 8}s` }} />
    ))}
  </span>
);

export function Empty(p: { icon: IconName; title: string; text?: string; children?: ReactNode }) {
  return (
    <div className="empty">
      <Icon name={p.icon} size={40} />
      <h2>{p.title}</h2>
      {p.text && <p>{p.text}</p>}
      {p.children && <div className="empty-actions">{p.children}</div>}
    </div>
  );
}

/** A window over the app. Closes with Escape, its own button, or a click outside. */
export function Modal(p: { label: string; className?: string; onClose: () => void; children: ReactNode }) {
  const box = useRef<HTMLDivElement>(null);
  const all = useRef<HTMLDivElement>(null);
  const close = useRef(p.onClose);
  close.current = p.onClose;
  useLeave(all);
  useEffect(() => {
    const before = document.activeElement as HTMLElement | null;
    box.current?.focus();
    const key = (e: KeyboardEvent) => {
      if (useStore.getState().ask) return;
      if (e.key === "Escape") close.current();
      if (e.key !== "Tab" || !box.current) return;
      const all = [...box.current.querySelectorAll<HTMLElement>("button:not(:disabled), input, textarea")];
      const at = all.indexOf(document.activeElement as HTMLElement);
      if (e.shiftKey ? at <= 0 : at === all.length - 1) {
        e.preventDefault();
        all[e.shiftKey ? all.length - 1 : 0]?.focus();
      }
    };
    document.addEventListener("keydown", key);
    return () => {
      document.removeEventListener("keydown", key);
      before?.focus();
    };
  }, []);
  return (
    <div className="scrim modal-scrim" ref={all} onPointerDown={(e) => e.target === e.currentTarget && close.current()}>
      <div className={cx("modal", p.className)} role="dialog" aria-modal="true" aria-label={p.label} tabIndex={-1} ref={box}>{p.children}</div>
    </div>
  );
}

/** The one question the app may be asking. */
export function Alert() {
  const ask = useStore((s) => s.ask);
  const t = useStore((s) => s.t);
  const box = useRef<HTMLDivElement>(null);
  const id = useId();
  const all = useRef<HTMLDivElement>(null);
  const close = () => useStore.setState({ ask: null });
  useLeave(all, !!ask);
  useEffect(() => {
    if (!ask) return;
    const before = document.activeElement as HTMLElement | null;
    box.current?.querySelector<HTMLElement>("button:last-child")?.focus();
    return () => before?.focus();
  }, [ask]);
  if (!ask) return null;
  return (
    <div className="scrim" ref={all}>
      <div className="alert" role="alertdialog" aria-labelledby={id} ref={box}
        onKeyDown={(e) => {
          if (e.key === "Escape") close();
          if (e.key === "Tab") {
            e.preventDefault();
            const all = [...(box.current?.querySelectorAll("button") ?? [])];
            all[(all.indexOf(document.activeElement as HTMLButtonElement) + 1) % all.length]?.focus();
          }
        }}
      >
        <h2 id={id}>{ask.title}</h2>
        <p>{ask.text}</p>
        <div className="alert-actions">
          <Button big kind={ask.danger ? "danger" : "primary"} onClick={() => { close(); ask.run(); }}>{ask.ok}</Button>
          <Button big onClick={close}>{ask.cancel ?? t.cancel}</Button>
        </div>
      </div>
    </div>
  );
}

export function Notice() {
  const n = useStore((s) => s.notice);
  const t = useStore((s) => s.t);
  const box = useRef<HTMLDivElement>(null);
  useLeave(box, !!n);
  if (!n) return null;
  return (
    <div className={cx("notice", n.bad && "bad")} role="status" ref={box}>
      <Icon name={n.bad ? "warning" : "check"} size={17} />
      <span>{n.text}</span>
      {n.bad && (
        <button type="button" aria-label={t.close} onClick={() => useStore.setState({ notice: null })}>
          <Icon name="close" size={13} />
        </button>
      )}
    </div>
  );
}
