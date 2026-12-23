// Runde Symbolknöpfe: am Handy als feste Leiste unten (außerhalb der Seite, sonst blendet deren Rand sie aus),
// am Rechner an Ort und Stelle.
import {
  useMemo,
  useSyncExternalStore,
  type CSSProperties,
  type ReactNode,
} from "react";
import { createPortal } from "react-dom";

const HANDY = "(max-width: 760px), (pointer: coarse)";

export function useHandy(): boolean {
  const list = useMemo(() => matchMedia(HANDY), []);
  return useSyncExternalStore(
    (onChange) => {
      list.addEventListener("change", onChange);
      return () => list.removeEventListener("change", onChange);
    },
    () => list.matches,
  );
}

interface Props {
  className?: string;
  /** Spalten der Leiste am Handy. */
  cols?: number;
  /** Farbe des Feldes, damit die Leiste zur Seite passt. */
  paint?: CSSProperties;
  children: ReactNode;
}

export default function Unten({
  className = "",
  cols = 3,
  paint,
  children,
}: Props) {
  const handy = useHandy();
  const fill = { "--bar-fill": paint?.background } as CSSProperties;
  if (!handy)
    return (
      <div className={`runde ${className}`} style={fill}>
        {children}
      </div>
    );
  return createPortal(
    <div
      className={`runde unten ${className}`}
      style={{
        ...paint,
        ...fill,
        gridTemplateColumns: `repeat(${cols}, minmax(0, 1fr))`,
      }}
    >
      {children}
    </div>,
    document.body,
  );
}
