import React from 'react';

interface RangeSliderProps {
  id?: string;
  min: number;
  max: number;
  step?: number;
  value: number;
  ariaLabel: string;
  className?: string;
  onChange: (value: number) => void;
}

export const RangeSlider: React.FC<RangeSliderProps> = ({
  id,
  min,
  max,
  step = 1,
  value,
  ariaLabel,
  className = 'w-full',
  onChange,
}) => {
  const span = Math.max(0.0001, max - min);
  const pct = Math.max(0, Math.min(100, ((value - min) / span) * 100));

  return (
    <input
      id={id}
      type="range"
      min={min}
      max={max}
      step={step}
      value={value}
      aria-label={ariaLabel}
      onChange={(e) => onChange(Number(e.target.value))}
      className={className}
      style={{ '--range-pct': `${pct}%` } as React.CSSProperties}
    />
  );
};
