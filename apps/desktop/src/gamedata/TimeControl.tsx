import type { ReactNode } from "react";

export const TIME_STEP_SECONDS = 30;
export const TIME_MAX_SECONDS = 3600;

export function clock(seconds: number): string {
  const safe = Math.max(0, Math.floor(seconds));
  return `${Math.floor(safe / 60)}:${String(safe % 60).padStart(2, "0")}`;
}

export function clampTime(seconds: number): number {
  if (!Number.isFinite(seconds)) return 0;
  return Math.min(TIME_MAX_SECONDS, Math.max(0, Math.round(seconds / TIME_STEP_SECONDS) * TIME_STEP_SECONDS));
}

export function previousChange(seconds: number, changes: number[]): number {
  const earlier = changes.filter(time => time < seconds);
  return earlier.length ? earlier[earlier.length - 1]! : 0;
}

export function nextChange(seconds: number, changes: number[]): number {
  return changes.find(time => time > seconds && time <= TIME_MAX_SECONDS) ?? TIME_MAX_SECONDS;
}

export function TimeControl({ id, value, onChange, changes, label, sliderLabel, backLabel, forwardLabel, prevChangeLabel, nextChangeLabel, chip }: {
  id: string;
  value: number;
  onChange: (seconds: number) => void;
  changes: number[];
  label: string;
  sliderLabel: string;
  backLabel: string;
  forwardLabel: string;
  prevChangeLabel: string;
  nextChangeLabel: string;
  chip?: ReactNode;
}) {
  const set = (seconds: number) => onChange(clampTime(seconds));
  return <div className="gamedata-time" role="group" aria-label={label}>
    <label className="gamedata-time__label" htmlFor={id}>{label}</label>
    <button type="button" className="gamedata-time__step" aria-label={prevChangeLabel} title={prevChangeLabel}
      disabled={value <= 0} onClick={() => set(previousChange(value, changes))}>«</button>
    <button type="button" className="gamedata-time__step" aria-label={backLabel} title={backLabel}
      disabled={value <= 0} onClick={() => set(value - TIME_STEP_SECONDS)}>‹</button>
    <output className="gamedata-time__clock" htmlFor={id} aria-live="polite">{clock(value)}</output>
    <button type="button" className="gamedata-time__step" aria-label={forwardLabel} title={forwardLabel}
      disabled={value >= TIME_MAX_SECONDS} onClick={() => set(value + TIME_STEP_SECONDS)}>›</button>
    <button type="button" className="gamedata-time__step" aria-label={nextChangeLabel} title={nextChangeLabel}
      disabled={value >= TIME_MAX_SECONDS} onClick={() => set(nextChange(value, changes))}>»</button>
    <input id={id} className="gamedata-time__slider" type="range" min={0} max={TIME_MAX_SECONDS} step={TIME_STEP_SECONDS}
      value={value} list={`${id}-ticks`} aria-label={sliderLabel} aria-valuetext={clock(value)}
      onChange={event => set(Number(event.currentTarget.value))} />
    <datalist id={`${id}-ticks`}>{changes.filter(time => time <= TIME_MAX_SECONDS).map(time => <option key={time} value={time} />)}</datalist>
    {chip && <span className="gamedata-chip">{chip}</span>}
  </div>;
}
