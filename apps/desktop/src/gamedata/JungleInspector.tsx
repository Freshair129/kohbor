import { useRef, type KeyboardEvent, type ReactNode } from "react";
import type { GAME_DATA_COPY, Locale } from "../copy";

export type InspectorTab = "camp" | "creeps" | "route";
const TABS: InspectorTab[] = ["camp", "creeps", "route"];

/** The detail area beside the map: a real tablist (arrow keys) with one panel. */
export function JungleInspector({ tab, onTab, routeCount, text, children }: {
  tab: InspectorTab; onTab: (tab: InspectorTab) => void; routeCount: number; text: typeof GAME_DATA_COPY[Locale]; children: ReactNode;
}) {
  const refs = useRef<Record<string, HTMLButtonElement | null>>({});
  function onKey(event: KeyboardEvent<HTMLButtonElement>) {
    const index = TABS.indexOf(tab);
    const next = event.key === "ArrowRight" ? TABS[(index + 1) % TABS.length]
      : event.key === "ArrowLeft" ? TABS[(index + TABS.length - 1) % TABS.length]
        : event.key === "Home" ? TABS[0] : event.key === "End" ? TABS[TABS.length - 1] : null;
    if (!next) return;
    event.preventDefault();
    onTab(next);
    refs.current[next]?.focus();
  }
  return <section className="gamedata-inspector" aria-label={text.inspectorLabel}>
    <div className="gamedata-inspector__tabs" role="tablist" aria-label={text.inspectorLabel}>
      {TABS.map(id => <button key={id} type="button" role="tab" id={`gamedata-inspector-${id}`} aria-controls="gamedata-inspector-panel"
        aria-selected={tab === id} tabIndex={tab === id ? 0 : -1} ref={element => { refs.current[id] = element; }}
        onClick={() => onTab(id)} onKeyDown={onKey}>
        {text.inspectorTabs[id]}{id === "route" && routeCount > 0 && <span className="gamedata-tab-count">{routeCount}</span>}
      </button>)}
    </div>
    <div className="gamedata-inspector__panel" id="gamedata-inspector-panel" role="tabpanel" aria-labelledby={`gamedata-inspector-${tab}`}>
      {children}
    </div>
  </section>;
}
