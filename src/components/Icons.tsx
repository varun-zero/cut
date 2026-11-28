import React from 'react';

export interface IconProps extends React.SVGProps<SVGSVGElement> {
  size?: number;
}

const baseProps = (size: number, className?: string, style?: React.CSSProperties) => ({
  width: size,
  height: size,
  viewBox: '0 0 16 16',
  fill: 'none',
  stroke: 'currentColor',
  strokeWidth: 1.5,
  strokeLinecap: 'butt' as const,
  strokeLinejoin: 'miter' as const,
  'aria-hidden': true as const,
  className,
  style,
});

// ---------------------------------------------------------------------------
// Left Rail & Track Type Glyphs (Geometric NLE — Zero Sparkles, Zero Bots)
// ---------------------------------------------------------------------------

/** Minimal filmstrip frame with sprocket notches */
export const IconMedia: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <rect x="2" y="2.5" width="12" height="11" />
    <line x1="4.75" y1="2.5" x2="4.75" y2="13.5" />
    <line x1="11.25" y1="2.5" x2="11.25" y2="13.5" />
    <line x1="2" y1="6" x2="4.75" y2="6" />
    <line x1="2" y1="10" x2="4.75" y2="10" />
    <line x1="11.25" y1="6" x2="14" y2="6" />
    <line x1="11.25" y1="10" x2="14" y2="10" />
  </svg>
);

/** 4 crisp vertical waveform bars */
export const IconAudio: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <line x1="3" y1="6" x2="3" y2="10" />
    <line x1="6.33" y1="3" x2="6.33" y2="13" />
    <line x1="9.66" y1="4.5" x2="9.66" y2="11.5" />
    <line x1="13" y1="6.5" x2="13" y2="9.5" />
  </svg>
);

/** Crisp architectural T with serif caps and baseline tick */
export const IconText: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <path d="M3 5V3H13V5" />
    <line x1="8" y1="3" x2="8" y2="13" />
    <line x1="5.75" y1="13" x2="10.25" y2="13" />
  </svg>
);

/** 3-node precision filter sliders (zero sparkles) */
export const IconEffects: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <line x1="2" y1="4" x2="5" y2="4" />
    <rect x="5" y="2.75" width="2.5" height="2.5" />
    <line x1="7.5" y1="4" x2="14" y2="4" />
    <line x1="2" y1="8" x2="9" y2="8" />
    <rect x="9" y="6.75" width="2.5" height="2.5" />
    <line x1="11.5" y1="8" x2="14" y2="8" />
    <line x1="2" y1="12" x2="6" y2="12" />
    <rect x="6" y="10.75" width="2.5" height="2.5" />
    <line x1="8.5" y1="12" x2="14" y2="12" />
  </svg>
);

/** Bow-tie / split-diagonal cut transition glyph */
export const IconTransitions: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <polygon points="2.5,3.5 8,8 2.5,12.5" />
    <polygon points="13.5,3.5 8,8 13.5,12.5" />
    <line x1="8" y1="2" x2="8" y2="14" />
  </svg>
);

/** Minimal 2-line subtitle box */
export const IconCaptions: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <rect x="2" y="3" width="12" height="10" />
    <line x1="4.5" y1="8" x2="11.5" y2="8" />
    <line x1="4.5" y1="10.5" x2="9" y2="10.5" />
  </svg>
);

/** Nested square brackets code-frame glyph */
export const IconComps: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <polyline points="5.5,3 2.5,3 2.5,13 5.5,13" />
    <polyline points="10.5,3 13.5,3 13.5,13 10.5,13" />
    <line x1="9.25" y1="4.5" x2="6.75" y2="11.5" />
  </svg>
);

/** Precision 3-pane storyboard layout grid */
export const IconTemplates: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <rect x="2" y="2.5" width="12" height="11" />
    <line x1="2" y1="6.5" x2="14" y2="6.5" />
    <line x1="7.5" y1="6.5" x2="7.5" y2="13.5" />
  </svg>
);

