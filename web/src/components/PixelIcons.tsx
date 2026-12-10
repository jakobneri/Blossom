// Crisp 10x10 pixel-art SVG icons modeled after Mods und Bots' paint_pixel_nav_icon.

export type PixelIconName =
  | 'notes'
  | 'graph'
  | 'code'
  | 'knowledge'
  | 'maintenance'
  | 'stats'
  | 'settings'
  | 'trash'

export function PixelIcon({ name, className = 'pixel-icon' }: { name: PixelIconName; className?: string }) {
  return (
    <svg
      className={className}
      width="14"
      height="14"
      viewBox="0 0 10 10"
      shapeRendering="crispEdges"
      aria-hidden="true"
    >
      {name === 'notes' && (
        <>
          <rect x="1" y="1" width="3" height="3" fill="currentColor" />
          <rect x="6" y="1" width="3" height="3" fill="currentColor" />
          <rect x="1" y="6" width="3" height="3" fill="currentColor" />
          <rect x="6" y="6" width="3" height="3" fill="currentColor" />
        </>
      )}
      {name === 'graph' && (
        <>
          <rect x="4" y="1" width="2" height="2" fill="currentColor" />
          <rect x="1" y="6" width="2" height="2" fill="currentColor" />
          <rect x="7" y="6" width="2" height="2" fill="currentColor" />
          <rect x="3" y="3" width="1" height="3" fill="currentColor" />
          <rect x="6" y="3" width="1" height="3" fill="currentColor" />
          <rect x="3" y="7" width="4" height="1" fill="currentColor" />
        </>
      )}
      {name === 'code' && (
        <>
          <rect x="1" y="1" width="8" height="1" fill="currentColor" />
          <rect x="1" y="8" width="8" height="1" fill="currentColor" />
          <rect x="1" y="1" width="1" height="8" fill="currentColor" />
          <rect x="8" y="1" width="1" height="8" fill="currentColor" />
          <rect x="2" y="3" width="1" height="1" fill="currentColor" />
          <rect x="3" y="4" width="1" height="1" fill="currentColor" />
          <rect x="2" y="5" width="1" height="1" fill="currentColor" />
          <rect x="5" y="6" width="3" height="1" fill="currentColor" />
        </>
      )}
      {name === 'knowledge' && (
        <>
          <rect x="4" y="1" width="2" height="2" fill="currentColor" />
          <rect x="2" y="3" width="6" height="4" fill="currentColor" />
          <rect x="4" y="7" width="2" height="2" fill="currentColor" />
          <rect x="1" y="4" width="1" height="2" fill="currentColor" />
          <rect x="8" y="4" width="1" height="2" fill="currentColor" />
        </>
      )}
      {name === 'maintenance' && (
        <>
          <rect x="2" y="1" width="6" height="1" fill="currentColor" />
          <rect x="1" y="2" width="1" height="6" fill="currentColor" />
          <rect x="8" y="2" width="1" height="6" fill="currentColor" />
          <rect x="2" y="8" width="6" height="1" fill="currentColor" />
          <rect x="4" y="3" width="2" height="4" fill="currentColor" />
          <rect x="3" y="4" width="4" height="2" fill="currentColor" />
        </>
      )}
      {name === 'stats' && (
        <>
          <rect x="1" y="6" width="2" height="3" fill="currentColor" />
          <rect x="4" y="4" width="2" height="5" fill="currentColor" />
          <rect x="7" y="1" width="2" height="8" fill="currentColor" />
        </>
      )}
      {name === 'settings' && (
        <>
          <rect x="1" y="2" width="8" height="1" fill="currentColor" />
          <rect x="3" y="1" width="2" height="3" fill="currentColor" />
          <rect x="1" y="5" width="8" height="1" fill="currentColor" />
          <rect x="6" y="4" width="2" height="3" fill="currentColor" />
          <rect x="1" y="8" width="8" height="1" fill="currentColor" />
          <rect x="2" y="7" width="2" height="2" fill="currentColor" />
        </>
      )}
      {name === 'trash' && (
        <>
          <rect x="3" y="1" width="4" height="1" fill="currentColor" />
          <rect x="1" y="2" width="8" height="1" fill="currentColor" />
          <rect x="2" y="3" width="1" height="6" fill="currentColor" />
          <rect x="7" y="3" width="1" height="6" fill="currentColor" />
          <rect x="4" y="4" width="2" height="4" fill="currentColor" />
          <rect x="2" y="8" width="6" height="1" fill="currentColor" />
        </>
      )}
    </svg>
  )
}