// ---------------------------------------------------------------------------
// Header, Agent, Export & Utility Controls
// ---------------------------------------------------------------------------

/** Minimal CLI prompt >_ (zero bot/face) */
export const IconAgent: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <polyline points="2.5,4.5 6.5,8 2.5,11.5" />
    <line x1="8" y1="11.5" x2="13.5" y2="11.5" />
  </svg>
);

/** Layered architecture blueprint glyph */
export const IconSpec: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <rect x="2.5" y="2.5" width="11" height="3.25" />
    <rect x="2.5" y="6.375" width="11" height="3.25" />
    <rect x="2.5" y="10.25" width="11" height="3.25" />
  </svg>
);

/** Upward arrow out of a sharp tray (no cloud) */
export const IconExport: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <line x1="8" y1="10" x2="8" y2="2.5" />
    <polyline points="4.75,5.75 8,2.5 11.25,5.75" />
    <polyline points="2.5,10 2.5,13.5 13.5,13.5 13.5,10" />
  </svg>
);

/** Downward arrow into a sharp tray (import) */
export const IconImport: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <line x1="8" y1="2.5" x2="8" y2="10" />
    <polyline points="4.75,6.75 8,10 11.25,6.75" />
    <polyline points="2.5,10 2.5,13.5 13.5,13.5 13.5,10" />
  </svg>
);

/** Geometric keyboard keycap grid */
export const IconKeyboard: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <rect x="1.5" y="3.5" width="13" height="9" />
    <line x1="4" y1="6.5" x2="5.5" y2="6.5" />
    <line x1="7.25" y1="6.5" x2="8.75" y2="6.5" />
    <line x1="10.5" y1="6.5" x2="12" y2="6.5" />
    <line x1="4.5" y1="9.75" x2="11.5" y2="9.75" />
  </svg>
);

/** Sharp optical search reticle */
export const IconSearch: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <circle cx="7" cy="7" r="4.25" />
    <line x1="10.25" y1="10.25" x2="13.75" y2="13.75" />
  </svg>
);

export const IconGridView: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <rect x="2.5" y="2.5" width="4.25" height="4.25" />
    <rect x="9.25" y="2.5" width="4.25" height="4.25" />
    <rect x="2.5" y="9.25" width="4.25" height="4.25" />
    <rect x="9.25" y="9.25" width="4.25" height="4.25" />
  </svg>
);

export const IconListView: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <line x1="2.5" y1="4" x2="13.5" y2="4" />
    <line x1="2.5" y1="8" x2="13.5" y2="8" />
    <line x1="2.5" y1="12" x2="13.5" y2="12" />
  </svg>
);

export const IconFolder: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <polygon points="2,3.5 6.5,3.5 8,5.25 14,5.25 14,12.5 2,12.5" />
  </svg>
);

export const IconChevronLeft: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <polyline points="10,3.5 5.5,8 10,12.5" />
  </svg>
);

export const IconChevronRight: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <polyline points="6,3.5 10.5,8 6,12.5" />
  </svg>
);

export const IconChevronDown: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <polyline points="3.5,6 8,10.5 12.5,6" />
  </svg>
);

export const IconClose: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <line x1="3.5" y1="3.5" x2="12.5" y2="12.5" />
    <line x1="12.5" y1="3.5" x2="3.5" y2="12.5" />
  </svg>
);

export const IconPlus: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <line x1="8" y1="3" x2="8" y2="13" />
    <line x1="3" y1="8" x2="13" y2="8" />
  </svg>
);

export const IconCheck: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <polyline points="2.75,8.25 6.25,11.75 13.25,4.25" />
  </svg>
);

export const IconReset: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <path d="M3.5 7.5A4.75 4.75 0 1 1 5 11.25" />
    <polyline points="3.5,3.5 3.5,7.5 7.5,7.5" />
  </svg>
);

export const IconLayers: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <polygon points="8,2.5 14,5.75 8,9 2,5.75" />
    <polyline points="2,9 8,12.25 14,9" />
  </svg>
);

export const IconLink: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <polyline points="6.5,5 2.5,5 2.5,11 6.5,11" />
    <polyline points="9.5,5 13.5,5 13.5,11 9.5,11" />
    <line x1="5.5" y1="8" x2="10.5" y2="8" />
  </svg>
);

export const IconUnlink: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <polyline points="6,5 2.5,5 2.5,11 6,11" />
    <polyline points="10,5 13.5,5 13.5,11 10,11" />
    <line x1="5" y1="13" x2="11" y2="3" />
  </svg>
);

// ---------------------------------------------------------------------------
// Program Viewer & Transport Icons
// ---------------------------------------------------------------------------

/** Corner bounding box with center crosshair */
export const IconTransform: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <polyline points="2.5,5.5 2.5,2.5 5.5,2.5" />
    <polyline points="10.5,2.5 13.5,2.5 13.5,5.5" />
    <polyline points="13.5,10.5 13.5,13.5 10.5,13.5" />
    <polyline points="5.5,13.5 2.5,13.5 2.5,10.5" />
    <line x1="8" y1="5.75" x2="8" y2="10.25" />
    <line x1="5.75" y1="8" x2="10.25" y2="8" />
  </svg>
);

/** Broadcast title/action safe-area nested rectangles */
export const IconSafeGuides: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <rect x="2" y="3" width="12" height="10" />
    <rect x="4.75" y="5.5" width="6.5" height="5" />
  </svg>
);

/** 3x3 Rule-of-thirds grid */
export const IconRuleGrid: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <rect x="2" y="2.5" width="12" height="11" />
    <line x1="6" y1="2.5" x2="6" y2="13.5" />
    <line x1="10" y1="2.5" x2="10" y2="13.5" />
    <line x1="2" y1="6.25" x2="14" y2="6.25" />
    <line x1="2" y1="9.75" x2="14" y2="9.75" />
  </svg>
);

/** Sharp L-shaped tick ruler */
export const IconRuler: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <polyline points="2.5,13.5 2.5,2.5 13.5,2.5" />
    <line x1="6" y1="2.5" x2="6" y2="5" />
    <line x1="9.5" y1="2.5" x2="9.5" y2="5" />
    <line x1="2.5" y1="6" x2="5" y2="6" />
    <line x1="2.5" y1="9.5" x2="5" y2="9.5" />
  </svg>
);

/** 3-channel RGB parade / waveform scope bars */
export const IconScopes: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <rect x="2" y="2.5" width="12" height="11" />
    <line x1="5" y1="11" x2="5" y2="6" />
    <line x1="8" y1="11" x2="8" y2="4.5" />
    <line x1="11" y1="11" x2="11" y2="7.5" />
  </svg>
);

export const IconPlay: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <polygon points="4.5,3 12.5,8 4.5,13" fill="currentColor" stroke="none" />
  </svg>
);

export const IconPause: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <rect x="4" y="3" width="2.75" height="10" fill="currentColor" stroke="none" />
    <rect x="9.25" y="3" width="2.75" height="10" fill="currentColor" stroke="none" />
  </svg>
);

export const IconSkipBack: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <line x1="3.5" y1="3.5" x2="3.5" y2="12.5" />
    <polygon points="12.5,3.5 6,8 12.5,12.5" />
  </svg>
);

export const IconSkipForward: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <line x1="12.5" y1="3.5" x2="12.5" y2="12.5" />
    <polygon points="3.5,3.5 10,8 3.5,12.5" />
  </svg>
);

export const IconStepBack: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <line x1="4.5" y1="4" x2="4.5" y2="12" />
    <polyline points="11.5,4 7.25,8 11.5,12" />
  </svg>
);

export const IconStepForward: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <line x1="11.5" y1="4" x2="11.5" y2="12" />
    <polyline points="4.5,4 8.75,8 4.5,12" />
  </svg>
);

export const IconRewind: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <polygon points="8,4 2.5,8 8,12" />
    <polygon points="13.5,4 8,8 13.5,12" />
  </svg>
);

export const IconFastForward: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <polygon points="2.5,4 8,8 2.5,12" />
    <polygon points="8,4 13.5,8 8,12" />
  </svg>
);

export const IconLoop: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <polyline points="2.5,7.5 2.5,4.5 13,4.5" />
    <polyline points="10.75,2.25 13,4.5 10.75,6.75" />
    <polyline points="13.5,8.5 13.5,11.5 3,11.5" />
    <polyline points="5.25,9.25 3,11.5 5.25,13.75" />
  </svg>
);

export const IconMarkIn: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <polyline points="9,3 4.5,3 4.5,13 9,13" />
    <line x1="9" y1="8" x2="12.5" y2="8" />
  </svg>
);

export const IconMarkOut: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <polyline points="7,3 11.5,3 11.5,13 7,13" />
    <line x1="3.5" y1="8" x2="7" y2="8" />
  </svg>
);

// ---------------------------------------------------------------------------
// Timeline Edit Tools & Track Controls
// ---------------------------------------------------------------------------

/** Sharp arrow select cursor */
export const IconSelect: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <polygon points="3.5,2.5 3.5,12.5 6.75,9.75 11.75,9.75" />
  </svg>
);

/** Razor blade / vertical cut line with center gap */
export const IconSplit: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <line x1="8" y1="1.75" x2="8" y2="6.25" />
    <line x1="8" y1="9.75" x2="8" y2="14.25" />
    <polyline points="2.5,5.5 5.25,8 2.5,10.5" />
    <polyline points="13.5,5.5 10.75,8 13.5,10.5" />
  </svg>
);

/** Bracketed ripple arrows |<->| */
export const IconRipple: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <line x1="2.25" y1="3" x2="2.25" y2="13" />
    <line x1="13.75" y1="3" x2="13.75" y2="13" />
    <line x1="4.75" y1="8" x2="11.25" y2="8" />
    <polyline points="6.75,5.75 4.5,8 6.75,10.25" />
    <polyline points="9.25,5.75 11.5,8 9.25,10.25" />
  </svg>
);

/** Slip trim opposing brackets */
export const IconSlip: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <polyline points="5.5,3.5 3,3.5 3,12.5 5.5,12.5" />
    <polyline points="10.5,3.5 13,3.5 13,12.5 10.5,12.5" />
    <line x1="5.75" y1="8" x2="10.25" y2="8" />
  </svg>
);

/** Roll edit center cut bar with opposing ticks */
export const IconRoll: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <line x1="8" y1="2.5" x2="8" y2="13.5" />
    <polyline points="5,5.5 2.5,8 5,10.5" />
    <polyline points="11,5.5 13.5,8 11,10.5" />
  </svg>
);

/** 4-way orthogonal pan cross */
export const IconPan: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <line x1="8" y1="2.5" x2="8" y2="13.5" />
    <line x1="2.5" y1="8" x2="13.5" y2="8" />
    <polyline points="6,4.5 8,2.5 10,4.5" />
    <polyline points="6,11.5 8,13.5 10,11.5" />
    <polyline points="4.5,6 2.5,8 4.5,10" />
    <polyline points="11.5,6 13.5,8 11.5,10" />
  </svg>
);

export const IconZoomIn: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <circle cx="7" cy="7" r="4.25" />
    <line x1="10.25" y1="10.25" x2="13.75" y2="13.75" />
    <line x1="7" y1="5" x2="7" y2="9" />
    <line x1="5" y1="7" x2="9" y2="7" />
  </svg>
);

export const IconZoomOut: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <circle cx="7" cy="7" r="4.25" />
    <line x1="10.25" y1="10.25" x2="13.75" y2="13.75" />
    <line x1="5" y1="7" x2="9" y2="7" />
  </svg>
);

export const IconZoomFit: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <polyline points="2.5,6 2.5,2.5 6,2.5" />
    <polyline points="10,2.5 13.5,2.5 13.5,6" />
    <polyline points="13.5,10 13.5,13.5 10,13.5" />
    <polyline points="6,13.5 2.5,13.5 2.5,10" />
  </svg>
);

export const IconUndo: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <polyline points="6,4 2.75,7.25 6,10.5" />
    <path d="M3 7.25H10.5A2.75 2.75 0 0 1 13.25 10V12" />
  </svg>
);

export const IconRedo: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <polyline points="10,4 13.25,7.25 10,10.5" />
    <path d="M13 7.25H5.5A2.75 2.75 0 0 0 2.75 10V12" />
  </svg>
);

export const IconDuplicate: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <rect x="2.5" y="5.5" width="8" height="8" />
    <polyline points="5.5,5.5 5.5,2.5 13.5,2.5 13.5,10.5 10.5,10.5" />
  </svg>
);

export const IconTrash: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <line x1="2.5" y1="4.25" x2="13.5" y2="4.25" />
    <polyline points="6,4.25 6,2.25 10,2.25 10,4.25" />
    <polyline points="4,4.25 4.5,13.5 11.5,13.5 12,4.25" />
    <line x1="6.75" y1="6.75" x2="6.75" y2="11" />
    <line x1="9.25" y1="6.75" x2="9.25" y2="11" />
  </svg>
);

/** Ripple delete: opposing close-gap chevrons around cut X */
export const IconRippleDelete: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <polyline points="2,4.5 5,8 2,11.5" />
    <polyline points="14,4.5 11,8 14,11.5" />
    <line x1="6" y1="5.5" x2="10" y2="10.5" />
    <line x1="10" y1="5.5" x2="6" y2="10.5" />
  </svg>
);

/** Sharp U-magnet with alignment tick */
export const IconSnap: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <path d="M4 3V9A4 4 0 0 0 12 9V3" />
    <line x1="2.75" y1="5.5" x2="5.25" y2="5.5" />
    <line x1="10.75" y1="5.5" x2="13.25" y2="5.5" />
    <line x1="8" y1="1.5" x2="8" y2="4" />
  </svg>
);

/** Crisp diamond pin marker */
export const IconMarker: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <polygon points="8,2 12.25,6.25 8,10.5 3.75,6.25" />
    <line x1="8" y1="10.5" x2="8" y2="14" />
  </svg>
);

export const IconLock: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <rect x="3.5" y="7" width="9" height="6.5" />
    <path d="M5.5 7V4.75A2.5 2.5 0 0 1 10.5 4.75V7" />
  </svg>
);

export const IconUnlock: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <rect x="3.5" y="7" width="9" height="6.5" />
    <path d="M5.5 7V4.75A2.5 2.5 0 0 1 10.25 3.75" />
  </svg>
);

export const IconEye: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <path d="M1.75 8C3.5 5 5.75 3.75 8 3.75S12.5 5 14.25 8C12.5 11 10.25 12.25 8 12.25S3.5 11 1.75 8Z" />
    <circle cx="8" cy="8" r="1.75" />
  </svg>
);

export const IconEyeOff: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <path d="M2 8C3.6 5.2 5.7 4 8 4C10.3 4 12.4 5.2 14 8" />
    <line x1="2.5" y1="13" x2="13.5" y2="3" />
  </svg>
);

export const IconSpeaker: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <polygon points="2.5,6 5.5,6 9,3 9,13 5.5,10 2.5,10" />
    <line x1="11.5" y1="6" x2="11.5" y2="10" />
    <line x1="13.75" y1="4.5" x2="13.75" y2="11.5" />
  </svg>
);

export const IconSpeakerMute: React.FC<IconProps> = ({ size = 16, className, style, ...rest }) => (
  <svg {...baseProps(size, className, style)} {...rest}>
    <polygon points="2.5,6 5.5,6 9,3 9,13 5.5,10 2.5,10" />
    <line x1="11" y1="6" x2="14" y2="10" />
    <line x1="14" y1="6" x2="11" y2="10" />
  </svg>
);
